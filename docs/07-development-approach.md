# 7. Development Approach

How the work is ordered, how risk is handled and how changes are checked. What's planned next is
in the [roadmap](05-roadmap.md); decisions are in the [ADRs](adr/).

## 7.1 Languages: what is written in what

| Area | Language | Why |
|------|----------|-----|
| Core: parsers, navigation, alarms, charts, tides, weather, settings | Rust (`core/`) | One copy of the logic for every platform; parsers that can't crash on bad input (FR-DAT-009) |
| Pi, F10R, Windows and Linux app | QML with C++ glue (`app-desktop/`) | Qt 6 runs well on the Pi without a desktop (eglfs) |
| Android app | Kotlin and Jetpack Compose (`app-android/`) | A native Android app, not a port of the desktop screens |
| Chart drawing | MapLibre Native (Qt and Android) | One vector-tile style for both apps (ADR-0003) |
| Simulator | Rust and a small web page (`sim/`) | Test data for everything, without a boat ([04-simulator.md](04-simulator.md)) |

The shells talk to the core only through its state stream and commands (ADR-0005): the core never
draws, and a shell never decides navigation logic.

## 7.2 Work order: the biggest risk first

Phase 0 was a set of spikes, each with a yes/no exit criterion; a failed spike reopens its ADR. The
table of spikes, their criteria and their results is in the [roadmap](05-roadmap.md#phase-0--feasibility-spikes-de-risk-the-architecture).
They ran in this order:

| Step | What | Why this order |
|------|------|----------------|
| 0 | Development environment, git, CI skeleton; a Pi set up for deploys | Everything depends on it |
| 1 | `nmea0183` crate: parse and encode the FR-DAT-001 sentences, with tests and fuzzing | Pure functions with a clear specification; the base for the simulator |
| 2 | Spike S5: a minimal `chartsim`, NMEA 0183 over TCP and UDP, checked with an independent receiver | Test data for every later step |
| 3 | Spike S1: Qt/QML and MapLibre on a Pi 4B 2 GB showing an MBTiles chart | The biggest technical risk: can the Pi draw this stack at all? |
| 4 | Spike S4: the Rust core through `cxx` into the QML shell, the boat moving on the S1 chart | Joins steps 1–3 into a first plotter |
| 5 | Spike S2: a minimal S-57 → vector tile compiler with an S-52-style look | The chart pipeline (ADR-0003) |
| 6 | The MVP on the Pi and the desktop | The primary platform first |
| 7 | Spike S3, then the Android port: the same core through UniFFI into Compose | Most work carries over unchanged through the shared core and style |

Building the Pi app first meant Android's own risks (the background service, battery use, UniFFI)
came later; the shared Rust core and MapLibre style kept the port small.

## 7.3 How changes are checked

- **Requirement IDs.** A change names the requirement it serves (e.g. `FR-DAT-001`) in its commit,
  and in code comments where a requirement drives a behavior.
- **Tests with the code.** The core has unit tests, property tests (proptest) and doc tests;
  parsers are fuzzed ([dev/fuzzing.md](dev/fuzzing.md)). The desktop app has QML tests and qmllint
  in CTest, the Android app unit tests that call the real core.
- **CI** (`.github/workflows/ci.yml`) runs fmt, clippy and the tests of the core and chartsim,
  cargo-deny (licences and security advisories), `reuse lint`, the licence notices check, the
  Android unit tests, and the desktop build with its QML tests.
- **Lints as rules.** The parser crates deny `unwrap`, `expect`, `panic`, slice indexing and
  arithmetic that can overflow, so "parsers never panic" is checked by clippy.
- **Tried on the devices.** A change to an app is built and tried before it's merged; performance is
  measured on the Pi itself (frames and CPU: [dev/desktop.md](dev/desktop.md#measuring-frames)).
- **Decisions are recorded.** When a decision changes, its ADR, requirement or open question is
  updated in the same change.
