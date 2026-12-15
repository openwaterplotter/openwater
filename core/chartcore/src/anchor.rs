//! The anchor watch (FR-NAV-011, docs/09 §9.4): where the anchor was dropped, how far the boat
//! may get from it, the boat's trail since, and the alarm.
//!
//! The anchor is kept in the settings ("anchor.watch", the boat's), so a restart keeps
//! watching; the alarm is decided here, as the ships'
//! is (alarms.rs), so silencing it anywhere silences it everywhere.
//!
//! The alarm sounds when the boat has been farther from the anchor than "anchor.radius" for
//! `HOLD`, 3 s (one fix past it is often the GPS wandering), and keeps sounding until it's back
//! inside by a margin. It also sounds when there's been no position for `LOST_HOLD`: an anchor
//! watch that can't see the boat isn't watching. Silenced, it stays quiet until it has cleared,
//! then sounds afresh.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::route;

/// How long past the radius before the alarm sounds: a stray fix or two (a GPS gives one a
/// second) isn't dragging. 3 s is about 10 ft at 2 kn, under 3 ft at a real drag's half a knot;
/// 10 s would be 33 ft late for a boat drifting at 2 kn.
const HOLD: Duration = Duration::from_secs(3);
/// How long without a position before the alarm sounds.
const LOST_HOLD: Duration = Duration::from_secs(60);
/// Back inside this share of the radius, an alarm for dragging stops.
const CLEAR: f64 = 0.9;
/// A point of the trail every this often...
const TRAIL_EVERY: Duration = Duration::from_secs(5);
/// ...and at most this many: when full, every other one is dropped (the trail keeps its whole
/// length, less finely). 500 every 5 s is 40 minutes before the first thinning.
const TRAIL_MOST: usize = 500;

/// Where the anchor is: as kept in "anchor.watch".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub lat: f64,
    pub lon: f64,
    /// When it was dropped, unix seconds.
    pub since: f64,
}

impl Anchor {
    /// The anchor in the "anchor.watch" setting, if there is one (empty, or not one: none).
    pub fn from_setting(v: Option<&serde_json::Value>) -> Option<Anchor> {
        let text = v?.as_str()?;
        let a: Option<Anchor> = crate::user_settings::parsed(settings::keys::ANCHOR_WATCH, text);
        a.filter(|a| vessel::on_earth(a.lat, a.lon))
    }

    /// As kept in "anchor.watch".
    pub fn to_setting(self) -> serde_json::Value {
        serde_json::Value::String(serde_json::to_string(&self).unwrap_or_default())
    }
}

/// Why the alarm sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Farther from the anchor than the radius.
    Dragging,
    /// No position to watch with.
    NoPosition,
}

/// What the shells show (in the state's `alarm.anchor`).
#[derive(Debug, Clone, Serialize)]
pub struct AnchorView {
    pub lat: f64,
    pub lon: f64,
    pub since: f64,
    pub radius_m: f64,
    /// From the boat to the anchor, while there's a position.
    pub distance_m: Option<f64>,
    pub bearing_deg: Option<f64>,
    /// Sounding (or silenced) and why; none while all is well.
    pub alarm: Option<Why>,
    pub silenced: bool,
    /// The boat's positions since the anchor was dropped, [lat, lon], oldest first.
    pub trail: Vec<[f64; 2]>,
}

#[derive(Debug, Default)]
pub struct Watch {
    /// The anchor the trail and timers are for: a new one starts afresh.
    anchor: Option<Anchor>,
    trail: Vec<[f64; 2]>,
    last_point: Option<Instant>,
    outside_since: Option<Instant>,
    lost_since: Option<Instant>,
    alarm: Option<Why>,
    silenced: bool,
}

impl Watch {
    /// Follow the boat (`boat`: a fresh position, none when there isn't one) at `now`, for the
    /// `anchor` set (none: not anchored) and `radius_m`: the trail, and the drag and lost-position
    /// timers. On the core's timer (`lib.rs` `advance`), so the watch keeps time whether
    /// or not a screen is reading the state.
    pub fn advance(
        &mut self,
        anchor: Option<Anchor>,
        radius_m: f64,
        boat: Option<[f64; 2]>,
        now: Instant,
    ) {
        let Some(a) = anchor else {
            *self = Watch::default();
            return;
        };
        // A new drop (its time) starts afresh; the same anchor moved keeps its trail and watch.
        if self.anchor.is_none_or(|old| old.since != a.since) {
            *self = Watch::default();
        }
        self.anchor = Some(a);
        let was = self.alarm;
        let leg = boat.map(|b| route::leg(b, [a.lat, a.lon]));
        match (boat, leg) {
            (Some(b), Some(leg)) => {
                self.lost_since = None;
                self.add_point(b, now);
                let dragging = self.alarm == Some(Why::Dragging);
                if leg.distance_m > radius_m {
                    let since = *self.outside_since.get_or_insert(now);
                    if now.duration_since(since) >= HOLD {
                        self.alarm = Some(Why::Dragging);
                    }
                } else if !(dragging && leg.distance_m > radius_m * CLEAR) {
                    self.outside_since = None;
                    self.alarm = None;
                }
                // A position again: an alarm for its loss is over (dragging stays).
                if self.alarm == Some(Why::NoPosition) {
                    self.alarm = None;
                }
            }
            _ => {
                let since = *self.lost_since.get_or_insert(now);
                if self.alarm.is_none() && now.duration_since(since) >= LOST_HOLD {
                    self.alarm = Some(Why::NoPosition);
                }
            }
        }
        // A new alarm, or the last one over: the next sounds.
        if self.alarm != was && (was.is_none() || self.alarm.is_none()) {
            self.silenced = false;
        }
    }

    /// What the shells show for the `anchor` set, `radius_m` and the boat at `boat` now. Changes
    /// nothing. An anchor just dropped, which the watch takes in at its next look, shows with no
    /// trail or alarm yet.
    pub fn view(
        &self,
        anchor: Option<Anchor>,
        radius_m: f64,
        boat: Option<[f64; 2]>,
    ) -> Option<AnchorView> {
        let a = anchor?;
        let watched = self.anchor.is_some_and(|w| w.since == a.since);
        let leg = boat.map(|b| route::leg(b, [a.lat, a.lon]));
        Some(AnchorView {
            lat: a.lat,
            lon: a.lon,
            since: a.since,
            radius_m,
            distance_m: leg.map(|l| l.distance_m),
            bearing_deg: leg.map(|l| l.bearing_deg),
            alarm: if watched { self.alarm } else { None },
            silenced: watched && self.silenced,
            trail: if watched {
                self.trail.clone()
            } else {
                Vec::new()
            },
        })
    }

    /// [`Watch::advance`] then [`Watch::view`], as one look.
    #[cfg(test)]
    fn update(
        &mut self,
        anchor: Option<Anchor>,
        radius_m: f64,
        boat: Option<[f64; 2]>,
        now: Instant,
    ) -> Option<AnchorView> {
        self.advance(anchor, radius_m, boat, now);
        self.view(anchor, radius_m, boat)
    }

    /// The alarm is sounding, not silenced.
    pub fn sounding(&self) -> bool {
        self.alarm.is_some() && !self.silenced
    }

    pub fn silence(&mut self) {
        if self.alarm.is_some() {
            self.silenced = true;
        }
    }

    fn add_point(&mut self, b: [f64; 2], now: Instant) {
        if self
            .last_point
            .is_some_and(|t| now.duration_since(t) < TRAIL_EVERY)
        {
            return;
        }
        self.last_point = Some(now);
        self.trail.push(b);
        if self.trail.len() > TRAIL_MOST {
            // Keeps every other point, and the newest, so the trail still reaches the boat.
            let last = self.trail.len() - 1;
            let mut i = 0;
            self.trail.retain(|_| {
                let keep = i % 2 == 0 || i == last;
                i += 1;
                keep
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Anchor = Anchor {
        lat: 47.7,
        lon: -122.4,
        since: 0.0,
    };

    /// `m` metres north of the anchor.
    fn north(m: f64) -> Option<[f64; 2]> {
        Some([A.lat + m / 111_195.0, A.lon])
    }

    #[test]
    fn the_setting_reads_back_and_rejects_nonsense() {
        let v = A.to_setting();
        assert_eq!(Anchor::from_setting(Some(&v)), Some(A));
        for bad in ["", "{}", "nonsense", r#"{"lat":95,"lon":0,"since":0}"#] {
            assert_eq!(Anchor::from_setting(Some(&serde_json::json!(bad))), None);
        }
        assert_eq!(Anchor::from_setting(None), None);
    }

    #[test]
    fn not_anchored_shows_nothing() {
        let mut w = Watch::default();
        assert!(w.update(None, 30.0, north(5.0), Instant::now()).is_none());
        assert!(!w.sounding());
    }

    #[test]
    fn swinging_inside_is_quiet_and_says_how_far() {
        let mut w = Watch::default();
        let v = w
            .update(Some(A), 30.0, north(20.0), Instant::now())
            .unwrap();
        assert!((v.distance_m.unwrap() - 20.0).abs() < 0.5);
        // The anchor is to the south of the boat.
        assert!((v.bearing_deg.unwrap() - 180.0).abs() < 0.1);
        assert_eq!(v.alarm, None);
        assert_eq!(v.trail.len(), 1);
    }

    #[test]
    fn dragging_sounds_after_the_hold_and_stops_back_inside_by_a_margin() {
        let mut w = Watch::default();
        let t = Instant::now();
        // One fix outside: the GPS wandering, not yet.
        assert_eq!(w.update(Some(A), 30.0, north(35.0), t).unwrap().alarm, None);
        // Back in, then out again: the hold starts again.
        w.update(Some(A), 30.0, north(25.0), t + Duration::from_secs(5));
        assert_eq!(
            w.update(Some(A), 30.0, north(35.0), t + Duration::from_secs(6))
                .unwrap()
                .alarm,
            None
        );
        // Two seconds out: not yet; three: sounding.
        assert_eq!(
            w.update(Some(A), 30.0, north(35.5), t + Duration::from_secs(8))
                .unwrap()
                .alarm,
            None
        );
        let v = w
            .update(Some(A), 30.0, north(36.0), t + Duration::from_secs(9))
            .unwrap();
        assert_eq!(v.alarm, Some(Why::Dragging));
        assert!(w.sounding());
        // Just inside: still sounding (no flicker at the edge); well inside: over.
        let later = t + Duration::from_secs(30);
        assert_eq!(
            w.update(Some(A), 30.0, north(28.0), later).unwrap().alarm,
            Some(Why::Dragging)
        );
        assert_eq!(
            w.update(Some(A), 30.0, north(26.0), later).unwrap().alarm,
            None
        );
        assert!(!w.sounding());
    }

    #[test]
    fn silenced_stays_quiet_until_cleared_then_sounds_afresh() {
        let mut w = Watch::default();
        let t = Instant::now();
        w.update(Some(A), 30.0, north(40.0), t);
        w.update(Some(A), 30.0, north(40.0), t + Duration::from_secs(10));
        assert!(w.sounding());
        w.silence();
        let v = w
            .update(Some(A), 30.0, north(45.0), t + Duration::from_secs(20))
            .unwrap();
        assert!(v.silenced && !w.sounding());
        // Back inside, then dragging again: it sounds.
        w.update(Some(A), 30.0, north(10.0), t + Duration::from_secs(30));
        w.update(Some(A), 30.0, north(40.0), t + Duration::from_secs(40));
        w.update(Some(A), 30.0, north(40.0), t + Duration::from_secs(50));
        assert!(w.sounding());
    }

    #[test]
    fn no_position_sounds_after_a_minute_and_stops_when_it_comes_back() {
        let mut w = Watch::default();
        let t = Instant::now();
        w.update(Some(A), 30.0, north(10.0), t);
        assert_eq!(
            w.update(Some(A), 30.0, None, t + Duration::from_secs(30))
                .unwrap()
                .alarm,
            None
        );
        let v = w
            .update(Some(A), 30.0, None, t + Duration::from_secs(95))
            .unwrap();
        assert_eq!((v.alarm, v.distance_m), (Some(Why::NoPosition), None));
        assert!(w.sounding());
        assert_eq!(
            w.update(Some(A), 30.0, north(10.0), t + Duration::from_secs(100))
                .unwrap()
                .alarm,
            None
        );
    }

    #[test]
    fn a_new_anchor_starts_afresh_and_raising_it_stops_all() {
        let mut w = Watch::default();
        let t = Instant::now();
        w.update(Some(A), 30.0, north(40.0), t);
        w.update(Some(A), 30.0, north(40.0), t + Duration::from_secs(10));
        assert!(w.sounding());
        let moved = Anchor {
            lat: A.lat + 40.0 / 111_195.0,
            since: 100.0,
            ..A
        };
        let v = w
            .update(Some(moved), 30.0, north(40.0), t + Duration::from_secs(11))
            .unwrap();
        assert_eq!((v.alarm, v.trail.len()), (None, 1));
        w.update(Some(moved), 30.0, north(200.0), t + Duration::from_secs(12));
        w.update(Some(moved), 30.0, north(200.0), t + Duration::from_secs(30));
        assert!(w.sounding());
        assert!(w.update(None, 30.0, north(200.0), t).is_none());
        assert!(!w.sounding());
    }

    #[test]
    fn moving_the_same_anchor_keeps_its_trail_and_measures_from_the_new_spot() {
        let mut w = Watch::default();
        let t = Instant::now();
        w.update(Some(A), 30.0, north(25.0), t);
        w.update(Some(A), 30.0, north(25.0), t + Duration::from_secs(6));
        // Nudged 20 m north (ahead, the rode let out): the same drop, so the trail stays.
        let nudged = Anchor {
            lat: A.lat + 20.0 / 111_195.0,
            ..A
        };
        let v = w
            .update(Some(nudged), 30.0, north(25.0), t + Duration::from_secs(7))
            .unwrap();
        assert_eq!(v.trail.len(), 2);
        assert!((v.distance_m.unwrap() - 5.0).abs() < 0.5);
    }

    #[test]
    fn the_trail_is_kept_every_few_seconds_and_thinned_when_long() {
        let mut w = Watch::default();
        let t = Instant::now();
        // Ten updates a second for a while: a point every 5 s.
        for i in 0..100 {
            w.update(
                Some(A),
                30.0,
                north(5.0),
                t + Duration::from_millis(i * 100),
            );
        }
        assert_eq!(w.trail.len(), 2);
        // Hours of it: never more than the most, and it ends at the boat.
        for i in 0..2000_u64 {
            let at = t + Duration::from_secs(10 + i * 5);
            let v = w.update(Some(A), 30.0, north((i % 20) as f64), at).unwrap();
            assert!(v.trail.len() <= TRAIL_MOST);
        }
        assert_eq!(w.trail.last().copied(), north((1999 % 20) as f64));
    }
}
