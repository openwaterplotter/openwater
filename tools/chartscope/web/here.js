// "Charts here", at the top of the panel on the right: every chart over one place, the most detailed
// first, and which one the app uses at each zoom. A click on one shows it on top of the others
// (set.raised, paintSet() in set.js), a double-click looks inside it, both with the map left where it
// is. The same list with a cell on the map. Loaded after set.js, whose charts and rules it uses.
"use strict";

/** The cell opened from the list last: closed once another is, or each would stay among the files. */
let steppedInto = null;
/** What the list now shows, so it's only made again when that changes: it follows the map. */
let hereShown = "";

/** The charts of the map, and the one that's chosen or looked inside. Null: no other charts known. */
function chartsKnown() {
  if (active?.set) return { charts: active.set.charts, mine: active.set.selected };
  if (!active?.cell || !active.around) return null;
  return { charts: active.around, mine: active.around.find((c) => c.name === ownName(active)) };
}

function paintHere() {
  const known = chartsKnown();
  const z = setZoom();
  const stack = known ? chartsAt(known, clicked ?? view) : [];
  const simple = Boolean(active?.set) && !active.set.detailed;
  const now = JSON.stringify([active?.path, Boolean(known), z, level, clicked, simple, known?.mine?.name, stack.map((c) => c.name)]);
  if (now === hereShown) return;
  hereShown = now;
  $("here").replaceChildren(...(known ? aboutHere(stack, known.mine, z, simple) : active?.cell && clicked ? [whereHeading()] : []));
}

const whereHeading = () => el("h1", {}, clicked ? `${latOf(clicked.y).toFixed(5)}, ${lonOf(clicked.x).toFixed(5)}` : "Middle of the map");

function aboutHere(stack, mine, z, simple) {
  // Of a fixed height down to the list: a row mustn't move between the clicks of a double-click.
  const parts = [
    whereHeading(),
    el("h2", {}, term(`Charts here (${stack.length})`, SET_FACTS.here)),
  ];
  if (!stack.length) return [...parts, el("p", { className: "muted" }, "None of these charts covers this place.")];
  const used = usedOf(stack, z);
  const next = stack.findLast((c) => !begun(c, z));
  parts.push(zoomGrid(stack, mine, z),
    el("p", { className: "muted legend" }, el("i", { className: "used" }), " used ",
      el("i", { className: "used larger" }), " used, drawn larger ", el("i", { className: "tiles" }), " a more detailed one is used"),
    el("p", { className: "muted" }, active.set ? "Click a chart to show it on top. Double-click to look inside it. The map stays where it is."
      : "Double-click a chart to look inside it. The map stays where it is."));
  if (active.set && stack.includes(mine) && simple) {
    parts.push(el("p", { className: "notice" }, el("b", {}, `${mine.name} is a simple picture here: `),
      "only its land and names. To see its depths, buoys and the rest, double-click it in the list, or check Depths and marks."));
  }
  parts.push(el("p", {}, used ? `At zoom ${z} the app uses ${used.name} here.${next ? ` ${next.name} takes over at zoom ${next.zooms[0]}.` : ""}`
    : `At zoom ${z} none of the charts here has begun. The app draws only the depth areas and land of the coarsest one.`));
  return parts;
}

/** Which chart is used at each zoom, as a grid: a row for each chart, a column for each zoom. */
function zoomGrid(stack, mine, now) {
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
    // A cell is drawn whole at every zoom.
    if (!active.set) return mark(el("th", {}, String(z)), z);
    const b = el("button", { onclick: () => setLevel(level === z ? null : z) }, String(z));
    b.dataset.tip = "Show the charts used at this zoom, whatever the map's zoom is. Click again to follow the map.";
    return mark(el("th", {}, b), z);
  };
  const row = (c) => {
    const name = el("button", {}, c.name);
    name.style.color = useColor(c);
    const tr = el("tr", { className: c === mine ? "on" : "" },
      el("td", {}, name, el("span", { className: "muted" }, chartScale(c))), ...zooms.map((z) => cell(c, z)));
    const point = (at) => { if (active) { (active.set ?? active).pointed = at; draw(); } };
    tr.onpointerenter = () => point(c);
    tr.onpointerleave = () => point(null);
    // By the count of clicks: the first one of a double-click can make the row again. From the
    // keyboard the count is 0.
    tr.onclick = (e) => {
      if (e.detail === 2 || (!active.set && e.detail === 0)) lookInside(c);
      else if (active.set && e.detail < 2) showOnTop(c, c === usedOf(stack, now));
    };
    return tr;
  };
  return el("table", { className: "zoom-grid" }, el("tr", {}, el("th", {}, "Zoom"), ...zooms.map(pick)), ...stack.map(row));
}

/** Among all charts: the chart, and with it the others of its use, over the rest. For the one the app
 *  uses, the map as the app has it. The map isn't moved, also when the chart isn't on screen. */
function showOnTop(chart, used) {
  Object.assign(active.set, { raised: used ? null : useOf(chart), selected: chart, pointed: null });
  if (active.hidden.delete(useOf(chart))) listLayers();
  draw();
  inspect();
}

/** Looks inside a chart with the map left where it is. */
async function lookInside(chart) {
  if (active.cell && chart.name === ownName(active)) return;
  (active.set ?? active).pointed = null;
  const known = files.some((f) => f.path === chart.file);
  await openFile(chart.file, true, true);
  const file = files.find((f) => f.path === chart.file);
  // Another was chosen meanwhile, or it can't be read, which the list of files says.
  if (!file?.cell || file !== active) return;
  if (steppedInto && steppedInto !== file && files.includes(steppedInto)) closeFile(steppedInto);
  steppedInto = known ? steppedInto === file ? file : null : file;
}
