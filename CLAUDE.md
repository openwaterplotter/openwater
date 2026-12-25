# CLAUDE.md — guidance for Claude agents working in this repo

## What this is
**OpenWater Chartplotter** (openwaterplotter.com): a marine chart plotter for recreational sailors.
User-visible text uses that name; code names (`chartcore`, `chartplotter`) stay "ChartPlotter".
Rust core `chartcore` → Qt 6/QML app (Pi, F10R, Windows, Linux) and Kotlin/Compose app (Android).
Phase 1 (MVP); see `docs/05-roadmap.md`. Platforms, stack, repo layout, environment and code
style: `docs/dev/project.md`. Whoever works on this machine may add `CLAUDE.local.md` (not committed)
with how they like to work.

## Read first
- `docs/README.md` (index), `docs/02-requirements.md` (requirement IDs), `docs/adr/` (decisions),
  `docs/05-roadmap.md` and `docs/07-development-approach.md` (current phase and work order).
- `docs/06-open-questions.md` lists what is still undecided. Don't silently decide those; ask.

## Hard rules and contributing
The project's hard rules (code cites them as "hard rule N"), issues, sign-off and licences:

@CONTRIBUTING.md

## How to work here
- Reference requirement IDs (e.g. `FR-DAT-001`) in commits and code comments where a requirement drives a behaviour.
- **Comments** say what the code can't: why a non-obvious choice was made (above all where "simplifying" it would break
  something), where a formula or rule comes from (a spec, a table, a requirement or ADR ID), and facts the types don't
  show (units, ranges, which thread or lock, what an empty value means). Each file opens with a few lines on what it's
  for. Never a comment that restates the code, and no history ("was X before"): point to the ADR or requirement
  instead. A comment that's no longer true is fixed with the code.
- When a decision changes, update the relevant ADR, requirement or open question in the same change.
- Every change is linked to a GitHub issue (CONTRIBUTING.md). If there's no issue for the work asked for, open one
  first (`gh issue create`: what and why, in plain words) and say so.
- After a change to an app, build it and try it (`docs/dev/desktop.md` has the test hooks); a change with nothing to
  see in an app says so.

## Build & test commands
**Before working in one of these areas, read its file** (they aren't loaded by themselves):

| Working on | Read first |
|---|---|
| The desktop app: test hooks, screenshots, test connections, frame counts, MapLibre patches, QML tests | `docs/dev/desktop.md` |
| The Android app | `docs/dev/android.md` |
| The Pi or the F10R: builds, deploys, the kiosk, measuring, first use again | `docs/dev/pi.md` |
| A package or a release, on any platform | `docs/dev/releases.md` |
| chartsim, the real Signal K server, recordings | `docs/dev/chartsim.md` |
| chartscope: looking inside ENC cells, chart sets and other MBTiles files | `docs/dev/chartscope.md` |
| Fuzzing a parser | `docs/dev/fuzzing.md` |

**Rust core** (run in `core/`; in Git Bash, `~/.cargo/bin` may need adding to `PATH`):
```
cargo test                                  # unit, property (proptest) and doc tests
cargo fmt
cargo clippy --all-targets -- -D warnings
```
Parser crates (`nmea0183`, `n2k`, `ais`, `gpx`, `tz`) and the reading modules of `enc` and
`weather` deny `unwrap`/`expect`/`panic`/slice indexing and integer arithmetic that can overflow
or divide by zero, outside tests, so "parsers never panic" (hard rule 5) is checked by clippy.
Write `checked_*` where input can overflow, `saturating_*` where a bound just above makes it safe.

**Everyday builds** (the Pi's: `docs/dev/pi.md`):
```
powershell -ExecutionPolicy Bypass -File tools\build-desktop.ps1 -BuildDir build\desktop-win-test   # Windows
powershell -ExecutionPolicy Bypass -File tools\build-android.ps1 [-Emulator] [-Install] [-Device <serial>]
cargo run -- --local                        # in sim/: chartsim, page on http://localhost:8180
```

**Rules that apply without reading those files:**
- **Releases:** only from the head of `main`, tagged with the version before building; never from a branch.
  Never publish a different file under a version already uploaded.
- **Test runs of the desktop app** use a throwaway `--settings` file and `--on-screen x,y` on a monitor out of
  the way, so they never touch the user's settings or pop up over their work. Test copies of chartsim use `--local` (no firewall prompt).
- **Colors in QML** are the *day* color through `Theme.c("#...")` or `Theme.keep("#...")`, never a bare literal (FR-CHT-005).
  What's drawn on the map stays in the chart's colors: `Theme.m()` / `Theme.mkeep()`.
- **A change to what compiled charts contain** bumps `enc::compile::FORMAT`.
- **A changed MapLibre patch** (`tools/patches/`): rebuild MapLibre; the Pi then needs `deploy-pi.sh`, not only the binary.
- **Network connections** open only on the boat's Wi-Fi or with no Wi-Fi (on Android only with a cable, never
  over mobile data); `localhost` always (ADR-0008).
- **The Pi user** may run `apt-get`, `systemctl` and `reboot` with `sudo -n`; anything else needs the person who set the device up.
  Restart the app there with `systemctl --user restart chartplotter`, never by starting `run.sh` by hand.
