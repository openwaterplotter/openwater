//! What the route should say about itself: the shallowest water and the lowest clearance on
//! each leg, the lanes it crosses, each said once.

use super::grid::{Grid, NO_CHART, WATER, What, bearing_of, kind_name};
use super::{HARBOUR_M, Note, Settings};
use crate::Pos;
use crate::ahead::{self, Corridor, Limits};
use crate::geo::Frame;
use crate::objects::Object;

/// A leg is noted as running along a lane after this far in it (metres).
const LANE_NOTE_M: f64 = 100.0;

/// Notes about the same thing on legs one after the other (a narrow stretch over several
/// legs): the closest pass only.
pub(super) fn one_each(mut notes: Vec<Note>) -> Vec<Note> {
    notes.sort_by(|a, b| {
        a.leg
            .cmp(&b.leg)
            .then(a.distance_m.total_cmp(&b.distance_m))
    });
    let mut kept: Vec<Note> = Vec::new();
    for n in notes {
        let same = kept.iter().position(|k| {
            let at = |n: &Note| Pos {
                lon: n.lon,
                lat: n.lat,
            };
            let (dx, dy) = Frame::new(at(k)).xy(at(&n));
            let near = dy.abs() < 100.0 && dx.abs() < 100.0;
            // Through the shallows over several legs: one stretch of shallow water.
            let run = matches!(n.kind, "shallow" | "dries")
                && n.distance_m == 0.0
                && k.distance_m == 0.0
                && !n.place
                && !k.place;
            k.kind == n.kind && n.place == k.place && (run || (n.leg <= k.leg + 2 && near))
        });
        match same.and_then(|i| kept.get_mut(i)) {
            Some(k) => {
                let depth = min_of(k.depth_m, n.depth_m);
                let clearance = k.clearance_m.or(n.clearance_m);
                if n.distance_m < k.distance_m {
                    *k = n;
                }
                k.depth_m = depth;
                k.clearance_m = clearance;
            }
            None => kept.push(n),
        }
    }
    kept
}

pub(super) fn min_of(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Narrow legs and legs that run into something, from the grid.
pub(super) fn notes_from_grid(
    g: &Grid,
    frame: &Frame,
    points: &[(f64, f64)],
    settings: &Settings,
) -> Vec<Note> {
    let mut out = Vec::new();
    for (leg, w) in points.windows(2).enumerate() {
        let [a, b] = w else { continue };
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let steps = (length / (g.cell / 2.0)).ceil().max(1.0) as i64;
        let bearing = bearing_of(b.0 - a.0, b.1 - a.1);
        let mut closest: Option<(f64, (i64, i64))> = None;
        let mut into: Option<(What, (i64, i64))> = None;
        let mut in_lane: Option<(i64, i64)> = None;
        let mut lane_m = 0.0;
        for s in 0..=steps {
            let t = s as f64 / steps as f64;
            let cell = g.cell_of((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)));
            if g.what_at(cell.0, cell.1) != WATER {
                into = into.or(Some((g.what_at(cell.0, cell.1), cell)));
                continue;
            }
            let clear = g.clearance(cell.0, cell.1);
            if closest.is_none_or(|(c, _)| clear < c) {
                closest = Some((clear, cell));
            }
            // The lane's stepped edge, grazed by a leg beside it, isn't being in it.
            if settings.avoid_lanes
                && g.along_lane(cell.0, cell.1, bearing)
                && !g.lane_edge(cell.0, cell.1)
            {
                in_lane = in_lane.or(Some(cell));
                lane_m += length / steps as f64;
            }
        }
        let note = |kind, distance_m, cell: (i64, i64)| {
            Note::new(leg, kind, distance_m, frame.pos(g.centre(cell.0, cell.1)))
        };
        if let Some((what, cell)) = into {
            out.push(note(kind_name(what), 0.0, cell));
        } else if let Some((clear, cell)) = closest
            && clear < settings.margin_m * 0.9 - g.cell * 0.5
        {
            let (what, at) = nearest_blocked(g, cell).unwrap_or((NO_CHART, cell));
            // Passing a buoy or beacon in a marked channel isn't news.
            if !matches!(kind_name(what), "buoy" | "beacon") {
                out.push(note(kind_name(what), clear, at));
            }
        }
        // A few metres along a lane's edge before crossing it isn't news.
        if let Some(cell) = in_lane.filter(|_| lane_m > LANE_NOTE_M.max(3.0 * g.cell)) {
            out.push(note("traffic lane", 0.0, cell));
        }
    }
    out
}

/// The blocked cell nearest a water cell, and what it is.
fn nearest_blocked(g: &Grid, (c0, r0): (i64, i64)) -> Option<(What, (i64, i64))> {
    let reach = (f64::from(
        g.index(c0, r0)
            .and_then(|i| g.dist.get(i).copied())
            .unwrap_or(1.0),
    ) + 2.0)
        .ceil() as i64;
    let mut best: Option<(i64, (i64, i64))> = None;
    for r in r0 - reach..=r0 + reach {
        for c in c0 - reach..=c0 + reach {
            if !g.open(c, r) && g.index(c, r).is_some() {
                let d = (c - c0).pow(2) + (r - r0).pow(2);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, (c, r)));
                }
            }
        }
    }
    best.map(|(_, cell)| (g.what_at(cell.0, cell.1), cell))
}

/// How near a leg's line [`check`] looks for what it runs into (metres, either side).
pub(super) const ON_THE_LEG_M: f64 = 10.0;

/// What [`notes_from_grid`] notes and the charted shapes can measure.
const MEASURED: [&str; 8] = [
    "shallow",
    "dries",
    "land",
    "rock",
    "wreck",
    "obstruction",
    "buoy",
    "beacon",
];

/// A grid's cell holds the whole of anything in it, so a leg crossing the corner of a cell
/// with the edge of a shoal or a buoy in it reads as running into it (with large cells,
/// "Shallow water" over deep water, and "Buoy" on one passed). The grid's notes of running into
/// something on leg `leg` that the shapes don't find on the leg (`found`) are measured on the
/// shapes: within the margin, noted as passed at that distance; further, or a buoy or beacon
/// passed (not news, as in [`notes_from_grid`]), or near either end (in harbour), dropped.
#[allow(clippy::too_many_arguments)]
pub(super) fn measure_grid_notes(
    objects: &[Object],
    corridor: &Corridor,
    limits: Limits,
    settings: Settings,
    leg: usize,
    found: &[ahead::Hazard],
    ends: [Option<Pos>; 2],
    notes: &mut Vec<Note>,
) {
    let near_an_end = |p: Pos| {
        ends.iter().flatten().any(|e| {
            let (x, y) = Frame::new(*e).xy(p);
            x.hypot(y) < HARBOUR_M
        })
    };
    // The narrowest corridor (within the margin) the shapes show `kind` in: how far, and where.
    let nearest = |kind: &str| {
        let within = |w: f64| {
            let wide = Corridor {
                half_width_m: w,
                ..*corridor
            };
            ahead::hazards(objects, &wide, limits)
                .into_iter()
                .find(|h| h.kind == kind)
        };
        let mut far = settings.margin_m;
        let mut h = within(far)?;
        let mut close = ON_THE_LEG_M;
        for _ in 0..4 {
            let mid = (close + far) / 2.0;
            match within(mid) {
                Some(nearer) => (far, h) = (mid, nearer),
                None => close = mid,
            }
        }
        Some((far, h))
    };
    notes.retain_mut(|n| {
        if n.leg != leg
            || n.distance_m > 0.0
            || n.place
            || !MEASURED.contains(&n.kind)
            || found.iter().any(|h| h.kind == n.kind)
        {
            return true;
        }
        if matches!(n.kind, "buoy" | "beacon") || settings.margin_m <= ON_THE_LEG_M {
            return false;
        }
        match nearest(n.kind) {
            Some((d, h)) => {
                let p = Pos {
                    lat: h.lat,
                    lon: h.lon,
                };
                (n.distance_m, n.lat, n.lon, n.depth_m) = (d, p.lat, p.lon, h.depth);
                !near_an_end(p)
            }
            None => false,
        }
    });
}
