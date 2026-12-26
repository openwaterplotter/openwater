//! Crew overboard (FR-NAV-010, docs/09 principle 13): one press marks where the boat is, sounds
//! the alarm for a moment and starts the clock; the shells show the way back to the mark.
//!
//! The mark is decided here and held in memory, so a press works even if the settings can't be
//! written; it's also kept in the settings ("mob.mark", the boat's), so a restart (a crash, a
//! power cut) still has it. A second press never moves it: the first is where the person is.
//!
//! The alarm stops by itself after [`SOUND_S`]: it's there to bring the crew on deck, who then
//! need to hear each other and the person in the water. The shells count it down on their
//! Silence button: it's seldom heard, and nobody should have to look for how to stop it.
//! Canceling is one press too, and can be undone for [`UNDO_S`], because canceling a real one by
//! accident loses the way back. A canceled mark is kept as a marker, off the chart, in case it was
//! real.
//!
//! Real time, never the timeline's Clock.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::{Shared, SharedState, clock, lock, markers, route, user_settings};
use settings::keys;

/// How long the alarm sounds, in seconds.
const SOUND_S: f64 = 10.0;
/// How long a cancel can be undone, in seconds.
const UNDO_S: f64 = 15.0;
/// What the marker kept of a canceled one is called.
pub const MARKER_NAME: &str = "Crew overboard";

/// Where and when somebody went overboard: as kept in "mob.mark".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    /// [lat, lon]; none when no position had been heard at all: the clock still runs.
    pub at: Option<[f64; 2]>,
    /// When it was pressed, unix seconds.
    pub since: f64,
    /// The position was the last one known, this many seconds old; none: it was fresh.
    pub position_age_s: Option<f64>,
}

impl Mark {
    /// The mark in the "mob.mark" setting, if there is one (empty, or not one: none).
    pub fn from_setting(text: &str) -> Option<Mark> {
        let mark: Option<Mark> = crate::user_settings::parsed(keys::MOB_MARK, text);
        // A position off the earth is a damaged setting: the time is still worth having.
        mark.filter(|m| m.since.is_finite()).map(|m| Mark {
            at: m.at.filter(|a| vessel::on_earth(a[0], a[1])),
            ..m
        })
    }

    /// As kept in "mob.mark".
    pub fn to_setting(self) -> serde_json::Value {
        serde_json::Value::String(serde_json::to_string(&self).unwrap_or_default())
    }
}

/// What the shells show (in the state's `alarm.mob`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MobView {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub since: f64,
    /// Whole seconds since the press.
    pub elapsed_s: u64,
    pub position_age_s: Option<f64>,
    /// From the boat to the mark, while there's a fresh position.
    pub distance_m: Option<f64>,
    pub bearing_deg: Option<f64>,
    pub sounding: bool,
    /// Whole seconds until the alarm stops by itself, 1 or more; none while it isn't sounding.
    pub quiet_in_s: Option<u64>,
    /// How long it sounds in all, in seconds: with `quiet_in_s`, how full the Silence button is.
    pub sound_s: u64,
}

#[derive(Debug, Clone, Copy)]
struct Active {
    mark: Mark,
    /// When it was pressed, for one pressed since the app started: a clock set right meanwhile
    /// (a Pi has none of its own) doesn't change the time shown. None after a restart.
    pressed: Option<Instant>,
    silenced: bool,
}

impl Active {
    fn elapsed_s(&self, now: Instant, unix: f64) -> f64 {
        match self.pressed {
            Some(t) => now.saturating_duration_since(t).as_secs_f64(),
            None => (unix - self.mark.since).max(0.0),
        }
    }

    /// How long it still sounds, in seconds: for a moment after the press, not again after a
    /// restart. None: it isn't sounding.
    fn sounds_for(&self, now: Instant) -> Option<f64> {
        let t = self.pressed.filter(|_| !self.silenced)?;
        let left = SOUND_S - now.saturating_duration_since(t).as_secs_f64();
        (left > 0.0).then_some(left)
    }
}

#[derive(Debug, Default)]
pub struct Watch {
    active: Option<Active>,
    /// The one last canceled and when, while it can be undone.
    canceled: Option<(Active, Instant)>,
}

impl Watch {
    /// Pressed: marks where `vessel` is, or last was. True if this started it; false, changing
    /// nothing, while one is active.
    pub fn press(&mut self, vessel: &vessel::Snapshot, now: Instant, unix: f64) -> bool {
        if self.active.is_some() {
            return false;
        }
        let position = vessel.position.as_ref();
        let at = position.map(|p| [p.value.lat, p.value.lon]);
        let position_age_s = position
            .filter(|p| p.stale)
            .map(|p| p.age_ms as f64 / 1000.0);
        self.canceled = None;
        self.active = Some(Active {
            mark: Mark {
                at,
                since: unix,
                position_age_s,
            },
            pressed: Some(now),
            silenced: false,
        });
        true
    }

    /// The one kept in the settings, as the app starts; one pressed already stays.
    pub fn restore(&mut self, mark: Option<Mark>) {
        if self.active.is_none() {
            self.active = mark.map(|mark| Active {
                mark,
                pressed: None,
                silenced: true,
            });
        }
    }

    /// Canceled: the mark there was.
    pub fn cancel(&mut self, now: Instant) -> Option<Mark> {
        let active = self.active.take()?;
        self.canceled = Some((active, now));
        Some(active.mark)
    }

    /// The cancel undone, while it can be: the mark that's back, quiet.
    pub fn undo(&mut self, now: Instant) -> Option<Mark> {
        if self.active.is_some() || !self.can_undo(now) {
            return None;
        }
        let (mut active, _) = self.canceled.take()?;
        active.silenced = true;
        self.active = Some(active);
        Some(active.mark)
    }

    pub fn can_undo(&self, now: Instant) -> bool {
        self.canceled
            .is_some_and(|(_, t)| now.saturating_duration_since(t).as_secs_f64() < UNDO_S)
    }

    pub fn mark(&self) -> Option<Mark> {
        self.active.map(|a| a.mark)
    }

    pub fn silence(&mut self) {
        if let Some(a) = &mut self.active {
            a.silenced = true;
        }
    }

    pub fn sounding(&self, now: Instant) -> bool {
        self.active.is_some_and(|a| a.sounds_for(now).is_some())
    }

    /// What the shells show, with the boat at `boat` now. Changes nothing.
    pub fn view(&self, boat: Option<[f64; 2]>, now: Instant, unix: f64) -> Option<MobView> {
        let a = self.active?;
        let leg = boat.zip(a.mark.at).map(|(b, m)| route::leg(b, m));
        Some(MobView {
            lat: a.mark.at.map(|p| p[0]),
            lon: a.mark.at.map(|p| p[1]),
            since: a.mark.since,
            elapsed_s: a.elapsed_s(now, unix) as u64,
            position_age_s: a.mark.position_age_s,
            distance_m: leg.map(|l| l.distance_m),
            bearing_deg: leg.map(|l| l.bearing_deg),
            sounding: a.sounds_for(now).is_some(),
            quiet_in_s: a.sounds_for(now).map(|s| s.ceil() as u64),
            sound_s: SOUND_S as u64,
        })
    }
}

/// The button pressed: mark it, and keep it in the settings.
pub fn press(shared: &SharedState) {
    let mut s = lock(shared);
    let now = Instant::now();
    let vessel = s.vessel.snapshot(now);
    if s.mob.press(&vessel, now, clock::real_unix()) {
        keep(&mut s);
    }
}

/// Cancel it, keeping its place as a marker that isn't on the chart.
pub fn cancel(shared: &SharedState) {
    let mark = {
        let mut s = lock(shared);
        let mark = s.mob.cancel(Instant::now());
        if mark.is_some() {
            keep(&mut s);
        }
        mark
    };
    if let Some((at, since)) = mark.and_then(|m| Some((m.at?, m.since))) {
        markers::keep_off_chart(shared, at, MARKER_NAME, since);
    }
}

/// Undo the cancel: the mark is back, and the marker kept of it gone.
pub fn undo(shared: &SharedState) {
    let mark = {
        let mut s = lock(shared);
        let mark = s.mob.undo(Instant::now());
        if mark.is_some() {
            keep(&mut s);
        }
        mark
    };
    if let Some(m) = mark {
        markers::delete_kept(shared, MARKER_NAME, m.since);
    }
}

/// The one in the settings, once they're open.
pub fn restore(shared: &SharedState) {
    let mut s = lock(shared);
    let kept = s.settings.nav.mob;
    s.mob.restore(kept);
    // One pressed before the settings were open: in them now.
    if s.mob.mark() != kept {
        keep(&mut s);
    }
}

/// The mark there is now, or none, into the settings.
fn keep(s: &mut Shared) {
    let value = s
        .mob
        .mark()
        .map_or_else(|| serde_json::json!(""), Mark::to_setting);
    user_settings::set_in(s, keys::MOB_MARK, value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const UNIX: f64 = 1_798_000_000.0;

    /// A boat at `at`, its position `age_ms` old.
    fn boat(at: [f64; 2], age_ms: u64, stale: bool) -> vessel::Snapshot {
        vessel::Snapshot {
            position: Some(vessel::Value {
                value: vessel::LatLon {
                    lat: at[0],
                    lon: at[1],
                },
                age_ms,
                stale,
                source: 0,
            }),
            ..vessel::Store::default().snapshot(Instant::now())
        }
    }

    fn nowhere() -> vessel::Snapshot {
        vessel::Store::default().snapshot(Instant::now())
    }

    fn after(t: Instant, s: u64) -> Instant {
        t + Duration::from_secs(s)
    }

    const A: [f64; 2] = [47.7, -122.4];

    #[test]
    fn a_press_marks_the_spot_and_says_the_way_back() {
        let (mut w, t) = (Watch::default(), Instant::now());
        assert!(w.view(Some(A), t, UNIX).is_none());
        assert!(w.press(&boat(A, 200, false), t, UNIX));
        // 111 m farther north, 42 s later.
        let v = w
            .view(Some([A[0] + 0.001, A[1]]), after(t, 42), UNIX + 42.0)
            .unwrap();
        assert_eq!((v.lat, v.lon), (Some(A[0]), Some(A[1])));
        assert_eq!((v.elapsed_s, v.position_age_s), (42, None));
        assert!((v.distance_m.unwrap() - 111.0).abs() < 1.0);
        assert!((v.bearing_deg.unwrap() - 180.0).abs() < 0.1);
    }

    #[test]
    fn a_second_press_never_moves_the_mark() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.press(&boat(A, 0, false), t, UNIX);
        assert!(!w.press(&boat([48.0, -123.0], 0, false), after(t, 60), UNIX + 60.0));
        assert_eq!(w.mark().unwrap().at, Some(A));
        assert_eq!(w.mark().unwrap().since, UNIX);
        assert!(!w.sounding(after(t, 60)), "and doesn't sound it again");
    }

    #[test]
    fn it_sounds_for_a_moment_and_can_be_silenced() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.press(&boat(A, 0, false), t, UNIX);
        assert!(w.sounding(t) && w.sounding(after(t, 9)));
        assert!(!w.sounding(after(t, 10)));
        // Counted down to the end, and never at zero while it sounds.
        let quiet_in = |w: &Watch, ms| {
            let v = w.view(None, t + Duration::from_millis(ms), UNIX).unwrap();
            (v.sounding, v.quiet_in_s)
        };
        assert_eq!(quiet_in(&w, 0), (true, Some(10)));
        assert_eq!(quiet_in(&w, 2_500), (true, Some(8)));
        assert_eq!(quiet_in(&w, 9_999), (true, Some(1)));
        assert_eq!(quiet_in(&w, 10_000), (false, None));
        w.silence();
        assert!(!w.sounding(after(t, 1)));
        assert_eq!(quiet_in(&w, 1_000), (false, None));
        assert!(w.mark().is_some(), "silenced isn't canceled");
    }

    #[test]
    fn without_a_fresh_position_the_last_known_with_its_age_or_only_the_time() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.press(&boat(A, 95_000, true), t, UNIX);
        let v = w.view(None, t, UNIX).unwrap();
        assert_eq!((v.lat, v.position_age_s), (Some(A[0]), Some(95.0)));
        assert_eq!(v.distance_m, None);

        let mut w = Watch::default();
        w.press(&nowhere(), t, UNIX);
        let v = w.view(Some(A), after(t, 5), UNIX + 5.0).unwrap();
        assert_eq!((v.lat, v.distance_m, v.elapsed_s), (None, None, 5));
        assert!(v.sounding);
    }

    #[test]
    fn canceled_it_can_be_undone_for_a_while() {
        let (mut w, t) = (Watch::default(), Instant::now());
        assert_eq!(w.cancel(t), None);
        w.press(&boat(A, 0, false), t, UNIX);
        assert_eq!(w.cancel(after(t, 5)).unwrap().at, Some(A));
        assert!(!w.sounding(after(t, 5)) && w.view(Some(A), after(t, 5), UNIX).is_none());
        // Back as it was, its clock never stopped, and quiet.
        assert!(w.can_undo(after(t, 19)));
        assert!(w.undo(after(t, 19)).is_some());
        assert!(!w.sounding(after(t, 6)));
        assert_eq!(w.view(None, after(t, 20), UNIX).unwrap().elapsed_s, 20);
        w.cancel(after(t, 30));
        assert!(!w.can_undo(after(t, 45)) && w.undo(after(t, 45)).is_none());
    }

    #[test]
    fn a_new_press_after_a_cancel_is_a_new_one() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.press(&boat(A, 0, false), t, UNIX);
        w.cancel(after(t, 5));
        assert!(w.press(&boat([47.8, -122.5], 0, false), after(t, 8), UNIX + 8.0));
        assert_eq!(w.mark().unwrap().at, Some([47.8, -122.5]));
        assert!(!w.can_undo(after(t, 8)) && w.sounding(after(t, 8)));
    }

    #[test]
    fn a_clock_set_right_after_the_press_doesnt_change_the_time_shown() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.press(&boat(A, 0, false), t, 1000.0);
        assert_eq!(w.view(None, after(t, 30), UNIX).unwrap().elapsed_s, 30);
    }

    #[test]
    fn a_restart_still_has_it_quietly() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.press(&boat(A, 0, false), t, UNIX);
        let kept = w.mark().unwrap().to_setting();
        let mut w = Watch::default();
        w.restore(Mark::from_setting(kept.as_str().unwrap()));
        assert!(!w.sounding(t));
        let v = w.view(Some(A), t, UNIX + 300.0).unwrap();
        assert_eq!((v.elapsed_s, v.lat), (300, Some(A[0])));
        // The clock behind the press (a Pi before it has the time): never below zero.
        assert_eq!(w.view(None, t, 0.0).unwrap().elapsed_s, 0);
        // One pressed before the settings were read stays.
        let mut w = Watch::default();
        w.press(&boat([48.0, -123.0], 0, false), t, UNIX);
        w.restore(Mark::from_setting(kept.as_str().unwrap()));
        assert_eq!(w.mark().unwrap().at, Some([48.0, -123.0]));
    }

    #[test]
    fn a_damaged_setting_is_none_and_a_bad_position_keeps_the_time() {
        for bad in ["", "null", "{}", "nonsense"] {
            assert_eq!(Mark::from_setting(bad), None, "{bad}");
        }
        let m = Mark::from_setting(r#"{"at":[95,0],"since":5,"position_age_s":null}"#).unwrap();
        assert_eq!((m.at, m.since), (None, 5.0));
    }
}
