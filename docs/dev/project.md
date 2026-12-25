# The project: platforms, stack, layout, environment, code style

## What this is
**OpenWater Chartplotter** (openwaterplotter.com; Q8): a from-scratch marine chart plotter for recreational sailors.
User-visible text uses that name; code names (`chartcore`, `chartplotter`, the app data folder) stay "ChartPlotter".
- **Targets:** Raspberry Pi 4/5 (primary; reference device is a Pi 4B **2 GB** with the official 7" touchscreen), the F10R 10" panel PC (Debian, runs the Pi build; Q18), Android (must feel native), Windows (development, testing, secondary use), Linux on Intel (Mint, Ubuntu, Debian: builds with `tools/build-desktop.sh`; packages planned, Q23).
- **Status:** in beta on every platform; see `docs/05-roadmap.md`.
- **Stack (ADR-0002, accepted):** Rust shared core `chartcore` → Kotlin/Jetpack Compose app on Android (via UniFFI), and a C++/QML Qt 6 app on Pi/Windows (via `cxx`). MapLibre Native renders all charts.
- **Charts:** S-57 ENCs from NOAA, downloaded and converted to vector-tile MBTiles on the device (ADR-0003).
- **Data:** NMEA 0183, NMEA 2000, Signal K, built-in/USB GPS.
- **Distribution (ADR-0007):** Windows: MSIX in the Microsoft Store (`tools/package-msix.ps1`). Pi: `.deb` packages in a signed apt repository (apt.openwaterplotter.com); runs on demand from the desktop, boot-to-app is an opt-in setting. Android: the Play Store.

## Repo layout
```
core/         Rust workspace: units, latlon, nmea0183, n2k, ais, vessel, enc, charts, settings, tides, gpx, weather, astro, tz, chartcore, chartcore-ffi (C++), chartcore-uniffi (Kotlin); docs/03 §3.3.1a
app-android/  Kotlin + Compose + MapLibre Android (Gradle)
app-desktop/  C++ + QML + MapLibre Native Qt (CMake) — Pi, Windows, Linux
sim/          chartsim: simulator service + web UI
style/        the built-in world base map (basemap/)
brand/        OpenWater logo (SVG/PNG), app icons and boot splash; made by tools/brand/
testdata/     sample ENC cells, recordings, scenarios; testdata/downloads/ (not committed) the map fonts (tools/fetch-fonts.py) and larger test data
tools/        build, packaging, fuzzing and device scripts; chartscope/, for looking inside chart files
docs/         design documentation
```

## Environment
- Windows 11 or Linux (Debian 13, Ubuntu 24.04). Pi cross-builds run in Debian: WSL2's on Windows.
- Setup guides: `docs/setup/windows-dev-setup.md`, `docs/setup/linux-dev-setup.md`,
  `docs/setup/raspberry-pi-setup.md`. On Windows, `tools/check-env.ps1` checks the toolchain.

## Code style
- Rust: `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`. Errors use `thiserror` in libraries.
- C++: C++20, Qt naming conventions in QObject code. No formatter is configured yet.
- Kotlin: the official Kotlin style. No linter is configured yet.
- Commits: small, imperative subject line, body explains *why*, reference requirement IDs.
- Spelling: text the user sees is American ("Colors", "gray", "canceled", "meters"). Our own
  identifiers are British (`colour`, `harbour`, `metres`, `centre`, `catalogue`, `Cancelled`),
  so `CellStatus::Cancelled` showing "canceled" follows the rule. Names from outside, such as
  Signal K paths (`fromCenter`), library types (`tiny_skia::Color`) and MapLibre style keys
  (`text-color`), keep their own spelling.
