# 5. Roadmap

The phases, what each covers, what's built and what's still to do. Why each choice was made is in
the [ADRs](adr/); what changed when is in the git history.

## Now

Phase 1 goes on from where the tables below show it. Next to it, some larger structural work in
the code: the core's shared state and the disk work done under its lock, the desktop app's
`Main.qml` reached through untyped `var app`, the Android app's state read as untyped JSON, and
chart object classes carried as free text from compile to tap. Each is known and works today; each
is done in steps, with tests first. Issues on GitHub track what's being worked on.

## Phase 0 — Feasibility spikes (de-risk the architecture)

Each spike has a yes/no exit criterion. If a spike fails, the matching ADR is reopened. The order
they ran in is in [07-development-approach.md](07-development-approach.md).

| # | Spike | Exit criterion | Risk addressed | Result |
|---|-------|----------------|----------------|--------|
| S1 | **MapLibre Native Qt on the Pi 4B 2 GB (eglfs)** showing an OSM vector MBTiles set | Meets NFR-PERF-001 (≥ 30 fps) at 1080p; idle CPU ≤ 5 %; app memory ≤ 600 MB with no swapping; no thermal throttling (`vcgencmd get_throttled` = 0) | Can the Pi render this stack at all? | ✅ Passed. ≥ 30 fps at the 7" display's resolution and at 720p, and at 1080p when panning; 1080p continuous zooming with labels averages 28 fps. Idle CPU 0 %, ≤ 336 MB, never throttled |
| S2 | **S-57 → MVT compiler (minimal)**: one NOAA harbour cell, with DEPARE, DEPCNT, LNDARE, SOUNDG, BOYLAT/BCNLAT, LIGHTS | Renders recognisably in MapLibre; safety contour changes via style only, without re-compiling; S1's measurements repeated with ENC tiles | Is the "compile to tiles" approach (ADR-0003) good enough for S-52? | ✅ Passed. One cell compiles in about 80 ms; the Pi draws it at about 49 fps at 1080p, pan and zoom; the safety contour, depth shades and soundings change at run time through the style alone |
| S3 | **Rust core over UniFFI into a Compose app** with a MapLibre view and a moving own-ship from a network NMEA stream | Smooth 60 fps on a mid-range phone; a foreground service keeps receiving (network data *and* the internal GPS) with the screen off for 8 h; battery drain measured | Android integration and "native feel" | ✅ Passed, with one gap. On a low-end tablet (Unisoc SC9863A, Android 10) 43–50 fps on a 49 Hz screen, about 2 fps idle; the core runs unchanged. Screen off for 8 h 38 min on a phone: no gaps in the data, the position never stale, about 4.5 % battery an hour. Not yet measured: a mid-range phone at 60 Hz, and a night on the phone's own GPS alone |
| S4 | **Rust core via `cxx` into a C++/QML shell** on Windows and the Pi | The same own-ship demo works, one build script per platform | Desktop integration and cross-compilation | ✅ Passed: chartsim → Rust core → cxx → QML own-ship on Windows and the Pi (`tools/build-desktop.ps1`, `tools/build-desktop-pi.sh`) |
| S5 | **chartsim minimal**: Leaflet map, drop boat, NMEA 0183 TCP/UDP output | An independent receiver follows the simulated boat correctly | Test-tool foundation | ✅ Passed: OpenCPN, run as a program, follows chartsim over TCP |
| S7 | **First-launch paper prototype / clickable mock-up** of "Get charts for this area" and the chart-status screen | 3 non-technical sailors complete the first-launch test unaided | NFR-USE-004/005 | Not started |

## Phase 1 — MVP: "Chart + own-ship"

**Scope:** charts, the chart manager, own-ship, follow and course up, dangers ahead, tap to
explain, a route and following it, settings and diagnostics; and the **Pi kiosk boot**
(FR-UI-003), the **first-run notice** (FR-UI-008) and a **memory check** against NFR-PERF-006.
What else was once listed for the MVP (tracks and GPX, NMEA 2000, Signal K, chart import, display
categories, the raw data monitor, record and replay) is tagged R2.

**Status:** all of it works on the Pi, the F10R panel PC, Windows and Android. Beta releases are in
the Microsoft Store, the Play Store and the Pi apt repository (apt.openwaterplotter.com). The
**MVP exit** still needs the 7-day soak test.

**MVP exit:** all `MVP`-tagged *Must* requirements pass, and a 7-day soak test on a Pi passes
(NFR-REL-001).

The items:

1. **Boat data:** NMEA 0183, NMEA 2000 and Signal K; built-in and attached GPS; a vessel model with
   source priority and staleness. Built: NMEA 0183, Signal K, NMEA 2000 from network gateways
   (Yacht Devices RAW), USB GPS and AIS receivers found by themselves, gpsd, Android's own GPS.
   To do: NMEA 2000 through Actisense and SocketCAN (a CAN board on the Pi), Bluetooth GPS, the
   Windows Location API.
2. **The ENC compiler** for the MVP's chart features: update files, the catalogue, background
   import. Built.
   - **The chart manager** (FR-ACQ, FR-CUR, FR-ACQ-013): NOAA's product catalogue, an area
     search defaulting to the GPS position, direct downloads from NOAA with conversion on the
     device, the chart-status indicator, Update all. Built.
   - **Chart rebuilds that scale:** cells are compiled in pieces on a pool of threads (one per
     core, at most 8), so a rebuild's memory stays small: on a Pi 4, 186 cells in about 96 s with
     a peak of about 170 MB. `cargo run --release -p enc --example rebuild_timing -- <cells dir> <out>`
     times it. Rebuilding only what changed is left out: it isn't needed in real use.
3. **Tracks, GPX import and export, the SQLite store.** Built.
4. **The Android app** with the same features. Built.
5. **The Pi and Windows app.** Built, with a kiosk install script (`install-kiosk.sh`). To do: a
   ready-made Pi image.
6. **chartsim:** every MVP output and the instrument scenarios: built. Fault injection (FR-SIM-005)
   and a headless mode: not yet ([04-simulator.md](04-simulator.md)).
7. **CI** (`.github/workflows/ci.yml`): the core's and chartsim's checks, licences and advisories,
   the Android unit tests, the desktop build and its QML tests. Releases are built from the tagged
   head of `main` ([dev/releases.md](dev/releases.md)). To do: golden-image chart tests.
8. **A field test** on a real boat, the Pi on NMEA 2000 and Android on Wi-Fi and Signal K. To do.
9. **Licences** (NFR-MNT-006). Qt is used under LGPLv3 (Core, Gui, Network, OpenGL, Qml, Quick,
   QuickShapes, Svg), dynamically linked and unmodified:
   - Every package carries the notices of all its dependencies and the licence texts, shown in
     Settings → About → Open-source software. `tools/make-notices.py` makes them for every
     platform from the Cargo and Gradle trees, with one allow-list, and refuses GPL crates;
     packaging only checks the committed notices. Built.
   - **Qt source** for the shipped version is available, or a written offer (on the Pi, Debian's
     packages provide it; on Windows, keep the matching source or a link).
   - **Users can replace Qt:** it stays as separate DLLs or `.so` files; no static linking, no
     signed-only loading, nothing locked on a device we sell (LGPLv3's installation rule).
   - **No changes to Qt** without publishing them (our patches are to MapLibre, BSD-2).
   - **No GPL-only Qt modules:** Qt Virtual Keyboard (the app has its own on-screen keyboard), Qt
     Charts, Qt Data Visualization / Graphs, Qt Quick 3D Physics and others; check each new Qt
     module's licence first.
10. **Beta distribution** ([ADR-0007](adr/0007-distribution.md), NFR-USE-007, FR-UI-012):
    - *Windows:* an MSIX for the Microsoft Store (`tools/package-msix.ps1`; the Store signs it).
      To do: a first-run test on a clean PC or VM (chart download, a USB GPS from inside the
      package).
    - *Raspberry Pi:* windowed under Wayland or X11 with a **Full screen** button and F11, or full
      screen under `eglfs`; arm64 `.deb` packages for Raspberry Pi OS Trixie and Bookworm, in a
      signed apt repository the package adds itself. To do: a clean Pi OS image, the Pi 5, an X11
      session, the kiosk service from the package, the graphical updater, the "Start when this
      device turns on" setting, and later an SD-card image for dedicated devices.
    - *F10R panel PC:* Debian from a microSD card running the Pi's build as a kiosk (Q18), with
      screen turning, Wi-Fi, a calibrated touch screen and a USB GPS.
    - *Linux on Intel* (Mint, Ubuntu, Debian; Q23): an `amd64` `.deb` with its own Qt in the same
      apt repository. To do.

**Alongside the MVP: a source of paid charts outside NOAA.** Not code but finding who will license
charts to us, since every route takes time to agree: whether o-charts' charts can be used outside
OpenCPN (Q19), what becoming an IHO S-63 manufacturer takes and costs (Q16), and the Canadian
(CHS) import details. See [08-chart-sources.md](08-chart-sources.md).

## Phase 2 — R2: "Navigate"

Tides and currents (NOAA, US first; FR-ENV-001, -002, -004) and the time slider (FR-UI-013),
routes, route points and markers (saved and loaded with tracks), active navigation, autopilot
output, MOB, the anchor alarm, AIS with CPA/TCPA, instrument panels, community (OSM/OpenSeaMap) charts
for areas without free ENCs, offline chart updates by USB, "what changed" notices, and
simulated AIS and environment.

**Built:** boat data as an ordered list of connections, opened only on the boat's Wi-Fi
([ADR-0008](adr/0008-boat-data.md)); AIS (decoder, map layer, settings, CPA/TCPA alarms, rescue
beacons); the Signal K client; NMEA 2000 from network gateways; chartsim's record, replay and
several outputs; markers, saved routes and tracks, GPX import and export
([ADR-0009](adr/0009-saved-data.md)); tides, currents and the time slider; the weather overlay from
NOAA GFS and HRRR ([ADR-0010](adr/0010-weather.md)); the anchor watch; the dashboards
([10-dashboard.md](10-dashboard.md)); suggested routes (FR-NAV-015); crew overboard (FR-NAV-010).

**Not yet:** autopilot output, community charts, offline chart updates by USB.

### The same app on every platform

Windows, the Pi and Android have the same features, released together under one version. Where
they differ on purpose:

- **Desktop and Pi only:** dashboard tiles are set up with a tap, removed with ✕ and resized by
  their corner, as mouse and big-screen users expect; Windows shows a notification and flashes
  the taskbar button for an alarm while the window is out of sight.
- **Android only:** the background service and its notification, the Alarms on/off switch, the
  edge-to-edge layout with its mini menu and drawer (perhaps later for the Pi's 7" screen), and the
  device GPS.

Small screens on the desktop are tried with `--size 800x480` (the Pi's 7" screen) or by making the
window smaller.

## Phase 3 — R3 and later

**Candidates:** a second physical display on the Pi, S-101 support, a plugin or extension API,
iOS.
