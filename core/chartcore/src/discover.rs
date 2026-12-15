//! Finding Signal K servers on the boat network by themselves (FR-DAT-003). A server announces
//! itself over mDNS (DNS-SD, the Signal K spec's "Discovery"): the WebSocket stream as
//! `_signalk-ws._tcp` (`_signalk-wss._tcp` encrypted), with its computer's name, address and port, and a few words about it
//! (TXT: `swname`, `vname` the boat's name, ...). Looked for by **Find connections**
//! (find.rs), which lists those not added yet.
//!
//! Nothing is asked of the network until the user acts, and only on the boat network
//! (ADR-0008 §3); Windows asks whether to allow it the first time (the Store package allows
//! it at install, UDP 5353).
//!
//! The address kept is the one found (an IPv4 address on this device's own network, or
//! `localhost` for a server on this computer), not its `.local` name: not every system looks
//! those up (Android, a Pi without Avahi).

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mdns_sd::{IfKind, RecvTimeoutError, ResolvedService, ServiceDaemon, ServiceEvent};
use serde::Serialize;

use crate::links::Entry;
use crate::{Shared, SharedState, boat_net, boat_wifi, links, lock};
use settings::keys;

/// What a Signal K server's stream is announced as: plain, or encrypted (the Node server with
/// SSL on announces only the second, with its encrypted port).
const SERVICES: [&str; 2] = ["_signalk-ws._tcp.local.", "_signalk-wss._tcp.local."];

/// The add form looking for Signal K servers.
#[derive(Debug, Default)]
pub struct Look {
    /// Looking until then.
    until: Option<Instant>,
    /// Counts the times it was started, so a look left from an earlier time stops.
    run: u64,
    found: Vec<Found>,
}

/// A Signal K server found on the network.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    /// mDNS's own name for it, the same each time it's found.
    #[serde(skip)]
    fullname: String,
    /// What to call it: its computer's name ("openplotter"), else the boat's, else none ("").
    pub name: String,
    /// The address to connect to.
    pub host: String,
    pub port: u16,
    /// Every address and name it goes by, to tell one already in the list.
    #[serde(skip)]
    known_as: Vec<String>,
}

/// The servers found by the latest look that aren't in the list of connections yet.
pub fn found(s: &Shared) -> Vec<Found> {
    let added: Vec<(String, u16)> = links::list(s)
        .iter()
        .filter_map(|v| match Entry::from_value(v) {
            Entry::SignalK { host, port, .. } => Some((host.to_ascii_lowercase(), port)),
            _ => None,
        })
        .collect();
    s.signalk_look
        .found
        .iter()
        .filter(|f| !already_added(f, &added))
        .cloned()
        .collect()
}

fn active(s: &Shared) -> bool {
    s.signalk_look.until.is_some_and(|t| Instant::now() < t)
}

/// On the boat's network (or a cable, or none): the only place anything is asked of it.
pub fn on_boat_network(s: &Shared) -> bool {
    let boat = keys::text(&s.settings.view.values, keys::CONNECTIONS_BOAT_WIFI);
    s.on_wifi
        .as_ref()
        .is_some_and(|on| boat_wifi::trusted(on, boat))
}

/// Start looking (or keep looking, if it is already), until [`stop`] or for `how_long`.
pub fn start(shared: &SharedState, how_long: Duration) {
    let run = {
        let mut s = lock(shared);
        if !on_boat_network(&s) {
            return;
        }
        let already = active(&s);
        s.signalk_look.until = Some(Instant::now() + how_long);
        if already {
            return;
        }
        s.signalk_look.run += 1;
        s.signalk_look.found.clear();
        s.signalk_look.run
    };
    let shared = Arc::clone(shared);
    // mdns-sd runs its own thread and hands what it finds over a channel; waiting on it blocks,
    // so this runs on tokio's thread for blocking work.
    tokio::task::spawn_blocking(move || browse(&shared, run));
}

pub fn stop(shared: &SharedState) {
    lock(shared).signalk_look.until = None;
}

fn browse(shared: &SharedState, run: u64) {
    // Still this run's turn: not stopped, no newer run, and still on the boat network.
    let mine = |s: &Shared| s.signalk_look.run == run && active(s) && on_boat_network(s);
    let Ok(daemon) = ServiceDaemon::new() else {
        return;
    };
    // On Android, asked of the boat's network only, not over mobile data (if it can't be kept to
    // that, not at all).
    let own = boat_net::own(&lock(shared));
    if let Some(own) = own {
        let names: Vec<IfKind> = own.into_iter().map(|o| IfKind::Name(o.name)).collect();
        if names.is_empty()
            || daemon.disable_interface(IfKind::All).is_err()
            || daemon.enable_interface(names).is_err()
        {
            let _ = daemon.shutdown();
            return;
        }
    }
    let browsing: Vec<_> = SERVICES
        .iter()
        .filter_map(|kind| daemon.browse(kind).ok())
        .collect();
    let locals = local_networks(shared);
    'looking: while !browsing.is_empty() && mine(&lock(shared)) {
        for events in &browsing {
            // Half a second each, so stopping is noticed soon.
            let event = match events.recv_timeout(Duration::from_millis(500)) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break 'looking,
            };
            let mut s = lock(shared);
            let list = &mut s.signalk_look.found;
            match event {
                ServiceEvent::ServiceResolved(info) => {
                    if let Some(f) = from_announcement(&info, &locals) {
                        list.retain(|old| old.fullname != f.fullname);
                        list.push(f);
                    }
                }
                ServiceEvent::ServiceRemoved(_, fullname) => {
                    list.retain(|old| old.fullname != fullname);
                }
                _ => {}
            }
        }
    }
    for kind in SERVICES {
        let _ = daemon.stop_browse(kind);
    }
    let _ = daemon.shutdown();
}

/// This device's own IPv4 networks (address and netmask), loopback left out; on Android, only
/// the boat's, not mobile data's.
pub fn local_networks(shared: &SharedState) -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let own = boat_net::own(&lock(shared));
    if let Some(own) = own {
        return own.iter().map(|o| (o.ip, o.mask())).collect();
    }
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() => Some((v4.ip, v4.netmask)),
            _ => None,
        })
        .collect()
}

fn from_announcement(info: &ResolvedService, locals: &[(Ipv4Addr, Ipv4Addr)]) -> Option<Found> {
    let mut addresses: Vec<Ipv4Addr> = info.get_addresses_v4().into_iter().collect();
    addresses.sort();
    let host = address_to_use(&addresses, locals)?;
    let computer = computer_name(info.get_hostname());
    let name = match (computer, info.get_property_val_str("vname")) {
        (Some(c), _) => c,
        (None, Some(boat)) if !boat.trim().is_empty() => boat.trim().to_string(),
        _ => String::new(),
    };
    let mut known_as: Vec<String> = addresses.iter().map(ToString::to_string).collect();
    let hostname = info
        .get_hostname()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    known_as.push(hostname.trim_end_matches(".local").to_string());
    known_as.push(hostname);
    known_as.push(host.clone());
    Some(Found {
        fullname: info.get_fullname().to_string(),
        name,
        host,
        port: info.get_port(),
        known_as,
    })
}

/// Which of a server's addresses to connect to: `localhost` if it's this computer, else one
/// on a network this device is on, else any but a self-assigned one (169.254...).
fn address_to_use(addresses: &[Ipv4Addr], locals: &[(Ipv4Addr, Ipv4Addr)]) -> Option<String> {
    // Loopback too: an announcement heard over this computer's own loopback carries only
    // 127.0.0.1.
    if addresses
        .iter()
        .any(|a| a.is_loopback() || locals.iter().any(|(ip, _)| ip == a))
    {
        return Some("localhost".to_string());
    }
    let same_network = |a: &Ipv4Addr| {
        locals.iter().any(|(ip, mask)| {
            let m = u32::from(*mask);
            m != 0 && u32::from(*a) & m == u32::from(*ip) & m
        })
    };
    addresses
        .iter()
        .find(|a| same_network(a))
        .or_else(|| addresses.iter().find(|a| !a.is_link_local()))
        .map(ToString::to_string)
}

/// A computer's name from its mDNS host name ("openplotter.local." → "openplotter"), unless
/// it's only its address written out ("10-1-1-40.local.", as some servers announce).
fn computer_name(hostname: &str) -> Option<String> {
    let name = hostname.trim_end_matches('.').trim_end_matches(".local");
    let only_address = name.split('-').count() == 4
        && name
            .split('-')
            .all(|part| !part.is_empty() && part.parse::<u8>().is_ok());
    (!name.is_empty() && !only_address).then(|| name.chars().take(40).collect())
}

/// Already a connection: the same port at one of its addresses or names.
fn already_added(f: &Found, added: &[(String, u16)]) -> bool {
    added.iter().any(|(host, port)| {
        *port == f.port
            && (f.known_as.iter().any(|k| k.eq_ignore_ascii_case(host))
                || (f.host == "localhost" && boat_wifi::is_this_computer(host)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn the_address_on_our_own_network_is_used() {
        let locals = [
            (ip("192.168.4.56"), ip("255.255.255.0")),
            (ip("172.20.0.1"), ip("255.255.240.0")),
        ];
        // A Pi with an address on the boat's Wi-Fi and another on its own hotspot.
        let pi = [ip("10.10.10.1"), ip("192.168.4.20")];
        assert_eq!(
            address_to_use(&pi, &locals).as_deref(),
            Some("192.168.4.20")
        );
        // None on our networks: any, but not a self-assigned one.
        let other = [ip("169.254.3.4"), ip("10.10.10.1")];
        assert_eq!(
            address_to_use(&other, &locals).as_deref(),
            Some("10.10.10.1")
        );
        // A server on this computer.
        let here = [ip("172.20.0.1")];
        assert_eq!(address_to_use(&here, &locals).as_deref(), Some("localhost"));
        assert_eq!(
            address_to_use(&[ip("127.0.0.1")], &locals).as_deref(),
            Some("localhost")
        );
        assert_eq!(address_to_use(&[], &locals), None);
    }

    #[test]
    fn computers_are_named_unless_the_name_is_an_address() {
        assert_eq!(
            computer_name("openplotter.local.").as_deref(),
            Some("openplotter")
        );
        assert_eq!(computer_name("10-1-1-40.local."), None);
        assert_eq!(
            computer_name("pi-4-b-2.local.").as_deref(),
            Some("pi-4-b-2")
        );
        assert_eq!(computer_name(".local."), None);
    }

    #[test]
    fn servers_already_added_are_not_offered() {
        let f = Found {
            fullname: "openplotter._signalk-ws._tcp.local.".into(),
            name: "openplotter".into(),
            host: "192.168.4.20".into(),
            port: 3000,
            known_as: vec![
                "192.168.4.20".into(),
                "openplotter".into(),
                "openplotter.local".into(),
            ],
        };
        assert!(already_added(&f, &[("192.168.4.20".into(), 3000)]));
        assert!(already_added(&f, &[("openplotter.local".into(), 3000)]));
        assert!(!already_added(&f, &[("openplotter.local".into(), 3001)]));
        assert!(!already_added(&f, &[("192.168.4.21".into(), 3000)]));
        let here = Found {
            host: "localhost".into(),
            known_as: vec!["localhost".into()],
            ..f
        };
        assert!(already_added(&here, &[("127.0.0.1".into(), 3000)]));
    }
}
