//! The outputs: a TCP server and a UDP broadcast, for NMEA 0183 (both on port 10110 by
//! default; FR-SIM-002, docs/04-simulator.md §4.3) and NMEA 2000 as a gateway sends it (1457;
//! FR-SIM-003), each with its own counters.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::broadcast;

/// Live counters for the outputs panel.
///
/// Atomics, changed from many tasks without a lock; `Relaxed` is enough for counters that
/// are only shown.
#[derive(Debug, Default)]
pub struct Stats {
    pub tcp_clients: AtomicU64,
    pub tcp_lines: AtomicU64,
    pub udp_lines: AtomicU64,
    pub udp_errors: AtomicU64,
}

/// A copy of [`Stats`] as plain numbers, for JSON.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct StatsSnapshot {
    pub tcp_clients: u64,
    pub tcp_lines: u64,
    pub udp_lines: u64,
    pub udp_errors: u64,
}

impl Stats {
    pub fn snapshot(&self) -> StatsSnapshot {
        StatsSnapshot {
            tcp_clients: self.tcp_clients.load(Ordering::Relaxed),
            tcp_lines: self.tcp_lines.load(Ordering::Relaxed),
            udp_lines: self.udp_lines.load(Ordering::Relaxed),
            udp_errors: self.udp_errors.load(Ordering::Relaxed),
        }
    }
}

/// One second's sentences, each already ending in CR LF, plus how many there are.
///
/// Shared (`Arc<str>`): every TCP client gets the same burst, never a copy.
#[derive(Debug, Clone)]
pub struct Burst {
    pub text: Arc<str>,
    pub lines: u64,
}

impl Burst {
    pub fn new(sentences: &[String]) -> Burst {
        let mut text = String::new();
        for s in sentences {
            text.push_str(s);
            text.push_str("\r\n");
        }
        Burst {
            text: text.into(),
            lines: sentences.len() as u64,
        }
    }
}

/// Accept TCP clients forever; each one gets every burst sent after it connects.
pub async fn tcp_server(
    listener: TcpListener,
    bursts: broadcast::Sender<Burst>,
    stats: Arc<Stats>,
) {
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                // `subscribe` here, not inside the task, so the client can't miss a
                // burst sent while its task is starting.
                let rx = bursts.subscribe();
                tokio::spawn(tcp_client(stream, peer, rx, Arc::clone(&stats)));
            }
            // E.g. too many open files. Keep serving the clients we have.
            Err(e) => eprintln!("TCP accept failed: {e}"),
        }
    }
}

async fn tcp_client(
    mut stream: TcpStream,
    peer: SocketAddr,
    mut rx: broadcast::Receiver<Burst>,
    stats: Arc<Stats>,
) {
    println!("NMEA TCP client connected: {peer}");
    stats.tcp_clients.fetch_add(1, Ordering::Relaxed);
    let _ = stream.set_nodelay(true);
    loop {
        match rx.recv().await {
            Ok(burst) => {
                if stream.write_all(burst.text.as_bytes()).await.is_err() {
                    break; // client went away
                }
                stats.tcp_lines.fetch_add(burst.lines, Ordering::Relaxed);
            }
            // A slow client fell behind and missed some bursts: carry on with the
            // newest, which is what a plotter wants anyway.
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
    stats.tcp_clients.fetch_sub(1, Ordering::Relaxed);
    println!("NMEA TCP client disconnected: {peer}");
}

/// Send every burst as UDP datagrams to `target` (normally the broadcast address), one
/// sentence per datagram as most NMEA-over-UDP devices do.
pub async fn udp_sender(
    socket: UdpSocket,
    target: SocketAddr,
    mut rx: broadcast::Receiver<Burst>,
    stats: Arc<Stats>,
) {
    let mut sends_to = destinations(target);
    let mut checked = std::time::Instant::now();
    loop {
        let burst = match rx.recv().await {
            Ok(b) => b,
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(broadcast::error::RecvError::Closed) => return,
        };
        // Networks come and go (Wi-Fi, WSL starting): look again now and then.
        if checked.elapsed() > std::time::Duration::from_secs(10) {
            sends_to = destinations(target);
            checked = std::time::Instant::now();
        }
        // `split_inclusive` keeps each "\r\n" with its sentence.
        for line in burst.text.split_inclusive("\r\n") {
            for to in &sends_to {
                match socket.send_to(line.as_bytes(), to).await {
                    Ok(_) => stats.udp_lines.fetch_add(1, Ordering::Relaxed),
                    Err(_) => stats.udp_errors.fetch_add(1, Ordering::Relaxed),
                };
            }
        }
    }
}

/// Where to send. A specific address as it is. For the "everyone" address 255.255.255.255,
/// each network's own broadcast address instead (e.g. 192.168.4.255): Windows sends
/// 255.255.255.255 out of one network adapter only, and with WSL running that's WSL's
/// internal one, so devices on the Wi-Fi (a phone, the Pi) heard nothing.
fn destinations(target: SocketAddr) -> Vec<SocketAddr> {
    if target.ip() != IpAddr::V4(Ipv4Addr::BROADCAST) {
        return vec![target];
    }
    let mut out: Vec<SocketAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => v4.broadcast,
            if_addrs::IfAddr::V6(_) => None,
        })
        .map(|b| SocketAddr::new(IpAddr::V4(b), target.port()))
        .collect();
    out.sort();
    out.dedup();
    if out.is_empty() {
        out.push(target);
    }
    out
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncBufReadExt, BufReader};

    use super::*;

    fn burst() -> Burst {
        Burst::new(&["$GPHDT,1.0,T*34".to_string(), "$GPHDT,2.0,T*37".to_string()])
    }

    #[tokio::test]
    async fn tcp_clients_receive_lines() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, _) = broadcast::channel(8);
        let stats = Arc::new(Stats::default());
        tokio::spawn(tcp_server(listener, tx.clone(), Arc::clone(&stats)));

        let client = TcpStream::connect(addr).await.unwrap();
        let mut lines = BufReader::new(client).lines();
        // Keep sending until the server has subscribed this client. Until then `send`
        // fails (no receivers), which is expected here. A server that never does fails the
        // test rather than hanging it.
        let first = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                let _ = tx.send(burst());
                if let Ok(Ok(Some(line))) =
                    tokio::time::timeout(std::time::Duration::from_millis(50), lines.next_line())
                        .await
                {
                    break line;
                }
            }
        })
        .await
        .expect("the server never sent to the client");
        assert_eq!(first, "$GPHDT,1.0,T*34");
        assert_eq!(lines.next_line().await.unwrap().unwrap(), "$GPHDT,2.0,T*37");
        assert_eq!(stats.snapshot().tcp_clients, 1);
    }

    #[test]
    fn broadcast_goes_to_each_networks_own_address() {
        let one: SocketAddr = "192.168.4.20:10110".parse().unwrap();
        assert_eq!(destinations(one), [one]);
        let all = destinations("255.255.255.255:10110".parse().unwrap());
        assert!(!all.is_empty());
        assert!(
            all.iter()
                .all(|a| a.port() == 10110 && !a.ip().is_loopback())
        );
        assert!(all.windows(2).all(|w| w[0] < w[1]), "sorted, no repeats");
    }

    #[tokio::test]
    async fn udp_sends_one_sentence_per_datagram() {
        let receiver = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let sender = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let (tx, rx) = broadcast::channel(8);
        let stats = Arc::new(Stats::default());
        tokio::spawn(udp_sender(
            sender,
            receiver.local_addr().unwrap(),
            rx,
            Arc::clone(&stats),
        ));
        tx.send(burst()).unwrap();
        let mut buf = [0u8; 128];
        let n = receiver.recv(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"$GPHDT,1.0,T*34\r\n");
        let n = receiver.recv(&mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"$GPHDT,2.0,T*37\r\n");
    }
}
