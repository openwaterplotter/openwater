# chartscope: looking inside chart files

**chartscope** (in `tools/chartscope/`, its own Cargo workspace; same fmt/clippy/test commands as the core's, in
`CLAUDE.md`) shows what's in an MBTiles file: our compiled chart sets, or files from elsewhere, vector or raster.
A developer tool, never shipped with the app. To have it in the Start menu (run again to update it; `-Remove` takes it out):
```
powershell -ExecutionPolicy Bypass -File tools\chartscope\install.ps1
```
Or from its folder:
```
cargo run --release                                    # its window, with the Open dialog
cargo run --release -- ../../testdata/downloads/charts # every .mbtiles file in a folder
cargo run -- --serve <file> --port 8191                # no window: the page, for any browser
```
The window is Microsoft Edge in app mode with a profile of its own (`src/window.rs`), showing the page that
chartscope serves on http://localhost:8190; chartscope ends when its last window closes. Release builds have no
console, so use a debug build to see messages. Outside Windows it only serves the page.

The first time, a tour explains tiles, MBTiles files and the tool itself; the **Tour** button brings it back. It shows
two files of its own, made in the temporary folder when first needed: the world's outline and NOAA's chart US5SEAGK
(`src/sample.rs`). Anything with a dotted line under it has an explanation on hover. The texts of both are in
`web/learn.js`: a new layer, or a new property in the tiles, gets its explanation there.

In the window:
- **Zoom levels:** tiles and sizes by zoom. A row shows that level's tiles whatever the map's zoom; its largest
  tile's size goes to that tile.
- **The map** draws each tile's own shapes, without the app's symbols. Its zoom is the app's (MapLibre's, 512-pixel
  tiles). With too many tiles on screen it shows their sizes instead: darker is larger.
- **A click** lists the features there and everything in the tile, with their properties. The place stays chosen when
  the level changes, so the same spot can be compared from zoom to zoom.
- **Past the edge** draws the clicked tile's shapes where they go past its edge (the compiler's buffer).
- **Fade below minz** (our chart sets) fades features whose `minz`, from the chart's SCAMIN, is above the map's zoom.
  The app hides most of these; a few layers ignore `minz` (`core/enc/src/style.rs`).
- **Comparing files:** a click on a file shows it in place of the last one; its checkbox draws it as well. Raster
  files go underneath, the chosen file on top. Double-click goes to the file's area.

Files are opened read-only for each request and not kept open, so the app can replace its chart sets meanwhile.
The page answers this computer only.

Still to come (issue #68): opening ENC cells, and following one object from its cell to the tiles.
