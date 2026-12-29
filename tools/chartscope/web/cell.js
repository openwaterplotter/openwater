// An ENC cell on the page (src/cell.rs reads it): its objects drawn plainly, listed by class, and
// with their attributes on a click. The names are in s57.js. Loaded after app.js, whose view,
// file list and panels it uses.
"use strict";

/** Shapes are kept from the cell's own corner, this many units to the world's width: a canvas path
 *  has 32-bit numbers, too coarse for a harbor in world coordinates. */
const UNITS = 2 ** 20;
/** Depths are written out while at most this many are on screen. */
const MOST_DEPTHS = 400;

/** The classes that cover a cell with no gaps (S-57's Group 1). Only these are filled: other areas
 *  lie over them and over each other. */
const GROUND = new Set(["DEPARE", "DRGARE", "FLODOC", "HULKES", "LNDARE", "PONTON", "UNSARE"]);

/** The tile layer whose color a class gets: the one the compiler puts it in, so that a cell and its
 *  tiles look alike. */
const CLASS_LAYERS = {
  depare: ["DEPARE", "DRGARE"], lndare: ["LNDARE"], depcnt: ["DEPCNT"], coalne: ["COALNE"], soundg: ["SOUNDG"],
  dangers: ["OBSTRN", "UWTROC", "WRECKS"], lights: ["LIGHTS"],
  marks: ["BOYCAR", "BOYINB", "BOYISD", "BOYLAT", "BOYSAW", "BOYSPP", "BCNCAR", "BCNISD", "BCNLAT", "BCNSAW", "BCNSPP", "DAYMAR"],
  names: ["SEAARE", "LNDRGN", "BUAARE", "LNDMRK"],
  overhead: ["BRIDGE", "CBLOHD", "PIPOHD", "CONVYR", "PYLONS"],
  structures: ["SLCONS", "PONTON", "FLODOC", "HULKES", "CAUSWY", "DAMCON", "GATCON", "DRYDOC", "MORFAC", "PILPNT"],
  areas: ["RESARE", "ACHARE", "ACHBRT", "CBLARE", "PIPARE", "CTNARE", "FAIRWY", "MARCUL", "MIPARE", "DMPGRD", "PRCARE",
    "TSSLPT", "TSEZNE", "TSSBND", "TSELNE", "TSSRON", "ISTZNE", "DWRTPT", "TWRTPT", "FERYRT", "CBLSUB", "PIPSOL"],
};
const CLASS_COLORS = new Map(Object.entries(CLASS_LAYERS).flatMap(([layer, classes]) => classes.map((c) => [c, COLORS[layer]])));

function classColor(acronym) {
  // About the data itself, or groups.
  if (/^[MC]_/.test(acronym)) return "#868e96";
  return CLASS_COLORS.get(acronym) ?? colorOf(acronym);
}

const isCell = (path) => /\.000$/.test(path);
const readable = (date) => (/^\d{8}$/.test(date) ? date.replace(/(....)(..)(..)/, "$1-$2-$3") : date || "not given");
const inWords = (box) => box.map((v) => v.toFixed(5)).join(", ");

/** Reads the cell, or reads it again with or without its updates. */
async function readCell(file) {
  const info = await ask("/cell", { file: file.path, updates: !file.baseOnly });
  const [west, , , north] = info.bounds ?? [0, 0, 0, 0];
  const corner = { x: xOf(west), y: yOf(north) };
  const objects = info.objects.map((o) => ready(o, corner));
  const classes = Map.groupBy(objects, (o) => o.acronym);
  // Underneath first: what covers the cell, then other areas (large ones first), lines, points.
  const rank = (o) => (GROUND.has(o.acronym) && o.kind === "area" ? 0 : ["area", "line", "point"].indexOf(o.kind) + 1);
  const drawn = objects.filter((o) => o.box).sort((a, b) => rank(a) - rank(b) || sizeOf(b) - sizeOf(a));
  file.cell = { corner, objects, classes, drawn };
  file.info = info;
  file.layers = [...classes.keys()].sort();
}

const sizeOf = (o) => (o.box[2] - o.box[0]) * (o.box[3] - o.box[1]);

/** An object with its shape as it's drawn, and the world box around it. */
function ready(o, corner) {
  const box = [Infinity, Infinity, -Infinity, -Infinity];
  const parts = o.parts.map((part) => {
    const out = new Array(part.length);
    for (let i = 0; i < part.length; i += 2) {
      const [x, y] = [xOf(part[i]), yOf(part[i + 1])];
      box[0] = Math.min(box[0], x);
      box[1] = Math.min(box[1], y);
      box[2] = Math.max(box[2], x);
      box[3] = Math.max(box[3], y);
      out[i] = (x - corner.x) * UNITS;
      out[i + 1] = (y - corner.y) * UNITS;
    }
    return out;
  });
  const acronym = classAcronym(o.code);
  // The kinds as touches() knows them.
  const shape = { kind: o.kind === "area" ? "polygon" : o.kind, parts };
  return {
    ...o, acronym, shape, color: classColor(acronym), box: parts.length ? box : null,
    path: o.kind === "line" || o.kind === "area" ? pathOf(shape) : null,
  };
}

const attribute = (o, acronym) => o.attributes.find(([k]) => k === acronym)?.[1];

// ---- drawing ----

/** Sets the canvas to a cell's own units; returns the length of one pixel in them. */
function intoCell(cell, dpr) {
  const scale = TILE_PX * 2 ** view.zoom;
  const k = scale / UNITS;
  g.setTransform(k * dpr, 0, 0, k * dpr,
    (canvas.clientWidth / 2 + (cell.corner.x - view.x) * scale) * dpr,
    (canvas.clientHeight / 2 + (cell.corner.y - view.y) * scale) * dpr);
  return 1 / k;
}

/** The world box on screen, and a little around it. */
function worldOnScreen() {
  const a = worldAt(-10, -10);
  const b = worldAt(canvas.clientWidth + 10, canvas.clientHeight + 10);
  return [a.x, a.y, b.x, b.y];
}
const meet = (a, b) => a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3];

function paintCell(file, dpr) {
  const { cell } = file;
  const seen = worldOnScreen();
  const shown = cell.drawn.filter((o) => !file.hidden.has(o.acronym) && meet(o.box, seen));
  const alpha = g.globalAlpha;
  const px = intoCell(cell, dpr);
  const faded = (o) => ($("fade").checked && o.minz > view.zoom ? 0.15 : 1);
  /** Each sounding on screen: [object, which one]. */
  const depths = [];
  for (const o of shown) {
    g.fillStyle = g.strokeStyle = o.color;
    if (o.path) {
      if (GROUND.has(o.acronym) && o.kind === "area") {
        g.globalAlpha = alpha * faded(o) * 0.3;
        g.fill(o.path, "evenodd");
      }
      g.globalAlpha = alpha * faded(o);
      g.lineWidth = (o.kind === "area" ? 0.6 : 1.3) * px;
      g.stroke(o.path);
      continue;
    }
    g.globalAlpha = alpha * faded(o);
    for (const p of o.shape.parts) {
      for (let i = 0; i < p.length; i += 2) {
        if (!o.depths.length) {
          g.fillRect(p[i] - 2 * px, p[i + 1] - 2 * px, 4 * px, 4 * px);
          continue;
        }
        const at = worldOf(cell, p[i], p[i + 1]);
        if (meet([at.x, at.y, at.x, at.y], seen)) depths.push([o, i / 2, at]);
      }
    }
  }
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  const scale = TILE_PX * 2 ** view.zoom;
  g.font = "11px system-ui, sans-serif";
  g.textAlign = "center";
  g.textBaseline = "middle";
  for (const [o, nth, at] of depths) {
    const x = canvas.clientWidth / 2 + (at.x - view.x) * scale;
    const y = canvas.clientHeight / 2 + (at.y - view.y) * scale;
    g.fillStyle = o.color;
    g.globalAlpha = alpha * faded(o);
    if (depths.length <= MOST_DEPTHS) g.fillText(o.depths[nth], x, y);
    else g.fillRect(x - 1, y - 1, 2, 2);
  }
  g.textAlign = "start";
  g.globalAlpha = alpha;
}

const worldOf = (cell, x, y) => ({ x: cell.corner.x + x / UNITS, y: cell.corner.y + y / UNITS });

// ---- the file's part of the panel on the left ----

function aboutCell() {
  const { info } = active;
  const use = INTENDED_USES[info.intended_use];
  const facts = [
    ["Cell", info.name],
    ["Scale", `1:${info.scale.toLocaleString()}`],
    ["Intended use", use ? `${info.intended_use}, ${use}` : "not given"],
    ["Edition", info.edition],
    ["Update", info.update],
    ["Issued", readable(info.issue_date)],
    ["Depths from", info.sounding_datum],
    ["Heights from", info.vertical_datum],
    ["Has data in", info.coverage ? inWords(info.coverage) : "not given"],
    ["Objects", info.objects.length.toLocaleString()],
    ["In the app's tiles", `zoom ${info.zooms[0]} to ${info.zooms[1]}`],
  ];
  document.querySelector("#cell-facts tbody").replaceChildren(
    ...facts.map(([k, v]) => el("tr", {}, el("td", {}, term(k, CELL_FACTS[k])), el("td", {}, String(v)))));
  $("updates-part").hidden = !info.updates.length;
  $("updates-on").checked = !active.baseOnly;
  document.querySelector("#updates tbody").replaceChildren(
    ...info.updates.map((u) => el("tr", {}, el("td", {}, String(u.number).padStart(3, "0")),
      el("td", { className: u.problem ? "error" : "" }, u.problem ? `Not used: ${u.problem}` : `Issued ${readable(u.date)}`),
      el("td", { className: "muted" }, bytes(u.size)))));
}

$("updates-on").onchange = async () => {
  const file = active;
  file.baseOnly = !$("updates-on").checked;
  file.error = null;
  try {
    await readCell(file);
  } catch (e) {
    file.error = e.message;
    // The map still shows the last read: the checkbox goes back to match it.
    file.baseOnly = !file.baseOnly;
  }
  lit = null;
  listFiles();
  if (file !== active) return draw();
  aboutFile();
  draw();
  inspect();
};

// ---- the panel on the right ----

/** Objects within reach of a place: { object, nth }, nth the sounding meant. Points first, the
 *  nearest one on top, then lines, then areas, small ones before those around them. */
function objectsAt(file, at) {
  const { cell } = file;
  const reach = REACH / (TILE_PX * 2 ** view.zoom);
  const near = [at.x - reach, at.y - reach, at.x + reach, at.y + reach];
  const [x, y] = [(at.x - cell.corner.x) * UNITS, (at.y - cell.corner.y) * UNITS];
  const found = [];
  for (const object of cell.drawn) {
    if (file.hidden.has(object.acronym) || !meet(object.box, near)) continue;
    if (!touches(object.shape, x, y, reach * UNITS)) continue;
    const point = object.kind === "point" ? nearest(object.shape.parts[0], x, y) : null;
    found.push({
      object, nth: object.depths.length ? point.nth : null,
      order: ["point", "line", "area"].indexOf(object.kind), then: point ? point.far : sizeOf(object),
    });
  }
  return found.sort((a, b) => a.order - b.order || a.then - b.then);
}

function nearest(points, x, y) {
  let best = { nth: 0, far: Infinity };
  for (let i = 0; i < points.length / 2; i++) {
    const far = Math.hypot(points[i * 2] - x, points[i * 2 + 1] - y);
    if (far < best.far) best = { nth: i, far };
  }
  return best;
}

function lightObject(object, nth, box) {
  lit = object.box ? { object, nth } : null;
  markLit(box);
}

/** Moves the map to an object that's off the screen. */
function reveal(object) {
  if (!object.box || meet(object.box, worldOnScreen())) return;
  const [x0, y0, x1, y1] = object.box;
  if (x0 === x1 && y0 === y1) Object.assign(view, { x: x0, y: y0 });
  else goTo([lonOf(x0), latOf(y1), lonOf(x1), latOf(y0)]);
}

/** Goes to an object of the cell on the map and shows it in the panel, with nothing clicked. */
function showObject(file, object) {
  clicked = null;
  file.picked = object;
  file.hidden.delete(object.acronym);
  if (object.box) {
    const [x0, y0, x1, y1] = object.box;
    if (x0 === x1 && y0 === y1) {
      // Close enough for it to be drawn solid.
      Object.assign(view, { x: x0, y: y0, zoom: Math.max(file.info.zooms[0] + 2, object.minz ?? 0) });
    } else {
      goTo([lonOf(x0), latOf(y1), lonOf(x1), latOf(y0)]);
      view.zoom = Math.min(view.zoom - 0.6, file.info.zooms[1] + 1);
    }
  }
  listLayers();
  draw();
  inspect();
}

function paintLitObject(dpr) {
  const { object, nth } = lit;
  g.save();
  const px = intoCell(active.cell, dpr);
  outline(object.path ?? rings(nth === null ? object.shape.parts : [object.shape.parts[0].slice(nth * 2, nth * 2 + 2)], px), px);
  g.restore();
}

/** An object in the panel: its name or class, and its attributes when opened. */
function objectBox(object, nth = null, open = false) {
  const named = attribute(object, "OBJNAM");
  const swatch = el("span", { className: "swatch in-line" });
  swatch.style.background = object.color;
  const count = el("span", { className: "count" }, object.acronym);
  const box = el("details", { open }, el("summary", {}, swatch, named || className(object.code), count));
  const fill = () => {
    if (box.childElementCount > 1) return;
    const read = object.class === object.acronym ? "" : object.class
      ? `The app reads this class as ${object.class}, not ${object.acronym}.`
      : "The app doesn't read this class, so it's not in the tiles.";
    if (read) box.append(el("div", { className: "muted" }, read));
    const rows = object.attributes.map(([key, value]) => attributeRow(object, key, value));
    if (nth !== null) rows.unshift(row("(this depth)", `${object.depths[nth]} m`));
    if (named) rows.unshift(row("(class)", className(object.code)));
    rows.push(row("(shape)", shapeOf(object)));
    box.append(el("table", { className: "pairs" }, ...rows));
  };
  const row = (k, v) => el("tr", {}, el("td", {}, term(k, CELL_FACTS[k])), el("td", {}, v));
  if (open) fill();
  box.ontoggle = fill;
  box.firstChild.onclick = () => {
    reveal(object);
    lightObject(object, nth, box);
  };
  return box;
}

function attributeRow(object, key, value) {
  const unread = typeof key === "number";
  const acronym = unread ? ATTRIBUTES[key]?.[0] ?? `Attribute ${key}` : key;
  const name = ATTRIBUTES[unread ? key : ATTRIBUTE_CODES.get(key)]?.[1] ?? "Not in S-57's list";
  const tip = [name + ".", ABOUT[acronym], unread ? "The app keeps it without using it." : ""].filter(Boolean).join(" ");
  const meaning = acronym === "SCAMIN" && object.minz !== null ? `zoom ${object.minz.toFixed(1)}` : meaningOf(acronym, value);
  const cell = el("td", {}, value === "" ? el("span", { className: "muted" }, "unknown") : value);
  if (meaning) cell.append(el("span", { className: "muted" }, ` · ${meaning}`));
  return el("tr", {}, el("td", {}, term(acronym, tip)), cell);
}

function shapeOf(o) {
  const points = o.parts.reduce((n, p) => n + p.length / 2, 0);
  if (o.kind === "none") return "none";
  if (o.depths.length) return `${points.toLocaleString()} soundings`;
  if (o.kind === "point") return `point at ${o.parts[0][1].toFixed(6)}, ${o.parts[0][0].toFixed(6)}`;
  const holes = o.parts.length - 1;
  const more = !holes ? "" : o.kind === "line" ? ` in ${o.parts.length} pieces` : `, ${holes} hole${holes === 1 ? "" : "s"}`;
  return `${o.kind}, ${points.toLocaleString()} vertices${more}`;
}

function inspectCell() {
  const { info, cell } = active;
  const parts = [];
  if (clicked) {
    active.picked = null;
    const here = objectsAt(active, clicked);
    parts.push(
      el("h1", {}, `${latOf(clicked.y).toFixed(5)}, ${lonOf(clicked.x).toFixed(5)}`),
      el("h2", {}, `Under the click (${here.length})`),
      ...here.slice(0, PAGE).map(({ object, nth }, i) => {
        const box = objectBox(object, nth, i === 0);
        if (i === 0) lightObject(object, nth, box);
        return box;
      }));
    if (!here.length) { lit = null; draw(); }
    parts.splice(1, 0, ...aboutNeighbor(active, clicked));
  } else if (active.picked) {
    const box = objectBox(active.picked, null, true);
    lightObject(active.picked, null, box);
    parts.push(el("h2", {}, "Found"), box);
  } else {
    parts.push(el("p", { className: "muted" }, "Click the map to see the objects there."));
  }
  parts.push(el("h2", {}, `In the cell (${info.objects.length.toLocaleString()})`));
  for (const acronym of active.layers) {
    const objects = cell.classes.get(acronym);
    const swatch = el("span", { className: "swatch in-line" });
    swatch.style.background = objects[0].color;
    parts.push(pagedBox([swatch, className(objects[0].code)], objects, (o) => objectBox(o)));
  }
  $("right").replaceChildren(...parts);
  if (clicked) draw();
}
