//! The device's time zone from the app's own Settings (FR-UI-014): a kiosk has no desktop or
//! terminal to set it from. It stays the operating system's setting, so everything on the
//! device agrees; the app only shows and changes it.
//!
//! Through `timedatectl`, where systemd runs the clock (Linux: the Pi, the F10R panel PC; the user
//! needs permission, tools/pi/deb/50-openwater-timezone.rules). Elsewhere (Windows, Android: their
//! own settings) the state has no `time_zone` and the shells leave the page out.

use std::process::Command;
use std::sync::Arc;

use serde::Serialize;

use crate::{SharedState, lock};

/// What the shells see.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TimeZoneView {
    /// e.g. "America/Los_Angeles".
    pub zone: String,
    /// In plain words: "Pacific (Seattle, San Francisco)".
    pub name: String,
    /// Why the last change didn't happen, in plain words.
    pub error: Option<String>,
    /// What the system said, for "Details".
    pub detail: Option<String>,
}

/// The zones most boats on our charts are in (US first, like the charts and tides), in plain
/// words. British Columbia has its own zone: it stays on one time all year.
const COMMON: [(&str, &str); 11] = [
    ("America/Los_Angeles", "Pacific (Seattle, San Francisco)"),
    ("America/Vancouver", "British Columbia (Vancouver)"),
    ("America/Anchorage", "Alaska (Anchorage)"),
    ("Pacific/Honolulu", "Hawaii (Honolulu)"),
    ("America/Denver", "Mountain (Denver)"),
    ("America/Phoenix", "Arizona (Phoenix)"),
    ("America/Chicago", "Central (Chicago, New Orleans)"),
    ("America/New_York", "Eastern (Boston, Miami)"),
    ("America/Puerto_Rico", "Atlantic (Puerto Rico)"),
    ("America/Halifax", "Atlantic Canada (Halifax)"),
    ("America/St_Johns", "Newfoundland (St. John's)"),
];

fn name_of(zone: &str) -> String {
    COMMON
        .iter()
        .find(|(z, _)| *z == zone)
        .map_or_else(|| zone.replace('_', " "), |(_, name)| (*name).to_string())
}

/// `timedatectl` with these arguments: what it printed, or what went wrong.
fn timedatectl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("timedatectl")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn view_of(zone: &str) -> Option<TimeZoneView> {
    (!zone.is_empty()).then(|| TimeZoneView {
        zone: zone.to_string(),
        name: name_of(zone),
        error: None,
        detail: None,
    })
}

/// Read the zone once, at start: whether this device has the page at all.
pub fn start(shared: &SharedState) {
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let view = timedatectl(&["show", "-p", "Timezone", "--value"])
            .ok()
            .and_then(|zone| view_of(&zone));
        lock(&shared).time_zone = view;
    });
}

/// The zones this device knows, one a line, as `timedatectl list-timezones` gives them, for the
/// shells' lists: the common ones in plain words, and all of them.
fn zones_from(list: &str) -> serde_json::Value {
    let all: Vec<&str> = list
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let common: Vec<serde_json::Value> = COMMON
        .iter()
        .filter(|(zone, _)| all.contains(zone))
        .map(|(zone, name)| serde_json::json!({ "zone": zone, "name": name }))
        .collect();
    serde_json::json!({ "common": common, "all": all })
}

/// See [`zones_from`]. Asked for when the page opens: too long for the state, and it doesn't
/// change. Empty lists where this device can't change its zone.
pub fn zones_json() -> String {
    zones_from(&timedatectl(&["list-timezones"]).unwrap_or_default()).to_string()
}

/// A name that could be a zone: never an option or a path out of the zone folder.
fn looks_like_a_zone(zone: &str) -> bool {
    !zone.is_empty()
        && !zone.starts_with(['-', '/'])
        && !zone.contains("..")
        && zone
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
}

/// Change the device's zone. The state says how it went.
pub fn set(shared: &SharedState, zone: String) {
    if !looks_like_a_zone(&zone) {
        return;
    }
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let result = timedatectl(&["set-timezone", &zone]);
        let current = timedatectl(&["show", "-p", "Timezone", "--value"]).ok();
        let mut s = lock(&shared);
        let Some(mut view) = current.and_then(|z| view_of(&z)) else {
            return;
        };
        if let Err(detail) = result {
            view.error = Some("The time zone couldn't be changed on this device.".to_string());
            view.detail = Some(detail);
        }
        s.time_zone = Some(view);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_in_plain_words() {
        assert_eq!(
            name_of("America/Los_Angeles"),
            "Pacific (Seattle, San Francisco)"
        );
        assert_eq!(name_of("Europe/Isle_of_Man"), "Europe/Isle of Man");
    }

    #[test]
    fn the_lists_keep_to_what_the_device_knows() {
        let z = zones_from("America/Los_Angeles\nEurope/London\n\n");
        assert_eq!(
            z["all"],
            serde_json::json!(["America/Los_Angeles", "Europe/London"])
        );
        assert_eq!(z["common"].as_array().unwrap().len(), 1);
        assert_eq!(z["common"][0]["zone"], "America/Los_Angeles");
        assert_eq!(zones_from("")["all"], serde_json::json!([]));
    }

    #[test]
    fn only_names_that_could_be_zones_are_tried() {
        for good in [
            "America/Los_Angeles",
            "Etc/GMT+8",
            "UTC",
            "America/Port-au-Prince",
        ] {
            assert!(looks_like_a_zone(good), "{good}");
        }
        for bad in [
            "",
            "--help",
            "/etc/passwd",
            "../../etc/passwd",
            "a b",
            "a;b",
        ] {
            assert!(!looks_like_a_zone(bad), "{bad}");
        }
    }

    #[test]
    fn no_zone_no_page() {
        assert_eq!(view_of(""), None);
        assert_eq!(view_of("UTC").unwrap().name, "UTC");
    }
}
