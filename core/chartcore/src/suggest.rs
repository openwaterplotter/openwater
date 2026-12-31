//! Suggested routes (FR-NAV-015): the shell asks for a route from the boat, or from the route's
//! last route point, to a tapped place. First the values it will use are shown (`stage` "ask":
//! the boat's safety depth and mast height, the margin, traffic lanes, and what the charts there
//! measure depths and clearances from), changeable for this route (the traffic
//! lanes choice is kept for the next); then it's worked out on a
//! thread (enc::plan) and put on the chart as the route, with notes on its narrow legs.
//!
//! The planning runs on a thread for slow work; it takes copies of what it needs, never the
//! lock, and a numbered request (`seq`) so an answer that comes after the user moved on is
//! dropped, as the tap's (explain.rs) is.

use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;

use crate::{SharedState, chart_manager, hazards, lock, route, user_settings};
use settings::keys;

/// The margin kept from dangers, shallow water and land where there's room: 30 m.
pub const MARGIN_M: f64 = 30.0;

/// The suggestion being made, for the shell's dialog and route bar.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SuggestView {
    pub stage: Stage,
    /// From the boat, or from the route's last route point.
    pub from_boat: bool,
    /// [lat, lon] of the start and the end, and the distance between them (metres).
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub distance_m: f64,
    /// The values it plans with: the boat's settings until changed for this route. Metres.
    pub safety_depth: f64,
    pub mast_height: f64,
    pub margin_m: f64,
    /// As in the last route planned (setting "nav.route_avoid_lanes").
    pub avoid_lanes: bool,
    /// Where the values come from: true when they're the boat's settings ("boat.safety_depth",
    /// "boat.mast_height"), false when changed for this route.
    pub depth_from_settings: bool,
    pub mast_from_settings: bool,
    /// What the charts there measure depths and clearances from, in a few words with the
    /// datum's short name ("low tide (MLLW)"), most used first.
    pub depth_datum: Vec<String>,
    pub height_datum: Vec<String>,
    /// [`Stage::Failed`]: why.
    pub problem: Option<Problem>,
    /// "done": the route points it added, from this one (0-based) to the end.
    pub first: usize,
}

/// Where the suggestion is; the state gives it as "ask", "working", ...
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// No suggestion: nothing is shown.
    #[default]
    Off,
    /// Showing the values it will plan with.
    Ask,
    Working,
    /// The route is on the chart.
    Done,
    Failed,
}

/// Why a suggestion failed; the state gives it as "too_far", "no_way", ...
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// enc::plan's.
    TooFar,
    NoChartAtStart,
    NoChartAtEnd,
    NoWay,
    NoCharts,
    /// From the boat, without a fix.
    NoPosition,
    /// From the last route point, without a route.
    NoRoute,
    /// The route can't be changed while it's followed.
    Following,
}

impl From<enc::plan::Problem> for Problem {
    fn from(p: enc::plan::Problem) -> Self {
        match p {
            enc::plan::Problem::TooFar => Problem::TooFar,
            enc::plan::Problem::NoChartAtStart => Problem::NoChartAtStart,
            enc::plan::Problem::NoChartAtEnd => Problem::NoChartAtEnd,
            enc::plan::Problem::NoWay => Problem::NoWay,
        }
    }
}

/// The suggestion's working state, kept in Shared.
#[derive(Debug, Clone, Default)]
pub struct Suggest {
    pub view: SuggestView,
    /// The latest request: an older answer is dropped.
    pub asked: crate::latest::Latest,
    /// The route before the suggestion went on the chart, to put back for Change values.
    pub base: Option<Vec<[f64; 2]>>,
    /// The route's hazards before (hazards.rs), to put back with it.
    pub base_hazards: Option<Vec<hazards::Hazard>>,
    /// The route as the suggestion left it: once the route is edited, the notes are stale and
    /// the suggestion is over.
    pub applied: Option<Vec<[f64; 2]>>,
}

/// What the shell sees: nothing once the suggested route has been changed by hand.
pub fn view<'a>(s: &'a Suggest, route: &[[f64; 2]]) -> Option<&'a SuggestView> {
    match (s.view.stage, &s.applied) {
        (Stage::Off, _) => None,
        (Stage::Done, Some(applied)) if !same(applied, route) => None,
        _ => Some(&s.view),
    }
}

/// The same route points. Not exactly equal: the route is kept as text, and reading a number
/// back can come out a hair different from the one written (serde_json's default parsing).
fn same(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (p[0] - q[0]).abs() < 1e-9 && (p[1] - q[1]).abs() < 1e-9)
}

fn fail(shared: &SharedState, problem: Problem) {
    let mut s = lock(shared);
    s.suggest.asked.ask();
    s.suggest.view.stage = Stage::Failed;
    s.suggest.view.problem = Some(problem);
}

/// The shell's "Route from here": from the boat (`from_boat`) or the route's last route point
/// to `to` ([lat, lon]). Shows the values it will use ("ask").
pub fn open(shared: &SharedState, from_boat: bool, to: [f64; 2]) {
    let ok = to.iter().all(|v| v.is_finite()) && to[0].abs() <= 85.0 && to[1].abs() <= 180.0;
    if !ok {
        return;
    }
    let (start, path, view) = {
        let s = lock(shared);
        let v = &s.settings.view.values;
        let following = keys::yes(v, keys::NAV_ROUTE_FOLLOWING);
        let start = if from_boat {
            let snap = s.vessel.snapshot(Instant::now());
            snap.fresh_position().ok_or(Problem::NoPosition)
        } else {
            s.settings.nav.route.last().copied().ok_or(Problem::NoRoute)
        };
        let start = if following {
            Err(Problem::Following)
        } else {
            start
        };
        let view = SuggestView {
            stage: Stage::Ask,
            from_boat,
            to,
            safety_depth: keys::number(v, keys::BOAT_SAFETY_DEPTH),
            mast_height: keys::number(v, keys::BOAT_MAST_HEIGHT),
            margin_m: MARGIN_M,
            avoid_lanes: keys::yes(v, keys::NAV_ROUTE_AVOID_LANES),
            depth_from_settings: true,
            mast_from_settings: true,
            ..SuggestView::default()
        };
        (start, chart_manager::chartset_path(&s.charts), view)
    };
    let start = match start {
        Ok(p) => p,
        Err(problem) => {
            lock(shared).suggest = Suggest {
                view: SuggestView {
                    stage: Stage::Failed,
                    problem: Some(problem),
                    ..view
                },
                ..Suggest::default()
            };
            return;
        }
    };
    let seq = {
        let mut s = lock(shared);
        let mut asked = s.suggest.asked;
        let seq = asked.ask();
        s.suggest = Suggest {
            view: SuggestView {
                from: start,
                distance_m: route::leg(start, to).distance_m,
                ..view
            },
            asked,
            ..Suggest::default()
        };
        seq
    };
    let Some(path) = path else {
        fail(shared, Problem::NoCharts);
        return;
    };
    let Some(bounds) = enc::plan::bounds(pos(start), pos(to)) else {
        fail(shared, Problem::TooFar);
        return;
    };
    // What the charts measure from: quick, but it reads the index, so off the caller's thread.
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let datums = enc::objects::datums_in_box(&path, bounds).unwrap_or_default();
        let mut s = lock(&shared);
        if s.suggest.asked.is(seq) {
            s.suggest.view.depth_datum = words(&datums.depths, enc::datum::named);
            s.suggest.view.height_datum = words(&datums.heights, enc::datum::named);
        }
    });
}

fn words(codes: &[u8], word: fn(u8) -> String) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in codes.iter().map(|&c| word(c)) {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

fn pos(p: [f64; 2]) -> enc::Pos {
    enc::Pos {
        lat: p[0],
        lon: p[1],
    }
}

/// The values chosen in the dialog (metres): work the route out and put it on the chart.
pub fn plan(
    shared: &SharedState,
    safety_depth: f64,
    mast_height: f64,
    margin_m: f64,
    avoid_lanes: bool,
) {
    let fine = |v: f64, most: f64| v.is_finite() && (0.0..=most).contains(&v);
    if !(fine(safety_depth, 100.0) && fine(mast_height, 100.0) && fine(margin_m, 500.0)) {
        return;
    }
    let (seq, from, to, path) = {
        let mut s = lock(shared);
        // From the values shown, or again with others after no way was found.
        let may = matches!(
            (s.suggest.view.stage, s.suggest.view.problem),
            (Stage::Ask, _) | (Stage::Failed, Some(Problem::NoWay))
        );
        if !may {
            return;
        }
        let v = &s.settings.view.values;
        let settings_depth = keys::number(v, keys::BOAT_SAFETY_DEPTH);
        let settings_mast = keys::number(v, keys::BOAT_MAST_HEIGHT);
        let path = chart_manager::chartset_path(&s.charts);
        s.suggest.asked.ask();
        let view = &mut s.suggest.view;
        view.stage = Stage::Working;
        view.problem = None;
        view.safety_depth = safety_depth;
        view.mast_height = mast_height;
        view.margin_m = margin_m;
        view.avoid_lanes = avoid_lanes;
        view.depth_from_settings = (safety_depth - settings_depth).abs() < 0.005;
        view.mast_from_settings = (mast_height - settings_mast).abs() < 0.005;
        let (from, to) = (view.from, view.to);
        // Kept only once a route is planned with it: a switch tried and closed isn't a choice.
        user_settings::set_in(
            &mut s,
            keys::NAV_ROUTE_AVOID_LANES,
            serde_json::Value::Bool(avoid_lanes),
        );
        (s.suggest.asked.number(), from, to, path)
    };
    let Some(path) = path else {
        fail(shared, Problem::NoCharts);
        return;
    };
    let settings = enc::plan::Settings {
        safety_depth,
        mast_height,
        margin_m,
        avoid_lanes,
    };
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let (from, to) = (pos(from), pos(to));
        let result = enc::plan::suggest(
            |b| enc::objects::in_box_layers(&path, b, &enc::plan::LAYERS),
            from,
            to,
            settings,
        )
        .map(|(mut plan, objects)| {
            let plain = objects;
            enc::plan::check(&plain, &plan.points, settings, &mut plan.notes);
            plan
        });
        finish(&shared, seq, result);
    });
}

/// Puts a worked-out route on the chart, or says why there isn't one.
fn finish(shared: &SharedState, seq: u64, result: Result<enc::plan::Plan, enc::plan::Problem>) {
    let plan = match result {
        Ok(plan) => plan,
        Err(problem) => {
            let ours = {
                let s = lock(shared);
                s.suggest.asked.is(seq) && s.suggest.view.stage == Stage::Working
            };
            if ours {
                fail(shared, problem.into());
            }
            return;
        }
    };
    // The route there now is read, added to and written back under one lock, so an edit
    // can't land in between and be lost.
    let mut s = lock(shared);
    if !s.suggest.asked.is(seq) || s.suggest.view.stage != Stage::Working {
        return;
    }
    let base = s.settings.nav.route.clone();
    let from_boat = s.suggest.view.from_boat;
    let points: Vec<[f64; 2]> = plan.points.iter().map(|p| [p.lat, p.lon]).collect();
    // From the boat: the route starts at the boat, in place of the one there. From the last
    // route point: the new ones after it.
    let (wps, first) = if from_boat {
        (points, 0)
    } else {
        let first = base.len().saturating_sub(1);
        let mut wps = base.clone();
        wps.extend(points.into_iter().skip(1));
        (wps, first)
    };
    let before = s.settings.nav.hazards.clone();
    let words = {
        let view = &s.suggest.view;
        (
            keys::text(&s.settings.view.values, keys::UNITS_DEPTH)
                .parse()
                .unwrap_or_default(),
            view.safety_depth,
            view.mast_height,
            view.depth_datum.first().cloned(),
            view.height_datum.first().cloned(),
        )
    };
    route::replace(&mut s, &wps);
    // The hazards are part of the route, marked on it until acknowledged: from the last route
    // point, after the ones already on it.
    let (unit, safety_depth, mast_height, depth_datum, height_datum) = words;
    let words = hazards::Words {
        unit,
        safety_depth,
        mast_height,
        depth_datum: depth_datum.as_deref(),
        height_datum: height_datum.as_deref(),
        start: plan.points.first().map_or([0.0; 2], |p| [p.lat, p.lon]),
        end: plan.points.last().map_or([0.0; 2], |p| [p.lat, p.lon]),
    };
    let mut list = if from_boat {
        Vec::new()
    } else {
        before.clone()
    };
    for n in &plan.notes {
        let (title, reason) = words.describe(n);
        let h = hazards::new(&list, &wps, [n.lat, n.lon], title, reason);
        list.push(h);
    }
    hazards::set(&mut s, &list);
    s.suggest.base = Some(base);
    s.suggest.base_hazards = Some(before);
    s.suggest.applied = Some(wps);
    let view = &mut s.suggest.view;
    view.stage = Stage::Done;
    view.first = first;
}

/// "Change values": the route as it was before, and the values shown again.
pub fn change(shared: &SharedState) {
    let mut s = lock(shared);
    if s.suggest.view.stage != Stage::Done {
        return;
    }
    s.suggest.asked.ask();
    s.suggest.view.stage = Stage::Ask;
    s.suggest.applied = None;
    if let Some(base) = s.suggest.base.take() {
        let hazards = s.suggest.base_hazards.take().unwrap_or_default();
        route::replace(&mut s, &base);
        hazards::set(&mut s, &hazards);
    }
}

/// Closed: a route on the chart stays; one being worked out is dropped.
pub fn close(shared: &SharedState) {
    let mut s = lock(shared);
    s.suggest.asked.ask();
    s.suggest.view = SuggestView::default();
    s.suggest.base = None;
    s.suggest.base_hazards = None;
    s.suggest.applied = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_until_the_route_is_edited() {
        let route = vec![
            [47.6795, -122.4105],
            [47.638_434_618_754_39, -122.446_953_735_351_56],
        ];
        let mut s = Suggest {
            view: SuggestView {
                stage: Stage::Done,
                ..SuggestView::default()
            },
            applied: Some(route.clone()),
            ..Suggest::default()
        };
        // Read back from the text it's kept as: still the same route.
        let text = serde_json::to_string(&route).unwrap_or_default();
        let back: Vec<[f64; 2]> = serde_json::from_str(&text).unwrap_or_default();
        assert!(view(&s, &back).is_some());
        // A route point moved: the suggestion is over.
        let mut moved = route.clone();
        moved[1][0] += 0.001;
        assert!(view(&s, &moved).is_none());
        s.view.stage = Stage::Off;
        assert!(view(&s, &route).is_none());
    }

    #[test]
    fn the_lanes_choice_is_kept_for_the_next_route() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.db");
        let started = || {
            let shared = SharedState::default();
            user_settings::open(&shared, &file);
            let route = serde_json::json!("[[47.6,-122.4],[47.7,-122.5]]");
            user_settings::set(&shared, keys::NAV_ROUTE, route);
            shared
        };
        // The dialog's switch as it opens (with no charts here, so nothing is planned).
        let asked = |shared: &SharedState| {
            open(shared, false, [47.8, -122.5]);
            let mut s = lock(shared);
            s.suggest.view.stage = Stage::Ask;
            s.suggest.view.avoid_lanes
        };
        let shared = started();
        assert!(asked(&shared), "a new device keeps out of the lanes");
        // Closed without planning: nothing is kept.
        close(&shared);
        assert!(asked(&shared));
        plan(&shared, 3.0, 15.0, MARGIN_M, false);
        assert!(!asked(&shared));
        drop(shared);
        // After a restart too, and back again.
        let shared = started();
        assert!(!asked(&shared));
        plan(&shared, 3.0, 15.0, MARGIN_M, true);
        assert!(asked(&shared));
    }
}
