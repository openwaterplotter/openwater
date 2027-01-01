//! How much each chart view enlarges its charts (FR-CHT-011), for the "Chart enlarged 4×" label
//! and the stripes on coarser charts' water (enc::enlarged). The chart set's outlines are read from
//! its file at the first question, and again once there's another chart set.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use enc::Pos;
use enc::enlarged::{Enlarged, Outlines};
use serde::Serialize;

use crate::{SharedState, chart_manager, lock};

/// The outlines of the chart set at a path. Its lock is held while they're read, so questions that
/// come meanwhile wait for them instead of each reading the file. Never take it while holding the
/// shared state's.
pub type Kept = Arc<Mutex<Option<(PathBuf, Arc<Outlines>)>>>;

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
    let (seq, kept) = {
        let mut s = lock(shared);
        (s.enlarged.ask(view), Arc::clone(&s.outlines))
    };
    let shared = Arc::clone(shared);
    let view = view.to_string();
    tokio::task::spawn_blocking(move || {
        let Some(outlines) = current(&shared, &kept, &view, seq) else {
            return;
        };
        let answer = EnlargedView::new(look(&outlines, middle, area, zoom));
        lock(&shared).enlarged.answer(&view, seq, answer);
    });
}

/// The outlines of the chart set in use, read unless they're kept already. None with no chart set,
/// or when a newer question came while this one waited.
fn current(shared: &SharedState, kept: &Kept, view: &str, seq: u64) -> Option<Arc<Outlines>> {
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    // Which chart set is asked only now: another may have come while this waited.
    let path = {
        let mut s = lock(shared);
        if !s.enlarged.is_latest(view, seq) {
            return None;
        }
        let Some(path) = chart_manager::chartset_path(&s.charts) else {
            s.enlarged.clear(view);
            return None;
        };
        path
    };
    if let Some((of, outlines)) = &*kept
        && *of == path
    {
        return Some(Arc::clone(outlines));
    }
    let outlines = Arc::new(read(&path));
    *kept = Some((path, Arc::clone(&outlines)));
    Some(outlines)
}

/// None for a chart set made before charts had them: it shows while they're compiled again.
fn read(path: &Path) -> Outlines {
    Outlines::read(path).unwrap_or_else(|e| {
        log::info!("no chart outlines in {}: {e}", path.display());
        Outlines::default()
    })
}

/// [`Outlines::view`], for a map that may have been moved round the world more than once.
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

    #[test]
    fn outlines_are_read_once_and_only_for_the_latest_question() {
        let dir = tempfile::tempdir().unwrap();
        let shared: SharedState = Arc::new(Mutex::new(crate::Shared::default()));
        let kept = Arc::clone(&lock(&shared).outlines);
        let ask = || lock(&shared).enlarged.ask("home");
        // No chart set.
        assert!(current(&shared, &kept, "home", ask()).is_none());
        let use_set =
            |name| chart_manager::set_chartset(&mut lock(&shared).charts, dir.path(), name);
        use_set("chartset-1");
        let old = ask();
        let first = current(&shared, &kept, "home", ask()).unwrap();
        assert!(current(&shared, &kept, "home", old).is_none());
        let again = current(&shared, &kept, "home", ask()).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        // Another chart set has its own.
        use_set("chartset-2");
        let other = current(&shared, &kept, "home", ask()).unwrap();
        assert!(!Arc::ptr_eq(&first, &other));
    }
}
