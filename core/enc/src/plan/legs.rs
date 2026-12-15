//! The way found, straightened into a few legs: each no costlier than the cells it replaces.

use super::grid::{Grid, bearing_of};
use super::{HARBOUR_M, Settings};

/// The cost of going straight from `a` to `b` (metres in the frame), infinite if anything
/// blocks it, and the least room on the way (metres to the nearest blocked cell).
fn straight_cost(g: &Grid, a: (f64, f64), b: (f64, f64), settings: &Settings) -> (f64, f64) {
    let length = (b.0 - a.0).hypot(b.1 - a.1);
    let steps = (length / (g.cell / 3.0)).ceil().max(1.0);
    let bearing = bearing_of(b.0 - a.0, b.1 - a.1);
    let step = length / steps;
    let mut total = 0.0;
    let mut room = f64::MAX;
    for s in 1..=(steps as i64) {
        let t = (s as f64 - 0.5) / steps;
        let (c, r) = g.cell_of((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)));
        if !g.open(c, r) {
            return (f64::INFINITY, 0.0);
        }
        total += step * g.cost_with(c, r, bearing, settings, true);
        room = room.min(g.clearance(c, r));
    }
    (total, room)
}

/// The way's cells straightened into legs: from each turn, as far as a straight leg goes at
/// no more cost than the way it replaces, and with as much room as it had up to the margin
/// (so it keeps the margin round a corner, and crosses lanes square).
pub(super) fn straighten(
    g: &Grid,
    way: &[((f64, f64), f64)],
    settings: &Settings,
) -> Vec<(f64, f64)> {
    let Some(&(first, _)) = way.first() else {
        return Vec::new();
    };
    let mut out = vec![first];
    let mut i = 0;
    let last = way.len().saturating_sub(1);
    while i < last {
        let Some(&(a, cost_a)) = way.get(i) else {
            break;
        };
        let mut best = i + 1;
        let mut j = i + 1;
        // The least room the way has from `i` to `j`.
        let mut way_room = f64::MAX;
        while j <= last {
            let Some(&(b, cost_b)) = way.get(j) else {
                break;
            };
            let (c, r) = g.cell_of(b);
            way_room = way_room.min(g.clearance(c, r));
            let (cost, room) = straight_cost(g, a, b, settings);
            let wanted = way_room.min(settings.margin_m) - g.cell * 0.25;
            if cost <= (cost_b - cost_a) * 1.02 + g.cell * 0.5 && room >= wanted {
                best = j;
            } else if j - best > 12 {
                break;
            }
            j += 1;
        }
        if let Some(&(p, _)) = way.get(best) {
            out.push(p);
        }
        i = best;
    }
    out
}

/// Turns that aren't needed, taken out: one goes where the straight line past it costs no
/// more than the two legs, with as much room. The grid's steps leave short zig-zags behind.
pub(super) fn tidy(g: &Grid, mut points: Vec<(f64, f64)>, settings: &Settings) -> Vec<(f64, f64)> {
    loop {
        let mut changed = false;
        let mut k = 1;
        while k + 1 < points.len() {
            let (Some(&a), Some(&b), Some(&c)) =
                (points.get(k - 1), points.get(k), points.get(k + 1))
            else {
                break;
            };
            let (ab, room_ab) = straight_cost(g, a, b, settings);
            let (bc, room_bc) = straight_cost(g, b, c, settings);
            let (ac, room_ac) = straight_cost(g, a, c, settings);
            // In harbour, near either end, everything is close: off the floats and the
            // shallows is enough.
            let harbour = [points.first(), points.last()]
                .iter()
                .flatten()
                .any(|p| (b.0 - p.0).hypot(b.1 - p.1) < HARBOUR_M);
            let wanted = if harbour {
                (g.cell * 0.5).min(room_ab.min(room_bc))
            } else {
                room_ab.min(room_bc).min(settings.margin_m) - g.cell * 0.5
            };
            let cheap = harbour || ac <= (ab + bc) * 1.03 + g.cell * 0.5;
            if ac.is_finite() && cheap && room_ac >= wanted {
                points.remove(k);
                changed = true;
            } else {
                k += 1;
            }
        }
        if !changed {
            return points;
        }
    }
}
