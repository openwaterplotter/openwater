//! Charts and forecasts over a metered connection (FR-ACQ-006): mobile data, or a hotspot with
//! a data limit. One setting for both, off unless turned on. Off, what downloads by itself
//! waits for another connection, and what the user asks for needs their yes, this time (the
//! commands' `once`). The app asks; the core only refuses, so nothing new can forget to. Boat
//! data isn't a download, and never uses mobile data (`boat_net`).
//!
//! The app says what kind of connection it is (`DeviceInternet`): Android's own, and the
//! desktop's from Qt (Windows, NetworkManager). Until a desktop says, none is metered.

use serde::Deserialize;

use crate::{Shared, SharedState, chart_manager, lock, wind};
use settings::keys;

/// The setting.
pub const ALLOW: &str = keys::DOWNLOADS_METERED;

/// Why a download asked for didn't start.
pub const WAITING: &str = "This waits for Wi-Fi. Mobile data for charts and weather is off.";

/// What this device's internet connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Internet {
    None,
    Unmetered,
    Metered,
}

/// The internet connection is metered. On Android, also until the app has said, so nothing
/// starts in the app's first moments.
pub fn metered(s: &Shared) -> bool {
    is_metered(s.internet, cfg!(target_os = "android"))
}

fn is_metered(internet: Option<Internet>, until_known: bool) -> bool {
    internet.map_or(until_known, |i| i == Internet::Metered)
}

/// Downloads may use the connection there is, without asking.
pub fn allowed(s: &Shared) -> bool {
    !metered(s)
        || s.settings
            .view
            .values
            .get(ALLOW)
            .and_then(serde_json::Value::as_bool)
            == Some(true)
}

/// The connection or the setting changed: stop what may not go on (Wi-Fi lost part way, and
/// mobile data took over), or start what waited.
pub fn changed(shared: &SharedState) {
    if allowed(&lock(shared)) {
        wind::metered_over(shared);
        chart_manager::check_if_waiting(shared);
    } else {
        wind::stop_metered(shared);
        chart_manager::stop_metered(shared);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_metered_connection_is() {
        assert!(is_metered(Some(Internet::Metered), false));
        assert!(!is_metered(Some(Internet::Unmetered), true));
        // No internet isn't metered: there's nothing to ask about.
        assert!(!is_metered(Some(Internet::None), true));
        // Not known yet: on Android, taken as metered; elsewhere it's never said.
        assert!(is_metered(None, true));
        assert!(!is_metered(None, false));
    }

    #[test]
    fn metered_needs_the_setting() {
        let mut s = Shared::default();
        assert!(allowed(&s), "never said (not Android)");
        s.internet = Some(Internet::Metered);
        assert!(!allowed(&s), "off unless turned on");
        s.settings.view.values.insert(ALLOW, json!(false));
        assert!(!allowed(&s));
        s.settings.view.values.insert(ALLOW, json!(true));
        assert!(allowed(&s));
        s.settings.view.values.remove(ALLOW);
        s.internet = Some(Internet::Unmetered);
        assert!(allowed(&s));
    }

    #[test]
    fn the_commands_take_once_or_leave_it_out() {
        let once = |json: &str| match serde_json::from_str::<crate::Command>(json) {
            Ok(
                crate::Command::ChartsGet { once }
                | crate::Command::ChartsUpdateAll { once }
                | crate::Command::ChartsRefresh { once }
                | crate::Command::WeatherDownload { once, .. },
            ) => Some(once),
            _ => None,
        };
        for cmd in ["charts_get", "charts_update_all", "charts_refresh"] {
            // As the desktop sends them, with nothing more.
            assert_eq!(once(&format!(r#"{{"cmd":"{cmd}"}}"#)), Some(false), "{cmd}");
            let json = format!(r#"{{"cmd":"{cmd}","once":true}}"#);
            assert_eq!(once(&json), Some(true), "{cmd}");
        }
        assert_eq!(
            once(r#"{"cmd":"weather_download","west":1,"south":2,"east":3,"north":4}"#),
            Some(false)
        );
    }
}
