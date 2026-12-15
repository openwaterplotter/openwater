# ADR-0005: The shells talk to the core through a state stream and commands

- **Status:** Accepted. Built on every platform: the desktop shell through `chartcore-ffi`
  (cxx), the Android app through `chartcore-uniffi`.
- **Related:** ADR-0002 (technology stack), ADR-0011 (wording in the core), hard rule 4.

## Context
Two shells, Qt/QML on the desktop and the Pi, Kotlin/Compose on Android, show the same boat,
charts, routes and alarms. Whatever one shell computes for itself, the other has to compute again,
and the two drift apart. The bindings differ too (cxx for C++, UniFFI for Kotlin), so every
function on the boundary costs work twice.

## Decision
1. **State out:** the core keeps the whole picture (boat data, connections, routes and progress,
   alarms, AIS, charts, settings, dashboards) and hands it to a shell as one state document when
   asked (`state_json()`), plus separate reads for large or occasional data (chart coverage,
   tracks, tide stations, the wind and currents in view).
2. **Commands in:** a shell changes anything only through `command(json)`: start a route, save a
   marker, acknowledge an alarm, change a setting. A command that is refused returns an error with
   a reason; one that is accepted shows in the next state.
3. **JSON at the boundary, typed inside:** both directions are JSON, so the cxx and UniFFI
   bindings don't grow with the core. Inside Rust every command and every
   part of the state is a typed structure (serde).
4. **Shared helpers:** what both shells need to word or compute the same (units, colors in each
   palette, dashboard layout, distances) are pure functions in the core, called through the same
   bindings: a second channel, which reads and changes nothing in the running core. Each has a
   wrapper in both binding crates. The dashboard's layout operations go through one of them,
   `dash_call(op, args)`, by name with JSON arguments; an unknown name or a missing argument
   answers null and is logged.
5. **The core never draws** (hard rule 4): it decides what is shown and what it means, the shells
   decide how it looks.
6. **The core runs on its own:** alarms, the anchor watch, route progress and min/max move on with
   the core's own 250 ms timer. Reading the state changes nothing, so a shell may read as often as
   it likes, or stop reading while it's off screen.

## Alternatives
- **A typed function per feature** across the bindings: errors caught at compile time, but every
  feature is written twice in binding code (cxx and UniFFI), and the two shells soon call different
  sets.
- **Logic in each shell:** quickest for one platform, and the source of most differences between
  the apps.

## Consequences
- ✅ A feature is written once, in the core, and both apps get it; tests run against the core
  without a screen (`core/chartcore/tests/shell_commands.rs`).
- ✅ The boundary is small: adding a command needs no binding change.
- ⚠️ Mistakes in a command's JSON show up at run time, not at compile time. Each command is
  tested in the core, and an unknown or malformed command returns an error instead of panicking.
- ⚠️ The state is re-read as a whole about 10 times a second. Measured on the Pi in spike S4
  (2026-10-17): 11.7 % CPU while following a moving boat at 1080p, most of it map drawing. Revisit
  if profiling shows the state itself costing time, e.g. with many AIS targets.
