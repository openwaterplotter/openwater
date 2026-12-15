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
name, colour token, line style, display category, depth values and SCAMIN. They are rendered
by **MapLibre Native** with a **generated style** for each palette (day/dusk/night).

- Settings that depend on the user (safety contour/depth, shallow/deep contours, display category, text/soundings, units) are applied with **MapLibre style expressions** over feature properties. Changing a setting therefore restyles the chart instantly, without recompiling.
- Geometry-generating symbology (centred area symbols, complex line styles, and light sectors when they're drawn) is produced at compile time. Light sectors aren't drawn yet: a light is its flare, its sectors are in the tap card's words (FR-CHT-007, R2).
- Best-scale selection and cell overlap are handled at compile time: each tile zoom band takes the most detailed usable band for each area, and lower-scale data is clipped where better data exists.
- The S-57 reader is written in Rust (`enc::iso8211`, `enc::s57`). GDAL's S-57 driver is used in **tests only**, as an independent oracle. This keeps GDAL out of the Android and Pi binaries.
- Import can run on the device, or on the desktop with the resulting MBTiles copied to the Pi (NFR-PERF-007).

## Alternatives
- **Custom S-52 renderer** (OpenGL ES / wgpu) reading a SENC-like format: the highest fidelity, but very expensive to build twice or abstract, and it duplicates what MapLibre already provides.
- **Server-side conversion** (cloud): breaks the offline-first principle.

## Consequences
- ✅ One renderer for every chart type. GPU-accelerated, tested at scale, with smooth zoom and rotation.
- ✅ Opens a path to S-101 later: only a new reader and portrayal step are needed. The tile output stays the same.
- ⚠️ Some S-52 behaviour is hard to express in a MapLibre style (e.g. exact SCAMIN semantics, text grouping, symbol rotation relative to north-up vs course-up). Expect approximations. Document deviations from S-52 in a conformance table.
- ⚠️ Import is CPU-heavy. It needs progress reporting, resume and incremental application of ENC updates.
