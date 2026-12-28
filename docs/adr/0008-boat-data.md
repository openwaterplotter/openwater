# ADR-0008: Boat data: a Signal K-shaped model, ordered connections, trusted networks

- **Status:** Accepted 2026-11-03.
- **Related:** FR-DAT-001..011, FR-GPS-010, FR-SIM-003/004/006/007, NFR-SEC-002/003, ADR-0005
  (state stream + commands), ADR-0006 (settings), hard rules 3, 4 and 5.

## Context

So far the core reads NMEA 0183 (TCP, UDP broadcast, USB GPS, gpsd) into an own-ship-only
`vessel` model. Next come AIS (R2), NMEA 2000 and Signal K. The picture:

- Many boats that outgrow a single app run **OpenPlotter with the Signal K server**, which
  gathers NMEA 0183 and 2000, converts everything to Signal K and offers only Signal K to
  chart plotters and dashboards. OpenWater must work with that server, but never require it.
- So OpenWater should *think* in Signal K from the inside: every input is converted to Signal
  K-shaped data, and the core behaves as if it were talking to a Signal K server. Moving a boat
  from "OpenWater alone" to "OpenPlotter + OpenWater" then changes where the data comes from and
  nothing else, for us as we build it and for the user who makes that move.
- A cheap **USB SDR** (RTL-SDR, e.g. NESDR Mini 2) with a decoder such as AIS-catcher is a
  popular way to get AIS.
- NMEA 0183 has **no authentication**. A broadcast listener open on any network (a marina, a
  café) exposes our parsers to whoever is on it.

## Decision

### 1. Signal K-shaped data, typed in Rust
- The core's data store holds **contexts** (`vessels.self`, and `vessels.urn:mrn:imo:mmsi:<n>`
  for every AIS target), each with **paths** (`navigation.position`,
  `navigation.speedOverGround`, ...) whose values carry a **`$source`** and a **timestamp**, as
  Signal K's full model does. Values are in **SI units** (radians, m/s, metres, Kelvin);
  conversion to the user's units happens only at display, as now.
- Every input becomes Signal K **deltas** (context, source, timestamp, path/value pairs) before
  it reaches the store. A Signal K server is then just one more input whose deltas need no
  conversion.
- **Typed, not JSON strings:** inside Rust, deltas and values are typed (a `Path` enum for the
  paths we understand, with an `Other(String)` case so unknown paths pass through), and they
  serialize to and from real Signal K JSON with serde. Someone who knows the protocol can read
  the code and the state stream; parsers stay panic-free (hard rule 5); the Pi isn't parsing
  JSON for every sentence.
- **Same conversions as the server:** our 0183 and N2K adapters produce the paths the Signal K
  project's own mappings (`nmea0183-signalk`, `n2k-signalk`) produce, and similar `$source`
  labels, so a user who moves to a server sees the same data. Those mappings are a
  specification only; we write our own Rust (check their licence before relying on them).
- The `vessel` crate's own-ship model becomes this store; own ship is `vessels.self`.
  Staleness, source rank and failover (FR-DAT-005) and the existing own-ship rules
  (FR-GPS-016) carry over, keyed by `$source`.

### 2. Connections: an ordered list, one winner per kind of data
- Settings → Connections becomes a **list** the user can reorder (today it is one USB GPS
  switch, one network address and one broadcast switch). Several network connections may exist
  at once, e.g. the boat's multiplexer on `:10110` and a local AIS-catcher on `:10113`.
- **For each kind of data** (position, heading, depth, wind, AIS, ...), the **highest
  connection in the list that is offering it wins; lower ones are ignored** for that kind. No
  special case for AIS: if two connections both send AIS, the higher one's targets are shown
  and the lower one's are not (reorder the list to change that).
- **Failover:** when the winner stops offering a kind of data, the next one down takes over.
  "Offering" means a value arrived within that kind's staleness limit; for **AIS**, any AIS
  message in the last **6 minutes** (twice the longest normal reporting gap: a ship at anchor
  or a Class B static report, every 3 minutes), so a quiet sea doesn't count as a dead source.
- **Default order** (FR-GPS-010): boat network connections (NMEA 0183 multiplexer, NMEA 2000
  gateway, Signal K server), then external GPS (USB, Bluetooth, HAT), then the device's own
  location. A Signal K server is one entry in the list, not an automatic winner.
- The active source of each kind is always visible (FR-DAT-006).
- **Measured before worked out (FR-DAT-015).** Each value is from the *instruments*, worked out by
  the *Signal K server*, or worked out by *OpenWater*, and is taken in that order, even when the
  server is higher in the list than the connection with the instrument. A value of the server's
  counts as worked out only when its `$source` is `derived-data`, the plugin that does that;
  everything else it sends is passed on from an instrument. OpenWater's own go into the store as
  one more source, under the same paths, and only where nothing fresh is sent.
- Settings: the list needs a new list-valued kind in the settings registry and a migration
  from the three `connections.network*` keys and `connections.udp` (ADR-0006 §4).

### 3. Network connections open only on the boat's Wi-Fi
- Every **network** connection (TCP client, UDP broadcast listener, Signal K) belongs to the
  **boat's Wi-Fi network, identified by its name (SSID)**. Its socket is **opened only while
  this device is on that network**, and closed otherwise: not opened and ignored, closed. On
  any other Wi-Fi the connection shows "Waiting for '<name>'".
- **Wired networks (Ethernet) are treated as trusted**: a Pi wired to the boat's router, or a
  development PC, connects as before. "Wired" is a device on no Wi-Fi at all: finding which
  adapter a cable is on differs on every system, and this is stricter where both are in use. A
  device on two Wi-Fi networks needs both to be the boat's. When the Wi-Fi can't be read at
  all, connections wait, as on an unknown network.
- **Never over mobile data:** on Android "wired" is a cable, and every boat connection is put on
  the Wi-Fi or cable itself (`boat_net.rs`), never on what Android prefers, which on a boat's
  Wi-Fi without internet is mobile data; if it can't be, it isn't opened. Not covered: a
  phone's own hotspot (its network can't be asked for), or a computer with a mobile modem.
- **This computer** (`localhost`, e.g. AIS-catcher running beside the app) is always allowed:
  such a connection never leaves the device. So is the `--nmea` test option.
- **USB, serial and the device's own location** are not network connections and are unaffected.
- **Setting the boat network:** first run asks once, in plain words, "Are you on your boat's
  Wi-Fi now?"; yes makes the current network the boat's. Nothing listens on other networks, so
  data isn't "offered when heard" there (FR-DAT-001): the user looks for it.
- **Finding connections:** Settings → Connections has two buttons, **Find connections** and
  **Add by address** (a typed form, for a gateway Find doesn't find: an unusual port, a busy
  network). Find connections looks for 15 s (Look again for more), on the boat network only, in
  every way there is:
  - Signal K servers announcing themselves (mDNS, FR-DAT-003), and a Signal K server on this
    computer on ports 3000 and 3443 (one here may announce itself on the loopback only; a Pi
    may run both);
  - broadcasts on UDP 10110, 1456, 1457 and 2000, NMEA 0183 or NMEA 2000 (Yacht Devices RAW);
  - gateways at the router address (a gateway with its own hotspot usually is it) and on this
    computer, on ports 10110, 2000, 1456 and 1457, kept only if they send NMEA 0183 or 2000
    within seconds.

  A broadcast's sender is tried for a connection too (most gateways take one, and it's more
  reliable over Wi-Fi), and when it answers with the same protocol it's offered that way: a
  connection to the gateway itself rather than listening for everyone's. A broadcast is offered
  and added as a gateway at its sender's address: a gateway connection that nothing answers
  listens on its port for that address's broadcast, and uses it while it comes, so the user
  needn't know how a gateway sends. What's found and not added yet is listed, each with its own
  Add next to its words, and the panel stays open for more.
- **Windows' firewall:** the button is the user action Windows' "allow this app to listen?"
  question follows. The Windows package declares inbound UDP 10110 and UDP 5353 (mDNS), so the
  Store build doesn't ask at all.
- **What this does and doesn't protect against** (say so in the docs, plainly): it keeps our
  code unreachable from untrusted networks and stops another boat's data being used in a
  marina. It does not stop someone on the boat's own network from sending false data, or a
  fake network with the same name. A flaw in the operating system's own network stack is
  reached by any packet, whether or not we listen. A **Signal K server with security on** is
  the authenticated option (below).
- Matching by **name** was chosen over the access point's hardware address: names are what
  users understand and survive a replaced router or a mesh system; the hardware address is
  harder to fake but changes with them: a balance of convenience and security.

### 4. Signal K server: a client only
- OpenWater connects to a Signal K server (mDNS discovery, WebSocket deltas, FR-DAT-003).
  Authentication: an **access request** (the app sends its name; the boat's admin approves it
  in the server's web page; the app keeps the token in its own file, NFR-SEC-003). A server may also allow
  read-only access without logging in. Plain `ws://` by default; `wss://` when the server has
  HTTPS (NFR-SEC-004): the server's own certificate is trusted on first use
  and pinned, a changed one asks (**Trust it**), and an encrypted connection never goes back to
  plain.
- **OpenWater never becomes a Signal K server** or a data source for other apps. A boat that
  needs several apps runs OpenPlotter / the Signal K server, and every app, OpenWater included,
  reads from it. OpenWater offers no service on the network at all: no NMEA, Signal K or web
  server (NFR-SEC-002).

### 5. AIS from a USB SDR is an Advanced connection
- **Dedicated USB AIS receivers** (they send `!AIVDM` sentences over a serial port, usually at
  38400 baud) are found by themselves, like a USB GPS (`usb_gps.rs`; tried with a CH340
  USB-serial receiver at 38400). AIS can be quiet for many seconds, so at 38400 the search
  listens up to 30 s, and a port that sent nothing at all is listened to again later (30 s,
  doubling to 5 min) instead of being ruled out. The device is named by what it sends ("USB AIS
  receiver", "USB GPS and AIS receiver"), the notice says "AIS receiver found", and with ships
  only the chart says "No position: no GPS connected", not "waiting for a fix".
- **Several USB devices at once** (a GPS and an AIS receiver on two ports): the search keeps
  going while a device is read, and each device found is read on its own thread as connection
  `usb_gps/<port>`.
- **A card per device,** so turning off one (the GPS) doesn't turn off another (the AIS): each
  device found is remembered by what it is (USB vendor and product ids and serial number,
  `usb_gps::identity`), as a `usb_device` entry of its own in the list (`usb1`, `usb2`...), with
  its own switch and place. A device seen for the first time goes where the USB place is, on
  unless that place's switch ("new devices") is off. Its card shows only while it's plugged in;
  the USB place's card shows while no device has one. Two devices alike without serial numbers
  are one: the second is read under the USB place. At most 6 are remembered (one not plugged in
  is forgotten to make room). **gpsd** (FR-GPS-008) gets a switch too, and a USB device gpsd
  reads is left to it (its card says "Read through gpsd"): the core asks gpsd for its devices
  even with its switch off.
- An **RTL-SDR** sends raw radio samples, and the usual driver library and decoders
  (`librtlsdr`, AIS-catcher, rtl-ais) are GPL as far as known, so they can't ship in the app
  (NFR-MNT-006). The user runs a decoder (AIS-catcher) and adds it as a network connection,
  under Advanced. Writing our own RTL2832U/R820T2 driver and AIS demodulator is possible later
  but not planned (the tuner has no public datasheet).

### 6. AIS targets on the chart
- **Moored and anchored ships** (navigational status 1 or 5, or not moving) are drawn
  small, with no course line, and their names are hidden until zoomed in, so a marina
  doesn't bury the chart.
- **The close-pass alarm** warns by default when a ship will pass within **0.5 nautical miles
  in the next 12 minutes** (CPA/TCPA); both numbers can be changed on the AIS settings page.
- **A list of ships** (sorted by how close each will pass) is useful but comes later; first
  the chart layer and the card shown by tapping a ship.
- **How a ship is drawn:** Chart No. 1 has symbols for AIS aids to navigation only, not ships,
  so ships follow ECDIS's AIS target symbols (IEC 62288): a narrow triangle pointing along the
  heading (else the course), with a dashed course line to where it will be in 6 minutes, as
  for our own boat; smaller and without a line when still; gray and crossed out when lost
  (about two reports missed); upright on the screen with no heading or course. Names from zoom
  11 for moving ships, 14 for still ones. So a busy harbor doesn't crowd when zoomed out, ships
  shrink from full size at zoom 10 to 60% at zoom 7, and still ones are hidden below zoom 9; a
  ship passing close stays full size and shown. Green, ECDIS's color for AIS targets (dark ink
  is lost among the chart's black symbols). "Ships (AIS)" in the Layers panel turns them off
  (`map.ais`, on by default).
- **The alarm:** decided in the core so every screen agrees; only while our boat is under way;
  red and larger with a bold course line while passing close (ECDIS's dangerous target), a red
  card with Silence; it stops when clear by 20%. Rescue beacons (MMSI 970/972/974: AIS-SART,
  MOB, EPIRB) are a red circle with a cross and always alarm.
- **Aids to navigation** (AIS type 21) follow Chart No. 1 S 17-18 (ECDIS): a real aid is the
  magenta radio station circle around the charted buoy; a virtual one shows its mark's function
  inside the circle, with "V-AIS". They never alarm. Base stations (type 4) aren't shown.

## How it's tested

1. **Unit, property and fuzz tests** for every parser (the AIS decoder: fixed vectors,
   multi-part messages, bad checksums, fuzzing). An **AIS encoder** too, used by chartsim and
   for round-trip tests, as `nmea0183`'s `parse` fuzz target does.
2. **Replay of real recordings in chartsim** (`record`, `replay` with timestamps and speed),
   **several streams at once on different ports**, so one chartsim imitates the boat's
   network and a local AIS-catcher together. Recordings: AIS around Seattle (an
   AIS-catcher, matching the Puget Sound test charts); Kystverket's open AIS feed (Norway,
   NLOD licence, heavy traffic for load tests); the Signal K server's samples (`plaka.log`,
   `aava-n2k.data`) and canboat's samples for N2K (licences to check). Big files in
   `testdata/downloads/` (gitignored); small excerpts in the repository as fixtures.
3. **Synthetic AIS in chartsim** (FR-SIM-006): targets dropped on the map, and scripted
   scenarios (a crossing ship, a ship that goes silent, two connections offering AIS, a
   connection that stops) for CPA/TCPA alarms, priorities and failover, which recordings
   can't guarantee.
4. **The real Signal K server** (Node, run in WSL), fed by chartsim and the recordings, to test
   our Signal K client against the genuine server, its conversions and its access requests.
5. **chartsim as a Signal K server** (FR-SIM-004), so every value a boat might send (wind,
   depth, engine, tanks, batteries, weather, alarms) can be set on its page and watched
   arriving, with access requests approved there. It's written from the specification, apart
   from the core's types, and the real server remains the check. It sends NMEA 2000 too, as a
   gateway's RAW lines (FR-SIM-003).

## Order of work
1. This ADR and the requirement changes.
2. chartsim: record, replay, several outputs at once; then a recording of real AIS traffic.
3. Core: the Signal K-shaped store replaces the own-ship model; NMEA 0183 emits deltas. No
   visible change.
4. Connections: the ordered list, trusted Wi-Fi, finding connections, the settings migration.
5. AIS: decoder and encoder, targets as a map layer, target card, CPA/TCPA and the close-pass
   alarm, an AIS settings page; USB AIS receivers found by themselves.
6. Signal K client (`chartcore/src/signalk.rs`, `vessel::from_signalk`, FR-DAT-003): tokens in
   their own file, Ask again after a no, servers found by mDNS, `wss://` with the certificate
   trusted on first use (NFR-SEC-004); tested against chartsim's server and the real one.
7. NMEA 2000 gateways: Yacht Devices RAW over TCP and UDP (`core/n2k`, `vessel::from_n2k`,
   FR-DAT-002), chartsim sending it (FR-SIM-003). Actisense and SocketCAN (a CAN HAT on the
   Pi) follow.

All but Actisense and SocketCAN are built.

## Consequences
- ✅ One data model for every input; a Signal K server slots in without changing the rest.
- ✅ AIS needs nothing special: targets are vessels in the same store.
- ✅ Our parsers can't be reached from untrusted Wi-Fi.
- ⚠️ A refactor of `vessel` and the state stream before AIS (step 3); the shells read the new
  shape.
- ⚠️ Users who move between networks (home, marina, boat) must set the boat network once, and
  connections wait off the boat's Wi-Fi; a development PC on Wi-Fi needs its network set too.
- ⚠️ Reading the Wi-Fi name is platform code: NetworkManager on the Pi and F10R (already used
  for Wi-Fi setup), the WLAN API on Windows, `WifiManager`/`ConnectivityManager` on Android
  (which needs a location permission to read the SSID).
- ⚠️ A list of connections replaces three settings keys: a settings migration (ADR-0006).
