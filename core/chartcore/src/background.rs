//! What keeps the app running off screen: on Android, OpenWater runs in the background only
//! while one of these needs it, and stops when the app is left otherwise, so a phone used only
//! to look at the chart doesn't drain its battery by surprise.
//!
//! - **Crew overboard, the anchor alarm, the timer and a track being recorded:** each is turned
//!   on and off outside Settings, so it keeps the app running while it's on, whatever "Alarms" says.
//! - **Ships passing close, rescue beacons and dangers ahead:** only with this device's
//!   "alarms.on" and while their own switch is on; dangers ahead only with charts installed.
//!   Ships and beacons count whether or not AIS has come in yet: with the switch on, AIS may
//!   start while the app is out of sight, and Android only lets the app start running off
//!   screen while it's on screen.
//!
//! The shells decide what to do with the list; the core only says why (the list's ids are
//! words the shells translate, as settings' choices are).

use settings::keys;
use std::collections::BTreeMap;

/// What the rest of the core knows, for [`reasons`].
pub struct Facts {
    /// Somebody is overboard (mob.rs).
    pub mob: bool,
    pub anchor_set: bool,
    /// Counting down, or at zero and still sounding.
    pub timer_on: bool,
    pub recording: bool,
    /// The test alarm is counting down or sounding (test_alarm.rs).
    pub testing: bool,
    pub charts: bool,
}

/// Each reason the app needs to keep running, in a fixed order: "mob", "anchor", "timer",
/// "track", "test", "ships", "beacons", "dangers". Empty: nothing needs it.
pub fn reasons(v: &BTreeMap<&'static str, serde_json::Value>, f: &Facts) -> Vec<&'static str> {
    let on = |k| keys::yes(v, k);
    let alarms = on(keys::ALARMS_ON);
    let mut out = Vec::new();
    for (why, yes) in [
        ("mob", f.mob),
        ("anchor", f.anchor_set),
        ("timer", f.timer_on),
        ("track", f.recording),
        ("test", f.testing),
        ("ships", alarms && on(keys::ALARMS_SHIPS)),
        ("beacons", alarms && on(keys::ALARMS_BEACONS)),
        ("dangers", alarms && on(keys::BOAT_LOOK_AHEAD) && f.charts),
    ] {
        if yes {
            out.push(why);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn facts() -> Facts {
        Facts {
            mob: false,
            anchor_set: false,
            timer_on: false,
            recording: false,
            testing: false,
            charts: true,
        }
    }

    #[test]
    fn alarms_on_by_default_keep_it_running_ships_even_before_any_ais() {
        let v = BTreeMap::new();
        assert_eq!(reasons(&v, &facts()), ["ships", "beacons", "dangers"]);
        // No charts: dangers ahead can't go off; ships and beacons still wait for AIS.
        let no_charts = Facts {
            charts: false,
            ..facts()
        };
        assert_eq!(reasons(&v, &no_charts), ["ships", "beacons"]);
    }

    #[test]
    fn alarms_off_leaves_only_what_is_turned_on_outside_settings() {
        let v = BTreeMap::from([("alarms.on", json!(false))]);
        assert!(reasons(&v, &facts()).is_empty());
        let busy = Facts {
            mob: true,
            anchor_set: true,
            timer_on: true,
            recording: true,
            ..facts()
        };
        assert_eq!(reasons(&v, &busy), ["mob", "anchor", "timer", "track"]);
    }

    #[test]
    fn each_alarm_can_be_turned_off_on_its_own() {
        let v = BTreeMap::from([
            ("alarms.ships", json!(false)),
            ("boat.look_ahead", json!(false)),
        ]);
        assert_eq!(reasons(&v, &facts()), ["beacons"]);
    }
}
