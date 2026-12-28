//! Values averaged over the last few seconds, for the tiles set to "Average over": a masthead
//! wind sensor swings with every wave, and a needle that follows each swing can't be read. Only
//! what a tile asks for is kept, in memory, so the same average is there in every app.
//!
//! A plain average over the window, not a filter with a memory of its own: it forgets a wind
//! shift after exactly the seconds the user chose. Sampled on the core's timer (`lib.rs`
//! `advance`, four times a second), which holds a value until the next one comes: a slow
//! instrument's readings count for as long as they stood.
//!
//! The lowest and highest (`ranges.rs`) and the graphs (`graphs.rs`) take the value itself.

use crate::graphs;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};
use vessel::{BoatValue, Origin, describe::Kind};

/// The seconds a tile may average over (its `average`; none or 0 is off).
pub const SECONDS: [u32; 3] = [5, 10, 30];

/// What a wind tile shows, whichever wind and look are chosen: the other wind is a marker on it,
/// and the true one is over the water or the ground, whichever there is.
const WIND: [&str; 6] = [
    "environment.wind.angleApparent",
    "environment.wind.speedApparent",
    "environment.wind.angleTrueWater",
    "environment.wind.angleTrueGround",
    "environment.wind.speedTrue",
    "environment.wind.speedOverGround",
];

#[derive(Debug, Default)]
struct Window {
    /// The last seconds' samples, oldest first (SI).
    samples: VecDeque<(Instant, f64)>,
    average: Option<f64>,
    /// Who gave the samples (FR-DAT-015): an instrument's reading and a value worked out may
    /// differ, and aren't averaged together.
    origin: Option<Origin>,
    /// Nothing fresh came at the last look: what comes next has nothing to do with what's kept.
    lost: bool,
}

impl Window {
    fn note(&mut self, value: Option<&BoatValue>, seconds: u32, now: Instant) {
        let fresh = value
            .filter(|v| !v.stale)
            .and_then(|v| v.value.as_f64().map(|x| (x, v)))
            .filter(|(x, _)| x.is_finite());
        let Some((x, v)) = fresh else {
            // The last average stays, for a tile to show as not updating.
            self.lost = true;
            return;
        };
        let changed = self.origin.replace(v.origin) != Some(v.origin);
        if std::mem::take(&mut self.lost) || changed {
            self.samples.clear();
        }
        self.samples.push_back((now, x));
        let window = Duration::from_secs(u64::from(seconds));
        while let Some((at, _)) = self.samples.front()
            && now.saturating_duration_since(*at) >= window
        {
            self.samples.pop_front();
        }
        self.average = Some(average(self.samples.iter().map(|s| s.1), v.kind));
    }
}

/// The average of at least one number. Directions are averaged as directions: 179° to port and
/// 179° to starboard make dead aft, and 359° and 1° make north.
fn average(samples: impl ExactSizeIterator<Item = f64>, kind: Kind) -> f64 {
    let n = samples.len() as f64;
    match kind {
        Kind::Angle | Kind::Bearing => {
            let (sin, cos) = samples.fold((0.0, 0.0), |(s, c), x| (s + x.sin(), c + x.cos()));
            let a = sin.atan2(cos);
            if kind == Kind::Bearing {
                a.rem_euclid(std::f64::consts::TAU)
            } else {
                a
            }
        }
        _ => samples.sum::<f64>() / n,
    }
}

#[derive(Debug, Default)]
pub struct Averages {
    by_path: BTreeMap<(String, u32), Window>,
    /// The dashboards' list the tiles were found in, and what they ask for.
    list: Option<serde_json::Value>,
    wanted: Vec<(String, u32)>,
}

impl Averages {
    /// Takes in the values now for the averages asked for in `dashboards` (the setting
    /// "dashboards.list").
    pub fn note(
        &mut self,
        dashboards: Option<&serde_json::Value>,
        values: &[BoatValue],
        now: Instant,
    ) {
        if self.list.as_ref() != dashboards {
            self.list = dashboards.cloned();
            self.wanted = wanted(dashboards);
            let wanted = &self.wanted;
            self.by_path.retain(|k, _| wanted.contains(k));
        }
        for key in &self.wanted {
            let value = values.iter().find(|v| v.path == key.0);
            self.by_path
                .entry(key.clone())
                .or_default()
                .note(value, key.1, now);
        }
    }

    /// Fills in each value's averages.
    pub fn fill(&self, values: &mut [BoatValue]) {
        for ((path, seconds), w) in &self.by_path {
            if let Some(a) = w.average
                && let Some(v) = values.iter_mut().find(|v| &v.path == path)
            {
                v.averages.insert(*seconds, a);
            }
        }
    }
}

/// The paths and seconds asked for by the tiles of any of the dashboards.
fn wanted(dashboards: Option<&serde_json::Value>) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for t in graphs::tiles(dashboards) {
        let seconds = t.get("average").and_then(|a| a.as_u64()).unwrap_or(0);
        let Some(seconds) = SECONDS.into_iter().find(|s| u64::from(*s) == seconds) else {
            continue;
        };
        let text = |k: &str| t.get(k).and_then(|x| x.as_str()).unwrap_or("");
        let paths: Vec<&str> = match text("type") {
            // A graph averages over its own spacing.
            "number" if text("shape") != "graph" => vec![text("path")],
            "direction" => vec![text("path"), text("also")],
            "wind" => WIND.to_vec(),
            _ => continue,
        };
        for p in paths.into_iter().filter(|p| !p.is_empty()) {
            let key = (p.to_string(), seconds);
            if !out.contains(&key) {
                out.push(key);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const AWA: &str = "environment.wind.angleApparent";
    const AWS: &str = "environment.wind.speedApparent";

    fn value(path: &str, x: f64) -> BoatValue {
        BoatValue::worked_out(path, Some(x), None)
    }

    fn dashboards(tiles: serde_json::Value) -> serde_json::Value {
        serde_json::json!([{ "id": "d1", "name": "Sailing", "layouts": [{ "tiles": tiles }] }])
    }

    fn wind(seconds: u32) -> serde_json::Value {
        dashboards(serde_json::json!([{ "type": "wind", "average": seconds }]))
    }

    /// Four looks a second, as the core's timer makes them, from `from` seconds after `start`:
    /// each time's average.
    fn run(
        a: &mut Averages,
        list: &serde_json::Value,
        start: Instant,
        (from, to): (f64, f64),
        path: &str,
        seconds: u32,
        at: impl Fn(f64) -> f64,
    ) -> Vec<f64> {
        let looks = ((to - from) * 4.0) as u32;
        (0..looks)
            .map(|i| {
                let t = from + f64::from(i) / 4.0;
                let mut v = [value(path, at(t))];
                a.note(Some(list), &v, start + Duration::from_secs_f64(t));
                a.fill(&mut v);
                v[0].averages[&seconds]
            })
            .collect()
    }

    /// How far a list swings either side of its middle.
    fn swing(x: &[f64]) -> f64 {
        let (lo, hi) = x
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
        (hi - lo) / 2.0
    }

    #[test]
    fn a_rolling_boats_wind_is_steadier() {
        // 12 kn swinging 3 kn either way, rolling in 4 seconds, then a slow 7.
        for (period, seconds, left) in [
            (4.0, 5, 0.6),
            (4.0, 10, 0.45),
            (7.0, 5, 1.1),
            (7.0, 30, 0.3),
        ] {
            let mut a = Averages::default();
            let all = run(
                &mut a,
                &wind(seconds),
                Instant::now(),
                (0.0, 90.0),
                AWS,
                seconds,
                |t| 12.0 + 3.0 * (TAU * t / period).sin(),
            );
            // Once the window is full.
            let steady = &all[seconds as usize * 4..];
            assert!(
                swing(steady) < left,
                "{period} s, {seconds} s: {}",
                swing(steady)
            );
            assert!(steady.iter().all(|x| (x - 12.0).abs() < left));
        }
    }

    #[test]
    fn a_wind_shift_is_shown_in_full_after_the_seconds_chosen() {
        let mut a = Averages::default();
        let all = run(&mut a, &wind(5), Instant::now(), (0.0, 30.0), AWS, 5, |t| {
            if t < 10.0 { 5.0 } else { 9.0 }
        });
        assert_eq!(all[39], 5.0);
        assert!((all[50] - 7.0).abs() < 0.3, "halfway: {}", all[50]);
        assert_eq!(all[60], 9.0);
    }

    #[test]
    fn directions_are_averaged_as_directions() {
        let swinging = |middle: f64| {
            move |t: f64| {
                let x = (middle + 15.0 * (TAU * t / 4.0).sin()).to_radians();
                x.sin().atan2(x.cos())
            }
        };
        let mut a = Averages::default();
        // Dead aft, port and starboard in turn: never the bow.
        let all = run(
            &mut a,
            &wind(5),
            Instant::now(),
            (0.0, 20.0),
            AWA,
            5,
            swinging(180.0),
        );
        assert!(all[20..].iter().all(|x| x.to_degrees().abs() > 175.0));

        // A course either side of north: 0 to 360, as it's sent.
        const COG: &str = "navigation.courseOverGroundTrue";
        let list = dashboards(serde_json::json!([
            { "type": "direction", "path": COG, "also": "navigation.headingTrue", "average": 5 }
        ]));
        let north = swinging(357.0);
        let all = run(&mut a, &list, Instant::now(), (0.0, 20.0), COG, 5, |t| {
            north(t).rem_euclid(TAU)
        });
        assert!(
            all[20..]
                .iter()
                .all(|x| (352.0..360.0).contains(&x.to_degrees()))
        );
    }

    #[test]
    fn starts_afresh_when_the_value_comes_back() {
        let (mut a, list, start) = (Averages::default(), wind(30), Instant::now());
        run(&mut a, &list, start, (0.0, 10.0), AWS, 30, |_| 5.0);
        // Not updating: the last average stays with it.
        let mut old = value(AWS, 5.0);
        old.stale = true;
        let mut v = [old];
        a.note(Some(&list), &v, start + Duration::from_secs(11));
        a.fill(&mut v);
        assert_eq!(v[0].averages[&30], 5.0);
        // Gone altogether, then back within the 30 seconds.
        a.note(Some(&list), &[], start + Duration::from_secs(12));
        let back = run(&mut a, &list, start, (13.0, 14.0), AWS, 30, |_| 9.0);
        assert_eq!(back[0], 9.0);
    }

    #[test]
    fn starts_afresh_when_someone_else_gives_the_value() {
        let (mut a, list, start) = (Averages::default(), wind(30), Instant::now());
        run(&mut a, &list, start, (0.0, 10.0), AWS, 30, |_| 5.0);
        let mut v = [BoatValue {
            origin: Origin::Instruments,
            ..value(AWS, 9.0)
        }];
        a.note(Some(&list), &v, start + Duration::from_secs(10));
        a.fill(&mut v);
        assert_eq!(v[0].averages[&30], 9.0);
    }

    #[test]
    fn only_what_a_tile_asks_for() {
        let depth = "environment.depth.belowTransducer";
        let list = dashboards(serde_json::json!([
            { "type": "number", "path": AWS, "average": 5 },
            { "type": "number", "path": AWS, "average": 10 },
            { "type": "number", "path": AWS, "average": 10 },
            { "type": "number", "path": AWS },
            { "type": "number", "path": depth, "shape": "graph", "average": 5 },
            { "type": "number", "path": depth, "average": 7 },
            { "type": "percent", "path": depth, "average": 5 },
            { "type": "wind" }
        ]));
        assert_eq!(
            wanted(Some(&list)),
            [(AWS.to_string(), 5), (AWS.to_string(), 10)]
        );
        assert_eq!(wanted(None), []);

        let (mut a, now) = (Averages::default(), Instant::now());
        let mut v = [value(AWS, 5.0), value(depth, 3.0)];
        a.note(Some(&list), &v, now);
        a.fill(&mut v);
        assert_eq!(v[0].averages.keys().collect::<Vec<_>>(), [&5, &10]);
        assert!(v[1].averages.is_empty());
        // The tiles gone, so are the averages.
        a.note(None, &v, now);
        v[0].averages.clear();
        a.fill(&mut v);
        assert!(v[0].averages.is_empty());
    }

    #[test]
    fn words_have_none() {
        let list = dashboards(serde_json::json!([
            { "type": "number", "path": "navigation.state", "average": 5 }
        ]));
        let mut v = [value("navigation.state", 0.0)];
        v[0].value = "sailing".into();
        let mut a = Averages::default();
        a.note(Some(&list), &v, Instant::now());
        a.fill(&mut v);
        assert!(v[0].averages.is_empty());
    }
}
