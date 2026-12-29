// Searching what ENC cells say (src/find.rs looks through them): names, any other text, kinds of
// objects, and S-57's numbers by what they mean. In all charts, or in the one on the map. The
// results stay while the charts found are looked at one after another. Loaded after set.js.
"use strict";

/** Shorter texts are in nearly everything. The words for S-57's numbers need a letter more. */
const SHORTEST = 2;
const SHORTEST_WORD = 3;
/** How long the typing rests before a search. */
const TYPING_MS = 200;

/** The last search: { text, where, groups: [{ box, hits }], pointed }. */
let search = null;
let typing = null;
/** Counts searches: an answer to an older one is dropped. */
let searches = 0;
/** The cell opened for a result, closed again when the next one opens another. */
let openedForHit = null;

const searchText = () => $("find").value.trim().toLowerCase();

/** What S-57's numbers with this text in their meaning are, for the server: it has no words for them. */
function numbersMeaning(text) {
  if (text.length < SHORTEST_WORD) return {};
  const classes = Object.entries(CLASSES).filter(([, names]) => names.some((n) => n.toLowerCase().includes(text)));
  const values = Object.entries(VALUES).flatMap(([acronym, all]) => all.split("|")
    .filter((v) => v.slice(v.indexOf(" ") + 1).toLowerCase().includes(text))
    .map((v) => `${ATTRIBUTE_CODES.get(acronym)}:${v.slice(0, v.indexOf(" "))}`));
  return { classes: classes.map(([code]) => code).join(), values: values.join() };
}

/** Where to look: the cell on the map, or the folder of charts. */
async function whereToSearch() {
  if (active.set) return { folder: active.path };
  const folder = $("find-one").checked ? null : await folderOfCharts(active);
  return folder ? { folder } : { file: active.path };
}

async function searchCharts() {
  const text = searchText();
  const turn = ++searches;
  if (text.length < SHORTEST || !(active?.cell || active?.set)) {
    search = null;
    $("found").replaceChildren();
    draw();
    return;
  }
  // The first time the charts are read, which takes a few seconds.
  const slow = setTimeout(() => {
    if (turn === searches) $("found").replaceChildren(el("p", { className: "muted" }, "Reading the charts…"));
  }, 400);
  try {
    const where = await whereToSearch();
    const [found, named] = await Promise.all([ask("/find", { text, ...where, ...numbersMeaning(text) }), chartsNamed(text, where)]);
    if (turn !== searches) return;
    // As it was: from All charts it's all of them, and a chart with none around it is searched alone.
    $("find-one").checked = Boolean(where.file);
    search = { text, where, pointed: null, groups: [] };
    showFound(found, named);
  } catch (e) {
    if (turn === searches) $("found").replaceChildren(el("p", { className: "error" }, e.message));
  } finally {
    clearTimeout(slow);
  }
  draw();
}

/** Charts with the text in their name or title, which come with the outlines and not from /find. */
async function chartsNamed(text, { folder }) {
  if (!folder) return [];
  return (await askSet(folder)).charts
    .filter((c) => `${c.name} ${c.title ?? ""}`.toLowerCase().includes(text)).reverse();
}

function showFound({ charts, groups }, named) {
  const total = groups.reduce((sum, group) => sum + group.total, 0);
  const inCharts = `${charts.toLocaleString()} chart${charts === 1 ? "" : "s"}`;
  const boxes = groups.map(groupBox);
  $("found").replaceChildren(
    el("p", { className: "muted" }, total + named.length
      ? `Found ${(total + named.length).toLocaleString()} times in ${inCharts}.` : `Nothing in ${inCharts} has that text.`),
    ...(named.length ? [pagedBox(["Charts by name or title"], named, (c) => chartRow(c))] : []),
    ...boxes);
  // Names first; the charts' own when nothing on them has the text in its name.
  const first = groups[0]?.attribute === "OBJNAM" ? boxes[0] : $("found").querySelector("details");
  if (first) first.open = true;
}

/** A group of results. Those of open groups are marked on the map. */
function groupBox(group) {
  const { hits, total } = group;
  let title, tip;
  if (group.fact) {
    [title, tip] = [["Charts, ", group.fact], CELL_FACTS[group.fact]];
  } else {
    const swatch = el("span", { className: "swatch in-line" });
    const acronym = classAcronym(group.class);
    swatch.style.background = classColor(acronym);
    const attribute = typeof group.attribute === "number" ? ATTRIBUTES[group.attribute]?.[0] ?? `Attribute ${group.attribute}` : group.attribute;
    const name = ATTRIBUTES[ATTRIBUTE_CODES.get(attribute)]?.[1];
    title = [swatch, className(group.class), el("span", { className: "muted" }, ` ${attribute ?? "all of them"}`)];
    tip = [`${className(group.class)} (${acronym}). ${ABOUT[acronym] ?? ""}`,
      attribute ? `Found in ${attribute}${name ? `: ${name.toLowerCase()}` : ""}.` : "Every object of this kind, those with a name first."].join("\n");
  }
  const more = total > hits.length
    ? [el("p", { className: "muted" }, `The ${hits.length} closest of ${total.toLocaleString()}, in ${group.in_charts.toLocaleString()} charts. Type more to narrow it down.`)] : [];
  const box = pagedBox(title, hits, (hit) => hitRow(group, hit), ...more);
  box.firstChild.dataset.tip = tip;
  box.querySelector(".count").textContent = total.toLocaleString();
  box.addEventListener("toggle", draw);
  search.groups.push({ box, hits });
  return box;
}

function hitRow(group, hit) {
  const swatch = el("span", { className: "swatch" });
  const use = USES[hit.intended_use];
  swatch.style.background = use?.[1] ?? "#868e96";
  const acronym = typeof group.attribute === "number" ? ATTRIBUTES[group.attribute]?.[0] : group.attribute;
  const meaning = acronym ? meaningOf(acronym, hit.value) : "";
  const said = hit.value === hit.name ? "" : [hit.value, meaning].filter(Boolean).join(" · ");
  const row = el("button", { className: "chart" }, swatch,
    el("span", { className: "grow" }, hit.object === null ? "" : el("b", {}, hit.name ?? "No name"),
      ...(said ? [el("span", { className: "muted title" }, said)] : [])),
    el("span", { className: "muted" }, `${hit.chart} 1:${hit.scale.toLocaleString()}`));
  row.onpointerenter = () => { if (search) { search.pointed = hit; draw(); } };
  row.onpointerleave = () => { if (search) { search.pointed = null; draw(); } };
  row.onclick = () => {
    for (const other of document.querySelectorAll("#found .chart.on")) other.classList.remove("on");
    row.classList.add("on");
    openHit(hit);
  };
  return row;
}

/** Looks inside the chart a result is in, at the object found. */
async function openHit(hit) {
  const known = files.some((f) => f.path === hit.path);
  clicked = null;
  await openFile(hit.path, true);
  const file = files.find((f) => f.path === hit.path);
  // Closed meanwhile, or it can't be read, which the list of files says.
  if (!file?.cell || file !== active) return;
  if (!known) {
    if (openedForHit && openedForHit !== file && files.includes(openedForHit)) closeFile(openedForHit);
    openedForHit = file;
  }
  if (hit.object === null) return;
  if (file.baseOnly) {
    // The place in the list of objects is the updated chart's.
    file.baseOnly = false;
    await readCell(file);
    aboutFile();
  }
  const object = file.cell.objects[hit.object];
  if (object && file === active) showObject(file, object);
}

/** Marks the results of the open groups on the map: with a cell there only the one pointed at. */
function paintFound() {
  if (!search) return;
  const scale = TILE_PX * 2 ** view.zoom;
  const dot = (at, size) => {
    const x = canvas.clientWidth / 2 + (xOf(at[0]) - view.x) * scale;
    const y = canvas.clientHeight / 2 + (yOf(at[1]) - view.y) * scale;
    g.beginPath();
    g.arc(x, y, size, 0, 2 * Math.PI);
    g.fill();
    g.stroke();
  };
  g.fillStyle = "#e03131";
  g.strokeStyle = "#fff";
  g.lineWidth = 2;
  if (active.set) {
    for (const { box, hits } of search.groups) if (box.open) for (const { at } of hits) if (at) dot(at, 5);
  }
  if (search.pointed?.at) dot(search.pointed.at, 9);
}

/** When another file is on the map: the results stay if they're still about what's searched. */
function aboutSearch() {
  if (!active?.cell && !active?.set) return;
  $("find-one-label").hidden = !active.cell;
  const again = active.set ? search && search.where.folder !== active.path
    : search?.where.file && search.where.file !== active.path;
  if (again) searchCharts();
}

$("find").oninput = () => {
  clearTimeout(typing);
  typing = setTimeout(searchCharts, TYPING_MS);
};
$("find-one").onchange = searchCharts;
