//! Tidal currents (FR-ENV-002): NOAA's current stations, built into the app like the tide ones
//! (`data/currents.json`, made by `tools/tides/build-currents.py`), so nothing needs the internet.
//!
//! A *harmonic* place has constants, and its speed along the channel is predicted for any time with
//! the tides' [`Harmonic`](crate::Harmonic) sum of constituents, in knots, plus a mean flow (without
//! that the speed is half a knot out at Deception Pass and slack up to an hour). Positive is flood,
//! negative ebb. A *subordinate* place has only offsets from a reference station: the times and
//! strengths of its slack and strongest flows are the reference's, moved and scaled, and between
//! them the speed is a smooth curve, so an estimate. Places NOAA calls weak and variable have no
//! predictions and aren't in the file.
//!
//! Untrusted input like the other parsers: errors, never panics.

use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;

use serde::Deserialize;

use crate::{Constituent, Harmonic as Predictor, constituents};

/// The largest time offset believed, in minutes: NOAA's are minutes to a few hours, and more
/// would make the search for the reference's turns long.
const MAX_CURRENT_OFFSET_MINUTES: f64 = 12.0 * 60.0;
/// How far around a time the reference's turns are looked for, beyond the place's own offsets:
/// a cycle is about 6 hours from slack to slack (more where the tide is diurnal).
const GUARD_S: f64 = 8.0 * 3600.0;
/// Looking for slack: the speed is read every 6 minutes, like NOAA's tables.
const STEP_S: f64 = 360.0;
/// A current is near its strongest when it is this share of the peak of its flow or more.
pub const PEAK_SHARE: f64 = 0.95;
/// Below this a current is called slack, in the map's rings and the card's shaded band (knots).
/// Gentle enough for any boat to go through.
pub const SLACK_KN: f64 = 0.3;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a current station file: {0}")]
    Json(String),
    #[error("the file is version {0}; this app reads version 2")]
    Version(u32),
    #[error("{0} is not usable")]
    Bad(&'static str),
}

/// How a place is predicted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Constants of its own: any time, any speed.
    Harmonic,
    /// Offsets from another station: times of slack and strongest flow, the rest estimated.
    Subordinate,
}

/// Where a subordinate place differs from its reference.
#[derive(Debug, Clone, Copy)]
struct Offsets {
    /// Minutes later than the reference: slack before flood, strongest flood, slack before ebb,
    /// strongest ebb.
    minutes: [f64; 4],
    /// The reference's strongest flood and ebb, times these.
    ratio: [f64; 2],
}

/// A place with current predictions.
#[derive(Debug, Clone)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub kind: Kind,
    /// Metres below the surface the prediction is for, where NOAA says.
    pub depth_m: Option<f64>,
    /// The way the water runs on the flood and on the ebb, degrees true.
    pub flood_deg: f64,
    pub ebb_deg: f64,
    /// Into `Bundle::profiles`: its own constants, or its reference's.
    profile: usize,
    offsets: Option<Offsets>,
}

/// What a turn of the current is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    SlackBeforeFlood,
    SlackBeforeEbb,
    MaxFlood,
    MaxEbb,
}

impl EventKind {
    pub fn is_slack(self) -> bool {
        matches!(
            self,
            EventKind::SlackBeforeFlood | EventKind::SlackBeforeEbb
        )
    }
}

/// A slack or a strongest flow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    pub unix: f64,
    pub kind: EventKind,
    /// Knots, flood positive; zero at slack.
    pub kn: f64,
}

/// The speed along the channel at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Speed {
    /// Knots, flood positive.
    pub kn: f64,
    /// Drawn between known times, not predicted from constants.
    pub estimated: bool,
}

/// The turns of a subordinate place over a span of time, see [`Bundle::track`].
#[derive(Debug, Clone)]
pub struct Track {
    from: f64,
    to: f64,
    turns: Vec<Event>,
}

impl Track {
    /// Whether `unix` is within the span this was made for.
    pub fn covers(&self, unix: f64) -> bool {
        unix >= self.from && unix <= self.to
    }

    /// The estimated speed at `unix`, within the span.
    pub fn speed(&self, unix: f64) -> Option<Speed> {
        if self.covers(unix) {
            between(&self.turns, unix)
        } else {
            None
        }
    }

    /// What the current is doing at `unix`, within the span. The curve between a slack and its
    /// strongest flow is a quarter sine, so it is within [`PEAK_SHARE`] of the peak for the last
    /// part of the way.
    pub fn trend(&self, unix: f64) -> Option<Trend> {
        let speed = self.speed(unix)?;
        if speed.kn.abs() < SLACK_KN {
            return Some(Trend::Slack);
        }
        let after = self.turns.iter().position(|e| e.unix > unix)?;
        let a = self.turns.get(after.checked_sub(1)?)?;
        let b = self.turns.get(after)?;
        let fraction = (unix - a.unix) / (b.unix - a.unix);
        // The share of the way from slack to peak where the speed reaches PEAK_SHARE of it.
        let near = PEAK_SHARE.asin() / FRAC_PI_2;
        Some(match (a.kind.is_slack(), b.kind.is_slack()) {
            (true, false) if fraction < near => Trend::Building,
            (false, true) if fraction > 1.0 - near => Trend::Easing,
            (true, true) => Trend::Slack,
            _ => Trend::Peak,
        })
    }
}

/// What the current is doing at a time: the map draws the dot at the base of the arrow while it
/// builds, at the tip while it eases, none near the strongest, a ring at slack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    /// Slower than [`SLACK_KN`].
    Slack,
    /// Getting stronger.
    Building,
    /// Within [`PEAK_SHARE`] of the strongest of this flow.
    Peak,
    /// Getting weaker.
    Easing,
}

#[derive(Deserialize)]
struct File {
    version: u32,
    constituents: Vec<String>,
    profiles: Vec<ProfileEntry>,
    stations: Vec<StationEntry>,
}
#[derive(Deserialize)]
struct ProfileEntry {
    /// Knots.
    mean: f64,
    /// (index into the file's constituent names, amplitude in knots, phase in degrees)
    c: Vec<(usize, f64, f64)>,
}
#[derive(Deserialize)]
struct StationEntry {
    id: String,
    name: String,
    lat: f64,
    lon: f64,
    kind: String,
    #[serde(default)]
    depth: Option<f64>,
    /// A harmonic place's own profile.
    #[serde(default)]
    p: Option<usize>,
    /// A subordinate place's reference profile.
    #[serde(rename = "ref", default)]
    reference: Option<usize>,
    flood: f64,
    ebb: f64,
    #[serde(default)]
    t: Option<[f64; 4]>,
    #[serde(default)]
    a: Option<[f64; 2]>,
}

/// All the places.
#[derive(Debug, Clone)]
pub struct Bundle {
    stations: Vec<Station>,
    profiles: Vec<Predictor>,
    by_id: HashMap<String, usize>,
}

/// The file built into the app.
const BUILTIN: &str = include_str!("../data/currents.json");

fn finite(values: &[f64], what: &'static str) -> Result<(), Error> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(Error::Bad(what))
    }
}

impl Bundle {
    /// The file built into the app.
    pub fn builtin() -> Result<Bundle, Error> {
        Bundle::parse(BUILTIN)
    }

    pub fn parse(text: &str) -> Result<Bundle, Error> {
        let file: File = serde_json::from_str(text).map_err(|e| Error::Json(e.to_string()))?;
        if file.version != 2 {
            return Err(Error::Version(file.version));
        }
        let defs: Vec<_> = file
            .constituents
            .iter()
            .map(|n| constituents::find(n))
            .collect();
        let mut profiles = Vec::with_capacity(file.profiles.len());
        for p in file.profiles {
            finite(&[p.mean], "a mean flow")?;
            let mut list = Vec::with_capacity(p.c.len());
            for (i, amplitude, phase) in p.c {
                finite(&[amplitude, phase], "an amplitude or phase")?;
                let def = defs
                    .get(i)
                    .copied()
                    .flatten()
                    .ok_or(Error::Bad("a constituent"))?;
                list.push(Constituent {
                    def,
                    amplitude,
                    phase_deg: phase,
                });
            }
            // In knots: the mean flow plus the constituents' sum.
            profiles.push(Predictor {
                constituents: list,
                mean: p.mean,
            });
        }
        let mut stations = Vec::with_capacity(file.stations.len());
        for s in file.stations {
            finite(&[s.lat, s.lon, s.flood, s.ebb], "a position or direction")?;
            let (kind, profile, offsets) = match (s.kind.as_str(), s.p, s.reference, s.t, s.a) {
                ("h", Some(p), _, _, _) => (Kind::Harmonic, p, None),
                ("s", _, Some(r), Some(minutes), Some(ratio)) => {
                    finite(&minutes, "a time offset")?;
                    finite(&ratio, "an amplitude ratio")?;
                    if minutes.iter().any(|m| m.abs() > MAX_CURRENT_OFFSET_MINUTES) {
                        return Err(Error::Bad("a time offset"));
                    }
                    (Kind::Subordinate, r, Some(Offsets { minutes, ratio }))
                }
                _ => return Err(Error::Bad("a station's kind")),
            };
            if profile >= profiles.len() {
                return Err(Error::Bad("a profile index"));
            }
            stations.push(Station {
                id: s.id,
                name: s.name,
                lat: s.lat,
                lon: s.lon,
                kind,
                depth_m: s.depth.filter(|d| d.is_finite()),
                flood_deg: s.flood,
                ebb_deg: s.ebb,
                profile,
                offsets,
            });
        }
        let by_id = stations
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.clone(), i))
            .collect();
        Ok(Bundle {
            stations,
            profiles,
            by_id,
        })
    }

    pub fn len(&self) -> usize {
        self.stations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stations.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Station> {
        self.stations.iter()
    }

    pub fn get(&self, id: &str) -> Option<&Station> {
        self.by_id.get(id).and_then(|&i| self.stations.get(i))
    }

    /// The place nearest to a spot, if one is within `max_m` metres.
    pub fn nearest(&self, lat: f64, lon: f64, max_m: f64) -> Option<&Station> {
        self.stations
            .iter()
            .map(|s| (crate::bundle::distance_m(lat, lon, s.lat, s.lon), s))
            .filter(|(d, _)| *d <= max_m)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, s)| s)
    }

    fn predictor(&self, s: &Station) -> Option<&Predictor> {
        self.profiles.get(s.profile)
    }

    /// The slacks and strongest flows from `from` to `to` (unix seconds), in order.
    pub fn events(&self, id: &str, from: f64, to: f64) -> Option<Vec<Event>> {
        let s = self.get(id)?;
        let mut all = self.all_events(s, from, to)?;
        all.retain(|e| e.unix >= from && e.unix <= to);
        Some(all)
    }

    /// The speed at `unix` seconds.
    pub fn speed(&self, id: &str, unix: f64) -> Option<Speed> {
        self.speeds(id, &[unix])?.into_iter().next().flatten()
    }

    /// The speed at each of `times` (any order). The turns around them are found once, so a
    /// day's curve costs little more than a point.
    pub fn speeds(&self, id: &str, times: &[f64]) -> Option<Vec<Option<Speed>>> {
        let s = self.get(id)?;
        let p = self.predictor(s)?;
        if s.offsets.is_none() {
            return Some(
                times
                    .iter()
                    .map(|&t| {
                        Some(Speed {
                            kn: p.value(t),
                            estimated: false,
                        })
                    })
                    .collect(),
            );
        }
        let first = times.iter().copied().fold(f64::INFINITY, f64::min);
        let last = times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !first.is_finite() {
            return Some(Vec::new());
        }
        let track = self.track(id, first, last)?;
        Some(times.iter().map(|&t| track.speed(t)).collect())
    }

    /// What the current at `id` is doing at `unix`.
    pub fn trend(&self, id: &str, unix: f64) -> Option<Trend> {
        let s = self.get(id)?;
        if s.offsets.is_some() {
            return self.track(id, unix, unix)?.trend(unix);
        }
        Some(trend_of(self.predictor(s)?, unix))
    }

    /// A subordinate place's turns from `from` to `to`, to read many speeds from without finding
    /// them again (a map of places at a time that moves a little at once). None for a harmonic
    /// place, whose speed is cheap to ask for directly.
    pub fn track(&self, id: &str, from: f64, to: f64) -> Option<Track> {
        let s = self.get(id)?;
        s.offsets?;
        Some(Track {
            from,
            to,
            turns: self.all_events(s, from, to)?,
        })
    }

    /// Every turn from `from` to `to` and a margin around, for a place of either kind.
    fn all_events(&self, s: &Station, from: f64, to: f64) -> Option<Vec<Event>> {
        let p = self.predictor(s)?;
        let Some(o) = s.offsets else {
            return Some(turns_of(p, from, to));
        };
        // Far enough around that the turns either side of every time asked about are found, once
        // moved by this place's offsets.
        let shift = o.minutes.iter().fold(0.0f64, |m, x| m.max(x.abs())) * 60.0;
        let guard = GUARD_S + shift;
        let mut out: Vec<Event> = turns_of(p, from - guard, to + guard)
            .into_iter()
            .map(|e| {
                let (minutes, ratio) = match e.kind {
                    EventKind::SlackBeforeFlood => (o.minutes[0], 0.0),
                    EventKind::MaxFlood => (o.minutes[1], o.ratio[0]),
                    EventKind::SlackBeforeEbb => (o.minutes[2], 0.0),
                    EventKind::MaxEbb => (o.minutes[3], o.ratio[1]),
                };
                Event {
                    unix: e.unix + minutes * 60.0,
                    kind: e.kind,
                    kn: if e.kind.is_slack() { 0.0 } else { e.kn * ratio },
                }
            })
            .collect();
        out.sort_by(|a, b| a.unix.total_cmp(&b.unix));
        Some(out)
    }
}

/// The slacks (where the speed changes sign) and strongest flows of a predicted speed, a margin
/// around `from` to `to`.
fn turns_of(p: &Predictor, from: f64, to: f64) -> Vec<Event> {
    let mut out = Vec::new();
    let (mut t, mut before) = (from - STEP_S, p.value(from - STEP_S));
    while t < to + STEP_S {
        let next = p.value(t + STEP_S);
        if (before < 0.0) != (next < 0.0) {
            // Narrow the sign change to a second or so.
            let (mut lo, mut hi) = (t, t + STEP_S);
            for _ in 0..10 {
                let mid = (lo + hi) / 2.0;
                if (p.value(mid) < 0.0) == (before < 0.0) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            out.push(Event {
                unix: (lo + hi) / 2.0,
                kind: if next >= 0.0 {
                    EventKind::SlackBeforeFlood
                } else {
                    EventKind::SlackBeforeEbb
                },
                kn: 0.0,
            });
        }
        before = next;
        t += STEP_S;
    }
    for e in p.turns(from - STEP_S, to + STEP_S) {
        // A high that is still ebbing isn't a strongest flood, nor a low a strongest ebb.
        if e.high && e.value > 0.0 {
            out.push(Event {
                unix: e.unix,
                kind: EventKind::MaxFlood,
                kn: e.value,
            });
        } else if !e.high && e.value < 0.0 {
            out.push(Event {
                unix: e.unix,
                kind: EventKind::MaxEbb,
                kn: e.value,
            });
        }
    }
    out.sort_by(|a, b| a.unix.total_cmp(&b.unix));
    out
}

/// What a place with constants is doing at `t`: its slacks either side and the strongest flow
/// between them are found where it stands, so no turns need keeping.
fn trend_of(p: &Predictor, t: f64) -> Trend {
    let v = p.value(t);
    if v.abs() < SLACK_KN {
        return Trend::Slack;
    }
    let negative = v < 0.0;
    // The nearest slack in a direction (+1 or -1): stepped for in half hours, then narrowed.
    let slack = |way: f64| {
        let mut a = t;
        for _ in 0..24 {
            let b = a + way * 1800.0;
            if (p.value(b) < 0.0) != negative {
                let (mut lo, mut hi) = (a, b);
                for _ in 0..10 {
                    let mid = (lo + hi) / 2.0;
                    if (p.value(mid) < 0.0) == negative {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                return Some((lo + hi) / 2.0);
            }
            a = b;
        }
        None
    };
    let (Some(before), Some(after)) = (slack(-1.0), slack(1.0)) else {
        // Never stops here: nothing to say it is building or easing.
        return Trend::Peak;
    };
    // The strongest flow between: golden-section search, as for the tide's highs and lows.
    let way = if negative { -1.0 } else { 1.0 };
    let (mut lo, mut hi) = (before, after);
    let g = 0.381_966;
    for _ in 0..24 {
        let (x1, x2) = (lo + g * (hi - lo), hi - g * (hi - lo));
        if way * p.value(x1) > way * p.value(x2) {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    let peak_at = (lo + hi) / 2.0;
    let peak = way * p.value(peak_at);
    if v.abs() >= PEAK_SHARE * peak {
        Trend::Peak
    } else if t < peak_at {
        Trend::Building
    } else {
        Trend::Easing
    }
}

/// A subordinate place's speed at `t`: a quarter sine from slack up to the strongest flow and
/// down again to the next slack (the shape of a tidal current), signed by the flow.
fn between(turns: &[Event], t: f64) -> Option<Speed> {
    let after = turns.iter().position(|e| e.unix > t)?;
    let a = turns.get(after.checked_sub(1)?)?;
    let b = turns.get(after)?;
    let fraction = (t - a.unix) / (b.unix - a.unix);
    let kn = match (a.kind.is_slack(), b.kind.is_slack()) {
        (true, false) => b.kn * (FRAC_PI_2 * fraction).sin(),
        (false, true) => a.kn * (FRAC_PI_2 * fraction).cos(),
        (true, true) => 0.0,
        (false, false) => a.kn + (b.kn - a.kn) * fraction,
    };
    Some(Speed {
        kn,
        estimated: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle() -> Bundle {
        Bundle::builtin().expect("the built-in file")
    }

    /// 2026-11-03 00:00 UTC, the day of the NOAA tables checked below.
    const DAY: f64 = 1_793_664_000.0;

    #[test]
    fn the_built_in_file_has_noaas_places() {
        let b = bundle();
        // NOAA lists 866 harmonic and 1,703 subordinate places (2026-11): a few lack data.
        let harmonic = b.iter().filter(|s| s.kind == Kind::Harmonic).count();
        let subordinate = b.iter().filter(|s| s.kind == Kind::Subordinate).count();
        assert!(harmonic > 800, "{harmonic} harmonic places");
        assert!(subordinate > 1500, "{subordinate} subordinate places");
        let deception = b.get("PUG1701").expect("Deception Pass");
        assert_eq!(deception.kind, Kind::Harmonic);
        assert!((deception.flood_deg - 108.0).abs() < 1.0);
        assert!((deception.ebb_deg - 277.0).abs() < 1.0);
    }

    /// NOAA's table for Deception Pass (Narrows) at 18 ft on 2026-11-03 (UTC): ebb 4.15 kn at
    /// 08:28, a flood of 2.66 kn at 03:26, slack at 00:33, 05:41 and 12:05.
    #[test]
    fn deception_pass_agrees_with_noaas_table() {
        let b = bundle();
        let events = b.events("PUG1701", DAY, DAY + 86_400.0).expect("a station");
        let near = |kind, minutes: f64, kn: f64| {
            let t = DAY + minutes * 60.0;
            let e = events
                .iter()
                .find(|e| e.kind == kind && (e.unix - t).abs() < 20.0 * 60.0)
                .unwrap_or_else(|| panic!("no {kind:?} near {minutes}"));
            assert!((e.unix - t).abs() < 6.0 * 60.0, "{kind:?}: {:?}", e);
            assert!((e.kn - kn).abs() < 0.25, "{kind:?}: {} kn", e.kn);
        };
        near(EventKind::SlackBeforeFlood, 33.0, 0.0);
        near(EventKind::MaxFlood, 3.0 * 60.0 + 26.0, 2.66);
        near(EventKind::SlackBeforeEbb, 5.0 * 60.0 + 41.0, 0.0);
        near(EventKind::MaxEbb, 8.0 * 60.0 + 28.0, -4.15);
        // The speed between is a sum of constants, not an estimate, and it's flooding at 03:26.
        let s = b
            .speed("PUG1701", DAY + (3.0 * 60.0 + 26.0) * 60.0)
            .expect("a speed");
        assert!(!s.estimated);
        assert!((s.kn - 2.66).abs() < 0.25, "{} kn", s.kn);
    }

    /// A subordinate place has the reference's turns moved and scaled, and a curve between.
    #[test]
    fn a_subordinate_place_follows_its_reference() {
        let b = bundle();
        let sub = b
            .iter()
            .find(|s| s.kind == Kind::Subordinate)
            .expect("a subordinate place");
        let events = b.events(&sub.id, DAY, DAY + 86_400.0).expect("events");
        assert!(events.len() >= 4, "{events:?}");
        assert!(events.windows(2).all(|w| w[0].unix <= w[1].unix));
        // Midway between a slack and the strongest flow after it, it is under the peak, estimated.
        let w = events
            .windows(2)
            .find(|w| w[0].kind.is_slack() && !w[1].kind.is_slack())
            .expect("a slack then a peak");
        let mid = b
            .speed(&sub.id, (w[0].unix + w[1].unix) / 2.0)
            .expect("a speed");
        assert!(mid.estimated);
        assert!(mid.kn.abs() < w[1].kn.abs() && mid.kn.signum() == w[1].kn.signum());
        // And it is zero at the slack, the peak at the peak.
        let at_slack = b.speed(&sub.id, w[0].unix + 1.0).expect("a speed");
        assert!(at_slack.kn.abs() < 0.05, "{} kn", at_slack.kn);
    }

    /// Deception Pass on 2026-11-03 (UTC), by NOAA's table: slack 00:33, flood 2.66 kn at 03:26,
    /// slack 05:41, ebb 4.15 kn at 08:28.
    #[test]
    fn the_trend_follows_the_cycle() {
        let b = bundle();
        let at = |h: f64, m: f64| DAY + (h * 60.0 + m) * 60.0;
        let trend = |h, m| b.trend("PUG1701", at(h, m)).expect("a trend");
        assert_eq!(trend(0.0, 33.0), Trend::Slack);
        assert_eq!(trend(1.0, 30.0), Trend::Building);
        assert_eq!(trend(3.0, 26.0), Trend::Peak);
        assert_eq!(trend(4.0, 50.0), Trend::Easing);
        assert_eq!(trend(7.0, 0.0), Trend::Building);
        assert_eq!(trend(8.0, 28.0), Trend::Peak);
        assert_eq!(trend(10.0, 30.0), Trend::Easing);
    }

    #[test]
    fn a_subordinate_trend_follows_its_estimated_curve() {
        let b = bundle();
        let sub = b
            .iter()
            .find(|s| s.kind == Kind::Subordinate)
            .expect("a subordinate place");
        let events = b.events(&sub.id, DAY, DAY + 86_400.0).expect("events");
        let up = events
            .windows(2)
            .find(|w| w[0].kind.is_slack() && !w[1].kind.is_slack() && w[1].kn.abs() > 1.0)
            .expect("slack then a peak");
        let down = events
            .windows(2)
            .find(|w| !w[0].kind.is_slack() && w[1].kind.is_slack() && w[0].kn.abs() > 1.0)
            .expect("a peak then slack");
        let at = |w: &[Event], f: f64| w[0].unix + (w[1].unix - w[0].unix) * f;
        assert_eq!(b.trend(&sub.id, at(up, 0.5)), Some(Trend::Building));
        assert_eq!(b.trend(&sub.id, at(up, 0.97)), Some(Trend::Peak));
        assert_eq!(b.trend(&sub.id, at(down, 0.03)), Some(Trend::Peak));
        assert_eq!(b.trend(&sub.id, at(down, 0.5)), Some(Trend::Easing));
    }

    #[test]
    fn junk_is_an_error_not_a_panic() {
        assert!(Bundle::parse("").is_err());
        assert!(Bundle::parse("{}").is_err());
        let wrong = r#"{"version":3,"constituents":[],"profiles":[],"stations":[]}"#;
        assert!(Bundle::parse(wrong).is_err());
        // A profile that isn't there.
        let orphan = r#"{"version":2,"constituents":[],"profiles":[],"stations":[{"id":"x","name":"x","lat":1,"lon":1,"kind":"h","p":3,"flood":0,"ebb":180}]}"#;
        assert!(Bundle::parse(orphan).is_err());
        // A constituent that isn't known.
        let unknown = r#"{"version":2,"constituents":["ZZ"],"profiles":[{"mean":0,"c":[[0,1,1]]}],"stations":[]}"#;
        assert!(Bundle::parse(unknown).is_err());
        // An absurd offset is refused, not searched for.
        let far = r#"{"version":2,"constituents":["M2"],"profiles":[{"mean":0,"c":[[0,1,1]]}],"stations":[{"id":"x","name":"x","lat":1,"lon":1,"kind":"s","ref":0,"flood":0,"ebb":180,"t":[1e12,0,0,0],"a":[1,1]}]}"#;
        assert!(Bundle::parse(far).is_err());
    }
}
