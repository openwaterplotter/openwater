//! chartsim: a boat simulator for testing ChartPlotter, or any other plotter, without
//! a boat (docs/04-simulator.md). Spike S5: a map to place and steer the boat, and NMEA
//! 0183 out over TCP and UDP. FR-SIM-009: recordings played back on their own ports, so
//! one chartsim can stand in for several sources at once (ADR-0008). FR-SIM-006: other
//! ships, sent as AIS, and scenarios that set a scene up again. FR-SIM-004: a Signal K
//! server with the boat's other instruments (wind, depth, engine, tanks, batteries...).
//!
//! Its options: `chartsim --help` (USAGE below).

mod instruments;
mod n2k_out;
mod outputs;
mod replay;
mod sentences;
mod ships;
mod signalk;
mod state;
mod time;
mod vessel;
mod web;

use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::broadcast;

use outputs::{Burst, Stats};
use replay::Replay;
use state::{Command, Scenario, Sim};

/// How often the boat moves.
const TICK: Duration = Duration::from_millis(100);
/// How often a burst of sentences goes out (1 Hz, like most GPS receivers).
const SEND_EVERY_TICKS: u32 = 10;

const USAGE: &str = "usage: chartsim [--http-port 8180] [--nmea-port 10110] \
     [--udp-target 255.255.255.255:10110] [--no-udp] [--signalk-port 3000] [--no-signalk] \
     [--n2k-port 1457] [--n2k-udp-target 255.255.255.255:1457] [--no-n2k-udp] [--no-n2k] \
     [--replay file@port]... \
     [--replay-speed 1] [--scenario file.json] [--local]\n       chartsim record host:port file\n\n\
     --local: this computer only (no firewall prompt): ports on localhost, UDP to 127.0.0.1, \
     Signal K not announced";

struct Options {
    http_port: u16,
    nmea_port: u16,
    udp_target: Option<SocketAddr>,
    /// NMEA 2000 as a gateway sends it (FR-SIM-003): its TCP port, and where its broadcast
    /// goes (Yacht Devices' manual puts RAW on 1457).
    n2k_port: Option<u16>,
    n2k_udp_target: Option<SocketAddr>,
    /// The Signal K server's port (the real server's default), or none.
    signalk_port: Option<u16>,
    replays: Vec<Replay>,
    replay_speed: f64,
    scenario: Option<PathBuf>,
    /// This computer only (a second chartsim for tests, without Windows asking to let it
    /// through the firewall): every port on localhost, UDP to 127.0.0.1, Signal K not
    /// announced on the network.
    local: bool,
}

/// Either run the simulator with its options, or record a stream.
enum Mode {
    Simulate(Options),
    Record { from: SocketAddr, file: PathBuf },
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Mode, String> {
    let mut o = Options {
        http_port: 8180,
        nmea_port: 10110,
        udp_target: Some(SocketAddr::from((Ipv4Addr::BROADCAST, 10110))),
        n2k_port: Some(1457),
        n2k_udp_target: Some(SocketAddr::from((Ipv4Addr::BROADCAST, 1457))),
        signalk_port: Some(3000),
        replays: Vec::new(),
        replay_speed: 1.0,
        scenario: None,
        local: false,
    };
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "record" => {
                let from = parse_host(&value("record")?)?;
                let file = PathBuf::from(value("record")?);
                return Ok(Mode::Record { from, file });
            }
            "--http-port" => o.http_port = parse(&value(&arg)?, &arg)?,
            "--nmea-port" => o.nmea_port = parse(&value(&arg)?, &arg)?,
            "--udp-target" => o.udp_target = Some(parse(&value(&arg)?, &arg)?),
            "--no-udp" => o.udp_target = None,
            "--n2k-port" => o.n2k_port = Some(parse(&value(&arg)?, &arg)?),
            "--n2k-udp-target" => o.n2k_udp_target = Some(parse(&value(&arg)?, &arg)?),
            "--no-n2k-udp" => o.n2k_udp_target = None,
            "--no-n2k" => (o.n2k_port, o.n2k_udp_target) = (None, None),
            "--signalk-port" => o.signalk_port = Some(parse(&value(&arg)?, &arg)?),
            "--no-signalk" => o.signalk_port = None,
            "--replay" => o.replays.push(replay::parse_replay(&value(&arg)?)?),
            "--replay-speed" => {
                o.replay_speed = parse(&value(&arg)?, &arg)?;
                if !(o.replay_speed > 0.0 && o.replay_speed.is_finite()) {
                    return Err("--replay-speed must be above 0".into());
                }
            }
            "--scenario" => o.scenario = Some(PathBuf::from(value(&arg)?)),
            "--local" => o.local = true,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(Mode::Simulate(o))
}

/// `host:port`, where host may be a name such as `localhost`.
fn parse_host(text: &str) -> Result<SocketAddr, String> {
    text.to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.next())
        .ok_or(format!("can't find {text:?} (expected host:port)"))
}

fn parse<T: std::str::FromStr>(text: &str, name: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{name}: can't use {text:?}"))
}

#[tokio::main]
async fn main() -> ExitCode {
    let mode = match parse_args(std::env::args().skip(1)) {
        Ok(m) => m,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("chartsim: {e}");
            }
            eprintln!("{USAGE}");
            return if e.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };
    let result = match mode {
        Mode::Simulate(options) => run(options).await,
        Mode::Record { from, file } => replay::record(from, &file).await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("chartsim: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run(options: Options) -> std::io::Result<()> {
    let mut start = Sim::default();
    if let Some(file) = &options.scenario {
        let text = std::fs::read_to_string(file)?;
        let scenario: Scenario = serde_json::from_str(&text).map_err(|e| {
            std::io::Error::other(format!("{}: not a scenario: {e}", file.display()))
        })?;
        println!(
            "Scenario {}: {} ships",
            file.display(),
            scenario.ships.len()
        );
        start
            .apply(Command::LoadScenario(scenario))
            .map_err(|e| std::io::Error::other(format!("scenario {}: {e}", file.display())))?;
    }
    let sim = Arc::new(Mutex::new(start));
    // Counted apart, so the page's figures for each protocol are its own.
    let stats = Arc::new(Stats::default());
    let n2k_stats = Arc::new(Stats::default());
    // Every receiver gets every burst. Capacity 4: a receiver more than 4 seconds behind skips
    // ahead.
    let (bursts, _) = broadcast::channel::<Burst>(4);
    // NMEA 2000's frames, the same way (FR-SIM-003).
    let (n2k_bursts, _) = broadcast::channel::<Burst>(4);

    // The NMEA port listens on all interfaces, so a phone or the Pi on the same network
    // can connect (--local: this computer only). The web UI only on this computer: its control
    // API has no login (and checks it's asked by this computer, web::only_this_computer).
    let on = if options.local {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let nmea = TcpListener::bind((on, options.nmea_port)).await?;
    println!("NMEA 0183 TCP server on port {}", options.nmea_port);
    tokio::spawn(outputs::tcp_server(
        nmea,
        bursts.clone(),
        Arc::clone(&stats),
    ));

    if let Some(target) = options.udp_target {
        let target = local_target(target, options.local);
        let socket = UdpSocket::bind((on, 0)).await?;
        socket.set_broadcast(true)?;
        println!("NMEA 0183 UDP to {target}");
        tokio::spawn(outputs::udp_sender(
            socket,
            target,
            bursts.subscribe(),
            Arc::clone(&stats),
        ));
    }

    if let Some(port) = options.n2k_port {
        let listener = TcpListener::bind((on, port)).await?;
        println!("NMEA 2000 (RAW, as a gateway sends it) TCP server on port {port}");
        tokio::spawn(outputs::tcp_server(
            listener,
            n2k_bursts.clone(),
            Arc::clone(&n2k_stats),
        ));
    }
    if let Some(target) = options.n2k_udp_target {
        let target = local_target(target, options.local);
        let socket = UdpSocket::bind((on, 0)).await?;
        socket.set_broadcast(true)?;
        println!("NMEA 2000 (RAW) UDP to {target}");
        tokio::spawn(outputs::udp_sender(
            socket,
            target,
            n2k_bursts.subscribe(),
            Arc::clone(&n2k_stats),
        ));
    }

    // Signal K on all interfaces, like the NMEA port: the Pi or a tablet connects to it. Its
    // access requests are approved on the web page, which stays on this computer.
    let mut _announced = None;
    let signalk = match options.signalk_port {
        Some(port) => {
            let server = signalk::Server::new(port);
            let listener = TcpListener::bind((on, port)).await?;
            println!("Signal K server on port {port} (ws://localhost:{port}/signalk/v1/stream)");
            let app = signalk::router(Arc::clone(&server))
                .into_make_service_with_connect_info::<SocketAddr>();
            tokio::spawn(async move {
                if let Err(e) = axum::serve(listener, app).await {
                    eprintln!("chartsim: Signal K server stopped: {e}");
                }
            });
            if !options.local {
                match signalk::announce(port) {
                    Ok(daemon) => _announced = Some(daemon),
                    Err(e) => eprintln!("chartsim: can't announce Signal K on the network: {e}"),
                }
            }
            Some(server)
        }
        None => None,
    };

    tokio::spawn(simulate(
        Arc::clone(&sim),
        bursts,
        n2k_bursts,
        signalk.clone(),
    ));

    // Each recording gets its own TCP port and its own channel, like a separate device
    // on the boat's network (e.g. an AIS receiver beside the multiplexer).
    let mut replays = Vec::new();
    for r in options.replays {
        let listener = TcpListener::bind((on, r.port)).await?;
        println!(
            "Replaying {} on TCP port {} at {}x",
            r.file.display(),
            r.port,
            options.replay_speed
        );
        let r = Arc::new(r);
        // Many single-line bursts can arrive together, so a deeper queue than the boat's.
        let (tx, _) = broadcast::channel::<Burst>(1024);
        tokio::spawn(outputs::tcp_server(
            listener,
            tx.clone(),
            Arc::clone(&r.stats),
        ));
        tokio::spawn(replay::play(Arc::clone(&r), options.replay_speed, tx));
        replays.push(r);
    }

    let http = TcpListener::bind((Ipv4Addr::LOCALHOST, options.http_port)).await?;
    println!("Map: http://localhost:{}", options.http_port);
    let state = web::AppState {
        sim,
        signalk,
        stats,
        n2k_stats,
        replays: Arc::new(replays),
    };
    axum::serve(http, web::router(state)).await
}

/// Move the boat and the ships every tick; send a burst of sentences every second.
async fn simulate(
    sim: Arc<Mutex<Sim>>,
    bursts: broadcast::Sender<Burst>,
    n2k_bursts: broadcast::Sender<Burst>,
    signalk: Option<Arc<signalk::Server>>,
) {
    let mut tick = tokio::time::interval(TICK);
    // A tick missed while the computer slept is skipped: tokio's default makes them all up at
    // once, and a night asleep came out as hours of sentences in a few seconds.
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last = Instant::now();
    let mut ticks = 0;
    let mut since_burst = 0.0;
    loop {
        tick.tick().await;
        ticks = (ticks + 1) % SEND_EVERY_TICKS;
        // Use the real time since the last tick, so a late tick doesn't slow the boat.
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64();
        last = now;

        let (burst, n2k, batch) = {
            // The guard ends with this block, so the lock is let go before anything is awaited.
            let mut s = web::lock(&sim);
            s.step(dt);
            since_burst += dt;
            if ticks != 0 {
                continue;
            }
            let (date, time) = time::now();
            let stamp = signalk::timestamp(std::time::SystemTime::now());
            let (lines, n2k, batch) = s.second(date, time, since_burst, stamp);
            since_burst = 0.0;
            (
                Burst::new(&lines),
                Burst::new(&n2k),
                signalk.as_ref().map(|_| batch),
            )
        };
        // `Err` only means nobody is listening right now, which is fine.
        let _ = bursts.send(burst);
        let _ = n2k_bursts.send(n2k);
        if let (Some(server), Some(batch)) = (&signalk, batch) {
            server.publish(batch);
        }
    }
}

/// Where a broadcast goes: with --local, to this computer rather than the network's broadcast
/// address.
fn local_target(target: SocketAddr, local: bool) -> SocketAddr {
    match target {
        SocketAddr::V4(t) if local && t.ip().is_broadcast() => {
            SocketAddr::from((Ipv4Addr::LOCALHOST, t.port()))
        }
        t => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Result<Options, String> {
        match parse_args(text.split_whitespace().map(String::from))? {
            Mode::Simulate(o) => Ok(o),
            Mode::Record { .. } => Err("record".into()),
        }
    }

    #[test]
    fn replay_options() {
        let o = args("--replay a.nmea@10113 --replay b.nmea@10114 --replay-speed 5").unwrap();
        let ports: Vec<u16> = o.replays.iter().map(|r| r.port).collect();
        assert_eq!(ports, [10113, 10114]);
        assert_eq!(o.replay_speed, 5.0);
        assert!(args("--replay-speed 0").is_err());
        assert!(args("--replay a.nmea").is_err());
    }

    #[test]
    fn record_mode() {
        match parse_args(
            ["record", "127.0.0.1:10113", "out.nmea"]
                .map(String::from)
                .into_iter(),
        ) {
            Ok(Mode::Record { from, file }) => {
                assert_eq!(from, "127.0.0.1:10113".parse().unwrap());
                assert_eq!(file, PathBuf::from("out.nmea"));
            }
            _ => panic!("expected record mode"),
        }
        assert!(parse_args(["record".to_string()].into_iter()).is_err());
    }

    #[test]
    fn options() {
        let o = args("").unwrap();
        assert_eq!((o.http_port, o.nmea_port), (8180, 10110));
        assert_eq!(o.udp_target, Some("255.255.255.255:10110".parse().unwrap()));

        let o = args("--nmea-port 2000 --udp-target 192.168.1.255:2000").unwrap();
        assert_eq!(o.nmea_port, 2000);
        assert_eq!(o.udp_target, Some("192.168.1.255:2000".parse().unwrap()));
        assert_eq!(args("--no-udp").unwrap().udp_target, None);
        assert_eq!(o.signalk_port, Some(3000));
        assert_eq!(
            args("--signalk-port 3001").unwrap().signalk_port,
            Some(3001)
        );
        assert_eq!(args("--no-signalk").unwrap().signalk_port, None);
        assert!(!o.local);
        assert!(args("--local").unwrap().local);
        assert_eq!(
            args("--scenario crossing.json").unwrap().scenario,
            Some(PathBuf::from("crossing.json"))
        );

        assert!(args("--nmea-port").is_err());
        assert!(args("--nmea-port 70000").is_err());
        assert!(args("--fast").is_err());
    }
}
