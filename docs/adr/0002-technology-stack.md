# ADR-0002: Technology stack

- **Status:** **Accepted** 2026-10-16. Spikes S1, S2 and S4 validated it (below), and the Android app is built as S3 would have tested; the fallbacks under Consequences stay as the plan if one of its parts fails later.
- **S1 passed 2026-10-17** (Pi 4B 2 GB, eglfs, MapLibre Native Qt 4.0): ≥ 30 fps in all cases at the 7" display's resolution and at 720p, and at 1080p when panning; 1080p continuous zooming with labels averages 28 fps. Idle CPU 0 %, ≤ 336 MB, never throttled. Condition: re-measure with ENC tiles after S2 (soundings are text). Details: [the roadmap](../05-roadmap.md).
- **S4 passed 2026-10-17** (Rust core → `cxx` → C++/QML on Windows and the Pi). **S2 passed** the same day, and the S1 condition was met for one harbour cell (~49 fps at 1080p with ENC tiles). **S3** (UniFFI + Compose on Android) wasn't run as a spike: the Pi came first, and the Android app, built that way later, stands in for it.
- **2026-10-25 (Q18):** the F10R panel PC runs the Pi's Qt build on Debian, not an Android build; the Kotlin/Compose app stays the plan for phones and tablets.

## Context
Drivers, in priority order:
1. Runs **well on a Raspberry Pi 4/5**: low CPU, low RAM, GPU-accelerated, can run without a desktop environment.
2. Android app must **feel like an Android app**.
3. Windows build for development, testing and occasional onboard use.
4. Navigation logic shared across all platforms (NFR-MNT-001).
5. Long-running reliability on a boat (NFR-REL), with parsers exposed to untrusted input.

## Options considered

| Option | Pi performance | Android native feel | Shared code | Notes |
|--------|---------------|---------------------|-------------|-------|
| **A. Rust core + Compose (Android) + Qt/QML (Pi/Win), MapLibre Native everywhere** | ✅ eglfs, no desktop; native code | ✅ real Compose/Material 3 | Core + chart data + map styles | Two thin UI shells |
| B. C++/Qt everywhere | ✅ | ⚠️ Qt on Android looks and behaves non-native; larger APK | Everything | Simplest single code base; weakest on goal 2 |
| C. Flutter everywhere (+ Rust core via flutter_rust_bridge) | ⚠️ flutter-pi works, but costs more RAM/GPU on Pi 4; maps less mature | ✅ close to native | Everything | Map/S-52 rendering inside Flutter is the weak point |
| D. Kotlin Multiplatform + Compose Multiplatform | ❌ weak on Linux ARM / no-desktop Pi | ✅ | Everything | Pi is the primary target, which rules this out |
| E. Web app (served from Pi) + Android WebView / TWA | ⚠️ browser on Pi costs a lot of RAM | ⚠️ | Everything | Would make the Pi a web server; the app offers no network service (NFR-SEC-002) |

## Decision: Option A
- **Core: Rust.** Memory safety for parsers that handle untrusted bytes. Good cross-compilation to `aarch64-unknown-linux-gnu`, Android NDK and Windows. Async I/O with Tokio. Fuzzing with `cargo-fuzz`.
- **Map rendering: MapLibre Native** (BSD-2). It is mature on Android, has an official Qt binding, and supports GPU vector tiles and MBTiles natively. One renderer and one style format cover ENC-derived tiles and user MBTiles (see ADR-0003).
- **Android: Kotlin + Jetpack Compose + MapLibre Android SDK.** The core is reached through **UniFFI**.
- **Pi & Windows: Qt 6 Quick/QML + MapLibre Native Qt.** On the Pi it runs in kiosk mode on **eglfs**. The shell's glue code is **C++** (QObject models exposed to QML). The C++ code reaches the Rust core through **`cxx`**, a safe Rust↔C++ bridge. Qt is linked dynamically under LGPL-3.
  - **Qt version: 6.8 LTS on every Qt platform** (decided 2026-10-16). The Pi build uses the distro's Qt: we cross-build against Debian's `arm64` Qt packages and run on the Qt that ships with Raspberry Pi OS (Debian 13 "Trixie" → Qt 6.8). Windows uses the same minor version, so QML/API features that exist only in newer Qt can't slip in. Those mistakes often only show up at runtime on the Pi. Being an LTS also gives a long bug-fix window. Not chosen: newest Qt (6.12) on Windows, because of that mismatch; bundling our own newer Qt with the Pi app, because it means cross-building and maintaining all of Qt and a bigger install on the 2 GB reference Pi. Revisit when Raspberry Pi OS moves to a newer Qt, or if spike S1 finds 6.8's Qt Location (still a technology preview) isn't good enough.
  - **Not cxx-qt** (QObjects written in Rust): Rust stays confined to the core, and each shell is in its platform's own language (C++ / Kotlin), plus QML for the UI.

## Consequences
- ✅ Each platform plays to its strengths. The heavy logic is written and tested once.
- ✅ Chart output (MBTiles + style JSON + sprites) is shared bit-for-bit, so both apps look the same.
- ⚠️ **Two UI code bases** (Compose and QML). This is mitigated by keeping the shells thin (no logic, only presentation of core state) and by a shared interaction-design spec.
- ⚠️ Three languages (Rust, Kotlin, C++/QML) mean a higher skill burden for contributors. Mitigated by keeping Rust inside the core behind a stable API, thin shells, and small, well-tested modules.
- ⚠️ Being able to change MapLibre style settings at runtime is critical (safety contour etc.). Spike S2 validates this.
- *Note 2026-10-17:* MapLibre Native Qt (pinned `c3485f3`) ignores a new `style` once the map runs, which the chart manager needs after a chart set rebuild. We carry one small local patch for it (`tools/patches/maplibre-native-qt-reload-style.patch`, BSD-2 code, applied by both build scripts). Drop it if upstream gains the behaviour.
- *Note 2026-10-19:* a second local patch (`tools/patches/maplibre-native-placement-no-fade.patch`, in the `maplibre-native` submodule): MapLibre re-places labels at most every 300 ms and repaints every frame while it waits, so a moving boat (a change each second) kept the map drawing ~20 frames a second. With the patch, a style whose transition duration is 0 places labels at once; ours set it. Drop it if upstream lets a zero transition skip the wait.
- If spike S1 fails on the Pi, fall back to Option B with a custom OpenGL ES renderer, or to a lighter Rust-native UI such as Slint, while keeping the Rust core.
