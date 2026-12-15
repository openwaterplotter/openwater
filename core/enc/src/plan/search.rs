//! The cheapest way through the grid: A* over 16 directions, from the start to the end cell,
//! with the water each can reach, and the nearest water to a place on land.

use super::Settings;
use super::grid::{Grid, What, bearing_of};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// How far a place in shallow water, on land or at a dock is moved to reach water the route
/// can use (metres).
const SNAP_M: f64 = 1_500.0;

/// The 16 moves: the 8 neighbours and the knight's moves, for straighter lines than 8 give.
const MOVES: [(i64, i64); 16] = [
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, 1),
    (-1, -1),
    (1, -1),
    (2, 1),
    (1, 2),
    (-1, 2),
    (-2, 1),
    (-2, -1),
    (-1, -2),
    (1, -2),
    (2, -1),
];

/// The cells a move passes beside or through on the way, which must be water too (no corner
/// is cut).
fn passes((dx, dy): (i64, i64)) -> [(i64, i64); 2] {
    let (sx, sy) = (dx.signum(), dy.signum());
    match (dx.abs(), dy.abs()) {
        (1, 1) => [(sx, 0), (0, sy)],
        (2, 1) => [(sx, 0), (sx, sy)],
        (1, 2) => [(0, sy), (sx, sy)],
        _ => [(0, 0), (0, 0)],
    }
}

#[derive(PartialEq)]
struct Open {
    f: f64,
    i: usize,
}

impl Eq for Open {}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        // The cheapest first from a max-heap.
        other.f.total_cmp(&self.f)
    }
}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The cheapest way from cell `from` to `to`: the cells, and the cost to each.
pub(super) fn search(
    g: &Grid,
    from: (i64, i64),
    to: (i64, i64),
    settings: &Settings,
) -> Option<Vec<((i64, i64), f64)>> {
    let w = i64::try_from(g.w).ok()?;
    let start = g.index(from.0, from.1)?;
    let goal = g.index(to.0, to.1)?;
    let mut cost = vec![f64::INFINITY; g.w * g.h];
    let mut came: Vec<u8> = vec![u8::MAX; g.w * g.h];
    *cost.get_mut(start)? = 0.0;
    let goal_xy = g.centre(to.0, to.1);
    let guess = |c: i64, r: i64| {
        let (x, y) = g.centre(c, r);
        (x - goal_xy.0).hypot(y - goal_xy.1)
    };
    let mut open = BinaryHeap::new();
    open.push(Open {
        f: guess(from.0, from.1),
        i: start,
    });
    while let Some(Open { f, i }) = open.pop() {
        let ic = i64::try_from(i).ok()?;
        let (c, r) = (ic % w, ic / w);
        let here = cost.get(i).copied().unwrap_or(f64::INFINITY);
        if f > here + guess(c, r) + 1e-6 {
            continue; // A stale entry: found cheaper since.
        }
        if i == goal {
            break;
        }
        for (m, &(dx, dy)) in MOVES.iter().enumerate() {
            let (nc, nr) = (c + dx, r + dy);
            if !g.open(nc, nr)
                || passes((dx, dy))
                    .iter()
                    .any(|&(px, py)| !g.open(c + px, r + py))
            {
                continue;
            }
            let Some(n) = g.index(nc, nr) else { continue };
            let length = ((dx * dx + dy * dy) as f64).sqrt() * g.cell;
            let step = length * g.cost(nc, nr, bearing_of(dx as f64, dy as f64), settings);
            let through = here + step;
            if let Some(best) = cost.get_mut(n)
                && through < *best
            {
                *best = through;
                if let Some(k) = came.get_mut(n) {
                    *k = u8::try_from(m).unwrap_or(u8::MAX);
                }
                open.push(Open {
                    f: through + guess(nc, nr),
                    i: n,
                });
            }
        }
    }
    // Back from the goal along the moves that reached each cell.
    let mut path = vec![(to, cost.get(goal).copied()?)];
    if !path.first()?.1.is_finite() {
        return None;
    }
    let (mut c, mut r) = to;
    let mut guard = g.w * g.h;
    while (c, r) != from {
        let i = g.index(c, r)?;
        let (dx, dy) = *MOVES.get(usize::from(*came.get(i)?))?;
        (c, r) = (c - dx, r - dy);
        path.push(((c, r), cost.get(g.index(c, r)?).copied()?));
        guard = guard.checked_sub(1)?;
    }
    path.reverse();
    Some(path)
}

/// The water cells a boat can reach from cell `from` (the search's moves, no corner cut).
pub(super) fn reachable(g: &Grid, from: (i64, i64)) -> Vec<bool> {
    let mut seen = vec![false; g.w * g.h];
    let mut todo = vec![from];
    if let Some(s) = g.index(from.0, from.1).and_then(|i| seen.get_mut(i)) {
        *s = true;
    }
    while let Some((c, r)) = todo.pop() {
        for &(dx, dy) in MOVES.iter().take(8) {
            let (nc, nr) = (c + dx, r + dy);
            if !g.open(nc, nr)
                || passes((dx, dy))
                    .iter()
                    .any(|&(px, py)| !g.open(c + px, r + py))
            {
                continue;
            }
            if let Some(s) = g.index(nc, nr).and_then(|i| seen.get_mut(i))
                && !*s
            {
                *s = true;
                todo.push((nc, nr));
            }
        }
    }
    seen
}

/// The nearest water cell to a place (within [`SNAP_M`]; one of `within` if given), and what
/// the place's own cell is when it isn't that water. Without `within`, a place in a pocket of
/// deep water inside shallows would be cut off from the rest.
pub(super) fn nearest_water(
    g: &Grid,
    at: (f64, f64),
    within: Option<&[bool]>,
) -> Option<((i64, i64), Option<What>)> {
    let ok = |c: i64, r: i64| {
        g.open(c, r)
            && within.is_none_or(|w| {
                g.index(c, r)
                    .and_then(|i| w.get(i).copied())
                    .unwrap_or(false)
            })
    };
    let (c0, r0) = g.cell_of(at);
    if ok(c0, r0) {
        return Some(((c0, r0), None));
    }
    // A place in open water is where the boat is going: never moved, not even to water it can
    // reach (that would end the route short of a low bridge, say).
    if g.open(c0, r0) {
        return None;
    }
    let reach = (SNAP_M / g.cell).ceil() as i64;
    for ring in 1..=reach {
        let mut best: Option<((i64, i64), f64)> = None;
        for r in r0 - ring..=r0 + ring {
            for c in c0 - ring..=c0 + ring {
                if (c - c0).abs() != ring && (r - r0).abs() != ring {
                    continue;
                }
                if ok(c, r) {
                    let (x, y) = g.centre(c, r);
                    let d = (x - at.0).hypot(y - at.1);
                    if best.is_none_or(|(_, b)| d < b) {
                        best = Some(((c, r), d));
                    }
                }
            }
        }
        if let Some((cell, _)) = best {
            return Some((cell, Some(g.what_at(c0, r0))));
        }
    }
    None
}
