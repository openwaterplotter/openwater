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
cargo run --release -- ../../testdata/downloads/charts # every chart file in a folder (not in its subfolders)
cargo run --release -- ../../testdata/enc/US5SEAGK/US5SEAGK.000   # an ENC cell, with its updates
cargo run -- --serve <file> --port 8191                # no window: the page, for any browser
```
The window is Microsoft Edge in app mode with a profile of its own (`src/window.rs`), showing the page that
chartscope serves on http://localhost:8190; chartscope ends when its last window closes. Release builds have no
console, so use a debug build to see messages. Outside Windows it only serves the page.

The first time, a tour explains tiles, MBTiles files, ENC cells and the tool itself; the **Tour** button brings it back.
It shows files of its own, made in the temporary folder when first needed: the world's outline and NOAA's chart US5SEAGK,
as a cell and as tiles (`src/sample.rs`). Anything with a dotted line under it has an explanation on hover. The texts of
both are in `web/learn.js`: a new layer, or a new property in the tiles, gets its explanation there. S-57's names and
the meanings of its numbers are in `web/s57.js`.

With an MBTiles file in the window:
- **Zoom levels:** tiles and sizes by zoom. A row shows that level's tiles whatever the map's zoom; its largest
  tile's size goes to that tile.
- **The map** draws each tile's own shapes, without the app's symbols. Its zoom is the app's (MapLibre's, 512-pixel
  tiles). With too many tiles on screen it shows their sizes instead: darker is larger.
- **A click** lists the features there and everything in the tile, with their properties. The place stays chosen when
  the level changes, so the same spot can be compared from zoom to zoom.
- **Past the edge** draws the clicked tile's shapes where they go past its edge (the compiler's buffer).
- **Fade below minz** (our chart sets) fades features whose `minz`, from the chart's SCAMIN, is above the map's zoom.
  The app hides most of these; a few layers ignore `minz` (`core/enc/src/style.rs`).

With an ENC cell (open its `.000` file; the app keeps its cells in `charts/cells`):
- **The cell's facts:** scale, intended use, edition, datums, coverage, and the zoom levels the app makes tiles of it for.
- **Updates:** the files next to the cell, and why one isn't used. Uncheck **Apply** to see the chart without them.
- **The map** draws every object plainly, in the color of the tile layer it goes to. Only what covers the cell like a
  mosaic (S-57's Group 1: depth areas, land...) is filled. Depths are in meters.
- **A click** lists the objects there, with their attributes. It says so when the app doesn't read an object's class, or
  reads it as another. **In the cell** lists them all by class; a click on one goes to it.
- **Fade below SCAMIN** fades what the chart itself says to hide at the map's zoom, before any of the compiler's rules.

**Comparing files:** a click on a file shows it in place of the last one; its checkbox draws it as well, such as a cell
over the tiles made from it. Raster files go underneath, the chosen file on top. The clicked place stays the same.
Double-click goes to the file's area.

Files are opened read-only for each request and not kept open, so the app can replace its chart sets meanwhile.
The page answers this computer only.

Still to come (issue #68): following one object from its cell to the tiles, and why it's missing where it is.
