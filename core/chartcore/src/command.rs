//! The commands a shell sends the core, as JSON (`{"cmd": "connect_tcp", ...}`): one list, read
//! by serde and carried out by [`crate::run`].

use serde::Deserialize;

use crate::{boat_net, metered, views, wifi};

/// What a shell can ask the core to do, as JSON: `{"cmd": "connect_tcp", ...}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// Test/development: read NMEA 0183 from a TCP server, e.g. chartsim (the app's --nmea).
    /// Not saved; the boat's own connections are settings ("connections.*"). Replaces the
    /// previous one; reconnects by itself if dropped.
    ConnectTcp {
        host: String,
        port: u16,
    },
    /// A sentence from the device's own GPS (Android's NMEA listener; FR-GPS-001).
    DeviceNmea {
        line: String,
    },
    /// The Wi-Fi networks this device is on now, by name (empty: none), from a shell that can
    /// read them where the core can't (Android, ADR-0008 §3): network connections follow it as
    /// they follow `netsh` or `nmcli` elsewhere. A name the system won't tell (no location
    /// permission) is sent as "": never the boat's, so network connections wait. `no_local`: on
    /// neither Wi-Fi nor a cable, only mobile data or nothing, so they wait too. `own`: its
    /// addresses on the network boat data uses ([`boat_net`]).
    DeviceWifi {
        ssids: Vec<String>,
        #[serde(default)]
        no_local: bool,
        #[serde(default)]
        own: Vec<boat_net::Own>,
    },
    /// What this device's internet connection is, from a shell that can tell (Android): whether
    /// downloads may use it (`metered`).
    DeviceInternet {
        internet: metered::Internet,
    },
    /// Close the `connect_tcp` connection.
    Disconnect,
    /// The add form's "Listen for a broadcast" switch on (ADR-0008 §3): listen for a broadcast
    /// on whatever network this is until switched off, and say who sent it (`network_look`).
    NetworkLook,
    /// ... and off.
    NetworkLookStop,
    /// Settings → Connections → Find connections (ADR-0008 §3, find.rs): for 15 seconds, on
    /// the boat network, look for Signal K servers (FR-DAT-003), an NMEA 0183 broadcast and
    /// gateways; what's found, not added yet, is in the state's `find`. Again: a new look.
    ConnectionsFind,
    /// ... and stop.
    ConnectionsFindStop,
    /// The Wi-Fi this device is on now is the boat's ("connections.boat_wifi").
    BoatWifiTrust,
    /// Add a network connection to the list (ADR-0008 §2): a gateway over TCP from `host`, or
    /// its broadcast over UDP without one. It goes after the other network connections.
    ConnectionAdd {
        host: Option<String>,
        port: u16,
        #[serde(default)]
        name: String,
        /// "signalk" for a Signal K server (FR-DAT-003), "nmea2000" for an NMEA 2000 gateway
        /// (FR-DAT-002); otherwise NMEA 0183. A gateway is over TCP with a host, broadcast
        /// without.
        #[serde(default)]
        kind: Option<String>,
    },
    /// Change a connection in the list: on or off, its address, port or name.
    ConnectionSet {
        id: String,
        on: Option<bool>,
        host: Option<String>,
        port: Option<u16>,
        name: Option<String>,
    },
    /// Move a connection up (-1) or down (+1) the list: higher ones are used first.
    ConnectionMove {
        id: String,
        by: i32,
    },
    ConnectionRemove {
        id: String,
    },
    /// A Signal K server said no to our access request: ask it again (the spec's "until the
    /// user takes some action"), `{"cmd":"connection_ask_again","id":"c1"}`.
    ConnectionAskAgain {
        id: String,
    },
    /// A Signal K server's certificate changed and the user says it's still theirs ("Trust
    /// it", signalk.rs): `{"cmd":"connection_trust_server","id":"c1"}`.
    ConnectionTrustServer {
        id: String,
    },
    /// The sailor acknowledged the dangers-ahead warning (FR-NAV-012): those that may be
    /// (not close and straight ahead) stay ringed but aren't warned about.
    AheadAck,
    /// Silence the alarms sounding now (ships passing close, beacons, the anchor, crew
    /// overboard): they stay shown, and a ship alarms again only after it has been clear (alarms.rs,
    /// anchor.rs).
    AlarmsSilence,
    /// Sound the test alarm in a few seconds (test_alarm.rs); silenced like any alarm.
    AlarmTest,
    /// End the test alarm, counting down or sounding, and nothing else.
    AlarmTestStop,
    /// Crew overboard (FR-NAV-010, mob.rs): mark where the boat is, or last was, and sound the
    /// alarm. Nothing while one is already marked.
    MobMark,
    /// Stop its alarm before it stops by itself, and nothing else: another alarm sounding, behind
    /// this one's card until now, hasn't been seen yet.
    MobSilence,
    /// Cancel it. The mark is kept as a marker, off the chart.
    MobCancel,
    /// Bring back the one just canceled (`alarm.mob_canceled`).
    MobUndo,
    /// Drop the anchor (FR-NAV-011): watch the boat's distance from `lat`, `lon`, or with
    /// neither, from where the boat is now (nothing happens without a fresh position). A new
    /// drop replaces the last.
    AnchorDrop {
        #[serde(default)]
        lat: Option<f64>,
        #[serde(default)]
        lon: Option<f64>,
    },
    /// Raise it: the watch and its alarm stop.
    AnchorRaise,
    /// Move the anchor to where it's thought to be really (nudged by small steps, e.g. ahead of
    /// where the boat was when it was dropped): the same anchor, so its trail and watch carry
    /// on. Nothing happens while not anchored.
    AnchorMove {
        lat: f64,
        lon: f64,
    },
    /// Use `dir` as the charts folder (created if missing). Loads what's installed and
    /// checks for new editions if the last check is over a day old (FR-CUR-001).
    ChartsOpen {
        dir: String,
    },
    /// Set the chart manager's area to a box around a position, by default 25 nm across
    /// (FR-ACQ-013).
    ChartsAreaAround {
        lat: f64,
        lon: f64,
        size_nm: Option<f64>,
    },
    /// Set the chart manager's area to a box, e.g. after dragging its handles.
    ChartsSetArea {
        west: f64,
        south: f64,
        east: f64,
        north: f64,
    },
    /// Check the source's catalogue for new editions now (FR-CUR-002). `once`, here and in the
    /// other downloads: the user said yes to a metered connection, this time (`metered`).
    ChartsRefresh {
        #[serde(default)]
        once: bool,
    },
    /// Download and install the area's missing and out-of-date charts (FR-ACQ-004).
    ChartsGet {
        #[serde(default)]
        once: bool,
    },
    /// Update every installed chart that has an update (FR-CUR-004).
    ChartsUpdateAll {
        #[serde(default)]
        once: bool,
    },
    /// Remove an installed chart (FR-CHM-004).
    ChartsRemove {
        name: String,
    },
    /// Remove the charts mostly in the area, to free space (FR-CHM-004).
    ChartsRemoveArea,
    /// Remove the installed charts with this title (`charts.on_device`; FR-CHM-004).
    ChartsRemoveTitled {
        title: String,
    },
    /// Stop the running chart job (FR-ACQ-006); what's done is kept.
    ChartsCancel,
    /// The shell's map has settled here, for "Download charts?" (`charts.offer`).
    ChartsMapView {
        lat: f64,
        lon: f64,
        zoom: f64,
    },
    /// A chart shows this view of the map: how much it enlarges its charts is in the state's
    /// `enlarged` (FR-CHT-011). Across the date line its longitudes go past 180.
    ChartsEnlarged {
        /// Which chart asks (docs/10 §10.12); the Home chart's if not said.
        #[serde(default = "views::home")]
        view: String,
        /// The view's middle.
        lat: f64,
        lon: f64,
        zoom: f64,
        west: f64,
        south: f64,
        east: f64,
        north: f64,
    },
    ChartsEnlargedClear {
        #[serde(default = "views::home")]
        view: String,
    },
    /// The user answered `charts.offer` (yes or not now): don't ask again near there.
    ChartsOfferDismiss,
    /// Use the settings file at `path` (created if missing; ADR-0006). Until then, settings
    /// read as their defaults and can't be changed.
    SettingsOpen {
        path: String,
    },
    /// Change a setting, e.g. `{"cmd":"settings_set","key":"units.depth","value":"feet"}`. A
    /// value that isn't valid is refused; the reason is in `settings.last_error`.
    SettingsSet {
        key: String,
        value: serde_json::Value,
    },
    /// Put a setting back to its default.
    SettingsReset {
        key: String,
    },
    /// Settings → About is open (on) or closed: sample the device for bug reports while it is
    /// (the state's `system`).
    Diagnostics {
        on: bool,
    },
    /// Save a bug report the shell wrote, beside the settings file in "reports"; where it went
    /// comes as a notice.
    SaveReport {
        text: String,
    },
    /// The route: add a waypoint at the end, insert one before `index` (0-based), move one,
    /// delete one, or clear them all; refused while following.
    RouteAdd {
        lat: f64,
        lon: f64,
    },
    RouteInsert {
        index: usize,
        lat: f64,
        lon: f64,
    },
    RouteMove {
        index: usize,
        lat: f64,
        lon: f64,
    },
    RouteDelete {
        index: usize,
    },
    RouteClear,
    /// When the trip along the route leaves (the timeline, FR-UI-013), unix seconds.
    RouteLeave {
        unix: f64,
    },
    /// Follow the route (it can't be edited then), or stop.
    RouteFollow {
        on: bool,
    },
    /// Save the route on the chart (ADR-0009). With a `name` (Save as, or the first Save): as a
    /// new file with that name; without: over its saved file, or as a new one named from its
    /// ends and the date. `utc_offset_min`: the device's offset from UTC, for the local date.
    RouteSave {
        utc_offset_min: i32,
        #[serde(default)]
        name: Option<String>,
    },
    /// Put a name for the route on the chart in the state's `route_suggested_name`, to offer
    /// before saving it under a name.
    RouteSuggestName {
        utc_offset_min: i32,
    },
    /// A suggested route (FR-NAV-015) to the place [lat, lon], from the boat (`from_boat`) or
    /// from the route's last route point: shows the values it will use (`suggested_route`).
    SuggestRouteOpen {
        from_boat: bool,
        lat: f64,
        lon: f64,
    },
    /// Work it out with these values (metres; the margin from dangers where there's room)
    /// and put it on the chart as the route.
    SuggestRoutePlan {
        safety_depth: f64,
        mast_height: f64,
        margin_m: f64,
        avoid_lanes: bool,
    },
    /// "Change values": the route as it was before, the values shown again.
    SuggestRouteChange,
    /// Done with it: the route on the chart stays.
    SuggestRouteClose,
    /// A hazard on the route checked by the sailor ("Ack"): its mark goes (hazards.rs).
    RouteHazardAck {
        id: u32,
    },
    /// Open a saved route (by its `id` in `saved_routes`) in place of the route on the chart.
    RouteOpen {
        id: String,
    },
    RouteSavedRename {
        id: String,
        name: String,
    },
    RouteSavedDelete {
        id: String,
    },
    /// Start recording a track (FR-NAV-005), from the boat's position.
    TrackStart,
    /// Stop recording and save the track; `utc_offset_min` as for `RouteSave`.
    TrackStop {
        utc_offset_min: i32,
    },
    /// Draw a saved track (by its `id` in `tracks`) on the chart, or stop drawing it.
    TrackShow {
        id: String,
        on: bool,
    },
    TrackRename {
        id: String,
        name: String,
    },
    TrackDelete {
        id: String,
    },
    /// Read a GPX file (`path`, picked by the user) to import, and show what's in it in the
    /// state's `import` (FR-NAV-007).
    ImportRead {
        path: String,
    },
    /// Add from the file read: the routes, tracks and waypoints (as markers, where there isn't
    /// one already) at these indexes in `import`. `utc_offset_min` as for `RouteSave`.
    ImportAdd {
        #[serde(default)]
        routes: Vec<usize>,
        #[serde(default)]
        tracks: Vec<usize>,
        #[serde(default)]
        markers: Vec<usize>,
        utc_offset_min: i32,
    },
    /// Put the file read away, adding nothing.
    ImportClose,
    /// Write the saved routes and tracks with these ids, and the markers at these indexes, into
    /// one GPX file at `path` (FR-NAV-007).
    Export {
        path: String,
        #[serde(default)]
        routes: Vec<String>,
        #[serde(default)]
        tracks: Vec<String>,
        #[serde(default)]
        markers: Vec<usize>,
        /// Or dashboards, as the shell keeps them: written to a dashboards file instead
        /// (settings::dashfile).
        #[serde(default)]
        dashboards: Vec<serde_json::Value>,
    },
    /// The countdown timer (timer.rs): its length (stopped and full again), start, pause, back
    /// to its length.
    TimerSet {
        seconds: f64,
    },
    TimerStart,
    TimerPause,
    TimerReset,
    /// A value's lowest and highest start again from its next value (ranges.rs).
    ValueRangeReset {
        path: String,
    },
    /// Keep a picture for the dashboard (an Image tile's, a background), copied from `path` into
    /// the pictures folder (pictures.rs); the state's `picture_added` says its name.
    PictureAdd {
        path: String,
    },
    /// The list of places to import from and export to is open (on) or closed, where there's
    /// no Save/Open dialog (ADR-0009 §4; places.rs). `home`: the top of this device's place (the
    /// user's home); `folder`: where it opens (setting "files.folder"). Closing it unmounts the
    /// drives the app mounted.
    PlacesWatch {
        on: bool,
        #[serde(default)]
        home: Option<String>,
        #[serde(default)]
        folder: Option<String>,
    },
    /// Show a place's folders and GPX files: "device", or a drive's id from the state's `places`.
    PlaceOpen {
        id: String,
    },
    /// Into a folder of the one showing (its name), or up one ("..").
    PlaceFolder {
        into: String,
    },
    /// As `Export`, into the place showing, as `name` (made unique there).
    PlaceExport {
        name: String,
        #[serde(default)]
        routes: Vec<String>,
        #[serde(default)]
        tracks: Vec<String>,
        #[serde(default)]
        markers: Vec<usize>,
        #[serde(default)]
        dashboards: Vec<serde_json::Value>,
    },
    /// Drop a marker at the boat's position (FR-NAV-014), from its GPS; none without one.
    MarkerAtBoat,
    /// Drop a marker with `icon` (one of markers::ICONS) and `name` (none: what it marks) at a
    /// spot tapped, or where the boat was when its card's Drop marker was pressed.
    MarkerAdd {
        lat: f64,
        lon: f64,
        icon: String,
        #[serde(default)]
        name: String,
    },
    /// Delete the marker at `index` in the state's `markers`. In each marker command, `at` is
    /// that marker's `at_unix`, so a list changed since the app read it can't send the command to
    /// another marker (markers.rs, `find`).
    MarkerDelete {
        index: usize,
        #[serde(default)]
        at: Option<f64>,
    },
    /// Show the marker at `index` on the chart, or clear it from the chart (it's kept).
    MarkerShow {
        index: usize,
        #[serde(default)]
        at: Option<f64>,
        shown: bool,
    },
    /// Name the marker at `index` (nothing typed: what it marks, "Fish"; FR-NAV-014).
    MarkerRename {
        index: usize,
        #[serde(default)]
        at: Option<f64>,
        name: String,
    },
    /// Explain what's charted within `radius_m` metres of a tapped position, as the map
    /// shows it at `zoom` (FR-CHT-009). The answer comes in the state's `explain`. With `from`
    /// and `to` (the fields as in `tide_at`), the tide there too, in `tide`.
    ExplainAt {
        lat: f64,
        lon: f64,
        zoom: f64,
        radius_m: f64,
        station: Option<String>,
        station_m: Option<f64>,
        from: Option<f64>,
        to: Option<f64>,
    },
    /// The tide at the spot last explained, again (FR-ENV-001): for `station` or else the nearest,
    /// a station within `station_m` metres being the one tapped, the height now and the curve
    /// from `from` to `to` (unix seconds; the shell knows where the local day starts). Used to
    /// switch station and as time moves on. The answer is in the state's `tide`.
    TideAt {
        lat: f64,
        lon: f64,
        station: Option<String>,
        station_m: Option<f64>,
        from: f64,
        to: f64,
    },
    /// Nothing is showing the tide any more.
    TideClear,
    /// The tidal current at a spot (FR-ENV-002): the place within `reach_m` metres, its speed now
    /// and the curve from `from` to `to` (unix seconds). Ask again as the time moves on. The
    /// answer is in the state's `current`.
    CurrentAt {
        lat: f64,
        lon: f64,
        reach_m: f64,
        from: f64,
        to: f64,
    },
    /// The current card is closed.
    CurrentClear,
    /// A dashboard's Current tile: the place nearest the spot within reach, its curve from
    /// `from` to `to`; the answer is the state's `current_views[view]`.
    CurrentView {
        view: String,
        lat: f64,
        lon: f64,
        reach_m: f64,
        from: f64,
        to: f64,
    },
    /// The map shows the current arrows for this box (FR-ENV-002); ask again as the view or the
    /// time moves on. The state's `current_arrows` says when they are ready.
    CurrentsMap {
        /// Which chart asks (docs/10 §10.12); the Home chart's if not said.
        #[serde(default = "views::home")]
        view: String,
        west: f64,
        south: f64,
        east: f64,
        north: f64,
    },
    /// The map shows no current arrows.
    CurrentsMapClear {
        #[serde(default = "views::home")]
        view: String,
    },
    /// Download the wind forecast (NOAA GFS) for the area around this view (FR-ENV-003,
    /// ADR-0010); it replaces the one kept. The state's `weather` shows how it's going.
    WeatherDownload {
        west: f64,
        south: f64,
        east: f64,
        north: f64,
        #[serde(default)]
        once: bool,
    },
    /// Stop downloading; the forecast kept stays.
    WeatherCancel,
    /// The map shows wind barbs for this box at this zoom, at the time shown; ask again as the
    /// view or the time moves on. The state's `weather_barbs` says when they are ready.
    WeatherMap {
        #[serde(default = "views::home")]
        view: String,
        west: f64,
        south: f64,
        east: f64,
        north: f64,
        zoom: f64,
    },
    /// The map shows no wind barbs.
    WeatherMapClear {
        #[serde(default = "views::home")]
        view: String,
    },
    /// The wind at a spot at the time shown, in the state's `wind`; ask again as the time moves.
    /// With `at` (unix seconds), at that time instead: a route point's arrival.
    WindAt {
        lat: f64,
        lon: f64,
        #[serde(default)]
        at: Option<f64>,
    },
    /// The wind where the boat will be, every 5 minutes from now to the end of the forecast, for
    /// the timeline: along the route at the average speed if there is one, to its last route
    /// point, else on its course line while it moves, else at the boat, else at `lat`, `lon`
    /// (the map's middle). Ready as the state's `wind_along` says; fetch with `wind_along_json`.
    WindAlong {
        lat: f64,
        lon: f64,
    },
    /// Nothing is showing the wind at a spot.
    WindClear,
    /// Show the time `seconds` from now (the time slider, FR-UI-013): every calculated value
    /// follows; alarms and logs don't. 0 is now.
    ClockShift {
        seconds: f64,
    },
    /// The chart is showing soundings with the tide around here (FR-ENV-004), using `station` or
    /// else the nearest. The answer is in the state's `chart_tide`. Ask again as the view or the
    /// time moves on.
    TideChart {
        #[serde(default = "views::home")]
        view: String,
        lat: f64,
        lon: f64,
        station: Option<String>,
        /// A tide tile's question: rising or falling, the next high or low, the curve over
        /// `before_h` hours back to `after_h` ahead (6 and 12 unless said).
        #[serde(default)]
        detail: bool,
        before_h: Option<f64>,
        after_h: Option<f64>,
        /// The chart's view, MapLibre's zoom and its box: with them the answer says whether any
        /// purple depths are in view (`depths_shown`).
        zoom: Option<f64>,
        west: Option<f64>,
        south: Option<f64>,
        east: Option<f64>,
        north: Option<f64>,
    },
    /// The chart's soundings are as charted again.
    TideChartClear {
        #[serde(default = "views::home")]
        view: String,
    },
    /// A chart is gone (a dashboard closed, docs/10 §10.12): forget its view's answers.
    ViewClose {
        view: String,
    },
    /// Change the device's time zone (FR-UI-014), e.g. "America/Los_Angeles". The state's
    /// `time_zone` says how it went.
    TimeZoneSet {
        zone: String,
    },
    /// The Wi-Fi page is open (on) or closed: look for networks while it is (FR-UI-011).
    WifiWatch {
        on: bool,
    },
    /// Look for networks now.
    WifiScan,
    /// Join a network: a saved one or an open one without a password, else with it.
    WifiConnect {
        ssid: String,
        password: Option<wifi::Secret>,
    },
    /// Forget a saved network and its password.
    WifiForget {
        ssid: String,
    },
    /// Wi-Fi on or off.
    WifiEnable {
        on: bool,
    },
    /// Tests only: a command that panics, as one with a bug would.
    #[cfg(test)]
    TestPanic,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_commands_read_with_or_without_the_drop_time() {
        let with: Command =
            serde_json::from_str(r#"{"cmd":"marker_delete","index":2,"at":1765800000.5}"#).unwrap();
        assert_eq!(
            with,
            Command::MarkerDelete {
                index: 2,
                at: Some(1765800000.5)
            }
        );
        let without: Command =
            serde_json::from_str(r#"{"cmd":"marker_show","index":0,"shown":false}"#).unwrap();
        assert_eq!(
            without,
            Command::MarkerShow {
                index: 0,
                at: None,
                shown: false
            }
        );
    }
}
