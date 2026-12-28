# chartsim: running and testing with it

**chartsim** (run in `sim/`, its own Cargo workspace; same fmt/clippy/test commands as the core's, in `CLAUDE.md`):
```
cargo run                                   # map on http://localhost:8180, NMEA on TCP+UDP 10110
cargo run -- --udp-target 127.0.0.1:10111   # UDP to one address instead of LAN broadcast
cargo run -- --replay <file>@10114 [--replay ...] [--replay-speed 10]   # a recording on its own TCP port
cargo run -- record localhost:10113 <file>  # record a stream, a time tag per line
cargo run -- --scenario <file.json>         # start with a saved boat and ships
cargo run -- --signalk-port 3001            # Signal K server elsewhere than 3000 (or --no-signalk)
cargo run -- --n2k-port 1458                # NMEA 2000 (Yacht Devices RAW) elsewhere than TCP 1457 (or --no-n2k)
cargo run -- --help
```
Signal K (FR-SIM-004): chartsim is a Signal K 1.7 server on port 3000 (`ws://localhost:3000/signalk/v1/stream`,
REST `/signalk/v1/api/`, announced by mDNS). The page's tabs: **Boat & ships**, **Instruments** (every value: wind,
depth, engine, tanks, batteries, weather, alarms; presets; Metric/US) and **Signal K** (ask-before-sharing switch,
access requests to approve, clients, the data sent); `http://localhost:8180/#instruments` opens a tab. By script:
`{"cmd":"set_instrument","id":"depth","value":3.2}` (SI units), `preset` (`motoring`, `overheating`...), `alarm`
(`{"name":"mob","on":true}`), `set_group` (each group goes out over Signal K and NMEA 0183, switched separately: `{"cmd":"set_group","group":"engine","protocol":"nmea0183","on":false}`), `set_protocol` (a whole protocol off, the page's **Sending** row: `{"cmd":"set_protocol","protocol":"signalk","on":false}`), `set_security`, `approve_access` (`sim/src/instruments.rs`, `signalk.rs`).
**Rolling in waves** (Motion; `{"cmd":"set_instrument","id":"roll","value":0.087}` is 5° each way) swings the heel and,
as a masthead sensor does, the wind: 5° swings a 12 kn wind from abeam between about 9 and 15.
**True wind** (Wind; `{"cmd":"set_instrument","id":"wind.trueSource","value":2}`) is sent by the instruments (0), worked
out by the Signal K server (1: `$source` `derived-data`, and none over NMEA) or not sent at all (2), to see the app say
where it's from and work it out itself (FR-DAT-015).
Engines and batteries: one main engine and the house and engine batteries by default; the groups **Twin engines** (`propulsion.port`, `propulsion.starboard`), **Generator** (`propulsion.generator`, `electrical.ac.generator`, its start battery) and **More battery banks** (`electrical.batteries.thruster`) start switched off: `{"cmd":"set_group","group":"twin","on":true}` (`generator`, `banks`); presets `twin_motoring`, `generator`.
NMEA 2000 (FR-SIM-003): every group but the alarms also goes out as a gateway's RAW lines, on TCP 1457 and broadcast to UDP 1457 (`--n2k-udp-target`, `--no-n2k-udp`); `"protocol":"nmea2000"` in `set_group`/`set_protocol`. The app reads it on any network connection (a TCP or UDP one to port 1457, e.g. `{\"type\":\"nmea2000_tcp\",\"id\":\"c1\",\"host\":\"localhost\",\"port\":1457,\"on\":true}`).
The group **Numbered** (`numbered`, off at first) sends values as an NMEA 2000 gateway numbers instances, with no names: `tanks.fuel.1`, `tanks.freshWater.1`, `electrical.batteries.0` and `.1`, `propulsion.1` (the app names them Fuel 2, Battery 1, Engine 2).
Other ships (AIS, FR-SIM-006) are added, steered and named on the web page, or by script:
`curl -d '{"cmd":"add_ship","lat":47.69,"lon":-122.42,"name":"Ferry","sog_knots":12}' localhost:8180/command`
(commands in `sim/src/state.rs`; `aim_ship` puts one on a collision course): 204 when done, 400 when it
isn't a command, 409 with the reason when it changes nothing (no such ship); `GET /state`, `GET /scenario`.
The real Signal K server (Node.js, `npm install -g signalk-server`; FR-DAT-003 tests): `tools\signalk-test.ps1 [-Reset] [-ReadOnly] [-Nmea]` runs it on port 3000 with security on, fed by chartsim (start that with `--local --signalk-port 3001`); settings in `build\signalk-test`, admin password in `admin-password.txt` there.
While chartsim runs (its exe is locked), test a change with `--target-dir ..\build\chartsim-test` on other ports.
A test copy runs with `--local` (every port on localhost, UDP to 127.0.0.1, Signal K not announced), so Windows never asks to let it through the firewall.
Recordings (FR-SIM-009, ADR-0008) are NMEA lines with an NMEA 4.0 TAG block time in front
(`\c:<unix ms>*hh\`; seconds read too); replay sends them without it, at their recorded pace (silences over 30 s
shortened), looping. They live in `testdata/downloads/recordings/` (gitignored): e.g.
`ais-seattle-2026-11-03.nmea`, AIS from an RTL-SDR receiver through AIS-catcher
(`AIS-catcher -S 10113 -N 8100`: UDP to chartsim's port 10113, its own map on http://localhost:8100).
