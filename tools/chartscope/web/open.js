// The Open dialog: the places with chart files on this computer, a folder's files, and public files
// to download (src/files.rs, src/downloads.rs). A browser doesn't tell a page where a picked file
// is, so it lists folders through the server. Loaded after app.js.
"use strict";

/** The folder listed, and the places with buttons. */
let listed = null;
let places = [];

const samePath = (a, b) => a.replace(/[\\/]+$/, "").toLowerCase() === b.replace(/[\\/]+$/, "").toLowerCase();

function openChosen(path) {
  $("dialog").close();
  openFile(path, true);
}

/** Which button is marked: a place's path, or "samples". */
function showPlaces(chosen) {
  const button = (name, about, on, onclick) => {
    const b = el("button", { type: "button", className: on ? "on" : "", onclick }, name);
    b.dataset.tip = about;
    return b;
  };
  $("places").replaceChildren(
    ...places.map((p) => button(p.name, `${p.about}\n${p.path}`, samePath(p.path, chosen), () => browse(p.path))),
    button("Files to download", "Public maps and NOAA charts to try.", chosen === "samples", showSamples));
  $("browse").hidden = chosen === "samples";
  $("samples").hidden = chosen !== "samples";
}

async function browse(path) {
  $("dialog-error").textContent = "";
  try {
    listed = await ask("/folder", path ? { path } : {});
    $("path").value = listed.path;
    $("filter").value = "";
    $("place-about").textContent = places.find((p) => samePath(p.path, listed.path))?.about ?? "";
    localStorage.setItem("folder", listed.path);
    showPlaces(listed.path);
    list();
  } catch (e) {
    $("dialog-error").textContent = e.message;
  }
}

function list() {
  const line = (mark, name, about, onclick) => el("button", { type: "button", onclick },
    el("span", { className: "grow" }, `${mark} ${name}`), el("span", { className: "muted" }, about));
  const wanted = $("filter").value.trim().toLowerCase();
  const matching = (entries) => entries.filter((e) => e.name.toLowerCase().includes(wanted));
  const files = matching(listed.files);
  // Few enough to look through without it.
  $("filter").hidden = listed.files.length + listed.folders.length < 20;
  const kind = (path) => (isCell(path) ? "ENC cell" : "MBTiles");
  const cells = listed.files.filter((f) => isCell(f.path)).length;
  $("listing").replaceChildren(
    ...(cells > 1 ? [line("🗺", `All ${cells.toLocaleString()} ENC cells together`, "how they lie next to and over each other", () => openChosen(listed.path))] : []),
    ...(listed.parent ? [line("↑", "Up", "", () => browse(listed.parent))] : []),
    ...matching(listed.folders).map((d) => line("📁", d.name, "", () => browse(d.path))),
    ...files.map((f) => line("🗺", f.name, `${kind(f.path)} · ${bytes(f.size)}`, () => openChosen(f.path))),
    ...(files.length ? [] : [el("p", { className: "muted" },
      wanted ? "No chart files with that in their name here." : "No MBTiles files or ENC cells in this folder itself.")]));
}

// ---- files to download ----

/** The map or cell being downloaded, by file or name. */
let fetching = null;

async function showSamples() {
  $("dialog-error").textContent = "";
  showPlaces("samples");
  await listSamples();
}

async function listSamples() {
  const { folder, maps } = await ask("/downloads");
  $("downloads-folder").textContent = `Kept in ${folder}`;
  $("cell-get").disabled = $("downloads-delete").disabled = Boolean(fetching);
  $("cell-get").textContent = fetching && !maps.some((m) => m.file === fetching) ? "Downloading…" : "Download";
  $("maps").replaceChildren(...maps.map((m) => {
    const words = m.file === fetching ? `${Math.floor((100 * m.part) / m.size)}%` : m.path ? "Open" : "Download";
    const button = el("button", { type: "button", disabled: Boolean(fetching) && !m.path }, words);
    button.onclick = () => (m.path ? openChosen(m.path) : fetchFile({ map: m.file }));
    return el("div", { className: "sample" },
      el("div", { className: "grow" }, el("b", {}, m.title), el("div", { className: "muted" }, `${m.about} ${bytes(m.size)}.`)),
      button);
  }));
}

/** Downloads one, then opens it. */
async function fetchFile(what) {
  fetching = what.map ?? what.cell;
  $("dialog-error").textContent = "";
  const progress = setInterval(() => listSamples().catch(() => {}), 500);
  let path = null;
  try {
    [path] = await Promise.all([ask("/download", what, "POST"), listSamples().catch(() => {})]);
  } catch (e) {
    $("dialog-error").textContent = e.message;
  }
  clearInterval(progress);
  fetching = null;
  await listSamples().catch(() => {});
  if (!path) return;
  // Closed or gone elsewhere meanwhile: it's in the list of files without the dialog closing.
  if ($("samples").hidden) openFile(path);
  else openChosen(path);
}

$("cell-form").onsubmit = (e) => {
  e.preventDefault();
  fetchFile({ cell: $("cell-name").value.trim() || $("cell-name").placeholder });
};
$("downloads-delete").onclick = async () => {
  const { folder } = await ask("/downloads");
  for (const f of files.filter((f) => f.path.startsWith(folder))) closeFile(f);
  try {
    await ask("/downloads", {}, "DELETE");
  } catch (e) {
    $("dialog-error").textContent = e.message;
  }
  await listSamples();
};

// ---- the dialog itself ----

$("open").onclick = async () => {
  $("dialog").showModal();
  places = await ask("/places");
  await browse(localStorage.getItem("folder"));
  // The last folder may be gone.
  if ($("dialog-error").textContent) await browse();
};
$("close").onclick = () => $("dialog").close();
$("filter").oninput = list;
$("path-form").onsubmit = (e) => {
  e.preventDefault();
  // Explorer's "Copy as path" puts quotes around it.
  const path = $("path").value.trim().replace(/^"|"$/g, "");
  if (/\.mbtiles$/i.test(path) || isCell(path)) openChosen(path);
  else browse(path);
};
