// What the page explains: the texts shown on hover (anything with a data-tip), and the tour, which
// runs the first time and from the Tour button. The tour works on the real page, with files of its
// own (src/sample.rs). S-57's own names are in s57.js. Loaded last: it uses the other scripts.
"use strict";

// ---- explanations ----

/** Our compiler's layers (enc::portrayal::Layer). */
const LAYERS = {
  under: "Depth areas and land drawn further out than this chart's own zooms, under everything else, so the map isn't blank where no coarser chart exists.",
  depare: "Depth areas: water between two charted depths (S-57 calls them DEPARE). Land areas are in this layer too, with land = 1.",
  lndare: "Land areas (S-57 LNDARE), in chart sets made by older versions of the app. Newer ones keep land in depare.",
  depcnt: "Depth contours: lines of equal depth (S-57 DEPCNT).",
  coalne: "The coastline (S-57 COALNE), and zoomed out the edge of the water areas.",
  streams: "Water too narrow for its area to show at this zoom, as a line along its middle.",
  soundg: "Soundings: single measured depths (S-57 SOUNDG).",
  dangers: "Rocks, wrecks and obstructions.",
  marks: "Buoys, beacons and daymarks.",
  lights: "Lights, with their description, such as Fl G 4s.",
  names: "Place names.",
  overhead: "What a mast can hit: bridges, cables, pipes, conveyors.",
  "overhead-label": "Where the clearance of a bridge or cable is written.",
  structures: "Harbor structures: piers, breakwaters, pontoons, piles.",
  areas: "Restricted areas, anchorages, cable areas, traffic lanes and the like.",
  "areas-label": "Where the symbols of those areas go.",
};

/** Our compiler's properties. */
const PROPERTIES = {
  minz: "The map zoom where this name starts to show, from the chart's own display limit, SCAMIN.",
  room: "The map zoom from which this feature has room among the more important ones around it. The app shows it from there, but not before the zoom for its kind (core/enc/src/detail.rs).",
  kind: "What it is.",
  name: "Its name on the chart.",
  depth: "Charted depth in meters. Below zero: it dries, by that much.",
  shore: "A depth in the shallows along the shore: where two numbers would touch, the other one stays.",
  drval1: "The shallow end of the area's depths, in meters. Below zero: it dries.",
  drval2: "The deep end of the area's depths, in meters.",
  valdco: "The contour's depth, in meters.",
  tidal: "1 when depths here are measured from mean lower low water, so the tide adds to them.",
  land: "1 for land.",
  cat: "Category: what sort of thing it is, from the chart.",
  catlam: "Which side of the channel it marks (S-57 CATLAM): 1 port, 2 starboard, 3 and 4 where a channel divides. 0: none.",
  catcam: "Which side of a danger it marks (S-57 CATCAM): 1 north, 2 east, 3 south, 4 west. 0: none.",
  colour: "Its color, as S-57's number: 1 white, 2 black, 3 red, 4 green, 5 blue, 6 yellow. 0: not given.",
  colour2: "Its second color, for striped marks. The same numbers as colour.",
  shape: "Its shape, as S-57's number. The numbers differ for buoys, beacons and daymarks.",
  icon: "The symbol the app draws for it.",
  symbol: "The symbol the app draws for the area.",
  orient: "The symbol's direction, in degrees.",
  watlev: "How the water covers it (S-57 WATLEV): 2 always dry, 3 always under water, 4 covers and uncovers, 5 awash.",
  area: "The depth of the water around it, in meters.",
  clr: "Clearance, in meters: a mast has to be lower.",
  clr_open: "Clearance with the bridge open, in meters.",
  opening: "The bridge opens.",
  power: "A power line. Electricity can jump to a mast that comes close.",
  radar: "Shows up well on radar.",
  conspicuous: "Easy to spot from the water.",
  desc: "The light's rhythm and color as charts write it. Fl G 4s flashes green every 4 seconds.",
};

/** MBTiles metadata (the specification's names, version 1.3). */
const METADATA = {
  name: "The map's name.",
  format: "What the tiles are: pbf for vector tiles, or png, jpg or webp pictures.",
  type: "baselayer for a map that stands alone, overlay for one drawn over another.",
  minzoom: "The first zoom level in the file.",
  maxzoom: "The deepest zoom level in the file. Zoomed in further, map apps draw this level's tiles larger.",
  bounds: "The area covered: west, south, east and north, in degrees.",
  center: "Where to start: longitude, latitude and zoom.",
  attribution: "Who to credit when the map is shown.",
  description: "What the map is, in a sentence.",
  version: "The map's version.",
  json: "For vector tiles: the layers, and the properties each one's features have. chartplotter is the app's own part.",
};

/** The clicked tile's facts, and its features'. */
const FACTS = {
  Size: "As stored in the file. Vector tiles are compressed; unpacked is what the app works through to draw them.",
  Features: "A feature is one thing on the map (a buoy, a contour, an area) with its shape and its properties.",
  Picture: "A raster tile is a finished picture, usually 256 or 512 pixels wide.",
  "Row in the file": "MBTiles counts rows from the south. Tile addresses on the web, and in this tool, count from the north.",
  "West, south, east, north": "The tile's edges, in degrees.",
  extent: "The tile's own grid. Shapes are stored in whole steps on it: 4096 steps from edge to edge.",
  version: "The version of the Mapbox Vector Tile specification the layer follows.",
  "(shape)": "Points, a line, or a polygon, and how many corners it has here. The same thing has fewer in a tile further out, where small detail is dropped.",
  "(id)": "The feature's number, if it has one. In our chart sets it's the chart it comes from: all of a chart's features have the same one.",
  level: "Follows the map, or stays on one level while you zoom. Staying on a low level and zooming in shows how much detail that level leaves out.",
  layers: "A vector tile sorts its features into named layers, so a map style can draw each kind its own way. Uncheck one to hide it here.",
  fade: "Fades features the map isn't zoomed in enough for: their minz or room is above its zoom. The app hides them there, up to the zoom where it shows all of a kind.",
};

/** The same for an ENC cell. Its classes and attributes are in s57.js. */
const CELL_FACTS = {
  Cell: "ENC charts come in cells, one rectangle each. In NOAA's names, US is the country and the digit after it the intended use.",
  Scale: "The scale the chart was made for. It decides which zoom levels the app makes tiles for.",
  "Intended use": "What the chart is for, from 1 (overview, crossing an ocean) to 6 (berthing).",
  Edition: "A new edition replaces the whole cell.",
  Update: "The last update applied to this edition.",
  Issued: "When the edition or its last update came out.",
  "Depths from": "The water level charted depths are measured from.",
  "Heights from": "The level that heights and clearances are measured from.",
  "Has data in": "West, south, east and north, in degrees, around the parts of the cell with data (M_COVR).",
  Objects: "Everything the chart holds: marks, depths, areas, and facts about the data itself.",
  "In the app's tiles": "The zoom levels the app's chart compiler makes tiles of this cell for, from its scale and intended use.",
  classes: "The chart's kinds of objects, by their S-57 short names. Uncheck one to hide it here.",
  fade: "Fades objects with a display limit (SCAMIN) for a closer view than the map's. The zoom for it is worked out as the app's chart compiler does; some layers have rules of their own on top.",
  "(class)": "The kind of object it is.",
  "(this depth)": "The sounding nearest to the click, in meters. Below zero: it dries, by that much.",
  "(shape)": "Its place on the chart. Corners are as charted; in the tiles many are dropped.",
};

/** The same for all charts together. */
const SET_FACTS = {
  layers: "What each chart is made for. The coarse ones come first as you zoom in, and the detailed ones take over from them.",
  level: "Follows the map, or stays on one zoom's charts. Choose a zoom and look around to see which charts the app would use there.",
  here: "Every chart that covers the place you clicked, or the middle of the map, most detailed first. The framed one is the chosen chart. The columns are zoom levels: the filled square in a column is the chart the app uses at that zoom.",
  next: "Charts of the same use that touch this one. NOAA cuts each use into its own grid of charts, edge to edge.",
  coarser: "Charts of the same area at a smaller scale. The app uses them when you're zoomed out too far for this one.",
  finer: "Charts at a larger scale within this one's area. Where they are, they take over from this one as you zoom in.",
  uses: {
    1: "For crossing an ocean.", 2: "For sailing offshore.", 3: "For sailing along a coast.",
    4: "For coming in from the sea.", 5: "For entering a harbor or anchorage.", 6: "For coming alongside.",
  },
};

const ours = (file) => Boolean(metadataJson(file.info).chartplotter);

/** An explanation of a layer, or undefined. Other makers' files may describe theirs, or at least
 *  say which properties it has (TileJSON's vector_layers). */
function aboutLayer(file, name) {
  if (file.cell) {
    const { code } = file.cell.classes.get(name)[0];
    return [`${className(code)}.`, ABOUT[name]].filter(Boolean).join(" ");
  }
  if (ours(file) && LAYERS[name]) return LAYERS[name];
  const layers = metadataJson(file.info).vector_layers;
  const layer = Array.isArray(layers) ? layers.find((l) => l.id === name) : null;
  if (layer?.description) return String(layer.description);
  const fields = Object.keys(layer?.fields ?? {});
  return fields.length ? `Its features' properties: ${fields.join(", ")}.` : undefined;
}

function aboutProperty(file, name) {
  return FACTS[name] ?? (ours(file) ? PROPERTIES[name] : undefined);
}

/** Text with an explanation on hover, marked by a dotted line; just the text without one. */
function term(text, tip) {
  if (!tip) return text;
  const e = el("span", { className: "term" }, text);
  e.dataset.tip = tip;
  return e;
}

/** How long the pointer rests on something before its explanation shows. */
const REST_MS = 350;
let resting = null;
let tipped = null;

function showTip(on) {
  tipped = on;
  const tip = $("tip");
  tip.textContent = on.dataset.tip;
  tip.hidden = false;
  const at = on.getBoundingClientRect();
  const below = at.bottom + 6 + tip.offsetHeight <= innerHeight;
  tip.style.left = `${Math.max(6, Math.min(at.left, innerWidth - tip.offsetWidth - 6))}px`;
  tip.style.top = `${below ? at.bottom + 6 : Math.max(6, at.top - tip.offsetHeight - 6)}px`;
}

function hideTip() {
  clearTimeout(resting);
  tipped = null;
  $("tip").hidden = true;
}

document.addEventListener("pointerover", (e) => {
  const on = e.target.closest("[data-tip]");
  if (on && on === tipped) return;
  hideTip();
  // The list it's on may have been drawn again meanwhile.
  if (on) resting = setTimeout(() => on.isConnected && showTip(on), REST_MS);
});
document.addEventListener("focusin", (e) => {
  if (e.target.matches("[data-tip]:focus-visible")) showTip(e.target);
});
document.addEventListener("focusout", hideTip);
document.addEventListener("pointerdown", hideTip);
document.addEventListener("scroll", hideTip, true);

// ---- the tour ----

const p = (text) => el("p", {}, text);
/** Shilshole Bay Buoy 10, on the sample chart. */
const BUOY = { x: xOf(-122.406013), y: yOf(47.668175) };

/** Buttons for a few zoom levels, the one shown marked. */
function levelChoices(zooms) {
  const box = el("div", { className: "choices" });
  const mark = () => {
    for (const b of box.children) b.classList.toggle("on", Number(b.dataset.z) === level);
  };
  box.append(...zooms.map((z) => {
    const b = el("button", { onclick: () => { setLevel(z); mark(); } }, `Zoom ${z}`);
    b.dataset.z = z;
    return b;
  }));
  mark();
  return box;
}

/** Buttons for the sample cell or its tiles, in place of each other on the map. */
function cellOrTiles() {
  const cell = active;
  const tiles = files.find((f) => f.shown && f !== cell);
  const box = el("div", { className: "choices" });
  const show = (button, z) => {
    cell.shown = z === null;
    tiles.shown = z !== null;
    for (const b of box.children) b.classList.toggle("on", b === button);
    listFiles();
    setLevel(z);
  };
  box.append(...[["The cell", null], ["Tiles, zoom 11", 11], ["Tiles, zoom 16", 16]].map(([words, z]) => {
    const b = el("button", { onclick: () => show(b, z) }, words);
    return b;
  }));
  show(box.firstChild, null);
  return box;
}

/** The same bit of coast as a small picture blown up, and as a shape. */
function rasterAndVector() {
  const paintCoast = (c, size) => {
    const s = size / 100;
    c.fillStyle = "#a9cbe6";
    c.fillRect(0, 0, size, size);
    c.fillStyle = "#f0d58a";
    c.strokeStyle = "#3d3d3d";
    c.lineWidth = 2.5 * s;
    c.beginPath();
    c.moveTo(-5 * s, 45 * s);
    c.bezierCurveTo(20 * s, 20 * s, 40 * s, 80 * s, 60 * s, 55 * s);
    c.bezierCurveTo(75 * s, 35 * s, 85 * s, 60 * s, 105 * s, 50 * s);
    c.lineTo(105 * s, 105 * s);
    c.lineTo(-5 * s, 105 * s);
    c.fill();
    c.stroke();
    c.fillStyle = "#c92a2a";
    c.beginPath();
    c.arc(62 * s, 25 * s, 7 * s, 0, 2 * Math.PI);
    c.fill();
  };
  const canvas = el("canvas", { width: 680, height: 350 });
  const c = canvas.getContext("2d");
  const small = el("canvas", { width: 20, height: 20 });
  paintCoast(small.getContext("2d"), 20);
  c.imageSmoothingEnabled = false;
  c.drawImage(small, 0, 0, 320, 320);
  c.save();
  c.translate(360, 0);
  c.beginPath();
  c.rect(0, 0, 320, 320);
  c.clip();
  paintCoast(c, 320);
  c.restore();
  c.fillStyle = getComputedStyle(document.body).color;
  c.font = "24px system-ui, sans-serif";
  c.textAlign = "center";
  c.fillText("Raster, zoomed in", 160, 346);
  c.fillText("Vector, zoomed in", 520, 346);
  return canvas;
}

/** Four real rows of a file's tiles table. */
async function rowsOf(file, z) {
  const tiles = await ask("/sizes", { file: file.path, z, x0: 0, x1: 1, y0: 0, y1: 1 });
  const row = (cells, tag = "td") => el("tr", {}, ...cells.map((c) => el(tag, {}, c)));
  return el("table", {}, row(["zoom", "column", "row", "data"], "th"),
    ...tiles.map((t) => row([z, t.x, 2 ** z - 1 - t.y, bytes(t.bytes)])));
}

/** Each step: the file it shows (and another under it), what it does to the page, what it's about
 *  (framed), its text. `part` starts a part of the tour, which has a button on the card. */
const STEPS = [
  {
    part: "Map tiles",
    title: "The world as a square",
    file: "world",
    enter: () => setLevel(0),
    text: () => [
      p("Welcome. This tour has four parts, with a button for each above: how digital maps are cut into tiles, how to look inside a file of them, the ENC cells that charts are published as, and how all the charts fit together. You can try things on the page at any point."),
      p("Online maps flatten the Earth into a square, with a projection called Web Mercator. Charts use a Mercator projection too, because a straight line on it is a steady compass course."),
      p("The price is size. Greenland looks as large as Africa here, and Africa is really 14 times larger. The stretching grows toward the poles, so the map stops at 85° north and south."),
    ],
  },
  {
    title: "Cut into tiles",
    file: "world",
    enter: () => setLevel(1),
    text: () => [
      p("A detailed map of the world is far too large to load at once. It's cut into square tiles, and an app loads only the ones on screen."),
      p("At zoom 0 the whole world is one tile. Each level cuts every tile into four, with room for more detail: 1, 4, 16, 64 tiles and so on. Try it:"),
      levelChoices([0, 1, 2, 3]),
      p("Harbor charts go down to about zoom 16, where a tile is some 400 meters wide in Seattle."),
    ],
  },
  {
    title: "Every tile has an address",
    file: "world",
    enter: () => {
      clicked = { x: 0.375, y: 0.375 };
      setLevel(2);
    },
    text: () => [
      p("An address is zoom / column / row. Columns count from the west and rows from the north, starting at 0."),
      p("The tile with the blue outline is 2/1/1: zoom 2, second column, second row. Click others to see their addresses."),
      p("To draw any place, an app works out from the zoom which addresses are on screen, and asks for those tiles."),
    ],
  },
  {
    title: "Pictures or shapes",
    file: "world",
    enter: () => {
      clicked = null;
      setLevel(2);
    },
    text: () => [
      rasterAndVector(),
      p("A raster tile is a finished picture. Satellite photos and scanned paper charts are raster, and they turn blocky when enlarged."),
      p("A vector tile holds the shapes themselves: points, lines and areas, each with facts such as a name or a depth. The app draws them, so it can keep lines sharp, switch to night colors, or show depths in feet, all from the same tiles."),
    ],
  },
  {
    part: "MBTiles files",
    title: "MBTiles: a map in one file",
    file: "world",
    frame: "#metadata",
    enter: () => setLevel(1),
    text: async () => [
      p("An MBTiles file holds all of a map's tiles, so it works with no internet, as on a boat. Inside is a small database (SQLite) with two tables."),
      p("One is called tiles, with a row for each tile. These are the four at zoom 1 in this file:"),
      await rowsOf(active, 1),
      p("Rows are counted from the south in the file, the opposite of tile addresses. This tool shows both."),
      p("The other table, metadata, describes the map. It's framed on the left."),
    ],
  },
  {
    title: "A real chart",
    file: "chart",
    frame: "#files",
    text: () => [
      p("This is NOAA's chart of Shilshole Bay in Seattle, made into tiles by the app's own chart compiler."),
      p("chartscope draws what the tiles hold, in one color for each kind of thing. The app draws the same tiles with proper chart symbols."),
      p("Scroll to zoom and drag to move. The squares are tiles, each with its address and size."),
    ],
  },
  {
    title: "Zoom levels",
    file: "chart",
    frame: "#zooms",
    text: () => {
      const { zooms } = active.info;
      const deepest = zooms.at(-1);
      return [
        p(`This chart has ${zooms.length} levels. The deepest, zoom ${deepest.z}, takes ${deepest.tiles.toLocaleString()} tiles of ${bytes(Math.round(deepest.bytes / deepest.tiles))} on average; far out, a single tile holds all of it.`),
        p("The chart compiler chooses which levels to make from the chart's scale. A harbor chart is for looking closely, and a coastal chart fills in when you zoom out."),
        p("Click a row to stay on that level's tiles while you zoom. Click it again to follow the map."),
      ];
    },
  },
  {
    title: "Layers",
    file: "chart",
    frame: "#layers-part",
    text: () => [
      p("The things in a tile are called features, and they're sorted into layers: soundings in one, buoys in another. A map style says how to draw each layer."),
      p("Uncheck layers to hide them. None, then one layer, shows it on its own."),
      p("Anything with a dotted line under it has an explanation. Rest the pointer on a layer's name to see what's in it."),
    ],
  },
  {
    title: "Look inside a tile",
    file: "chart",
    frame: "#right",
    onMap: true,
    enter: () => {
      clicked = { ...BUOY };
      glide({ ...BUOY, zoom: 14.6 });
    },
    text: () => [
      p("The map went to a buoy in Shilshole Bay and clicked it. At the top right are the facts about that tile, then every feature under the click."),
      p("Open a feature to see its properties, the facts the app draws it from. Below that is everything else in the tile, layer by layer."),
      p("Click somewhere else on the map to compare."),
    ],
  },
  {
    title: "When things appear",
    file: "chart",
    frame: "#map",
    enter: () => {
      $("fade").checked = true;
      // Few layers, to see the buoys and soundings among them.
      const few = ["under", "depare", "coalne", "soundg", "marks"];
      active.hidden = new Set(active.layers.filter((l) => !few.includes(l)));
      listLayers();
      clicked = null;
      inspect();
      glide({ ...BUOY, zoom: 10 });
    },
    text: () => [
      p("Zoomed out, there isn't room for everything. The compiler finds the zoom from which each buoy, light and depth has room among the more important ones around it: the property room."),
      p("The map is at zoom 10 and the buoy in the ring has room from 10.5, so it's faded. Scroll in slowly over the bay and watch the buoys turn solid one after another, and the soundings after them."),
      p("When something is missing in the app, its room is a good first thing to check. Names have minz instead, from the chart's own limit."),
    ],
  },
  {
    title: "Detail depends on the level",
    file: "chart",
    frame: "#map",
    enter: () => {
      clicked = null;
      setLevel(11);
      glide({ x: xOf(-122.4085), y: yOf(47.6805), zoom: 14.8 });
    },
    text: () => [
      p("Detail too small to see at a level is dropped from its tiles, which keeps them small. This is the marina in Shilshole Bay, with the tiles of each level enlarged to the same size:"),
      levelChoices([11, 13, 16]),
      p("Switch levels and watch the piers and the shoreline sharpen."),
    ],
  },
  {
    part: "ENC cells",
    title: "A chart as it's published",
    file: "cell",
    text: () => [
      p("An ENC is an electronic navigational chart, and a cell is one chart. This is NOAA's harbor chart of Shilshole Bay in Seattle. The app downloads cells like this one and makes its map tiles from them."),
      p("The file format is called S-57. There's no picture in it and there are no zoom levels. It's a list of what's on the chart, each buoy, depth and piece of coastline once, with its position."),
      p("chartscope draws them plainly, in one color for each kind of thing. The chart symbols you know are added by the app."),
    ],
  },
  {
    title: "What the chart says about itself",
    file: "cell",
    frame: "#cell-facts",
    text: () => [
      p("The name says something already. In US5SEAGK, US is the country and 5 means a harbor chart. The digit goes from 1, for crossing an ocean, to 6, for a berth."),
      p(`The scale is 1:${active.info.scale.toLocaleString()}, and from that the app makes tiles of this chart for zoom ${active.info.zooms.join(" to ")}.`),
      p("Depths and heights are each measured from a water level, and the chart says which. Rest the pointer on a dotted name for more."),
    ],
  },
  {
    title: "Corrections come as updates",
    file: "cell",
    frame: "#updates-part",
    onMap: true,
    enter: () => {
      clicked = { x: xOf(-122.40833), y: yOf(47.67245) };
      glide({ ...clicked, zoom: 15.5 });
    },
    text: () => [
      p("The chart itself is the .000 file. Corrections come out as small files next to it, .001, .002 and so on, each with only what changed. A new edition starts over with none."),
      p("The map went to one side of the dredged channel into the bay. At the top right is what the chart says about it: DRVAL1, the shallowest depth, is 2.9 meters."),
      p("Now uncheck Apply on the left, and it goes back to 4.6 meters. The update brought in a newer survey that found less water there."),
    ],
  },
  {
    title: "Everything has a class",
    file: "cell",
    frame: "#layers-part",
    text: () => [
      p("The things on a chart are called objects, and each belongs to a class with a short name. BOYLAT is a buoy that marks the side of a channel, SOUNDG a measured depth, DEPARE an area between two depths. The number is how many there are."),
      p("None, then one class, shows it on its own. Try LIGHTS."),
      p("The panel on the right has the same list, under In the cell. Open a class there, and click an object to go to it on the map."),
    ],
  },
  {
    title: "Look at one object",
    file: "cell",
    frame: "#right",
    onMap: true,
    enter: () => {
      clicked = { ...BUOY };
      glide({ ...BUOY, zoom: 15 });
    },
    text: () => [
      p("The map went to a buoy and clicked it. On the right is what the chart says about it, as attributes: its shape, its color, which side of the channel it marks."),
      p("The chart stores most of them as numbers, S-57's codes. Their meaning is written next to them."),
      p("Below the buoy are the areas it's in. Some are never drawn, such as how well the water was surveyed (M_QUAL). Click anywhere else on the map to see what's there."),
    ],
  },
  {
    title: "What shows from how far out",
    file: "cell",
    frame: "#map",
    enter: () => {
      $("fade").checked = true;
      glide({ x: xOf(-122.424), y: yOf(47.67), zoom: 13 });
    },
    text: () => [
      p("Too much on screen makes a chart hard to read, so many objects have a limit, SCAMIN: the smallest scale to show them at. chartscope fades what's past its limit at the map's zoom."),
      p("The map is at zoom 13. Scroll in slowly: the buoys and lights turn solid at 13.6, and the soundings at 14.4. The coast, the land and most rocks have no limit, so they always show."),
      p("The app follows this limit for names only, which its tiles carry as minz. Everything else goes by one table for all charts and by the room there is, so the detail doesn't jump where two charts meet."),
    ],
  },
  {
    title: "From the cell to the tiles",
    file: "cell",
    also: "chart",
    frame: "#map",
    enter: () => glide({ x: xOf(-122.4085), y: yOf(47.6805), zoom: 14.8 }),
    text: () => [
      p("Two files are open now: the cell, and the tiles the app made from it. This is the marina in Shilshole Bay. Switch between them:"),
      cellOrTiles(),
      p("The tiles for zoom 11 leave out most of the small shapes. Those for zoom 16 follow the cell closely."),
      p("When something looks wrong in the app, this shows whether it's in the chart or came from making the tiles. With your own files, use the checkboxes at the top left. Check both to draw one over the other."),
    ],
  },
  {
    title: "Your own files",
    file: "cell",
    frame: "#open",
    text: () => [
      p("Open… has a button for each place with chart files on this computer. The app's ENC cells has every chart you downloaded in the app: type part of a name to find one, and open its .000 file."),
      p("The app's charts has the tiles made from them, all in one MBTiles file. Under Files to download are a few public maps, and any NOAA chart by name."),
      p("The Tour button brings this tour back. With a cell open, it starts at the part about cells."),
    ],
  },
  {
    part: "All charts",
    title: "Charts over charts",
    file: "set",
    enter: () => {
      clicked = null;
      Object.assign(active.set, { selected: null, raised: null });
      const { x, y } = placeToShow(active.set);
      setLevel(null);
      glide({ x, y, zoom: 7.2 });
    },
    text: () => [
      p("These are the charts on this computer, all together. Each outline is one chart, and its color says what it's made for, from crossing an ocean to entering a harbor. The colors are listed on the left. The land and names are there to show you where you are."),
      p("Charts of different scales cover the same water. At each zoom the app uses the most detailed chart that has begun by then. Dashed outlines are charts that come in closer, each with the zoom it starts at."),
      p("Scroll in slowly and watch them take over."),
    ],
  },
  {
    title: "The charts under one place",
    file: "set",
    frame: "#right",
    onMap: true,
    enter: () => {
      clicked = { ...placeToShow(active.set) };
      // As after a click there at the zoom the map is on its way to.
      Object.assign(active.set, { selected: usedOf(chartsAt(active.set, clicked), 10), raised: null, clicked });
      setLevel(null);
      glide({ ...clicked, zoom: 10.6 });
    },
    text: () => {
      const stack = chartsAt(active.set, clicked);
      return [
        p(`The map went to a place that ${stack.length} charts cover. They're at the top right, the most detailed first: ${chartScale(stack[0])} to ${chartScale(stack.at(-1))}.`),
        p("Each column is a zoom level. The filled square is the chart the app uses at that zoom, and an outlined one has tiles there too, but a more detailed chart hides them."),
        p("Click a zoom number to see that zoom's charts on the map."),
        p("Click a chart in the list to show it on top of the others, whatever the zoom. Double-click it to look inside. The map stays where it is."),
      ];
    },
  },
  {
    title: "The charts next door",
    file: "set",
    frame: "#right",
    onMap: true,
    enter: () => {
      clicked = { ...placeToShow(active.set) };
      const chart = chartsAt(active.set, clicked)[0];
      // As after a click there, but with the most detailed chart whatever the zoom.
      Object.assign(active.set, { selected: chart, raised: null, clicked });
      goToChart(chart);
      setLevel(chart.zooms[0]);
    },
    text: () => {
      const { next, coarser } = relativesOf(active.set, active.set.selected);
      return [
        p(`${active.set.selected.name} has the thick blue outline, and the ${next.length} charts next to it are shaded blue. Under Next to it on the right is which way each one lies.`),
        p(`Below that are the ${coarser.length} charts with less detail over the same water. Point at a chart in a list to see it on the map, and click it to choose it.`),
        p("Look inside shows the chosen chart by itself, with everything in it. All charts at the top left brings you back."),
      ];
    },
  },
  {
    title: "Across the edge",
    file: "set",
    frame: "#map",
    enter: () => {
      clicked = null;
      Object.assign(active.set, { selected: null, raised: null });
      $("contents").checked = true;
      $("contents").onchange();
      const [x0, y0, , y1] = chartsAt(active.set, placeToShow(active.set))[0].box;
      setLevel(null);
      glide({ x: x0, y: (y0 + y1) / 2, zoom: 12.6 });
    },
    text: () => [
      p("With Depths and marks checked, each chart is drawn where the app uses it. The map is at the edge between two charts."),
      p("Follow a depth contour or the coastline across the edge. Charts are surveyed and updated one by one, so they don't always meet exactly."),
      p("Zoom out and in again to compare a coarse chart with the detailed ones over it. A coarse chart is made with fewer depths and a simpler coastline, so it can be read from far out."),
    ],
  },
  {
    title: "Search, and where names come from",
    file: "set",
    frame: "#find-part",
    enter: () => {
      clicked = null;
      Object.assign(active.set, { selected: null, raised: null });
      $("contents").checked = false;
      $("contents").onchange();
      glide({ ...placeToShow(active.set), zoom: 8.5 });
      $("find").value = "island";
    },
    text: async () => {
      await searchCharts();
      return [
        p("Charts have no loose text on them. Every name belongs to an object, in its attribute OBJNAM, and the app decides where to write it."),
        p("The land's names are in three classes. An island's is on the land itself (LNDARE). A town's is on its built-up area (BUAARE). Points, hills, parks and peninsulas have a land region (LNDRGN), drawn over the land. Names of waters are in SEAARE."),
        p("The search on the left looked for island in everything your charts say. Open a group to mark its results on the map, and click a result to see the object in its chart."),
        p("Try the name of a place you know, or a kind of object, such as land region."),
      ];
    },
  },
];

/** A place that several charts cover: the tour's buoy, or where the user's own charts are. */
function placeToShow(set) {
  if (set.place) return set.place;
  const many = (at) => chartsAt(set, at).length;
  set.place = BUOY;
  if (many(BUOY) >= 3) return set.place;
  // The detailed ones are at the end. A few hundred are enough to find a good place.
  for (const chart of set.charts.slice(-300)) {
    const points = samplesOf(chart);
    if (!points.length) continue;
    const [x, y] = points[points.length >> 1];
    if (many({ x, y }) > many(set.place)) set.place = { x, y };
  }
  return set.place;
}

/** The path of a step's file. */
async function tourFile(name) {
  if (name !== "set") return ask("/sample", { name });
  const folder = await folderOfCharts(active?.cell ? active : null);
  if (!folder) throw new Error("this part uses the app's charts, and there are none on this computer. Download some in the app first.");
  return folder;
}

/** While it runs: { step, saved }. */
let tour = null;

/** The first step of each part. */
const PARTS = STEPS.flatMap((s, i) => (s.part ? [i] : []));
const partOf = (i) => PARTS.findLastIndex((first) => first <= i);

/** From its beginning, or the part about the kind of file being looked at. */
async function startTour(step = 0) {
  if (tour) return;
  localStorage.setItem("toured", "yes");
  tour = {
    step,
    // To put the page back as it was.
    saved: {
      files: [...files], shown: files.filter((f) => f.shown), active, level, clicked,
      view: { ...view }, fade: $("fade").checked, contents: $("contents").checked,
      find: $("find").value, findOne: $("find-one").checked, searches,
    },
  };
  await showStep(step);
}

async function endTour() {
  const { saved } = tour;
  for (const f of files) if (!saved.files.includes(f)) f.hidden.clear();
  tour = null;
  gliding = null;
  $("card").hidden = $("spot").hidden = true;
  $("fade").checked = saved.fade;
  $("contents").checked = saved.contents;
  $("find").value = saved.find;
  $("find-one").checked = saved.findOne;
  // With no files of the user's, the sample chart stays, to go on looking around in.
  if (saved.files.length) {
    for (const f of files.filter((f) => !saved.files.includes(f))) closeFile(f);
    if (files.includes(saved.active)) choose(saved.active);
    for (const f of files) f.shown = saved.shown.includes(f);
    Object.assign(view, saved.view);
    clicked = saved.clicked;
    listFiles();
    setLevel(saved.level);
  } else {
    const world = files.find((f) => f.name === "World.mbtiles");
    if (world) closeFile(world);
    aboutFile();
    setLevel(null);
  }
  // For the file that's on the map again, not the tour's.
  if (searches !== saved.searches) searchCharts();
}

async function showStep(i) {
  tour.step = i;
  const step = STEPS[i];
  const still = () => tour?.step === i;
  gliding = null;
  let body;
  try {
    const path = await tourFile(step.file);
    if (!still()) return;
    if (active?.path !== path) {
      if (!files.some((f) => f.path === path)) await openFile(path);
      if (!still()) return;
      choose(files.find((f) => f.path === path));
    }
    if (active.error) throw new Error(active.error);
    if (active.baseOnly) {
      active.baseOnly = false;
      await readCell(active);
      aboutFile();
    }
    let under = null;
    if (step.also) {
      under = await ask("/sample", { name: step.also });
      if (!files.some((f) => f.path === under)) await openFile(under);
    }
    if (!still()) return;
    for (const f of files) f.shown = f === active || f.path === under;
    listFiles();
    level = null;
    for (const f of files) if (f.shown) f.hidden.clear();
    listLayers();
    goTo(boxOf(active));
    clicked = lit = null;
    if (step.enter) step.enter();
    draw();
    inspect();
    body = await step.text();
  } catch (e) {
    body = [el("p", { className: "error" }, `The sample can't be shown: ${e.message}`)];
  }
  if (!still()) return;
  const part = partOf(i);
  const next = PARTS[part + 1] ?? STEPS.length;
  $("card-parts").replaceChildren(...PARTS.map((first, k) =>
    el("button", { className: k === part ? "small on" : "small", onclick: () => showStep(first) }, STEPS[first].part)));
  $("card-count").textContent = `${i + 1 - PARTS[part]} of ${next - PARTS[part]}`;
  $("card-title").textContent = step.title;
  $("card-body").replaceChildren(...body);
  $("card-back").disabled = i === 0;
  $("card-next").textContent = i === STEPS.length - 1 ? "Done" : i + 1 === next ? `Next: ${STEPS[next].part}` : "Next";
  $("card").className = step.onMap ? "on-map" : "";
  $("card").hidden = false;
  $("card").scrollTop = 0;
  if (step.frame) document.querySelector(step.frame).scrollIntoView({ block: "nearest" });
  frame();
  $("card-next").focus({ preventScroll: true });
}

/** The frame around what a step is about, kept to the part of it on screen. */
function frame() {
  const step = tour && STEPS[tour.step];
  $("spot").hidden = !step?.frame;
  if (!step?.frame) return;
  const about = document.querySelector(step.frame);
  const [a, b] = [about.getBoundingClientRect(), about.closest("aside, main").getBoundingClientRect()];
  const [left, top] = [Math.max(a.left - 4, b.left + 3), Math.max(a.top - 4, b.top + 3)];
  const [right, bottom] = [Math.min(a.right + 4, b.right - 3), Math.min(a.bottom + 4, b.bottom - 3)];
  $("spot").style.cssText = `left:${left}px;top:${top}px;width:${Math.max(0, right - left)}px;height:${Math.max(0, bottom - top)}px`;
}

/** Moves the map there smoothly, so it's clear where it went. */
let gliding = null;
function glide(to) {
  const from = { ...view };
  const run = (gliding = {});
  const ms = matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 900;
  const begin = performance.now();
  const move = (now) => {
    if (gliding !== run) return;
    const t = ms ? Math.min(1, Math.max(0, now - begin) / ms) : 1;
    const eased = t * t * (3 - 2 * t);
    for (const k of ["x", "y", "zoom"]) view[k] = from[k] + (to[k] - from[k]) * eased;
    draw();
    if (t < 1) return requestAnimationFrame(move);
    gliding = null;
    inspect();
  };
  requestAnimationFrame(move);
}

$("tour").onclick = () => startTour(PARTS[!active?.info ? 0 : active.set ? 3 : active.cell ? 2 : 1]);
$("card-skip").onclick = endTour;
$("card-back").onclick = () => showStep(tour.step - 1);
$("card-next").onclick = () => (tour.step === STEPS.length - 1 ? endTour() : showStep(tour.step + 1));
// The user's own move of the map wins over the tour's.
for (const type of ["pointerdown", "wheel"]) $("canvas").addEventListener(type, () => { gliding = null; });
window.addEventListener("resize", frame);
$("left").addEventListener("scroll", frame);
document.addEventListener("keydown", (e) => {
  if (!tour || $("card").hidden || $("dialog").open || e.target.matches("input, select")) return;
  if (e.key === "Escape") endTour();
  else if (e.key === "ArrowRight") $("card-next").click();
  else if (e.key === "ArrowLeft") $("card-back").click();
});
