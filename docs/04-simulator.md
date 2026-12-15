# 4. Simulator — `chartsim` (companion test tool)

*Built (in `sim/`):* the Leaflet map, placing and dragging the
boat, steering by dragging its bow handle, and NMEA 0183 (RMC, GGA, GLL, VTG, HDT, HDG, GSA,
GSV, ZDA) on a TCP server and UDP broadcast, port 10110 (to each network's broadcast address, or
`--udp-target`). `chartsim record host:port file` and `--replay file@port`
(repeatable, each on its own TCP port, `--replay-speed`), with a "Recordings" list in the web
page. other ships and aids to navigation (AIS, in the boat's stream), placed, steered and named from the page, with
scenarios saved and loaded (`--scenario file.json`) and a plain HTTP API for scripts (`POST /command`, `GET /state`,
`GET /scenario`; see `sim/src/web.rs`). a Signal K server, with the **Instruments** tab (wind,
depth, engine, tanks, batteries, weather, alarms; presets), each group switched per protocol. 
NMEA 2000 as a gateway's RAW lines on TCP and UDP 1457. Everything else below (Actisense and SocketCAN
output, faults, scripted scenarios over time, headless mode, the GPS imitations) is still the plan.

## 4.1 Purpose

Drive ChartPlotter (and other plotters, e.g. OpenCPN, for cross-checking) with realistic boat
data **without a boat**. It is used for manual exploratory testing and for scripted automated tests.

## 4.2 User experience

A local web page (`http://localhost:8180`) showing a slippy map:

- **Base map:** OpenStreetMap tiles with an OpenSeaMap seamark overlay, shown with Leaflet. No API key or billing account is needed. Google Maps would need a key and billing, so it is not used. MapLibre is an option if we later want ENC tiles from the core in the simulator too.
- **Drop boat:** Click to place the vessel. Drag to move it, which simulates a position jump.
- **Steer:** Heading dial and speed slider. Optional autopilot "follow route" mode, where you click route points on the map.
- **Environment (R2):** True wind direction/speed, current set/drift, and a depth source (constant, or read from an imported ENC).
- **AIS targets (R2):** Drop extra vessels with their own course and speed, sent as `!AIVDM` (an AIS encoder shared with the core, so decoding is tested by round trip).
- **Outputs panel:** Enable or disable each output, set ports, and see live counters per output. **Several outputs at once on different ports**, each with its own content, so one chartsim can imitate the boat's network (`:10110`) and a local AIS receiver such as AIS-catcher (`:10113`) together, to test connection priority and failover ([ADR-0008](adr/0008-boat-data.md)).
- **Record and replay:** record any NMEA stream (e.g. `localhost:10113` from AIS-catcher) to a file with a timestamp per line, and replay a file on an output at 1×–N× speed. Recordings: our own, Kystverket's open AIS feed (NLOD), and the Signal K server's and canboat's samples (licences to check). Big files go in `testdata/downloads/`, small excerpts in the repository as test fixtures.
- **Faults panel:** GPS dropout for N s, checksum corruption rate, stale heading, fix quality degradation, clock offset, burst/flood; a source that stops (failover).
- **Scenarios:** Save or load the full state as JSON. Play back a recorded scenario. Scripted AIS scenarios: a crossing ship (CPA/TCPA), a ship that goes silent, two outputs both sending AIS.

## 4.3 Outputs

| Protocol | Transport(s) | Default | Content (MVP) |
|----------|-------------|---------|---------------|
| NMEA 0183 | TCP server, UDP broadcast | TCP 10110, UDP 10110 | RMC, GGA, GLL, VTG, HDT, HDG, GSA, GSV, ZDA, ROT; AIS (VDM). The Instruments tab's groups too: MWV, MWD, DPT, DBT, MTW, VDR, VHW, VLW, RSA, RPM, MDA, ALR, and XDR (heel, engine, tanks, batteries, cabin; its names aren't standard). Each group is switched on or off for NMEA 0183 and Signal K separately; values NMEA 0183 has no sentence for (autopilot, gear, fuel use, load, charge %) are marked "not available" |
| NMEA 0183 | Virtual/real serial (via com0com on Windows, pty on Linux) | off | as above |
| NMEA 2000 | Yacht Devices RAW over TCP/UDP (`sim/src/n2k_out.rs`) | TCP 1457, UDP broadcast to 1457 (`--n2k-port`, `--n2k-udp-target`, `--no-n2k-udp`, `--no-n2k`) | PGN 126992, 129025, 129026, 129029, 127250, 127251; the Instruments tab's groups (wind 130306, depth 128267, water temperature, current 130577, speed 128259, log 128275, attitude, rudder, engines 127488/127489, tanks 127505, batteries 127508/127506, temperatures 130312, pressure 130314, humidity 130311), each its own source address, instances numbered from 0; AIS 129038, 129039, 129041, 129794, 129809, 129810. Each group switched for NMEA 2000 separately; alarms not available |
| NMEA 2000 | Actisense (NGT-1 binary / ASCII) over TCP | off | as above |
| NMEA 2000 | Linux SocketCAN (`vcan0` or real CAN adapter) | off (Linux only) | as above, plus address claim |
| Signal K | A Signal K 1.7 server (ADR-0008): discovery (`GET /signalk`, mDNS `_signalk-ws._tcp`/`_signalk-http._tcp`), WebSocket deltas with `subscribe=self\|all\|none` and subscribe messages, meta (units, display names, alarm zones), the REST tree, access requests approved on the page. The page's **Instruments** tab sets every value (wind, depth and water, motion and steering, engine, tanks, batteries and power, weather and cabin), with presets, wobble, groups switched off, and alarms (standard ones by hand, zone ones past a limit). The real Signal K server is still the check that we read the genuine thing | TCP 3000 (`--signalk-port`, `--no-signalk`) | Own boat: ~90 paths, 1 Hz; AIS ships as `vessels.urn:mrn:imo:mmsi:*` and aids as `atons.*` |
| Built-in GPS (Android) | Companion **mock-location helper app** that connects to chartsim and is set as the device's mock location provider (developer options); or the Android emulator's `geo fix` / gRPC control | off | Position, speed, bearing, accuracy. Lets us test the internal-GPS path, the background service and failover on a real phone |
| USB GPS imitation | Virtual serial port (com0com on Windows, pty on Linux) at a chosen baud rate | off | NMEA 0183, to test auto-detection and baud probing |
| gpsd imitation | TCP 2947, gpsd JSON protocol | off | TPV/SKY reports |

The NMEA 0183, NMEA 2000 and AIS outputs use the core's own encoders (shared crates), so
chartsim tests those encoders, but it is **not an independent check of the decoders**: a
misreading of a field layout is encoded the same way it is decoded, and the two agree. The
independent checks are elsewhere:

- known answers from another implementation: canboatjs's test messages, decoded in
  `core/n2k/src/known_answers.rs` and compared with the values canboatjs expects;
- the Signal K output, which chartsim writes from the specification and not with the core's
  code (`sim/src/signalk.rs`), so a misunderstanding on either side shows up;
- other receivers, run as programs on chartsim's output: a Signal K server, canboat's
  `analyzer` and another plotter (OpenCPN).

## 4.4 Architecture

```
Browser (Leaflet UI)  ⇄  WebSocket/JSON control API  ⇄  chartsim (Rust, Tokio)
                                                         ├─ vessel kinematics model (fixed tick, e.g. 10 Hz)
                                                         ├─ fault injector
                                                         ├─ recorder / replayer (timestamped NMEA files)
                                                         └─ output sinks (0183 / N2K), several at once
```

- A single binary for Windows, Linux and the Pi, with the web UI embedded in it.
- **Headless mode:** `chartsim run scenario.json --speed 10x` lets CI drive the core end-to-end.
- The control API is documented, so tests can steer the boat from code.

## 4.5 Requirements

See FR-SIM-001…007 in [02-requirements.md](02-requirements.md#simulator--companion-tool-fr-sim).
