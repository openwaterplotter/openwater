# ADR-0003: Chart pipeline — compile S-57 to vector tiles, render with MapLibre

- **Status:** Accepted. Built on every platform; validated by spike S2 (2026-10-17).
- **Spike S2 (2026-10-17):** the approach works. A Rust reader (matching GDAL on NOAA's US5SEAGK)
  compiles one harbour cell into vector tiles in ~80 ms; MapLibre draws it on the Pi at ~49 fps
  (1080p, pan and zoom); and the safety contour, depth shades and sounding emphasis change at run
  time through paint-property expressions alone.

## Context
S-57 ENCs need S-52 symbology: lookup tables plus *conditional symbology procedures*
(depth-dependent colouring, contour selection, sounding symbols, light sectors, hazard
isolation). Traditional plotters (including OpenCPN) parse cells into an internal format
(OpenCPN uses "SENC") and render them with a custom S-52 engine. That engine is a large and
complex code base for each platform. We also need MBTiles, which are tile-native.

## Decision
Compile ENCs **once at import time** into **Mapbox Vector Tiles stored in MBTiles**, with one
set per installed chart collection. Each feature carries pre-evaluated S-52 properties: symbol
name, colour token, line style, display category, depth values and the zoom from which it has room. They are rendered
by **MapLibre Native** with a **generated style** for each palette (day/dusk/night).

- Settings that depend on the user (safety contour/depth, shallow/deep contours, display category, text/soundings, units) are applied with **MapLibre style expressions** over feature properties. Changing a setting therefore restyles the chart instantly, without recompiling.
- Geometry-generating symbology (centred area symbols, complex line styles, and light sectors when they're drawn) is produced at compile time. Light sectors aren't drawn yet: a light is its flare, its sectors are in the tap card's words (FR-CHT-007, R2).
- Best-scale selection and cell overlap are handled at compile time, by kind of thing (FR-CHT-002, issue #99):
  - **What shows from which zoom** is our own table (`detail.rs`). SCAMIN differs from chart to chart by up to five zoom levels for the same kind of thing, so where two charts met, the detail jumped. Names still go by it.
  - **Buoys, lights and point dangers** come from the most detailed chart covering them, at every zoom. Over all charts together, the compiler finds the zoom from which each has room among the more important ones around it (`rooms.rs`), and the style compares that with the table. Another table is another style, without compiling again. A red and a green mark facing each other across a channel are placed as one: NOAA's charts don't say which marks belong together, so the compiler pairs those nearest to each other (issue #109). Those pairs, marks of a danger (cardinal, isolated danger) and lights seen from far always show, overlapping where they must, in a layer of their own, as MapLibre can't let only some symbols of a layer overlap.
  - **Land and depths** come from the chart whose scale suits the zoom, coarsest drawn first. A coarser chart borrows a finer one's water where it has land, or one depth range for a whole river, until the finer one starts.
  - **Land and water are simplified together** for each zoom (`water.rs`): edges two areas share only once, so no gaps open between them, and never so far that edges cross, which MapLibre fills with false triangles. Water too narrow for its area to show is a line in a layer of its own.
  - **A chart drawn at twice its scale or more is marked** (`enlarged.rs`, FR-CHT-011): its depth areas carry `from`, the zoom that begins at, except where a more detailed chart is drawn over them. Every chart's outline and own scale are in the chart set too (`chart_outlines`), so the app can say how much the chart in the middle is enlarged, and show the stripes only beside a more detailed chart.
- **After a chart update, only what changed is made again** (`update.rs`, issue #74). What a chart draws depends on the charts around it and on all marks together, so there are no rules for how far an update reaches. Instead the chart set keeps, for each chart, a fingerprint of everything it's made from (`chart_facts`); a chart whose fingerprint is another one is cut again, and the tiles where its part differs are put together again. That happens in a copy of the chart set, which the app switches to when it's done. The result is the same as compiling all charts, and a test holds it to that. All are compiled after a change of `FORMAT`, or when more than half would be cut again. A feature's id in the tiles is its chart's number.
- The S-57 reader is written in Rust (`enc::iso8211`, `enc::s57`). GDAL's S-57 driver is used in **tests only**, as an independent oracle. This keeps GDAL out of the Android and Pi binaries.
- Import can run on the device, or on the desktop with the resulting MBTiles copied to the Pi (NFR-PERF-007).

## Alternatives
- **Custom S-52 renderer** (OpenGL ES / wgpu) reading a SENC-like format: the highest fidelity, but very expensive to build twice or abstract, and it duplicates what MapLibre already provides.
- **Server-side conversion** (cloud): breaks the offline-first principle.

## Consequences
- ✅ One renderer for every chart type. GPU-accelerated, tested at scale, with smooth zoom and rotation.
- ✅ Opens a path to S-101 later: only a new reader and portrayal step are needed. The tile output stays the same.
- ⚠️ Some S-52 behaviour is hard to express in a MapLibre style (e.g. text grouping, symbol rotation relative to north-up vs course-up). Expect approximations. Document deviations from S-52 in a conformance table.
- ⚠️ Import is CPU-heavy. It needs progress reporting, resume and incremental application of ENC updates.
