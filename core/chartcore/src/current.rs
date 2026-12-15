//! Tidal currents on the chart and in the card (FR-ENV-002): an arrow at each place in view for the
//! time shown, and, for a place tapped, its speed now and the day's curve with its slacks and
//! strongest flows. Predicted on the device from the bundle built into the app (tides::currents),
//! so no internet is needed (hard rule 3).
//!
//! Speeds are knots along the channel, flood positive. Places with constants (harmonic) are
//! predicted; the others (subordinate) have the times and strengths of their turns from NOAA and a
//! curve drawn between, so they say they are estimated.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use enc::explain::length;
use serde::Serialize;
use tides::currents::{Bundle, Event, EventKind, Kind, SLACK_KN, Station, Track, Trend};

use crate::tide::{tidy_name, unit_of};
use crate::{SharedState, clock, lock};

/// A point of the curve every 10 minutes, as the tide's is.
const CURVE_STEP_S: f64 = 600.0;
/// The longest curve asked for: only a guard on the work done.
const MAX_SPAN_S: f64 = 3.0 * 86_400.0;
/// Arrows for no more places than this (a screenful at the zoom they are drawn from is far fewer).
const MAX_ARROWS: usize = 700;
/// How far ahead the next turn is looked for (a diurnal place has one every 6 hours or so).
const NEXT_S: f64 = 2.0 * 86_400.0;
/// A subordinate place's turns are kept for this long around when they were first asked for, so
/// the map follows the time slider without finding them again.
const TRACK_S: f64 = 2.0 * 86_400.0;

/// The places, read the first time they are asked for. Built into the app, so one for the
/// process, shared by every core, as is `TRACKS`, found from it.
fn bundle() -> Option<&'static Bundle> {
    static BUNDLE: OnceLock<Option<Bundle>> = OnceLock::new();
    BUNDLE.get_or_init(|| Bundle::builtin().ok()).as_ref()
}

/// Subordinate places' turns found from `bundle()`, by place: cleared whole past
/// `MAX_TRACKS`, as the map asks for a few hundred at most.
static TRACKS: OnceLock<Mutex<HashMap<String, Track>>> = OnceLock::new();
const MAX_TRACKS: usize = 3000;

/// A turn of the current, for the card's list.
#[derive(Debug, Clone, Serialize)]
pub struct EventView {
    pub unix: f64,
    /// "slack", "flood" (the strongest flood) or "ebb".
    pub kind: &'static str,
    /// Knots, flood positive; zero at slack.
    pub kn: f64,
}

/// The answer to the latest question about a place.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CurrentView {
    /// A new `seq` means a new answer.
    pub seq: u64,
    /// The spot tapped, to match the answer with the tap.
    pub lat: f64,
    pub lon: f64,
    pub id: String,
    pub name: String,
    /// Between known times rather than predicted from constants.
    pub estimated: bool,
    /// How deep the prediction is, in the sailor's unit: "18 ft".
    pub depth: Option<String>,
    pub flood_deg: f64,
    pub ebb_deg: f64,
    /// Below this many knots it is slack: the band the graph shades.
    pub slack_kn: f64,
    /// The time shown, unix seconds.
    pub at: f64,
    /// Knots, flood positive.
    pub kn: Option<f64>,
    pub from: f64,
    pub to: f64,
    /// [unix, knots] from `from` to `to`.
    pub curve: Vec<[f64; 2]>,
    /// The turns from `from` to `to`.
    pub events: Vec<EventView>,
    /// The next turn after the time shown: a slack or a strongest flow, whichever comes first.
    pub next: Option<EventView>,
}

/// What the map has to show: the arrows themselves are fetched with `Core::current_arrows_json`
/// when `seq` changes (they are big, and the state is sent often).
#[derive(Debug, Clone, Serialize)]
pub struct ArrowsView {
    pub seq: u64,
    /// The time they are for, unix seconds.
    pub at: f64,
    pub count: usize,
    /// The arrows themselves, fetched apart.
    #[serde(skip)]
    pub json: String,
}

fn round(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k
}

fn event(e: &Event) -> EventView {
    EventView {
        unix: e.unix.round(),
        kind: match e.kind {
            EventKind::SlackBeforeFlood | EventKind::SlackBeforeEbb => "slack",
            EventKind::MaxFlood => "flood",
            EventKind::MaxEbb => "ebb",
        },
        kn: round(e.kn, 2),
    }
}

/// The way the water runs at a speed: the flood's direction, or the ebb's.
fn heading(s: &Station, kn: f64) -> f64 {
    if kn >= 0.0 { s.flood_deg } else { s.ebb_deg }
}

/// A subordinate place's turns, found once for a stretch of time.
fn track(b: &Bundle, id: &str, at: f64) -> Option<Track> {
    // A cache: after a panic elsewhere its tracks are still whole ones, as `crate::lock`'s are.
    let mut tracks = TRACKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(t) = tracks.get(id).filter(|t| t.covers(at)) {
        return Some(t.clone());
    }
    // Around the time asked for, so sliding either way stays inside it for a while.
    let t = b.track(id, at - TRACK_S, at + TRACK_S)?;
    if tracks.len() > MAX_TRACKS {
        tracks.clear();
    }
    tracks.insert(id.to_string(), t.clone());
    Some(t)
}

/// The speed of a place at a time and what it is doing, harmonic or subordinate, as the map
/// draws it.
fn read_of(b: &Bundle, s: &Station, at: f64) -> Option<(tides::currents::Speed, Trend)> {
    match s.kind {
        Kind::Harmonic => Some((b.speed(&s.id, at)?, b.trend(&s.id, at)?)),
        Kind::Subordinate => {
            let t = track(b, &s.id, at)?;
            Some((t.speed(at)?, t.trend(at)?))
        }
    }
}

/// The places within the box, as GeoJSON arrows for the time `at`: `heading` (the way the water
/// runs, degrees true), `kn` (its speed), `kind` ("harmonic" or "subordinate": one is drawn
/// hollow, a direction and no promised speed) and `trend` ("building", "easing", "peak" or
/// "slack": where the dot goes). Returns the text and how many there are.
pub fn arrows_geojson(west: f64, south: f64, east: f64, north: f64, at: f64) -> (String, usize) {
    let features: Vec<serde_json::Value> = bundle()
        .into_iter()
        .flat_map(Bundle::iter)
        .filter(|s| s.lat >= south && s.lat <= north && in_longitudes(s.lon, west, east))
        .take(MAX_ARROWS)
        .filter_map(|s| {
            let (speed, trend) = read_of(bundle()?, s, at)?;
            Some(serde_json::json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [s.lon, s.lat] },
                "properties": {
                    "heading": heading(s, speed.kn).rem_euclid(360.0).round(),
                    "kn": round(speed.kn.abs(), 1),
                    "kind": if speed.estimated { "subordinate" } else { "harmonic" },
                    "trend": match trend {
                        Trend::Slack => "slack",
                        Trend::Building => "building",
                        Trend::Peak => "peak",
                        Trend::Easing => "easing",
                    },
                },
            }))
        })
        .collect();
    let count = features.len();
    (
        serde_json::json!({ "type": "FeatureCollection", "features": features }).to_string(),
        count,
    )
}

/// Whether a longitude is between two, the box possibly crossing the date line.
fn in_longitudes(lon: f64, west: f64, east: f64) -> bool {
    if west <= east {
        lon >= west && lon <= east
    } else {
        lon >= west || lon <= east
    }
}

/// A chart's view changed (`view`, docs/10 §10.12), or the time: the arrows for the places in
/// this box. In the background, as places with offsets take a moment to work out on the Pi.
/// Nonsense is ignored.
pub fn arrows(shared: &SharedState, view: &str, west: f64, south: f64, east: f64, north: f64) {
    let sane = [west, south, east, north].iter().all(|v| v.is_finite())
        && south.abs() <= 90.0
        && north.abs() <= 90.0
        && west.abs() <= 360.0
        && east.abs() <= 360.0;
    if !sane {
        return;
    }
    let (seq, at) = {
        let mut s = lock(shared);
        (s.current_arrows.ask(view), clock::now_unix(&s))
    };
    let shared = Arc::clone(shared);
    let view = view.to_string();
    tokio::task::spawn_blocking(move || {
        // A newer question while this waited for a thread (the slider moving, on a small
        // computer): don't work out what will be thrown away.
        if !lock(&shared).current_arrows.is_latest(&view, seq) {
            return;
        }
        let (json, count) = arrows_geojson(west, south, east, north, at);
        // An answer that arrives after a newer question's is dropped.
        lock(&shared).current_arrows.answer(
            &view,
            seq,
            ArrowsView {
                seq,
                at,
                count,
                json,
            },
        );
    });
}

/// No arrows are showing in `view` (the layer off, or too far out).
pub fn arrows_clear(shared: &SharedState, view: &str) {
    lock(shared).current_arrows.clear(view);
}

/// What a shell asks of the place at a spot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ask {
    /// A place this close to the spot is the one asked about, metres.
    pub reach_m: f64,
    /// The curve's span, unix seconds.
    pub from: f64,
    pub to: f64,
}

impl Ask {
    fn valid(&self) -> bool {
        self.reach_m.is_finite()
            && self.reach_m > 0.0
            && self.from.is_finite()
            && self.to.is_finite()
            && self.from < self.to
            && self.to - self.from <= MAX_SPAN_S
    }
}

/// The place at a spot, again: another time, or a new tap. None where there is no place within
/// reach. In the background.
pub fn current_at(shared: &SharedState, lat: f64, lon: f64, ask: Ask) {
    let ok = lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && ask.valid();
    if !ok {
        return;
    }
    let (seq, unit, at) = {
        let mut s = lock(shared);
        (
            s.current_asked.ask(),
            unit_of(&s.settings.view.values),
            clock::now_unix(&s),
        )
    };
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let view = answer(lat, lon, &ask, unit, at);
        let mut s = lock(&shared);
        if s.current_asked.is(seq) {
            s.current = view.map(|v| CurrentView { seq, ..v });
        }
    });
}

/// A dashboard's Current tile: the place nearest a spot (the boat) within reach, its speed now
/// and turns, kept as `view`'s answer (one per tile) so it doesn't take the chart's card. In the
/// background.
pub fn current_view(shared: &SharedState, view: &str, lat: f64, lon: f64, ask: Ask) {
    let ok = lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && ask.valid();
    if !ok {
        return;
    }
    let (seq, unit, at) = {
        let mut s = lock(shared);
        let seq = s.current_views.ask(view);
        (seq, unit_of(&s.settings.view.values), clock::now_unix(&s))
    };
    let shared = Arc::clone(shared);
    let view = view.to_string();
    tokio::task::spawn_blocking(move || {
        let answer = answer(lat, lon, &ask, unit, at);
        let mut s = lock(&shared);
        match answer {
            Some(a) => {
                s.current_views.answer(&view, seq, CurrentView { seq, ..a });
            }
            // None near: no answer (the tile says so), not the last place's.
            None => s.current_views.clear(&view),
        }
    });
}

/// Nothing is showing the card any more.
pub fn clear(shared: &SharedState) {
    let mut s = lock(shared);
    s.current_asked.ask();
    s.current = None;
}

fn answer(
    lat: f64,
    lon: f64,
    ask: &Ask,
    unit: enc::explain::DepthUnit,
    at: f64,
) -> Option<CurrentView> {
    let b = bundle()?;
    let s = b.nearest(lat, lon, ask.reach_m)?;
    let steps = ((ask.to - ask.from) / CURVE_STEP_S).ceil() as usize;
    let times: Vec<f64> = (0..=steps)
        .map(|i| (ask.from + i as f64 * CURVE_STEP_S).min(ask.to))
        .collect();
    let speeds = b.speeds(&s.id, &times)?;
    let now = b.speed(&s.id, at);
    Some(CurrentView {
        seq: 0,
        lat,
        lon,
        id: s.id.clone(),
        name: tidy_name(&s.name),
        estimated: s.kind == Kind::Subordinate,
        depth: s.depth_m.map(|d| length(d, unit)),
        flood_deg: s.flood_deg,
        ebb_deg: s.ebb_deg,
        slack_kn: SLACK_KN,
        at,
        kn: now.map(|v| round(v.kn, 2)),
        from: ask.from,
        to: ask.to,
        curve: times
            .iter()
            .zip(speeds)
            .filter_map(|(&t, v)| v.map(|v| [t, round(v.kn, 2)]))
            .collect(),
        events: b
            .events(&s.id, ask.from, ask.to)
            .unwrap_or_default()
            .iter()
            .map(event)
            .collect(),
        next: b
            .events(&s.id, at, at + NEXT_S)
            .unwrap_or_default()
            .iter()
            .find(|e| e.unix > at)
            .map(event),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-03 00:00 UTC.
    const DAY: f64 = 1_793_664_000.0;
    /// Deception Pass (Narrows).
    const DECEPTION: (f64, f64) = (48.4062, -122.6431);

    #[test]
    fn a_place_tapped_gives_its_day() {
        let ask = Ask {
            reach_m: 500.0,
            from: DAY,
            to: DAY + 86_400.0,
        };
        let v = answer(
            DECEPTION.0,
            DECEPTION.1,
            &ask,
            enc::explain::DepthUnit::Feet,
            DAY + 8.0 * 3600.0 + 40.0 * 60.0,
        )
        .expect("a place");
        assert_eq!(v.id, "PUG1701");
        assert!(!v.estimated);
        assert_eq!(v.depth.as_deref(), Some("18 ft"));
        assert_eq!(v.curve.len(), 145);
        // Just past the strongest ebb of the day: NOAA's table says 4.15 kn at 08:28.
        assert!(v.kn.is_some_and(|k| (k + 4.15).abs() < 0.3), "{:?}", v.kn);
        assert!(v.events.iter().any(|e| e.kind == "ebb"));
        // Just after the strongest ebb, the next turn is the slack that ends it.
        let next = v.next.as_ref().expect("a next turn");
        assert_eq!(next.kind, "slack");
        assert!(next.unix > v.at && next.unix - v.at < 4.0 * 3600.0);
        // Nothing near: no card.
        let far = Ask {
            reach_m: 100.0,
            ..ask
        };
        assert!(answer(0.0, -30.0, &far, enc::explain::DepthUnit::Feet, DAY).is_none());
    }

    #[test]
    fn arrows_for_the_places_in_view() {
        let (json, count) = arrows_geojson(-123.0, 48.0, -122.0, 48.8, DAY + 8.0 * 3600.0);
        assert!(count > 5, "{count} places");
        let g: serde_json::Value = serde_json::from_str(&json).expect("json");
        let f = g["features"].as_array().expect("features");
        assert_eq!(f.len(), count);
        let first = f.first().expect("a place");
        for key in ["heading", "kn", "kind", "trend"] {
            assert!(first["properties"].get(key).is_some(), "{key}");
        }
        // The same view a moment later reads the turns already found.
        let (_, again) = arrows_geojson(-123.0, 48.0, -122.0, 48.8, DAY + 8.0 * 3600.0 + 60.0);
        assert_eq!(again, count);
        // The date line: a box from 170 east to 170 west holds longitude 175 east.
        assert!(in_longitudes(175.0, 170.0, -170.0) && !in_longitudes(0.0, 170.0, -170.0));
    }
}
