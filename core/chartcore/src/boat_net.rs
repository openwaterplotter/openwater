//! Boat data over the boat's own network and no other (FR-DAT-013, ADR-0008 §3): on Android,
//! never over mobile data.
//!
//! An Android device can be on several networks at once, and a plain socket uses the one the
//! system prefers. On a boat's Wi-Fi without internet that's often mobile data, so a connection
//! to the boat would go out over it and not get there. Only the app can ask the system for
//! another network, so it gives the core a [`Device`], and says which networks are the boat's
//! kind (Wi-Fi or a cable) with `DeviceWifi`. Each connection, and the look-up of its name, is
//! put on the one the device picks. Without one nothing is opened: never another network
//! instead. Charts and forecasts don't come through here.
//!
//! Elsewhere the system's own choice is used.
//!
//! No `unsafe`: a socket's number (`as_raw_fd`) is only passed on; Android's own code in the
//! app binds it.

use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, PoisonError, RwLock};

use serde::Deserialize;
use tokio::net::TcpStream;

use crate::{Shared, boat_wifi};

/// What the app does for the core's sockets (Android).
pub trait Device: Send + Sync {
    /// Put a socket (its file descriptor), not connected yet, on the boat's network. False when
    /// there's none, or it can't be.
    fn bind(&self, fd: i32) -> bool;
    /// A name's addresses, asked of that network; empty when there are none.
    fn resolve(&self, host: &str) -> Vec<IpAddr>;
}

/// One of this device's own addresses on the boat's network.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Own {
    /// The network interface ("wlan0").
    pub name: String,
    pub ip: Ipv4Addr,
    /// How much of the address is the network's, in bits (24: 192.168.1.x).
    pub prefix: u8,
}

impl Own {
    pub fn mask(&self) -> Ipv4Addr {
        let bits = u32::from(self.prefix.min(32));
        Ipv4Addr::from(u32::MAX.checked_shl(32 - bits).unwrap_or(0))
    }
}

// The app's one `Device`, given once for the process (the Android shell has one core); the
// addresses, which change with the networks, are each core's (`Shared::boat_own`).
// Reads on after a panic elsewhere (`into_inner` on a poisoned lock).
static DEVICE: RwLock<Option<Arc<dyn Device>>> = RwLock::new(None);

/// The app's, given before any connection is opened.
pub fn set_device(device: Arc<dyn Device>) {
    *DEVICE.write().unwrap_or_else(PoisonError::into_inner) = Some(device);
}

/// On Android: this device's addresses on the boat's network, as `DeviceWifi` last said (empty:
/// on none), so mobile data's addresses are never among them. `None` elsewhere: the system's own
/// are used.
pub(crate) fn own(s: &Shared) -> Option<Vec<Own>> {
    cfg!(target_os = "android").then(|| s.boat_own.clone())
}

/// Whether a broadcast from `ip` may be listened to. On Android, only from this device or the
/// boat's network: a listening socket hears them all.
pub(crate) fn may_hear(s: &Shared, ip: IpAddr) -> bool {
    !cfg!(target_os = "android") || within(ip, &s.boat_own)
}

fn within(ip: IpAddr, own: &[Own]) -> bool {
    let IpAddr::V4(v4) = ip else { return false };
    v4.is_loopback()
        || own.iter().any(|o| {
            let mask = u32::from(o.mask());
            mask != 0 && u32::from(v4) & mask == u32::from(o.ip) & mask
        })
}

/// Connect to a boat device.
pub async fn connect(host: &str, port: u16) -> io::Result<TcpStream> {
    #[cfg(target_os = "android")]
    if !boat_wifi::is_this_computer(host) {
        return by_device(device(), host, port).await.map(keep_alive);
    }
    TcpStream::connect((host, port)).await.map(keep_alive)
}

/// TCP keepalive at [`ALIVE_AFTER`] quiet, then every [`ALIVE_EVERY`]: a connection whose other
/// end has gone without a word (the device switched off, out of Wi-Fi range, or an Android app
/// cut off from the network in the background) then fails within about half a minute, and is
/// opened again. Without it a read waits forever and the connection shows "connected, no data"
/// (NMEA over TCP has no message to ask with, so this does it for every kind).
fn keep_alive(stream: TcpStream) -> TcpStream {
    let alive = socket2::TcpKeepalive::new()
        .with_time(ALIVE_AFTER)
        .with_interval(ALIVE_EVERY);
    // (Where it can't be set the connection still works; it only isn't watched.)
    let _ = socket2::SockRef::from(&stream).set_tcp_keepalive(&alive);
    stream
}

/// Quiet this long before the first keepalive probe.
const ALIVE_AFTER: std::time::Duration = std::time::Duration::from_secs(15);
/// Between probes; the system gives up after several unanswered (Linux and Android: 9, Windows: 10).
const ALIVE_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// A boat device's addresses.
pub async fn resolve(host: &str, port: u16) -> Vec<IpAddr> {
    if cfg!(target_os = "android") && !boat_wifi::is_this_computer(host) {
        return match device() {
            Some(d) => addresses(d, host).await,
            None => Vec::new(),
        };
    }
    match tokio::net::lookup_host((host, port)).await {
        Ok(found) => found.map(|a| a.ip()).collect(),
        Err(_) => Vec::new(),
    }
}

fn device() -> Option<Arc<dyn Device>> {
    DEVICE
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

async fn addresses(device: Arc<dyn Device>, host: &str) -> Vec<IpAddr> {
    if let Ok(ip) = host.parse() {
        return vec![ip];
    }
    // Asking can take seconds, so it's off the core's thread.
    let host = host.to_string();
    tokio::task::spawn_blocking(move || device.resolve(&host))
        .await
        .unwrap_or_default()
}

/// Connect through `device`'s network. Used on Android, and tested on any Unix.
#[cfg(unix)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
async fn by_device(
    device: Option<Arc<dyn Device>>,
    host: &str,
    port: u16,
) -> io::Result<TcpStream> {
    use std::os::fd::AsRawFd;
    use tokio::net::TcpSocket;

    let none = || io::Error::new(io::ErrorKind::NetworkUnreachable, "not on a boat network");
    let device = device.ok_or_else(none)?;
    let mut error = io::Error::new(io::ErrorKind::NotFound, "no such host");
    for ip in addresses(Arc::clone(&device), host).await {
        let socket = if ip.is_ipv4() {
            TcpSocket::new_v4()?
        } else {
            TcpSocket::new_v6()?
        };
        // Not on it: closed, never connected some other way.
        if !device.bind(socket.as_raw_fd()) {
            return Err(none());
        }
        match socket.connect((ip, port).into()).await {
            Ok(stream) => return Ok(stream),
            Err(e) => error = e,
        }
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wlan() -> Vec<Own> {
        vec![Own {
            name: "wlan0".to_string(),
            ip: Ipv4Addr::new(10, 10, 10, 23),
            prefix: 24,
        }]
    }

    #[test]
    fn hears_only_this_device_and_the_boats_network() {
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert!(within(ip("10.10.10.1"), &wlan()));
        assert!(within(ip("127.0.0.1"), &wlan()));
        // A carrier's addresses are often private ones too.
        assert!(!within(ip("10.44.3.9"), &wlan()));
        assert!(!within(ip("fe80::1"), &wlan()));
        assert!(!within(ip("10.10.10.1"), &[]), "on none");
        // A network of every address (a bad prefix) is none.
        let all = [Own {
            prefix: 0,
            ..wlan().remove(0)
        }];
        assert!(!within(ip("8.8.8.8"), &all));
    }

    #[tokio::test]
    async fn boat_connections_are_watched_for_a_silent_end() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let stream = connect("127.0.0.1", port).await.unwrap();
        assert!(socket2::SockRef::from(&stream).keepalive().unwrap());
    }

    #[test]
    fn masks() {
        let mask = |prefix| {
            Own {
                prefix,
                ..wlan().remove(0)
            }
            .mask()
        };
        assert_eq!(mask(24), Ipv4Addr::new(255, 255, 255, 0));
        assert_eq!(mask(22), Ipv4Addr::new(255, 255, 252, 0));
        assert_eq!(mask(32), Ipv4Addr::BROADCAST);
        assert_eq!(mask(0), Ipv4Addr::UNSPECIFIED);
        assert_eq!(mask(200), Ipv4Addr::BROADCAST);
    }

    #[cfg(unix)]
    mod through_a_device {
        use super::*;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        /// Says whether a socket can be bound, and counts them.
        struct Fake {
            binds: bool,
            bound: AtomicUsize,
        }

        impl Device for Fake {
            fn bind(&self, fd: i32) -> bool {
                assert!(fd >= 0);
                self.bound.fetch_add(1, Ordering::SeqCst);
                self.binds
            }
            fn resolve(&self, host: &str) -> Vec<IpAddr> {
                if host == "boat.local" {
                    vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]
                } else {
                    Vec::new()
                }
            }
        }

        fn fake(binds: bool) -> Arc<Fake> {
            Arc::new(Fake {
                binds,
                bound: AtomicUsize::new(0),
            })
        }

        #[tokio::test]
        async fn each_connection_is_bound_first() {
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = server.local_addr().unwrap().port();
            let d = fake(true);
            for host in ["127.0.0.1", "boat.local"] {
                by_device(Some(d.clone()), host, port).await.unwrap();
            }
            assert_eq!(d.bound.load(Ordering::SeqCst), 2);
            let e = by_device(Some(d), "nowhere.local", port).await.unwrap_err();
            assert_eq!(e.kind(), io::ErrorKind::NotFound);
        }

        #[tokio::test]
        async fn never_another_network_instead() {
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = server.local_addr().unwrap().port();
            // Can't be bound, and no device at all: refused, though the server would answer.
            for device in [Some(fake(false) as Arc<dyn Device>), None] {
                let e = by_device(device, "127.0.0.1", port).await.unwrap_err();
                assert_eq!(e.kind(), io::ErrorKind::NetworkUnreachable);
            }
            let heard = tokio::time::timeout(Duration::from_millis(200), server.accept()).await;
            assert!(heard.is_err(), "nothing connected");
        }
    }
}
