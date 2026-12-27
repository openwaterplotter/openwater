//! The values the dashboards graph, kept in memory while the app runs: for each graphed path, a
//! ring per spacing (1, 10, 30 or 60 s) of [`POINTS`] samples, each the average over its
//! spacing, NaN where nothing came. 720 is 12 minutes at a second up to 12 hours at a minute:
//! about 3,000 numbers a value. The core keeps them on its timer, as it does the lowest and
//! highest (`ranges.rs`), so a graph is there in any app that shows it.
//!
//! Sampled by the clock, not by counting timer ticks: a late tick on a busy Pi doesn't stretch
//! time, and a gap (the app busy, the value not sent for a while) is a gap, not old samples
//! joined to new ones.

use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;
use vessel::{BoatValue, describe::Kind};

/// The spacings a graph may use, seconds.
pub const EVERY: [u32; 4] = [1, 10, 30, 60];
/// Samples kept at each spacing.
pub const POINTS: usize = 720;
/// The longest spacing.
const LONGEST: u32 = 60;

#[derive(Debug, Default)]
struct Sum {
    sum: f64,
    sin: f64,
    cos: f64,
    k: u32,
}

#[derive(Debug)]
struct History {
    /// When the last sample was taken: a whole number of seconds after the first.
    last: Option<Instant>,
    /// Samples taken (seconds).
    n: u64,
    rings: [VecDeque<f64>; 4],
    sums: [Sum; 4],
}

impl History {
    fn new() -> Self {
        Self {
            last: None,
            n: 0,
            rings: Default::default(),
            sums: Default::default(),
        }
    }

    /// A sample `x` (NaN: none) at `now`. An angle (radians, signed) is averaged as a direction:
    /// 179° port and 179° starboard average to dead aft, not the bow. False if no whole second
    /// has passed since the last.
    fn add(&mut self, x: f64, now: Instant, angle: bool) -> bool {
        let steps = match self.last {
            None => 1,
            Some(last) => (now.saturating_duration_since(last).as_secs_f64()).round() as u64,
        };
        if steps < 1 {
            return false;
        }
        // At most as far back as the longest ring reaches.
        let longest = u64::from(LONGEST) * POINTS as u64;
        let steps = steps.min(longest);
        self.last = Some(match self.last {
            None => now,
            Some(last) => last + std::time::Duration::from_secs(steps),
        });
        for i in 0..steps {
            // A late tick (a few seconds) holds the value; a longer gap is a gap.
            let v = if i == steps - 1 || steps <= 5 {
                x
            } else {
                f64::NAN
            };
            self.n += 1;
            for (e, (ring, s)) in EVERY
                .iter()
                .zip(self.rings.iter_mut().zip(self.sums.iter_mut()))
            {
                if v.is_finite() {
                    if angle {
                        s.sin += v.sin();
                        s.cos += v.cos();
                    } else {
                        s.sum += v;
                    }
                    s.k += 1;
                }
                if self.n.is_multiple_of(u64::from(*e)) {
                    ring.push_back(match (s.k, angle) {
                        (0, _) => f64::NAN,
                        (_, true) => s.sin.atan2(s.cos),
                        (k, false) => s.sum / f64::from(k),
                    });
                    if ring.len() > POINTS {
                        ring.pop_front();
                    }
                    *s = Sum::default();
                }
            }
        }
        true
    }
}

#[derive(Debug, Default)]
pub struct Graphs {
    by_path: BTreeMap<String, History>,
    /// The dashboards' list the paths were found in, and those paths.
    list: Option<serde_json::Value>,
    paths: Vec<String>,
    /// Goes up with each sample, so the apps know to draw the graphs again.
    pub tick: u64,
}

impl Graphs {
    /// Takes in the values now (as the dashboard shows them) for the paths graphed in
    /// `dashboards` (the setting "dashboards.list").
    pub fn note(
        &mut self,
        dashboards: Option<&serde_json::Value>,
        values: &[BoatValue],
        now: Instant,
    ) {
        if self.list.as_ref() != dashboards {
            self.list = dashboards.cloned();
            self.paths = graphed(dashboards);
        }
        // A value no longer graphed starts afresh if it's graphed again.
        let paths = &self.paths;
        self.by_path.retain(|p, _| paths.contains(p));
        let mut any = false;
        for p in paths {
            let v = values.iter().find(|v| &v.path == p);
            let x = v
                .filter(|v| !v.stale)
                .and_then(|v| v.value.as_f64())
                .unwrap_or(f64::NAN);
            let angle = v.is_some_and(|v| v.kind == Kind::Angle);
            let h = self.by_path.entry(p.clone()).or_insert_with(History::new);
            any |= h.add(x, now, angle);
        }
        if any {
            self.tick += 1;
        }
    }

    /// The samples of `path` at a spacing of `every` seconds, oldest first (SI; NaN: a gap).
    /// None for a path not graphed or a spacing not kept.
    pub fn points(&self, path: &str, every: u32) -> Vec<f64> {
        let Some(i) = EVERY.iter().position(|e| *e == every) else {
            return Vec::new();
        };
        self.by_path
            .get(path)
            .and_then(|h| h.rings.get(i))
            .map(|r| r.iter().copied().collect())
            .unwrap_or_default()
    }
}

/// Every tile of every layout of the dashboards (the setting "dashboards.list").
pub fn tiles(dashboards: Option<&serde_json::Value>) -> impl Iterator<Item = &serde_json::Value> {
    fn list(v: Option<&serde_json::Value>) -> impl Iterator<Item = &serde_json::Value> {
        v.and_then(|l| l.as_array()).into_iter().flatten()
    }
    list(dashboards)
        .flat_map(|d| list(d.get("layouts")))
        .flat_map(|l| list(l.get("tiles")))
}

/// The paths of the number tiles drawn as graphs in any of the dashboards.
fn graphed(dashboards: Option<&serde_json::Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tiles(dashboards) {
        let is = |k: &str, v: &str| t.get(k).and_then(|x| x.as_str()) == Some(v);
        let path = t.get("path").and_then(|p| p.as_str()).unwrap_or("");
        if is("type", "number")
            && is("shape", "graph")
            && !path.is_empty()
            && !out.iter().any(|p| p == path)
        {
            out.push(path.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn value(path: &str, kind: Kind, x: f64) -> BoatValue {
        BoatValue {
            path: path.into(),
            name: String::new(),
            short: None,
            about: None,
            kind,
            value: x.into(),
            stale: false,
            low: None,
            high: None,
            averages: BTreeMap::new(),
        }
    }

    fn dashboards(path: &str) -> serde_json::Value {
        serde_json::json!([{ "layouts": [{ "tiles": [
            { "type": "number", "shape": "graph", "path": path },
            { "type": "number", "path": "environment.wind.speedApparent" }
        ] }] }])
    }

    #[test]
    fn by_the_clock() {
        let mut h = History::new();
        let start = Instant::now();
        let mut t = start;
        for _ in 0..12 {
            h.add(2.0, t, false);
            t += Duration::from_secs(1);
        }
        assert_eq!(h.rings[0].len(), 12);
        assert_eq!(h.rings[1].len(), 1);
        assert_eq!(h.rings[1][0], 2.0);
        // A late tick (2.4 s): the value held, no gap.
        t += Duration::from_millis(1400);
        h.add(3.0, t, false);
        assert_eq!(h.rings[0].len(), 14);
        assert!(h.rings[0].iter().all(|x| x.is_finite()));
        // A minute away: a gap of 59 seconds, then the value.
        t += Duration::from_secs(60);
        h.add(4.0, t, false);
        assert_eq!(h.rings[0].len(), 74);
        assert!(h.rings[0][14].is_nan() && h.rings[0][72].is_nan());
        assert_eq!(h.rings[0][73], 4.0);
        // The same tick twice: nothing more.
        assert!(!h.add(5.0, t, false));
        assert_eq!(h.rings[0].len(), 74);
    }

    #[test]
    fn angles_average_as_directions() {
        let mut h = History::new();
        let near_aft = 179f64.to_radians();
        let mut t = Instant::now();
        for i in 0..10 {
            h.add(if i % 2 == 1 { near_aft } else { -near_aft }, t, true);
            t += Duration::from_secs(1);
        }
        // Dead aft, not the bow.
        assert!((h.rings[1][0].abs() - std::f64::consts::PI).abs() < 0.01);
    }

    #[test]
    fn only_graphed_values_are_kept() {
        let mut g = Graphs::default();
        let list = dashboards("environment.depth.belowTransducer");
        let values = [
            value("environment.depth.belowTransducer", Kind::Depth, 5.0),
            value("environment.wind.speedApparent", Kind::Speed, 6.0),
        ];
        let mut t = Instant::now();
        for _ in 0..3 {
            g.note(Some(&list), &values, t);
            t += Duration::from_secs(1);
        }
        assert_eq!(
            g.points("environment.depth.belowTransducer", 1),
            vec![5.0; 3]
        );
        assert!(g.points("environment.wind.speedApparent", 1).is_empty());
        assert!(g.points("environment.depth.belowTransducer", 7).is_empty());
        assert_eq!(g.tick, 3);
        // No longer graphed: forgotten.
        g.note(Some(&serde_json::json!([])), &values, t);
        assert!(g.points("environment.depth.belowTransducer", 1).is_empty());
    }
}
