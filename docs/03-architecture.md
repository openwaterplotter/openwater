# 3. Architecture

Status: *Living document.* Key choices are recorded as ADRs, all accepted
([docs/adr](adr/)). Sections 3.3.1a and 3.6 say what is built so far; the rest is the target design.

## 3.1 Overview

"One engine, native shells": the navigation logic is one shared **Rust core**. Chart display
on every platform uses **MapLibre Native**, and each platform has a thin native UI shell.

```
            ┌───────────────────────────┐        ┌──────────────────────────────┐
            │  Android app              │        │  Pi / Windows app            │
            │  Kotlin + Jetpack Compose │        │  Qt 6 / QML (eglfs on Pi)    │
            │  MapLibre Android SDK     │        │  MapLibre Native Qt          │
            └────────────┬──────────────┘        └──────────────┬───────────────┘
                         │ UniFFI (Kotlin bindings)             │ cxx (Rust↔C++ bridge)
            ┌────────────┴──────────────────────────────────────┴───────────────┐
            │                         Rust core  (`chartcore`)                  │
            │                                                                   │
            │  ┌────────────┐  ┌───────────────┐  ┌────────────┐  ┌──────────┐  │
            │  │ Data input │→ │ Vessel state  │→ │ Navigation │  │ Storage  │  │
            │  │ 0183/N2K/SK│  │ model + source│  │ tracks,    │  │ SQLite / │  │
            │  │ /device GPS│  │ priority      │  │ routes,    │  │ MBTiles  │  │
            │  └────────────┘  └───────────────┘  │ alarms     │  └──────────┘  │
            │                                     └────────────┘                │
            │  ┌──────────────────────────────────────────────────────────────┐ │
            │  │ ENC compiler: S-57 (ISO 8211) → S-52 evaluation → vector     │ │
            │  │ tiles (MVT) in MBTiles + MapLibre style + sprites per palette│ │
            │  └──────────────────────────────────────────────────────────────┘ │
            └───────────────────────────────────────────────────────────────────┘

            ┌───────────────────────────────────────────────────────────────────┐
            │ Simulator (`chartsim`): Rust service + web map UI (Leaflet/OSM)   │
            │ reuses core encoders → NMEA 0183 TCP/UDP, N2K (YDRAW/Actisense/   │
            │ SocketCAN), Signal K server                                       │
            └───────────────────────────────────────────────────────────────────┘
```

## 3.2 Key decisions (summary)

| Decision | Choice | ADR |
|----------|--------|-----|
| Independent implementation | New code base from the published specifications | [0001](adr/0001-independent-implementation.md) |
| Technology stack (**accepted**) | Rust core; Kotlin/Compose on Android; Qt 6/QML on Pi & Windows | [0002](adr/0002-technology-stack.md) |
| Chart rendering (**accepted**) | Compile S-57 to vector tiles once, on the device; render everything with MapLibre Native | [0003](adr/0003-chart-pipeline.md) |
| Shells and core (**accepted**) | The shells read one state document and send JSON commands; typed inside the core; the core never draws | [0005](adr/0005-state-and-commands.md) |
| Boat data | Signal K-shaped store (typed Rust, Signal K JSON on the wire); every input converted to deltas; ordered connections, one winner per kind of data; network sockets only on the boat's Wi-Fi; a Signal K client, never a server | [0008](adr/0008-boat-data.md) |

## 3.3 Components

### 3.3.1 `chartcore` (Rust library)

| Module | Responsibility |
|--------|----------------|
| `io` | Transports: serial, TCP, UDP, SocketCAN, WebSocket. Async (Tokio); each connection is its own task, so a failing one can't block the others (NFR-REL-004). |
| `nmea0183` | Sentence framing, checksum, parsers → typed messages. Also encoders, which the simulator reuses. |
| `n2k` | CAN frame reassembly (fast-packet, ISO-TP), PGN decoders. Driven by a PGN definition table (canboat's `pgns.json` is a candidate, licence to be checked); also encoders. Gateway formats: Actisense, YDRAW, SocketCAN. *Built:* YDRAW, fast packets, and hand-written decoders and encoders for the PGNs we use (typed `Message`s in SI units), their layouts taken from canboat's database (Apache-2.0, checked; a specification, no code). AIS PGNs become `ais::Message`s. |
| `gnss` | Directly attached GPS: serial auto-detect and baud probing, hot-plug, gpsd JSON client, GNSS time. Also accepts fixes from **platform location adapters** pushed in through the FFI (see below). |
| `signalk` | mDNS discovery, WebSocket delta client, auth, mapping of Signal K paths to the vessel model. |
| `vessel` | Canonical vessel state (position, COG/SOG, heading, …), **Signal K-shaped** (ADR-0008): `vessels.self` and one context per AIS target, every input converted to Signal K deltas first. Each value has a timestamp, source and quality. Source priority and failover (FR-DAT-005). Change notifications go to the UI through a single observable stream. |
| `nav` | Geodesy (WGS-84 great circle / rhumb line), track recorder, and later routes, XTE/ETA, alarms, CPA/TCPA. |
| `enc` | ISO 8211 reader, S-57 object/attribute model, update merging, geometry assembly, S-52 lookup + conditional symbology procedures, MVT tile writer. |
| `charts` | Chart catalogue (installed sets, coverage, editions), downloads from the source (area picker, progressive download, resumable jobs), update checker and chart-status (🟢/🟡/🔴) computation, merging cells into chart sets, import jobs, MBTiles management. |
| `store` | SQLite (WAL mode) for settings, tracks, routes and the catalogue. Atomic writes (NFR-REL-002). |
| `ffi` | Thin, stable API surface. UniFFI generates the Kotlin bindings; `cxx` exposes it to the C++ shell, which wraps it in QObject models for QML. |

The core never draws anything. It produces **state** (vessel, tracks, alarms) and **chart data**
(MBTiles + style), and the shells render them.

**Design rule ([ADR-0005](adr/0005-state-and-commands.md)):** the shells talk to the core only
through a *state stream + commands* interface, the same for the desktop (cxx) and Android
(UniFFI), so a feature is written once, in the core.

### 3.3.1a As built

The modules above are the target. The crates in `core/` today, and where the planned modules'
work lives until it grows its own crate:

| Crate | What it does now |
|-------|------------------|
| `nmea0183` | The ten FR-DAT-001 sentences, the AIS wrappers VDM/VDO, and the instruments' (DPT, DBT, DBS, DBK, MWV, MWD, MTW, VHW, VLW, VDR, RSA, ROT, RPM, MDA, ALR, XDR), parse and encode; unit, property and fuzz tests |
| `n2k` | NMEA 2000 from network gateways (FR-DAT-002): the Yacht Devices RAW line format, CAN identifiers, fast packets put back together, and decoders and encoders for the PGNs we use (typed messages in SI units; AIS PGNs as `ais::Message`s); unit, property and fuzz tests |
| `ais` | AIS (FR-DAT-010): positions (types 1-3, 18, 19, 27), ship details (5, 19, 24), aids to navigation (21) and safety messages (14) decoded into one typed body per message type, and encoded for chartsim; with its `nmea0183` feature (on by default; n2k leaves it off), fragments of `!AIVDM` sentences put back together and messages written as sentences; unit, property and fuzz tests |
| `units` | Knots, nautical miles, metres per degree, and the civil calendar (days since 1970 and back), one copy for every crate |
| `latlon` | The position type the three wire-format crates share, so n2k doesn't depend on the NMEA 0183 parser |
| `vessel` | The Signal K-shaped store (ADR-0008): contexts, paths, deltas that serialize to and from Signal K JSON (`signalk`), NMEA 0183, NMEA 2000, AIS and Signal K converted to deltas (`from0183`, `from_n2k`, `from_ais`, `from_signalk`); own-ship state with age, staleness, source rank and failover (FR-DAT-005), and the "a still GPS is still" rules (FR-GPS-016); other ships by MMSI, from the highest connection sending AIS, lost after missed reports and forgotten after 20 minutes (FR-DAT-010); plain names for every value (`describe`) |
| `enc` | ISO 8211 / S-57 reader with update files, portrayal, our own symbols (`symbols`, tiny-skia), the MapLibre style per palette (`style`, `palette`), the chart-set compiler (`compile`, `tile`, `mbtiles`), the object index for tap-to-explain and the look-ahead (`objects`, `explain`, `ahead`) |
| `charts` | NOAA catalogue, area search, downloads, installs, the SQLite store of installed cells, chart-set generations |
| `settings` | ADR-0006: the registry, SQLite storage, scopes, validation, migrations; dashboards files (`.owdash`) |
| `tides` | Tide and tidal current predictions from NOAA's harmonic constants, on the device (FR-ENV-001, FR-ENV-002) |
| `weather` | GRIB2 reading and NOAA GFS wind forecasts (FR-ENV-003, ADR-0010) |
| `astro` | The sun and moon: rise, set, twilight, the moon's phase |
| `tz` | The time zone at a position, from zone boundaries shipped with the app |
| `gpx` | GPX 1.1 reading and writing: markers, routes and tracks (FR-NAV-007, ADR-0009) |
| `chartcore` | The running core: its thread (Tokio); connections (`connection`, `links`: TCP and UDP gateways reading NMEA 0183 or NMEA 2000, USB GPS and AIS receivers found by themselves, gpsd; `signalk`, `signalk_net`, `discover`, `tokens`: the Signal K client; `find`: Find connections; `boat_wifi`); the chart manager behind commands; the route and its progress, markers, tracks, saved things and import/export (`route`, `markers`, `tracks`, `saved`, `transfer`, `places`); dangers ahead, alarms and the anchor watch (`ahead`, `alarms`, `anchor`); tides, currents, wind and the sky at the timeline's clock (`tide`, `current`, `wind`, `views`, `sky`, `clock`); the dashboard's helpers (`ranges`, `timer`, `pictures`); display brightness, Wi-Fi (`nmcli`), the time zone, diagnostics |
| `chartcore-ffi` | The `cxx` bridge for the desktop app: JSON commands in, a JSON state stream out |
| `chartcore-uniffi` | The same for the Android app, through UniFFI |

Not started: Actisense and SocketCAN for NMEA 2000. There is no
separate `io`, `gnss`, `nav`, `signalk` or `store` crate: their parts live in `chartcore`,
`vessel`, `charts` and `settings`.

- **Platform location adapter:** planned: on Windows, Qt Positioning (Windows Location API
  backend) for built-in GNSS (not built; the app doesn't use Qt Positioning yet). USB pucks are opened directly by `chartcore::gnss` on both Windows
  and the Pi, and gpsd is used on the Pi when it is running.

### 3.3.4 Simulator (`chartsim`)
See [04-simulator.md](04-simulator.md).

## 3.4 Chart pipeline (summary — see ADR-0003)

```
S-57 cells (.000 + .001…)
   │  enc::iso8211   → records
   │  enc::s57       → features + geometry (updates applied)
   │  enc::portrayal → what goes into the tiles for each object (DEPARE, DEPCNT,
   │                   SOUNDG, LIGHTS, OBSTRN/WRECKS, …), carrying raw values
   │                   (depths, contour values) so changing a setting is a
   │                   style change, not a re-import
   │  enc::tile      → cut into Web Mercator tiles, encoded as MVT
   ▼
Vector tiles (MVT) per scale band → MBTiles (one per chart set; enc::compile)
   +  MapLibre style JSON (enc::style; colors per palette: day / dusk / night)
   +  sprite sheets & glyphs (enc::symbols, fonts)
   ▼
MapLibre Native (Android / Qt) renders, together with user MBTiles layers
```

Settings that change symbolisation at runtime (safety contour, shallow/deep contours, display
category, text and soundings on/off) are **style expressions** driven by feature properties.
They are not baked into the geometry (confirmed by spike S2).
Complex symbols that need geometry are made at compile time. Light sectors aren't drawn yet:
a light shows as its flare, and a tap on it puts its sectors in words (FR-CHT-007, R2).

## 3.5 Data flow: position update

1. Bytes arrive on a transport (e.g. UDP 10110) and go to the `nmea0183` framer and parser, which emits typed `RMC`.
2. `vessel::from0183` turns it into a Signal K delta (`navigation.position`, `navigation.courseOverGroundTrue`, `navigation.speedOverGround`, in SI units, with `$source` and a timestamp); the store applies source priority per path and keeps each value with its source and arrival time (ADR-0008).
3. While a track is recording, `chartcore::tracks` considers the new point (interval/distance filter) and keeps it, saved as GPX (ADR-0009).
4. The FFI stream delivers a coalesced `VesselSnapshot` to the shell, at most once per frame.
5. The shell updates its own-ship GeoJSON source and the info panel, and re-centres if Follow is on.
6. The staleness watchdog marks `position` stale after N s and raises an alert (FR-NAV-008).

## 3.6 Repository layout

```
ChartPlotter/
├── .github/            CI workflows, pull request template
├── docs/               this documentation
├── core/               Rust workspace: chartcore crates, ffi
├── app-android/        Gradle project
├── app-desktop/        CMake + Qt project (Pi, Windows, Linux)
├── sim/                chartsim service + web UI
├── style/basemap/      land and coastline data for the base map
├── brand/              logo and icons
├── testdata/           sample ENC cells, recorded NMEA/N2K logs; downloaded fonts
└── tools/              build, deploy, packaging, fuzzing, Pi and F10R setup
```

## 3.7 Cross-cutting concerns

- **Time:** All internal timestamps are monotonic plus UTC. GNSS time (RMC/ZDA, PGN 126992) is preferred for UTC when the system clock is wrong, which is common on a Pi without RTC or network.
- **Logging:** The core writes through the `log` crate. Its own messages from information up, and other crates' from warnings up, go to stderr and to the last 400 lines held in memory, which a saved bug report includes (`chartcore::logging`). Nothing is written to the card. Messages name no file paths, positions or networks.
- **Errors:** Parsers return errors, they never panic (checked by clippy: no `unwrap`, indexing or
  unchecked integer arithmetic in them). Each I/O task runs under a supervisor and restarts with backoff.
  A panic anywhere is logged with where it happened. A command that panics is dropped and the core
  carries on with the next. A call from a shell that panics returns an empty value or an error, the
  same on both shells (chartcore-ffi, chartcore-uniffi), so a bug never takes the app down.
- **Testing:** Unit, property (proptest) and doc tests in the core, fuzzing for every parser, QML tests for the desktop app, JVM unit tests for the Android app, and chartsim's own tests; all run in CI.
- **Licensing:** The project is open source under MPL-2.0 (Q1); files under other licences are listed in `REUSE.toml`. Dependencies follow NFR-MNT-006: MapLibre (BSD-2), Qt (LGPL-3, dynamically linked, used only on Pi/Windows), Rust crates (MIT/Apache), with automated checks in CI. Items still to check before public release:
  - Qt LGPL obligations: users must be able to swap in their own Qt libraries. For a pre-built Pi image this is easiest with Qt as separate shared libraries. A Qt commercial licence is the alternative.
  - The terms for IHO S-52 symbology material. (canboat's PGN database: Apache-2.0; credited in the notices.)
  - OSM data under ODbL: attribution; share-alike applies to derived *databases*, not to rendered maps.
  - NOAA ENCs are public domain.
