//! Tap to explain (FR-CHT-009): what's charted where the user tapped, in plain words. The
//! shell sends the tapped position, the map's zoom and a finger's reach; the core looks in
//! the chart set's object index (enc::objects), words it for this boat (its depth unit and
//! safety depth; enc::explain) and puts the answer in the state as `explain`.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;

use crate::{SharedState, chart_manager, clock, lock, tide};
use settings::keys;

/// The answer to the latest tap.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExplainView {
    /// A new `seq` means a new answer.
    pub seq: u64,
    pub lat: f64,
    pub lon: f64,
    /// The tapped position, as a sailor writes it: "47°40.912′ N  122°24.601′ W".
    pub position: String,
    pub entries: Vec<enc::explain::Entry>,
    /// Why nothing could be looked up, in plain words (no charts yet; charts being
    /// prepared). None when the lookup worked, even if it found nothing.
    pub note: Option<String>,
}

/// Explain what's within `radius_m` of a tapped position, as the map shows it at `zoom`, and with
/// `ask` the tide there, which depends on what's charted (FR-ENV-001), so both come together.
/// Out-of-range numbers are ignored.
pub fn explain_at(
    shared: &SharedState,
    lat: f64,
    lon: f64,
    zoom: f64,
    radius_m: f64,
    ask: Option<tide::Ask>,
) {
    let ok = [lat, lon, zoom, radius_m].iter().all(|v| v.is_finite())
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon);
    if !ok {
        return;
    }
    let radius_m = radius_m.clamp(1.0, 5000.0);
    // Each tap gets the next number; an answer that arrives after a newer tap's is dropped.
    let (seq, tide_seq, at_time) = {
        let mut s = lock(shared);
        let seq = s.explain_asked.ask();
        let tide_seq = if ask.is_some() {
            s.tide_asked.ask()
        } else {
            s.tide_asked.number()
        };
        (seq, tide_seq, clock::now_unix(&s))
    };
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let (path, unit, safety_depth, mast_height) = {
            let s = lock(&shared);
            let values = &s.settings.view.values;
            let unit = keys::text(values, keys::UNITS_DEPTH)
                .parse()
                .unwrap_or_default();
            let safety = keys::number(values, keys::BOAT_SAFETY_DEPTH);
            let mast = keys::number(values, keys::BOAT_MAST_HEIGHT);
            (chart_manager::chartset_path(&s.charts), unit, safety, mast)
        };
        let at = enc::Pos { lon, lat };
        let (entries, note, readings) = match path {
            None => (
                Vec::new(),
                Some("No charts on this device yet.".to_string()),
                Vec::new(),
            ),
            Some(path) => answer(&path, at, zoom, radius_m, unit, safety_depth, mast_height),
        };
        let tide_view = ask
            .as_ref()
            .and_then(|a| tide::answer(lat, lon, a, &readings, unit, at_time))
            .map(|v| tide::TideView { seq: tide_seq, ..v });
        let mut s = lock(&shared);
        if ask.is_some() && s.tide_asked.is(tide_seq) {
            s.tide = tide_view;
        }
        if s.explain_asked.is(seq) {
            s.tide_readings = readings;
            s.explain = Some(ExplainView {
                seq,
                lat,
                lon,
                position: position_text(lat, lon),
                entries,
                note,
            });
        }
    });
}

fn answer(
    path: &Path,
    at: enc::Pos,
    zoom: f64,
    radius_m: f64,
    unit: enc::explain::DepthUnit,
    safety_depth: f64,
    mast_height: f64,
) -> (
    Vec<enc::explain::Entry>,
    Option<String>,
    Vec<enc::explain::Reading>,
) {
    match enc::objects::query(path, at, zoom, radius_m) {
        // A chart set from before the index: the app compiles it again by itself (FORMAT).
        Err(_) => (
            Vec::new(),
            Some("The charts are being prepared for this. Try again in a minute.".to_string()),
            Vec::new(),
        ),
        Ok(found) => {
            let contours = enc::mbtiles::contours(path);
            let boat = enc::explain::Boat {
                unit,
                safety_depth,
                safety_contour: enc::style::pick_contour(&contours, safety_depth),
                mast_height,
            };
            // Nothing there: no note either, so the app shows no panel.
            let water = enc::objects::water_at(path, at).ok().flatten();
            (
                enc::explain::explain(&found, &boat),
                None,
                enc::explain::readings(&found, &boat, water.as_ref()),
            )
        }
    }
}

/// Degrees and decimal minutes, as on charts and GPS screens.
fn position_text(lat: f64, lon: f64) -> String {
    let part = |v: f64, pos: char, neg: char, width: usize| {
        let a = v.abs();
        let mut deg = a.trunc();
        let mut min = ((a - deg) * 60.0 * 1000.0).round() / 1000.0;
        if min >= 60.0 {
            deg += 1.0;
            min -= 60.0;
        }
        let hemi = if v < 0.0 { neg } else { pos };
        format!("{deg:0width$}°{min:06.3}′ {hemi}")
    };
    format!("{}  {}", part(lat, 'N', 'S', 2), part(lon, 'E', 'W', 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_as_sailors_write_them() {
        assert_eq!(
            position_text(47.68186, -122.41002),
            "47°40.912′ N  122°24.601′ W"
        );
        assert_eq!(position_text(-0.5, 0.0), "00°30.000′ S  000°00.000′ E");
        // Rounding up to a whole minute carries into the degrees.
        assert_eq!(
            position_text(10.9999999, 0.0),
            "11°00.000′ N  000°00.000′ E"
        );
    }
}
