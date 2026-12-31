# chartscope: looking inside chart files

**chartscope** (in `tools/chartscope/`, its own Cargo workspace; same fmt/clippy/test commands as the core's, in
`CLAUDE.md`) shows what's in an MBTiles file (our compiled chart sets, or files from elsewhere, vector or
raster) and in an ENC cell, the chart as published. A developer tool, never shipped with the app. To have it in the
Start menu (run again to update it; `-Remove` takes it out):
```
powershell -ExecutionPolicy Bypass -File tools\chartscope\install.ps1
```
Or from its folder:
```
cargo run --release                                    # its window, with the Open dialog
cargo run --release -- ../../testdata/downloads/charts # a folder: its MBTiles files, and its ENC cells as All charts
cargo run --release -- ../../testdata/enc/US5SEAGK/US5SEAGK.000   # an ENC cell, with its updates
cargo run -- --serve <file> --port 8191                # no window: the page, for any browser
```
The window is Microsoft Edge in app mode with a profile of its own (`src/window.rs`), showing the page that
chartscope serves on http://localhost:8190 (another port when a program has that one); chartscope ends when its last window closes.
Started again, it opens another window of the one running, whose port is in `%LOCALAPPDATA%\chartscope\port`. Release builds have no
console: an error that stops chartscope is shown in a message box, and a debug build shows the rest. Outside Windows it only serves the page.

The first time, a tour in four parts explains map tiles, MBTiles files, ENC cells and how charts fit together; the
**Tour** button brings it back, at the part about the kind of file on the map.
It shows files of its own, made in the temporary folder when first needed: the world's outline and NOAA's chart US5SEAGK,
as a cell and as tiles (`src/sample.rs`). Anything with a dotted line under it has an explanation on hover. The texts of
both are in `web/learn.js`: a new layer, or a new property in the tiles, gets its explanation there. S-57's names and
the meanings of its numbers are in `web/s57.js`.

**Open** lists MBTiles files (`.mbtiles`) and ENC cells (`.000`) in a folder. Buttons go to the places that exist on
this computer (`places()` in `src/files.rs`); any other folder or file can be pasted in the box:

| Place | What's there |
|---|---|
| The app's charts | `%LOCALAPPDATA%\ChartPlotter\charts` (Linux: `~/.local/share/ChartPlotter/charts`). `chartset-N.mbtiles` is every chart of the app compiled into one file |
| The app's ENC cells | `cells\NAME\NAME.000` in that folder: NOAA's charts as downloaded, with their updates |
| The Store app's | The same two, in the folder Windows should keep for a computer with only the Store version (not tried on one yet) |
| Test data | `testdata/` of this repository |
| Files to download | Small public maps, vector and raster, and any NOAA chart by its name |

The app says which folder it uses under Settings, About, For bug reports: Charts folder. Another device's files have to be
copied over first: from the Pi `~/.local/share/ChartPlotter/charts`, from Android (with adb)
`/sdcard/Android/data/com.openwaterplotter.app/files/charts`. Downloads go to `chartscope/downloads` in the temporary
folder, and **Delete downloads** removes them (`src/downloads.rs`, which uses the app's own code to fetch and unpack).

With an MBTiles file in the window:
- **Zoom levels:** tiles and sizes by zoom. A row shows that level's tiles whatever the map's zoom; its largest
  tile's size goes to that tile.
- **The map** draws each tile's own shapes, without the app's symbols. Its zoom is the app's (MapLibre's, 512-pixel
  tiles). With too many tiles on screen for the chosen level it draws a coarser one, and says so; **Tile sizes** then
  colors the chosen level's tiles by size, darker for larger.
- **A click** lists the features there and everything in the tile, with their properties. The place stays chosen when
  the level changes, so the same spot can be compared from zoom to zoom.
- **Past the edge** draws the clicked tile's shapes where they go past its edge (the compiler's buffer).
- **Fade below minz or room** (our chart sets) fades features whose `room`, the zoom from which they have room among
  the others, is above the map's zoom; for names `minz`, from the chart's SCAMIN. The app hides these up to the zoom
  where it shows all of a kind, and shows nothing before the zoom its kind starts at (`core/enc/src/detail.rs`).

With an ENC cell (open its `.000` file; the app keeps its cells in `charts/cells`):
- **The cell's facts:** scale, intended use, edition, datums, coverage, and the zoom levels the app makes tiles of it for.
- **Updates:** the files next to the cell, and why one isn't used. Uncheck **Apply** to see the chart without them.
- **The map** draws every object plainly, in the color of the tile layer it goes to. Only what covers the cell like a
  mosaic (S-57's Group 1: depth areas, land...) is filled. Depths are in meters.
- **Charts around it** shows the land, outlines and names of the charts next to it, with a coarser chart's land beyond
  them. A click on one of them says which chart it is, and **Look inside**, or a double-click, goes there.
- **A click** lists the objects there, with their attributes. It says so when the app doesn't read an object's class, or
  reads it as another. **In the cell** lists them all by class; a click on one goes to it.
- **Fade below SCAMIN** fades what the chart itself says to hide at the map's zoom, before any of the compiler's rules.

**All charts** shows every cell of a folder at once (`web/set.js`, `src/set.rs`): the app's, those around the cell being
looked at, or a folder opened with **All ENC cells together**.
- **The map** has each chart's outline (M_COVR), in a color for its intended use, layered as the app does it: at each
  place the most detailed chart whose first zoom has come. Dashed ones come in closer, each with the zoom it starts at.
  **Charts for zoom** stays on one zoom's charts while the map moves.
- **Land and names** show what a chart covers: its own land, simplified, and its largest named waters, land regions and
  towns. Paler where no chart is used yet at that zoom. **Depths and marks** draws the charts themselves, each where
  it's used, with up to 12 on screen.
- **A click** chooses the chart the app uses at the place, or the one of the use shown on top.
- **Charts here** (`web/here.js`), at the top of the panel on the right: every chart over the clicked place, or over the
  middle of the map, and which one the app uses at each zoom. A click on one shows the charts of its use on top, whatever
  the zoom, until the one the app uses is clicked. A double-click looks inside it. The map stays where it is. A cell has
  the same list. The map and the panel say when the chosen chart is only a simple picture (land and names).
- **The chosen chart:** its neighbors of the same use and which way they lie, the coarser charts over the same water, and
  the more detailed ones inside it. **Zoom to chart** fits it on the map; **Look inside** (or a double-click on the map) shows it by itself, and
  **All charts** comes back.

The rule is the compiler's (`compile_with`), but by chart only. In the app a layer that the detailed chart shows only
later, such as its depths, stays the coarser chart's until then. Checked on 2026-12-23 against 8,000 objects in a chart
set of 1,225 cells: none gave way sooner than the page says.

**Search the charts** (with a cell or All charts on the map; `web/find.js`, `src/find.rs`) looks for a text in every
chart of the folder, or with **Only this chart** in the one on the map:
- **What it looks through:** chart names and titles, issue dates and datums, every attribute of every object, the classes
  by name or acronym (`land region`, `LNDRGN`), and S-57's numbers by their meaning (`green`). Not the soundings' depths,
  and not MBTiles files.
- **The results** are grouped by class and attribute, names (OBJNAM) first, with the 200 closest of each. All charts marks
  those of the open groups on the map. A click opens the chart at the object found, and closes the one opened for the last result.
- What it read stays in memory (chartscope then takes about 200 MB for 1,300 cells) until chartscope ends; a cell whose files changed is read
  again. The first search takes 1.5 seconds with a release build, the next ones less than half a second.

**Where the names on the map come from.** S-57 has no loose text: a name is the attribute OBJNAM of some object. Counted on
2026-12-28 in 1,304 cells:

| Class | Named | What the names are | In the app |
|---|---|---|---|
| LNDARE, land area | 4,155 of 38,702 | Islands and keys, rocks, and the mainland by its state (Washington) | Areas with a word for an island in the name: Island, Isle, Islet, Key, Cay, Cayo, Isla |
| LNDRGN, land region | 6,783 of 27,445 | Points, hills, parks, peninsulas. The others only say what the ground is (CATLND) | All |
| BUAARE, built-up area | 5,785 of 6,329 | Towns and parts of them | All |
| SEAARE, sea area | 12,462 of 12,488 | Bays, straits, shoals, canyons | All |
| LNDELV, land elevation | 238 of 2,143 | Summits | No |
| RIVERS, LAKARE | 2,293 of 21,166 | Rivers, creeks, lakes | No |

"All" is before SCAMIN, and of a place in several pieces only the large ones are named (`place_name` and `land` in
`core/enc/src/portrayal/items.rs`). A well-known city shows sooner than its SCAMIN says (`cities.rs`), and a place that crosses
several cells is named once (`repeated_names.rs`). Islands without such a word in their name have no label in the app, except
Martha's Vineyard and Nomans Land, and where a chart also has them as a town.

**Comparing files:** a click on a file shows it in place of the last one; its checkbox draws it as well, such as a cell
over the tiles made from it. Raster files go underneath, the chosen file on top. The clicked place stays the same.
Double-click goes to the file's area.

Files are opened read-only and not kept open, so the app can replace its chart sets meanwhile.
The page answers this computer only.

Still to come (issue #81): following one object from its cell to the tiles, and why it's missing where it is.
