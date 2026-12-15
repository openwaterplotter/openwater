# 1. Vision & Scope

## 1.1 Vision

A modern, dependable chart plotter for recreational sailors that is **simple to use in a
moving cockpit**, **frugal on power and hardware**, and **open to the boat's existing
electronics** — running the same navigation engine on a Raspberry Pi at the nav station,
an Android tablet/phone in the cockpit, and a Windows laptop.

## 1.2 Problem statement

Recreational sailors today choose between:

- **Commercial apps / MFDs** (Navionics, Orca, Garmin/B&G/Raymarine) — polished, but closed,
  subscription- or hardware-locked, and limited integration with DIY boat networks.
- **OpenCPN** — powerful and open, but a desktop-era UI (wxWidgets), heavy on low-power
  devices, and its Android port does not feel like an Android app.

There is room for an open plotter that treats **low-power embedded** and **touch-first
mobile** as primary targets rather than ports.

## 1.3 Target users

| Persona | Description | Key needs |
|---------|-------------|-----------|
| **Coastal cruiser** (primary) | Weekend and holiday sailing, 25–45 ft boat, mixed-skill crew | Clear chart, "where am I / where am I heading", tracks, easy to hand to crew |
| **DIY boat-tech owner** | Runs a Pi with Signal K / OpenPlotter, has NMEA 2000 backbone | Integrates with existing data, runs headless/kiosk on a Pi, low power draw |
| **Developer / tester** (internal) | Builds and verifies the software ashore | Windows desktop build, simulator to drive the boat without the boat |

Out of target for now: commercial/professional mariners (ECDIS, type-approval), racing-specific
tooling (could come later).

## 1.4 Platforms

| Platform | Role | Notes |
|----------|------|-------|
| **Raspberry Pi** (Pi 4 / Pi 5, 64-bit) | **Primary onboard target** | Must run well; kiosk/touchscreen and desktop modes |
| **Android** (phones & tablets) | **Primary mobile target** | Must feel like a native Android app (Material 3, system back, gestures, dark mode) |
| **Panel PC** (F10R: 10" RK3399, Q18) | Mounted touch screen, used like the Pi | Debian from a microSD card running the Pi build as a kiosk; Android untouched without the card |
| **Windows** 10/11 | Development, testing, secondary onboard use | Same feature set as Pi build |
| Linux x86-64 desktop | Free side-effect of Pi build | Not separately prioritized |
| iOS, web | Not planned | Architecture should not preclude them |

## 1.5 Scope

### In scope (overall product)
- Vector charts: **S-57 ENC** (e.g. free NOAA ENCs), rendered with S-52-style symbology.
- Tile charts: **MBTiles** (raster and vector), e.g. OpenSeaMap / OSM overlays, user-made sets.
- Boat data: **NMEA 0183**, **NMEA 2000**, **Signal K**, plus device GPS.
- Own-ship display, tracks, routes, route points & markers, AIS, alarms, instrument panels (phased).
- A **companion simulator** that generates all supported data formats for manual testing.

### Out of scope (this project, for now)
- Raster BSB/KAP charts, S-63 encrypted/commercial charts.
- ECDIS certification or any claim of suitability as a primary means of navigation.
- ~~Tides, currents and a weather (GRIB) overlay: planned for R3 (FR-ENV).~~
  Moved into scope (R2) and built: tides and currents, wind forecasts from NOAA
  GFS (ADR-0010). Weather routing and radar overlay: candidates for later releases.
- Cloud accounts / sync (possible later; must not be required).

## 1.6 MVP definition

**"Chart + own-ship"**: get charts for your area in a few taps (no setup), see them rendered smoothly, see the boat's position,
heading, COG/SOG from any supported data source, and record/display a track — on Pi,
Android and Windows. Plus the simulator needed to test it. See [Roadmap](05-roadmap.md).

*Narrowed:* the MVP is the Pi/Windows app as built (charts, chart manager,
own-ship, follow and course up, dangers ahead, tap to explain, route and follow, settings,
diagnostics) plus kiosk boot, the first-run notice and a memory check. Tracks, NMEA 2000,
Signal K, Android and the rest move to R2 (roadmap, Phase 1).

## 1.7 Guiding principles

1. **Charts in minutes, no configuration.** A non-technical user gets charts for their area from first launch with one or two taps. The common case just happens; power-user options exist but stay out of the way. (OpenCPN is the counter-example: separate downloader plugin, catalogue selection, cell picking, chart-directory setup, database rebuild.)
2. **Offline first.** Everything works with no internet at sea. Charts are downloaded in port and used offline.
3. **Glanceable and touch-first.** Big targets, high contrast, day/dusk/night palettes, usable with wet fingers.
4. **Frugal.** Power draw and CPU matter on a 12 V boat; idle should be truly idle.
5. **One engine, native shells.** Navigation logic is shared; UI feels native on each platform.
6. **Honest about data.** Stale, lost or poor-quality data is always visibly indicated.
7. **Testable without a boat.** Every input path can be driven by the simulator.

## 1.8 Success criteria (MVP)

- **First-launch test:** a non-technical user, given a fresh install and Wi-Fi, has official charts for their sailing area on screen within 5 minutes with no instructions, without typing a file path or picking a chart cell by name.
- A NOAA ENC region installs and renders on a Pi 4 at interactive frame rates (see NFR-PERF).
- Own-ship updates correctly from each of: NMEA 0183, NMEA 2000, Signal K, device GPS.
- Simulator can drive a boat around a chosen area and each app follows it correctly.
- A non-technical crew member can pan/zoom, find the boat and read SOG/COG without instruction.
