//! Connections that bring navigation data in (FR-DAT, FR-GPS): a gateway over TCP from the
//! boat network (a multiplexer, chartsim, an AIS receiver, an NMEA 2000 gateway), its broadcast
//! over UDP, gpsd (FR-GPS-008), and a USB GPS (`usb_gps.rs`, FR-GPS-006). Which run, and in
//! what order, is the list of connections (`links.rs`, ADR-0008 §2); the vessel store takes
//! each value from the best fresh source (FR-DAT-005, FR-GPS-010). A Signal K server is in
//! `signalk.rs`.
//!
//! A network connection reads NMEA 0183 sentences and NMEA 2000 frames as a gateway sends them
//! (FR-DAT-002, the Yacht Devices RAW format), each line by its look, whatever the user said
//! the device was: a gateway's port sends one or the other, and the user needn't know which.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use vessel::Source;

use crate::{SharedState, links, lock};

/// Longest line we accept: NMEA 0183 allows 82 characters; leave room for proprietary
/// sentences and gpsd's JSON. Longer means garbage (or an attack) and is thrown away (hard
/// rule 5).
const MAX_LINE: usize = 1024;
/// With nothing received for this long, a connection shows as "silent".
const SILENT_AFTER: Duration = Duration::from_secs(5);
/// ...unless all it has been sending is AIS: ships report every few seconds to every few
/// minutes, so a receiver in a quiet place has long pauses (one message every 8.5 s on average
/// is usual for a receiver at a window).
const AIS_SILENT_AFTER: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_FIRST: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(10);
const GPSD_PORT: u16 = 2947;
const GPSD_LOOK_EVERY: Duration = Duration::from_secs(10);
/// The well-known port for NMEA 0183 over UDP (IANA "nmea-0183", also used for TCP).
pub const UDP_PORT: u16 = 10110;
/// How long the add form's "Listen for a broadcast" switch listens at most, if nothing
/// switches it off (the form closes it; this is in case a screen never does).
pub const LOOK_FOR: Duration = Duration::from_secs(15 * 60);

/// The kinds of connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// NMEA 0183 over TCP from the boat's network (a "nmea0183_tcp" entry of the list).
    Network,
    /// The --nmea test option: a TCP source given on the command line, not saved.
    Manual,
    /// A GPS plugged in by USB, found by itself (FR-GPS-006, FR-GPS-009).
    UsbGps,
    /// gpsd on this computer (FR-GPS-008).
    Gpsd,
    /// The device's own GPS, its NMEA handed over by the app (Android; [`device_nmea`]).
    DeviceGps,
    /// NMEA 0183 broadcast to the whole network over UDP (chartsim, many Wi-Fi gateways).
    Udp,
    /// A Signal K server's delta stream (FR-DAT-003, `signalk.rs`). "signalk", as the
    /// list's type is.
    #[serde(rename = "signalk")]
    SignalK,
}

/// The kinds of boat data a connection can send, in the order they're listed: each connection
/// says what it's sending, in plain words.
const KINDS: [&str; 15] = [
    "position",
    "course",
    "speed",
    "heading",
    "depth",
    "wind",
    "speed through water",
    "water temperature",
    "engine",
    "tanks",
    "batteries",
    "weather",
    "alarms",
    "AIS",
    "other data",
];
/// A kind counts as sent for this long after it last came; AIS for 6 minutes, as ships at
/// anchor report every 3 (ADR-0008 §2).
const KIND_FOR: Duration = Duration::from_secs(10);
const AIS_FOR: Duration = Duration::from_secs(360);

/// What a valid line carries: from what it gave the vessel store if we read it, else from
/// its sentence type.
fn line_kinds(parsed: &Result<nmea0183::Sentence, nmea0183::Error>) -> Vec<&'static str> {
    match parsed {
        Ok(nmea0183::Sentence {
            message: nmea0183::Message::Vdm(_) | nmea0183::Message::Vdo(_),
            ..
        }) => vec!["AIS"],
        Ok(sentence) => vessel::from0183::delta(sentence, Source::default(), "", 0)
            .map(|d| delta_kinds(&d))
            .unwrap_or_default(),
        Err(nmea0183::Error::Unsupported(formatter)) => {
            // The sentence type ("VWR"); a proprietary sentence gives its whole address
            // ("PGRME"), which is something else.
            vec![match Some(formatter.as_str()) {
                Some("VWR" | "VWT") => "wind",
                Some("VBW") => "speed through water",
                Some("GNS") => "position",
                Some("THS") => "heading",
                _ => "other data",
            }]
        }
        Err(_) => Vec::new(),
    }
}

/// What a delta carries, in the words a Signal K connection uses, from the paths it gave. The
/// GPS's own details (satellites, variation) aren't "other data" to a sailor; another ship is
/// AIS.
fn delta_kinds(delta: &vessel::signalk::Delta) -> Vec<&'static str> {
    if delta.context != vessel::signalk::Context::OwnShip {
        return vec!["AIS"];
    }
    let mut kinds: Vec<&'static str> = Vec::new();
    for v in delta.updates.iter().flat_map(|u| &u.values) {
        let p = v.path.as_str();
        if p.starts_with("navigation.gnss.") || p.starts_with("navigation.magnetic") {
            continue;
        }
        let kind = crate::signalk::kind_of(p);
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

/// What a gateway's NMEA 2000 lines carry (for the Find look); `None` if none is one.
fn n2k_kinds(lines: &[&str], assembler: &mut n2k::Assembler) -> Option<Vec<&'static str>> {
    let mut any = false;
    let mut kinds = Vec::new();
    for line in lines {
        let Ok(raw) = n2k::ydraw::parse(line) else {
            continue;
        };
        any = true;
        let Some(packet) = assembler.add(&raw.frame) else {
            continue;
        };
        let Some(m) = n2k::decode(packet.id.pgn, &packet.data) else {
            continue;
        };
        if let Some(d) = vessel::from_n2k::delta(&m, Source::default(), "", 0, 0) {
            kinds.extend(delta_kinds(&d));
        }
    }
    any.then_some(kinds)
}

/// `kinds` in the order of [`KINDS`], once each.
pub fn in_order(kinds: impl Iterator<Item = &'static str> + Clone) -> Vec<&'static str> {
    KINDS
        .into_iter()
        .filter(|k| kinds.clone().any(|seen| seen == *k))
        .collect()
}

/// Now, in milliseconds since 1970 (a Signal K update's timestamp).
pub(crate) fn unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// A connection's GPS signal, from its GGA sentences: what the strength bars show.
#[derive(Debug, Clone, Serialize)]
pub struct Signal {
    /// "none", "weak", "fair" or "good" (`vessel::signal_level`).
    pub level: &'static str,
    /// Satellites used in the fix.
    pub satellites: Option<u8>,
    pub hdop: Option<f64>,
}

/// Without a GGA for this long, the signal shows as "none".
const SIGNAL_STALE: Duration = Duration::from_secs(10);

/// Where a connection is, as the state gives it ("connecting", "cert_changed", ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Connecting,
    Receiving,
    /// Connected, but nothing has come for a while.
    Silent,
    Retrying,
    /// A Signal K server said no; asked again when the user says so.
    Refused,
    /// A Signal K server's certificate isn't the one trusted; read again when the user trusts
    /// it.
    CertChanged,
    /// For the boat's Wi-Fi (ADR-0008 §3).
    Waiting,
}

/// What the connections screen shows for each connection (FR-DAT-006).
#[derive(Debug, Clone, Serialize)]
pub struct ConnectionStatus {
    /// Its id in the list ("c1", "usb_gps", ...), or "manual".
    pub id: String,
    pub kind: Kind,
    /// In plain words, e.g. "u-blox GPS on COM3" or "NMEA 0183 gateway".
    pub label: String,
    /// e.g. "tcp://192.168.1.10:10110" or "COM3".
    pub address: Option<String>,
    pub status: Status,
    /// Why it isn't working, in plain words (NFR-USE-005), e.g. "Nothing is answering at
    /// 192.168.4.1 on port 10110. Is the device on, and is the port right?"
    pub last_error: Option<String>,
    /// The system's own message, for troubleshooting ("Details" in the app).
    pub detail: Option<String>,
    pub sentences: u64,
    /// Lines that weren't valid NMEA (FR-DAT-009: counted and discarded).
    pub bad_sentences: u64,
    /// The last of them, as it came (at most [`BAD_KEPT`] characters), and what was wrong with
    /// it: for finding out what a device sends (the Android app logs it).
    pub last_bad: Option<String>,
    /// Sentences per second, recently.
    pub rate: f64,
    /// The GPS signal, if this connection sends GGA sentences.
    pub signal: Option<Signal>,
    /// What it has been sending lately, in plain words and a fixed order: "position",
    /// "course", "speed", "heading", "depth", "wind", ..., "AIS" (see [`KINDS`]).
    pub data: Vec<&'static str>,
    /// Encrypted (a Signal K server over TLS, NFR-SEC-004).
    pub encrypted: bool,
    /// It has sent NMEA 2000 (FR-DAT-002): the card calls it an NMEA 2000 gateway.
    pub nmea2000: bool,
    #[serde(skip)]
    kinds_seen: BTreeMap<&'static str, Instant>,
    /// Its number and rank in the vessel store; the rank follows the list.
    #[serde(skip)]
    pub source: Source,
    #[serde(skip)]
    signal_at: Option<Instant>,
    #[serde(skip)]
    last_data: Option<Instant>,
    #[serde(skip)]
    rate_count: u64,
    #[serde(skip)]
    rate_since: Option<Instant>,
    /// Puts this connection's multi-sentence AIS messages back together.
    #[serde(skip)]
    ais: ais::Assembler,
    /// ... and its NMEA 2000 fast packets.
    #[serde(skip)]
    n2k: n2k::Assembler,
}

impl ConnectionStatus {
    pub fn new(
        id: &str,
        kind: Kind,
        label: String,
        address: Option<String>,
        source: Source,
    ) -> Self {
        ConnectionStatus {
            id: id.to_string(),
            kind,
            label,
            address,
            status: Status::Connecting,
            last_error: None,
            detail: None,
            sentences: 0,
            bad_sentences: 0,
            last_bad: None,
            rate: 0.0,
            signal: None,
            data: Vec::new(),
            encrypted: false,
            nmea2000: false,
            kinds_seen: BTreeMap::new(),
            source,
            signal_at: None,
            last_data: None,
            rate_count: 0,
            rate_since: None,
            ais: ais::Assembler::default(),
            n2k: n2k::Assembler::default(),
        }
    }
}

impl ConnectionStatus {
    /// A message arrived carrying these kinds of data (a Signal K delta): it's receiving.
    pub(crate) fn received(&mut self, kinds: impl Iterator<Item = &'static str>, now: Instant) {
        let mut new = false;
        for kind in kinds {
            new |= self.kinds_seen.insert(kind, now).is_none();
        }
        if new {
            self.data = in_order(self.kinds_seen.keys().copied());
        }
        self.sentences += 1;
        self.rate_count += 1;
        self.status = Status::Receiving;
        self.last_data = Some(now);
    }
}

/// By id.
pub type Connections = BTreeMap<String, ConnectionStatus>;

/// Start showing connection `id` (replacing what was shown for it).
pub fn show(shared: &SharedState, id: &str, kind: Kind, label: String, address: Option<String>) {
    let mut s = lock(shared);
    let source = links::source(&mut s, id);
    s.connections.insert(
        id.to_string(),
        ConnectionStatus::new(id, kind, label, address, source),
    );
}

/// Run `f` on `id`'s status, if it has one.
pub fn with_status(shared: &SharedState, id: &str, f: impl FnOnce(&mut ConnectionStatus)) {
    if let Some(c) = lock(shared).connections.get_mut(id) {
        f(c);
    }
}

/// Connect to an NMEA 0183 TCP source, read sentences into the vessel state, and reconnect
/// after a pause whenever the connection fails or drops. Runs until the task is aborted.
pub async fn tcp(
    id: String,
    kind: Kind,
    label: String,
    host: String,
    port: u16,
    shared: SharedState,
) {
    show(
        &shared,
        &id,
        kind,
        label,
        Some(format!("tcp://{host}:{port}")),
    );
    let mut retry = RETRY_FIRST;
    loop {
        let error = match tokio::time::timeout(
            CONNECT_TIMEOUT,
            crate::boat_net::connect(&host, port),
        )
        .await
        {
            Ok(Ok(stream)) => {
                retry = RETRY_FIRST;
                with_status(&shared, &id, |c| (c.last_error, c.detail) = (None, None));
                read_lines(stream, &shared, &id).await
            }
            Ok(Err(e)) => e,
            Err(_) => std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("no answer within {} s", CONNECT_TIMEOUT.as_secs()),
            ),
        };
        with_status(&shared, &id, |c| {
            c.status = Status::Retrying;
            c.last_error = Some(plain_error(&error, &host, port));
            c.detail = Some(error.to_string());
        });
        // Nothing takes a connection there: perhaps the device broadcasts on that port instead
        // (the user types the gateway's address and port, and the app works out how it sends).
        // Its broadcast is used while it comes.
        if kind == Kind::Network && from_broadcast(&shared, &id, &host, port).await {
            retry = RETRY_FIRST;
            continue;
        }
        tokio::time::sleep(retry).await;
        retry = (retry * 2).min(RETRY_MAX);
    }
}

/// How long to listen for a device's broadcast when it takes no connection.
const BROADCAST_WAIT: Duration = Duration::from_secs(3);
/// A broadcast that stops for this long is given up, and a connection tried again.
const BROADCAST_GONE: Duration = Duration::from_secs(30);

/// Listen on UDP `port` for what `host` broadcasts there, and read it as connection `id`'s data
/// until it stops. False if nothing came from it within a few seconds.
async fn from_broadcast(shared: &SharedState, id: &str, host: &str, port: u16) -> bool {
    let Some(sender) = Sender::of(host, port).await else {
        return false;
    };
    let Ok(socket) = bind_shared(port) else {
        return false;
    };
    let mut buf = vec![0u8; 65_536];
    let mut heard: Option<Instant> = None;
    let start = Instant::now();
    loop {
        let waited = heard.map_or(start.elapsed() > BROADCAST_WAIT, |t| {
            t.elapsed() > BROADCAST_GONE
        });
        if waited {
            return heard.is_some();
        }
        let received =
            tokio::time::timeout(Duration::from_secs(1), socket.recv_from(&mut buf)).await;
        let Ok(Ok((n, from))) = received else {
            if heard.is_some() {
                tick(shared, id);
            }
            continue;
        };
        if !sender.is(from.ip(), shared) || !crate::boat_net::may_hear(&lock(shared), from.ip()) {
            continue;
        }
        if heard.is_none() {
            with_status(shared, id, |c| {
                (c.last_error, c.detail) = (None, None);
                c.address = Some(format!("udp from {}", from.ip()));
            });
        }
        heard = Some(Instant::now());
        for line in buf.get(..n).unwrap_or_default().split(|&b| b == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if !line.is_empty() {
                handle_line(Some(line), shared, id);
            }
        }
        tick(shared, id);
    }
}

/// The addresses a device at `host` sends from.
struct Sender {
    ips: Vec<std::net::IpAddr>,
    /// This computer: any of its own addresses.
    here: bool,
}

impl Sender {
    async fn of(host: &str, port: u16) -> Option<Sender> {
        let ips = crate::boat_net::resolve(host, port).await;
        let here = crate::boat_wifi::is_this_computer(host);
        (!ips.is_empty() || here).then_some(Sender { ips, here })
    }

    fn is(&self, ip: std::net::IpAddr, shared: &SharedState) -> bool {
        self.ips.contains(&ip)
            || (self.here
                && (ip.is_loopback()
                    || crate::discover::local_networks(shared)
                        .iter()
                        .any(|(own, _)| std::net::IpAddr::V4(*own) == ip)))
    }
}

/// gpsd on this computer, as last heard from.
#[derive(Debug, Default)]
pub struct GpsdState {
    /// It answers on its port (its card shows while it does).
    pub running: bool,
    /// The devices it reads, as their real paths (a USB device it has is left to it).
    pub devices: std::collections::BTreeSet<String>,
}

/// The real path of a device (gpsd may be given a /dev/serial/by-id link), else the name.
pub fn device_path(name: &str) -> String {
    std::fs::canonicalize(name).map_or_else(|_| name.to_string(), |p| p.display().to_string())
}

/// gpsd (FR-GPS-008): many Pi boat setups run it, and it holds the GPS's serial port. Look
/// for it on this computer every few seconds; when it's there, ask it for raw NMEA and read
/// that like any other source. It only shows as a connection while it's found. Turned off
/// ("connections.gpsd"), it's still asked which devices it has, so a USB GPS it reads is left
/// to it, but its data isn't used.
pub async fn gpsd(shared: SharedState) {
    loop {
        let connect = TcpStream::connect(("127.0.0.1", GPSD_PORT));
        if let Ok(Ok(mut stream)) = tokio::time::timeout(Duration::from_secs(2), connect).await {
            let on = links::gpsd_on(&lock(&shared));
            let watch: &[u8] = if on {
                b"?WATCH={\"enable\":true,\"nmea\":true}\n"
            } else {
                b"?WATCH={\"enable\":true}\n"
            };
            if stream.write_all(watch).await.is_ok() {
                lock(&shared).gpsd.running = true;
                if on {
                    let address = format!("localhost:{GPSD_PORT}");
                    show(
                        &shared,
                        links::GPSD,
                        Kind::Gpsd,
                        "gpsd".to_string(),
                        Some(address),
                    );
                }
                read_gpsd(stream, &shared, on).await;
                lock(&shared).connections.remove(links::GPSD);
                if links::gpsd_on(&lock(&shared)) != on {
                    // Only the switch changed: ask again at once, as the other way.
                    continue;
                }
            }
        }
        {
            let mut s = lock(&shared);
            s.gpsd.running = false;
            s.gpsd.devices.clear();
        }
        tokio::time::sleep(GPSD_LOOK_EVERY).await;
    }
}

/// Read gpsd until it closes or its switch changes: its device lists always, its NMEA when
/// `on`.
async fn read_gpsd(mut stream: TcpStream, shared: &SharedState, on: bool) {
    if on {
        with_status(shared, links::GPSD, |c| c.status = Status::Silent);
    }
    let mut chunk = [0u8; 4096];
    let mut lines = Lines::default();
    loop {
        if links::gpsd_on(&lock(shared)) != on {
            return;
        }
        match tokio::time::timeout(Duration::from_secs(1), stream.read(&mut chunk)).await {
            Err(_) => {}
            Ok(Ok(0) | Err(_)) => return,
            Ok(Ok(n)) => lines.feed(chunk.get(..n).unwrap_or_default(), |line| {
                if let Some(json) = line.filter(|l| l.first() == Some(&b'{')) {
                    gpsd_devices(json, shared);
                } else if on {
                    handle_line(line, shared, links::GPSD);
                }
            }),
        }
        if on {
            tick(shared, links::GPSD);
        }
    }
}

/// Keep gpsd's devices from its messages: "DEVICES" lists them all; "DEVICE" says one came
/// (with "activated") or went.
fn gpsd_devices(line: &[u8], shared: &SharedState) {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(line) else {
        return;
    };
    let path = |d: &serde_json::Value| d.get("path")?.as_str().map(device_path);
    let mut s = lock(shared);
    match v.get("class").and_then(serde_json::Value::as_str) {
        Some("DEVICES") => {
            s.gpsd.devices = v
                .get("devices")
                .and_then(serde_json::Value::as_array)
                .map(|ds| ds.iter().filter_map(path).collect())
                .unwrap_or_default();
        }
        Some("DEVICE") => {
            let Some(p) = path(&v) else { return };
            // gpsd says a device went with "activated" 0 (or none).
            let active = v.get("activated").is_some_and(|a| {
                a.as_str().is_some_and(|t| !t.is_empty()) || a.as_f64().is_some_and(|n| n > 0.0)
            });
            if active {
                s.gpsd.devices.insert(p);
            } else {
                s.gpsd.devices.remove(&p);
            }
        }
        _ => {}
    }
}

/// NMEA 0183 broadcast on the network (a "nmea0183_udp" entry): listen on `port` until the
/// task is aborted (the entry is turned off, or this isn't the boat's Wi-Fi any more, and the
/// port is closed with it). The port is opened shared, so other programs on this computer can
/// listen too.
pub async fn udp(id: String, label: String, port: u16, shared: SharedState) {
    show(
        &shared,
        &id,
        Kind::Udp,
        label,
        Some(format!("udp port {port}")),
    );
    loop {
        match bind_shared(port) {
            Ok(socket) => {
                with_status(&shared, &id, |c| {
                    c.status = Status::Silent;
                    (c.last_error, c.detail) = (None, None);
                });
                listen_udp(&socket, &shared, &id).await;
            }
            Err(e) => {
                with_status(&shared, &id, |c| {
                    c.status = Status::Retrying;
                    c.last_error = Some(if e.kind() == std::io::ErrorKind::AddrInUse {
                        format!("Another program is using network port {port} and won't share it.")
                    } else {
                        "Can't listen for network broadcasts on this computer.".to_string()
                    });
                    c.detail = Some(e.to_string());
                });
            }
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    }
}

/// A UDP socket on `port`, on every network, that other programs can share.
///
/// In the core's own tests, on this computer only: every network makes Windows ask to let each
/// new build of the test program through its firewall (the program's name changes with the
/// core's dependencies). The tests send to 127.0.0.1, so they work the same.
fn bind_shared(port: u16) -> std::io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let on: [u8; 4] = if cfg!(test) {
        [127, 0, 0, 1]
    } else {
        [0, 0, 0, 0]
    };
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_broadcast(true)?;
    socket.set_nonblocking(true)?;
    socket.bind(&std::net::SocketAddr::from((on, port)).into())?;
    UdpSocket::from_std(socket.into())
}

async fn listen_udp(socket: &UdpSocket, shared: &SharedState, id: &str) {
    let mut buf = vec![0u8; 65_536];
    loop {
        let received =
            tokio::time::timeout(Duration::from_secs(1), socket.recv_from(&mut buf)).await;
        let (n, from) = match received {
            Err(_) => {
                tick(shared, id);
                continue;
            }
            Ok(Ok(got)) => got,
            // e.g. Windows reports an earlier unreachable send here; not fatal.
            Ok(Err(_)) => continue,
        };
        if !crate::boat_net::may_hear(&lock(shared), from.ip()) {
            tick(shared, id);
            continue;
        }
        with_status(shared, id, |c| {
            c.address = Some(format!("udp from {}", from.ip()))
        });
        for line in buf.get(..n).unwrap_or_default().split(|&b| b == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if !line.is_empty() {
                handle_line(Some(line), shared, id);
            }
        }
        tick(shared, id);
    }
}

/// Listen for an NMEA 0183 broadcast until stopped ([`stop_look`]) or for `how_long`, and
/// note who sent it and what (ADR-0008 §3): part of **Find connections** (find.rs), and the
/// `network_look` command. Its data isn't used; the broadcast can be added as a connection.
/// Started by something the user did, so Windows' "may this app listen?" question follows it.
pub async fn look(shared: SharedState, how_long: Duration) {
    let run = {
        let mut s = lock(&shared);
        if crate::looking(&s) {
            return;
        }
        s.look.until = Some(Instant::now() + how_long);
        s.look.heard = None;
        s.look.data.clear();
        s.look.looked = true;
        s.look.run += 1;
        s.look.run
    };
    // The four listeners run at once; each stops when the look does.
    let [a, b, c, d] = LOOK_PORTS;
    tokio::join!(
        look_on(&shared, run, a),
        look_on(&shared, run, b),
        look_on(&shared, run, c),
        look_on(&shared, run, d),
    );
    let mut s = lock(&shared);
    if s.look.run == run {
        s.look.until = None;
    }
}

/// The ports gateways usually broadcast to: 10110 (NMEA 0183's own), 1456 and 1457 (Yacht
/// Devices' servers, the second where its manual puts NMEA 2000) and 2000 (many Wi-Fi gateways).
pub const LOOK_PORTS: [u16; 4] = [UDP_PORT, 1456, 1457, 2000];

/// One port's listening, for run `run` of the look.
async fn look_on(shared: &SharedState, run: u64, port: u16) {
    // Still this run's turn: not switched off, and no newer run started since.
    let mine = |s: &crate::Shared| s.look.run == run && crate::looking(s);
    let Ok(socket) = bind_shared(port) else {
        return;
    };
    let mut kinds: Vec<&'static str> = Vec::new();
    // A broadcast's NMEA 2000 fast packets come over several datagrams.
    let mut assembler = n2k::Assembler::default();
    let mut buf = vec![0u8; 65_536];
    loop {
        // A temporary, let go at the end of this statement: the lock isn't held while waiting
        // below.
        if !mine(&lock(shared)) {
            break;
        }
        // Waits a second at a time, so switching off is noticed soon.
        match tokio::time::timeout(Duration::from_secs(1), socket.recv_from(&mut buf)).await {
            Err(_) | Ok(Err(_)) => continue,
            Ok(Ok((_, from))) if !crate::boat_net::may_hear(&lock(shared), from.ip()) => continue,
            Ok(Ok((n, from))) => {
                let data = buf.get(..n).unwrap_or_default();
                let Some((found, n2k)) = nmea_kinds_with(data, &mut assembler) else {
                    continue;
                };
                let mut s = lock(shared);
                // From the first sender only, on one port: another device's data isn't its.
                let first = (from.ip().to_string(), port);
                if !mine(&s)
                    || s.look
                        .heard
                        .as_ref()
                        .is_some_and(|h| (&h.host, h.port) != (&first.0, first.1))
                {
                    continue;
                }
                kinds.extend(found);
                kinds.sort_unstable();
                kinds.dedup();
                s.look.heard = Some(crate::Heard {
                    host: first.0,
                    port,
                    nmea2000: n2k,
                });
                s.look.data = in_order(kinds.iter().copied());
            }
        }
    }
}

/// Switch the add form's listening off; what it heard stays, for the address box.
pub fn stop_look(shared: &SharedState) {
    lock(shared).look.until = None;
}

/// The kinds of data in `data`'s lines, if any line is NMEA 0183 (a sentence we read, or one
/// we don't but well formed) or NMEA 2000 from a gateway; `None` if none is. With it, whether
/// it was NMEA 2000.
pub fn nmea_kinds(data: &[u8]) -> Option<(Vec<&'static str>, bool)> {
    nmea_kinds_with(data, &mut n2k::Assembler::default())
}

/// [`nmea_kinds`], with fast packets begun in data before.
fn nmea_kinds_with(
    data: &[u8],
    assembler: &mut n2k::Assembler,
) -> Option<(Vec<&'static str>, bool)> {
    let mut any = false;
    let mut kinds = Vec::new();
    let lines: Vec<&str> = data
        .split(|&b| b == b'\n')
        .filter_map(|l| std::str::from_utf8(l).ok())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    for line in &lines {
        let parsed = nmea0183::parse(line);
        if matches!(parsed, Ok(_) | Err(nmea0183::Error::Unsupported(_))) {
            any = true;
            kinds.extend(line_kinds(&parsed));
        }
    }
    if any {
        return Some((kinds, false));
    }
    n2k_kinds(&lines, assembler).map(|k| (k, true))
}

/// Why a network connection failed, in plain words (NFR-USE-005: no "os error 10061"), with
/// a hint of what to check. The system's message goes in `detail`.
pub fn plain_error(e: &std::io::Error, host: &str, port: u16) -> String {
    use std::io::ErrorKind as K;
    let message = e.to_string().to_lowercase();
    match e.kind() {
        K::ConnectionRefused => format!(
            "Nothing is answering at {host} on port {port}. Is the device on, and is the port right?"
        ),
        K::TimedOut => format!("No answer from {host}. Is it on this network?"),
        K::HostUnreachable | K::NetworkUnreachable | K::NetworkDown => {
            format!("Can't reach {host} from this network.")
        }
        K::ConnectionReset | K::ConnectionAborted | K::UnexpectedEof | K::BrokenPipe => {
            format!("{host} closed the connection.")
        }
        // Name lookups fail with a variety of kinds and messages, depending on the system.
        _ if [
            "lookup",
            "host is known",
            "name or service",
            "nodename",
            "no such host",
        ]
        .iter()
        .any(|m| message.contains(m)) =>
        {
            format!("Can't find a device called \"{host}\". Check the address.")
        }
        _ => format!("Can't connect to {host} on port {port}."),
    }
}

/// Read until the connection ends; returns why it ended.
async fn read_lines(
    mut stream: impl AsyncRead + Unpin,
    shared: &SharedState,
    id: &str,
) -> std::io::Error {
    with_status(shared, id, |c| c.status = Status::Silent);
    let mut chunk = [0u8; 4096];
    let mut lines = Lines::default();
    loop {
        // Wake up at least every second so "silent" shows even when nothing arrives.
        let n = match tokio::time::timeout(Duration::from_secs(1), stream.read(&mut chunk)).await {
            Err(_) => {
                tick(shared, id);
                continue;
            }
            Ok(Ok(0)) => {
                return std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "closed by the other end",
                );
            }
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return e,
        };
        lines.feed(chunk.get(..n).unwrap_or_default(), |line| {
            handle_line(line, shared, id)
        });
        tick(shared, id);
    }
}

/// Splits a byte stream into lines, dropping over-long ones (counted as bad).
#[derive(Default)]
pub struct Lines {
    line: Vec<u8>,
    overflow: bool,
    /// Drop everything up to the first line end: a serial port opened while a device is
    /// talking starts in the middle of a sentence, which isn't a damaged one.
    skip_partial: bool,
}

impl Lines {
    /// For a stream joined part-way through (a serial port): the first, partial line is
    /// skipped instead of being counted as damaged.
    pub fn mid_stream() -> Self {
        Lines {
            skip_partial: true,
            ..Lines::default()
        }
    }

    /// Feed received bytes; `on_line` gets each complete line, or `None` for one that was
    /// too long.
    pub fn feed(&mut self, bytes: &[u8], mut on_line: impl FnMut(Option<&[u8]>)) {
        for &byte in bytes {
            match byte {
                b'\n' if self.skip_partial => {
                    self.skip_partial = false;
                    self.line.clear();
                    self.overflow = false;
                }
                b'\n' => {
                    if self.overflow {
                        on_line(None);
                    } else if !self.line.is_empty() {
                        on_line(Some(&self.line));
                    }
                    self.line.clear();
                    self.overflow = false;
                }
                b'\r' => {}
                _ if self.line.len() >= MAX_LINE => self.overflow = true,
                _ => self.line.push(byte),
            }
        }
    }
}

/// A sentence from the device's own GPS, as Android gives it (`OnNmeaMessageListener`): read as
/// any connection's, from the "device_gps" place in the list (FR-GPS-001).
pub fn device_nmea(shared: &SharedState, line: &str) {
    let id = links::DEVICE_GPS;
    // Turned off on the connections page: what it still sends is ignored (the app stops
    // listening too).
    if !links::device_gps_on(&lock(shared)) {
        return;
    }
    if !lock(shared).connections.contains_key(id) {
        show(
            shared,
            id,
            Kind::DeviceGps,
            "This device's GPS".to_string(),
            None,
        );
    }
    let line = line.trim_end_matches(['\r', '\n']);
    // Android also hands over the GPS chip's own lines, which aren't sentences: a signal
    // reading ("$RD_RSSI, 971, 1118, 1706" each second on some tablets), its firmware version
    // ("GNSS_18B_W20.03."). Skipped, not counted as damaged: nothing between the chip and the
    // app can damage a sentence.
    if line.is_empty() || !sentence_shaped(line) {
        return;
    }
    // The chip's own (proprietary, "$P...") sentences aren't read, and some aren't sentences
    // as NMEA has them: a Broadcom chip in some phones sends "$PGLOR,..,STA,...*00" twice a
    // second, always with that checksum. Skipped, not damaged.
    if line.starts_with("$P") {
        return;
    }
    handle_line(Some(line.as_bytes()), shared, id);
}

/// Whether a line looks like an NMEA sentence: `$` or `!`, then a name of capital letters and
/// digits up to the first comma (or the checksum).
fn sentence_shaped(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('$').or_else(|| line.strip_prefix('!')) else {
        return false;
    };
    let name = rest.split([',', '*']).next().unwrap_or("");
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// One line from connection `id`: into the vessel state if it's valid NMEA.
pub fn handle_line(line: Option<&[u8]>, shared: &SharedState, id: &str) {
    let now = Instant::now();
    let Some(line) = line else {
        with_status(shared, id, |c| c.bad_sentences += 1);
        return;
    };
    // gpsd's own messages are JSON: not ours to count.
    if line.first() == Some(&b'{') {
        return;
    }
    if n2k::ydraw::looks_like(line) {
        handle_n2k_line(line, shared, id, now);
        return;
    }
    let parsed = std::str::from_utf8(line).ok().map(nmea0183::parse);
    let mut s = lock(shared);
    let crate::Shared {
        vessel,
        connections,
        ..
    } = &mut *s;
    let Some(c) = connections.get_mut(id) else {
        return;
    };
    if let Some(parsed) = &parsed {
        let mut new = false;
        for kind in line_kinds(parsed) {
            new |= c.kinds_seen.insert(kind, now).is_none();
        }
        if new {
            c.data = in_order(c.kinds_seen.keys().copied());
        }
    }
    match parsed {
        Some(Ok(sentence)) => {
            // As Signal K data, the way every input reaches the store (ADR-0008); `$source`
            // is the connection's id and the talker, e.g. "c1.GP".
            if let Some(delta) = vessel::from0183::delta(&sentence, c.source, id, unix_ms()) {
                vessel.apply(&delta, now);
            }
            // AIS (FR-DAT-010): whole messages, once their sentences are together. A
            // message whose first sentence came before we joined is just skipped.
            let ais = match &sentence.message {
                nmea0183::Message::Vdm(vdm) => c.ais.add(vdm, false),
                nmea0183::Message::Vdo(vdm) => c.ais.add(vdm, true),
                _ => Ok(None),
            };
            match ais {
                Ok(Some(m)) => {
                    let own = matches!(sentence.message, nmea0183::Message::Vdo(_));
                    if let Some(delta) = vessel::from_ais::delta(&m, own, c.source, id, unix_ms()) {
                        vessel.apply(&delta, now);
                    }
                }
                Ok(None) => {}
                Err(_) => c.bad_sentences += 1,
            }
            if let nmea0183::Message::Gga(gga) = &sentence.message {
                let has_fix = gga.quality != nmea0183::FixQuality::Invalid;
                c.signal = Some(Signal {
                    level: vessel::signal_level(has_fix, gga.satellites, gga.hdop),
                    satellites: gga.satellites,
                    hdop: gga.hdop,
                });
                c.signal_at = Some(now);
            }
            c.sentences += 1;
            c.rate_count += 1;
            c.status = Status::Receiving;
            c.last_data = Some(now);
        }
        // Unsupported sentence types are fine (most sources send more than we use);
        // only malformed ones count as bad. Data is arriving (depth, AIS, ...): receiving.
        Some(Err(nmea0183::Error::Unsupported(_))) => {
            c.rate_count += 1;
            c.status = Status::Receiving;
            c.last_data = Some(now);
        }
        Some(Err(e)) => {
            c.bad_sentences += 1;
            c.last_bad = Some(bad_words(line, &format!("{e:?}")));
        }
        None => {
            c.bad_sentences += 1;
            c.last_bad = Some(bad_words(line, "not text"));
        }
    }
}

/// How much of a damaged line is kept.
const BAD_KEPT: usize = 200;

/// A damaged line as kept (`last_bad`): its start, then why.
fn bad_words(line: &[u8], why: &str) -> String {
    let text = String::from_utf8_lossy(line);
    let start: String = text.chars().take(BAD_KEPT).collect();
    format!("{start} ({why})")
}

/// One NMEA 2000 frame from a gateway (FR-DAT-002): into the vessel state when it finishes a
/// PGN we read.
fn handle_n2k_line(line: &[u8], shared: &SharedState, id: &str, now: Instant) {
    let parsed = std::str::from_utf8(line).ok().map(n2k::ydraw::parse);
    let mut s = lock(shared);
    // Added as an NMEA 0183 gateway, but it sends NMEA 2000: said as it is (once).
    let relabel = s
        .connections
        .get(id)
        .is_some_and(|c| !c.nmea2000)
        .then(|| links::n2k_label(&s, id))
        .flatten();
    let crate::Shared {
        vessel,
        connections,
        ..
    } = &mut *s;
    let Some(c) = connections.get_mut(id) else {
        return;
    };
    let Some(Ok(raw)) = parsed else {
        c.bad_sentences += 1;
        return;
    };
    c.nmea2000 = true;
    if let Some(label) = relabel {
        c.label = label;
    }
    // A frame is data arriving, whether or not it's one we read (most buses carry more).
    c.rate_count += 1;
    c.status = Status::Receiving;
    c.last_data = Some(now);
    let Some(packet) = c.n2k.add(&raw.frame) else {
        return;
    };
    c.sentences += 1;
    let Some(message) = n2k::decode(packet.id.pgn, &packet.data) else {
        return;
    };
    if let n2k::Message::Gnss {
        position,
        method,
        satellites,
        hdop,
        ..
    } = &message
    {
        let has_fix = position.is_some() && method.is_some_and(|m| m != n2k::GnssMethod::NoFix);
        c.signal = Some(Signal {
            level: vessel::signal_level(has_fix, *satellites, *hdop),
            satellites: *satellites,
            hdop: *hdop,
        });
        c.signal_at = Some(now);
    }
    // `$source` is the connection's id and the sender's address on the bus, e.g. "c1.35".
    let Some(delta) = vessel::from_n2k::delta(&message, c.source, id, packet.id.source, unix_ms())
    else {
        return;
    };
    let mut new = false;
    for kind in delta_kinds(&delta) {
        new |= c.kinds_seen.insert(kind, now).is_none();
    }
    if new {
        c.data = in_order(c.kinds_seen.keys().copied());
    }
    vessel.apply(&delta, now);
}

/// Once a second or so: "silent" after a while without data, and the message rate.
pub fn tick(shared: &SharedState, id: &str) {
    with_status(shared, id, |c| {
        let ais_only = !c.kinds_seen.is_empty() && c.kinds_seen.keys().all(|k| *k == "AIS");
        let silent_after = if ais_only {
            AIS_SILENT_AFTER
        } else {
            SILENT_AFTER
        };
        if c.last_data.is_none_or(|t| t.elapsed() > silent_after) && c.status == Status::Receiving {
            c.status = Status::Silent;
        }
        if c.signal_at.is_some_and(|t| t.elapsed() > SIGNAL_STALE)
            && let Some(signal) = c.signal.as_mut()
        {
            signal.level = "none";
        }
        // Kinds it has stopped sending drop off the list.
        let before = c.kinds_seen.len();
        c.kinds_seen
            .retain(|kind, at| at.elapsed() <= if *kind == "AIS" { AIS_FOR } else { KIND_FOR });
        if c.kinds_seen.len() != before {
            c.data = in_order(c.kinds_seen.keys().copied());
        }
        let since = *c.rate_since.get_or_insert_with(Instant::now);
        let elapsed = since.elapsed().as_secs_f64();
        if elapsed >= 2.0 {
            #[allow(clippy::cast_precision_loss)]
            let count = c.rate_count as f64;
            c.rate = count / elapsed;
            c.rate_count = 0;
            c.rate_since = Some(Instant::now());
        }
    });
}

/// A port on this computer that refuses connections for as long as the socket is kept: bound, but
/// never listening. One only found free and let go can be another test's a moment later.
#[cfg(test)]
pub(crate) fn refusing_port() -> (socket2::Socket, u16) {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)).unwrap();
    let any = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
    socket.bind(&any.into()).unwrap();
    let port = socket.local_addr().unwrap().as_socket().unwrap().port();
    (socket, port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpsd_says_which_devices_it_reads() {
        let shared = SharedState::default();
        let devices = br#"{"class":"DEVICES","devices":[{"class":"DEVICE","path":"/dev/ttyACM0","driver":"u-blox","activated":"2026-12-04T17:58:00.000Z"}]}"#;
        gpsd_devices(devices, &shared);
        assert!(
            lock(&shared)
                .gpsd
                .devices
                .contains(&device_path("/dev/ttyACM0"))
        );
        // One more comes; then the first goes (gpsd: "activated" 0).
        gpsd_devices(
            br#"{"class":"DEVICE","path":"/dev/ttyUSB0","activated":"2026-12-04T18:00:00.000Z"}"#,
            &shared,
        );
        gpsd_devices(
            br#"{"class":"DEVICE","path":"/dev/ttyACM0","activated":0}"#,
            &shared,
        );
        let s = lock(&shared);
        assert!(!s.gpsd.devices.contains(&device_path("/dev/ttyACM0")));
        assert!(s.gpsd.devices.contains(&device_path("/dev/ttyUSB0")));
        drop(s);
        // Anything else, or not JSON at all, changes nothing.
        gpsd_devices(br#"{"class":"TPV","mode":3}"#, &shared);
        gpsd_devices(b"{not json", &shared);
        assert_eq!(lock(&shared).gpsd.devices.len(), 1);
    }

    #[tokio::test]
    async fn a_gateway_that_only_broadcasts_is_heard() {
        // The gateway's own socket first, so it can't be given the port it sends to.
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        // A port nothing takes connections on, and that's free for its broadcast too: a port can
        // be free for the one and taken, or reserved by Windows, for the other.
        let (_refusing, port) = std::iter::repeat_with(refusing_port)
            .take(50)
            .find(|(_, port)| bind_shared(*port).is_ok())
            .expect("a port that's free for both");
        let shared = SharedState::default();
        tokio::spawn(tcp(
            "c1".into(),
            Kind::Network,
            "NMEA 2000 gateway".into(),
            "127.0.0.1".into(),
            port,
            std::sync::Arc::clone(&shared),
        ));
        // The gateway broadcasts a position on that port instead.
        for _ in 0..40 {
            let line = b"17:33:21.107 R 09F80123 80 C3 5F 1C 40 B4 0B B7\r\n";
            let _ = socket.send_to(line, ("127.0.0.1", port)).await;
            tokio::time::sleep(Duration::from_millis(250)).await;
            if lock(&shared)
                .vessel
                .snapshot(Instant::now())
                .position
                .is_some()
            {
                break;
            }
        }
        let s = lock(&shared);
        let c = &s.connections["c1"];
        assert!(
            s.vessel.snapshot(Instant::now()).position.is_some(),
            "no position on port {port}: {:?}, {:?}, {:?}",
            c.status,
            c.last_error,
            c.detail
        );
        assert_eq!(c.status, Status::Receiving);
        assert_eq!(c.last_error, None);
    }

    #[test]
    fn nmea_2000_on_a_connection() {
        let shared = SharedState::default();
        // Added as an NMEA 0183 gateway, with no name of the user's.
        lock(&shared).settings.view.values.insert(
            settings::keys::CONNECTIONS_LIST,
            serde_json::json!([
                {"type": "nmea0183_tcp", "id": "c1", "host": "192.168.4.1", "port": 1457, "on": true}
            ]),
        );
        show(
            &shared,
            "c1",
            Kind::Network,
            "NMEA 0183 gateway".into(),
            None,
        );
        // A position (129025, one frame) and a class A AIS report (129038, a fast packet).
        let report = n2k::encode(&n2k::Message::Ais(ais::Message {
            repeat: 0,
            mmsi: 366_123_456,
            body: ais::Body::ClassA {
                kind: ais::ClassAKind::Scheduled,
                report: ais::Position {
                    position: Some(nmea0183::LatLon {
                        lat: 47.61,
                        lon: -122.41,
                    }),
                    ..ais::Position::default()
                },
            },
        }))
        .unwrap();
        let id = |pgn| n2k::CanId {
            priority: 4,
            pgn,
            source: 43,
            destination: 255,
        };
        let mut lines = vec!["17:33:21.107 R 09F80123 80 C3 5F 1C 40 B4 0B B7".to_string()];
        lines.extend(
            n2k::frames(id(report.0), &report.1, 0)
                .iter()
                .map(|f| n2k::ydraw::encode(0, n2k::ydraw::Direction::Received, f)),
        );
        // A damaged line.
        lines.push("17:33:21.107 R 09F80123 zz".to_string());
        for line in &lines {
            handle_line(Some(line.as_bytes()), &shared, "c1");
        }
        let s = lock(&shared);
        let c = &s.connections["c1"];
        assert!(c.nmea2000);
        assert_eq!(c.label, "NMEA 2000 gateway");
        assert_eq!(c.data, ["position", "AIS"]);
        assert_eq!((c.sentences, c.bad_sentences), (2, 1));
        assert!(s.vessel.snapshot(Instant::now()).position.is_some());
        assert_eq!(s.vessel.ships(Instant::now()).len(), 1);
    }

    #[test]
    fn the_device_gps_turned_off_is_ignored() {
        let shared = SharedState::default();
        lock(&shared)
            .settings
            .view
            .values
            .insert("connections.device_gps", serde_json::json!(false));
        device_nmea(
            &shared,
            "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A",
        );
        let s = lock(&shared);
        assert!(!s.connections.contains_key(links::DEVICE_GPS));
        assert!(s.vessel.snapshot(Instant::now()).position.is_none());
    }

    #[test]
    fn the_device_gps_sentences_give_the_position() {
        let shared = SharedState::default();
        // As Android hands them over, with their line ends.
        device_nmea(
            &shared,
            "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A\r\n",
        );
        device_nmea(&shared, "\r\n");
        // The chip's own lines, not sentences: skipped, not damaged.
        device_nmea(&shared, "$RD_RSSI, 971, 1118, 1706");
        device_nmea(&shared, "GNSS_18B_W20.03. W20.03.");
        // Nor are its own sentences, whatever their checksum (as a phone's chip sends them).
        device_nmea(
            &shared,
            "$PGLOR,12,STA,202643.00,-0.053,0.000,-886,2,22,0,P,F,L,0,C,2,S,00100002,82,5,R,000833F4,TPEF,41,399162,LC,,,DR,25,*00",
        );
        // A sentence whose checksum is wrong is still damaged.
        device_nmea(
            &shared,
            "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6B",
        );
        let s = lock(&shared);
        let c = &s.connections[links::DEVICE_GPS];
        assert_eq!(c.label, "This device's GPS");
        assert_eq!((c.sentences, c.bad_sentences), (1, 1));
        assert!(
            c.last_bad
                .as_deref()
                .is_some_and(|b| b.contains("ChecksumMismatch"))
        );
        let p = s
            .vessel
            .snapshot(Instant::now())
            .position
            .expect("a position");
        assert!((p.value.lat - 48.1173).abs() < 1e-4);
    }

    #[test]
    fn ais_on_a_connection_becomes_ships() {
        let shared = SharedState::default();
        show(&shared, "c1", Kind::Network, "AIS".into(), None);
        for line in [
            "!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C",
            // The second half of a message whose first we never heard: skipped, not bad.
            "!AIVDM,2,2,1,A,88888888880,2",
            "!AIVDM,2,1,1,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0",
            "!AIVDM,2,2,1,A,88888888880,2",
        ] {
            handle_line(Some(line.as_bytes()), &shared, "c1");
        }
        let s = lock(&shared);
        // Only the first ship has a position; the second sent its name only.
        let ships = s.vessel.ships(Instant::now());
        assert_eq!(ships.len(), 1);
        assert_eq!(ships[0].mmsi, 477553000);
        assert!(ships[0].still);
        let c = &s.connections["c1"];
        assert_eq!(c.bad_sentences, 0);
        assert_eq!(c.data, ["AIS"]);
    }

    #[test]
    fn errors_in_plain_words() {
        use std::io::{Error, ErrorKind};
        let plain =
            |kind: ErrorKind, msg: &str| plain_error(&Error::new(kind, msg), "192.168.4.1", 10110);
        assert_eq!(
            plain(ErrorKind::ConnectionRefused, "os error 10061"),
            "Nothing is answering at 192.168.4.1 on port 10110. Is the device on, and is the port right?"
        );
        assert_eq!(
            plain(ErrorKind::TimedOut, "no answer"),
            "No answer from 192.168.4.1. Is it on this network?"
        );
        assert_eq!(
            plain(ErrorKind::UnexpectedEof, "closed"),
            "192.168.4.1 closed the connection."
        );
        // Windows and Linux word a failed name lookup differently.
        for msg in [
            "No such host is known. (os error 11001)",
            "failed to lookup address information",
        ] {
            assert!(
                plain(ErrorKind::Other, msg).starts_with("Can't find a device called"),
                "{msg}"
            );
        }
        assert!(!plain(ErrorKind::Other, "something odd").contains("os error"));
    }

    #[test]
    fn the_udp_port_can_be_shared() {
        // Another program (OpenCPN, say) listening on the same port must not stop us, nor we
        // it. Needs a runtime for tokio's socket.
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            // A port the system says is free (a fixed range can hit ports Windows reserves,
            // e.g. for Hyper-V and WSL).
            let port = std::net::UdpSocket::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let a = bind_shared(port).expect("first");
            let b = bind_shared(port).expect("second, sharing the port");
            drop((a, b));
        });
    }

    #[test]
    fn lines_split_and_overlong_ones_are_dropped() {
        let mut lines = Lines::default();
        let mut got = Vec::new();
        let long = vec![b'x'; MAX_LINE + 10];
        lines.feed(b"$A*00\r\n$B", |l| got.push(l.map(<[u8]>::to_vec)));
        lines.feed(b"*01\n", |l| got.push(l.map(<[u8]>::to_vec)));
        lines.feed(&long, |l| got.push(l.map(<[u8]>::to_vec)));
        lines.feed(b"\n\n$C*02\n", |l| got.push(l.map(<[u8]>::to_vec)));
        assert_eq!(
            got,
            vec![
                Some(b"$A*00".to_vec()),
                Some(b"$B*01".to_vec()),
                None,
                Some(b"$C*02".to_vec())
            ]
        );
        // Joined mid-sentence: the fragment before the first line end isn't a line.
        let mut lines = Lines::mid_stream();
        let mut got = Vec::new();
        lines.feed(b"0,A*1F\r\n$D*03\n", |l| got.push(l.map(<[u8]>::to_vec)));
        assert_eq!(got, vec![Some(b"$D*03".to_vec())]);
    }

    #[test]
    fn broadcasts_are_checked_before_counting_as_heard() {
        assert_eq!(
            nmea_kinds(b"junk\r\n$GPHDT,271.5,T\r\n"),
            Some((vec!["heading"], false))
        );
        // NMEA 2000 from a gateway: a wind (130306).
        assert_eq!(
            nmea_kinds(b"10:00:00.000 R 09FD0223 00 B8 01 00 10 FA FF FF\r\n"),
            Some((vec!["wind"], true))
        );
        assert_eq!(nmea_kinds(b"hello\nworld\n"), None);
        assert_eq!(nmea_kinds(b"\xff\xfe"), None);
    }

    #[test]
    fn what_each_sentence_carries() {
        let kinds = |line: &str| line_kinds(&nmea0183::parse(line));
        assert_eq!(
            kinds("$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A"),
            ["position", "course", "speed"]
        );
        // A GPS without a fix says nothing it has.
        assert!(kinds("$GPRMC,,V,,,,,,,,,,N*53").is_empty());
        assert_eq!(kinds("$SDDBT,7.8,f,2.4,M,1.3,F"), ["depth"]);
        assert_eq!(kinds("$WIMWV,214.8,R,0.1,K,A"), ["wind"]);
        assert_eq!(kinds("$YXMTW,11.5,C"), ["water temperature"]);
        assert_eq!(
            kinds("$ERXDR,C,85.00,C,ENGINE#0,V,40.00,P,FUEL#0"),
            ["engine", "tanks"]
        );
        // The GPS's satellites aren't "other data".
        assert_eq!(
            kinds("$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47"),
            ["position"]
        );
        assert_eq!(
            kinds("!AIVDM,1,1,,B,15N9wEPP01G?h>PKAMfbkwvH086q,0*35"),
            ["AIS"]
        );
        assert_eq!(kinds("$PGRME,15.0,M,45.0,M,25.0,M"), ["other data"]);
        // In the fixed order, once each.
        assert_eq!(
            in_order(["AIS", "depth", "position", "depth"].into_iter()),
            ["position", "depth", "AIS"]
        );
    }
}
