//! The state a shell draws from (`Core::state_json`): built from the shared state as it is when
//! asked, with ages and staleness worked out then; nothing in it changes what it reads.

use std::time::Instant;

use serde::Serialize;
use settings::keys;

use crate::connection::ConnectionStatus;
use crate::{
    Notice, Shared, ahead, alarms, anchor, background, boat_wifi, chart_manager, clock, connection,
    current, display, enlarged, explain, find, links, looking, map_ships, markers, metered,
    no_position, pictures, places, route, route_now, saved, sky, suggest, system, test_alarm, tide,
    timer, timezone, tracks, transfer, user_settings, views, wifi, wind,
};

/// The state as JSON (see [`State`]), from `shared` locked by the caller.
pub(crate) fn json(shared: &Shared) -> String {
    let now = Instant::now();
    let vessel = shared.vessel.snapshot(now);
    let boat = vessel.fresh_position();
    let mut ships = shared.vessel.ships(now);
    // Following a route: each ship's close pass along it, through its turns, for the alarms,
    // the cards and the timeline alike.
    let way = route_now::way_ahead(shared, &vessel);
    if !way.is_empty() {
        for s in &mut ships {
            s.set_approach_along(&way);
        }
    }
    let limits = alarms::Limits::from_settings(&shared.settings.view.values);
    let mut alarm = shared.alarms.view(&mut ships, &limits, under_way(&vessel));
    // The anchor watch, with the ships': one card and one sound (anchor.rs).
    let (dropped, radius) = anchor_setting(&shared.settings);
    alarm.anchor = shared.anchor.view(dropped, radius, boat);
    // Raised since the last tick: the watch hasn't caught up yet, and doesn't sound.
    alarm.sounding |= dropped.is_some() && shared.anchor.sounding();
    let unix = clock::real_unix();
    // Crew overboard (mob.rs).
    alarm.mob = shared.mob.view(boat, now, unix);
    alarm.mob_canceled = alarm.mob.is_none() && shared.mob.can_undo(now);
    alarm.sounding |= shared.mob.sounding(now);
    // The countdown timer, in real time; at zero it sounds with the rest (timer.rs).
    let timer = shared.timer.view(unix);
    let timer_sounding = timer.done && !timer.silenced;
    // Only the timer sounding: an alarm clock's sound, not the danger's (below).
    let others = alarm.sounding;
    alarm.sounding |= timer_sounding;
    // The test alarm: as a real one (test_alarm.rs).
    let test = shared.test_alarm.view(unix);
    alarm.test = test.is_some_and(|t| t.sounding);
    alarm.sounding |= alarm.test;
    // What keeps the app running off screen (background.rs).
    let background = background::reasons(
        &shared.settings.view.values,
        &background::Facts {
            mob: alarm.mob.is_some(),
            anchor_set: dropped.is_some(),
            timer_on: timer.running || timer_sounding,
            recording: shared.saved.recording.is_some(),
            testing: test.is_some(),
            charts: chart_manager::chartset_path(&shared.charts).is_some(),
        },
    );
    // A danger close ahead (ahead.rs).
    alarm.sounding |= shared.ahead.sounding;
    alarm.clock_only = timer_sounding && !others && !alarm.test && !shared.ahead.sounding;
    // The sun and moon at the Clock's time, where the boat is ([`advance`] looks).
    let sky = shared.sky.shown();
    // The timeline ahead of now: each ship's ghost then, beside our boat's.
    if shared.clock_offset_s > 0.0 {
        for s in &mut ships {
            s.ghost = s.ahead(shared.clock_offset_s);
        }
    }
    let (sog, cog) = (vessel.fresh_sog(), vessel.fresh_cog());
    let route = route_now::route_view(shared, boat, sog, cog);
    // The values, with the route point's, their lowest and highest (ranges.rs), and the averages
    // the tiles ask for (averages.rs).
    let mut boat_values = shared.vessel.boat_values(now);
    route::add_values(&mut boat_values, &route, sog, cog);
    shared.ranges.fill(&mut boat_values);
    shared.averages.fill(&mut boat_values);
    // In priority order (the list's, ADR-0008 §2).
    let mut connections: Vec<&ConnectionStatus> = shared.connections.values().collect();
    connections.sort_by_key(|c| c.source.rank);
    let source = vessel
        .position
        .as_ref()
        .and_then(|p| connections.iter().find(|c| c.source.id == p.source));
    let position_source = source.map(|c| c.label.as_str());
    let position_signal = match source {
        Some(c) => c.signal.as_ref(),
        None => connections.iter().find_map(|c| c.signal.as_ref()),
    };
    let boat_wifi =
        keys::text(&shared.settings.view.values, keys::CONNECTIONS_BOAT_WIFI).to_string();
    let network = NetworkView {
        wifi: shared.on_wifi.as_ref().map(|w| w.ssids.clone()),
        no_local: shared.on_wifi.as_ref().is_some_and(|w| w.no_local),
        trusted: shared
            .on_wifi
            .as_ref()
            .is_some_and(|w| boat_wifi::trusted(w, &boat_wifi)),
        metered: metered::metered(shared),
        may_download: metered::allowed(shared),
        boat_wifi,
    };
    let no_position = no_position::words(
        vessel.fresh_position().is_some(),
        vessel.position.is_some(),
        &connections,
        network
            .wifi
            .as_ref()
            .and_then(|w| w.first())
            .map_or("", String::as_str),
        network.trusted,
    );
    let trip = route_now::route_trip(shared, boat, sog, cog);
    // The motion the close passes use (vessel::Vessel::ships): only while moving, fresh;
    // along the route while following one.
    let course_ghost = match (boat, &vessel.cog_true_deg, &vessel.sog_knots) {
        _ if !way.is_empty() => route::on_way(&way, shared.clock_offset_s),
        (Some(b), Some(c), Some(s)) if vessel.moving && !c.stale && !s.stale => {
            route::on_course(b, c.value, s.value, shared.clock_offset_s)
        }
        _ => None,
    };
    let map_own_ship = map_ships::own_ship(&vessel);
    let map_ships = map_ships::ships(&ships);
    let state = State {
        boat_values,
        vessel,
        ships,
        map_own_ship,
        map_ships,
        alarm,
        timer,
        background,
        ais_heard: shared.vessel.ais_heard(),
        alarm_test: test,
        sky,
        connections,
        connection_list: links::view(shared),
        network,
        position_source,
        position_signal,
        no_position,
        graph_tick: shared.graphs.tick,
        network_look: LookView {
            active: looking(shared),
            looked: shared.look.looked,
            heard: shared.look.heard.as_ref().map(|h| h.host.clone()),
            data: shared.look.data.clone(),
            firewall_note: cfg!(windows),
        },
        find: find::view(shared),
        notice: &shared.notice,
        charts: chart_manager::view(&shared.charts),
        settings: &shared.settings.view,
        display: &shared.display,
        explain: &shared.explain,
        tide: &shared.tide,
        chart_tide: &shared.chart_tide,
        current: &shared.current,
        current_views: &shared.current_views,
        current_arrows: &shared.current_arrows,
        enlarged: &shared.enlarged,
        weather: &shared.weather.view,
        weather_barbs: &shared.weather.barbs,
        wind_along: &shared.weather.along,
        wind: &shared.weather.wind,
        clock_offset_s: shared.clock_offset_s,
        ghost: trip.ghost,
        course_ghost,
        route_plan: trip.plan,
        ahead: &shared.ahead,
        system: &shared.system,
        route,
        markers: &shared.saved.markers,
        saved_routes: &shared.saved.routes,
        saved_error: &shared.saved.last_error,
        exports_done: shared.saved.exports_done,
        route_unsaved: {
            let v = &shared.settings.view.values;
            let linked = keys::text(v, keys::NAV_ROUTE_SAVED);
            saved::route_unsaved(
                &shared.saved,
                linked,
                &shared.settings.nav.route,
                shared.settings.nav.hazards.len(),
            )
        },
        route_suggested_name: &shared.saved.suggested_name,
        suggested_route: suggest::view(&shared.suggest, &shared.settings.nav.route),
        tracks: &shared.saved.tracks,
        track_recording: shared.saved.recording.as_ref().map(tracks::view),
        tracks_version: shared.saved.tracks_version,
        track_stopped: &shared.saved.track_stopped,
        import: transfer::view(&shared.saved),
        places: &shared.places.view,
        pictures_dir: pictures::pictures_dir(shared.settings.path.as_deref())
            .map(|p| p.to_string_lossy().into_owned()),
        picture_added: &shared.picture_added,
        tap_from_boat: match (boat, &shared.explain) {
            (Some(b), Some(e)) => Some(route::leg(b, [e.lat, e.lon])),
            _ => None,
        },
        wifi: &shared.wifi.view,
        time_zone: &shared.time_zone,
    };
    serde_json::to_string(&state).unwrap_or_else(|e| {
        // The shells keep the state they had.
        log::error!("the state couldn't be written as JSON: {e}");
        String::new()
    })
}

/// The state a shell draws from, as of the moment it's asked for.
#[derive(Debug, Serialize)]
pub(crate) struct State<'a> {
    vessel: vessel::Snapshot,
    /// Our boat's values for the dashboard's tiles (docs/10 §10.12, FR-DAT-011): every number
    /// or text the GPS and instruments send, named, most useful first; SI units.
    boat_values: Vec<vessel::BoatValue>,
    /// Other ships heard by AIS (FR-DAT-010), from the highest connection sending AIS.
    ships: Vec<vessel::ShipView>,
    /// Our boat and the ships as the maps draw them, GeoJSON (map_ships.rs).
    map_own_ship: serde_json::Value,
    map_ships: serde_json::Value,
    /// Ships passing close and rescue beacons: which, and whether to sound (alarms.rs).
    alarm: alarms::AlarmView,
    /// The countdown timer (timer.rs).
    timer: timer::TimerView,
    /// Why the app needs to keep running off screen (background.rs): "mob", "anchor",
    /// "timer", "track", "test", "ships", "beacons", "dangers"; empty, it needn't.
    background: Vec<&'static str>,
    /// AIS has come in since the core started (ships passing close and rescue beacons can warn).
    ais_heard: bool,
    /// The test alarm, while counting down or sounding (test_alarm.rs).
    alarm_test: Option<test_alarm::TestView>,
    /// The sun and moon where the boat is, at the Clock's time (sky.rs); none without a
    /// position.
    sky: Option<sky::SkyView>,
    /// Every connection running or waiting, in priority order (FR-DAT-006).
    connections: Vec<&'a ConnectionStatus>,
    /// The list of connections as set up (ADR-0008 §2), in order: each with its `id` (its
    /// status in `connections` has the same id), `type`, `label`, `on`, and for a network
    /// connection its `host`, `port` and `name`.
    connection_list: Vec<serde_json::Value>,
    /// The Wi-Fi this device is on and the boat's (ADR-0008 §3).
    network: NetworkView,
    /// Which connection the position comes from, in plain words (FR-GPS-010: "the active
    /// source is always visible").
    position_source: Option<&'a str>,
    /// The GPS signal for the chart page's strength bars: the position source's, or while
    /// there's no position yet, the first connection's that reports one (e.g. a USB GPS still
    /// looking for satellites). None when no connection reports it.
    position_signal: Option<&'a connection::Signal>,
    /// Why there's no fresh position, in plain words, for the box in the speed's place
    /// ("Waiting for your boat's Wi-Fi"); null with a fresh position.
    no_position: Option<String>,
    /// Goes up as the graphed values are sampled (graphs.rs): fetch a graph's points again
    /// (`Core::graph_points`) when it changes.
    graph_tick: u64,
    /// The add form's "Listen for a broadcast" switch: listening now, and what it heard.
    network_look: LookView,
    /// Find connections: looking now, and what it found that isn't added yet.
    find: find::FindView,
    /// A brief message for the shell to show and let fade, e.g. "GPS found on USB: ..."
    /// (FR-GPS-009). A new `seq` means a new message.
    notice: &'a Option<Notice>,
    charts: chart_manager::ChartsView,
    settings: &'a user_settings::SettingsView,
    /// Whether the screen itself is dimmed (FR-CHT-005), else the shell dims its picture.
    display: &'a display::DisplayView,
    /// What's charted where the user last tapped (FR-CHT-009); none before the first tap.
    explain: &'a Option<explain::ExplainView>,
    /// The tide at the spot asked about (FR-ENV-001); none unless something is showing it.
    tide: &'a Option<tide::TideView>,
    /// The height added to the chart's soundings (FR-ENV-004); none: they're as charted.
    chart_tide: &'a views::PerView<tide::ChartTide>,
    /// The tidal current at the spot asked about (FR-ENV-002); none unless the card is showing.
    current: &'a Option<current::CurrentView>,
    /// Each dashboard Current tile's place, by its view name.
    current_views: &'a views::PerView<current::CurrentView>,
    /// The map's current arrows are ready, for this time; fetch them with `current_arrows_json`.
    current_arrows: &'a views::PerView<current::ArrowsView>,
    /// How much each chart view enlarges its charts (FR-CHT-011).
    enlarged: &'a views::PerView<enlarged::EnlargedView>,
    /// The wind forecast kept, and a download under way (FR-ENV-003).
    weather: &'a wind::WeatherView,
    /// The map's wind barbs are ready, for this time; fetch them with `weather_barbs_json`.
    weather_barbs: &'a views::PerView<wind::BarbsView>,
    /// The wind along the way is ready (`WindAlong`): fetch it with `wind_along_json`.
    wind_along: &'a Option<wind::AlongView>,
    /// The wind at the spot asked about; none outside the forecast.
    wind: &'a Option<wind::WindView>,
    /// The time slider's offset from now, seconds (FR-UI-013).
    clock_offset_s: f64,
    /// Where the boat is expected at that time, when it's later.
    ghost: Option<route::Ghost>,
    /// Where it will be then holding its course and speed, as the ships' close passes reckon
    /// it; shown instead of `ghost` beside a ship's ghost. None while it isn't moving.
    course_ghost: Option<route::Ghost>,
    /// The trip along the route at the average speed, for the timeline.
    route_plan: Option<route::RoutePlan>,
    /// Dangers in a corridor along the course (FR-NAV-012).
    ahead: &'a ahead::AheadView,
    /// The device and how hard it's working, while diagnostics are on.
    system: &'a Option<system::SystemView>,
    /// The route, and while following, where the boat is on it.
    route: route::RouteView,
    /// The markers dropped (FR-NAV-014), in the order they were.
    markers: &'a [markers::Marker],
    /// The saved routes (ADR-0009), newest first; the route on the chart's is
    /// "nav.route_saved".
    saved_routes: &'a [saved::SavedRoute],
    /// Why saving or opening a route, marker or track last failed, in plain words.
    saved_error: &'a Option<String>,
    /// Exports finished, written or not (`saved::SavedState::exports_done`).
    exports_done: u64,
    /// The route on the chart has changes not saved: never saved, or changed since.
    route_unsaved: bool,
    /// The name offered for it, after `route_suggest_name`.
    route_suggested_name: &'a Option<String>,
    /// A suggested route being made (FR-NAV-015): the values, then the notes on its legs.
    suggested_route: Option<&'a suggest::SuggestView>,
    /// The saved tracks (FR-NAV-005), newest first.
    tracks: &'a [tracks::SavedTrack],
    /// The track being recorded, if one is.
    track_recording: Option<tracks::RecordingView>,
    /// Changes when the tracks drawn on the chart do: fetch `tracks_json` again.
    tracks_version: u64,
    /// What became of the last recording stopped: a new `seq` at each Stop.
    track_stopped: &'a Option<tracks::Stopped>,
    /// A GPX file read for importing: what's in it, to choose from (FR-NAV-007).
    import: Option<&'a transfer::ImportView>,
    /// While the list of places to import from or export to is open: the places and the
    /// showing one's files.
    places: &'a Option<places::PlacesView>,
    /// Where the dashboard's pictures are kept (an Image tile names one there), and the last one
    /// kept, with the file it came from.
    pictures_dir: Option<String>,
    picture_added: &'a Option<pictures::PictureAdded>,
    /// From the boat to the last tapped spot (distance, bearing), when there's a position.
    tap_from_boat: Option<route::Leg>,
    /// Wi-Fi, where the app can set it up (FR-UI-011); none elsewhere.
    wifi: &'a Option<wifi::WifiView>,
    /// The device's time zone, where the app can set it (FR-UI-014); none elsewhere.
    time_zone: &'a Option<timezone::TimeZoneView>,
}

#[derive(Debug, Serialize)]
struct LookView {
    active: bool,
    looked: bool,
    heard: Option<String>,
    data: Vec<&'static str>,
    /// Windows asks whether to allow the app to listen, the first time: say what to choose.
    firewall_note: bool,
}

#[derive(Debug, Serialize)]
struct NetworkView {
    /// The Wi-Fi networks this device is on (usually one); empty: none (a cable, or
    /// offline). Null until known.
    wifi: Option<Vec<String>>,
    /// On neither Wi-Fi nor a cable (Android): mobile data only, or no network.
    no_local: bool,
    /// The boat's Wi-Fi; empty: not set.
    boat_wifi: String,
    /// Network connections may open now.
    trusted: bool,
    /// The internet connection is metered, and whether downloads may use what there is without
    /// asking.
    metered: bool,
    may_download: bool,
}

/// Our boat is moving, with a fresh position (for the ships' alarms).
pub(crate) fn under_way(vessel: &vessel::Snapshot) -> bool {
    vessel.moving && vessel.position.as_ref().is_some_and(|p| !p.stale)
}

/// The anchor set ("anchor.watch"), if any, and the watch's radius in metres.
pub(crate) fn anchor_setting(
    settings: &user_settings::SettingsState,
) -> (Option<anchor::Anchor>, f64) {
    (
        settings.nav.anchor,
        keys::number(&settings.view.values, keys::ANCHOR_RADIUS),
    )
}
