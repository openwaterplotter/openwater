// chartsim's Instruments and Signal K tabs (sim/src/instruments.rs, sim/src/signalk.rs).
// Values travel in Signal K's SI units (radians, m/s, Kelvin, pascals, ratios); this page
// shows them in metric or US units. Uses `send`, `map` and `$` from app.js.
"use strict";

(() => {
  const KNOT = 1852 / 3600;
  const DEG = 180 / Math.PI;

  // Per quantity and unit system: [unit, scale, offset, slider step, decimals];
  // shown = SI * scale + offset.
  const UNITS = {
    bearing: { metric: ["°", DEG, 0, 1, 0] },
    angle: { metric: ["°", DEG, 0, 1, 0] },
    speed: { metric: ["kn", 1 / KNOT, 0, 0.1, 1] },
    depth: { metric: ["m", 1, 0, 0.1, 1], us: ["ft", 3.28084, 0, 0.5, 1] },
    temperature: { metric: ["°C", 1, -273.15, 0.5, 1], us: ["°F", 1.8, -459.67, 1, 0] },
    pressure: { metric: ["bar", 1e-5, 0, 0.05, 2], us: ["psi", 1 / 6894.757, 0, 1, 0] },
    air_pressure: { metric: ["hPa", 0.01, 0, 1, 0], us: ["inHg", 1 / 3386.389, 0, 0.01, 2] },
    ratio: { metric: ["%", 100, 0, 1, 0] },
    voltage: { metric: ["V", 1, 0, 0.01, 2] },
    current: { metric: ["A", 1, 0, 0.1, 1] },
    rpm: { metric: ["rpm", 60, 0, 10, 0] },
    flow_rate: { metric: ["L/h", 3.6e6, 0, 0.1, 1], us: ["gal/h", 3.6e6 / 3.78541, 0, 0.1, 1] },
    volume: { metric: ["L", 1000, 0, 1, 0], us: ["gal", 264.172, 0, 0.1, 1] },
    distance: { metric: ["NM", 1 / 1852, 0, 0.1, 1] },
    duration: { metric: ["h", 1 / 3600, 0, 0.1, 1] },
    frequency: { metric: ["Hz", 1, 0, 1, 0] },
  };

  let system = "us";
  try { system = localStorage.getItem("chartsim.units") || "us"; } catch (e) { /* private window */ }

  function unit(q) {
    const u = UNITS[q];
    return u && (u[system] || u.metric);
  }

  // SI value -> text with its unit.
  function format(q, v) {
    if (v === undefined || v === null) return "–";
    if (typeof v === "string") return v;
    if (typeof v !== "number") return JSON.stringify(v);
    if (q === "relative") {
      const d = Math.round(Math.abs(v * DEG));
      return d === 0 || d === 180 ? `${d}°` : `${d}° ${v > 0 ? "starboard" : "port"}`;
    }
    const u = unit(q);
    if (!u) return String(Math.round(v * 1000) / 1000);
    const [name, scale, offset, , decimals] = u;
    let shown = v * scale + offset;
    if (q === "bearing") shown = ((shown % 360) + 360) % 360;
    return `${shown.toFixed(decimals)} ${name}`;
  }

  // Worked-out values shown under each group: [path, label, quantity].
  const DERIVED = {
    navigation: [
      ["navigation.speedOverGround", "Speed over ground", "speed"],
      ["navigation.courseOverGroundTrue", "Course over ground", "bearing"],
      ["navigation.headingMagnetic", "Heading (magnetic)", "bearing"],
      ["navigation.state", "Doing", "text"],
    ],
    wind: [
      ["environment.wind.angleApparent", "Apparent wind angle", "relative"],
      ["environment.wind.speedApparent", "Apparent wind speed", "speed"],
      ["environment.wind.angleTrueWater", "True wind angle", "relative"],
      ["environment.wind.speedTrue", "True wind speed (water)", "speed"],
      ["environment.wind.directionMagnetic", "Wind from (magnetic)", "bearing"],
    ],
    water: [
      ["environment.depth.belowKeel", "Below the keel", "depth"],
      ["environment.depth.belowSurface", "Below the surface", "depth"],
    ],
    motion: [
      ["navigation.speedThroughWater", "Speed through water", "speed"],
      ["navigation.log", "Log", "distance"],
      ["navigation.trip.log", "Trip", "distance"],
      ["steering.rudderAngle", "Rudder", "relative"],
    ],
    engine: [
      ["propulsion.main.state", "State", "text"],
      ["propulsion.main.runTime", "Engine hours", "duration"],
    ],
    tanks: [
      ["tanks.fuel.0.currentVolume", "Diesel", "volume"],
      ["tanks.freshWater.0.currentVolume", "Fresh water", "volume"],
      ["tanks.wasteWater.0.currentVolume", "Gray water", "volume"],
      ["tanks.blackWater.0.currentVolume", "Holding tank", "volume"],
      ["tanks.gas.0.currentVolume", "Propane", "volume"],
    ],
    power: [
      ["electrical.batteries.house.capacity.timeRemaining", "House battery lasts", "duration"],
      ["electrical.solar.main.voltage", "Solar voltage", "voltage"],
      ["electrical.ac.shore.phase.single.frequency", "Shore power frequency", "frequency"],
    ],
    weather: [["environment.outside.dewPointTemperature", "Dew point", "temperature"]],
    ships: [],
  };

  // Quantity of any path we send, for the data table.
  const pathQuantity = new Map();
  for (const rows of Object.values(DERIVED)) for (const [p, , q] of rows) pathQuantity.set(p, q);
  [["navigation.headingTrue", "bearing"], ["navigation.magneticVariation", "angle"],
   ["navigation.rateOfTurn", "angle"], ["environment.depth.belowTransducer", "depth"],
   ["environment.wind.directionTrue", "bearing"], ["environment.wind.speedOverGround", "speed"],
   ["environment.wind.angleTrueGround", "relative"],
   ["steering.autopilot.target.headingMagnetic", "bearing"]]
    .forEach(([p, q]) => pathQuantity.set(p, q));

  let catalog = null;
  // NMEA 0183 sentences by group and by slider (none: not available).
  let groupSentences = new Map();
  let specSentences = new Map();
  let groups2000 = new Set();
  const rows = new Map(); // spec id -> {spec, row, range, number, now, wob, seg}
  const cards = new Map(); // group id -> {card, toggle, derived}
  let zonePaths = new Set();
  let lastState = null;

  // ---- Tabs ----
  const TABS = ["boat", "instruments", "signalk", "nmea"];
  let tab = "boat";
  try { tab = localStorage.getItem("chartsim.tab") || "boat"; } catch (e) { /* ignore */ }
  // A link straight to a tab: http://localhost:8180/#instruments
  if (TABS.includes(location.hash.slice(1))) tab = location.hash.slice(1);
  function showTab(name) {
    tab = name;
    try { localStorage.setItem("chartsim.tab", name); } catch (e) { /* ignore */ }
    document.querySelectorAll(".tabs button").forEach((b) =>
      b.classList.toggle("active", b.dataset.tab === name));
    for (const t of TABS) $(`tab-${t}`).hidden = t !== name;
    setTimeout(() => map.invalidateSize(), 200);
    if (lastState) window.showInstruments(lastState);
  }
  document.querySelectorAll(".tabs button").forEach((b) =>
    b.addEventListener("click", () => showTab(b.dataset.tab)));

  // ---- Units ----
  function showUnits() {
    document.querySelectorAll("#units button").forEach((b) =>
      b.classList.toggle("on", b.dataset.units === system));
  }
  document.querySelectorAll("#units button").forEach((b) => b.addEventListener("click", () => {
    system = b.dataset.units;
    try { localStorage.setItem("chartsim.units", system); } catch (e) { /* ignore */ }
    showUnits();
    for (const r of rows.values()) setSliderRange(r);
    if (lastState) window.showInstruments(lastState);
  }));
  showUnits();

  // ---- Building the cards (once, from GET /instruments) ----
  function el(tag, attrs = {}, ...children) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (k === "class") e.className = v;
      else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
      else e.setAttribute(k, v);
    }
    for (const c of children) e.append(c);
    return e;
  }

  function toShown(spec, si) {
    const u = unit(spec.quantity);
    return u ? si * u[1] + u[2] : si;
  }
  function toSI(spec, shown) {
    const u = unit(spec.quantity);
    return u ? (shown - u[2]) / u[1] : shown;
  }

  function setSliderRange(r) {
    const s = r.spec;
    if (s.quantity === "choice") return;
    const u = unit(s.quantity);
    const step = ["voltage", "current"].includes(s.quantity) ? s.step : u[3];
    const lo = toShown(s, s.min);
    const hi = toShown(s, s.max);
    for (const input of [r.range, r.number]) {
      input.min = lo.toFixed(u[4]);
      input.max = hi.toFixed(u[4]);
      input.step = step;
    }
    r.unit.textContent = u[0];
    r.lastSet = undefined; // show again in the new units
  }

  let lastSent = 0;
  function setValue(spec, si, now = false) {
    // Dragging sends at most ten times a second; letting go always sends.
    const t = Date.now();
    if (!now && t - lastSent < 100) return;
    lastSent = t;
    send({ cmd: "set_instrument", id: spec.id, value: si });
  }

  function buildRow(spec) {
    const r = { spec };
    r.now = el("span", { class: "now" });
    const sentences = specSentences.get(spec.id);
    const tag = el("span", { class: sentences ? "tag" : "tag none",
      title: sentences ? "Sent over NMEA 0183 in these sentences" : "NMEA 0183 has no sentence for this" },
      sentences ? `0183: ${sentences}` : "0183: not available");
    r.row = el("div", { class: "inst" }, el("span", { class: "name" }, spec.label, tag), r.now);
    if (spec.quantity === "choice") {
      r.seg = el("span", { class: "seg" });
      spec.choices.forEach((c, i) => r.seg.append(el("button", {
        onclick: () => send({ cmd: "set_instrument", id: spec.id, value: i }),
      }, c[0].toUpperCase() + c.slice(1))));
      r.row.append(el("div", { class: "controls" }, r.seg));
    } else {
      r.range = el("input", { type: "range" });
      r.number = el("input", { type: "number" });
      r.unit = el("span", { class: "unit" });
      r.range.addEventListener("input", () => {
        r.number.value = r.range.value;
        setValue(spec, toSI(spec, parseFloat(r.range.value)));
      });
      r.range.addEventListener("change", () =>
        setValue(spec, toSI(spec, parseFloat(r.range.value)), true));
      r.number.addEventListener("change", () => {
        const v = parseFloat(r.number.value);
        if (Number.isFinite(v)) setValue(spec, toSI(spec, v), true);
      });
      const controls = el("div", { class: "controls" }, r.range, r.number, r.unit);
      if (spec.wobble > 0) {
        r.wob = el("button", {
          class: "wob",
          title: "Wobble: drift about like a real sensor",
          onclick: () => send({ cmd: "set_instrument", id: spec.id,
                                wobble: !r.wob.classList.contains("on") }),
        }, "~");
        controls.append(r.wob);
      }
      r.row.append(controls);
      setSliderRange(r);
    }
    rows.set(spec.id, r);
    return r.row;
  }

  function build(c) {
    catalog = c;
    zonePaths = new Set(c.zones.map(([p]) => p));
    groupSentences = new Map(c.group_nmea0183);
    groups2000 = new Set(c.group_nmea2000);
    specSentences = new Map(c.nmea0183);
    $("alarm-protos").replaceChildren(...protocolSwitches("alarms").elements);
    cards.set("alarms", { card: $("alarm-card"), ...protocolSwitches("alarms"), derived: null });
    const presets = $("presets");
    for (const [id, label] of c.presets) {
      presets.append(el("button", { onclick: () => send({ cmd: "preset", name: id }) }, label));
    }
    const alarmButtons = $("alarm-buttons");
    for (const [name, label] of c.alarms) {
      alarmButtons.append(el("button", {
        "data-alarm": name,
        onclick: (e) => send({ cmd: "alarm", name, on: !e.target.classList.contains("on") }),
      }, label));
    }
    const grid = $("groups");
    for (const g of c.groups) {
      const switches = protocolSwitches(g.id);
      const derived = el("dl", { class: "derived" });
      const sentences = groupSentences.get(g.id);
      const card = el("div", { class: "gcard" },
        el("header", {}, el("h3", {}, g.label), el("span", { class: "protos" }, ...switches.elements)));
      if (sentences) card.append(el("p", { class: "sentences" }, `NMEA 0183: ${sentences}`));
      for (const s of c.specs.filter((s) => s.group === g.id)) card.append(buildRow(s));
      if (g.id === "navigation" || g.id === "ships") {
        card.append(el("p", { class: "hint", style: "margin:4px 0" },
          g.id === "navigation" ? "From the boat on the map (Boat & ships tab)."
                                : "The ships on the map, as other vessels."));
      }
      card.append(derived);
      grid.append(card);
      cards.set(g.id, { card, ...switches, derived });
    }
    if (lastState) window.showInstruments(lastState);
  }

  // A group's switch while its whole protocol is off: grayed, kept as it was.
  function held(input, on, name) {
    input.disabled = on;
    input.parentElement.classList.toggle("held", on);
    input.parentElement.title = on ? `${name} is off at the top of the page (Sending)` : "";
  }

  // A group's switches: Signal K, NMEA 0183 and NMEA 2000 (or "not available").
  function protocolSwitches(group) {
    const box = (protocol, label) => {
      const input = el("input", { type: "checkbox", checked: "" });
      input.addEventListener("change", () =>
        send({ cmd: "set_group", group, protocol, on: input.checked }));
      return [input, el("label", { class: "switch" }, input, label)];
    };
    const [signalk, skLabel] = box("signalk", "Signal K");
    const elements = [skLabel];
    let nmea0183 = null;
    if (groupSentences.has(group)) {
      const [input, label] = box("nmea0183", "NMEA 0183");
      nmea0183 = input;
      elements.push(label);
    } else {
      elements.push(el("span", { class: "switch na" }, "NMEA 0183: not available"));
    }
    let nmea2000 = null;
    if (groups2000.has(group)) {
      const [input, label] = box("nmea2000", "NMEA 2000");
      nmea2000 = input;
      elements.push(label);
    } else {
      elements.push(el("span", { class: "switch na" }, "NMEA 2000: not available"));
    }
    return { signalk, nmea0183, nmea2000, elements };
  }

  // ---- Showing the state (5 times a second, from app.js) ----
  function showDerived(group, sent, state) {
    const { derived } = cards.get(group);
    const lines = DERIVED[group] || [];
    const items = lines.filter(([p]) => p in sent).map(([p, label, q]) => [label, format(q, sent[p])]);
    if (group === "tanks") {
      // "108 of 150 L"
      items.forEach((it, i) => {
        const cap = sent[lines[i][0].replace("currentVolume", "capacity")];
        if (cap !== undefined) it[1] = `${it[1].split(" ")[0]} of ${format("volume", cap)}`;
      });
    }
    if (group === "ships") {
      const n = state.ships.length;
      items.push(["Ships and aids", n === 0 ? "none (add them on the map)" : String(n)]);
    }
    derived.hidden = items.length === 0;
    derived.replaceChildren(...items.flatMap(([a, b]) => [el("dt", {}, a), el("dd", {}, b)]));
  }

  function showInstrumentsTab(state) {
    const inst = state.instruments;
    for (const [id, r] of rows) {
      const s = r.spec;
      const set = inst.set[id];
      const now = inst.values[id];
      const alarm = inst.alarms[id];
      r.row.classList.toggle("alarm", !!alarm && alarm.state !== "warn");
      r.row.classList.toggle("warn", !!alarm && alarm.state === "warn");
      if (s.quantity === "choice") {
        [...r.seg.children].forEach((b, i) => b.classList.toggle("on", Math.round(set) === i));
        r.now.textContent = alarm ? alarm.message : "";
        continue;
      }
      const wobbling = inst.wobbling.includes(id);
      if (r.wob) r.wob.classList.toggle("on", wobbling);
      // What goes out, when it isn't simply the slider: wobbling, or held at 0 (a stopped engine).
      const sent = inst.readings[id];
      const shown = sent !== undefined ? sent : now;
      const differs = wobbling || (typeof sent === "number" && Math.abs(sent - set) > 1e-9);
      r.now.textContent = alarm ? `${alarm.message} · ${format(s.quantity, shown)}`
        : (differs ? `sending ${format(s.quantity, shown)}` : "");
      if (r.lastSet !== set && document.activeElement !== r.range && document.activeElement !== r.number) {
        const v = toShown(s, set).toFixed(unit(s.quantity)[4]);
        r.range.value = v;
        r.number.value = v;
        r.lastSet = set;
      }
    }
    // A protocol off as a whole (the "Sending" row) holds its group switches where they are.
    const skHeld = inst.protocols_off.includes("signalk");
    const zeroHeld = inst.protocols_off.includes("nmea0183");
    const twoHeld = inst.protocols_off.includes("nmea2000");
    for (const [g, c] of cards) {
      const sk = !inst.off_signalk.includes(g);
      const zero = !!c.nmea0183 && !inst.off_nmea0183.includes(g);
      const two = !!c.nmea2000 && !inst.off_nmea2000.includes(g);
      if (document.activeElement !== c.signalk) c.signalk.checked = sk;
      if (c.nmea0183 && document.activeElement !== c.nmea0183) c.nmea0183.checked = zero;
      if (c.nmea2000 && document.activeElement !== c.nmea2000) c.nmea2000.checked = two;
      held(c.signalk, skHeld, "Signal K");
      if (c.nmea0183) held(c.nmea0183, zeroHeld, "NMEA 0183");
      if (c.nmea2000) held(c.nmea2000, twoHeld, "NMEA 2000");
      // Dimmed when it goes out nowhere.
      c.card.classList.toggle("off", !(sk && !skHeld) && !(zero && !zeroHeld) && !(two && !twoHeld));
      if (c.derived) showDerived(g, inst.readings, state);
    }
    document.querySelectorAll("#alarm-buttons button").forEach((b) =>
      b.classList.toggle("on", !!inst.alarms[b.dataset.alarm]));
    $("alarm-chips").replaceChildren(...Object.entries(inst.alarms).map(([, a]) =>
      el("span", { class: `chip ${a.state}` }, `${a.message}`)));
    if (Object.keys(inst.alarms).length === 0) {
      $("alarm-chips").append(el("span", { class: "muted", style: "font-size:12px" },
        "No alarms. Raise one above, or push a value past its limit."));
    }
  }

  // The devices asking for access, with Approve and Deny (or Forget, once answered).
  let shownRequests = null;
  function showRequests(sk) {
    const requests = sk.requests.slice().reverse();
    $("sk-requests").replaceChildren(...(requests.length ? requests.map((r) => {
      // The start of its device id, as the app shows it, to tell alike requests apart.
      const who = el("span", { class: "who" }, el("b", {}, r.description || "(no name)"),
        el("span", { class: "muted" }, ` from ${r.address} · ${(r.client_id || "").slice(0, 8)}`));
      const row = el("div", { class: "req" }, el("span", { class: `state ${r.state}` }, r.state), who);
      if (r.state === "PENDING") {
        row.append(
          el("button", { class: "primary", onclick: () => send({ cmd: "approve_access", id: r.id, approve: true }) }, "Approve"),
          el("button", { onclick: () => send({ cmd: "approve_access", id: r.id, approve: false }) }, "Deny"));
      } else {
        row.append(el("button", { class: "remove", title: "Take its access back; it must ask again",
          onclick: () => send({ cmd: "forget_access", id: r.id }) }, "Forget"));
      }
      return row;
    }) : [el("p", { class: "hint" }, sk.security
      ? "None yet. A device that connects will ask here."
      : "Devices connect freely while “Ask before sharing data” is off.")]));
  }

  function showSignalK(state) {
    const sk = state.signalk;
    if (!sk) {
      $("sk-where").textContent = "The Signal K server is off (chartsim was started with --no-signalk).";
      return;
    }
    $("sk-where").innerHTML =
      `Listening on port <b>${sk.port}</b>: <code>ws://${location.hostname}:${sk.port}/signalk/v1/stream</code>. ` +
      `Another device uses this computer's network address. Announced on the network as ` +
      `<b>chartsim</b>, so apps that look for Signal K servers find it. ${sk.deltas_sent.toLocaleString()} deltas sent.`;
    const security = $("sk-security");
    if (document.activeElement !== security) security.checked = sk.security;

    // Rebuilt only when the requests change: rebuilt 5 times a second, a button is replaced
    // between press and release and the click never happens.
    const requestsKey = JSON.stringify([sk.security, sk.requests]);
    if (requestsKey !== shownRequests) {
      shownRequests = requestsKey;
      showRequests(sk);
    }

    $("sk-clients").replaceChildren(...(sk.clients.length ? sk.clients.map((c) =>
      el("div", { class: "req" },
        el("span", { class: "who" }, el("b", {}, c.name || "Anonymous"),
          el("span", { class: "muted" }, ` ${c.address} · ${c.subscriptions.join(", ") || "nothing subscribed"}`)),
        el("span", { class: "muted" }, `${c.deltas.toLocaleString()} deltas`)))
      : [el("p", { class: "hint" }, "Nobody.")]));

    const filter = $("sk-filter").value.trim().toLowerCase();
    const specs = new Map(catalog ? catalog.specs.map((s) => [s.id, s]) : []);
    const entries = Object.entries(state.instruments.sent)
      .filter(([p]) => p && (!filter || p.toLowerCase().includes(filter)))
      // Navigation (position, heading, speed) first, the rest in order.
      .sort(([a], [b]) => (b.startsWith("navigation.") - a.startsWith("navigation.")) || a.localeCompare(b));
    $("sk-data").replaceChildren(...entries.map(([p, v]) => {
      const q = specs.has(p) ? specs.get(p).quantity : pathQuantity.get(p);
      const friendly = p === "navigation.position" && v
        ? `${formatCoord(v.latitude, "N", "S")}\n${formatCoord(v.longitude, "E", "W")}`
        : typeof v === "object" ? "" : format(q === "choice" ? "text" : q, v);
      const raw = typeof v === "number" ? String(Math.round(v * 1e5) / 1e5) : JSON.stringify(v);
      return el("tr", {}, el("td", {}, p), el("td", { class: "v" }, friendly), el("td", { class: "raw" }, raw));
    }));
  }
  // Ships, aids and beacons as the server sends them: one row each.
  function showSignalKShips(state) {
    const rows = state.signalk_ships;
    if (!rows.length) {
      $("sk-ships").replaceChildren(el("tr", {}, el("td", { colspan: 3 }, el("span", { class: "muted" },
        state.ships.length ? "AIS is switched off for Signal K (Instruments tab, “AIS ships”)."
          : "None. Add ships on the Boat & ships tab."))));
      return;
    }
    const deg = (r) => `${Math.round((r * 180 / Math.PI + 360) % 360)}°`;
    $("sk-ships").replaceChildren(...rows.map(([context, values]) => {
      const v = {};
      for (const [p, x] of values) {
        if (p === "") Object.assign(v, x); else v[p] = x;
      }
      const pos = v["navigation.position"];
      const cog = v["navigation.courseOverGroundTrue"];
      const sog = v["navigation.speedOverGround"];
      const motion = [cog !== undefined ? `COG ${deg(cog)}` : "",
        sog !== undefined ? `SOG ${(sog * 3600 / 1852).toFixed(1)} kn` : "",
        v["navigation.state"] || ""].filter(Boolean).join(" · ");
      return el("tr", {},
        el("td", {}, v.name || "", el("small", {}, context)),
        el("td", {}, pos ? `${formatCoord(pos.latitude, "N", "S")} ${formatCoord(pos.longitude, "E", "W")}` : ""),
        el("td", { class: "raw" }, motion));
    }));
  }
  $("sk-security").addEventListener("change", (e) => send({ cmd: "set_security", on: e.target.checked }));

  window.showInstruments = (state) => {
    lastState = state;
    // Badges: alarms up, devices waiting.
    const alarms = Object.keys(state.instruments.alarms).length;
    $("alarm-badge").hidden = alarms === 0;
    $("alarm-badge").textContent = alarms;
    const waiting = state.signalk ? state.signalk.requests.filter((r) => r.state === "PENDING").length : 0;
    $("request-badge").hidden = waiting === 0;
    $("request-badge").textContent = waiting;
    if (tab === "instruments" && catalog) showInstrumentsTab(state);
    if (tab === "signalk") {
      showSignalK(state);
      showSignalKShips(state);
    }
  };

  fetch("/instruments").then((r) => r.json()).then(build)
    .catch((e) => console.error("chartsim: no instrument list", e));
  showTab(tab);
})();
