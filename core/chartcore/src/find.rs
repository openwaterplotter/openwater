//! Settings → Connections → **Find connections** (ADR-0008 §3): for a short while, look for
//! boat data on the boat network in every way there is, and list what answers, each with its
//! own Add:
//!
//! - Signal K servers announcing themselves (mDNS, [`crate::discover`]), and one on this
//!   computer on the usual ports (a server here announces itself on the loopback only, which
//!   mDNS doesn't hear; a Pi may run the app and its Signal K server both);
//! - an NMEA 0183 or NMEA 2000 broadcast on the usual ports ([`connection::look`]);
//! - an NMEA 0183 or NMEA 2000 gateway taking connections: the network's router address (a
//!   gateway with its own Wi-Fi hotspot is usually that, e.g. 192.168.4.1), this computer, and
//!   a broadcast's sender, on the usual ports. Found only if it sends NMEA within a few
//!   seconds, so a router's web page isn't one. A broadcast's sender that also takes a
//!   connection is offered that way only: a connection to the gateway itself, rather than
//!   listening for everyone's broadcast.
//!
//! The button is the user action Windows' "allow this app?" question follows; nothing is
//! looked for off the boat network.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::AsyncReadExt;

use crate::links::Entry;
use crate::{Shared, SharedState, boat_wifi, connection, discover, links, lock};

/// How long one look lasts ("Look again" starts another).
pub const FIND_FOR: Duration = Duration::from_secs(15);
/// The ports gateways usually take connections on: 10110 (the IANA port: multiplexers, AIS
/// transponders, Signal K servers), 2000 (many Wi-Fi gateways' default), and 1456 and 1457
/// (Yacht Devices' first two servers: NMEA 0183 by default, and where its manual puts NMEA 2000).
const GATEWAY_PORTS: [u16; 4] = [10110, 2000, 1456, 1457];
/// How long a gateway may take to answer, and then to send a sentence.
const CONNECT_WAIT: Duration = Duration::from_secs(2);
/// The ports a Signal K server usually takes on this computer: 3000 (plain, or sending on to its
/// encrypted port) and 3443 (encrypted).
const LOCAL_SIGNALK_PORTS: [u16; 2] = [3000, 3443];
const DATA_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct Find {
    until: Option<Instant>,
    run: u64,
    /// Looked at least once since the app started (to say "nothing found").
    looked: bool,
    gateways: Vec<Gateway>,
    /// Ports of a Signal K server found on this computer.
    local_signalk: Vec<u16>,
}

#[derive(Debug, Clone)]
struct Gateway {
    host: String,
    port: u16,
    data: Vec<&'static str>,
    /// It sends NMEA 2000 (FR-DAT-002), else NMEA 0183.
    nmea2000: bool,
}

/// One thing found, for the screen.
#[derive(Debug, Serialize)]
pub struct FoundView {
    /// "signalk", "broadcast", or "nmea0183" or "nmea2000" (a gateway at an address).
    kind: &'static str,
    /// A broadcast's protocol: NMEA 2000, else NMEA 0183.
    nmea2000: bool,
    /// A Signal K server's computer name ("openplotter"); "" otherwise.
    name: String,
    /// The address to connect to ("localhost" for this computer); a broadcast's sender.
    host: String,
    port: u16,
    /// What it sends, as far as the look saw ("position", "depth", "AIS"...).
    data: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct FindView {
    active: bool,
    looked: bool,
    /// Not added yet: Signal K servers first, then gateways, then a broadcast.
    found: Vec<FoundView>,
    /// This computer's name ("NAV-LAPTOP"), to say which one "this computer" is.
    computer: Option<String>,
}

fn active(s: &Shared) -> bool {
    s.find.until.is_some_and(|t| Instant::now() < t)
}

/// Start a look (a new one, if one is going on).
pub fn start(shared: &SharedState) {
    let run = {
        let mut s = lock(shared);
        if !discover::on_boat_network(&s) {
            return;
        }
        s.find.until = Some(Instant::now() + FIND_FOR);
        s.find.run += 1;
        s.find.looked = true;
        s.find.gateways.clear();
        s.find.local_signalk.clear();
        // Listening for a broadcast already (from before): it goes on as long as this look.
        if crate::looking(&s) {
            s.look.until = Some(Instant::now() + FIND_FOR);
        } else {
            tokio::spawn(connection::look(Arc::clone(shared), FIND_FOR));
        }
        s.find.run
    };
    discover::start(shared, FIND_FOR);
    tokio::spawn(gateways(Arc::clone(shared), run));
    tokio::spawn(broadcast_sender(Arc::clone(shared), run));
    tokio::spawn(local_signalk(Arc::clone(shared), run));
}

/// A Signal K server on this computer: the port it answers its discovery on, following a plain
/// port's redirect to its encrypted one.
async fn local_signalk(shared: SharedState, run: u64) {
    use crate::signalk_net::{Endpoint, call, url_port};
    let mut found: Vec<u16> = Vec::new();
    for port in LOCAL_SIGNALK_PORTS {
        let tls = port == 3443;
        let ep = Endpoint {
            host: "127.0.0.1".to_string(),
            port,
            tls,
        };
        let Ok((reply, _)) = call(&ep, None, "GET", "/signalk", None).await else {
            continue;
        };
        let at = match reply.status {
            200 if reply.json.get("endpoints").is_some() => Some(port),
            300..=399 => reply.location.as_deref().and_then(url_port).map(|(_, p)| p),
            _ => None,
        };
        if let Some(p) = at.filter(|p| !found.contains(p)) {
            found.push(p);
        }
    }
    let mut s = lock(&shared);
    if s.find.run == run && active(&s) {
        s.find.local_signalk = found;
    }
}

pub fn stop(shared: &SharedState) {
    lock(shared).find.until = None;
    discover::stop(shared);
    connection::stop_look(shared);
}

/// Try each likely gateway at once; note each that sends NMEA 0183.
async fn gateways(shared: SharedState, run: u64) {
    let added = tcp_added(&lock(&shared));
    let targets: Vec<(String, u16)> = targets(&discover::local_networks(&shared))
        .into_iter()
        .filter(|(host, port)| !is_added(&added, host, *port))
        .collect();
    let mut tries = tokio::task::JoinSet::new();
    for (host, port) in targets {
        tries.spawn(async move {
            let data = sends_nmea(&host, port).await;
            (host, port, data)
        });
    }
    while let Some(Ok((host, port, data))) = tries.join_next().await {
        let Some((data, nmea2000)) = data else {
            continue;
        };
        found(&shared, run, host, port, data, nmea2000);
    }
}

/// Note a gateway found, once.
fn found(
    shared: &SharedState,
    run: u64,
    host: String,
    port: u16,
    data: Vec<&'static str>,
    nmea2000: bool,
) {
    let mut s = lock(shared);
    if s.find.run == run
        && active(&s)
        && !s
            .find
            .gateways
            .iter()
            .any(|g| g.host == host && g.port == port)
    {
        s.find.gateways.push(Gateway {
            host,
            port,
            data,
            nmea2000,
        });
    }
}

/// A broadcast's sender may take a connection too (most gateways do): once one is heard, try
/// its address on the usual ports, as for the router.
async fn broadcast_sender(shared: SharedState, run: u64) {
    let host = loop {
        {
            let s = lock(&shared);
            if s.find.run != run || !active(&s) {
                return;
            }
            if let Some(h) = &s.look.heard {
                break h.host.clone();
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    // This computer and the router are tried already.
    let tried: Vec<String> = targets(&discover::local_networks(&shared))
        .into_iter()
        .map(|(h, _)| h)
        .collect();
    if tried.contains(&host) || boat_wifi::is_this_computer(&host) {
        return;
    }
    let added = tcp_added(&lock(&shared));
    let mut tries = tokio::task::JoinSet::new();
    for port in GATEWAY_PORTS {
        if is_added(&added, &host, port) {
            continue;
        }
        let host = host.clone();
        tries.spawn(async move {
            let data = sends_nmea(&host, port).await;
            (host, port, data)
        });
    }
    while let Some(Ok((host, port, data))) = tries.join_next().await {
        if let Some((data, nmea2000)) = data {
            found(&shared, run, host, port, data, nmea2000);
        }
    }
}

/// Where a gateway would be: this computer, and the router address (".1") of each of this
/// device's own private networks.
fn targets(locals: &[(Ipv4Addr, Ipv4Addr)]) -> Vec<(String, u16)> {
    let mut hosts = vec!["localhost".to_string()];
    for (ip, mask) in locals {
        let m = u32::from(*mask);
        // Only a home-sized network, not a /8 or a point-to-point link.
        if !ip.is_private() || !(0xffff_0000..=0xffff_fffc).contains(&m) {
            continue;
        }
        let router = Ipv4Addr::from((u32::from(*ip) & m) | 1);
        if router != *ip && !hosts.contains(&router.to_string()) {
            hosts.push(router.to_string());
        }
    }
    hosts
        .into_iter()
        .flat_map(|h| GATEWAY_PORTS.map(|p| (h.clone(), p)))
        .collect()
}

/// What `host:port` sends, if it takes a connection and sends NMEA 0183 or NMEA 2000 soon; and
/// whether it was NMEA 2000.
async fn sends_nmea(host: &str, port: u16) -> Option<(Vec<&'static str>, bool)> {
    // "localhost" tried as 127.0.0.1: Windows takes two seconds to refuse ::1 (IPv6), which
    // "localhost" tries first, and the wait would be over before IPv4 was tried.
    let host = if host == "localhost" {
        "127.0.0.1"
    } else {
        host
    };
    let mut stream = tokio::time::timeout(CONNECT_WAIT, crate::boat_net::connect(host, port))
        .await
        .ok()?
        .ok()?;
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    let until = Instant::now() + DATA_WAIT;
    let mut kinds: Option<(Vec<&'static str>, bool)> = None;
    // A second's worth after the first sentence, to see more than one kind of data.
    let mut enough: Option<Instant> = None;
    loop {
        let now = Instant::now();
        let end = enough.map_or(until, |e| e.min(until));
        if now >= end || data.len() > 64 * 1024 {
            break;
        }
        match tokio::time::timeout(end - now, stream.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => {
                data.extend_from_slice(buf.get(..n).unwrap_or_default());
                if let Some(k) = connection::nmea_kinds(&data) {
                    kinds = Some(k);
                    enough.get_or_insert(Instant::now() + Duration::from_secs(1));
                }
            }
            _ => break,
        }
    }
    kinds.map(|(k, n2k)| (connection::in_order(k.into_iter()), n2k))
}

fn tcp_added(s: &Shared) -> Vec<(String, u16)> {
    links::list(s)
        .iter()
        .filter_map(|v| match Entry::from_value(v) {
            Entry::Tcp { host, port, .. } => Some((host, port)),
            _ => None,
        })
        .collect()
}

fn is_added(added: &[(String, u16)], host: &str, port: u16) -> bool {
    added.iter().any(|(h, p)| {
        *p == port
            && (h.eq_ignore_ascii_case(host)
                || (boat_wifi::is_this_computer(h) && boat_wifi::is_this_computer(host)))
    })
}

pub fn view(s: &Shared) -> FindView {
    // Nothing looked for yet: nothing to work out (it's in every state read).
    if !s.find.looked && !active(s) {
        return FindView {
            active: false,
            looked: false,
            found: Vec::new(),
            computer: None,
        };
    }
    let mut found: Vec<FoundView> = discover::found(s)
        .into_iter()
        .map(|f| FoundView {
            kind: "signalk",
            nmea2000: false,
            name: f.name,
            host: f.host,
            port: f.port,
            data: Vec::new(),
        })
        .collect();
    // One on this computer, unless announced or added already (as localhost or 127.0.0.1).
    let signalk_added: Vec<(String, u16)> = links::list(s)
        .iter()
        .filter_map(|v| match Entry::from_value(v) {
            Entry::SignalK { host, port, .. } => Some((host.to_ascii_lowercase(), port)),
            _ => None,
        })
        .collect();
    for &port in &s.find.local_signalk {
        let here = |h: &str| h == "localhost" || h == "127.0.0.1";
        if signalk_added.iter().any(|(h, p)| here(h) && *p == port)
            || found.iter().any(|f| here(&f.host) && f.port == port)
        {
            continue;
        }
        found.push(FoundView {
            kind: "signalk",
            nmea2000: false,
            name: String::new(),
            host: "localhost".to_string(),
            port,
            data: Vec::new(),
        });
    }
    let added = tcp_added(s);
    let mut gateways: Vec<&Gateway> = s
        .find
        .gateways
        .iter()
        .filter(|g| !is_added(&added, &g.host, g.port))
        .collect();
    // In a steady order, not the order they answered.
    gateways.sort_by(|a, b| (&a.host, a.port).cmp(&(&b.host, b.port)));
    found.extend(gateways.iter().map(|g| FoundView {
        kind: if g.nmea2000 { "nmea2000" } else { "nmea0183" },
        nmea2000: g.nmea2000,
        name: String::new(),
        host: g.host.clone(),
        port: g.port,
        data: g.data.clone(),
    }));
    // A broadcast heard by this look, unless there's a connection hearing it already: one to its
    // sender on its port (which listens when no connection is taken), or an older broadcast
    // connection on the port (it hears every sender on it).
    let has_broadcast = |heard: &crate::Heard| {
        links::list(s).iter().any(|v| match Entry::from_value(v) {
            Entry::Udp { port, .. } => port == heard.port,
            Entry::Tcp { host, port, .. } => {
                port == heard.port
                    && (host.eq_ignore_ascii_case(&heard.host)
                        || (boat_wifi::is_this_computer(&host)
                            && boat_wifi::is_this_computer(&heard.host)))
            }
            _ => false,
        })
    };
    if let Some(heard) = s
        .look
        .heard
        .as_ref()
        .filter(|h| s.find.looked && !has_broadcast(h))
    {
        // From this computer: said so, as for the others.
        let host = if boat_wifi::is_this_computer(&heard.host) {
            "localhost".to_string()
        } else {
            heard.host.clone()
        };
        // Its sender takes a connection with the same data: offered that way instead, found
        // now or added before.
        let same = |h: &str| {
            h.eq_ignore_ascii_case(&host)
                || (boat_wifi::is_this_computer(h) && boat_wifi::is_this_computer(&host))
        };
        let connects = gateways
            .iter()
            .any(|g| same(&g.host) && g.nmea2000 == heard.nmea2000)
            || links::list(s).iter().any(|v| {
                matches!(Entry::from_value(v), Entry::Tcp { host: h, n2k, .. }
                    if same(&h) && n2k == heard.nmea2000)
            });
        if !connects {
            found.push(FoundView {
                kind: "broadcast",
                nmea2000: heard.nmea2000,
                name: String::new(),
                host,
                port: heard.port,
                data: s.look.data.clone(),
            });
        }
    }
    FindView {
        active: active(s),
        looked: s.find.looked,
        found,
        computer: crate::signalk::computer_name(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn gateways_are_looked_for_at_the_router_and_here() {
        let locals = [
            (ip("192.168.4.56"), ip("255.255.255.0")),
            // Not a home network: a /8, a public address, a router's own address.
            (ip("10.2.3.4"), ip("255.0.0.0")),
            (ip("8.8.8.8"), ip("255.255.255.0")),
            (ip("10.10.10.1"), ip("255.255.255.0")),
        ];
        let hosts: Vec<String> = targets(&locals)
            .into_iter()
            .filter(|(_, p)| *p == 10110)
            .map(|(h, _)| h)
            .collect();
        assert_eq!(hosts, ["localhost", "192.168.4.1"]);
        assert_eq!(targets(&[]).len(), GATEWAY_PORTS.len());
    }

    #[test]
    fn gateways_already_added_are_left_alone() {
        let added = [
            ("192.168.4.1".to_string(), 10110),
            ("127.0.0.1".to_string(), 2000),
        ];
        assert!(is_added(&added, "192.168.4.1", 10110));
        assert!(!is_added(&added, "192.168.4.1", 2000));
        assert!(is_added(&added, "localhost", 2000));
        assert!(!is_added(&added, "localhost", 10110));
    }

    #[tokio::test]
    async fn a_gateway_is_one_that_sends_nmea() {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut c, _) = listener.accept().await.unwrap();
            let _ = c
                .write_all(b"$GPGLL,4916.45,N,12311.12,W,225444,A,*1D\r\n")
                .await;
            tokio::time::sleep(Duration::from_secs(3)).await;
        });
        assert_eq!(
            sends_nmea("127.0.0.1", port).await,
            Some((vec!["position"], false))
        );
        // NMEA 2000 from a gateway, in its RAW format: a position.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut c, _) = listener.accept().await.unwrap();
            let _ = c
                .write_all(b"17:33:21.107 R 09F80123 80 C3 5F 1C 40 B4 0B B7\r\n")
                .await;
            tokio::time::sleep(Duration::from_secs(3)).await;
        });
        assert_eq!(
            sends_nmea("127.0.0.1", port).await,
            Some((vec!["position"], true))
        );
        // Something that answers with other words (a web page) isn't one.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut c, _) = listener.accept().await.unwrap();
            let _ = c.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
        });
        assert_eq!(sends_nmea("127.0.0.1", port).await, None);
    }
}
