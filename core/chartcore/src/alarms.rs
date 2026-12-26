//! Alarms (docs/09 §9.4): the first is ships passing close (FR-DAT-010, ADR-0008 §6). The core
//! decides what is alarming and what has been silenced, so both apps behave alike and silencing
//! it anywhere silences it everywhere; the shells show it and sound it.
//!
//! A ship alarms while it will pass within `alarms.ships_distance` in the next
//! `alarms.ships_minutes`, both holding course and speed (while following a route, our boat
//! along it instead, through its turns: route::way_ahead), and only while our boat is under way
//! (moving, FR-GPS-016): at a dock or at anchor, ships pass close all day. A rescue beacon
//! (AIS-SART, MOB, EPIRB) alarms whenever it's heard, under way or not, unless its safety
//! message says it's being tested ("MOB TEST"). Once alarming, a ship
//! keeps alarming until it is clear by a margin, so it doesn't flicker on and off at the limit.
//! Silenced, it stays quiet until it has been clear, then alarms afresh.
//!
//! A ship that will alarm later, within the timeline's hour of close passes, is marked with
//! when: the timeline and its card show that danger ahead in red, as they show the tide ahead.

use std::collections::BTreeMap;

use serde::Serialize;
use settings::keys;
use vessel::ShipAlarm;

/// How far past the limits a ship that is alarming must get before it stops.
const CLEAR_MARGIN: f64 = 1.2;

/// How far ahead a ship that will alarm later is marked: the timeline's close passes (an hour).
/// Also how far along the route the close passes are worked out while following one.
pub const AHEAD_S: f64 = 3600.0;

/// The ships alarming now, and whether each has been silenced.
#[derive(Debug, Default)]
pub struct Alarms {
    ships: BTreeMap<u32, bool>,
}

/// What the shells show: the ships alarming, and whether any isn't silenced (sound it).
#[derive(Debug, Default, Serialize)]
pub struct AlarmView {
    /// Alarming ships, most urgent first: beacons, then by how soon they pass.
    pub ships: Vec<u32>,
    /// Some alarm hasn't been silenced.
    pub sounding: bool,
    /// The anchor watch, while anchored (anchor.rs): filled in beside the ships'.
    pub anchor: Option<crate::anchor::AnchorView>,
    /// Crew overboard, from the press to the cancel (mob.rs): filled in beside the ships'.
    pub mob: Option<crate::mob::MobView>,
    /// One was just canceled, and `mob_undo` brings it back.
    pub mob_canceled: bool,
    /// The test alarm is sounding (test_alarm.rs).
    pub test: bool,
    /// Only the countdown timer is sounding: the shells play an alarm clock's beeps, not the
    /// danger alarm.
    pub clock_only: bool,
}

/// The limits from the settings.
pub struct Limits {
    /// Ships passing close: their own switch, and this device's alarms.
    pub on: bool,
    /// Rescue beacons: the same.
    pub beacons: bool,
    pub distance_m: f64,
    pub seconds: f64,
}

impl Limits {
    pub fn from_settings(v: &BTreeMap<&'static str, serde_json::Value>) -> Limits {
        let yes = |k| keys::yes(v, k);
        Limits {
            on: yes(keys::ALARMS_SHIPS) && yes(keys::ALARMS_ON),
            beacons: yes(keys::ALARMS_BEACONS) && yes(keys::ALARMS_ON),
            distance_m: keys::number(v, keys::ALARMS_SHIPS_DISTANCE),
            seconds: keys::number(v, keys::ALARMS_SHIPS_MINUTES) * 60.0,
        }
    }
}

impl Alarms {
    /// Decide which `ships` are alarming now (on the core's timer, `lib.rs` `advance`,
    /// not when the state is read). `under_way`: our boat is moving. One already alarming keeps
    /// its silencing, and needs a little more room to stop (`CLEAR_MARGIN`).
    pub fn advance(&mut self, ships: &[vessel::ShipView], limits: &Limits, under_way: bool) {
        let mut now = BTreeMap::new();
        for s in ships {
            let was = self.ships.get(&s.mmsi).copied();
            if alarming(s, limits, under_way, was.is_some()) {
                now.insert(s.mmsi, was.unwrap_or(false));
            }
        }
        self.ships = now;
    }

    /// Mark the alarming `ships` (their `alarm`, and `alarm_in_s` for one that will alarm later)
    /// and say what to show. Changes nothing here: which ships alarm is [`Alarms::advance`]'s.
    pub fn view(
        &self,
        ships: &mut [vessel::ShipView],
        limits: &Limits,
        under_way: bool,
    ) -> AlarmView {
        for s in ships.iter_mut() {
            s.alarm = self.ships.get(&s.mmsi).map(|&silenced| {
                if silenced {
                    ShipAlarm::Silenced
                } else {
                    ShipAlarm::Close
                }
            });
            s.alarm_in_s = None;
            if s.alarm.is_none() && can_alarm(s, limits, under_way) {
                s.alarm_in_s = alarm_in(s, limits);
            }
        }
        let mut order: Vec<&vessel::ShipView> =
            ships.iter().filter(|s| s.alarm.is_some()).collect();
        order.sort_by(|a, b| {
            (a.beacon.is_none(), a.tcpa_s.unwrap_or(0.0))
                .partial_cmp(&(b.beacon.is_none(), b.tcpa_s.unwrap_or(0.0)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        AlarmView {
            ships: order.iter().map(|s| s.mmsi).collect(),
            sounding: self.ships.values().any(|silenced| !silenced),
            anchor: None,
            mob: None,
            mob_canceled: false,
            test: false,
            clock_only: false,
        }
    }

    /// [`Alarms::advance`] then [`Alarms::view`], as one look.
    #[cfg(test)]
    fn update(
        &mut self,
        ships: &mut [vessel::ShipView],
        limits: &Limits,
        under_way: bool,
    ) -> AlarmView {
        self.advance(ships, limits, under_way);
        self.view(ships, limits, under_way)
    }

    /// Silence every alarm sounding now (the sailor has seen them).
    pub fn silence(&mut self) {
        for silenced in self.ships.values_mut() {
            *silenced = true;
        }
    }
}

/// A ship that could alarm for passing close: not a buoy or a virtual mark (the chart and dangers
/// ahead look after the hazard it marks), not lost, with ship alarms on and our boat moving.
fn can_alarm(s: &vessel::ShipView, limits: &Limits, under_way: bool) -> bool {
    s.beacon.is_none() && s.aton.is_none() && limits.on && under_way && !s.lost
}

/// Whether `s` alarms: a rescue beacon whenever beacons are on (one being tested, "MOB TEST",
/// is shown, not sounded); a ship passing close. `was`: it alarmed until now.
fn alarming(s: &vessel::ShipView, limits: &Limits, under_way: bool, was: bool) -> bool {
    if s.beacon.is_some() {
        limits.beacons && !s.lost && !s.beacon_test
    } else {
        can_alarm(s, limits, under_way) && close(s, limits, was)
    }
}

/// Will pass within the limits; a little beyond them for one already alarming.
fn close(s: &vessel::ShipView, limits: &Limits, alarming: bool) -> bool {
    let margin = if alarming { CLEAR_MARGIN } else { 1.0 };
    match (s.cpa_m, s.tcpa_s) {
        (Some(cpa), Some(tcpa)) => {
            cpa <= limits.distance_m * margin && (0.0..=limits.seconds * margin).contains(&tcpa)
        }
        _ => false,
    }
}

/// For a ship that will pass within the distance later than the time limit but within the hour:
/// how long until it's inside both, and alarms.
fn alarm_in(s: &vessel::ShipView, limits: &Limits) -> Option<f64> {
    match (s.cpa_m, s.tcpa_s) {
        (Some(cpa), Some(tcpa))
            if cpa <= limits.distance_m && tcpa > limits.seconds && tcpa <= AHEAD_S =>
        {
            Some(tcpa - limits.seconds)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ship(mmsi: u32, cpa_nm: f64, tcpa_min: f64) -> vessel::ShipView {
        vessel::ShipView {
            mmsi,
            position: vessel::Point {
                lat: 47.7,
                lon: -122.4,
            },
            source: 1,
            distance_m: Some(2000.0),
            bearing_deg: Some(90.0),
            cpa_m: Some(cpa_nm * 1852.0),
            tcpa_s: Some(tcpa_min * 60.0),
            ..Default::default()
        }
    }

    const LIMITS: Limits = Limits {
        on: true,
        beacons: true,
        distance_m: 926.0,
        seconds: 720.0,
    };

    #[test]
    fn a_ship_passing_close_soon_alarms_until_silenced() {
        let mut a = Alarms::default();
        let mut ships = vec![ship(1, 0.2, 5.0), ship(2, 0.2, 30.0), ship(3, 1.0, 5.0)];
        let v = a.update(&mut ships, &LIMITS, true);
        assert_eq!(v.ships, [1]);
        assert!(v.sounding);
        assert_eq!(ships[0].alarm, Some(ShipAlarm::Close));
        assert_eq!(ships[1].alarm, None);

        a.silence();
        let mut ships = vec![ship(1, 0.2, 4.0)];
        let v = a.update(&mut ships, &LIMITS, true);
        assert_eq!((v.ships.len(), v.sounding), (1, false));
        assert_eq!(ships[0].alarm, Some(ShipAlarm::Silenced));
    }

    #[test]
    fn an_alarm_stops_only_when_clear_by_a_margin_then_comes_back_afresh() {
        let mut a = Alarms::default();
        a.update(&mut [ship(1, 0.45, 5.0)], &LIMITS, true);
        a.silence();
        // Just past the limit: still alarming (no flicker), still quiet.
        let v = a.update(&mut [ship(1, 0.55, 5.0)], &LIMITS, true);
        assert_eq!((v.ships.len(), v.sounding), (1, false));
        // Clear: gone, and next time it sounds again.
        assert!(
            a.update(&mut [ship(1, 0.7, 5.0)], &LIMITS, true)
                .ships
                .is_empty()
        );
        assert!(a.update(&mut [ship(1, 0.4, 5.0)], &LIMITS, true).sounding);
    }

    #[test]
    fn only_under_way_but_beacons_always() {
        let mut a = Alarms::default();
        let mut beacon = ship(972_011_234, 3.0, 60.0);
        beacon.beacon = Some(vessel::Beacon::Mob);
        let mut ships = vec![ship(1, 0.1, 2.0), beacon];
        // At the dock: the close ship doesn't alarm, the beacon does, first.
        let v = a.update(&mut ships, &LIMITS, false);
        assert_eq!(v.ships, [972_011_234]);
        let v = a.update(&mut ships, &LIMITS, true);
        assert_eq!(v.ships, [972_011_234, 1]);
        // A beacon being tested: shown, but no alarm.
        let mut testing = ship(972_011_235, 0.5, 5.0);
        testing.beacon = Some(vessel::Beacon::Mob);
        testing.beacon_test = true;
        assert_eq!(
            a.update(&mut [testing], &LIMITS, true).ships,
            Vec::<u32>::new()
        );
        // Turned off: only the beacon.
        let off = Limits {
            on: false,
            ..LIMITS
        };
        assert_eq!(a.update(&mut ships, &off, true).ships, [972_011_234]);
        // Beacons turned off too (or this device's alarms, which turns off both): none.
        let none = Limits {
            on: false,
            beacons: false,
            ..LIMITS
        };
        assert!(a.update(&mut ships, &none, true).ships.is_empty());
    }

    #[test]
    fn this_devices_alarms_off_turns_off_ships_and_beacons() {
        let v = BTreeMap::from([("alarms.on", serde_json::json!(false))]);
        let l = Limits::from_settings(&v);
        assert!(!l.on && !l.beacons);
        let v = BTreeMap::from([("alarms.beacons", serde_json::json!(false))]);
        let l = Limits::from_settings(&v);
        assert!(l.on && !l.beacons);
    }

    #[test]
    fn a_ship_that_will_alarm_later_says_when() {
        let mut a = Alarms::default();
        // Close in 13 minutes: alarms in 1 (the limit is 12); far, or past the hour: no.
        let mut ships = vec![ship(1, 0.49, 13.0), ship(2, 1.0, 13.0), ship(3, 0.2, 70.0)];
        let v = a.update(&mut ships, &LIMITS, true);
        assert!(v.ships.is_empty());
        assert!((ships[0].alarm_in_s.unwrap() - 60.0).abs() < 0.001);
        assert_eq!((ships[1].alarm_in_s, ships[2].alarm_in_s), (None, None));
        // Once it alarms, that's what it shows.
        let mut ships = vec![ship(1, 0.49, 11.0)];
        a.update(&mut ships, &LIMITS, true);
        assert_eq!(
            (ships[0].alarm, ships[0].alarm_in_s),
            (Some(ShipAlarm::Close), None)
        );
        // When it wouldn't alarm: at the dock, or with the alarm off.
        let mut ships = vec![ship(4, 0.49, 13.0)];
        a.update(&mut ships, &LIMITS, false);
        assert_eq!(ships[0].alarm_in_s, None);
        let off = Limits {
            on: false,
            ..LIMITS
        };
        a.update(&mut ships, &off, true);
        assert_eq!(ships[0].alarm_in_s, None);
    }

    #[test]
    fn a_lost_ship_one_not_closing_or_an_aid_does_not_alarm() {
        let mut a = Alarms::default();
        let mut lost = ship(1, 0.1, 2.0);
        lost.lost = true;
        let mut opening = ship(2, 0.1, 2.0);
        opening.tcpa_s = None;
        let mut buoy = ship(993_669_001, 0.05, 3.0);
        buoy.aton = Some(28);
        assert!(
            a.update(&mut [lost, opening, buoy], &LIMITS, true)
                .ships
                .is_empty()
        );
    }
}
