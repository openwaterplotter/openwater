//! The lowest and highest of each of the boat's values since the app started, or since the user
//! last reset them, for a number tile set to show them. Kept in memory only, so they start again
//! with the app.
//!
//! Taken from the values as the dashboard shows them (`vessel::BoatValue`), on the core's timer
//! (`lib.rs` `advance`, four times a second): the smoothed speed a tile shows, not the
//! GPS's raw jitter.
//! Directions (0 to 360°) have no lowest or highest, nor do words; a value not updating counts
//! for nothing.

use std::collections::BTreeMap;
use vessel::{BoatValue, describe::Kind};

#[derive(Debug, Default)]
pub struct Ranges {
    /// Signal K path: (lowest, highest), SI units as the values are.
    seen: BTreeMap<String, (f64, f64)>,
}

impl Ranges {
    /// Takes in the values now.
    pub fn note(&mut self, values: &[BoatValue]) {
        for v in values {
            let Some(x) = counts(v) else { continue };
            self.seen
                .entry(v.path.clone())
                .and_modify(|r| *r = (r.0.min(x), r.1.max(x)))
                .or_insert((x, x));
        }
    }

    /// Fills in each value's lowest and highest, the value shown now included (it may be newer
    /// than the last [`Ranges::note`]). Changes nothing.
    pub fn fill(&self, values: &mut [BoatValue]) {
        for v in values.iter_mut() {
            if matches!(v.kind, Kind::Bearing | Kind::Text) {
                continue;
            }
            let range = match (self.seen.get(&v.path).copied(), counts(v)) {
                (Some((low, high)), Some(x)) => Some((low.min(x), high.max(x))),
                (Some(r), None) => Some(r),
                (None, Some(x)) => Some((x, x)),
                (None, None) => None,
            };
            if let Some((low, high)) = range {
                v.low = Some(low);
                v.high = Some(high);
            }
        }
    }

    /// Starts `path` again from its next value.
    pub fn reset(&mut self, path: &str) {
        self.seen.remove(path);
    }
}

/// The number a value adds to its range: none for a direction, words, or one not updating.
fn counts(v: &BoatValue) -> Option<f64> {
    if matches!(v.kind, Kind::Bearing | Kind::Text) {
        return None;
    }
    v.value.as_f64().filter(|x| x.is_finite() && !v.stale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(path: &str, kind: Kind, x: f64, stale: bool) -> BoatValue {
        BoatValue {
            path: path.into(),
            name: String::new(),
            short: None,
            about: None,
            kind,
            value: x.into(),
            stale,
            low: None,
            high: None,
            averages: BTreeMap::new(),
        }
    }

    #[test]
    fn keeps_the_lowest_and_highest_until_reset() {
        let mut r = Ranges::default();
        for (x, stale) in [(3.0, false), (7.5, false), (99.0, true), (5.0, false)] {
            let mut v = [value(
                "environment.depth.belowTransducer",
                Kind::Depth,
                x,
                stale,
            )];
            r.note(&v);
            r.fill(&mut v);
            if x == 5.0 {
                assert_eq!((v[0].low, v[0].high), (Some(3.0), Some(7.5)));
            }
        }
        r.reset("environment.depth.belowTransducer");
        let mut v = [value(
            "environment.depth.belowTransducer",
            Kind::Depth,
            4.0,
            false,
        )];
        r.fill(&mut v);
        assert_eq!((v[0].low, v[0].high), (Some(4.0), Some(4.0)));
        // Filling in takes nothing in: noted only at the next note.
        r.reset("environment.depth.belowTransducer");
        let mut v = [value(
            "environment.depth.belowTransducer",
            Kind::Depth,
            6.0,
            false,
        )];
        r.fill(&mut v);
        assert_eq!((v[0].low, v[0].high), (Some(6.0), Some(6.0)));
        let mut v = [value(
            "environment.depth.belowTransducer",
            Kind::Depth,
            2.0,
            false,
        )];
        r.fill(&mut v);
        assert_eq!((v[0].low, v[0].high), (Some(2.0), Some(2.0)));
    }

    #[test]
    fn directions_have_none() {
        let mut r = Ranges::default();
        let mut v = [value("navigation.headingTrue", Kind::Bearing, 1.0, false)];
        r.note(&v);
        r.fill(&mut v);
        assert_eq!((v[0].low, v[0].high), (None, None));
    }
}
