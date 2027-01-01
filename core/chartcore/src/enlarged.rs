//! How much each chart view enlarges its charts (FR-CHT-011), for the "Chart enlarged 4×" label
//! and the stripes on coarser charts' water (enc::enlarged). The chart set's outlines are read from
//! its file at the first question, and again once there's another chart set.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use enc::Pos;
use enc::enlarged::{Enlarged, Outlines};
use serde::Serialize;

use crate::{SharedState, chart_manager, lock};

/// The outlines of the chart set at a path.
pub type Kept = Option<(PathBuf, Arc<Outlines>)>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EnlargedView {
    /// How many times its own scale the chart in the view's middle is drawn at, from 2 on, to the
    /// nearest whole number; none below that, or with no chart there.
    pub times: Option<u32>,
    /// The "fill-opacity" to set on the layers `under-enlarged` and `depare-enlarged`, the stripes:
    /// it follows which charts are in view.
    pub opacity: serde_json::Value,
}

impl EnlargedView {
    fn new(e: Enlarged) -> EnlargedView {
        EnlargedView {
            times: e.times.filter(|t| *t >= 2.0).map(|t| t.round() as u32),
            opacity: enc::style::enlarged_opacity(e.finest),
        }
    }
}

/// `view` shows the map round `middle` ([lat, lon]) at `zoom`, its box [west, south, east, north].
/// Worked out off the lock; an answer that comes after a newer question is dropped.
pub fn ask(shared: &SharedState, view: &str, middle: [f64; 2], area: [f64; 4], zoom: f64) {
    if !middle
        .iter()
        .chain(&area)
        .chain([&zoom])
        .all(|v| v.is_finite())
    {
        return;
    }
    let (seq, path, kept) = {
        let mut s = lock(shared);
        let path = chart_manager::chartset_path(&s.charts);
        (s.enlarged.ask(view), path, s.outlines.clone())
    };
    let shared = Arc::clone(shared);
    let view = view.to_string();
    tokio::task::spawn_blocking(move || {
        let Some(path) = path else {
            lock(&shared).enlarged.clear(&view);
            return;
        };
        let outlines = match kept {
            Some((of, outlines)) if of == path => outlines,
            _ => {
                let read = Arc::new(read(&path));
                lock(&shared).outlines = Some((path, Arc::clone(&read)));
                read
            }
        };
        let answer = EnlargedView::new(look(&outlines, middle, area, zoom));
        lock(&shared).enlarged.answer(&view, seq, answer);
    });
}

/// None for a chart set made before charts had them: it shows while they're compiled again.
fn read(path: &Path) -> Outlines {
    Outlines::read(path).unwrap_or_else(|e| {
        log::info!("no chart outlines in {}: {e}", path.display());
        Outlines::default()
    })
}

/// [`Outlines::view`], for longitudes that go past 180: charts end at the date line.
fn look(outlines: &Outlines, [lat, lon]: [f64; 2], area: [f64; 4], zoom: f64) -> Enlarged {
    let round = (lon / 360.0).round() * 360.0;
    let [w, s, e, n] = area;
    outlines.view(
        Pos {
            lat,
            lon: lon - round,
        },
        [w - round, s, e - round, n],
        zoom,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_is_called_enlarged_from_twice_its_scale() {
        let times = |t| {
            EnlargedView::new(Enlarged {
                times: Some(t),
                finest: None,
            })
            .times
        };
        assert_eq!(times(1.9), None);
        assert_eq!(times(2.0), Some(2));
        assert_eq!(times(3.7), Some(4));
        assert_eq!(EnlargedView::new(Enlarged::default()).times, None);
    }

    #[test]
    fn a_chart_set_without_outlines_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chartset-1.mbtiles");
        // An empty file is a database without tables.
        std::fs::write(&path, "").unwrap();
        let seen = look(
            &read(&path),
            [47.0, -124.0],
            [-125.0, 46.0, -123.0, 48.0],
            14.0,
        );
        assert_eq!(seen, Enlarged::default());
    }
}
