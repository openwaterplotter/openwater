// chartscope's page: draws tiles on a canvas the way the file has them (their raw shapes, without
// the app's symbols), and lists what's in the clicked one. ENC cells are in cell.js and all of a
// folder's together in set.js, on the same map; the Open dialog is in open.js. The requests it makes are in src/web.rs; the explanations and
// the tour in learn.js.
//
// Positions are "world" coordinates: Web Mercator, 0 to 1 from the west and from the north. A zoom
// is MapLibre's, whose tiles are 512 pixels wide, so the map's zoom here is the app's.
"use strict";

const TILE_PX = 512;
/** More tiles than this on screen: a coarser level's are drawn in their place. */
const MOST_DRAWN = 150;
/** Tiles' sizes, in a color that isn't water's or land's. */
const SIZE_COLOR = "#7048e8";
/** Tiles kept per file, read ones and missing ones. */
const MOST_KEPT = 600;
/** How far from a point or a line a click still finds it, in pixels. */
const REACH = 8;
/** Features listed at a time in the panel. */
const PAGE = 100;

/** Our compiler's layers (enc::portrayal::Layer), in colors that tell them apart. */
const COLORS = {
  under: "#9db8c9", depare: "#4a90c4", lndare: "#c9a227", depcnt: "#5b7fa6", coalne: "#3d3d3d",
  streams: "#1098ad",
  soundg: "#1f5f99", dangers: "#d6336c", marks: "#2b8a3e", lights: "#ae3ec9", names: "#495057",
  overhead: "#e8590c", "overhead-label": "#f08c00", structures: "#8d6748", areas: "#c2255c",
  "areas-label": "#e64980",
  // The tour's world map (src/sample.rs).
  land: "#c9a227", lakes: "#4a90c4", cities: "#c92a2a",
};

const $ = (id) => document.getElementById(id);
const canvas = $("canvas");
const g = canvas.getContext("2d");

const view = { x: 0.5, y: 0.5, zoom: 1 };
/** Open files, in the list's order. */
let files = [];
let active = null;
/** The level chosen in the bar, or null to follow the map's zoom. */
let level = null;
/** Where the map was clicked; the tile and the features there follow the level. */
let clicked = null;
/** The feature outlined on the map: { tile, layer, feature }. */
let lit = null;

// ---- small helpers ----

/** An element with its children. Text always goes in as text: file contents are never HTML. */
function el(tag, props = {}, ...children) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...children);
  return e;
}

async function ask(path, params = {}, method = "GET") {
  const query = new URLSearchParams(params);
  const r = await fetch(`${path}?${query}`, { method });
  if (r.status === 404) return null;
  if (!r.ok) throw new Error(await r.text());
  return r.json();
}

function bytes(n) {
  if (n < 1000) return `${n} B`;
  if (n < 1e6) return `${(n / 1e3).toFixed(n < 1e4 ? 1 : 0)} KB`;
  return n < 1e9 ? `${(n / 1e6).toFixed(1)} MB` : `${(n / 1e9).toFixed(2)} GB`;
}

/** How much ground a pixel covers at the middle of the map: the equator's length over the world's
 *  width in pixels, less toward the poles, where Mercator stretches. */
function pixelSize() {
  const m = (40075017 * Math.cos((latOf(view.y) * Math.PI) / 180)) / (TILE_PX * 2 ** view.zoom);
  return m >= 1000 ? `${Math.round(m / 1000)} km` : m >= 10 ? `${Math.round(m)} m` : `${m.toFixed(m >= 1 ? 1 : 2)} m`;
}

const lonOf = (x) => x * 360 - 180;
const latOf = (y) => (Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180) / Math.PI;
const xOf = (lon) => (lon + 180) / 360;
function yOf(lat) {
  const s = Math.sin((Math.max(-85.0511, Math.min(85.0511, lat)) * Math.PI) / 180);
  return 0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI);
}

function colorOf(layer) {
  if (COLORS[layer]) return COLORS[layer];
  let h = 0;
  for (const c of layer) h = (h * 31 + c.codePointAt(0)) % 360;
  return `hsl(${h} 65% 38%)`;
}

// ---- files ----

/** `show`: in place of the file on the map; else only added to the list when there's one already.
 *  `stay`: with the map left where it is. */
async function openFile(path, show = false, stay = false) {
  const known = files.find((f) => f.path === path);
  if (known) return choose(known, show && !stay);
  const file = {
    path, name: path.split(/[\\/]/).pop(), info: null, error: null, shown: false, opacity: 1,
    tiles: new Map(), hidden: new Set(), layers: [], sizes: null,
  };
  files.push(file);
  remember();
  listFiles();
  try {
    if (isCell(path)) {
      await readCell(file);
      readAround(file);
    } else if (isSet(path)) {
      await readSet(file);
    } else {
      file.info = await ask("/info", { file: path });
      file.layers = declaredLayers(file.info);
    }
  } catch (e) {
    file.error = e.message;
  }
  if (file.info && files.includes(file) && (show || !active?.info)) choose(file, !stay);
  else listFiles();
  draw();
}

function closeFile(file) {
  files = files.filter((f) => f !== file);
  setsRead.delete(file.path);
  remember();
  if (active === file) choose(files.find((f) => f.info) ?? null);
  else listFiles();
  draw();
}

/** Open files come back when the page is reloaded. */
function remember() {
  sessionStorage.setItem("files", JSON.stringify(files.map((f) => f.path)));
}

function choose(file, go = false) {
  // In place of the last one, unless several are drawn to compare them.
  if (active && files.filter((f) => f.shown).length === 1) active.shown = false;
  if (file) file.shown = true;
  active = file;
  level = null;
  lit = null;
  listFiles();
  aboutFile();
  if (file && go) {
    goTo(boxOf(file));
    // With some of what's next to it.
    if (file.cell && $("around").checked) view.zoom = clampZoom(view.zoom - 0.4);
  }
  draw();
  inspect();
}

const metadata = (info, name) => info.metadata.find(([k]) => k === name)?.[1];

function metadataJson(info) {
  try {
    return JSON.parse(metadata(info, "json")) ?? {};
  } catch {
    return {};
  }
}

function declaredLayers(info) {
  const layers = metadataJson(info).vector_layers;
  return Array.isArray(layers) ? layers.map((l) => String(l.id)) : [];
}

/** [west, south, east, north]: the metadata's if it makes sense, else the tiles'. For a cell, where
 *  it has data. */
function boxOf({ info, cell, set }) {
  if (set) return boxOfSet(set);
  if (cell) return info.coverage ?? info.bounds;
  const b = (metadata(info, "bounds") ?? "").split(",").map(Number);
  if (b.length === 4 && b.every(Number.isFinite) && b[0] < b[2] && b[1] < b[3]) return b;
  return info.tiles_box;
}

function goTo(box) {
  if (!box) return;
  const [x0, x1, y0, y1] = [xOf(box[0]), xOf(box[2]), yOf(box[3]), yOf(box[1])];
  view.x = (x0 + x1) / 2;
  view.y = (y0 + y1) / 2;
  const fit = Math.min(canvas.clientWidth / (x1 - x0), canvas.clientHeight / (y1 - y0)) * 0.9;
  view.zoom = clampZoom(Math.log2(fit / TILE_PX));
}

const clampZoom = (z) => Math.max(0, Math.min(24, z));

/** What a file is, for its line in the list. */
function inShort({ info, cell, set }) {
  if (set) return [`${set.charts.length.toLocaleString()} ENC cells`];
  if (cell) return ["ENC cell", `1:${info.scale.toLocaleString()}`];
  const { zooms } = info;
  const kind = { vector: "Vector", png: "Raster (PNG)", jpeg: "Raster (JPEG)", webp: "Raster (WebP)" };
  return [kind[info.format], zooms.length ? `zoom ${zooms[0].z}–${zooms.at(-1).z}` : "no tiles"];
}

function listFiles() {
  $("files").replaceChildren(
    ...files.map((f) => {
      const box = el("div", { className: `file${f === active ? " active" : ""}`, });
      box.dataset.tip = `Click to look at this file, double-click to go to its area.\n${f.path}`;
      const shown = el("input", { type: "checkbox", checked: f.shown });
      shown.dataset.tip = "Draw it on the map. Check several files to compare them.";
      shown.onchange = () => { f.shown = shown.checked; draw(); };
      const close = el("button", { className: "small", textContent: "✕" });
      close.dataset.tip = "Close this file";
      close.onclick = () => closeFile(f);
      box.append(el("div", { className: "row" }, shown, el("b", { className: "grow" }, f.name), close));
      if (f.error) box.append(el("div", { className: "error" }, f.error));
      else if (!f.info) box.append(el("div", { className: "muted" }, "Reading…"));
      else {
        box.append(el("div", { className: "muted" }, [...inShort(f), bytes(f.info.size)].filter(Boolean).join(" · ")));
        if (f.info.refused) box.append(el("div", { className: "error" }, `The app can't use this chart: ${f.info.refused}`));
        const opacity = el("input", { type: "range", min: 0.1, max: 1, step: 0.05, value: f.opacity });
        opacity.dataset.tip = "How solid it's drawn, to see the file under it.";
        opacity.oninput = () => { f.opacity = Number(opacity.value); draw(); };
        if (files.length > 1) box.append(opacity);
        box.onclick = (e) => {
          if (e.target.closest("input, button") || f === active) return;
          choose(f);
        };
        box.ondblclick = () => { goTo(boxOf(f)); draw(); };
      }
      return box;
    }),
  );
}

// ---- the active file: zoom levels, layers, metadata ----

function aboutFile() {
  $("about").hidden = !active?.info;
  $("find-part").hidden = !active?.cell && !active?.set;
  $("level").replaceChildren(el("option", { value: "" }, "the map"));
  if (!active?.info) return;
  const [cell, set] = [Boolean(active.cell), Boolean(active.set)];
  for (const id of ["tiles-part", "metadata-part", "past-label"]) $(id).hidden = cell || set;
  $("level-label").hidden = cell;
  $("level-words").textContent = set ? "Charts for zoom" : "Tiles of zoom";
  $("level-label").dataset.tip = set ? SET_FACTS.level : FACTS.level;
  $("set-part").hidden = $("contents-label").hidden = !set;
  aboutSearch();
  $("cell-part").hidden = $("around-label").hidden = !cell;
  $("layers-words").textContent = set ? "Charts by use" : cell ? "Object classes" : "Layers";
  $("layers-words").dataset.tip = set ? SET_FACTS.layers : cell ? CELL_FACTS.classes : FACTS.layers;
  $("fade-words").textContent = cell || set ? "Fade below SCAMIN" : "Fade below minz or room";
  $("fade-label").dataset.tip = cell || set ? CELL_FACTS.fade : FACTS.fade;
  // Among tiles, only our compiler's have them.
  $("fade-label").hidden = set ? !$("contents").checked : !cell && !metadataJson(active.info).chartplotter;
  $("layers-part").hidden = !cell && !set && active.info.format !== "vector";
  listLayers();
  if (cell) return aboutCell();
  if (set) {
    $("level").append(...Array.from({ length: 17 }, (_, z) => el("option", { value: z }, z)));
    return aboutSet();
  }
  const { zooms, metadata: pairs } = active.info;
  $("level").append(...zooms.map(({ z }) => el("option", { value: z }, z)));

  const total = zooms.reduce((a, z) => ({ tiles: a.tiles + z.tiles, bytes: a.bytes + z.bytes }), { tiles: 0, bytes: 0 });
  const row = (z) => {
    const largest = el("button", { className: "small" }, bytes(z.largest.bytes));
    largest.dataset.tip = `Go to tile ${z.z}/${z.largest.x}/${z.largest.y}`;
    largest.onclick = (e) => {
      e.stopPropagation();
      goToTile(z.z, z.largest.x, z.largest.y);
    };
    const tr = el("tr", {},
      el("td", {}, z.z), el("td", {}, z.tiles.toLocaleString()), el("td", {}, bytes(z.bytes)),
      el("td", {}, bytes(Math.round(z.bytes / z.tiles))), el("td", {}, largest));
    tr.dataset.z = z.z;
    tr.dataset.tip = "Stay on this level's tiles while you zoom. Click again to follow the map.";
    tr.onclick = () => setLevel(level === z.z ? null : z.z);
    return tr;
  };
  document.querySelector("#zooms tbody").replaceChildren(
    ...zooms.map(row),
    el("tr", {}, el("td", {}, "All"), el("td", {}, total.tiles.toLocaleString()), el("td", {}, bytes(total.bytes)), el("td"), el("td")),
  );

  document.querySelector("#metadata tbody").replaceChildren(
    ...pairs.map(([k, v]) => el("tr", {}, el("td", {}, term(k, METADATA[k])), el("td", {}, el("div", { className: "long" }, v)))));
}

function listLayers() {
  $("layers").replaceChildren(
    ...active.layers.map((name) => {
      const box = el("input", { type: "checkbox", checked: !active.hidden.has(name) });
      box.onchange = () => {
        if (box.checked) active.hidden.delete(name);
        else active.hidden.add(name);
        draw();
        inspect();
      };
      const swatch = el("span", { className: "swatch" });
      const objects = active.cell?.classes.get(name);
      const use = active.set ? aboutUse(active, name) : null;
      swatch.style.background = use?.color ?? objects?.[0].color ?? colorOf(name);
      const count = use?.count ?? objects?.length.toLocaleString();
      return el("label", {}, box, swatch, el("span", { className: "grow" }, term(name, use?.tip ?? aboutLayer(active, name))),
        ...(count ? [el("span", { className: "muted" }, count)] : []));
    }),
  );
}

function setLevel(z) {
  level = z;
  lit = null;
  draw();
  inspect();
}

function goToTile(z, x, y) {
  const n = 2 ** z;
  clicked = { x: (x + 0.5) / n, y: (y + 0.5) / n };
  goTo([lonOf(x / n), latOf((y + 1) / n), lonOf((x + 1) / n), latOf(y / n)]);
  setLevel(z);
}

// ---- tiles ----

/** The level a file is drawn at: the one chosen, or the map's zoom, kept to those it has. None for a
 *  cell or a set of them. */
function levelOf(file) {
  if (file.cell || file.set) return null;
  const zooms = file.info.zooms;
  if (!zooms.length) return null;
  const wanted = level ?? Math.floor(view.zoom);
  // A file may skip levels (0, 2, 4): between two, the coarser one is drawn, as MapLibre does.
  return zooms.findLast((l) => l.z <= wanted)?.z ?? zooms[0].z;
}

/** The columns and rows of zoom `z` on screen. */
function onScreen(z) {
  const n = 2 ** z;
  const scale = TILE_PX * 2 ** view.zoom;
  const [w, h] = [canvas.clientWidth / scale / 2, canvas.clientHeight / scale / 2];
  const index = (v) => Math.max(0, Math.min(n - 1, Math.floor(v * n)));
  return { x0: index(view.x - w), x1: index(view.x + w), y0: index(view.y - h), y1: index(view.y + h) };
}

/** A tile of a file, asked for the first time it's wanted: { state: "reading" | "none" | "error" |
 *  "ready", ... }. */
function tileOf(file, z, x, y) {
  const key = `${z}/${x}/${y}`;
  let tile = file.tiles.get(key);
  if (tile) {
    // Back to the end: the oldest are dropped first.
    file.tiles.delete(key);
    file.tiles.set(key, tile);
    return tile;
  }
  tile = { z, x, y, key, state: "reading" };
  file.tiles.set(key, tile);
  while (file.tiles.size > MOST_KEPT) file.tiles.delete(file.tiles.keys().next().value);
  tile.done = readTile(file, tile);
  return tile;
}

async function readTile(file, tile) {
  const { z, x, y } = tile;
  try {
    const data = await ask("/tile", { file: file.path, z, x, y });
    if (!data) {
      tile.state = "none";
    } else if (data.format === "vector") {
      tile.groups = data.layers.map(groupsOf);
      Object.assign(tile, { data, state: "ready" });
      const found = data.layers.map((l) => l.name).filter((n) => !file.layers.includes(n));
      if (found.length) {
        file.layers.push(...new Set(found));
        if (file === active) listLayers();
      }
    } else {
      tile.image = new Image();
      tile.image.src = `/picture?${new URLSearchParams({ file: file.path, z, x, y })}`;
      await tile.image.decode();
      Object.assign(tile, { data, state: "ready" });
    }
  } catch (e) {
    Object.assign(tile, { state: "error", error: e.message });
  }
  draw();
}

const property = (feature, name) => feature.properties.find(([k]) => k === name)?.[1];

function pathOf(feature, path = new Path2D()) {
  for (const p of feature.parts) {
    for (let i = 0; i < p.length; i += 2) {
      if (i) path.lineTo(p[i], p[i + 1]);
      else path.moveTo(p[i], p[i + 1]);
    }
  }
  return path;
}

/** A layer's shapes, joined into one path for each color, kind and `minz` or `room`, so a tile with thousands of
 *  features draws quickly. */
function groupsOf(layer) {
  const groups = new Map();
  for (const f of layer.features) {
    const minz = Number(property(f, "minz") ?? property(f, "room") ?? 0);
    // Our compiler puts land in the depth areas' layer, marked.
    const color = colorOf(layer.name === "depare" && property(f, "land") ? "lndare" : layer.name);
    const key = `${color}/${f.kind}/${minz}`;
    if (!groups.has(key)) groups.set(key, { color, kind: f.kind, minz, path: new Path2D(), points: [] });
    const group = groups.get(key);
    if (f.kind === "point") group.points.push(...f.parts);
    else pathOf(f, group.path);
  }
  return [...groups.values()];
}

// ---- drawing ----

let wanted = false;
function draw() {
  if (wanted) return;
  wanted = true;
  requestAnimationFrame(() => {
    wanted = false;
    paint();
  });
}

/** Where a tile is on screen: its corner and its size in pixels. */
function placeOf(z, x, y) {
  const scale = TILE_PX * 2 ** view.zoom;
  const size = scale / 2 ** z;
  return {
    size,
    left: canvas.clientWidth / 2 + (x / 2 ** z - view.x) * scale,
    top: canvas.clientHeight / 2 + (y / 2 ** z - view.y) * scale,
  };
}

function paint() {
  const dpr = window.devicePixelRatio || 1;
  const [w, h] = [canvas.clientWidth, canvas.clientHeight];
  if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
  }
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, w, h);
  let note = "";
  $("sizes-label").hidden = true;
  // Pictures and a set of charts underneath, as they'd hide the rest, and the active file on top.
  const rank = (f) => (f.set ? 0 : f === active ? 2 : f.cell || f.info.format === "vector" ? 1 : 0);
  const drawn = files.filter((f) => f.shown && f.info).sort((a, b) => rank(a) - rank(b));
  if (active?.cell && active.shown) paintAround(active, dpr);
  for (const file of drawn) {
    if (file.cell) {
      g.globalAlpha = file.opacity;
      paintCell(file, dpr);
      g.globalAlpha = 1;
      continue;
    }
    if (file.set) {
      g.globalAlpha = file.opacity;
      const words = paintSet(file, dpr);
      g.globalAlpha = 1;
      if (file === active) note = words;
      continue;
    }
    const z = levelOf(file);
    if (z === null) continue;
    const s = onScreen(z);
    g.globalAlpha = file.opacity;
    if (countOf(s) <= MOST_DRAWN) {
      paintBlock(file, z, s, dpr);
    } else {
      const words = paintMany(file, z, s, dpr);
      if (file === active) note = words;
    }
    g.globalAlpha = 1;
  }
  if (active?.info && levelOf(active) !== null) {
    paintGrid(levelOf(active));
    paintLit(dpr);
  } else if (active?.cell && lit) {
    paintLitObject(dpr);
  }
  if (active?.cell && active.pointed) {
    outline(active.pointed.path, intoCell(active.pointed, dpr));
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  if (active?.set || active?.cell) paintFound();
  $("note").textContent = note;
  paintHere();
  const z = active?.info ? levelOf(active) : null;
  $("where").textContent = `Map zoom ${view.zoom.toFixed(1)}${z === null ? "" : ` · tiles ${z}`} · ${pixelSize()} per pixel`;
  $("level").value = level ?? "";
  for (const tr of document.querySelectorAll("#zooms tbody tr")) {
    tr.className = z !== null && Number(tr.dataset.z) === z ? "chosen" : "";
  }
}

/** Sets the canvas to a layer's own coordinates; returns the length of one pixel in them. */
function intoTile(tile, extent, dpr) {
  const { left, top, size } = placeOf(tile.z, tile.x, tile.y);
  const k = size / extent;
  g.setTransform(k * dpr, 0, 0, k * dpr, left * dpr, top * dpr);
  return 1 / k;
}

const isClicked = (tile) =>
  clicked && Math.floor(clicked.x * 2 ** tile.z) === tile.x && Math.floor(clicked.y * 2 ** tile.z) === tile.y;

function paintTile(file, tile, dpr) {
  if (tile.state !== "ready") return;
  const { left, top, size } = placeOf(tile.z, tile.x, tile.y);
  if (tile.image) {
    g.imageSmoothingEnabled = size < tile.image.width * 2;
    g.drawImage(tile.image, left, top, size, size);
    return;
  }
  g.save();
  if (!($("past").checked && isClicked(tile))) {
    g.beginPath();
    g.rect(left, top, size, size);
    g.clip();
  }
  const alpha = g.globalAlpha;
  tile.data.layers.forEach((layer, i) => {
    if (file.hidden.has(layer.name)) return;
    const px = intoTile(tile, layer.extent, dpr);
    for (const group of tile.groups[i]) {
      g.fillStyle = g.strokeStyle = group.color;
      const faded = $("fade").checked && group.minz > view.zoom ? 0.15 : 1;
      if (group.kind === "polygon") {
        g.globalAlpha = alpha * faded * 0.3;
        g.fill(group.path);
      }
      g.globalAlpha = alpha * faded;
      if (group.kind === "point") {
        for (const p of group.points) {
          for (let j = 0; j < p.length; j += 2) g.fillRect(p[j] - 2 * px, p[j + 1] - 2 * px, 4 * px, 4 * px);
        }
      } else {
        g.lineWidth = (group.kind === "polygon" ? 0.6 : 1.3) * px;
        g.stroke(group.path);
      }
    }
  });
  g.restore();
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
}

const countOf = (s) => (s.x1 - s.x0 + 1) * (s.y1 - s.y0 + 1);

function paintBlock(file, z, s, dpr) {
  for (let y = s.y0; y <= s.y1; y++) {
    for (let x = s.x0; x <= s.x1; x++) paintTile(file, tileOf(file, z, x, y), dpr);
  }
}

/** The level to draw in place of one with too many tiles on screen: the map's own zoom, or the
 *  nearest to it that the file has. None if that has too many as well. */
function standInFor(file, z) {
  const coarser = file.info.zooms.map((l) => l.z).filter((l) => l < z);
  const own = coarser.findLast((l) => l <= view.zoom) ?? coarser[0];
  return own !== undefined && countOf(onScreen(own)) <= MOST_DRAWN ? own : null;
}

/** A block with room for too many tiles to draw. Few of them may be in the file, as with one chart
 *  seen from far out: those are drawn. Else a coarser level is; its tiles' sizes too, when wanted or
 *  when there's no such level. */
function paintMany(file, z, s, dpr) {
  const standIn = standInFor(file, z);
  const few = file.info.zooms.find((l) => l.z === z).tiles <= MOST_DRAWN;
  const withSizes = $("sizes").checked || standIn === null;
  if (few || withSizes) askSizes(file, z, s);
  const { sizes } = file;
  if (few && sizes.z === z && !sizes.error) {
    for (const t of sizes.tiles) paintTile(file, tileOf(file, z, t.x, t.y), dpr);
    return "";
  }
  if (file === active && standIn !== null) $("sizes-label").hidden = false;
  const paintStandIn = () => { if (standIn !== null) paintBlock(file, standIn, onScreen(standIn), dpr); };
  // Under shapes, so they stay clear; over a picture, which would hide it.
  const under = file.info.format === "vector";
  if (!under) paintStandIn();
  const words = withSizes ? paintSizes(file, z) : "";
  if (under) paintStandIn();
  if (standIn === null) return words && `Too many tiles to draw. ${words} Zoom in to see what's in them.`;
  return [`Zoom ${z} has too many tiles here to draw, so this is zoom ${standIn}. Zoom in to see zoom ${z}.`, words].filter(Boolean).join(" ");
}

/** Asks for the sizes of a block's tiles, unless they're here or on their way. */
function askSizes(file, z, s) {
  const block = `${z}/${s.x0}/${s.x1}/${s.y0}/${s.y1}`;
  if (file.sizes?.block !== block) {
    // The last ones stay until these come. One request at a time while the map moves.
    if (!file.sizes?.busy) {
      const last = file.sizes;
      file.sizes = { block, z: last?.z, tiles: last?.tiles ?? [], busy: true };
      ask("/sizes", { file: file.path, z, ...s })
        .then((tiles) => { file.sizes = { block, z, tiles }; })
        .catch((e) => { file.sizes = { block, z, tiles: [], error: e.message }; })
        .finally(draw);
    }
  }
}

/** A box for each tile there is, darker for a larger one. */
function paintSizes(file, z) {
  if (file.sizes.error) return file.sizes.error;
  if (file.sizes.z !== z) return "Reading the tiles' sizes…";
  const largest = file.info.zooms.find((l) => l.z === z).largest.bytes;
  const alpha = g.globalAlpha;
  g.fillStyle = SIZE_COLOR;
  for (const t of file.sizes.tiles) {
    const { left, top, size } = placeOf(z, t.x, t.y);
    g.globalAlpha = alpha * (0.06 + 0.5 * Math.sqrt(t.bytes / largest));
    g.fillRect(left, top, Math.max(1, size - 0.5), Math.max(1, size - 0.5));
  }
  g.globalAlpha = alpha;
  // MOST_LISTED in src/mbtiles.rs.
  const cut = file.sizes.tiles.length >= 20000 ? " Only the first 20,000 are shown." : "";
  return `Purple shows zoom ${z}'s tiles: darker is larger (up to ${bytes(largest)}).${cut}`;
}

function paintGrid(z) {
  const s = onScreen(z);
  const { size } = placeOf(z, 0, 0);
  if (size < 12) return;
  g.font = "11px ui-monospace, Consolas, monospace";
  g.textBaseline = "top";
  for (let y = s.y0; y <= s.y1; y++) {
    for (let x = s.x0; x <= s.x1; x++) {
      const { left, top } = placeOf(z, x, y);
      const tile = active.tiles.get(`${z}/${x}/${y}`);
      if (tile?.state === "none") {
        g.fillStyle = "rgba(0,0,0,.06)";
        g.fillRect(left, top, size, size);
      }
      g.strokeStyle = size < 48 ? "rgba(0,0,0,.1)" : "rgba(0,0,0,.35)";
      g.lineWidth = 1;
      g.strokeRect(left, top, size, size);
      if (size < 110) continue;
      const about = { none: "no tile", reading: "…", error: "can't be read" };
      const words = [`${z}/${x}/${y}`];
      if (tile) words.push(about[tile.state] ?? bytes(tile.data.bytes));
      const text = words.join("  ");
      // Below the bar for the top row, and on screen for a tile that starts off it.
      const [tx, ty] = [Math.max(left, 0) + 4, Math.max(top, 48) + 4];
      const width = g.measureText(text).width + 4;
      if (ty + 14 > top + size || tx + width > left + size) continue;
      g.fillStyle = "rgba(255,255,255,.85)";
      g.fillRect(tx - 2, ty - 2, width, 15);
      g.fillStyle = tile?.state === "error" ? "#c92a2a" : "#1b1f24";
      g.fillText(text, tx, ty);
    }
  }
  if (clicked) {
    const n = 2 ** z;
    const { left, top } = placeOf(z, Math.floor(clicked.x * n), Math.floor(clicked.y * n));
    g.strokeStyle = "#0b6bcb";
    g.lineWidth = 2.5;
    g.strokeRect(left, top, size, size);
  }
}

function paintLit(dpr) {
  if (!lit || lit.tile.z !== levelOf(active)) return;
  g.save();
  const px = intoTile(lit.tile, lit.layer.extent, dpr);
  outline(lit.feature.kind === "point" ? rings(lit.feature.parts, px) : pathOf(lit.feature), px);
  g.restore();
}

/** Draws a path in red with a white edge; `px` is a pixel's length in its coordinates. */
function outline(path, px) {
  for (const [color, width] of [["#fff", 6], ["#e03131", 3]]) {
    g.strokeStyle = color;
    g.lineWidth = width * px;
    g.stroke(path);
  }
}

/** A ring around each point. */
function rings(parts, px) {
  const path = new Path2D();
  for (const p of parts) {
    for (let i = 0; i < p.length; i += 2) {
      path.moveTo(p[i] + 8 * px, p[i + 1]);
      path.arc(p[i], p[i + 1], 8 * px, 0, 2 * Math.PI);
    }
  }
  return path;
}

// ---- the clicked tile and what's under the click ----

/** Features of a tile within reach of a point: { layer, feature }. Points come first, then lines,
 *  then areas, as a click on a buoy is meant for the buoy; the last drawn first within each. */
function featuresAt(tile, at) {
  const n = 2 ** tile.z;
  const { size } = placeOf(tile.z, tile.x, tile.y);
  const found = [];
  for (const layer of tile.data.layers) {
    if (active.hidden.has(layer.name)) continue;
    const x = (at.x * n - tile.x) * layer.extent;
    const y = (at.y * n - tile.y) * layer.extent;
    const reach = (REACH * layer.extent) / size;
    for (const feature of layer.features) if (touches(feature, x, y, reach)) found.push({ layer, feature });
  }
  const order = ["point", "line", "polygon"];
  return found.reverse().sort((a, b) => order.indexOf(a.feature.kind) - order.indexOf(b.feature.kind));
}

function touches(feature, x, y, reach) {
  let inside = false;
  for (const p of feature.parts) {
    if (feature.kind === "point") {
      for (let i = 0; i < p.length; i += 2) if (Math.hypot(p[i] - x, p[i + 1] - y) <= reach) return true;
      continue;
    }
    for (let i = 2; i < p.length; i += 2) {
      const [ax, ay, bx, by] = [p[i - 2], p[i - 1], p[i], p[i + 1]];
      if (feature.kind === "polygon") {
        if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) inside = !inside;
        continue;
      }
      const long = (bx - ax) ** 2 + (by - ay) ** 2;
      const t = long ? Math.max(0, Math.min(1, ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / long)) : 0;
      if (Math.hypot(ax + t * (bx - ax) - x, ay + t * (by - ay) - y) <= reach) return true;
    }
  }
  return inside;
}

function light(tile, layer, feature, box) {
  lit = { tile, layer, feature };
  markLit(box);
}

/** Marks the panel's box of the thing outlined on the map. */
function markLit(box) {
  for (const d of document.querySelectorAll("details.lit")) d.classList.remove("lit");
  box?.classList.add("lit");
  draw();
}

/** A feature in the panel: its title, and its properties when opened. */
function featureBox(tile, layer, feature, open = false) {
  const named = ["name", "kind", "class", "desc", "depth", "valdco", "drval1"]
    .map((k) => [k, property(feature, k)]).find(([, v]) => v !== undefined && v !== "");
  const words = !named ? feature.kind : typeof named[1] === "string" ? named[1] : `${named[0]} ${named[1]}`;
  const box = el("details", { open }, el("summary", {}, words));
  const fill = () => {
    if (box.childElementCount > 1) return;
    const vertices = feature.parts.reduce((n, p) => n + p.length / 2, 0);
    const shape = feature.kind === "point" ? `${vertices} point${vertices === 1 ? "" : "s"}`
      : `${feature.kind}, ${vertices} vertices in ${feature.parts.length} part${feature.parts.length === 1 ? "" : "s"}`;
    const rows = [...feature.properties, ["(shape)", shape], ["(id)", feature.id ?? "none"]];
    box.append(el("table", { className: "pairs" },
      ...rows.map(([k, v]) => el("tr", {}, el("td", {}, term(k, aboutProperty(active, k, v))), el("td", {}, String(v))))));
  };
  if (open) fill();
  box.ontoggle = fill;
  box.firstChild.onclick = () => light(tile, layer, feature, box);
  return box;
}

/** A layer in the panel, with its features. */
function layerBox(tile, layer) {
  const swatch = el("span", { className: "swatch in-line" });
  swatch.style.background = colorOf(layer.name);
  const facts = el("div", { className: "muted" }, term(`extent ${layer.extent}`, FACTS.extent), ", ", term(`MVT version ${layer.version}`, FACTS.version));
  return pagedBox([swatch, layer.name], layer.features, (f) => featureBox(tile, layer, f), facts);
}

/** A list in the panel, filled when it's opened, a page at a time. */
function pagedBox(title, items, boxOfItem, ...before) {
  const box = el("details", {},
    el("summary", {}, ...title, el("span", { className: "count" }, items.length.toLocaleString())));
  let listed = 0;
  const more = el("button", { className: "small" });
  const list = () => {
    more.before(...items.slice(listed, listed + PAGE).map(boxOfItem));
    listed = Math.min(listed + PAGE, items.length);
    more.textContent = `Show more (${(items.length - listed).toLocaleString()} left)`;
    more.hidden = listed === items.length;
  };
  more.onclick = list;
  box.ontoggle = () => {
    if (listed) return;
    box.append(...before, more);
    list();
  };
  return box;
}

let asked = 0;
async function inspect() {
  const turn = ++asked;
  const panel = $("inspected");
  if (active?.cell) return inspectCell();
  if (active?.set) return inspectSet();
  if (!clicked || !active?.info || levelOf(active) === null) {
    panel.replaceChildren(el("p", { className: "muted" }, "Click the map to see the tile and the features there."));
    return;
  }
  const z = levelOf(active);
  const n = 2 ** z;
  const [x, y] = [Math.floor(clicked.x * n), Math.floor(clicked.y * n)];
  const tile = tileOf(active, z, x, y);
  await tile.done;
  if (turn !== asked) return;

  const box = [lonOf(x / n), latOf((y + 1) / n), lonOf((x + 1) / n), latOf(y / n)];
  const go = el("button", { className: "small" }, "Zoom to tile");
  go.dataset.tip = "Moves the map so this whole tile fits in it.";
  go.onclick = () => { goTo(box); draw(); };
  const facts = [["Row in the file", n - 1 - y], ["West, south, east, north", box.map((v) => v.toFixed(5)).join(", ")]];
  const parts = [el("div", { className: "row" }, el("h1", { className: "grow" }, `Tile ${z}/${x}/${y}`), go)];
  const table = el("table", { className: "pairs" });
  parts.push(table);

  if (tile.state === "none") {
    parts.push(el("p", {}, "The file has no tile here."));
  } else if (tile.state === "error") {
    parts.push(el("p", { className: "error" }, tile.error));
  } else if (tile.image) {
    facts.unshift(["Size", bytes(tile.data.bytes)], ["Picture", `${tile.data.format.toUpperCase()}, ${tile.image.width} × ${tile.image.height} pixels`]);
    parts.push(el("img", { src: tile.image.src, alt: "The tile", style: "max-width:100%;margin-top:10px" }));
  } else {
    const { layers, bytes: stored, unpacked } = tile.data;
    const count = layers.reduce((sum, l) => sum + l.features.length, 0);
    facts.unshift(["Size", `${bytes(stored)} (${bytes(unpacked)} unpacked)`], ["Features", `${count.toLocaleString()} in ${layers.length} layers`]);
    const here = featuresAt(tile, clicked);
    parts.push(el("h2", {}, `Under the click (${here.length})`));
    here.slice(0, PAGE).forEach(({ layer, feature }, i) => {
      const f = featureBox(tile, layer, feature, i === 0);
      const swatch = el("span", { className: "swatch in-line" });
      swatch.style.background = colorOf(layer.name);
      f.firstChild.prepend(swatch);
      f.firstChild.append(el("span", { className: "count" }, layer.name));
      parts.push(f);
      if (i === 0) light(tile, layer, feature, f);
    });
    if (!here.length) { lit = null; draw(); }
    parts.push(el("h2", {}, "In the tile"), ...layers.map((l) => layerBox(tile, l)));
  }
  table.append(...facts.map(([k, v]) => el("tr", {}, el("td", {}, term(k, FACTS[k])), el("td", {}, String(v)))));
  panel.replaceChildren(...parts);
}

// ---- moving the map ----

/** The world position at a point on screen. */
function worldAt(px, py) {
  const scale = TILE_PX * 2 ** view.zoom;
  return { x: view.x + (px - canvas.clientWidth / 2) / scale, y: view.y + (py - canvas.clientHeight / 2) / scale };
}

let drag = null;
canvas.onpointerdown = (e) => {
  canvas.setPointerCapture(e.pointerId);
  drag = { x: e.offsetX, y: e.offsetY, from: { ...view }, moved: false };
};
canvas.onpointermove = (e) => {
  if (!drag) return;
  const [dx, dy] = [e.offsetX - drag.x, e.offsetY - drag.y];
  if (!drag.moved && Math.hypot(dx, dy) < 4) return;
  drag.moved = true;
  const scale = TILE_PX * 2 ** view.zoom;
  view.x = drag.from.x - dx / scale;
  view.y = Math.max(0, Math.min(1, drag.from.y - dy / scale));
  draw();
};
canvas.onpointerup = (e) => {
  if (drag && !drag.moved) {
    clicked = worldAt(e.offsetX, e.offsetY);
    if (clicked.x < 0 || clicked.x >= 1 || clicked.y < 0 || clicked.y >= 1) clicked = null;
    lit = null;
    draw();
    inspect();
  }
  drag = null;
};
canvas.onpointercancel = () => { drag = null; };
canvas.addEventListener("wheel", (e) => {
  e.preventDefault();
  const before = worldAt(e.offsetX, e.offsetY);
  const shownLevel = () => (active?.set ? setZoom() : active?.info ? levelOf(active) : null);
  const old = shownLevel();
  // A wheel's notch is 100 pixels or 3 lines, a third of a zoom level.
  view.zoom = clampZoom(view.zoom - (e.deltaMode ? e.deltaY / 9 : e.deltaY / 300));
  const after = worldAt(e.offsetX, e.offsetY);
  view.x += before.x - after.x;
  view.y += before.y - after.y;
  draw();
  if (shownLevel() !== old) { lit = null; inspect(); }
}, { passive: false });

$("level").onchange = (e) => setLevel(e.target.value === "" ? null : Number(e.target.value));
$("past").onchange = draw;
$("sizes").onchange = draw;
$("fade").onchange = draw;
$("all").onclick = () => { active.hidden.clear(); listLayers(); draw(); inspect(); };
$("none").onclick = () => { active.hidden = new Set(active.layers); listLayers(); draw(); inspect(); };
new ResizeObserver(draw).observe(canvas);

// Once the other scripts are loaded too.
document.addEventListener("DOMContentLoaded", async () => {
  // Named on the command line. Out of the address once read, so a reload doesn't bring back one
  // that was closed.
  const started = new URLSearchParams(location.search).getAll("open");
  history.replaceState(null, "", "/");
  const before = JSON.parse(sessionStorage.getItem("files") ?? "[]");
  for (const path of new Set([...started, ...before])) await openFile(path);
  if (!localStorage.getItem("toured")) startTour();
  else if (!files.length) $("open").click();
});
