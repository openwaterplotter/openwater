//! "Tide here" (FR-ENV-001): for a spot with a charted depth or clearance, what they are with the
//! predicted tide (the water's depth with the tide's own figures; a danger's depth or a clearance
//! with that object), and the nearest tide station's height now, next high or low and day's curve,
//! with other stations nearby to switch to. A tap on a station (the tides layer) is about that
//! station alone, wherever it stands. Predicted on the device from the bundle built into the app,
//! so no internet is needed (hard rule 3). The answer is in the state as `tide`, in metres above
//! chart datum, with the combined figures already worded in the sailor's unit.
//!
//! These figures are for reading only: the look-ahead, dangers and alarms keep to the charted
//! depths and clearances, with no credit for the tide (FR-ENV-004).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use enc::explain::{DepthUnit, Measure, Reading, height, length};
use serde::Serialize;
use tides::bundle::{Bundle, Entry, Kind, Levels};

use crate::{SharedState, chart_manager, clock, lock};
use settings::keys;

/// How far a station is offered from (NOAA gives no reach, so the panel says how far it is).
const REACH_M: f64 = 50.0 * 1852.0;
/// The nearest station and two others to switch to.
const STATIONS: usize = 3;
/// A point of the curve every 10 minutes: closer than the graph's pixels show.
const CURVE_STEP_S: f64 = 600.0;
/// The longest curve asked for. A day is 23 to 25 hours; this only guards the work done.
const MAX_SPAN_S: f64 = 3.0 * 86_400.0;
/// How far ahead the next high or low is looked for (a diurnal station has one turn in ~12 h,
/// and a nearly flat tide may have long gaps).
const NEXT_TURN_S: f64 = 2.0 * 86_400.0;
/// The panel's combined figures, at most.
const READINGS: usize = 3;

#[derive(Debug, Clone, Serialize)]
pub struct StationView {
    pub id: String,
    pub name: String,
    pub state: String,
    pub lat: f64,
    pub lon: f64,
    pub distance_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Turn {
    pub unix: f64,
    pub height_m: f64,
    pub high: bool,
}

/// The answer to the latest question.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TideView {
    /// A new `seq` means a new answer.
    pub seq: u64,
    pub lat: f64,
    pub lon: f64,
    /// The charted depths with the tide, in words: "Depth 56 ft including estimated tide (46 ft MLLW)".
    /// Empty on a tide station's own tap.
    pub readings: Vec<String>,
    /// The clearances with the tide, for the shell to show with what they're of.
    pub clearances: Vec<ObjectTide>,
    /// The depths over dangers with the tide, likewise.
    pub dangers: Vec<ObjectTide>,
    /// Nearest first; only the one when a station itself was tapped.
    pub stations: Vec<StationView>,
    /// The id of the station the rest is for.
    pub chosen: Option<String>,
    /// The reference station a subordinate one is worked out from.
    pub follows: Option<String>,
    /// The time shown, unix seconds (the Clock).
    pub at: f64,
    pub height_m: Option<f64>,
    pub next: Option<Turn>,
    pub from: f64,
    pub to: f64,
    /// [unix, height in metres] from `from` to `to`.
    pub curve: Vec<[f64; 2]>,
    /// The highs and lows from `from` to `to`.
    pub turns: Vec<Turn>,
}

/// A figure of one charted object with the tide (FR-ENV-001).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ObjectTide {
    /// The explanation's title it belongs under: "Bascule bridge", "Rock".
    pub what: String,
    /// The charted figure as the explanation words it, to tell two lines of one kind apart.
    pub charted: String,
    /// "76 ft clearance including estimated tide (75 ft MHW)", "Depth 3 ft including ...".
    pub text: String,
}

/// What a shell wants of the tide at a spot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ask {
    /// The sailor's choice from the list; None: the nearest.
    pub station: Option<String>,
    /// A station this close was tapped (a finger's reach); None while stations aren't drawn.
    pub station_m: Option<f64>,
    /// The curve's span, unix seconds.
    pub from: f64,
    pub to: f64,
}

impl Ask {
    fn valid(&self) -> bool {
        self.from.is_finite()
            && self.to.is_finite()
            && self.from < self.to
            && self.to - self.from <= MAX_SPAN_S
    }
}

/// The bundle, read the first time a tide is asked for (1.2 MB of JSON: not at every start).
fn bundle() -> Option<&'static Bundle> {
    static BUNDLE: OnceLock<Option<Bundle>> = OnceLock::new();
    BUNDLE.get_or_init(|| Bundle::builtin().ok()).as_ref()
}

/// Millimetres are plenty, and keep the state small: it goes to the shell ten times a second.
fn rounded(metres: f64) -> f64 {
    (metres * 1000.0).round() / 1000.0
}

/// A place's name for naming a route or track (ADR-0009), offline: the nearest tide station
/// within 3 nm, by its area when NOAA gives one ("Meadow Point, Shilshole Bay" → "Shilshole
/// Bay"; "Seattle (Madison St.), Elliott Bay" → "Elliott Bay"; "Port Madison" as it is).
pub(crate) fn place_near(lat: f64, lon: f64) -> Option<String> {
    let near = bundle()?.nearest(lat, lon, 3.0 * 1852.0, 1);
    let name = tidy_name(near.first()?.entry.name());
    let area = name.rsplit(", ").next().unwrap_or(&name);
    let plain = area.split(" (").next().unwrap_or(area).trim();
    (!plain.is_empty()).then(|| plain.to_string())
}

/// NOAA writes the main stations' names in capitals ("SEATTLE (Madison St.), Elliott Bay"); the
/// sailor reads "Seattle (Madison St.), Elliott Bay". Abbreviations stay.
pub(crate) fn tidy_name(name: &str) -> String {
    const KEEP: [&str; 14] = [
        "ICWW", "USCG", "GPS", "NOAA", "USA",
        "NWS", // and the compass points of current stations
        "NNE", "ENE", "ESE", "SSE", "SSW", "WSW", "WNW", "NNW",
    ];
    let word = |w: &str| {
        let shouting = w.len() >= 3 || matches!(w, "ST" | "MT" | "FT");
        if !shouting || !w.chars().all(|c| c.is_ascii_uppercase()) || KEEP.contains(&w) {
            return w.to_string();
        }
        let mut letters = w.chars();
        letters
            .next()
            .map(|first| first.to_string() + &letters.as_str().to_ascii_lowercase())
            .unwrap_or_default()
    };
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(start) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        let (before, from) = rest.split_at(start);
        out.push_str(before);
        let end = from
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(from.len());
        let (w, after) = from.split_at(end);
        out.push_str(&word(w));
        rest = after;
    }
    out.push_str(rest);
    out
}

fn turn(t: tides::Extreme) -> Turn {
    Turn {
        unix: t.unix.round(),
        height_m: rounded(t.height_m),
        high: t.high,
    }
}

/// The sailor's depth unit.
pub fn unit_of(values: &keys::Values) -> DepthUnit {
    keys::text(values, keys::UNITS_DEPTH)
        .parse()
        .unwrap_or_default()
}

/// Ask again at the spot last explained: another station, or the time has moved on. Answered in
/// the background, as a subordinate station takes a moment on the Pi. Out-of-range numbers are
/// ignored.
pub fn tide_at(shared: &SharedState, lat: f64, lon: f64, ask: Ask) {
    let ok = lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
        && ask.valid();
    if !ok {
        return;
    }
    // As for a tap's explanation: an answer that arrives after a newer question's is dropped.
    let (seq, readings, unit, at) = {
        let mut s = lock(shared);
        let seq = s.tide_asked.ask();
        let same_spot = s
            .explain
            .as_ref()
            .is_some_and(|e| (e.lat - lat).abs() < 1e-9 && (e.lon - lon).abs() < 1e-9);
        let readings = if same_spot {
            s.tide_readings.clone()
        } else {
            Vec::new()
        };
        (
            seq,
            readings,
            unit_of(&s.settings.view.values),
            clock::now_unix(&s),
        )
    };
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let view = answer(lat, lon, &ask, &readings, unit, at);
        let mut s = lock(&shared);
        if s.tide_asked.is(seq) {
            s.tide = view.map(|v| TideView { seq, ..v });
        }
    });
}

/// The panel closed: nothing more to send.
pub fn clear(shared: &SharedState) {
    let mut s = lock(shared);
    s.tide_asked.ask();
    s.tide = None;
}

/// The height added to the soundings on the chart (FR-ENV-004), or a dashboard's tide tile
/// (docs/10 §10.12: the tide at the station nearest the boat), which asks for the `detail` too.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChartTide {
    pub height_m: f64,
    /// Whose tide it is.
    pub station: String,
    /// The time it's for, unix seconds (the Clock).
    pub at: f64,
    /// How far the station is from the place asked about.
    pub distance_m: f64,
    /// With detail: whether the water is rising now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rising: Option<bool>,
    /// With detail: the next high or low.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Turn>,
    /// With detail: [unix, metres] over the span asked for (6 hours before `at` to 12 after, by
    /// default), and the highs and lows in it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<Turn>,
    /// Asked with the chart's view: whether any sounding with the tide in it is drawn there,
    /// for "Purple depths include the tide" (FR-ENV-004).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depths_shown: Option<bool>,
}

/// A tide tile's curve: this long before now, and after, unless it asks otherwise (a wide tile
/// shows from now, as far ahead as its width). At most a day back, 3 days ahead.
const TILE_BEFORE_H: f64 = 6.0;
const TILE_AFTER_H: f64 = 12.0;
const MAX_BEFORE_H: f64 = 24.0;
const MAX_AFTER_H: f64 = 72.0;

/// The span a tide tile asked for, in seconds before and after now: within limits, the defaults
/// where it said nothing (or nonsense).
pub fn span(before_h: Option<f64>, after_h: Option<f64>) -> (f64, f64) {
    let pick = |h: Option<f64>, default: f64, min: f64, max: f64| {
        h.filter(|h| h.is_finite())
            .unwrap_or(default)
            .clamp(min, max)
            * 3600.0
    };
    (
        pick(before_h, TILE_BEFORE_H, 0.0, MAX_BEFORE_H),
        pick(after_h, TILE_AFTER_H, 1.0, MAX_AFTER_H),
    )
}

/// The tide for a chart (`view`, docs/10 §10.12) around a place: `station` (the one "Tide here"
/// names), else the nearest within reach, else none, and the soundings stay as charted. In the
/// background, like the others.
pub fn chart_at(
    shared: &SharedState,
    view: &str,
    lat: f64,
    lon: f64,
    station: Option<String>,
    detail: Option<(f64, f64)>,
    shown: Option<(f64, [f64; 4])>,
) {
    if ![lat, lon].iter().all(|v| v.is_finite()) || lat.abs() > 90.0 || lon.abs() > 180.0 {
        return;
    }
    let shown = shown.filter(|(z, b)| z.is_finite() && b.iter().all(|v| v.is_finite()));
    let (seq, at, path) = {
        let mut s = lock(shared);
        let path = chart_manager::chartset_path(&s.charts);
        (s.chart_tide.ask(view), clock::now_unix(&s), path)
    };
    let shared = Arc::clone(shared);
    let view = view.to_string();
    tokio::task::spawn_blocking(move || {
        let answer = chart_answer(lat, lon, station.as_deref(), at, detail).map(|mut a| {
            // A chart set too old to have the index, or none: nothing to say (no message).
            a.depths_shown =
                shown.map(|(zoom, area)| depths_shown(&view, path.as_deref(), zoom, area));
            a
        });
        let mut s = lock(&shared);
        // No tide near: no answer, as charted.
        match answer {
            Some(a) => {
                s.chart_tide.answer(&view, seq, a);
            }
            None if s.chart_tide.is_latest(&view, seq) => s.chart_tide.clear(&view),
            None => {}
        }
    });
}

/// Whether `view` shows purple depths: [`enc::objects::tidal_soundings_shown`], asked again
/// only when the chart set (its file, or the file rewritten), the zoom or the box has changed.
/// The tide is asked again many times a second while the timeline moves, with the same view,
/// and the answer doesn't depend on the time.
fn depths_shown(view: &str, path: Option<&std::path::Path>, zoom: f64, area: [f64; 4]) -> bool {
    type Key = (
        std::path::PathBuf,
        Option<std::time::SystemTime>,
        f64,
        [f64; 4],
    );
    static LAST: OnceLock<Mutex<HashMap<String, (Key, bool)>>> = OnceLock::new();
    // A chart set too old to have the index, or none: nothing to say (no message).
    let Some(path) = path else {
        return false;
    };
    let written = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let key: Key = (path.to_path_buf(), written, zoom, area);
    let last = LAST.get_or_init(Default::default);
    if let Some((k, shown)) = last.lock().ok().and_then(|m| m.get(view).cloned())
        && k == key
    {
        return shown;
    }
    let shown = enc::objects::tidal_soundings_shown(path, area, zoom).unwrap_or(false);
    if let Ok(mut m) = last.lock() {
        m.insert(view.to_string(), (key, shown));
    }
    shown
}

/// The chart (`view`) isn't showing it (the layer off, or too far out).
pub fn chart_clear(shared: &SharedState, view: &str) {
    lock(shared).chart_tide.clear(view);
}

fn chart_answer(
    lat: f64,
    lon: f64,
    station: Option<&str>,
    at: f64,
    detail: Option<(f64, f64)>,
) -> Option<ChartTide> {
    let bundle = bundle()?;
    let entry = station.and_then(|id| bundle.get(id)).or_else(|| {
        bundle
            .nearest(lat, lon, REACH_M, 1)
            .first()
            .map(|n| n.entry)
    })?;
    let id = entry.id();
    let height = bundle.height(id, at)?;
    let mut answer = ChartTide {
        height_m: rounded(height),
        station: tidy_name(entry.name()),
        at,
        distance_m: distance_m(lat, lon, entry.lat(), entry.lon()).round(),
        rising: None,
        next: None,
        curve: Vec::new(),
        turns: Vec::new(),
        depths_shown: None,
    };
    if let Some((before_s, after_s)) = detail {
        // Rising: higher in ten minutes (unrounded, so a slow turn still says which way).
        answer.rising = bundle
            .height(id, at + CURVE_STEP_S)
            .map(|later| later > height);
        answer.next = bundle
            .extremes(id, at, at + NEXT_TURN_S)
            .and_then(|turns| turns.first().copied())
            .map(turn);
        let (from, to) = (at - before_s, at + after_s);
        answer.turns = bundle
            .extremes(id, from, to)
            .unwrap_or_default()
            .into_iter()
            .map(turn)
            .collect();
        let steps = ((to - from) / CURVE_STEP_S).ceil() as usize;
        let times: Vec<f64> = (0..=steps)
            .map(|i| from + i as f64 * CURVE_STEP_S)
            .collect();
        let heights = bundle.heights(id, &times).unwrap_or_default();
        answer.curve = times
            .iter()
            .zip(heights)
            .filter_map(|(&t, h)| h.map(|h| [t, rounded(h)]))
            .collect();
    }
    Some(answer)
}

/// Metres between two places, on a sphere (close enough to say how far a station is).
fn distance_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    crate::geo::between(lat1, lon1, lat2, lon2).0
}

/// The tide for a spot, or None where there is none to tell: no charted depth or clearance it
/// would change (land, say), no station tapped, or no station within reach.
pub fn answer(
    lat: f64,
    lon: f64,
    ask: &Ask,
    readings: &[Reading],
    unit: DepthUnit,
    at: f64,
) -> Option<TideView> {
    if !ask.valid() {
        return None;
    }
    let bundle = bundle()?;
    let tapped = ask
        .station_m
        .filter(|m| m.is_finite() && *m > 0.0)
        .and_then(|m| bundle.nearest(lat, lon, m, 1).into_iter().next());
    if tapped.is_none() && readings.is_empty() {
        return None;
    }
    let near = match tapped {
        Some(station) => vec![station],
        None => bundle.nearest(lat, lon, REACH_M, STATIONS),
    };
    let entry = near
        .iter()
        .find(|n| Some(n.entry.id()) == ask.station.as_deref())
        .or(near.first())?
        .entry;
    let mut view = TideView {
        lat,
        lon,
        at,
        from: ask.from,
        to: ask.to,
        stations: near
            .iter()
            .map(|n| StationView {
                id: n.entry.id().to_string(),
                name: tidy_name(n.entry.name()),
                state: n.entry.state.clone(),
                lat: n.entry.lat(),
                lon: n.entry.lon(),
                distance_m: n.distance_m.round(),
            })
            .collect(),
        ..TideView::default()
    };
    fill(bundle, entry, &mut view);
    if let (Some(tide), Some(levels)) = (view.height_m, bundle.levels(entry.id())) {
        for r in readings {
            let Some(text) = worded(r, tide, &levels, unit) else {
                continue;
            };
            let object = |charted: String| ObjectTide {
                what: r.what.clone().unwrap_or_default(),
                charted,
                text: text.clone(),
            };
            match (r.measure, &r.what) {
                (Measure::Clearance(charted), _) => {
                    let clearance = object(height(charted, unit));
                    // Spans of one bridge.
                    if !view.clearances.contains(&clearance) {
                        view.clearances.push(clearance);
                    }
                }
                (Measure::Depth(charted), Some(_)) => {
                    let danger = object(length(charted.abs(), unit));
                    if !view.dangers.contains(&danger) {
                        view.dangers.push(danger);
                    }
                }
                _ if !view.readings.contains(&text) && view.readings.len() < READINGS => {
                    view.readings.push(text.clone());
                }
                _ => {}
            }
        }
    }
    Some(view)
}

/// A charted figure with the tide, in words. None where the station doesn't have the level that
/// figure is measured from.
fn worded(r: &Reading, tide: f64, levels: &Levels, unit: DepthUnit) -> Option<String> {
    const WITH: &str = "including estimated tide";
    // The chart's term for its level (enc::datum words them for every screen).
    let name = enc::datum::datum(r.datum)?.short;
    let text = match r.measure {
        Measure::Depth(charted) => {
            let now = charted + tide;
            let was = if charted < 0.0 {
                format!("dries {}", length(-charted, unit))
            } else {
                length(charted, unit)
            };
            if now <= 0.0 {
                format!("Dry with the estimated tide ({was} {name})")
            } else {
                format!("Depth {} {WITH} ({was} {name})", length(now, unit))
            }
        }
        // A depth area gives only limits, so one number: its shallow one, the safe side, not a
        // range. A depth between would be made up; so would the nearest sounding's, which may
        // not be this spot's.
        Measure::Range(shoal, deep) => {
            let now = shoal + tide;
            let flat = deep.is_some_and(|d| length(d, unit) == length(shoal, unit));
            let (least, was) = match (flat, shoal < 0.0) {
                (true, false) => ("", length(shoal, unit)),
                (true, true) => ("", format!("dries {}", length(-shoal, unit))),
                (false, false) => (" at least", format!("at least {}", length(shoal, unit))),
                (false, true) => (" at least", format!("dries up to {}", length(-shoal, unit))),
            };
            if now <= 0.0 {
                format!("May be dry with the estimated tide ({was} {name})")
            } else {
                format!("Depth{least} {} {WITH} ({was} {name})", length(now, unit))
            }
        }
        // Higher water leaves less room: the level it's measured from, less the tide now.
        Measure::Clearance(charted) => {
            let level = match r.datum {
                16 => levels.mhw?,
                21 => levels.mhhw?,
                3 | 19 => levels.msl,
                _ => return None,
            };
            format!(
                "{} clearance {WITH} ({} {name})",
                height((charted + level - tide).max(0.0), unit),
                height(charted, unit)
            )
        }
    };
    Some(text)
}

fn fill(bundle: &Bundle, entry: &Entry, view: &mut TideView) {
    let id = entry.id();
    view.chosen = Some(id.to_string());
    if let Kind::Subordinate(s) = &entry.kind {
        view.follows = bundle.get(&s.reference_id).map(|r| tidy_name(r.name()));
    }
    view.height_m = bundle.height(id, view.at).map(rounded);
    view.next = bundle
        .extremes(id, view.at, view.at + NEXT_TURN_S)
        .and_then(|turns| turns.first().copied())
        .map(turn);
    view.turns = bundle
        .extremes(id, view.from, view.to)
        .unwrap_or_default()
        .into_iter()
        .map(turn)
        .collect();
    let steps = ((view.to - view.from) / CURVE_STEP_S).ceil() as usize;
    let times: Vec<f64> = (0..=steps)
        .map(|i| (view.from + i as f64 * CURVE_STEP_S).min(view.to))
        .collect();
    let heights = bundle.heights(id, &times).unwrap_or_default();
    view.curve = times
        .iter()
        .zip(heights)
        .filter_map(|(&t, h)| h.map(|h| [t, rounded(h)]))
        .collect();
}

/// Every station as GeoJSON points, for the tides layer. Asked for once, when the layer is first
/// turned on; the stations don't change while running.
pub fn stations_geojson() -> String {
    let features: Vec<serde_json::Value> = bundle()
        .into_iter()
        .flat_map(Bundle::iter)
        .map(|e| {
            serde_json::json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [e.lon(), e.lat()] },
                "properties": { "name": tidy_name(e.name()) },
            })
        })
        .collect();
    serde_json::json!({ "type": "FeatureCollection", "features": features }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-07-01 00:00 UTC.
    const DAY: f64 = 1_782_864_000.0;
    /// Elliott Bay, by the Seattle station (9447130).
    const SEATTLE: (f64, f64) = (47.60, -122.34);

    fn depth(m: f64) -> Reading {
        Reading {
            what: None,
            measure: Measure::Depth(m),
            datum: 12,
        }
    }

    fn day_ask(station: Option<&str>) -> Ask {
        Ask {
            station: station.map(str::to_string),
            station_m: None,
            from: DAY,
            to: DAY + 86_400.0,
        }
    }

    fn day_at(lat: f64, lon: f64, station: Option<&str>) -> TideView {
        answer(
            lat,
            lon,
            &day_ask(station),
            &[depth(10.0)],
            DepthUnit::Metres,
            DAY + 3600.0,
        )
        .unwrap()
    }

    const LEVELS: Levels = Levels {
        msl: 2.0,
        mhw: Some(3.0),
        mhhw: None,
    };

    #[test]
    fn the_nearest_station_and_its_day() {
        let v = day_at(SEATTLE.0, SEATTLE.1, None);
        assert_eq!(v.stations.len(), STATIONS);
        assert_eq!(v.chosen.as_deref(), Some("9447130"));
        assert!(
            v.stations
                .windows(2)
                .all(|p| p[0].distance_m <= p[1].distance_m)
        );
        assert_eq!(v.curve.len(), 145);
        assert_eq!(v.curve[0][0], DAY);
        assert_eq!(v.curve[144][0], DAY + 86_400.0);
        // Seattle's day has its highs and lows, and they take turns.
        assert!((3..=5).contains(&v.turns.len()), "{:?}", v.turns);
        assert!(v.turns.windows(2).all(|p| p[0].high != p[1].high));
        let h = v.height_m.unwrap();
        assert!((-2.0..5.0).contains(&h), "{h}");
        assert!(v.next.unwrap().unix > v.at);
        assert_eq!(v.readings.len(), 1);
    }

    #[test]
    fn the_height_lies_on_the_curve() {
        let v = day_at(SEATTLE.0, SEATTLE.1, None);
        // `at` is 1 h in: the curve's point 6.
        assert_eq!(v.curve[6][0], v.at);
        assert_eq!(v.curve[6][1], v.height_m.unwrap());
    }

    #[test]
    fn no_depth_or_clearance_no_tide() {
        // Land, or a lake on its own datum: enc::explain::readings gave nothing.
        let none = answer(
            SEATTLE.0,
            SEATTLE.1,
            &day_ask(None),
            &[],
            DepthUnit::Feet,
            DAY,
        );
        assert!(none.is_none());
    }

    #[test]
    fn a_tapped_station_alone_needs_no_depth() {
        let ask = Ask {
            station_m: Some(2000.0),
            ..day_ask(None)
        };
        // On land by the Seattle station.
        let v = answer(47.603, -122.339, &ask, &[], DepthUnit::Feet, DAY).unwrap();
        assert_eq!(v.chosen.as_deref(), Some("9447130"));
        assert_eq!(v.stations.len(), 1, "no others to switch to");
        assert!(v.readings.is_empty());
        assert!(v.height_m.is_some());
        // With no station within the finger's reach: as any other spot.
        let ask = Ask {
            station_m: Some(1.0),
            ..day_ask(None)
        };
        assert!(answer(47.603, -122.339, &ask, &[], DepthUnit::Feet, DAY).is_none());
        let v = answer(47.603, -122.339, &ask, &[depth(5.0)], DepthUnit::Feet, DAY).unwrap();
        assert_eq!(v.stations.len(), STATIONS);
    }

    #[test]
    fn depths_with_the_tide() {
        let w = |r: Reading, tide| worded(&r, tide, &LEVELS, DepthUnit::Feet).unwrap();
        assert_eq!(
            w(depth(46.0 / 3.28084), 10.0 / 3.28084),
            "Depth 56 ft including estimated tide (46 ft MLLW)"
        );
        // A very low tide takes water away.
        assert_eq!(
            w(depth(10.0 / 3.28084), -1.0 / 3.28084),
            "Depth 9 ft including estimated tide (10 ft MLLW)"
        );
        // Ground that dries, covered and not.
        assert_eq!(
            w(depth(-1.0 / 3.28084), 4.0 / 3.28084),
            "Depth 3 ft including estimated tide (dries 1 ft MLLW)"
        );
        assert_eq!(
            w(depth(-4.0 / 3.28084), 1.0 / 3.28084),
            "Dry with the estimated tide (dries 4 ft MLLW)"
        );
        let rock = Reading {
            what: Some("Rock".to_string()),
            ..depth(2.0 / 3.28084)
        };
        assert_eq!(
            w(rock, 1.0 / 3.28084),
            "Depth 3 ft including estimated tide (2 ft MLLW)"
        );
    }

    #[test]
    fn a_depth_area_with_the_tide() {
        let w = |measure| {
            let r = Reading {
                what: None,
                measure,
                datum: 12,
            };
            worded(&r, 10.0 / 3.28084, &LEVELS, DepthUnit::Feet).unwrap()
        };
        assert_eq!(
            w(Measure::Range(30.0 / 3.28084, Some(60.0 / 3.28084))),
            "Depth at least 40 ft including estimated tide (at least 30 ft MLLW)"
        );
        assert_eq!(
            w(Measure::Range(100.0 / 3.28084, None)),
            "Depth at least 110 ft including estimated tide (at least 100 ft MLLW)"
        );
    }

    #[test]
    fn a_depth_area_is_one_number() {
        let w = |measure, tide_ft: f64| {
            let r = Reading {
                what: None,
                measure,
                datum: 12,
            };
            worded(&r, tide_ft / 3.28084, &LEVELS, DepthUnit::Feet).unwrap()
        };
        // Limits that round alike are no range.
        assert_eq!(
            w(Measure::Range(46.0 / 3.28084, Some(46.2 / 3.28084)), 10.0),
            "Depth 56 ft including estimated tide (46 ft MLLW)"
        );
        // Ground that dries: covered, or perhaps not.
        assert_eq!(
            w(Measure::Range(-1.0 / 3.28084, Some(0.0)), 4.0),
            "Depth at least 3 ft including estimated tide (dries up to 1 ft MLLW)"
        );
        assert_eq!(
            w(Measure::Range(-4.0 / 3.28084, Some(0.0)), 1.0),
            "May be dry with the estimated tide (dries up to 4 ft MLLW)"
        );
    }

    #[test]
    fn a_clearance_is_measured_from_its_own_level() {
        let bridge = |datum| Reading {
            what: Some("Bridge".to_string()),
            measure: Measure::Clearance(20.0),
            datum,
        };
        let w = |r: Reading, tide| worded(&r, tide, &LEVELS, DepthUnit::Metres);
        // At average high water, the charted clearance.
        assert_eq!(
            w(bridge(16), 3.0).unwrap(),
            "20 m clearance including estimated tide (20 m MHW)"
        );
        // A tide 1 m over it leaves 1 m less; 2 m under it, 2 m more.
        assert!(w(bridge(16), 4.0).unwrap().starts_with("19 m"));
        assert!(w(bridge(16), 1.0).unwrap().starts_with("22 m"));
        // Average sea level is a level of its own.
        assert!(w(bridge(3), 2.0).unwrap().starts_with("20 m"));
        // This station hasn't the level, or the chart measures from something else: not said.
        assert_eq!(w(bridge(21), 3.0), None);
        assert_eq!(w(bridge(24), 3.0), None);
    }

    #[test]
    fn a_clearance_stays_apart_from_the_depths() {
        let bridge = Reading {
            what: Some("Bridge".to_string()),
            measure: Measure::Clearance(20.0),
            datum: 16,
        };
        // Two spans alike are one bridge.
        let v = answer(
            SEATTLE.0,
            SEATTLE.1,
            &day_ask(None),
            &[bridge.clone(), bridge, depth(10.0)],
            DepthUnit::Metres,
            DAY,
        )
        .unwrap();
        assert_eq!(v.readings.len(), 1);
        assert!(v.readings[0].contains("MLLW"));
        assert_eq!(v.clearances.len(), 1);
        assert_eq!(v.clearances[0].what, "Bridge");
        assert_eq!(v.clearances[0].charted, "20 m");
        assert!(v.clearances[0].text.ends_with("(20 m MHW)"));
    }

    #[test]
    fn a_danger_stays_out_of_the_card() {
        let rock = Reading {
            what: Some("Rock".to_string()),
            ..depth(2.0)
        };
        let v = answer(
            SEATTLE.0,
            SEATTLE.1,
            &day_ask(None),
            &[rock, depth(10.0)],
            DepthUnit::Metres,
            DAY,
        )
        .unwrap();
        assert_eq!(v.readings.len(), 1);
        assert!(!v.readings[0].contains("Rock"));
        assert_eq!(v.dangers.len(), 1);
        assert_eq!(v.dangers[0].what, "Rock");
        assert_eq!(v.dangers[0].charted, "2 m");
    }

    #[test]
    fn a_chosen_station_is_used_and_a_stranger_is_not() {
        let near = day_at(SEATTLE.0, SEATTLE.1, None);
        let other = near.stations[2].id.clone();
        let v = day_at(SEATTLE.0, SEATTLE.1, Some(&other));
        assert_eq!(v.chosen.as_ref(), Some(&other));
        // The list stays as it was: its buttons don't move under the finger.
        let ids = |v: &TideView| v.stations.iter().map(|s| s.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&v), ids(&near));
        assert_ne!(v.height_m, None);
        // Key West isn't near Seattle: the nearest instead.
        let v = day_at(SEATTLE.0, SEATTLE.1, Some("8724580"));
        assert_eq!(v.chosen.as_deref(), Some("9447130"));
    }

    #[test]
    fn a_subordinate_station_says_what_it_follows() {
        // Poulsbo follows Seattle.
        let v = day_at(47.73, -122.65, None);
        let poulsbo = v
            .stations
            .iter()
            .find(|s| s.name.contains("Poulsbo"))
            .unwrap();
        let v = day_at(47.73, -122.65, Some(&poulsbo.id));
        assert!(
            v.follows.as_deref().unwrap().contains("Seattle"),
            "{:?}",
            v.follows
        );
        assert_eq!(v.curve.len(), 145);
        assert!(v.height_m.is_some());
    }

    #[test]
    fn a_tiles_span_keeps_within_limits() {
        assert_eq!(span(None, None), (6.0 * 3600.0, 12.0 * 3600.0));
        assert_eq!(span(Some(0.0), Some(30.0)), (0.0, 30.0 * 3600.0));
        assert_eq!(span(Some(-5.0), Some(500.0)), (0.0, 72.0 * 3600.0));
        assert_eq!(span(Some(f64::NAN), Some(0.0)), (6.0 * 3600.0, 3600.0));
        // From now, two days ahead: a point every 10 minutes.
        let t = chart_answer(
            SEATTLE.0,
            SEATTLE.1,
            None,
            DAY,
            Some(span(Some(0.0), Some(48.0))),
        )
        .unwrap();
        assert_eq!(t.curve.first().map(|p| p[0]), Some(DAY));
        assert_eq!(t.curve.len(), 48 * 6 + 1);
        assert!(t.turns.len() >= 6, "about four turns a day here");
    }

    #[test]
    fn the_charts_tide_is_the_nearest_or_the_one_named() {
        let near = chart_answer(SEATTLE.0, SEATTLE.1, None, DAY, None).unwrap();
        assert!(near.station.contains("Seattle"));
        assert_eq!(near.at, DAY);
        let later = chart_answer(SEATTLE.0, SEATTLE.1, None, DAY + 6.0 * 3600.0, None).unwrap();
        assert_ne!(near.height_m, later.height_m, "it follows the time");
        // Named by "Tide here".
        let named = chart_answer(SEATTLE.0, SEATTLE.1, Some("9445719"), DAY, None).unwrap();
        assert!(named.station.contains("Poulsbo"));
        // Nothing in reach: the soundings stay as charted.
        assert!(chart_answer(35.0, -40.0, None, DAY, None).is_none());
    }

    #[test]
    fn names_are_not_shouted() {
        assert_eq!(
            tidy_name("SEATTLE (Madison St.), Elliott Bay"),
            "Seattle (Madison St.), Elliott Bay"
        );
        assert_eq!(tidy_name("ST. MARYS, ICWW"), "St. Marys, ICWW");
        assert_eq!(
            tidy_name("Martha's Vineyard GPS Buoy"),
            "Martha's Vineyard GPS Buoy"
        );
        assert_eq!(tidy_name("Pier 21, NJ"), "Pier 21, NJ");
        assert_eq!(tidy_name(""), "");
        assert_eq!(
            tidy_name("Smith Island, 1.4 miles SSW of"),
            "Smith Island, 1.4 miles SSW of"
        );
    }

    #[test]
    fn nothing_in_reach_is_no_answer() {
        // The middle of the Atlantic.
        let none = answer(
            35.0,
            -40.0,
            &day_ask(None),
            &[depth(10.0)],
            DepthUnit::Feet,
            DAY,
        );
        assert!(none.is_none());
    }

    #[test]
    fn every_station_is_on_the_layer() {
        let g: serde_json::Value = serde_json::from_str(&stations_geojson()).unwrap();
        let features = g["features"].as_array().unwrap();
        assert_eq!(features.len(), bundle().unwrap().len());
        assert!(features.iter().any(|f| {
            f["properties"]["name"]
                .as_str()
                .unwrap()
                .contains("Seattle")
        }));
    }
}
