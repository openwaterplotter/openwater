# OpenWater Chartplotter

([openwaterplotter.com](https://openwaterplotter.com); "ChartPlotter" in the code.) A new marine chart plotter for recreational sailors. It runs well on a
Raspberry Pi, feels native on Android, and runs on Windows for development and testing.

**Status:** in beta on every platform: the Microsoft Store, the Play Store and the Pi's apt
repository (apt.openwaterplotter.com). It has the MVP (charts and the
chart manager, own-ship, follow and course up, dangers ahead, tap to explain, routes, settings,
Wi-Fi setup, diagnostics, kiosk boot, first-run notice) and much of R2 since: markers, saved
routes and tracks with GPX import and export, tides and currents with the time slider, wind
forecasts, AIS with close-pass alarms, a Signal K client, NMEA 2000 from network gateways, the
anchor watch and the dashboard of tiles. It runs on a Pi 4B 2 GB and on a 10" RK3399 panel PC
(F10R) running Debian. Android has the same features. Still to do for the MVP exit: the 7-day
soak test. See [the roadmap](docs/05-roadmap.md) and [the development approach](docs/07-development-approach.md).

What's here:

| Folder | What |
|--------|------|
| [`core/`](core/) | Rust workspace: the shared core (`chartcore`); NMEA 0183, NMEA 2000 (`n2k`) and AIS decoders; the vessel model; the S-57 → vector-tile compiler (`enc`); the chart manager (`charts`); settings; tides, sun and moon, time zones, GPX and GRIB wind forecasts; and the C++ bridge. See [docs/03 §3.3.1a](docs/03-architecture.md) |
| [`app-desktop/`](app-desktop/) | The Pi / Windows / Linux app: C++ + QML, MapLibre Native Qt |
| [`sim/`](sim/) | `chartsim`: a simulated boat, ships and instruments on a web map, sending NMEA 0183 and NMEA 2000 over TCP and UDP and acting as a Signal K server; records and replays streams |
| [`style/`](style/) | The built-in world base map |
| [`tools/`](tools/) | Build, deploy, fuzzing and Raspberry Pi setup scripts |
| [`docs/`](docs/README.md) | Design documentation: requirements, architecture, ADRs, roadmap |

- Building it: [Windows](docs/setup/windows-dev-setup.md), [Linux](docs/setup/linux-dev-setup.md); the checks
  and the project's rules: [CONTRIBUTING.md](CONTRIBUTING.md)

Not a certified navigation system. Do not rely on it as your sole means of navigation.

Copyright 2026 The OpenWater Chartplotter authors. Open source under the [Mozilla Public License 2.0](LICENSE); some files are under other licences ([REUSE.toml](REUSE.toml)). The OpenWater name and logo aren't covered by the licence: see [TRADEMARKS.md](TRADEMARKS.md). Contributions: [CONTRIBUTING.md](CONTRIBUTING.md).
