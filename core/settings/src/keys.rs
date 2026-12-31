//! The settings the core reads by name, and typed reads of them that fall back to the
//! registry's default. One spelling of each key: a typo is a compile error, and the
//! test below checks every name here is in the [`REGISTRY`](crate::REGISTRY).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{Lit, def};

pub const ALARMS_BEACONS: &str = "alarms.beacons";
pub const ALARMS_ON: &str = "alarms.on";
pub const ALARMS_SHIPS: &str = "alarms.ships";
pub const ALARMS_SHIPS_DISTANCE: &str = "alarms.ships_distance";
pub const ALARMS_SHIPS_MINUTES: &str = "alarms.ships_minutes";
pub const ANCHOR_RADIUS: &str = "anchor.radius";
pub const ANCHOR_WATCH: &str = "anchor.watch";
pub const BOAT_CRUISE_SPEED: &str = "boat.cruise_speed";
pub const BOAT_FUEL_PER_HOUR: &str = "boat.fuel_per_hour";
pub const BOAT_LOOK_AHEAD: &str = "boat.look_ahead";
pub const BOAT_LOOK_AHEAD_MINUTES: &str = "boat.look_ahead_minutes";
pub const BOAT_LOOK_AHEAD_WIDTH: &str = "boat.look_ahead_width";
pub const BOAT_MAST_HEIGHT: &str = "boat.mast_height";
pub const BOAT_SAFETY_DEPTH: &str = "boat.safety_depth";
pub const BOAT_TRACK_SPACING: &str = "boat.track_spacing";
pub const CONNECTIONS_BOAT_WIFI: &str = "connections.boat_wifi";
pub const CONNECTIONS_BOAT_WIFI_ASKED: &str = "connections.boat_wifi_asked";
pub const CONNECTIONS_DEVICE_GPS: &str = "connections.device_gps";
pub const CONNECTIONS_GPSD: &str = "connections.gpsd";
pub const CONNECTIONS_LIST: &str = "connections.list";
pub const CONNECTIONS_USB_GPS: &str = "connections.usb_gps";
pub const DASHBOARDS_LIST: &str = "dashboards.list";
pub const DISPLAY_BRIGHTNESS: &str = "display.brightness";
pub const DOWNLOADS_METERED: &str = "downloads.metered";
pub const MAP_WIND: &str = "map.wind";
pub const MAP_WIND_DRAWN: &str = "map.wind_drawn";
pub const MAP_WIND_MODEL: &str = "map.wind_model";
pub const MOB_MARK: &str = "mob.mark";
pub const NAV_MARKERS: &str = "nav.markers";
pub const NAV_ROUTE: &str = "nav.route";
pub const NAV_ROUTE_AVOID_LANES: &str = "nav.route_avoid_lanes";
pub const NAV_ROUTE_FOLLOWING: &str = "nav.route_following";
pub const NAV_ROUTE_HAZARDS: &str = "nav.route_hazards";
pub const NAV_ROUTE_LEAVE: &str = "nav.route_leave";
pub const NAV_ROUTE_SAVED: &str = "nav.route_saved";
pub const UNITS_DEPTH: &str = "units.depth";
pub const UNITS_SPEED: &str = "units.speed";
pub const UNITS_FUEL: &str = "units.fuel";
pub const UNITS_TEMPERATURE: &str = "units.temperature";
pub const UNITS_PRESSURE: &str = "units.pressure";

/// The current values by key, as [`Settings::values`](crate::Settings::values) gives them.
pub type Values = BTreeMap<&'static str, Value>;

/// A number setting: its value, else the registry's default (0 for a key that isn't a number).
pub fn number(v: &Values, key: &str) -> f64 {
    v.get(key)
        .and_then(Value::as_f64)
        .unwrap_or_else(|| match def(key).map(|d| d.default) {
            Some(Lit::Number(n)) => n,
            _ => 0.0,
        })
}

/// A switch: its value, else the registry's default (off for a key that isn't a switch).
pub fn yes(v: &Values, key: &str) -> bool {
    v.get(key)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| match def(key).map(|d| d.default) {
            Some(Lit::Bool(b)) => b,
            _ => false,
        })
}

/// A text setting: its value, else the registry's default ("" for a key that isn't text).
pub fn text<'a>(v: &'a Values, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| match def(key).map(|d| d.default) {
            Some(Lit::Text(s)) => s,
            _ => "",
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_a_setting() {
        let all = [
            ALARMS_BEACONS,
            ALARMS_ON,
            ALARMS_SHIPS,
            ALARMS_SHIPS_DISTANCE,
            ALARMS_SHIPS_MINUTES,
            ANCHOR_RADIUS,
            ANCHOR_WATCH,
            MOB_MARK,
            BOAT_CRUISE_SPEED,
            BOAT_FUEL_PER_HOUR,
            BOAT_LOOK_AHEAD,
            BOAT_LOOK_AHEAD_MINUTES,
            BOAT_LOOK_AHEAD_WIDTH,
            BOAT_MAST_HEIGHT,
            BOAT_SAFETY_DEPTH,
            BOAT_TRACK_SPACING,
            CONNECTIONS_BOAT_WIFI,
            CONNECTIONS_BOAT_WIFI_ASKED,
            CONNECTIONS_DEVICE_GPS,
            CONNECTIONS_GPSD,
            CONNECTIONS_LIST,
            CONNECTIONS_USB_GPS,
            DASHBOARDS_LIST,
            DISPLAY_BRIGHTNESS,
            DOWNLOADS_METERED,
            MAP_WIND,
            MAP_WIND_DRAWN,
            MAP_WIND_MODEL,
            NAV_MARKERS,
            NAV_ROUTE,
            NAV_ROUTE_AVOID_LANES,
            NAV_ROUTE_FOLLOWING,
            NAV_ROUTE_HAZARDS,
            NAV_ROUTE_LEAVE,
            NAV_ROUTE_SAVED,
            UNITS_DEPTH,
            UNITS_SPEED,
            UNITS_FUEL,
            UNITS_TEMPERATURE,
            UNITS_PRESSURE,
        ];
        for k in all {
            assert!(def(k).is_some(), "{k} isn't in the registry");
        }
    }

    #[test]
    fn missing_values_read_as_the_registrys_default() {
        let v = Values::new();
        let cruise = match def(BOAT_CRUISE_SPEED).map(|d| d.default) {
            Some(Lit::Number(n)) => n,
            other => panic!("{other:?}"),
        };
        assert_eq!(number(&v, BOAT_CRUISE_SPEED), cruise);
        assert!(yes(&v, ALARMS_ON));
        assert!(!text(&v, UNITS_DEPTH).is_empty());
        // Set ones read as set.
        let v = Values::from([(BOAT_CRUISE_SPEED, serde_json::json!(7.5))]);
        assert_eq!(number(&v, BOAT_CRUISE_SPEED), 7.5);
    }
}
