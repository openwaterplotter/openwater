//! chartcore: the running core that the shells talk to (ADR-0002, ADR-0005).
//!
//! Shells change it only through **commands in** and read it through **state out** (ADR-0005),
//! both as JSON. Beside them, the shared helpers (units, palettes, dashboard layout, distances)
//! are plain functions the bindings pass through, each written in both binding crates.
//!
//! ```no_run
//! let core = chartcore::Core::start()?;
//! core.command_json(r#"{"cmd":"connect_tcp","host":"localhost","port":10110}"#)?;
//! let state = core.state_json(); // {"vessel":{...},"connections":[...],...}
//! # Ok::<(), chartcore::CoreError>(())
//! ```
//!
//! The core runs on its own thread with a Tokio runtime, so a shell's GUI thread never
//! waits on the network. The shells' calls and the core's tasks share one lock (`Shared`):
//! reading the state holds it about a millisecond (0.6 ms on a PC for 60 KB of state), a
//! settings change a tenth of that; nothing in it waits on the disk or the network (the
//! settings file is synced off it: `settings::Settings`).

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

mod ahead;
mod alarms;
mod anchor;
mod averages;
mod background;
pub mod boat_net;
mod boat_wifi;
mod chart_manager;
mod clock;
mod command;
mod connection;
mod current;
pub mod dash;
mod discover;
mod display;
mod enlarged;
mod explain;
mod find;
pub mod geo;
mod graphs;
mod hazards;
mod latest;
mod links;
mod logging;
pub mod looks;
mod map_ships;
mod markers;
mod metered;
mod mob;
mod no_position;
mod pictures;
mod places;
mod ranges;
mod route;
mod route_now;
mod run;
mod saved;
mod signalk;
mod signalk_net;
mod sky;
mod state;
mod suggest;
mod system;
mod test_alarm;
pub mod text;
mod tide;
mod timer;
mod timezone;
mod tokens;
mod tracks;
mod transfer;
mod usb_gps;
mod user_settings;
mod views;
mod wifi;
mod wind;

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Instant;

use serde::Serialize;
use tokio::sync::mpsc;

pub use command::Command;
use connection::Connections;
use settings::keys;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("not a valid command: {0}")]
    BadCommand(#[from] serde_json::Error),
    #[error("the core has stopped")]
    Stopped,
    #[error("couldn't start the core: {0}")]
    Start(#[from] std::io::Error),
}

/// What the connection task and the API share.
#[derive(Debug, Default)]
struct Shared {
    /// Boat data, Signal K-shaped (ADR-0008); `snapshot` gives our own boat.
    vessel: vessel::Store,
    connections: Connections,
    /// The vessel store's number for each connection id, for this run (links::source).
    source_ids: std::collections::BTreeMap<String, u8>,
    /// Remembered USB devices plugged in but not read: turned off, or gpsd has them
    /// (usb_gps.rs); their cards show while they're there.
    usb_present: std::collections::BTreeMap<String, links::UsbPresent>,
    /// Whether gpsd is running here, and the devices it reads (connection::gpsd).
    gpsd: connection::GpsdState,
    /// Signal K access tokens, kept apart from the settings (tokens.rs).
    tokens: tokens::Tokens,
    /// Signal K connections told no, that the user has asked to ask again (signalk.rs).
    ask_again: std::collections::BTreeSet<String>,
    /// Signal K connections whose server's new certificate the user has said to trust.
    trust_server: std::collections::BTreeSet<String>,
    /// The Wi-Fi this device is on; None until first looked at (boat_wifi::watch).
    on_wifi: Option<boat_wifi::OnWifi>,
    /// This device's addresses on the boat's network, as the app last said (Android; boat_net.rs).
    boat_own: Vec<boat_net::Own>,
    /// What the internet connection is, where the app can tell (metered.rs).
    internet: Option<metered::Internet>,
    look: Look,
    signalk_look: discover::Look,
    find: find::Find,
    notice: Option<Notice>,
    charts: chart_manager::ChartsState,
    settings: user_settings::SettingsState,
    /// Markers, routes and tracks kept as GPX files (ADR-0009).
    saved: saved::SavedState,
    /// USB drives and the folder on this device, for import and export.
    places: places::PlacesState,
    /// The picture last kept for the dashboard (pictures.rs).
    picture_added: Option<pictures::PictureAdded>,
    display: display::DisplayView,
    explain: Option<explain::ExplainView>,
    /// The latest tap to explain (see explain.rs).
    explain_asked: latest::Latest,
    tide: Option<tide::TideView>,
    /// What the tide changes at the spot last explained.
    tide_readings: Vec<enc::explain::Reading>,
    /// The latest tide question, as for `explain_asked`.
    tide_asked: latest::Latest,
    /// Each chart's tide for its soundings (docs/10 §10.12).
    chart_tide: views::PerView<tide::ChartTide>,
    /// The tidal current card's place (FR-ENV-002), and the number of the latest question.
    current: Option<current::CurrentView>,
    current_asked: latest::Latest,
    /// Each Current tile's place.
    current_views: views::PerView<current::CurrentView>,
    /// The arrows on the map: what they are for, and the GeoJSON itself (kept out of the state,
    /// which is sent often).
    /// Each chart's current arrows.
    current_arrows: views::PerView<current::ArrowsView>,
    /// How much each chart view enlarges its charts, and the outlines that says it
    /// (FR-CHT-011).
    enlarged: views::PerView<enlarged::EnlargedView>,
    outlines: enlarged::Kept,
    /// The wind forecast, its barbs on the map, and the wind at a spot (FR-ENV-003).
    weather: wind::WeatherState,
    /// The time slider's offset; 0 at each start (clock.rs).
    clock_offset_s: f64,
    ahead: ahead::AheadView,
    /// Dangers ahead the sailor has acknowledged, and what the last look used (for
    /// acknowledging between looks).
    ahead_acked: ahead::Acked,
    /// What the charts along the corridor last lacked, and when that was seen (`ahead::hold`).
    ahead_charts: Option<(ahead::ChartsAhead, Instant)>,
    alarms: alarms::Alarms,
    anchor: anchor::Watch,
    mob: mob::Watch,
    timer: timer::Timer,
    test_alarm: test_alarm::TestAlarm,
    /// Each value's lowest and highest, in memory (ranges.rs).
    ranges: ranges::Ranges,
    /// The values the dashboards graph, in memory (graphs.rs).
    graphs: graphs::Graphs,
    /// The values the tiles show averaged, in memory (averages.rs).
    averages: averages::Averages,
    sky: sky::Cache,
    ahead_speed: f64,
    ahead_safety: f64,
    ahead_unit: enc::explain::DepthUnit,
    /// While following a route: the waypoints with land in the way (route::check).
    route_blocked: route::Blocked,
    /// A suggested route being made (FR-NAV-015).
    suggest: suggest::Suggest,
    /// While following a route: the waypoint headed for, kept as the boat goes.
    route_progress: route::Progress,
    /// Diagnostics on (Settings → About open), and the latest sample.
    diagnostics: bool,
    system: Option<system::SystemView>,
    wifi: wifi::WifiState,
    time_zone: Option<timezone::TimeZoneView>,
}

/// The add form's "Listen for a broadcast" switch (connection::look).
#[derive(Debug, Default)]
struct Look {
    /// Listening until then.
    until: Option<Instant>,
    /// Counts the times it was switched on, so a listener left from an earlier time stops.
    run: u64,
    /// Asked for at least once this run.
    looked: bool,
    /// Who a broadcast was heard from, by the latest look.
    heard: Option<Heard>,
    /// What it was sending ("position", "depth", "AIS", ...), as far as the look saw.
    data: Vec<&'static str>,
}

/// A broadcast heard (connection::look).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Heard {
    /// The sender's address.
    host: String,
    port: u16,
    /// NMEA 2000 (FR-DAT-002), else NMEA 0183.
    nmea2000: bool,
}

/// Whether the add form is listening for a broadcast now.
fn looking(s: &Shared) -> bool {
    s.look.until.is_some_and(|t| Instant::now() < t)
}

#[derive(Debug, Clone, Serialize)]
struct Notice {
    seq: u64,
    text: String,
}

impl Shared {
    fn notice(&mut self, text: String) {
        let seq = self.notice.as_ref().map_or(1, |n| n.seq + 1);
        self.notice = Some(Notice { seq, text });
    }
}

type SharedState = Arc<Mutex<Shared>>;

/// Lock the shared state. If a task panicked while holding it the data is still just
/// numbers, so carry on rather than spread the panic.
fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What the core watches on the device it runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// All of it: USB GPS receivers, gpsd, the Wi-Fi, the screen's brightness, USB drives and
    /// the system's health.
    Device,
    /// None of it, for tests: no hardware, no system tools, no network but what a test
    /// connects to. The core takes itself to be on no Wi-Fi, so connections open (ADR-0008).
    Isolated,
}

pub struct Core {
    commands: mpsc::UnboundedSender<Command>,
    shared: SharedState,
    thread: Option<JoinHandle<()>>,
}

impl Core {
    /// Start the core's thread and runtime, watching the device. Nothing is connected yet.
    pub fn start() -> Result<Core, CoreError> {
        Core::start_with(Platform::Device)
    }

    /// Start the core, watching what `platform` says.
    pub fn start_with(platform: Platform) -> Result<Core, CoreError> {
        logging::init();
        let shared = SharedState::default();
        let (commands, receiver) = mpsc::unbounded_channel();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let task_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("chartcore".into())
            .spawn(move || {
                runtime.block_on(run::run(receiver, task_shared, platform));
                // Dropping a runtime waits for every blocking job, however long: a
                // chart set being compiled, a forecast download. `run` has told them to stop;
                // give them a moment, then leave them. What they write goes to a work file and
                // is renamed into place when done, so one cut off leaves nothing half-written.
                runtime.shutdown_timeout(SHUTDOWN_GRACE);
            })?;
        Ok(Core {
            commands,
            shared,
            thread: Some(thread),
        })
    }

    pub fn command(&self, command: Command) -> Result<(), CoreError> {
        self.commands.send(command).map_err(|_| CoreError::Stopped)
    }

    /// A command as JSON (see [`Command`]).
    pub fn command_json(&self, json: &str) -> Result<(), CoreError> {
        self.command(serde_json::from_str(json)?)
    }

    /// The current state as JSON. Ages and staleness are worked out now, so calling this
    /// regularly (a shell does it ~10 times a second) also shows data going stale. Reading it
    /// changes nothing: the alarms, the anchor watch, route progress and min/max move on with the
    /// core's own timer (`advance`), however many shells read and however often.
    pub fn state_json(&self) -> String {
        state::json(&lock(&self.shared))
    }

    /// The chart manager's coverage outlines as GeoJSON (installed or not), for its map.
    /// Separate from the state because it's large and changes rarely: fetch it again when
    /// `charts.coverage_version` changes.
    pub fn charts_coverage_json(&self) -> String {
        chart_manager::coverage_geojson(&lock(&self.shared).charts)
    }

    /// Every setting the app has (keys, kinds, units, limits, defaults, scopes) as JSON, for
    /// the shells to build their controls from (ADR-0006 §1). It never changes while running.
    pub fn settings_schema_json(&self) -> String {
        settings::schema_json()
    }

    /// The settings for a bug report, as JSON: numbers, choices and switches as they are, and
    /// nothing that names the user or places the boat ([`settings::report`]).
    pub fn settings_report_json(&self) -> String {
        settings::report(&lock(&self.shared).settings.view.values).to_string()
    }

    /// The world minus where the user has charts, as GeoJSON, for a veil that makes the
    /// downloaded areas stand out. Fetch again when `charts.veil_version` changes.
    pub fn charts_veil_json(&self) -> String {
        chart_manager::veil_geojson(&lock(&self.shared).charts)
    }

    /// The time zones this device knows, for Settings (FR-UI-014). Too long for the state, and it
    /// doesn't change: fetch it when the page opens.
    pub fn time_zones_json(&self) -> String {
        timezone::zones_json()
    }

    /// Every tide station as GeoJSON, for the tides layer (FR-ENV-001). Large, and doesn't change
    /// while running: fetch it once, when the layer is first turned on.
    pub fn tide_stations_json(&self) -> String {
        tide::stations_geojson()
    }

    /// The current arrows a chart (`view`) last asked for with `CurrentsMap`, as GeoJSON; empty
    /// if none.
    pub fn current_arrows_json(&self, view: &str) -> String {
        lock(&self.shared)
            .current_arrows
            .get(view)
            .map(|a| a.json.clone())
            .unwrap_or_default()
    }

    /// The wind barbs a chart (`view`) last asked for with `WeatherMap`, as GeoJSON; empty if none.
    pub fn weather_barbs_json(&self, view: &str) -> String {
        lock(&self.shared)
            .weather
            .barbs
            .get(view)
            .map(|b| b.json.clone())
            .unwrap_or_default()
    }

    /// The wind's speed over the box last asked for with `WeatherMap`, for the color shading:
    /// as the state's `weather_barbs.speeds` describes (hundredths of a knot, two bytes little-endian each, 65535 for none).
    pub fn weather_speeds(&self, view: &str) -> Vec<u8> {
        lock(&self.shared)
            .weather
            .barbs
            .get(view)
            .map(|b| b.speed_bytes.clone())
            .unwrap_or_default()
    }

    /// The wind along the way last asked for with `WindAlong`, as JSON: `[{t, kn, from, gust,
    /// heading}]` (heading: which way the boat goes then, true; null when it isn't going
    /// anywhere), times with no forecast left out.
    pub fn wind_along_json(&self) -> String {
        lock(&self.shared).weather.along_json.clone()
    }

    /// The tracks shown on the chart and the one being recorded, as GeoJSON; fetch again when
    /// the state's `tracks_version` changes.
    pub fn tracks_json(&self) -> String {
        tracks::geojson(&lock(&self.shared).saved)
    }

    /// A graphed value's samples at a spacing of `every` seconds (1, 10, 30 or 60), oldest
    /// first, SI units, NaN for a gap; none for a value no dashboard graphs. Fetch again when
    /// the state's `graph_tick` changes.
    pub fn graph_points(&self, path: &str, every: u32) -> Vec<f64> {
        lock(&self.shared).graphs.points(path, every)
    }
}

/// How often the core moves on what changes with time ([`advance`]).
const TICK: std::time::Duration = std::time::Duration::from_millis(250);

/// Moves on what changes with time, on the core's own timer ([`TICK`]), not when a shell reads
/// the state: the route point headed for, which ships alarm, the anchor watch's trail
/// and timers, the countdown and test alarms, the sky, the values' lowest and highest, and the graphs. So
/// the alarms keep watch with no screen asking, and every reader sees the same.
fn advance(s: &mut Shared, now: Instant) {
    let vessel = s.vessel.snapshot(now);
    let boat = vessel.fresh_position();
    let (sog, cog) = (vessel.fresh_sog(), vessel.fresh_cog());
    // The route point headed for, moved on as each is reached (route::Progress).
    {
        let v = &s.settings.view.values;
        let wps = s.settings.nav.route.clone();
        let following = keys::yes(v, keys::NAV_ROUTE_FOLLOWING);
        let blocked = s.route_blocked.for_route(&wps);
        s.route_progress.update(&wps, following, boat, blocked);
    }
    // Which ships alarm, with their close passes along the route while following one.
    let mut ships = s.vessel.ships(now);
    let way = route_now::way_ahead(s, &vessel);
    if !way.is_empty() {
        for ship in &mut ships {
            ship.set_approach_along(&way);
        }
    }
    let limits = alarms::Limits::from_settings(&s.settings.view.values);
    s.alarms.advance(&ships, &limits, state::under_way(&vessel));
    let (dropped, radius) = state::anchor_setting(&s.settings);
    s.anchor.advance(dropped, radius, boat, now);
    let unix = clock::real_unix();
    s.timer.advance(unix);
    s.test_alarm.advance(unix);
    // The sky at the Clock's time, where the boat last was (it barely moves in a few minutes
    // without a fix).
    let sky_at = clock::now_unix(s);
    let last_known = vessel.position.as_ref().map(|p| [p.value.lat, p.value.lon]);
    s.sky.update(sky_at, last_known);
    // The values as shown, the route point's with them, for their lowest and highest, the graphs
    // and the averages.
    let route = route_now::route_view(s, boat, sog, cog);
    let mut values = s.vessel.boat_values(now);
    route::add_values(&mut values, &route, sog, cog);
    s.ranges.note(&values);
    let dashboards = s.settings.view.values.get(keys::DASHBOARDS_LIST);
    s.graphs.note(dashboards, &values, now);
    s.averages.note(dashboards, &values, now);
}

/// How long quitting waits for background jobs told to stop.
const SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

impl Drop for Core {
    /// Stop the core and wait for its thread: at most `SHUTDOWN_GRACE` for background jobs
    /// (chart sets, downloads, route plans) to stop. The USB GPS threads, each blocked on a port,
    /// are told to stop and end on their own within a few seconds; they hold nothing that
    /// needs closing. So it blocks the caller: the desktop drops its core when it quits, and
    /// Android never does.
    fn drop(&mut self) {
        // Closing the command channel tells `run` to finish.
        let (closed, _) = mpsc::unbounded_channel();
        drop(std::mem::replace(&mut self.commands, closed));
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log::error!("the core's thread ended in a panic");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::*;

    /// The --nmea test connection's status in a state.
    fn manual(state: &serde_json::Value) -> serde_json::Value {
        state["connections"]
            .as_array()
            .and_then(|cs| cs.iter().find(|c| c["kind"] == "manual"))
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    }

    fn wait_for(core: &Core, what: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        wait_for_ms(core, 5000, what)
    }

    fn wait_for_ms(
        core: &Core,
        ms: u64,
        what: impl Fn(&serde_json::Value) -> bool,
    ) -> serde_json::Value {
        for _ in 0..ms / 100 {
            let state: serde_json::Value = serde_json::from_str(&core.state_json()).unwrap();
            if what(&state) {
                return state;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("timed out; last state {}", core.state_json());
    }

    /// Quitting tells background jobs to stop and doesn't wait for them for long.
    #[test]
    fn stopping_the_core_tells_jobs_to_stop_and_returns_promptly() {
        let core = Core::start_with(Platform::Isolated).unwrap();
        let shared = Arc::clone(&core.shared);
        let started = Instant::now();
        drop(core);
        assert!(started.elapsed() < SHUTDOWN_GRACE + Duration::from_secs(1));
        assert!(chart_manager::cancelling(&lock(&shared).charts));
    }

    /// A command that panics is logged, and the core carries on with the next.
    #[test]
    fn a_command_that_panics_leaves_the_core_running() {
        let core = Core::start_with(Platform::Isolated).unwrap();
        core.command(Command::TestPanic).unwrap();
        core.command(Command::TimerSet { seconds: 90.0 }).unwrap();
        wait_for(&core, |s| s["timer"]["length_s"] == 90.0);
        assert!(logging::recent().contains("a command with a bug"));
    }

    /// Reading the state, however often, moves nothing on; the core's timer does.
    #[test]
    fn reading_the_state_changes_nothing_and_the_tick_moves_on() {
        let (commands, _receiver) = mpsc::unbounded_channel();
        let core = Core {
            commands,
            shared: SharedState::default(),
            thread: None,
        };
        let unix = clock::real_unix();
        {
            let mut s = lock(&core.shared);
            // A countdown that ended ten seconds ago, and a test alarm long over.
            s.timer.set(1.0);
            s.timer.start(unix - 11.0);
            s.test_alarm.start(unix - 3600.0);
        }
        let read = || serde_json::from_str::<serde_json::Value>(&core.state_json()).unwrap();
        let (first, second) = (read(), read());
        assert_eq!(first["timer"], second["timer"]);
        // Shown at zero and sounding at once, as before...
        assert_eq!(first["timer"]["done"], true);
        assert_eq!(first["alarm"]["sounding"], true);
        assert!(first["alarm_test"].is_null());
        // ...but it's the core's timer that takes it in.
        assert!(!lock(&core.shared).timer.sounding());
        advance(&mut lock(&core.shared), Instant::now());
        assert!(lock(&core.shared).timer.sounding());
        assert_eq!(read()["alarm"]["sounding"], true);
    }

    /// The state's enums keep the names the shells match on.
    #[test]
    fn state_names_are_the_shells() {
        use chart_manager::{Action, EntryStatus, JobKind, Light, Phase};
        use suggest::{Problem, Stage};
        let names = [
            serde_json::json!(connection::Status::CertChanged),
            serde_json::json!(connection::Status::Waiting),
            serde_json::json!(JobKind::Catalogue),
            serde_json::json!(Phase::Downloading),
            serde_json::json!(EntryStatus::Withdrawn),
            serde_json::json!(Light::Yellow),
            serde_json::json!(Action::Review),
            serde_json::json!(Stage::Working),
            serde_json::json!(Problem::NoChartAtStart),
            serde_json::json!(vessel::OrientationSource::LastCog),
            serde_json::json!(vessel::Beacon::Epirb),
            serde_json::json!(vessel::ShipAlarm::Silenced),
        ];
        let expected = [
            "cert_changed",
            "waiting",
            "catalogue",
            "downloading",
            "withdrawn",
            "yellow",
            "review",
            "working",
            "no_chart_at_start",
            "last_cog",
            "epirb",
            "silenced",
        ];
        assert_eq!(names, expected.map(serde_json::Value::from));
    }

    #[test]
    fn commands_from_json() {
        let c: Command =
            serde_json::from_str(r#"{"cmd":"connect_tcp","host":"pi","port":10110}"#).unwrap();
        assert_eq!(
            c,
            Command::ConnectTcp {
                host: "pi".into(),
                port: 10110
            }
        );
        let core = Core::start_with(Platform::Isolated).unwrap();
        assert!(matches!(
            core.command_json(r#"{"cmd":"sail"}"#),
            Err(CoreError::BadCommand(_))
        ));
        // A misspelled field is refused, not left at its default.
        assert!(matches!(
            core.command_json(
                r#"{"cmd":"tide_chart","view":"home","lat":47.6,"lon":-122.4,"detial":true}"#
            ),
            Err(CoreError::BadCommand(_))
        ));
        assert!(
            core.command_json(
                r#"{"cmd":"tide_chart","view":"home","lat":47.6,"lon":-122.4,"detail":true}"#
            )
            .is_ok()
        );
    }

    #[test]
    fn reads_nmea_over_tcp_and_survives_garbage() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            // Junk first: an over-long line and a bad sentence, then real data.
            s.write_all(&[b'x'; 5000]).unwrap();
            s.write_all(b"\r\n$GPRMC,garbage*00\r\n").unwrap();
            s.write_all(
                b"$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A\r\n",
            )
            .unwrap();
            s.write_all(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n")
                .unwrap();
            std::thread::sleep(Duration::from_secs(3));
        });

        let core = Core::start_with(Platform::Isolated).unwrap();
        core.command(Command::ConnectTcp {
            host: "127.0.0.1".into(),
            port,
        })
        .unwrap();
        let state = wait_for(&core, |s| !s["position_signal"].is_null());
        let lat = state["vessel"]["position"]["value"]["lat"]
            .as_f64()
            .unwrap();
        assert!((lat - 48.1173).abs() < 1e-9);
        let manual = manual(&state);
        assert_eq!(manual["status"], "receiving");
        assert_eq!(manual["sentences"], 2);
        // The GGA's fix: 8 satellites, HDOP 0.9 is a good signal (the chart page's bars).
        assert_eq!(manual["signal"]["level"], "good");
        assert_eq!(state["position_signal"]["satellites"], 8);
        assert_eq!(manual["bad_sentences"], 2);
        assert_eq!(state["position_source"], format!("127.0.0.1:{port}"));
    }

    #[test]
    fn settings_through_commands() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.db");
        let core = Core::start_with(Platform::Isolated).unwrap();
        // Before a settings file is open: the defaults, read-only.
        let state = wait_for(&core, |s| {
            s["settings"]["values"]["units.depth"] == "metres"
        });
        assert_eq!(state["settings"]["ready"], false);

        let open = serde_json::json!({ "cmd": "settings_open", "path": path });
        core.command_json(&open.to_string()).unwrap();
        wait_for(&core, |s| s["settings"]["ready"] == true);
        core.command_json(r#"{"cmd":"settings_set","key":"units.depth","value":"feet"}"#)
            .unwrap();
        core.command_json(r#"{"cmd":"settings_set","key":"boat.safety_depth","value":-1}"#)
            .unwrap();
        let state = wait_for(&core, |s| !s["settings"]["last_error"].is_null());
        assert_eq!(state["settings"]["values"]["units.depth"], "feet");
        assert_eq!(state["settings"]["values"]["boat.safety_depth"], 5.0);
        assert_eq!(
            state["settings"]["last_error"],
            "Not saved: it must be from 0 ft to 656 ft."
        );
        assert_eq!(state["settings"]["boat"], "My boat");

        // The route is the core's: changed by its commands, never by settings_set, and not in
        // the values sent.
        core.command_json(r#"{"cmd":"settings_set","key":"nav.route","value":"[[10,10]]"}"#)
            .unwrap();
        core.command_json(r#"{"cmd":"route_add","lat":47.6,"lon":-122.4}"#)
            .unwrap();
        let state = wait_for(&core, |s| {
            s["route"]["waypoints"]
                .as_array()
                .is_some_and(|w| !w.is_empty())
        });
        assert_eq!(
            state["route"]["waypoints"],
            serde_json::json!([[47.6, -122.4]])
        );
        for key in settings::CORE_ONLY {
            assert!(state["settings"]["values"].get(key).is_none(), "{key}");
        }

        let schema: serde_json::Value = serde_json::from_str(&core.settings_schema_json()).unwrap();
        assert!(
            schema["settings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["key"] == "units.speed")
        );
    }

    #[test]
    fn a_broadcast_is_looked_for_then_used_when_asked() {
        // Send NMEA to the well-known UDP port on this computer, as chartsim or a Wi-Fi
        // gateway would broadcast it (chartsim may be broadcasting too; either is fine).
        let stop = Arc::new(AtomicBool::new(false));
        let sender = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
                let rmc =
                    b"$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A\r\n";
                while !stop.load(Ordering::Relaxed) {
                    let _ = socket.send_to(rmc, ("127.0.0.1", connection::UDP_PORT));
                    std::thread::sleep(Duration::from_millis(200));
                }
            })
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.db");
        let core = Core::start_with(Platform::Isolated).unwrap();
        let open = serde_json::json!({ "cmd": "settings_open", "path": path });
        core.command_json(&open.to_string()).unwrap();
        let udp = |s: &serde_json::Value| {
            s["connections"]
                .as_array()
                .and_then(|cs| cs.iter().find(|c| c["kind"] == "udp"))
                .cloned()
        };

        // Nothing listens until asked (ADR-0008 §3).
        let state = wait_for(&core, |s| {
            s["settings"]["ready"] == true && !s["network"]["wifi"].is_null()
        });
        assert!(udp(&state).is_none());
        assert_eq!(state["network_look"]["looked"], false);

        // Listened for: heard, but not used; switched off, it stops and what it heard stays.
        core.command_json(r#"{"cmd":"network_look"}"#).unwrap();
        let state = wait_for(&core, |s| s["network_look"]["heard"].is_string());
        assert!(udp(&state).is_none());
        assert_eq!(state["network_look"]["active"], true);
        core.command_json(r#"{"cmd":"network_look_stop"}"#).unwrap();
        let state = wait_for(&core, |s| s["network_look"]["active"] == false);
        assert!(state["network_look"]["heard"].is_string());

        // Used: a broadcast connection in the list (on this network, if it's Wi-Fi).
        core.command_json(r#"{"cmd":"boat_wifi_trust"}"#).unwrap();
        core.command_json(r#"{"cmd":"connection_add","port":10110}"#)
            .unwrap();
        let state = wait_for(&core, |s| {
            udp(s).is_some_and(|c| c["status"] == "receiving")
        });
        assert_eq!(state["connection_list"][0]["type"], "nmea0183_udp");
        stop.store(true, Ordering::Relaxed);
        sender.join().unwrap();
    }

    #[test]
    fn connections_are_added_ordered_and_removed_by_command() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            for _ in 0..30 {
                let _ = s.write_all(b"$HEHDT,271.5,T*2E\r\n");
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.db");
        let core = Core::start_with(Platform::Isolated).unwrap();
        let open = serde_json::json!({ "cmd": "settings_open", "path": path });
        core.command_json(&open.to_string()).unwrap();
        wait_for(&core, |s| s["settings"]["ready"] == true);
        // This computer (an AIS receiver beside the app, say): open on any network.
        let add = serde_json::json!({ "cmd": "connection_add", "host": "localhost", "port": port });
        core.command_json(&add.to_string()).unwrap();
        let state = wait_for(&core, |s| {
            s["connections"].as_array().is_some_and(|cs| {
                cs.iter()
                    .any(|c| c["id"] == "c1" && c["status"] == "receiving")
            })
        });
        assert_eq!(state["connection_list"][0]["label"], "NMEA 0183 gateway");
        // Below the USB GPS, then off, then gone.
        core.command_json(r#"{"cmd":"connection_move","id":"c1","by":1}"#)
            .unwrap();
        let state = wait_for(&core, |s| s["connection_list"][0]["id"] == "usb_gps");
        assert_eq!(state["connection_list"][1]["id"], "c1");
        core.command_json(r#"{"cmd":"connection_set","id":"c1","on":false}"#)
            .unwrap();
        wait_for(&core, |s| {
            s["connections"]
                .as_array()
                .is_some_and(|cs| cs.iter().all(|c| c["id"] != "c1"))
        });
        core.command_json(r#"{"cmd":"connection_remove","id":"c1"}"#)
            .unwrap();
        let state = wait_for(&core, |s| {
            s["connection_list"]
                .as_array()
                .is_some_and(|l| l.len() == 2)
        });
        // A refused change says why, in plain words.
        core.command_json(r#"{"cmd":"connection_add","host":" ","port":10110}"#)
            .unwrap();
        let state2 = wait_for(&core, |s| !s["settings"]["last_error"].is_null());
        assert_eq!(
            state2["settings"]["last_error"],
            "Type the address of the device sending the data."
        );
        assert_eq!(state["connection_list"][1]["id"], "gpsd");
    }

    /// The anchor watch end to end (FR-NAV-011): dropped where the boat is, it sounds once the
    /// boat has been outside the radius for a few seconds, keeps the app running off screen,
    /// and stops when the anchor is raised.
    #[test]
    fn the_anchor_alarm_through_the_core() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let dragged = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (dragged, stop) = (Arc::clone(&dragged), Arc::clone(&stop));
            std::thread::spawn(move || {
                let (mut s, _) = listener.accept().unwrap();
                while !stop.load(Ordering::Relaxed) {
                    // 47°36.000' N, then 0.2' (about 370 m) farther north.
                    let lat = if dragged.load(Ordering::Relaxed) {
                        "4736.200"
                    } else {
                        "4736.000"
                    };
                    let body = format!("GPRMC,120000,A,{lat},N,12224.000,W,0.0,0.0,010126,,");
                    let line = format!("${body}*{:02X}\r\n", nmea0183::checksum(&body));
                    if s.write_all(line.as_bytes()).is_err() {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            });
        }
        let dir = tempfile::tempdir().unwrap();
        let core = Core::start_with(Platform::Isolated).unwrap();
        let open = serde_json::json!({ "cmd": "settings_open", "path": dir.path().join("s.db") });
        core.command_json(&open.to_string()).unwrap();
        wait_for(&core, |s| s["settings"]["ready"] == true);
        core.command(Command::ConnectTcp {
            host: "127.0.0.1".into(),
            port,
        })
        .unwrap();
        wait_for(&core, |s| !s["vessel"]["position"].is_null());

        core.command_json(r#"{"cmd":"anchor_drop"}"#).unwrap();
        let state = wait_for(&core, |s| !s["alarm"]["anchor"].is_null());
        assert!((state["alarm"]["anchor"]["lat"].as_f64().unwrap() - 47.6).abs() < 1e-6);
        assert!(state["alarm"]["anchor"]["alarm"].is_null());
        assert_eq!(state["alarm"]["sounding"], false);
        assert!(
            state["background"]
                .as_array()
                .is_some_and(|r| r.iter().any(|r| r == "anchor")),
            "{}",
            state["background"]
        );

        dragged.store(true, Ordering::Relaxed);
        let state = wait_for_ms(&core, 10_000, |s| {
            s["alarm"]["anchor"]["alarm"] == "dragging"
        });
        assert_eq!(state["alarm"]["sounding"], true);
        assert!(state["alarm"]["anchor"]["distance_m"].as_f64().unwrap() > 300.0);

        core.command_json(r#"{"cmd":"anchor_raise"}"#).unwrap();
        let state = wait_for(&core, |s| s["alarm"]["anchor"].is_null());
        assert_eq!(state["alarm"]["sounding"], false);
        stop.store(true, Ordering::Relaxed);
    }

    /// Crew overboard end to end (FR-NAV-010): pressed, it's marked, sounds and keeps the app
    /// running, and a restart still has it; canceled, its place is a marker off the chart, which
    /// undoing takes away again.
    #[test]
    fn crew_overboard_through_the_core() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let body = "GPRMC,120000,A,4736.000,N,12224.000,W,5.0,20.0,010126,,";
            let line = format!("${body}*{:02X}\r\n", nmea0183::checksum(body));
            while s.write_all(line.as_bytes()).is_ok() {
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let open = serde_json::json!({ "cmd": "settings_open", "path": dir.path().join("s.db") });
        let start = || {
            let core = Core::start_with(Platform::Isolated).unwrap();
            core.command_json(&open.to_string()).unwrap();
            wait_for(&core, |s| s["settings"]["ready"] == true);
            core
        };
        let core = start();
        core.command(Command::ConnectTcp {
            host: "127.0.0.1".into(),
            port,
        })
        .unwrap();
        wait_for(&core, |s| !s["vessel"]["position"].is_null());

        core.command_json(r#"{"cmd":"mob_mark"}"#).unwrap();
        let state = wait_for(&core, |s| !s["alarm"]["mob"].is_null());
        assert!((state["alarm"]["mob"]["lat"].as_f64().unwrap() - 47.6).abs() < 1e-6);
        assert!(state["alarm"]["mob"]["position_age_s"].is_null());
        assert_eq!(state["alarm"]["sounding"], true);
        assert!(state["alarm"]["mob"]["quiet_in_s"].is_number());
        assert_eq!(state["alarm"]["mob"]["sound_s"], 10);
        assert_eq!(state["background"][0], "mob");
        core.command_json(r#"{"cmd":"mob_silence"}"#).unwrap();
        let state = wait_for(&core, |s| s["alarm"]["sounding"] == false);
        assert!(!state["alarm"]["mob"].is_null());

        drop(core);
        let core = start();
        let state = wait_for(&core, |s| !s["alarm"]["mob"].is_null());
        assert_eq!(state["alarm"]["sounding"], false);

        core.command_json(r#"{"cmd":"mob_cancel"}"#).unwrap();
        let state = wait_for(&core, |s| {
            s["markers"].as_array().is_some_and(|m| m.len() == 1)
        });
        assert!(state["alarm"]["mob"].is_null());
        assert_eq!(state["alarm"]["mob_canceled"], true);
        assert_eq!(state["markers"][0]["name"], "Crew overboard");
        assert_eq!(state["markers"][0]["shown"], false);
        core.command_json(r#"{"cmd":"mob_undo"}"#).unwrap();
        let state = wait_for(&core, |s| {
            s["markers"].as_array().is_some_and(Vec::is_empty)
        });
        assert!(!state["alarm"]["mob"].is_null());
        assert_eq!(state["alarm"]["mob_canceled"], false);
        core.command_json(r#"{"cmd":"mob_cancel"}"#).unwrap();
        wait_for(&core, |s| s["alarm"]["mob"].is_null());
    }

    #[test]
    fn a_tap_without_charts_says_so() {
        let core = Core::start_with(Platform::Isolated).unwrap();
        // Nonsense is ignored; a real tap is answered.
        core.command_json(r#"{"cmd":"explain_at","lat":91,"lon":0,"zoom":14,"radius_m":20}"#)
            .unwrap();
        core.command_json(
            r#"{"cmd":"explain_at","lat":47.68,"lon":-122.41,"zoom":14,"radius_m":20}"#,
        )
        .unwrap();
        let state = wait_for(&core, |s| !s["explain"].is_null());
        assert_eq!(state["explain"]["seq"], 1);
        assert_eq!(state["explain"]["note"], "No charts on this device yet.");
        assert_eq!(state["explain"]["entries"], serde_json::json!([]));
        assert_eq!(state["explain"]["position"], "47°40.800′ N  122°24.600′ W");
    }

    #[test]
    fn a_tide_through_commands() {
        let core = Core::start_with(Platform::Isolated).unwrap();
        // Nonsense is ignored; a tap on a station is answered, with no charts on the device.
        core.command_json(r#"{"cmd":"tide_at","lat":91,"lon":0,"from":0,"to":1}"#)
            .unwrap();
        core.command_json(
            r#"{"cmd":"explain_at","lat":47.6,"lon":-122.34,"zoom":14,"radius_m":20,"station_m":5000,"from":1782864000,"to":1782950400}"#,
        )
        .unwrap();
        let state = wait_for(&core, |s| !s["tide"].is_null());
        assert_eq!(state["tide"]["seq"], 1);
        assert_eq!(state["tide"]["stations"].as_array().unwrap().len(), 1);
        assert_eq!(state["tide"]["chosen"], "9447130");
        assert_eq!(state["tide"]["curve"].as_array().unwrap().len(), 145);
        core.command_json(r#"{"cmd":"tide_clear"}"#).unwrap();
        wait_for(&core, |s| s["tide"].is_null());
        // The slider moves the time the chart's tide is for.
        core.command_json(r#"{"cmd":"tide_chart","lat":47.6,"lon":-122.34}"#)
            .unwrap();
        let now = wait_for(&core, |s| !s["chart_tide"]["home"].is_null());
        core.command_json(r#"{"cmd":"clock_shift","seconds":7200}"#)
            .unwrap();
        core.command_json(r#"{"cmd":"tide_chart","lat":47.6,"lon":-122.34}"#)
            .unwrap();
        let later = wait_for(&core, |s| {
            s["clock_offset_s"] == 7200.0 && {
                s["chart_tide"]["home"]["at"].as_f64()
                    > Some(now["chart_tide"]["home"]["at"].as_f64().unwrap() + 7000.0)
            }
        });
        assert!(
            later["chart_tide"]["home"]["station"]
                .as_str()
                .unwrap()
                .contains("Seattle")
        );
        core.command_json(r#"{"cmd":"tide_chart_clear"}"#).unwrap();
        wait_for(&core, |s| s["chart_tide"]["home"].is_null());
    }

    #[test]
    fn a_tide_tile_gets_the_next_turn_and_the_curve() {
        let core = Core::start_with(Platform::Isolated).unwrap();
        core.command_json(
            r#"{"cmd":"tide_chart","view":"tile","lat":47.6,"lon":-122.34,"detail":true}"#,
        )
        .unwrap();
        let s = wait_for(&core, |s| !s["chart_tide"]["tile"].is_null());
        let t = &s["chart_tide"]["tile"];
        assert!(t["rising"].is_boolean());
        let at = t["at"].as_f64().unwrap();
        let next = t["next"]["unix"].as_f64().unwrap();
        assert!(next > at && next < at + 2.0 * 86_400.0);
        // A point every 10 minutes for 18 hours.
        assert_eq!(t["curve"].as_array().unwrap().len(), 109);
        assert!(t["distance_m"].as_f64().unwrap() < 50.0 * 1852.0);
        // A chart doesn't ask for the detail, and doesn't get it.
        core.command_json(r#"{"cmd":"tide_chart","lat":47.6,"lon":-122.34}"#)
            .unwrap();
        let s = wait_for(&core, |s| !s["chart_tide"]["home"].is_null());
        assert!(s["chart_tide"]["home"]["curve"].is_null());
    }

    #[test]
    fn retries_when_nobody_listens() {
        let (_refusing, port) = connection::refusing_port();
        let core = Core::start_with(Platform::Isolated).unwrap();
        core.command_json(&format!(
            r#"{{"cmd":"connect_tcp","host":"127.0.0.1","port":{port}}}"#
        ))
        .unwrap();
        // A closed port is refused at once on most machines; where a firewall makes the
        // connection time out instead, that takes the connect timeout.
        let state = wait_for_ms(&core, 15_000, |s| manual(s)["status"] == "retrying");
        // In plain words, with the system's message kept as the detail: refused, or no answer.
        let words = manual(&state)["last_error"].as_str().unwrap().to_string();
        assert!(
            words.starts_with("Nothing is answering at 127.0.0.1")
                || words.starts_with("No answer from 127.0.0.1"),
            "{words}"
        );
        assert!(manual(&state)["detail"].is_string());
        core.command(Command::Disconnect).unwrap();
        wait_for(&core, |s| manual(s).is_null());
    }
}
