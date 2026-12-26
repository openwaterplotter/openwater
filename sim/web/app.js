// chartsim web UI: shows the state streamed over /ws and sends commands back
// (sim/src/state.rs has the command and state formats).
"use strict";

const $ = (id) => document.getElementById(id);

// ---- Map: OpenStreetMap with the OpenSeaMap seamark overlay (no API key needed) ----
const map = L.map("map", { zoomControl: true }).setView([47.68425, -122.41002], 13);
L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", {
  maxZoom: 19,
  attribution: '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a> contributors',
}).addTo(map);
L.tileLayer("https://tiles.openseamap.org/seamark/{z}/{x}/{y}.png", {
  maxZoom: 18,
  attribution: 'Seamarks &copy; <a href="https://www.openseamap.org">OpenSeaMap</a>',
}).addTo(map);

// The boat: an arrow pointing along the heading.
const boatIcon = L.divIcon({
  className: "boat",
  iconSize: [28, 28],
  iconAnchor: [14, 14],
  html: '<svg width="28" height="28" viewBox="-14 -14 28 28">' +
        '<path id="boat-shape" d="M0,-13 L8,11 L0,6 L-8,11 Z" ' +
        'style="fill:var(--boat)" stroke="white" stroke-width="1.5"/></svg>',
});
const boat = L.marker([47.68425, -122.41002], { icon: boatIcon, draggable: true }).addTo(map);
let dragging = false;
let centred = false;

// The bow handle: a knob a little way ahead of the boat, on the heading we're steering
// to. Drag it round and the boat turns to follow (it turns at its own pace, see
// sim/src/vessel.rs). The dashed line shows the heading asked for.
const HANDLE_PX = 48;
const handle = L.marker([47.68425, -122.41002], {
  icon: L.divIcon({ className: "bow-handle", iconSize: [22, 22], iconAnchor: [11, 11],
                    html: "<div></div>" }),
  draggable: true,
  keyboard: false,
  title: "Drag to steer",
}).addTo(map);
// Coloured in CSS (.steer-line): SVG attributes can't use CSS variables.
const steerLine = L.polyline([], {
  className: "steer-line", weight: 2, dashArray: "4 4", interactive: false,
}).addTo(map);
let steering = false;
let targetHeading = 270;
let lastSteerSent = 0;

// What the handle steers: our boat (null), or a ship clicked on (its MMSI).
let selected = null;
// The latest state, for the ship being steered.
let latest = null;

function selectedShip() {
  return latest && selected !== null ? latest.ships.find((s) => s.mmsi === selected) : null;
}

// Where the handle sits ahead of: the boat, or the ship being steered.
function anchor() {
  const s = selectedShip();
  return s ? L.latLng(s.lat, s.lon) : boat.getLatLng();
}

// Steer whatever is selected to a heading.
function steerSelected(heading) {
  if (selected === null) send({ cmd: "steer", heading_deg: heading });
  else send({ cmd: "set_ship", mmsi: selected, heading_deg: heading });
}

// Screen bearing from the boat (or ship) to a point, in degrees true. The map is
// north-up and Web Mercator keeps angles, so screen angles are true bearings.
function bearingTo(latlng) {
  const b = map.latLngToContainerPoint(anchor());
  const p = map.latLngToContainerPoint(latlng);
  const deg = (Math.atan2(p.x - b.x, b.y - p.y) * 180) / Math.PI;
  return (deg + 360) % 360;
}

// Put the handle HANDLE_PX ahead of the boat along `heading`. Pixels, not metres, so it
// stays the same size on screen at every zoom.
function placeHandle(heading) {
  const from = anchor();
  const b = map.latLngToContainerPoint(from);
  const r = (heading * Math.PI) / 180;
  const at = map.containerPointToLatLng(
    L.point(b.x + HANDLE_PX * Math.sin(r), b.y - HANDLE_PX * Math.cos(r)));
  handle.setLatLng(at);
  steerLine.setLatLngs([from, at]);
}

// ---- Connection ----
let socket = null;

function send(command) {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify(command));
  }
}

function connect() {
  socket = new WebSocket(`ws://${location.host}/ws`);
  socket.onopen = () => {
    $("status").textContent = "Connected";
    $("status").className = "ok";
  };
  socket.onmessage = (event) => show(JSON.parse(event.data));
  socket.onclose = () => {
    $("status").textContent = "Not connected – is chartsim running? Retrying…";
    $("status").className = "";
    setTimeout(connect, 1000);
  };
}

// ---- Show the state ----
function setUnlessEditing(id, value) {
  const el = $(id);
  if (document.activeElement !== el) el.value = value;
}

function show(state) {
  latest = state;
  const v = state.vessel;
  if (!dragging) boat.setLatLng([v.lat, v.lon]);
  if (!centred) {
    map.setView([v.lat, v.lon], 13);
    centred = true;
  }
  const shape = document.getElementById("boat-shape");
  if (shape) shape.setAttribute("transform", `rotate(${v.heading_deg})`);
  showShips(state.ships);
  if (selected !== null && !selectedShip()) selected = null;
  if (!steering) {
    targetHeading = (selectedShip() || v).target_heading_deg;
    placeHandle(targetHeading);
  }

  setUnlessEditing("heading", Math.round(v.target_heading_deg) % 360);
  setUnlessEditing("heading-n", Math.round(v.target_heading_deg) % 360);
  setUnlessEditing("speed", v.sog_knots.toFixed(1));
  setUnlessEditing("speed-n", v.sog_knots.toFixed(1));
  setUnlessEditing("variation", state.variation_deg.toFixed(1));

  $("lat").textContent = formatCoord(v.lat, "N", "S");
  $("lon").textContent = formatCoord(v.lon, "E", "W");
  $("heading-now").textContent = `${v.heading_deg.toFixed(1)}°`;
  const rot = v.rate_of_turn_dps;
  $("rot").textContent = Math.abs(rot) < 0.05 ? "steady"
    : `${Math.abs(rot).toFixed(1)}°/s to ${rot > 0 ? "starboard" : "port"}`;
  for (const [prefix, s] of [["", state.stats], ["n2k-", state.n2k_stats]]) {
    $(prefix + "tcp-clients").textContent = s.tcp_clients;
    $(prefix + "tcp-lines").textContent = s.tcp_lines.toLocaleString();
    $(prefix + "udp-lines").textContent = s.udp_lines.toLocaleString();
    $(prefix + "udp-errors").textContent = s.udp_errors.toLocaleString();
  }
  showReplays(state.replays);
  $("sentences").textContent = state.sentences.join("\n");
  showAis(state);
  showSending(state.instruments.protocols_off);
  // The Instruments and Signal K tabs (instruments.js).
  if (window.showInstruments) window.showInstruments(state);
}

// The "Sending" row: each protocol on or off as a whole.
document.querySelectorAll("#sending input[data-protocol]").forEach((input) =>
  input.addEventListener("change", () =>
    send({ cmd: "set_protocol", protocol: input.dataset.protocol, on: input.checked })));

function showSending(off) {
  let someOff = false;
  for (const input of document.querySelectorAll("#sending input[data-protocol]")) {
    const on = !off.includes(input.dataset.protocol);
    if (document.activeElement !== input) input.checked = on;
    someOff ||= !on;
  }
  $("sending").classList.toggle("some-off", someOff);
}

// One row per recording played on its own port (--replay file@port).
function showReplays(replays) {
  $("replays-section").hidden = replays.length === 0;
  const list = $("replays");
  list.replaceChildren();
  for (const r of replays) {
    const dt = document.createElement("dt");
    dt.textContent = `${r.file} → TCP ${r.port}`;
    const dd = document.createElement("dd");
    const loops = r.loops ? `, played ${r.loops}×` : "";
    dd.textContent = `${r.tcp_clients} clients, ${r.tcp_lines.toLocaleString()} lines${loops}`;
    list.append(dt, dd);
  }
}

// The NMEA 0183 tab's AIS table: each ship's latest sentences, freshest first.
function showAis(state) {
  if ($("tab-nmea").hidden) return;
  const i = state.instruments;
  $("ais-off").hidden = !i.off_nmea0183.includes("ships") && !i.protocols_off.includes("nmea0183");
  const ships = state.ships.filter((s) => s.ais_age_s !== null)
    .sort((a, b) => a.ais_age_s - b.ais_age_s);
  const cell = (...c) => { const td = document.createElement("td"); td.append(...c); return td; };
  const small = (t) => { const e = document.createElement("small"); e.textContent = t; return e; };
  $("ais-data").replaceChildren(...ships.map((s) => {
    const tr = document.createElement("tr");
    const lines = cell(s.ais_lines.join("\n"));
    lines.style.whiteSpace = "pre-wrap";
    tr.append(cell(s.name, small(`MMSI ${s.mmsi}`)), cell(`${Math.round(s.ais_age_s)} s ago`), lines);
    return tr;
  }));
}

// 37.8125 → "37° 48.750′ N"
function formatCoord(value, pos, neg) {
  const abs = Math.abs(value);
  const deg = Math.floor(abs);
  const min = (abs - deg) * 60;
  return `${deg}° ${min.toFixed(3)}′ ${value < 0 ? neg : pos}`;
}

// ---- Ships (AIS): a green triangle on the map and a card in the list for each ----
const SHIP_TYPES = [
  [70, "Cargo"], [80, "Tanker"], [60, "Passenger / ferry"], [52, "Tug"],
  [30, "Fishing"], [36, "Sailing"], [37, "Pleasure"],
];
const STATUSES = [["under_way", "Under way"], ["at_anchor", "At anchor"], ["moored", "Moored"]];
// Aids to navigation (AIS type 21; ITU-R M.1371 table 72), floating marks as the US lays them.
const AID_TYPES = [
  [28, "Isolated danger"], [30, "Special mark"], [29, "Safe water"], [20, "North cardinal"],
  [21, "East cardinal"], [22, "South cardinal"], [23, "West cardinal"], [24, "Port hand (green)"],
  [25, "Starboard hand (red)"], [5, "Light"],
];
// Rescue beacons (AIS-SART, crew overboard, EPIRB): told apart by their MMSI's first digits.
const BEACON_KINDS = [["mob", "Crew overboard beacon"], ["sart", "Life raft beacon (AIS-SART)"],
                      ["epirb", "Distress beacon (EPIRB)"]];
// MMSI → { marker, card, dragging }
const shipViews = new Map();
// What the next click on the map adds: "ship", "aid" or nothing.
let adding = null;
// Ships there before "Add ship", so the new one can be selected when it shows up.
let shipsBeforeAdd = null;

function options(list, value) {
  return list.map(([v, text]) =>
    `<option value="${v}"${String(v) === String(value) ? " selected" : ""}>${text}</option>`).join("");
}

function select(mmsi) {
  selected = mmsi;
  for (const [m, view] of shipViews) {
    view.card.classList.toggle("selected", m === mmsi);
    view.marker.getElement()?.classList.toggle("selected", m === mmsi);
  }
  if (!steering) {
    targetHeading = (selectedShip() || latest.vessel).target_heading_deg;
    placeHandle(targetHeading);
  }
}

function newShipView(s) {
  const aid = s.aton !== null && s.aton !== undefined;
  const beacon = s.beacon || null;
  const marker = L.marker([s.lat, s.lon], {
    // An aid: a magenta ring, as charts draw an AIS station. A beacon: a red circle with a
    // cross, the AIS-SART symbol.
    icon: aid
      ? L.divIcon({ className: "aid", iconSize: [20, 20], iconAnchor: [10, 10], html: "<div></div>" })
      : beacon
      ? L.divIcon({ className: "beacon", iconSize: [22, 22], iconAnchor: [11, 11],
                    html: '<svg width="22" height="22" viewBox="-11 -11 22 22"><circle r="9"/>' +
                          '<path d="M-6,-6 L6,6 M6,-6 L-6,6"/></svg>' })
      : L.divIcon({
          className: "ship",
          iconSize: [22, 22],
          iconAnchor: [11, 11],
          html: '<svg width="22" height="22" viewBox="-11 -11 22 22">' +
                `<path id="ship-${s.mmsi}" d="M0,-11 L6,9 L0,5 L-6,9 Z"/></svg>`,
        }),
    draggable: true,
    title: aid ? "Drag to move it" : "Click to steer it; drag to move it",
  }).addTo(map);
  marker.bindTooltip("", { permanent: true, direction: "right", className: "ship-name", offset: [8, 0] });
  const view = { marker, dragging: false, aid, beacon };
  // An aid or a beacon isn't steered: clicking it leaves the handle where it is.
  const steerable = !aid && !beacon;
  marker.on("click", () => { if (steerable) select(s.mmsi); });
  marker.on("dragstart", () => { view.dragging = true; if (steerable) select(s.mmsi); });
  marker.on("drag", () => { if (selected === s.mmsi) placeHandle(targetHeading); });
  marker.on("dragend", () => {
    view.dragging = false;
    const p = marker.getLatLng();
    send({ cmd: "place_ship", mmsi: s.mmsi, lat: p.lat, lon: p.lng });
  });

  const card = document.createElement("div");
  card.className = "card";
  const set = (fields) => send({ cmd: "set_ship", mmsi: s.mmsi, ...fields });
  if (aid) {
    card.innerHTML = `
      <div class="row"><input type="text" class="name" maxlength="20" title="Name (AIS: 20 letters, capitals)">
        <button class="remove" title="Remove this aid">✕</button></div>
      <div class="row"><select class="aton">${options(AID_TYPES, s.aton)}</select>
        <span><input type="checkbox" class="virtual"> Virtual (nothing really there)</span></div>
      <div class="mmsi">Aid to navigation · MMSI ${s.mmsi}</div>`;
    card.querySelector(".name").addEventListener("change", (e) => set({ name: e.target.value }));
    card.querySelector(".aton").addEventListener("change", (e) => set({ aton: parseInt(e.target.value, 10) }));
    card.querySelector(".virtual").addEventListener("change", (e) => set({ virtual_aid: e.target.checked }));
    card.querySelector(".remove").addEventListener("click", () => send({ cmd: "remove_ship", mmsi: s.mmsi }));
    $("ships").append(card);
    view.card = card;
    return view;
  }
  if (beacon) {
    const kind = (BEACON_KINDS.find(([k]) => k === beacon) || [beacon, beacon])[1];
    card.classList.add("beacon-card");
    card.innerHTML = `
      <div class="row"><input type="text" class="name" maxlength="20" title="Name, for this page">
        <button class="remove" title="Remove this beacon">✕</button></div>
      <div class="row">Drifts <input type="number" class="heading" min="0" max="359" step="1">°T
        <input type="number" class="speed" min="0" max="5" step="0.1"> kn</div>
      <label class="row" title="As its test button: status 15 and a TEST message, which a plotter shows without sounding the alarm"><input type="checkbox" class="test"> Test mode</label>
      <div class="mmsi" title="A position and a safety message (ACTIVE or TEST) a minute">${kind} · ${s.mmsi}</div>`;
    const q = (c) => card.querySelector(c);
    q(".name").addEventListener("change", (e) => set({ name: e.target.value }));
    q(".heading").addEventListener("change", (e) => {
      const h = parseFloat(e.target.value);
      if (!Number.isNaN(h)) set({ heading_deg: h });
    });
    q(".speed").addEventListener("change", (e) => {
      const k = parseFloat(e.target.value);
      if (!Number.isNaN(k)) set({ sog_knots: k });
    });
    q(".test").addEventListener("change", (e) => set({ beacon_test: e.target.checked }));
    q(".remove").addEventListener("click", () => send({ cmd: "remove_ship", mmsi: s.mmsi }));
    $("ships").append(card);
    view.card = card;
    return view;
  }
  card.innerHTML = `
    <div class="row"><input type="text" class="name" maxlength="20" title="Name (AIS: 20 letters, capitals)">
      <button class="remove" title="Remove this ship">✕</button></div>
    <div class="row"><select class="type">${options(SHIP_TYPES, s.ship_type)}</select>
      <select class="class">${options([["A", "Class A"], ["B", "Class B"]], s.class)}</select></div>
    <div class="row"><select class="status">${options(STATUSES, s.status)}</select></div>
    <div class="row">Steer <input type="number" class="heading" min="0" max="359" step="1">°T
      <input type="number" class="speed" min="0" max="50" step="0.5"> kn</div>
    <div class="row"><button class="aim primary" title="Put it on a collision course with my boat">Head for me</button> in
      <input type="number" class="minutes" min="1" max="360" step="1" value="10"> min</div>
    <div class="mmsi">MMSI ${s.mmsi}</div>`;
  const q = (c) => card.querySelector(c);
  card.addEventListener("click", () => select(s.mmsi));
  q(".name").addEventListener("change", (e) => set({ name: e.target.value }));
  q(".type").addEventListener("change", (e) => set({ ship_type: parseInt(e.target.value, 10) }));
  q(".class").addEventListener("change", (e) => set({ class: e.target.value }));
  q(".status").addEventListener("change", (e) => set({ status: e.target.value }));
  q(".heading").addEventListener("change", (e) => {
    const h = parseFloat(e.target.value);
    if (!Number.isNaN(h)) set({ heading_deg: h });
  });
  q(".speed").addEventListener("change", (e) => {
    const k = parseFloat(e.target.value);
    if (!Number.isNaN(k)) set({ sog_knots: k });
  });
  q(".aim").addEventListener("click", () => {
    const minutes = parseFloat(q(".minutes").value);
    if (!Number.isNaN(minutes)) send({ cmd: "aim_ship", mmsi: s.mmsi, minutes });
  });
  q(".remove").addEventListener("click", (e) => {
    e.stopPropagation();
    send({ cmd: "remove_ship", mmsi: s.mmsi });
  });
  $("ships").append(card);
  view.card = card;
  return view;
}

function showShips(ships) {
  const seen = new Set();
  for (const s of ships) {
    seen.add(s.mmsi);
    let view = shipViews.get(s.mmsi);
    if (!view) {
      view = newShipView(s);
      shipViews.set(s.mmsi, view);
    }
    if (!view.dragging) view.marker.setLatLng([s.lat, s.lon]);
    const q = (c) => view.card.querySelector(c);
    if (view.aid) {
      view.marker.setTooltipContent(s.virtual_aid ? `${s.name} (V-AIS)` : s.name);
      if (document.activeElement !== q(".name")) q(".name").value = s.name;
      if (document.activeElement !== q(".aton")) q(".aton").value = s.aton;
      q(".virtual").checked = s.virtual_aid;
      continue;
    }
    if (view.beacon) {
      view.marker.setTooltipContent(s.name);
      for (const [c, value] of [[".name", s.name], [".heading", Math.round(s.target_heading_deg) % 360],
                                [".speed", s.sog_knots.toFixed(1)]]) {
        if (document.activeElement !== q(c)) q(c).value = value;
      }
      q(".test").checked = !!s.beacon_test;
      continue;
    }
    document.getElementById(`ship-${s.mmsi}`)?.setAttribute("transform", `rotate(${s.heading_deg})`);
    view.marker.setTooltipContent(`${s.name} · ${s.sog_knots.toFixed(1)} kn`);
    for (const [c, value] of [[".name", s.name], [".type", s.ship_type], [".class", s.class],
                              [".status", s.status],
                              [".heading", Math.round(s.target_heading_deg) % 360],
                              [".speed", s.sog_knots.toFixed(1)]]) {
      if (document.activeElement !== q(c)) q(c).value = value;
    }
  }
  for (const [mmsi, view] of shipViews) {
    if (!seen.has(mmsi)) {
      view.marker.remove();
      view.card.remove();
      shipViews.delete(mmsi);
    }
  }
  // The ship just added: select it, ready to steer.
  if (shipsBeforeAdd) {
    const added = ships.find((s) => !shipsBeforeAdd.has(s.mmsi));
    if (added) {
      shipsBeforeAdd = null;
      select(added.mmsi);
    }
  }
}

// "Add ship" and "Add aid": the next click on the map puts it there (again: never mind).
function startAdding(what) {
  adding = adding === what ? null : what;
  $("add-ship").classList.toggle("on", adding === "ship");
  $("add-ship").textContent = adding === "ship" ? "Click the map…" : "Add ship";
  $("add-aid").classList.toggle("on", adding === "aid");
  $("add-aid").textContent = adding === "aid" ? "Click the map…" : "Add aid";
  $("add-beacon").classList.toggle("on", adding === "beacon");
  $("add-beacon").textContent = adding === "beacon" ? "Click the map…" : "Add beacon";
}
$("beacon-kind").innerHTML = options(BEACON_KINDS, "mob");
$("add-beacon").addEventListener("click", () => startAdding("beacon"));
$("add-ship").addEventListener("click", () => startAdding("ship"));
$("add-aid").addEventListener("click", () => startAdding("aid"));

$("save-scenario").addEventListener("click", async () => {
  const text = await (await fetch("/scenario")).text();
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  a.download = "scenario.json";
  a.click();
  URL.revokeObjectURL(a.href);
});
$("load-scenario").addEventListener("click", () => $("scenario-file").click());
$("scenario-file").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const scenario = JSON.parse(await file.text());
    send({ cmd: "load_scenario", ...scenario });
    centred = false; // go to where it is
  } catch (err) {
    alert(`${file.name} isn't a scenario: ${err.message}`);
  }
});

// ---- Commands ----
map.on("click", (e) => {
  if (adding === "beacon") {
    // Drifting slowly downwind, as a person in the water or a raft does.
    send({ cmd: "add_ship", lat: e.latlng.lat, lon: e.latlng.lng, beacon: $("beacon-kind").value,
           heading_deg: 30, sog_knots: 0.5 });
    startAdding(null);
    return;
  }
  if (adding === "aid") {
    // A virtual isolated danger mark: what's laid over a new wreck.
    send({ cmd: "add_ship", lat: e.latlng.lat, lon: e.latlng.lng, aton: 28, virtual_aid: true });
    startAdding(null);
    return;
  }
  if (adding === "ship") {
    // Pointing at our boat, at 8 knots: something to see straight away.
    const b = map.latLngToContainerPoint(boat.getLatLng());
    const p = map.latLngToContainerPoint(e.latlng);
    const heading = ((Math.atan2(b.x - p.x, p.y - b.y) * 180) / Math.PI + 360) % 360;
    shipsBeforeAdd = new Set(shipViews.keys());
    send({ cmd: "add_ship", lat: e.latlng.lat, lon: e.latlng.lng,
           heading_deg: Math.round(heading), sog_knots: 8 });
    startAdding(null);
    return;
  }
  boat.setLatLng(e.latlng);
  send({ cmd: "place", lat: e.latlng.lat, lon: e.latlng.lng });
});
boat.on("click", () => select(null));
boat.on("dragstart", () => { dragging = true; });
boat.on("drag", () => placeHandle(targetHeading));
boat.on("dragend", () => {
  dragging = false;
  const p = boat.getLatLng();
  send({ cmd: "place", lat: p.lat, lon: p.lng });
});

handle.on("dragstart", () => { steering = true; });
handle.on("drag", () => {
  targetHeading = Math.round(bearingTo(handle.getLatLng())) % 360;
  steerLine.setLatLngs([anchor(), handle.getLatLng()]);
  // Steer live while dragging, but no more than 10 times a second.
  const now = performance.now();
  if (now - lastSteerSent > 100) {
    steerSelected(targetHeading);
    lastSteerSent = now;
  }
});
handle.on("dragend", () => {
  steering = false;
  steerSelected(targetHeading);
  placeHandle(targetHeading); // snap back to its spot ahead of the bow
});
// Keep the handle the same distance from the boat on screen as the map moves.
map.on("zoom move", () => { if (!steering) placeHandle(targetHeading); });

// A slider and its number box stay in step, and either one steers.
function pair(rangeId, numberId, toCommand) {
  for (const id of [rangeId, numberId]) {
    $(id).addEventListener("input", (e) => {
      const value = parseFloat(e.target.value);
      if (Number.isNaN(value)) return;
      $(id === rangeId ? numberId : rangeId).value = e.target.value;
      send(toCommand(value));
    });
  }
}
pair("heading", "heading-n", (h) => ({ cmd: "steer", heading_deg: h }));
pair("speed", "speed-n", (s) => ({ cmd: "steer", sog_knots: s }));
$("variation").addEventListener("change", (e) => {
  const value = parseFloat(e.target.value);
  if (!Number.isNaN(value)) send({ cmd: "set_variation", variation_deg: value });
});

connect();
