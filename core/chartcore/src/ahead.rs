//! Dangers ahead (FR-NAV-012): every few seconds, while the boat moves with a course, look
//! along a corridor ahead in the chart set's index (enc::ahead) and put what's there in the
//! state as `ahead`, with a warning in plain words for the nearest the sailor hasn't
//! acknowledged. Settings: "boat.look_ahead" (on/off), "boat.look_ahead_minutes" (how far, at
//! the boat's speed), "boat.look_ahead_width" (either side of the course line), and what's a
//! danger to this boat: "boat.safety_depth", "boat.mast_height".
//!
//! Sounds (FR-NAV-012): a chime when a new danger becomes the warning, and the alarm while the
//! warning is one that can't be acknowledged (within a minute, straight ahead) until it's
//! silenced (`alarms_silence`, as the other alarms). Both follow the screen's "alarms.sound".
//!
//! It can only warn of what the installed charts show: where they show less than others to be
//! had, or nothing, `ahead.charts` says so.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::{SharedState, chart_manager, lock};
use settings::keys;

/// How often the corridor is looked at again.
const EVERY: Duration = Duration::from_secs(2);
/// Never shorter than this, so a slow boat still looks a little ahead (metres).
const MIN_LENGTH_M: f64 = 185.2;
/// Hazards in the state at most (the nearest).
const MOST: usize = 20;
/// A danger this close in time, and straight ahead, can't be acknowledged away: the warning
/// stays until it's passed or the course changes.
const ACK_MIN_SECONDS: f64 = 60.0;

/// How many spots along the corridor's middle are checked for a more detailed chart. The longest
/// corridor (60 minutes) at 6 knots has one every half mile; a harbour chart is a few miles wide.
const SPOTS: usize = 13;
/// `AheadView::charts` stays this long after it was last so: near a chart's edge the corridor
/// swings on and off it with the boat's heading.
const CHARTS_HOLD: Duration = Duration::from_secs(10);

/// What's wanting in the charts along the corridor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Detail {
    /// Looking on a less detailed chart than there is: small dangers may be missing.
    Less,
    /// Nothing charted in the corridor: nothing can be warned of.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ChartsAhead {
    pub detail: Detail,
    /// Where a better chart can be downloaded ([lat, lon]); null when there's none.
    pub download: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AheadView {
    /// Looking: on, moving, with a course and charts.
    pub active: bool,
    /// The corridor, for the shell to draw along its own (smoothed) course line, as it draws
    /// the course line: metres ahead and either side.
    pub length_m: f64,
    pub half_width_m: f64,
    /// What's in it, nearest first.
    pub hazards: Vec<HazardView>,
    /// Something in it not acknowledged yet: the corridor in warning colours, and the card.
    pub alert: bool,
    /// The nearest not acknowledged, in plain words: "Rock 0.4 nm ahead, slightly to port".
    pub warning: Option<String>,
    /// Whether that one may be acknowledged ([`ACK_MIN_SECONDS`]).
    pub can_ack: bool,
    /// How many new warnings there have been: a shell chimes when it goes up (it may see two
    /// states between looks, or miss one; a count says what a flag can't).
    pub chime: u32,
    /// The warning can't be acknowledged and hasn't been silenced: the alarm sounds.
    pub sounding: bool,
    /// The installed charts may not show everything in the corridor; null when they do, as far
    /// as the catalogue knows.
    pub charts: Option<ChartsAhead>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HazardView {
    #[serde(flatten)]
    pub hazard: enc::ahead::Hazard,
    /// The sailor has acknowledged it: still ringed, no longer warned about.
    pub acked: bool,
    /// How long until the boat gets there at its speed (the countdown by the nearest).
    pub seconds: f64,
}

/// The acknowledged hazards (by key), kept while they stay in the corridor. One acknowledged
/// while more than a minute away holds only until it's within the minute: then it's warned
/// about again and can't be acknowledged again. One acknowledged while already close, off to
/// the side (allowed), holds.
#[derive(Debug, Default)]
pub struct Acked {
    far: HashSet<i64>,
    near: HashSet<i64>,
    /// Warned about again: no more OK for these.
    again: HashSet<i64>,
    /// Already the warning once: chimed for.
    warned: HashSet<i64>,
    /// Their alarm silenced.
    silenced: HashSet<i64>,
    /// The chimes so far (AheadView::chime).
    chimes: u32,
}

impl Acked {
    fn contains(&self, key: i64) -> bool {
        self.far.contains(&key) || self.near.contains(&key)
    }

    /// Forget the hazards no longer in the corridor (one that comes back is news again).
    fn keep_only(&mut self, here: &HashSet<i64>) {
        for set in [
            &mut self.far,
            &mut self.near,
            &mut self.again,
            &mut self.warned,
            &mut self.silenced,
        ] {
            set.retain(|k| here.contains(k));
        }
    }
}

/// Look ahead every few seconds until the core stops.
pub async fn watch(shared: SharedState) {
    let mut every = crate::clock::every(EVERY);
    loop {
        every.tick().await;
        let shared = Arc::clone(&shared);
        // The index is a SQLite file: off the core's thread. The route's next waypoint needs
        // it too (what's in the way), as often.
        let _ = tokio::task::spawn_blocking(move || {
            look(&shared);
            crate::route::check(&shared);
        })
        .await;
    }
}

/// The sailor acknowledged the warning: every hazard now in the corridor that may be
/// acknowledged is, and the warning moves on to any that may not.
pub fn acknowledge(shared: &SharedState) {
    let mut s = lock(shared);
    let speed = s.ahead_speed;
    let width = s.ahead.half_width_m;
    let keys: Vec<(i64, bool)> = s
        .ahead
        .hazards
        .iter()
        .filter(|h| may_ack(&h.hazard, width, speed, &s.ahead_acked))
        .map(|h| (h.hazard.key, far_off(&h.hazard, speed)))
        .collect();
    for (key, far) in keys {
        if far {
            s.ahead_acked.far.insert(key);
        } else {
            s.ahead_acked.near.insert(key);
        }
    }
    let (unit, safety) = (s.ahead_unit, s.ahead_safety);
    let view = s.ahead.clone();
    let view = refresh(view, &mut s.ahead_acked, speed, safety, unit);
    s.ahead = view;
}

/// More than [`ACK_MIN_SECONDS`] away at this speed.
fn far_off(h: &enc::ahead::Hazard, speed_mps: f64) -> bool {
    h.along_m > speed_mps * ACK_MIN_SECONDS
}

/// More than [`ACK_MIN_SECONDS`] away, or not straight ahead (outside the middle third of
/// the corridor); and not warned about again after an acknowledgement ran out.
fn may_ack(h: &enc::ahead::Hazard, half_width_m: f64, speed_mps: f64, acked: &Acked) -> bool {
    let ahead = h.across_m.abs() <= half_width_m / 3.0;
    !acked.again.contains(&h.key) && (!ahead || far_off(h, speed_mps))
}

/// See [`ChartsAhead`]: `empty`, nothing at all is charted in the corridor (even open water has
/// its depth area); `better`, the first spot with a more detailed chart to be had.
fn charts_ahead(empty: bool, better: Option<charts::Pos>) -> Option<ChartsAhead> {
    let detail = if empty { Detail::None } else { Detail::Less };
    (empty || better.is_some()).then(|| ChartsAhead {
        detail,
        download: better.map(|p| [p.lat, p.lon]),
    })
}

/// What was found now, or for [`CHARTS_HOLD`] what was found before.
fn hold(
    now: Option<ChartsAhead>,
    held: &mut Option<(ChartsAhead, Instant)>,
    at: Instant,
) -> Option<ChartsAhead> {
    if let Some(c) = now {
        *held = Some((c, at));
    } else if held.is_some_and(|(_, since)| at.duration_since(since) >= CHARTS_HOLD) {
        *held = None;
    }
    held.map(|(c, _)| c)
}

/// Another chart set is in use: what the last one lacked no longer counts, held or not. The next
/// look says what this one lacks.
pub fn charts_changed(s: &mut crate::Shared) {
    s.ahead.charts = None;
    s.ahead_charts = None;
}

fn look(shared: &SharedState) {
    let (corridor, path, limits, unit, speed, better) = {
        let s = lock(shared);
        let v = &s.settings.view.values;
        // Off with this device's alarms too: then dangers ahead don't exist here, no corridor,
        // warning or sound.
        let on = keys::yes(v, keys::BOAT_LOOK_AHEAD) && keys::yes(v, keys::ALARMS_ON);
        let snap = s.vessel.snapshot(Instant::now());
        let unit: enc::explain::DepthUnit =
            keys::text(v, keys::UNITS_DEPTH).parse().unwrap_or_default();
        let speed = snap
            .sog_knots
            .as_ref()
            .map_or(0.0, |s| s.value * 1852.0 / 3600.0);
        let corridor = match (&snap.position, &snap.cog_true_deg) {
            (Some(p), Some(cog)) if on && snap.moving && !p.stale && !cog.stale => {
                Some(enc::ahead::Corridor {
                    boat: enc::Pos {
                        lon: p.value.lon,
                        lat: p.value.lat,
                    },
                    course_deg: cog.value,
                    length_m: (speed * 60.0 * keys::number(v, keys::BOAT_LOOK_AHEAD_MINUTES))
                        .max(MIN_LENGTH_M),
                    half_width_m: keys::number(v, keys::BOAT_LOOK_AHEAD_WIDTH),
                })
            }
            _ => None,
        };
        let better = corridor.and_then(|c| {
            let at = c.middle::<SPOTS>().map(|p| charts::Pos {
                lon: p.lon,
                lat: p.lat,
            });
            chart_manager::less_detailed_at(&s.charts, at)
        });
        (
            corridor,
            chart_manager::chartset_path(&s.charts),
            enc::ahead::Limits {
                safety_depth: keys::number(v, keys::BOAT_SAFETY_DEPTH),
                mast_height: keys::number(v, keys::BOAT_MAST_HEIGHT),
                harbour: speed * 3600.0 / 1852.0 <= enc::ahead::HARBOUR_KNOTS,
            },
            unit,
            speed,
            better,
        )
    };
    let found = match (corridor, &path) {
        (Some(c), Some(path)) => enc::objects::in_box(path, c.bounds(), None)
            .ok()
            .map(|objects| {
                let mut hazards = enc::ahead::hazards(&objects, &c, limits);
                hazards.truncate(MOST);
                (c, hazards, charts_ahead(objects.is_empty(), better))
            }),
        _ => None,
    };
    let mut s = lock(shared);
    let view = match found {
        Some((c, hazards, charts)) => {
            // An acknowledgement lasts while its hazard stays in the corridor: one that goes and
            // comes back is warned about again.
            let here: HashSet<i64> = hazards.iter().map(|h| h.key).collect();
            s.ahead_acked.keep_only(&here);
            // Not from a look at a chart set replaced meanwhile (`charts_changed`).
            let charts = if chart_manager::chartset_path(&s.charts) == path {
                hold(charts, &mut s.ahead_charts, Instant::now())
            } else {
                None
            };
            AheadView {
                active: true,
                length_m: c.length_m,
                half_width_m: c.half_width_m,
                hazards: hazards
                    .into_iter()
                    .map(|hazard| HazardView {
                        hazard,
                        acked: false,
                        seconds: 0.0,
                    })
                    .collect(),
                charts,
                ..AheadView::default()
            }
        }
        // Not moving, off, no charts, or a chart set from before the index. (The chimes count
        // on: a shell chimes when the count goes up.)
        None => {
            let chimes = s.ahead_acked.chimes;
            s.ahead_acked = Acked {
                chimes,
                ..Acked::default()
            };
            s.ahead_charts = None;
            AheadView::default()
        }
    };
    s.ahead_speed = speed;
    s.ahead_unit = unit;
    s.ahead_safety = limits.safety_depth;
    let view = refresh(view, &mut s.ahead_acked, speed, limits.safety_depth, unit);
    s.ahead = view;
}

/// Mark the acknowledged hazards, and the warning for the nearest that isn't.
fn refresh(
    mut view: AheadView,
    acked: &mut Acked,
    speed_mps: f64,
    safety_depth: f64,
    unit: enc::explain::DepthUnit,
) -> AheadView {
    for h in &mut view.hazards {
        h.seconds = h.hazard.along_m / speed_mps.max(0.1);
        let key = h.hazard.key;
        // Acknowledged far off, now within the minute: warned about again, for good.
        if acked.far.contains(&key) && !far_off(&h.hazard, speed_mps) {
            acked.far.remove(&key);
            acked.again.insert(key);
        }
        h.acked = acked.contains(key);
    }
    let first = view.hazards.iter().find(|h| !h.acked);
    view.alert = first.is_some();
    view.warning = first.map(|h| warning(&h.hazard, view.half_width_m, safety_depth, unit));
    view.can_ack = first.is_some_and(|h| may_ack(&h.hazard, view.half_width_m, speed_mps, acked));
    if let Some(h) = first {
        let key = h.hazard.key;
        view.sounding = !view.can_ack && !acked.silenced.contains(&key);
        // A new warning chimes, unless the alarm sounds for it straight away.
        if acked.warned.insert(key) && !view.sounding {
            acked.chimes += 1;
        }
    }
    view.chime = acked.chimes;
    view
}

/// Silence the dangers-ahead alarm: the warning sounding stays, quiet, until it's passed; one
/// that comes after it sounds again.
pub fn silence(s: &mut crate::Shared) {
    if !s.ahead.sounding {
        return;
    }
    if let Some(h) = s.ahead.hazards.iter().find(|h| !h.acked) {
        s.ahead_acked.silenced.insert(h.hazard.key);
    }
    s.ahead.sounding = false;
}

/// "Rock ahead, slightly to port", "Shallow water (under 16 ft) ahead", "Low bridge ahead:
/// 40 ft clearance". How long until it's reached is the countdown by its ring, which ticks
/// every second; in the words it would be stale a second later.
pub fn warning(
    h: &enc::ahead::Hazard,
    half_width_m: f64,
    safety_depth: f64,
    unit: enc::explain::DepthUnit,
) -> String {
    let side = if h.across_m.abs() <= half_width_m / 3.0 {
        ""
    } else if h.across_m < 0.0 {
        ", slightly to port"
    } else {
        ", slightly to starboard"
    };
    // Too low for the mast: what, and its clearance.
    let overhead = match h.kind {
        "bridge" => Some(("Low bridge", "")),
        "opening bridge" => Some(("Opening bridge", " when closed")),
        "power line" => Some(("Power line", "")),
        "cable" => Some(("Overhead cable", "")),
        "pipe" => Some(("Overhead pipe", "")),
        "conveyor" => Some(("Overhead conveyor", "")),
        _ => None,
    };
    if let Some((what, when)) = overhead {
        let clearance = match h.clearance {
            Some(m) => format!("{} clearance{when}", enc::explain::height(m, unit)),
            None => "clearance unknown".to_string(),
        };
        return format!("{what} ahead{side}: {clearance}");
    }
    // Harbour structures: "Breakwater ahead", "Submerged pile ahead", "Pier ahead (covers at
    // high tide)".
    if enc::ahead::STRUCTURES.contains(&h.kind) {
        let mut c = h.kind.chars();
        let name: String = c
            .next()
            .map(|f| f.to_uppercase().chain(c).collect())
            .unwrap_or_default();
        return match h.tide {
            Some("submerged") => format!("Submerged {} ahead{side}", h.kind),
            Some(_) => format!("{name} ahead{side} (covers at high tide)"),
            None => format!("{name} ahead{side}"),
        };
    }
    let what = match h.kind {
        "rock" => "Rock".to_string(),
        "wreck" => "Wreck".to_string(),
        "obstruction" => "Obstruction".to_string(),
        "dries" => "Water that dries".to_string(),
        "land" => "Land".to_string(),
        "buoy" => "Buoy".to_string(),
        "beacon" => "Beacon".to_string(),
        "daymark" => "Daymark".to_string(),
        _ => format!(
            "Shallow water (under {})",
            enc::explain::length(safety_depth, unit)
        ),
    };
    format!("{what} ahead{side}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use enc::explain::DepthUnit;

    fn hazard(key: i64, kind: &'static str, along: f64, across: f64) -> enc::ahead::Hazard {
        enc::ahead::Hazard {
            key,
            kind,
            lat: 0.0,
            lon: 0.0,
            along_m: along,
            across_m: across,
            depth: None,
            clearance: None,
            tide: None,
        }
    }

    #[test]
    fn warnings_in_plain_words() {
        let w = |h, unit| warning(&h, 90.0, 5.0, unit);
        assert_eq!(
            w(hazard(1, "rock", 740.0, -60.0), DepthUnit::Metres),
            "Rock ahead, slightly to port"
        );
        assert_eq!(
            w(hazard(1, "buoy", 1852.0, 10.0), DepthUnit::Metres),
            "Buoy ahead"
        );
        assert_eq!(
            w(hazard(1, "shallow", 135.0, 50.0), DepthUnit::Feet),
            "Shallow water (under 16 ft) ahead, slightly to starboard"
        );
        assert_eq!(
            w(hazard(1, "land", 4.0, 0.0), DepthUnit::Metres),
            "Land ahead"
        );
        // Too low for the mast: heights in feet where depths are in fathoms.
        let bridge = enc::ahead::Hazard {
            clearance: Some(12.2),
            ..hazard(1, "bridge", 900.0, 0.0)
        };
        assert_eq!(
            w(bridge, DepthUnit::Fathoms),
            "Low bridge ahead: 40 ft clearance"
        );
        let opening = enc::ahead::Hazard {
            clearance: Some(7.6),
            ..hazard(1, "opening bridge", 900.0, 0.0)
        };
        assert_eq!(
            w(opening, DepthUnit::Metres),
            "Opening bridge ahead: 7.6 m clearance when closed"
        );
        assert_eq!(
            w(hazard(1, "power line", 900.0, -60.0), DepthUnit::Feet),
            "Power line ahead, slightly to port: clearance unknown"
        );
        // Harbour structures.
        assert_eq!(
            w(hazard(1, "breakwater", 300.0, 0.0), DepthUnit::Feet),
            "Breakwater ahead"
        );
        let hidden = |tide| enc::ahead::Hazard {
            tide: Some(tide),
            ..hazard(1, "pile", 300.0, 70.0)
        };
        assert_eq!(
            w(hidden("submerged"), DepthUnit::Feet),
            "Submerged pile ahead, slightly to starboard"
        );
        assert_eq!(
            w(hidden("covers"), DepthUnit::Feet),
            "Pile ahead, slightly to starboard (covers at high tide)"
        );
    }

    #[test]
    fn says_when_the_charts_show_less() {
        let spot = charts::Pos {
            lon: -122.4,
            lat: 47.6,
        };
        assert_eq!(charts_ahead(false, None), None);
        let less = charts_ahead(false, Some(spot)).unwrap();
        assert_eq!(
            (less.detail, less.download),
            (Detail::Less, Some([47.6, -122.4]))
        );
        // Nothing charted: said whether or not there's a chart to download.
        let none = charts_ahead(true, None).unwrap();
        assert_eq!((none.detail, none.download), (Detail::None, None));
        assert_eq!(charts_ahead(true, Some(spot)).unwrap().detail, Detail::None);

        // Held a few seconds after it was last so, and gone after that.
        let start = Instant::now();
        let mut held = None;
        let at = |s| start + Duration::from_secs(s);
        assert_eq!(hold(Some(less), &mut held, at(0)), Some(less));
        assert_eq!(hold(None, &mut held, at(8)), Some(less));
        assert_eq!(hold(None, &mut held, at(10)), None);
        assert_eq!(hold(None, &mut held, at(11)), None);
        // What's found now replaces what was held.
        hold(Some(less), &mut held, at(20));
        assert_eq!(hold(Some(none), &mut held, at(22)), Some(none));
    }

    #[test]
    fn acknowledging() {
        // 3 m/s (about 6 kn): a minute is 180 m.
        let view = AheadView {
            active: true,
            length_m: 2000.0,
            half_width_m: 90.0,
            hazards: [
                hazard(1, "rock", 100.0, 0.0), // close and straight ahead: can't be acked
                hazard(2, "wreck", 120.0, -70.0), // close but to port: can
                hazard(3, "rock", 900.0, 0.0), // ahead but minutes away: can
            ]
            .into_iter()
            .map(|hazard| HazardView {
                hazard,
                acked: false,
                seconds: 0.0,
            })
            .collect(),
            ..AheadView::default()
        };
        let mut acked = Acked::default();
        let v = refresh(view.clone(), &mut acked, 3.0, 5.0, DepthUnit::Metres);
        assert!(v.alert && !v.can_ack, "the nearest can't be acknowledged");
        assert!(may_ack(&v.hazards[1].hazard, 90.0, 3.0, &acked));
        assert!(may_ack(&v.hazards[2].hazard, 90.0, 3.0, &acked));
        // The ones that may be acknowledged are (the wreck close to port, the rock minutes
        // away); the warning stays on the one that may not.
        acked.near.insert(2);
        acked.far.insert(3);
        let v = refresh(view.clone(), &mut acked, 3.0, 5.0, DepthUnit::Metres);
        assert_eq!(v.warning.as_deref(), Some("Rock ahead"));
        assert!(v.hazards[1].acked && v.hazards[2].acked && !v.hazards[0].acked);
        // The far rock comes within the minute: warned about again, and no OK for it now,
        // even once the nearer rock is gone. The wreck acknowledged close to port holds.
        let mut later = view;
        later.hazards.remove(0);
        if let Some(rock) = later.hazards.get_mut(1) {
            rock.hazard.along_m = 150.0;
        }
        let v = refresh(later, &mut acked, 3.0, 5.0, DepthUnit::Metres);
        assert!(v.hazards[0].acked, "the wreck stays acknowledged");
        assert!(!v.hazards[1].acked && v.alert && !v.can_ack, "{v:?}");
        assert_eq!(v.warning.as_deref(), Some("Rock ahead"));
    }

    #[test]
    fn a_chime_for_each_new_warning_the_alarm_close_ahead() {
        // 3 m/s: a minute is 180 m.
        let view = |hazards: &[(i64, f64, f64)]| AheadView {
            active: true,
            length_m: 2000.0,
            half_width_m: 90.0,
            hazards: hazards
                .iter()
                .map(|&(key, along, across)| HazardView {
                    hazard: hazard(key, "rock", along, across),
                    acked: false,
                    seconds: 0.0,
                })
                .collect(),
            ..AheadView::default()
        };
        let mut acked = Acked::default();
        // A rock minutes away: a chime, no alarm; looked at again, no second chime.
        let v = refresh(
            view(&[(1, 900.0, 0.0)]),
            &mut acked,
            3.0,
            5.0,
            DepthUnit::Metres,
        );
        assert_eq!((v.chime, v.sounding), (1, false));
        let v = refresh(
            view(&[(1, 800.0, 0.0)]),
            &mut acked,
            3.0,
            5.0,
            DepthUnit::Metres,
        );
        assert_eq!((v.chime, v.sounding), (1, false));
        // Within the minute, straight ahead: the alarm (no chime: it's not a new warning).
        let v = refresh(
            view(&[(1, 150.0, 0.0)]),
            &mut acked,
            3.0,
            5.0,
            DepthUnit::Metres,
        );
        assert_eq!((v.chime, v.sounding), (1, true));
        // Silenced: quiet while it's there.
        acked.silenced.insert(1);
        let v = refresh(
            view(&[(1, 120.0, 0.0)]),
            &mut acked,
            3.0,
            5.0,
            DepthUnit::Metres,
        );
        assert_eq!((v.chime, v.sounding), (1, false));
        // Another close straight ahead becomes the warning: the alarm again, not a chime.
        let v = refresh(
            view(&[(2, 100.0, 0.0), (1, 110.0, 0.0)]),
            &mut acked,
            3.0,
            5.0,
            DepthUnit::Metres,
        );
        assert_eq!((v.chime, v.sounding), (1, true));
        // One appearing off to the side, close: may be acknowledged, so a chime.
        let mut acked = Acked::default();
        let v = refresh(
            view(&[(3, 100.0, -70.0)]),
            &mut acked,
            3.0,
            5.0,
            DepthUnit::Metres,
        );
        assert_eq!((v.chime, v.sounding), (1, false));
    }
}
