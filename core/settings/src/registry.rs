//! The registry: every setting the app has, declared once (ADR-0006 §1).
//!
//! Adding a setting: add a `Def` here with `since: SCHEMA` (raise `SCHEMA` only when an existing
//! key is renamed, removed or changes meaning, and add a migration for it). Never reuse a key.
//! Values are stored in canonical units (metres, m/s, degrees true); display units are settings
//! themselves.

use serde::Serialize;

/// Who a setting describes, and so where it applies and travels (ADR-0006 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// The person: travels with them to any boat or device.
    User,
    /// The vessel: kept with the boat's profile, and exported with it.
    Boat,
    /// This screen only.
    Device,
}

/// What kind of value, and its limits. The shells pick the control from this (a stepper for
/// a number, a list for a choice) and the core validates against it.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    /// A number in a canonical `unit` ("m", "m/s", "deg"), from `min` to `max`, edited in `step`s.
    Number {
        unit: &'static str,
        min: f64,
        max: f64,
        step: f64,
    },
    /// One of a fixed list of stable ids (shells translate them into words).
    Choice {
        choices: &'static [&'static str],
    },
    Bool,
    Text {
        max_len: usize,
    },
    /// A list of objects, each checked as an `item` (a JSON array). Edited by the core's own
    /// commands, not by a generic control.
    List {
        item: Item,
        max_items: usize,
    },
    /// An object of names (1 to [`MAX_MAP_NAME`] characters) to values, each checked as an
    /// `entry`. Kept by the shells for themselves, not shown as a setting.
    Map {
        entry: Entry,
        max_entries: usize,
    },
}

/// What a [`Kind::Map`] holds under each name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Entry {
    /// Where a chart was looking, as the shell writes it ("lat,lon,zoom,follow"): text of at
    /// most 200 characters.
    View,
    /// A grid cell, `[x, y]`: whole numbers from 0 to 1000.
    Cell,
}

/// The longest name in a [`Kind::Map`]: a view's name holds a dashboard's id and a tile's.
pub const MAX_MAP_NAME: usize = 64;

/// What a list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Item {
    /// A data connection (ADR-0008 §2), see [`invalid_connection`].
    Connection,
    /// A dashboard (docs/10 §10.6, §10.12), see `invalid_dashboard`.
    Dashboard,
}

/// A default value. (A `serde_json::Value` can't be built in a `static`.)
#[derive(Debug, Clone, Copy)]
pub enum Lit {
    Number(f64),
    Text(&'static str),
    Bool(bool),
    /// JSON text, for a list or a map.
    Json(&'static str),
}

impl Lit {
    pub fn to_value(self) -> serde_json::Value {
        match self {
            Lit::Number(n) => serde_json::json!(n),
            Lit::Text(s) => serde_json::json!(s),
            Lit::Bool(b) => serde_json::json!(b),
            // The registry's own text: the test below checks it parses.
            Lit::Json(s) => serde_json::from_str(s).unwrap_or(serde_json::Value::Null),
        }
    }
}

/// Written as the value itself (a list as a list, not as its text).
impl Serialize for Lit {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(s)
    }
}

/// One setting.
#[derive(Debug, Clone, Serialize)]
pub struct Def {
    /// Stable, dotted, never reused for a different meaning.
    pub key: &'static str,
    pub scope: Scope,
    #[serde(flatten)]
    pub kind: Kind,
    pub default: Lit,
    /// Shown only under Advanced (NFR-USE-005).
    pub advanced: bool,
    /// The settings schema version that added it.
    pub since: u32,
}

pub static REGISTRY: &[Def] = &[
    // The shallowest water the boat should be in: the chart's safety contour follows it
    // (FR-CHT, S-52's safety contour). Per boat, because it depends on the draft.
    Def {
        key: "boat.safety_depth",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "m",
            min: 0.0,
            max: 200.0,
            step: 0.5,
        },
        default: Lit::Number(5.0),
        advanced: false,
        since: 1,
    },
    // From the water to the top of the mast, antennas and lights included: the look-ahead
    // warns of bridges and power lines lower than this plus a margin, and a tap on one says
    // whether the mast fits. 0: not set (no warnings; a motorboat needs none).
    Def {
        key: "boat.mast_height",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "m",
            min: 0.0,
            max: 60.0,
            step: 0.5,
        },
        default: Lit::Number(0.0),
        advanced: false,
        since: 1,
    },
    // Planning figures for estimates: the boat's usual speed and the fuel it burns an hour at
    // that speed. Static values, used only for the route's time and fuel before following;
    // once following, the actual speed gives the times. Fuel 0: not set (no fuel).
    Def {
        key: "boat.cruise_speed",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "kn",
            min: 0.5,
            max: 60.0,
            step: 0.5,
        },
        default: Lit::Number(5.0),
        advanced: false,
        since: 1,
    },
    // Litres an hour, shown in gallons or liters by "units.fuel".
    Def {
        key: "boat.fuel_per_hour",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "L/h",
            min: 0.0,
            max: 500.0,
            step: 0.5,
        },
        default: Lit::Number(0.0),
        advanced: false,
        since: 1,
    },
    // Dangers ahead (FR-NAV-012): watch a corridor along the course, this many minutes ahead
    // at the boat's speed, this wide either side of the course line.
    Def {
        key: "boat.look_ahead",
        scope: Scope::Boat,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 1,
    },
    Def {
        key: "boat.look_ahead_minutes",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "min",
            min: 2.0,
            max: 60.0,
            step: 1.0,
        },
        default: Lit::Number(12.0),
        advanced: true,
        since: 1,
    },
    // Next to Look ahead: the list's order is the order Settings shows.
    Def {
        key: "boat.look_ahead_width",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "m",
            min: 10.0,
            max: 1000.0,
            step: 10.0,
        },
        default: Lit::Number(100.0),
        advanced: true,
        since: 1,
    },
    // A track's points (FR-NAV-005): one each time the boat has moved this far from the last.
    // Closer: a finer track and bigger files.
    Def {
        key: "boat.track_spacing",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "m",
            min: 5.0,
            max: 500.0,
            step: 5.0,
        },
        default: Lit::Number(20.0),
        advanced: true,
        since: 2,
    },
    // Display units: the person's preference, on any boat.
    Def {
        key: "units.depth",
        scope: Scope::User,
        kind: Kind::Choice {
            choices: &["metres", "feet", "fathoms"],
        },
        default: Lit::Text("metres"),
        advanced: false,
        since: 1,
    },
    // Connections (FR-DAT, FR-GPS). A USB GPS is used by itself (FR-GPS-009); this screen's
    // own setting, since the GPS is plugged into it.
    Def {
        key: "connections.usb_gps",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 1,
    },
    // gpsd on this computer (FR-GPS-008): read unless turned off on the connections page; a
    // USB GPS it has is left to it either way.
    Def {
        key: "connections.gpsd",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // This device's own GPS (Android, FR-GPS-001): used unless turned off on the connections
    // page; this device's own setting.
    Def {
        key: "connections.device_gps",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // Every connection, in priority order (ADR-0008 §2, FR-GPS-010): for each kind of data,
    // the highest one sending it is used. The boat network's connections (NMEA 0183 over TCP
    // or UDP broadcast) are added by the user; the USB GPS and gpsd are always there, as places
    // in the order. Replaced connections.network, _host, _port and connections.udp (schema 2).
    Def {
        key: "connections.list",
        scope: Scope::Boat,
        kind: Kind::List {
            item: Item::Connection,
            max_items: 16,
        },
        default: Lit::Json(r#"[{"type":"usb_gps"},{"type":"gpsd"}]"#),
        advanced: false,
        since: 2,
    },
    // Dashboards (docs/10 §10.6, §10.12, FR-DAT-011): the boat's; each keeps its tiles as arranged at a grid size, a layout per size. Empty: the
    // app shows a Default one made for the screen, saved here once it's changed.
    Def {
        key: "dashboards.list",
        scope: Scope::Boat,
        kind: Kind::List {
            item: Item::Dashboard,
            max_items: 20,
        },
        default: Lit::Json("[]"),
        advanced: false,
        since: 2,
    },
    // Which dashboard this screen showed last (its id), to open on it again.
    Def {
        key: "dashboards.shown",
        scope: Scope::Device,
        kind: Kind::Text { max_len: 16 },
        default: Lit::Text(""),
        advanced: false,
        since: 2,
    },
    // What a dashboard tile was set up with, by the value it shows ({"tanks.fuel.0.currentLevel":
    // {"label", "side", "level"}}): asked when a tile is set up and kept here, so the next tile for
    // the same value starts with the same answers. Not in the boat's settings page: a boat may have
    // no source for the value.
    Def {
        key: "dashboards.remembered",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 20_000 },
        default: Lit::Text("{}"),
        advanced: false,
        since: 2,
    },
    // The anchor watch (FR-NAV-011): where the anchor was dropped, JSON {"lat", "lon", "since"
    // (unix s)}, or empty while not anchored. The boat's, and kept here so a restart (a power cut at night) keeps watching. Set by the
    // anchor tile, not on the Settings page.
    Def {
        key: "anchor.watch",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 200 },
        default: Lit::Text(""),
        advanced: false,
        since: 2,
    },
    // Crew overboard (FR-NAV-010): where and when, JSON {"at": [lat, lon], "since" (unix s),
    // "position_age_s"}, or empty. Kept here so a restart in the middle of it still has the mark.
    Def {
        key: "mob.mark",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 200 },
        default: Lit::Text(""),
        advanced: false,
        since: 4,
    },
    // How far the boat may get from the anchor before the alarm sounds; set up on the anchor
    // tile, in edit mode.
    Def {
        key: "anchor.radius",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "m",
            min: 5.0,
            max: 2000.0,
            step: 1.0,
        },
        // About 100 ft.
        default: Lit::Number(30.0),
        advanced: false,
        since: 2,
    },
    // Where each chart tile on this screen was looking: {view name: "lat,lon,zoom,follow"}, as
    // "map.last_view" is the Home chart's.
    Def {
        key: "dashboards.views",
        scope: Scope::Device,
        kind: Kind::Map {
            entry: Entry::View,
            max_entries: 200,
        },
        default: Lit::Json("{}"),
        advanced: false,
        since: 4,
    },
    // Where this screen looks at each dashboard bigger than it, {"<dashboard id>": [x, y]}, the
    // cell at its top left: a dashboard isn't scaled down; the user moves a box over a picture
    // of it instead. This screen's, as the views are.
    Def {
        key: "dashboards.offsets",
        scope: Scope::Device,
        kind: Kind::Map {
            entry: Entry::Cell,
            max_entries: 100,
        },
        default: Lit::Json("{}"),
        advanced: false,
        since: 4,
    },
    // The dashboard's list of values also shows each one's Signal K name (its path), for those
    // who know them. A switch on the list itself.
    Def {
        key: "dashboards.signalk_names",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 2,
    },
    // The boat's Wi-Fi, by name (ADR-0008 §3, FR-DAT-013): network connections open only on
    // it, or with no Wi-Fi at all (a cable). Empty: not set yet. SSIDs are up to 32 bytes.
    Def {
        key: "connections.boat_wifi",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 32 },
        default: Lit::Text(""),
        advanced: false,
        since: 2,
    },
    // "Are you on your boat's Wi-Fi now?" has been answered (asked once, after the first-run
    // notice, when on Wi-Fi).
    Def {
        key: "connections.boat_wifi_asked",
        scope: Scope::Boat,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 2,
    },
    // Charts and forecasts may download over a metered connection, such as mobile data
    // (FR-ACQ-006). This device's, in Connections: Android's mobile data and hotspots with a
    // limit; the desktop's a connection Windows or NetworkManager calls metered. Never for boat
    // data.
    Def {
        key: "downloads.metered",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 2,
    },
    // Day, dusk or night colours (FR-CHT-005). The boat's.
    Def {
        key: "display.palette",
        scope: Scope::Boat,
        kind: Kind::Choice {
            choices: &["day", "dusk", "night"],
        },
        default: Lit::Text("day"),
        advanced: false,
        since: 1,
    },
    // Dark mode, as Android's: the app's own screens dark while the colors are Day, the chart
    // left in its day colors. "system" follows Windows' own setting (the Pi has none to follow:
    // light). This screen's. Android keeps its own on the phone.
    Def {
        key: "display.dark_mode",
        scope: Scope::Device,
        kind: Kind::Choice {
            choices: &["system", "light", "dark"],
        },
        default: Lit::Text("system"),
        advanced: false,
        since: 2,
    },
    // The screen kept on while the chart or a dashboard is in front, as a video player keeps it,
    // on battery too (the user's power plan rules once it's behind). Windows only: the Pi's
    // kiosk never blanks. Android's keeps its own rule: only while charging (FR-GPS-003).
    Def {
        key: "display.keep_screen_on",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // The chart page's + and − buttons, as Android's: a mouse wheel or a pinch zooms too. This
    // screen's: a touch screen at the helm may want them, a laptop not. (A dashboard's chart has
    // its own choice.)
    Def {
        key: "display.zoom_buttons",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // This screen's brightness, in percent. Down to 10 %: nearly off at night, never black.
    Def {
        key: "display.brightness",
        scope: Scope::Device,
        kind: Kind::Number {
            unit: "%",
            min: 10.0,
            max: 100.0,
            step: 10.0,
        },
        default: Lit::Number(100.0),
        advanced: false,
        since: 1,
    },
    // The map's zoom level in the corner of the chart: to see it, and to have it in screenshots
    // for bug reports. This screen's; Advanced, as "zoom 9.0" means nothing to most sailors.
    Def {
        key: "display.show_zoom",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: true,
        since: 1,
    },
    // Which way is up on the chart while it follows the boat (FR-CHT-004): north, or the
    // course over ground. Chosen with the buttons on the chart, not in Settings; this
    // screen's, as each screen may be turned its own way.
    Def {
        key: "map.orientation",
        scope: Scope::Device,
        kind: Kind::Choice {
            choices: &["north_up", "course_up"],
        },
        default: Lit::Text("north_up"),
        advanced: false,
        since: 1,
    },
    // The time slider goes back to now after this long without a touch (FR-UI-013), so nobody
    // is left looking at another time.
    Def {
        key: "display.time_return_minutes",
        scope: Scope::Device,
        kind: Kind::Number {
            unit: "min",
            min: 1.0,
            max: 60.0,
            step: 1.0,
        },
        default: Lit::Number(5.0),
        advanced: true,
        since: 1,
    },
    // The tides layer: tide stations on the chart (FR-ENV-001), off by default. Turned on with
    // the Layers button on the chart, not in Settings; this screen's.
    Def {
        key: "map.tides",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 1,
    },
    // Other ships from AIS on the chart (FR-DAT-010, ADR-0008 §6): on by default, turned off with
    // the Layers button like the tides; this screen's.
    Def {
        key: "map.ais",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // Ships passing close (FR-DAT-010, ADR-0008 §6): warn while under way when a ship will pass
    // within this distance in this many minutes, both holding course and speed (CPA, TCPA). The
    // boat's.
    Def {
        key: "alarms.ships",
        scope: Scope::Boat,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    Def {
        key: "alarms.ships_distance",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "m",
            min: 50.0,
            max: 5556.0,
            step: 92.6,
        },
        // Half a nautical mile.
        default: Lit::Number(926.0),
        advanced: false,
        since: 2,
    },
    Def {
        key: "alarms.ships_minutes",
        scope: Scope::Boat,
        kind: Kind::Number {
            unit: "min",
            min: 1.0,
            max: 60.0,
            step: 1.0,
        },
        default: Lit::Number(12.0),
        advanced: false,
        since: 2,
    },
    // Rescue beacons heard by AIS (AIS-SART, MOB devices, EPIRBs; FR-DAT-010): warned of
    // whenever heard, moving or not; a switch of their own, like the ships'.
    Def {
        key: "alarms.beacons",
        scope: Scope::Boat,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // Alarms on this device: ships passing close, rescue beacons and dangers ahead work only
    // with this on; on Android it also lets the app keep running off screen for them (chartcore
    // background.rs). Off, they don't exist on this device. The anchor alarm and the timer,
    // turned on elsewhere, aren't affected.
    Def {
        key: "alarms.on",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // Alarms sound on this screen (a screen in a cabin may be kept quiet); they show either way.
    // Not on Android, where "alarms.on" says it all.
    Def {
        key: "alarms.sound",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // The currents layer: tidal current stations on the chart (FR-ENV-002), off by default, with
    // the Layers button like the tides.
    Def {
        key: "map.currents",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 1,
    },
    // The wind layer: barbs from the wind forecast kept (FR-ENV-003, ADR-0010), off by default,
    // with the Layers button.
    Def {
        key: "map.wind",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 2,
    },
    // Whether the wind is drawn while its layer is on (the colors are turned on and off often
    // while thinking about the wind): the switch on the wind's key.
    Def {
        key: "map.wind_drawn",
        scope: Scope::Device,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 2,
    },
    // Which forecast the wind is from: "hrrr", recommended, HRRR where it covers and for the
    // hours it has with GFS elsewhere and after; or "gfs" alone. "best" is read as "hrrr", from
    // older settings files. Chosen from the wind's box.
    Def {
        key: "map.wind_model",
        scope: Scope::Device,
        kind: Kind::Choice {
            choices: &["best", "hrrr", "gfs"],
        },
        default: Lit::Text("hrrr"),
        advanced: false,
        since: 2,
    },
    // How the wind is drawn: "colors", the speed as colors with arrows the way it blows (the
    // default; the chart goes plain under them); "colors_barbs", the colors with barbs; "barbs",
    // barbs alone as GRIB viewers draw them. "off", from older settings files, is read as
    // "colors": map.wind_drawn is the switch. Chosen on the chart, from the wind's key.
    Def {
        key: "map.wind_style",
        scope: Scope::Device,
        kind: Kind::Choice {
            choices: &["colors", "colors_barbs", "barbs", "off"],
        },
        default: Lit::Text("colors"),
        advanced: false,
        since: 2,
    },
    // Which first-run step this device is at (FR-UI-008, the desktop; Android keeps its own): 1
    // to 3, 0 when done or for an install from before the steps (0.5.0). A new install is set to
    // 1 by the shell, before anything else.
    Def {
        key: "app.setup_step",
        scope: Scope::Device,
        kind: Kind::Number {
            unit: "",
            min: 0.0,
            max: 9.0,
            step: 1.0,
        },
        default: Lit::Number(0.0),
        advanced: true,
        since: 2,
    },
    // What the chart's speed strip shows, on this device: ids in order, comma-separated
    // ("speed,depth"); empty: the shell's own choice. The desktop's; Android keeps its own in its
    // preferences.
    Def {
        key: "chart.strip",
        scope: Scope::Device,
        kind: Kind::Text { max_len: 200 },
        default: Lit::Text(""),
        advanced: true,
        since: 2,
    },
    // The first-run notice (FR-UI-008) was read and accepted, by this person.
    Def {
        key: "app.notice_accepted",
        scope: Scope::User,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 1,
    },
    Def {
        key: "nav.route",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 100_000 },
        default: Lit::Text(""),
        advanced: false,
        since: 1,
    },
    // The route's hazards to verify (FR-NAV-015; chartcore hazards.rs): a JSON list [{id, lat,
    // lon, title, reason, reach_m}], part of the route: saved in its file, marked on it until
    // acknowledged. Empty: none.
    Def {
        key: "nav.route_hazards",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 100_000 },
        default: Lit::Text(""),
        advanced: false,
        since: 2,
    },
    // When the trip along the route leaves, unix seconds; empty: now (FR-UI-013). Moved on the
    // timeline, not here.
    Def {
        key: "nav.route_leave",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 32 },
        default: Lit::Text(""),
        advanced: false,
        since: 1,
    },
    // The saved route (its file in saved/routes, without ".gpx") the route on the chart came
    // from or was saved to; saving again updates it (ADR-0009). Empty: a new route.
    Def {
        key: "nav.route_saved",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 300 },
        default: Lit::Text(""),
        advanced: false,
        since: 2,
    },
    // Markers dropped (FR-NAV-014), a JSON list of {lat, lon, at_unix, icon}, from before they
    // moved to saved/markers.gpx (ADR-0009): read once to move them, then emptied.
    Def {
        key: "nav.markers",
        scope: Scope::Boat,
        kind: Kind::Text { max_len: 100_000 },
        default: Lit::Text(""),
        advanced: false,
        since: 2,
    },
    // Whether a suggested route stays out of shipping lanes, as last planned (FR-NAV-015).
    // Chosen in the dialog before each one, not here.
    Def {
        key: "nav.route_avoid_lanes",
        scope: Scope::Boat,
        kind: Kind::Bool,
        default: Lit::Bool(true),
        advanced: false,
        since: 4,
    },
    Def {
        key: "nav.route_following",
        scope: Scope::Boat,
        kind: Kind::Bool,
        default: Lit::Bool(false),
        advanced: false,
        since: 1,
    },
    // The folder files are imported from and exported to (ADR-0009 §4): shown on the Storage
    // page with Change, and the last one used. Empty: Documents/OpenWater.
    Def {
        key: "files.folder",
        scope: Scope::Device,
        kind: Kind::Text { max_len: 1000 },
        default: Lit::Text(""),
        advanced: false,
        since: 2,
    },
    Def {
        key: "map.last_view",
        scope: Scope::Device,
        kind: Kind::Text { max_len: 64 },
        default: Lit::Text(""),
        advanced: false,
        since: 1,
    },
    Def {
        key: "units.fuel",
        scope: Scope::User,
        kind: Kind::Choice {
            choices: &["gallons", "liters"],
        },
        default: Lit::Text("gallons"),
        advanced: false,
        since: 1,
    },
    // Temperatures on the dashboard; engine pressures go with it (psi with Fahrenheit, bar with
    // Celsius).
    Def {
        key: "units.temperature",
        scope: Scope::User,
        kind: Kind::Choice {
            choices: &["fahrenheit", "celsius"],
        },
        default: Lit::Text("fahrenheit"),
        advanced: false,
        since: 2,
    },
    // The barometer. Sailors read hPa whatever their temperature is in, so it has its own unit;
    // "with_temperature": inHg with Fahrenheit, hPa with Celsius.
    Def {
        key: "units.pressure",
        scope: Scope::User,
        kind: Kind::Choice {
            choices: &["with_temperature", "hpa", "inhg", "mmhg"],
        },
        default: Lit::Text("with_temperature"),
        advanced: false,
        since: 4,
    },
    // Times of day everywhere: as this device shows them (its regional settings), 24-hour
    // (14:30) or 12-hour (2:30 PM).
    Def {
        key: "units.time",
        scope: Scope::User,
        kind: Kind::Choice {
            choices: &["device", "24h", "12h"],
        },
        default: Lit::Text("device"),
        advanced: false,
        since: 2,
    },
    Def {
        key: "units.speed",
        scope: Scope::User,
        kind: Kind::Choice {
            choices: &["knots", "kmh", "mph"],
        },
        default: Lit::Text("knots"),
        advanced: false,
        since: 1,
    },
];

/// Settings the core keeps its own state in, as JSON text: changed only through the commands
/// for them (route_*, anchor_*, mob_*), which check what's written, never by `settings_set` from a
/// shell, and left out of the values the shells are sent.
pub const CORE_ONLY: [&str; 5] = [
    "nav.route",
    "nav.route_hazards",
    "nav.route_leave",
    "anchor.watch",
    "mob.mark",
];

/// The setting called `key`, if there is one.
pub fn def(key: &str) -> Option<&'static Def> {
    REGISTRY.iter().find(|d| d.key == key)
}

/// Why `value` isn't acceptable for `d`, in plain words; `None` if it is.
pub fn invalid(d: &Def, value: &serde_json::Value) -> Option<String> {
    match (&d.kind, value) {
        (Kind::Number { min, max, unit, .. }, serde_json::Value::Number(n)) => {
            let v = n.as_f64().unwrap_or(f64::NAN);
            (!(v.is_finite() && *min <= v && v <= *max))
                .then(|| format!("must be from {min} to {max} {unit}"))
        }
        (Kind::Choice { choices }, serde_json::Value::String(s)) => (!choices
            .contains(&s.as_str()))
        .then(|| format!("must be one of {}", choices.join(", "))),
        (Kind::Bool, serde_json::Value::Bool(_)) => None,
        (Kind::Text { max_len }, serde_json::Value::String(s)) => {
            (s.chars().count() > *max_len).then(|| format!("must be at most {max_len} characters"))
        }
        (Kind::List { item, max_items }, serde_json::Value::Array(items)) => {
            if items.len() > *max_items {
                return Some(format!("must have at most {max_items} entries"));
            }
            items.iter().find_map(|i| match item {
                Item::Connection => invalid_connection(i),
                Item::Dashboard => invalid_dashboard(i),
            })
        }
        (Kind::Map { entry, max_entries }, serde_json::Value::Object(map)) => {
            if map.len() > *max_entries {
                return Some(format!("must have at most {max_entries} entries"));
            }
            map.iter().find_map(|(name, v)| {
                if name.is_empty() || name.chars().count() > MAX_MAP_NAME {
                    return Some(format!("has a name longer than {MAX_MAP_NAME} characters"));
                }
                let ok = match entry {
                    Entry::View => v.as_str().is_some_and(|s| s.chars().count() <= 200),
                    Entry::Cell => v.as_array().is_some_and(|c| {
                        c.len() == 2 && c.iter().all(|n| n.as_u64().is_some_and(|n| n <= 1000))
                    }),
                };
                (!ok).then(|| format!("has a value for {name:?} that isn't right"))
            })
        }
        _ => Some("has the wrong type".to_string()),
    }
}

/// Why `c` isn't a valid connection; `None` if it is. A kind this version doesn't know (from a
/// newer one) is accepted as long as it says what it is, so going back to an older version
/// never throws the list away; it's kept but not used. The shape is
/// [`Connection`](crate::connection::Connection)'s.
pub fn invalid_connection(c: &serde_json::Value) -> Option<String> {
    let Some(kind) = c.get("type").and_then(serde_json::Value::as_str) else {
        return Some("has a connection without a type".to_string());
    };
    let ok = crate::connection::Connection::read(c).is_some_and(|c| c.complete());
    (!ok).then(|| format!("has a {kind} connection that isn't complete"))
}

/// The most layouts a dashboard keeps (one per grid size it was arranged at) and tiles in one.
pub const MAX_LAYOUTS: usize = 4;
pub const MAX_TILES: usize = 64;

/// Why `d` isn't a valid dashboard; `None` if it is. A dashboard is
/// `{"id", "name", "layouts": [{"cols", "rows", "tiles": [{"id", "type", "x", "y", "w", "h", ...}]}]}`:
/// each layout as arranged on a grid of `cols` x `rows` cells, each tile inside it. A tile type
/// this version doesn't know (from a newer one) is kept, and its own options aren't checked
/// here: the shells check what they use.
pub fn invalid_dashboard(d: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    let id = |v: Option<&Value>| {
        v.and_then(Value::as_str).is_some_and(|id| {
            (1..=16).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
    };
    let count = |v: Option<&Value>, max: u64| v.and_then(Value::as_u64).filter(|n| *n <= max);
    let name_ok = d
        .get("name")
        .and_then(Value::as_str)
        .is_some_and(|n| !n.trim().is_empty() && n.chars().count() <= 40);
    if !id(d.get("id")) || !name_ok {
        return Some("has a dashboard without an id or a name".to_string());
    }
    let Some(layouts) = d.get("layouts").and_then(Value::as_array) else {
        return Some("has a dashboard without layouts".to_string());
    };
    if layouts.len() > MAX_LAYOUTS {
        return Some(format!(
            "has a dashboard with more than {MAX_LAYOUTS} layouts"
        ));
    }
    for layout in layouts {
        let (Some(cols), Some(rows)) = (
            count(layout.get("cols"), 400).filter(|n| *n > 0),
            count(layout.get("rows"), 400).filter(|n| *n > 0),
        ) else {
            return Some("has a dashboard layout without a grid size".to_string());
        };
        let Some(tiles) = layout.get("tiles").and_then(Value::as_array) else {
            return Some("has a dashboard layout without tiles".to_string());
        };
        if tiles.len() > MAX_TILES {
            return Some(format!("has a dashboard with more than {MAX_TILES} tiles"));
        }
        for t in tiles {
            let typed = t
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|k| (1..=32).contains(&k.len()));
            let (x, y) = (count(t.get("x"), cols), count(t.get("y"), rows));
            let (w, h) = (count(t.get("w"), cols), count(t.get("h"), rows));
            let inside = match (x, y, w, h) {
                (Some(x), Some(y), Some(w), Some(h)) => {
                    w > 0 && h > 0 && x + w <= cols && y + h <= rows
                }
                _ => false,
            };
            if !id(t.get("id")) || !typed || !inside {
                return Some("has a dashboard tile that isn't complete or doesn't fit".to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_consistent() {
        for (i, d) in REGISTRY.iter().enumerate() {
            assert!(
                REGISTRY.iter().skip(i + 1).all(|o| o.key != d.key),
                "duplicate key {}",
                d.key
            );
            assert!(
                invalid(d, &d.default.to_value()).is_none(),
                "default of {} isn't valid",
                d.key
            );
            assert!((1..=crate::SCHEMA).contains(&d.since), "{}: since", d.key);
        }
    }

    #[test]
    fn dashboards() {
        let d = def("dashboards.list").unwrap();
        let ok = serde_json::json!([{
            "id": "d1", "name": "Sailing",
            "layouts": [{"cols": 15, "rows": 8, "tiles": [
                {"id": "t1", "type": "chart", "x": 0, "y": 0, "w": 11, "h": 8},
                {"id": "t2", "type": "number", "x": 11, "y": 0, "w": 4, "h": 2,
                 "path": "navigation.speedOverGround"},
                {"id": "t3", "type": "from_a_newer_version", "x": 11, "y": 2, "w": 4, "h": 2}
            ]}]
        }]);
        assert_eq!(invalid(d, &ok), None);
        let mut outside = ok.clone();
        outside[0]["layouts"][0]["tiles"][1]["x"] = serde_json::json!(12);
        assert!(invalid(d, &outside).is_some());
        let mut unnamed = ok.clone();
        unnamed[0]["name"] = serde_json::json!(" ");
        assert!(invalid(d, &unnamed).is_some());
        let mut empty = ok;
        empty[0]["layouts"][0]["tiles"][0]["w"] = serde_json::json!(0);
        assert!(invalid(d, &empty).is_some());
    }

    #[test]
    fn validation_in_plain_words() {
        let d = def("boat.safety_depth").unwrap();
        assert_eq!(invalid(d, &serde_json::json!(3.5)), None);
        assert_eq!(
            invalid(d, &serde_json::json!(-1)).as_deref(),
            Some("must be from 0 to 200 m")
        );
        assert!(invalid(d, &serde_json::json!("deep")).is_some());
        let u = def("units.depth").unwrap();
        assert_eq!(invalid(u, &serde_json::json!("feet")), None);
        assert!(invalid(u, &serde_json::json!("cubits")).is_some());
    }
}
