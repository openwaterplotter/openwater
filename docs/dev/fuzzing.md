# Fuzzing the parsers

**Fuzzing** (WSL Debian, nightly; setup in `docs/setup/windows-dev-setup.md` step 7b). Run from
Windows PowerShell in the repository's folder (WSL starts in the same folder), not Git Bash
(which rewrites the paths):
```
wsl -d Debian -- bash tools/fuzz.sh            # list targets
wsl -d Debian -- bash tools/fuzz.sh parse 300  # fuzz 5 min
```
Other crates come first by name: `fuzz.sh tides bundle 300`, `tides noaa`, `enc read`, `ais assemble`, `n2k read` (NMEA 2000 gateway lines), `gpx read`, `tz parse` (the time zones file), `weather read`, `settings dashfile` (dashboards files, .owdash), `charts catalogue` (NOAA's chart catalogue).
A crash lands in `core/<crate>/fuzz/artifacts/<target>/`: fix it, add the input as a unit test.
The `parse` target also checks that encoder output parses and that encoding is stable.
CI builds every target on stable (`cargo check --locked`), so a changed API or a stale
`fuzz/Cargo.lock` fails there; it doesn't run them. After a dependency change in a crate, update
its fuzz lock file too (`cargo check --manifest-path core/<crate>/fuzz/Cargo.toml --bins`).
