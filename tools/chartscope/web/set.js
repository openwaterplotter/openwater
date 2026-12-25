// All the ENC cells of a folder together (src/set.rs reads their outlines): which charts lie next to
// each other, which lie over each other, and which one the app uses where, at each zoom. In the
// file list a set counts as one file, whose path is its folder. Loaded after cell.js, whose reading
// and drawing of a cell it uses for what's in the charts.
//
// The app's rule (core/enc/src/compile.rs, compile_with): at each place it uses the most detailed
// chart that covers it and whose first zoom level has come; the coarser ones give way there. Layer by
// layer, though: one the detailed chart shows only later (its SCAMIN) stays the coarser chart's until
// then. This page goes by the first zoom level alone, and says so.
"use strict";

/** By intended use (INTU): the name, and a color. */
const USES = {
  1: ["Overview", "#7048e8"], 2: ["General", "#1c7ed6"], 3: ["Coastal", "#099268"],
  4: ["Approach", "#e67700"], 5: ["Harbor", "#e03131"], 6: ["Berthing", "#a61e4d"],
};
const useOf = (chart) => (USES[chart.intended_use] ?? ["Other"])[0];
const useColor = (chart) => (USES[chart.intended_use] ?? [, "#868e96"])[1];
/** A chart's picture: its water and land, and their names. */
const PICTURE = { water: "#e3eff8", land: "#ecdcae", coast: "#b39a55", waterName: "#33688f", landName: "#6b5a26" };

/** Charts drawn with what's in them: at most this many on screen, and kept once read. */
const MOST_CONTENTS = 12;
const MOST_CONTENTS_KEPT = 30;
/** Charts closer than this are neighbors, in meters: their edges are the same line, but rounded. */
const NEXT_TO = 50;
/** Points along each side of a chart's box when working out how much of it another covers. */
const SAMPLES = 12;
/** A chart's place names are shown once it's this wide or high on screen, in pixels. */
const NAMES_FROM = 220;

const isSet = (path) => !isCell(path) && !/\.mbtiles$/i.test(path);
const chartScale = (chart) => `1:${chart.scale.toLocaleString()}`;

/** Sets asked for, by folder, until they're closed: { charts, unread }, the charts ready to draw. */
const setsRead = new Map();

function askSet(folder) {
  if (!setsRead.has(folder)) {
    const asked = ask("/set", { folder }).then(({ charts, unread }) => ({ charts: charts.map(readyChart), unread }));
    asked.catch(() => setsRead.delete(folder));
    setsRead.set(folder, asked);
  }
  return setsRead.get(folder);
}

async function readSet(file) {
  const { charts, unread } = await askSet(file.path);
  if (!charts.length) throw new Error("There are no ENC cells in this folder that can be read.");
  file.name = "All charts";
  file.set = { charts, unread, selected: null, pointed: null, clicked: null };
  file.info = { size: charts.reduce((sum, c) => sum + c.size, 0) };
  file.layers = [...new Set(file.set.charts.map(useOf))];
}

/** A chart with its outline as it's drawn (in a cell's units, from its corner) and as it's searched. */
function readyChart(chart) {
  const inWorld = (areas) => areas.flat().map((ring) => ring.map((v, i) => (i % 2 ? yOf(v) : xOf(v))));
  const rings = inWorld(chart.coverage);
  const box = [Infinity, Infinity, -Infinity, -Infinity];
  for (const ring of rings) {
    for (let i = 0; i < ring.length; i += 2) {
      box[0] = Math.min(box[0], ring[i]);
      box[1] = Math.min(box[1], ring[i + 1]);
      box[2] = Math.max(box[2], ring[i]);
      box[3] = Math.max(box[3], ring[i + 1]);
    }
  }
  const corner = { x: box[0], y: box[1] };
  const drawn = (rings) => pathOf({ kind: "polygon", parts: rings.map((ring) => ring.map((v, i) => (v - (i % 2 ? corner.y : corner.x)) * UNITS)) });
  const names = chart.names.map((n) => ({ ...n, x: xOf(n.lon), y: yOf(n.lat) }));
  return { ...chart, file: chart.path, rings, box, corner, path: drawn(rings), land: drawn(inWorld(chart.land)), names, samples: null, contents: null };
}

const within = (box, x, y) => box[0] <= x && x <= box[2] && box[1] <= y && y <= box[3];

/** Whether a chart has data at a place. Outlines and holes together: inside an odd number of them. */
function covers(chart, x, y) {
  if (!within(chart.box, x, y)) return false;
  let inside = false;
  for (const ring of chart.rings) {
    for (let i = 2; i < ring.length; i += 2) {
      const [ax, ay, bx, by] = [ring[i - 2], ring[i - 1], ring[i], ring[i + 1]];
      if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) inside = !inside;
    }
  }
  return inside;
}

/** The zoom whose charts are shown: the one chosen in the bar, or the map's. */
const setZoom = () => level ?? Math.floor(view.zoom);
const begun = (chart, z) => chart.zooms[0] <= z;

/** The charts that cover a place, most detailed first. */
const chartsAt = (set, { x, y }) => set.charts.filter((c) => covers(c, x, y)).reverse();

/** The chart the app uses at a place, given those that cover it. */
const usedOf = (stack, z) => stack.find((c) => begun(c, z)) ?? null;

/** Around the charts, without the ocean ones, which go far beyond the rest. */
function boxOfSet(set) {
  const near = set.charts.filter((c) => c.intended_use >= 3);
  const boxes = (near.length ? near : set.charts).map((c) => c.box);
  const [x0, y0] = [0, 1].map((i) => Math.min(...boxes.map((b) => b[i])));
  const [x1, y1] = [2, 3].map((i) => Math.max(...boxes.map((b) => b[i])));
  return [lonOf(x0), latOf(y1), lonOf(x1), latOf(y0)];
}

// ---- how charts relate ----

/** Points spread over a chart, inside its outline. */
function samplesOf(chart) {
  if (chart.samples) return chart.samples;
  const [x0, y0, x1, y1] = chart.box;
  const spread = (n) => {
    const points = [];
    for (let i = 0; i < n * n; i++) {
      const x = x0 + ((x1 - x0) * ((i % n) + 0.5)) / n;
      const y = y0 + ((y1 - y0) * (Math.floor(i / n) + 0.5)) / n;
      if (covers(chart, x, y)) points.push([x, y]);
    }
    return points;
  };
  chart.samples = spread(SAMPLES);
  // A narrow chart that runs across its box: few of them fall inside.
  if (chart.samples.length < SAMPLES) chart.samples = spread(SAMPLES * 4);
  return chart.samples;
}

/** How much of a chart another one covers, from 0 to 1. */
function shareOf(chart, other) {
  if (!meet(chart.box, other.box)) return 0;
  const points = samplesOf(chart);
  return points.length ? points.filter(([x, y]) => covers(other, x, y)).length / points.length : 0;
}

/** Whether two charts' outlines come within a distance, in world units. */
function close(a, b, reach) {
  const grown = [a.box[0] - reach, a.box[1] - reach, a.box[2] + reach, a.box[3] + reach];
  if (!meet(grown, b.box)) return false;
  const corners = (from, to) => from.rings.some((ring) => {
    for (let i = 0; i < ring.length; i += 2) {
      if (touches({ kind: "line", parts: to.rings }, ring[i], ring[i + 1], reach)) return true;
    }
    return false;
  });
  return corners(a, b) || corners(b, a);
}

/** Which way another chart lies, by their middles. */
function wayTo(chart, other) {
  const middle = ({ box }) => [(box[0] + box[2]) / 2, (box[1] + box[3]) / 2];
  const [[ax, ay], [bx, by]] = [middle(chart), middle(other)];
  const eighth = Math.round(Math.atan2(bx - ax, ay - by) / (Math.PI / 4));
  return ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][(eighth + 8) % 8];
}

/** The charts next to one (of the same use), over the same water with less detail, and with more. */
function relativesOf(set, chart) {
  if (chart.relatives) return chart.relatives;
  const reach = NEXT_TO / (40075017 * Math.cos((latOf(chart.box[1]) * Math.PI) / 180));
  const next = [], coarser = [], finer = [];
  for (const other of set.charts) {
    if (other === chart) continue;
    if (other.intended_use === chart.intended_use) {
      if (close(chart, other, reach) || shareOf(chart, other)) next.push({ chart: other, way: wayTo(chart, other), share: shareOf(chart, other) });
    } else if (other.scale > chart.scale) {
      const share = shareOf(chart, other);
      if (share) coarser.unshift({ chart: other, share });
    } else {
      // Of the smaller one: a harbor is next to nothing of an ocean chart.
      const share = shareOf(other, chart);
      if (share) finer.push({ chart: other, share });
    }
  }
  const order = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
  next.sort((a, b) => order.indexOf(a.way) - order.indexOf(b.way) || a.chart.name.localeCompare(b.chart.name));
  chart.relatives = { next, coarser, finer };
  return chart.relatives;
}

// ---- drawing ----

/** Which charts are used on screen, each with the places where: a grid of points over the screen,
 *  kept to the same places while the map moves so the names don't jump. */
function usedOnScreen(charts) {
  const step = 2 ** -Math.floor(Math.log2((TILE_PX * 2 ** view.zoom) / 32));
  const [x0, y0, x1, y1] = worldOnScreen();
  const used = new Map();
  for (let y = Math.ceil(y0 / step) * step; y < y1; y += step) {
    for (let x = Math.ceil(x0 / step) * step; x < x1; x += step) {
      const chart = charts.findLast((c) => covers(c, x, y));
      if (!chart) continue;
      if (!used.has(chart)) used.set(chart, []);
      used.get(chart).push([x, y]);
    }
  }
  return used;
}

/** Draws the set as the app layers it: coarsest first, each chart hiding what's under it. Returns the
 *  words for the note on the map. */
function paintSet(file, dpr) {
  const { set } = file;
  const z = setZoom();
  const seen = worldOnScreen();
  const scale = TILE_PX * 2 ** view.zoom;
  const here = set.charts.filter((c) => !file.hidden.has(useOf(c)) && meet(c.box, seen));
  const drawn = here.filter((c) => begun(c, z));
  const used = usedOnScreen(drawn);
  const wanted = $("contents").checked;
  const contents = wanted && used.size <= MOST_CONTENTS;
  const alpha = g.globalAlpha;
  g.save();
  const large = (c) => Math.max(c.box[2] - c.box[0], c.box[3] - c.box[1]) * scale >= 6;
  const later = here.filter((c) => !begun(c, z) && large(c));
  // Paler, those that come at a closer zoom: seen where no other chart is used yet.
  for (const chart of later) {
    const px = intoCell(chart, dpr);
    g.fillStyle = "#fff";
    g.fill(chart.path, "evenodd");
    g.globalAlpha = alpha * 0.45;
    paintPicture(chart, px);
    g.globalAlpha = alpha;
  }
  for (const chart of drawn) {
    const px = intoCell(chart, dpr);
    const cell = contents && used.has(chart) ? contentsOf(chart) : null;
    if (cell?.cell) {
      g.fillStyle = "#fff";
      g.fill(chart.path, "evenodd");
      g.save();
      g.clip(chart.path, "evenodd");
      paintCell(cell, dpr);
      g.restore();
    } else {
      paintPicture(chart, px);
    }
    g.strokeStyle = useColor(chart);
    g.lineWidth = 1.5 * px;
    g.stroke(chart.path);
  }
  for (const chart of later) {
    const px = intoCell(chart, dpr);
    g.strokeStyle = useColor(chart);
    g.globalAlpha = alpha * 0.6;
    g.lineWidth = px;
    g.setLineDash([3 * px, 3 * px]);
    g.stroke(chart.path);
    g.setLineDash([]);
    g.globalAlpha = alpha;
  }
  if (file === active) paintChosen(set, dpr);
  g.restore();
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  const taken = paintNames(used, scale);
  paintPlaces(used, scale, taken);
  if (file === active && clicked) paintClick(scale);
  const count = `${used.size} chart${used.size === 1 ? "" : "s"} used on screen at zoom ${z}.`;
  if (!wanted) return count;
  if (!contents) return `${count} Zoom in to see their depths and marks (up to ${MOST_CONTENTS} charts).`;
  const problems = [...used.keys()].filter((c) => c.contents?.error).length;
  const reading = [...used.keys()].filter((c) => !c.contents?.cell && !c.contents?.error).length;
  return [count, reading ? `Reading ${reading}…` : "", problems ? `${problems} can't be read.` : ""].filter(Boolean).join(" ");
}

/** A chart's water and land. */
function paintPicture(chart, px) {
  g.fillStyle = PICTURE.water;
  g.fill(chart.path, "evenodd");
  g.fillStyle = PICTURE.land;
  g.fill(chart.land, "evenodd");
  g.strokeStyle = PICTURE.coast;
  g.lineWidth = 0.7 * px;
  g.stroke(chart.land);
}

/** The chosen chart, its neighbors, and the one pointed at in the panel. */
function paintChosen(set, dpr) {
  if (set.selected) {
    g.strokeStyle = g.fillStyle = "#0b6bcb";
    for (const { chart } of relativesOf(set, set.selected).next) {
      const px = intoCell(chart, dpr);
      // Not over all that's in it, whose colors mean something.
      g.globalAlpha = $("contents").checked ? 0 : 0.12;
      g.fill(chart.path, "evenodd");
      g.globalAlpha = 1;
      g.lineWidth = 2 * px;
      g.stroke(chart.path);
    }
    const px = intoCell(set.selected, dpr);
    for (const [color, width] of [["#fff", 8], ["#0b6bcb", 5]]) {
      g.strokeStyle = color;
      g.lineWidth = width * px;
      g.stroke(set.selected.path);
    }
  }
  if (set.pointed) outline(set.pointed.path, intoCell(set.pointed, dpr));
}

/** Charts' names and scales, each where its chart is used, near the middle of that. Returns the
 *  boxes on screen they take up. */
function paintNames(used, scale) {
  g.textAlign = "center";
  g.textBaseline = "middle";
  const taken = [];
  // Those with the most room first.
  for (const [chart, places] of [...used].sort((a, b) => b[1].length - a[1].length)) {
    if (places.length < 3) continue;
    const middle = [0, 1].map((i) => places.reduce((sum, p) => sum + p[i], 0) / places.length);
    const far = (p) => Math.hypot(p[0] - middle[0], p[1] - middle[1]);
    const at = places.reduce((best, p) => (far(p) < far(best) ? p : best));
    const x = canvas.clientWidth / 2 + (at[0] - view.x) * scale;
    const y = canvas.clientHeight / 2 + (at[1] - view.y) * scale;
    const box = [x - 36, y - 15, x + 36, y + 15];
    if (taken.some((t) => meet(t, box))) continue;
    taken.push(box);
    g.fillStyle = "rgba(255,255,255,.88)";
    g.fillRect(box[0], box[1], 72, 30);
    g.fillStyle = useColor(chart);
    g.font = "600 12px system-ui, sans-serif";
    g.fillText(chart.name, x, y - 6);
    g.fillStyle = "#1b1f24";
    g.font = "11px system-ui, sans-serif";
    g.fillText(chartScale(chart), x, y + 8);
  }
  g.textAlign = "start";
  return taken;
}

/** The names of waters, land and towns, each from the chart used there, where there's room. */
function paintPlaces(used, scale, taken) {
  g.font = "italic 12px system-ui, sans-serif";
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.lineJoin = "round";
  g.lineWidth = 3;
  g.strokeStyle = "rgba(255,255,255,.85)";
  const charts = [...used.keys()].sort((a, b) => b.scale - a.scale);
  const written = new Set();
  for (const chart of charts) {
    if (Math.max(chart.box[2] - chart.box[0], chart.box[3] - chart.box[1]) * scale < NAMES_FROM) continue;
    for (const { name, water, x: wx, y: wy } of chart.names) {
      const x = canvas.clientWidth / 2 + (wx - view.x) * scale;
      const y = canvas.clientHeight / 2 + (wy - view.y) * scale;
      if (written.has(name) || x < 0 || y < 0 || x > canvas.clientWidth || y > canvas.clientHeight) continue;
      const half = g.measureText(name).width / 2 + 4;
      const box = [x - half, y - 8, x + half, y + 8];
      if (taken.some((t) => meet(t, box)) || charts.findLast((c) => covers(c, wx, wy)) !== chart) continue;
      taken.push(box);
      written.add(name);
      g.strokeText(name, x, y);
      g.fillStyle = water ? PICTURE.waterName : PICTURE.landName;
      g.fillText(name, x, y);
    }
  }
  g.textAlign = "start";
}

function paintClick(scale) {
  const x = canvas.clientWidth / 2 + (clicked.x - view.x) * scale;
  const y = canvas.clientHeight / 2 + (clicked.y - view.y) * scale;
  const cross = new Path2D();
  cross.moveTo(x - 9, y);
  cross.lineTo(x + 9, y);
  cross.moveTo(x, y - 9);
  cross.lineTo(x, y + 9);
  outline(cross, 1);
}

// ---- around a cell that's looked at by itself ----

/** A cell's name as the set has it. */
const ownName = (file) => file.info.name.replace(/\.000$/, "");

/** Finds the charts around a cell, for paintAround(). Without them the cell is shown alone. */
async function readAround(file) {
  if (file.around || !$("around").checked) return;
  const folder = await folderOfCharts(file).catch(() => null);
  if (!folder) return;
  file.around = (await askSet(folder)).charts;
  if (file === active) { draw(); inspect(); }
}

/** The charts to show around a cell, coarsest first: those of its own use, and under them the
 *  coarser ones for the land further away. */
const isNext = (file, chart) => chart.intended_use === file.info.intended_use;
const chartsAround = (file) => (!$("around").checked ? [] : (file.around ?? [])
  .filter((c) => c.name !== ownName(file) && (isNext(file, c) || c.scale > file.info.scale)));

function paintAround(file, dpr) {
  const seen = worldOnScreen();
  const charts = chartsAround(file).filter((c) => meet(c.box, seen));
  if (!charts.length) return;
  g.save();
  for (const chart of charts) {
    const px = intoCell(chart, dpr);
    g.globalAlpha = 1;
    g.fillStyle = "#fff";
    g.fill(chart.path, "evenodd");
    g.globalAlpha = 0.6;
    paintPicture(chart, px);
    if (!isNext(file, chart)) continue;
    g.globalAlpha = 1;
    g.strokeStyle = useColor(chart);
    g.lineWidth = px;
    g.stroke(chart.path);
  }
  // The cell's own place, for what paintCell() draws there.
  const px = intoCell(file.cell, dpr);
  g.globalAlpha = 1;
  for (const o of file.cell.classes.get("M_COVR") ?? []) {
    if (!o.path || attribute(o, "CATCOV")?.trim() !== "1") continue;
    g.fillStyle = "#fff";
    g.fill(o.path, "evenodd");
    g.strokeStyle = "#0b6bcb";
    g.lineWidth = 5 * px;
    g.stroke(o.path);
  }
  g.restore();
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  // Its own chart counts too, so nothing is written over it.
  const own = file.around.filter((c) => c.name === ownName(file));
  const used = usedOnScreen([...charts, ...own]);
  for (const chart of [...used.keys()]) if (!isNext(file, chart) || own.includes(chart)) used.delete(chart);
  const scale = TILE_PX * 2 ** view.zoom;
  paintPlaces(used, scale, paintNames(used, scale));
}

/** The chart shown at a place beside the cell; none in the cell itself. */
function neighborAt(file, { x, y }) {
  const own = file.around?.find((c) => c.name === ownName(file));
  return own && covers(own, x, y) ? undefined : chartsAround(file).findLast((c) => covers(c, x, y));
}

/** For a click beside the cell: which chart is there, and the way into it. */
function aboutNeighbor(file, at) {
  const chart = neighborAt(file, at);
  if (!chart) return [];
  const inside = el("button", { onclick: () => openFile(chart.file, true) }, "Look inside");
  inside.dataset.tip = `Shows ${chart.name} in place of ${ownName(file)}, with the charts around it. Double-clicking it on the map does the same.`;
  return [
    el("p", {}, `Outside ${ownName(file)}. ${isNext(file, chart) ? "The chart next to it here" : "The most detailed chart here with less detail than this one"} is:`),
    el("h1", {}, chart.name),
    el("p", {}, [chart.title, `${useOf(chart)}, ${chartScale(chart)}`].filter(Boolean).join(" · ")),
    el("div", { className: "row" }, inside),
  ];
}

/** Looks inside the chart under a double-click: a neighbor, or among all charts the one used there. */
canvas.ondblclick = (e) => {
  const at = worldAt(e.offsetX, e.offsetY);
  const chart = active?.cell ? neighborAt(active, at)
    : active?.set ? usedOf(chartsAt(active.set, at), setZoom()) : null;
  if (chart) openFile(chart.file, true);
};

$("around").onchange = () => {
  if (active?.cell) readAround(active);
  draw();
  inspect();
};

/** Charts whose contents were read, the last used at the end. */
let contentsKept = [];

/** What's in a chart, as a file that paintCell() draws; read the first time. */
function contentsOf(chart) {
  if (!chart.contents) {
    const file = { path: chart.file, hidden: new Set() };
    chart.contents = file;
    readCell(file).catch((e) => { file.error = e.message; }).finally(draw);
  }
  contentsKept = [...contentsKept.filter((c) => c !== chart), chart];
  while (contentsKept.length > MOST_CONTENTS_KEPT) contentsKept.shift().contents = null;
  return chart.contents;
}

// ---- the panel on the left ----

/** A row per use, for the list of layers: how many charts, and from which zoom. */
function aboutUse(file, use) {
  const charts = file.set.charts.filter((c) => useOf(c) === use);
  const least = (of) => Math.min(...charts.map(of));
  const [from, to] = [least((c) => c.scale), -least((c) => -c.scale)];
  return {
    color: useColor(charts[0]),
    count: `${charts.length.toLocaleString()} · from zoom ${least((c) => c.zooms[0])}`,
    tip: `${SET_FACTS.uses[charts[0].intended_use] ?? "Of no known use."} ${from === to ? `1:${from.toLocaleString()}` : `1:${from.toLocaleString()} to 1:${to.toLocaleString()}`}. Uncheck to see what's under these charts.`,
  };
}

function aboutSet() {
  $("find").value = "";
  listFound();
  const { unread } = active.set;
  $("unread").replaceChildren(...(unread.length
    ? [pagedBox(["Can't be used"], unread, (u) => el("p", { className: "error" }, `${u.name}: ${u.problem}`))] : []));
}

/** Charts by name or title, as it's typed. */
function listFound() {
  const wanted = $("find").value.trim().toLowerCase();
  const found = !wanted ? [] : active.set.charts.filter((c) => `${c.name} ${c.title ?? ""}`.toLowerCase().includes(wanted)).reverse();
  $("found").replaceChildren(...found.slice(0, 8).map((c) => chartRow(c)),
    ...(found.length > 8 ? [el("p", { className: "muted" }, `and ${(found.length - 8).toLocaleString()} more`)] : []),
    ...(wanted && !found.length ? [el("p", { className: "muted" }, "No chart with that in its name.")] : []));
}
$("find").oninput = listFound;

// ---- the panel on the right ----

/** A chart in a list: pointing at it outlines it on the map, a click chooses it. */
function chartRow(chart, before = "", after = "") {
  const { set } = active;
  const swatch = el("span", { className: "swatch" });
  swatch.style.background = useColor(chart);
  const row = el("button", { className: "chart" },
    ...(before ? [el("span", { className: "way" }, before)] : []), swatch,
    el("span", { className: "grow" }, el("b", {}, chart.name), ` ${chartScale(chart)}`,
      ...(chart.title ? [el("span", { className: "muted title" }, chart.title)] : [])),
    el("span", { className: "muted" }, after));
  row.onpointerenter = () => { set.pointed = chart; draw(); };
  row.onpointerleave = () => { set.pointed = null; draw(); };
  row.onclick = () => chooseChart(chart);
  return row;
}

/** Chooses a chart, and goes there if it's off the screen. */
function chooseChart(chart) {
  Object.assign(active.set, { selected: chart, pointed: null });
  const seen = worldOnScreen();
  if (!meet(chart.box, seen)) goToChart(chart);
  draw();
  inspect();
}

/** The chart with some of what's around it. */
function goToChart(chart) {
  const [x0, y0, x1, y1] = chart.box;
  goTo([lonOf(x0), latOf(y1), lonOf(x1), latOf(y0)]);
  view.zoom = clampZoom(view.zoom - 0.8);
}

/** Which chart is used at each zoom, as a grid: a row for each chart, a column for each zoom. */
function zoomGrid(stack, now) {
  const first = Math.min(...stack.map((c) => c.zooms[0]));
  const last = Math.max(...stack.map((c) => c.zooms[1]));
  const zooms = Array.from({ length: last - first + 1 }, (_, i) => first + i);
  const mark = (e, z) => { if (z === now) e.classList.add("now"); return e; };
  const cell = (chart, z) => {
    const used = usedOf(stack, z) === chart;
    const tiles = begun(chart, z) && z <= chart.zooms[1];
    const box = el("i", { className: used ? (tiles ? "used" : "used larger") : tiles ? "tiles" : "" });
    if (used || tiles) box.style.color = useColor(chart);
    const td = el("td", {}, box);
    td.dataset.tip = `${chart.name} at zoom ${z}: ${used ? (tiles ? "the app uses this one." : "the app uses this one, its last tiles drawn larger.")
      : tiles ? "it has tiles, but a more detailed chart is used here." : begun(chart, z) ? "past its last tiles." : "not yet."}`;
    return mark(td, z);
  };
  const pick = (z) => {
    const b = el("button", { onclick: () => setLevel(level === z ? null : z) }, String(z));
    b.dataset.tip = "Show the charts used at this zoom, whatever the map's zoom is. Click again to follow the map.";
    return mark(el("th", {}, b), z);
  };
  return el("table", { className: "zoom-grid" },
    el("tr", {}, el("th", {}, "Zoom"), ...zooms.map(pick)),
    ...stack.map((c) => {
      const name = el("button", { onclick: () => chooseChart(c) }, c.name);
      name.style.color = useColor(c);
      return el("tr", {}, el("td", {}, name), ...zooms.map((z) => cell(c, z)));
    }));
}

const about = (share) => (share > 0.97 ? "all" : `about ${Math.max(5, Math.round(share * 20) * 5)}%`);

function inspectSet() {
  const { set } = active;
  const z = setZoom();
  const parts = [];
  const stack = clicked ? chartsAt(set, clicked) : [];
  const used = usedOf(stack, z);
  // A new place: its chart is chosen. Not when only the zoom changed.
  if (clicked && set.clicked !== clicked) set.selected = used ?? stack.at(-1) ?? null;
  set.clicked = clicked;
  if (clicked) {
    parts.push(el("h1", {}, `${latOf(clicked.y).toFixed(5)}, ${lonOf(clicked.x).toFixed(5)}`),
      el("p", {}, !stack.length ? "None of these charts covers this place."
        : used ? `At zoom ${z} the app uses ${used.name} here.`
          : `At zoom ${z} none of the charts here has begun. The app draws only the depth areas and land of the coarsest one.`),
      ...(stack.length ? [
        el("h2", {}, term(`Charts here (${stack.length})`, SET_FACTS.here)), zoomGrid(stack, z),
        el("p", { className: "muted legend" }, el("i", { className: "used" }), " used ",
          el("i", { className: "used larger" }), " used, drawn larger ", el("i", { className: "tiles" }), " a more detailed one is used"),
        ...(stack.length > 1 ? [el("p", { className: "muted" }, "Some things stay longer: a coarser chart's depths, buoys and names are kept until the detailed chart shows its own.")] : []),
      ] : []));
  }
  if (set.selected) parts.push(...aboutChart(set, set.selected));
  else if (!clicked) parts.push(el("p", { className: "muted" }, "Click the map to see which charts cover a place, and which one the app uses there."));
  $("right").replaceChildren(...parts);
}

function aboutChart(set, chart) {
  const { next, coarser, finer } = relativesOf(set, chart);
  const go = el("button", { onclick: () => { goToChart(chart); draw(); } }, "Zoom to chart");
  go.dataset.tip = "Moves the map so this whole chart fits in it. All the other charts stay on the map.";
  const inside = el("button", { onclick: () => openFile(chart.file, true) }, "Look inside");
  inside.dataset.tip = "Shows this chart by itself, with everything in it: buoys, depths, land and so on. Click one to read what the chart says about it. To come back, click All charts at the top left. Double-clicking a chart on the map does the same.";
  const facts = [["Scale", chartScale(chart)], ["Intended use", `${chart.intended_use}, ${useOf(chart).toLowerCase()}`],
    ["Edition", `${chart.edition}, update ${chart.update}`], ["In the app's tiles", `zoom ${chart.zooms.join(" to ")}`]];
  const list = (title, tip, items, none, row) => [
    el("h2", {}, term(`${title} (${items.length.toLocaleString()})`, tip)),
    ...(items.length ? items.slice(0, SHOWN).map(row) : [el("p", { className: "muted" }, none)]),
    ...(items.length > SHOWN ? [pagedBox(["The others"], items.slice(SHOWN), row)] : []),
  ];
  return [
    el("h2", {}, "Chosen chart"),
    el("h1", {}, chart.name),
    ...(chart.title ? [el("p", {}, chart.title)] : []),
    el("div", { className: "row", style: "margin-bottom:10px" }, go, inside),
    el("table", { className: "pairs" }, ...facts.map(([k, v]) => el("tr", {}, el("td", {}, term(k, CELL_FACTS[k])), el("td", {}, v)))),
    ...list("Next to it", SET_FACTS.next, next, "No chart of the same use touches it.",
      (r) => chartRow(r.chart, r.way, r.share ? `over ${about(r.share)} of it` : "")),
    ...list("Less detail, same water", SET_FACTS.coarser, coarser, "No coarser chart covers it.",
      (r) => chartRow(r.chart, "", `covers ${about(r.share)}`)),
    ...list("More detail inside it", SET_FACTS.finer, finer, "No more detailed chart here.",
      (r) => chartRow(r.chart, "", r.share > 0.97 ? "" : `${about(r.share)} of it here`)),
  ];
}
/** Charts in each of the panel's lists before "The others". */
const SHOWN = 12;

// ---- getting there ----

/** The folder with a cell's neighbors: the one it's in, or for a cell in a folder of its own the one
 *  above. */
function folderAround(path) {
  const parts = path.split(/[\\/]/);
  const own = parts.at(-1).replace(/\.000$/, "") === parts.at(-2);
  return parts.slice(0, own ? -2 : -1).join(path.includes("\\") ? "\\" : "/");
}

/** The folder of charts to show: the set that's open, the one around a cell, or the app's. None: no
 *  charts on this computer. */
async function folderOfCharts(cell) {
  const open = files.find((f) => f.set);
  if (open) return open.path;
  const folders = [
    ...(cell ? [folderAround(cell.path)] : []),
    ...(await ask("/places")).filter((p) => /ENC cells$/.test(p.name)).map((p) => p.path),
  ];
  for (const folder of folders) {
    // One on its own, such as a cell just downloaded, has nothing around it.
    const found = await askSet(folder).catch(() => null);
    if (found && found.charts.length > 1) return folder;
  }
  return null;
}

/** All charts on the map; from a cell, with that one chosen. */
$("all-charts").onclick = async () => {
  const from = active?.cell ? active : null;
  $("all-charts").disabled = true;
  try {
    const folder = await folderOfCharts(from);
    if (!folder) {
      await $("open").onclick();
      $("dialog-error").textContent = "There are no ENC cells of the app's on this computer yet. Download charts in the app, or open a folder with cells.";
      return;
    }
    const known = files.find((f) => f.path === folder);
    if (known) choose(known);
    else await openFile(folder, true);
    const chart = from && active.set?.charts.find((c) => c.file === from.path || c.name === ownName(from));
    if (!chart) return;
    clicked = null;
    chooseChart(chart);
    goToChart(chart);
  } finally {
    $("all-charts").disabled = false;
  }
};
$("contents").onchange = () => { $("fade-label").hidden = !$("contents").checked; draw(); };
