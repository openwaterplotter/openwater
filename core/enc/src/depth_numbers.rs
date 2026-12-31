//! From which zoom each depth number is on the map. Shoals first, then as many different depths as
//! there's room for: by depth alone a flat bay would repeat its shallowest one everywhere, and say
//! nothing of its channels.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_4, PI};

use crate::Pos;
use crate::coverage::{self, Polygon};
use crate::detail::SHORE_M;
use crate::rooms::{Near, STEP, Spot, world};

/// A depth on the chart, in metres.
#[derive(Debug, Clone, Copy)]
pub struct DepthNumber {
    pub spot: Spot,
    depth: f32,
    /// The least its depth area says.
    area: f32,
    /// In the shallows along the shore.
    shore: bool,
}

impl DepthNumber {
    /// Its rank: in its own depth area the shallowest first, so it says how deep the area is at
    /// least; the deepest area first, as that's where boats go; the shallows along the shore last,
    /// which the colors show already. Shallowest of all first would put a row of 0.3 along each
    /// shore and leave the channels without a number. `around`: the least its depth area says;
    /// None when it's in none.
    pub fn new(p: Pos, depth: f64, around: Option<f64>) -> DepthNumber {
        let around = around.unwrap_or(0.0);
        let shore = around < SHORE_M;
        let rank = if shore {
            1.0e6 + depth as f32
        } else {
            // Within an area by the depth, which is under 1 there.
            (-around + (depth - around).clamp(0.0, 9.0e3) / 1.0e4) as f32
        };
        DepthNumber {
            spot: Spot::new(p, rank),
            depth: depth as f32,
            area: around as f32,
            shore,
        }
    }

    /// Whether another says about the same: within `share` of the shallower one.
    fn like(&self, o: &DepthNumber, share: f32) -> bool {
        (self.depth - o.depth).abs() <= share * self.depth.min(o.depth)
    }
}

/// Where a depth number shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// From which zoom it has room.
    pub zoom: f32,
    /// In the shallows along the shore and no shoal: where two numbers would touch on the map, at
    /// the seam of two charts say, it gives way to the other, however shallow it is.
    pub shore: bool,
}

/// The rounds after the shoals: a depth shows when none like it (within that share of it) is
/// within that many times the spacing of numbers. So each stretch of water gives its shallowest
/// once, then what differs from it; whatever room is left then goes to the rest by rank.
const ROUNDS: [(f64, f32); 3] = [(4.0, 0.25), (2.8, 0.125), (1.9, 0.0625)];

/// What's notably deeper: by this share of the depth, and around a shoal also this many metres.
const SHOAL_SHARE: f32 = 0.25;
const SHOAL_M: f32 = 0.6;

/// From which zoom each of `numbers` has room, `apart` pixels from every one shown by then; for a
/// shoal only from those as shallow, so none deeper keeps it off the map. Zoom by zoom from
/// the first of `zooms`; one that's shown stays. One without room by the last zoom gets that.
/// `coverage`: the chart's, as beyond its edge nothing is known.
pub fn rooms(
    numbers: &[DepthNumber],
    apart: f64,
    zooms: std::ops::RangeInclusive<f64>,
    coverage: &[Polygon],
) -> Vec<Room> {
    let last = *zooms.end();
    let mut out: Vec<Room> = numbers
        .iter()
        .map(|n| Room {
            zoom: last as f32,
            shore: n.shore,
        })
        .collect();
    let at = |i: u32| numbers.get(i as usize);
    let mut waiting: Vec<u32> = (0..u32::try_from(numbers.len()).unwrap_or(u32::MAX)).collect();
    waiting.sort_by(|a, b| match (at(*a), at(*b)) {
        (Some(a), Some(b)) => a.spot.before(&b.spot),
        _ => std::cmp::Ordering::Equal,
    });
    let widest = ROUNDS.iter().fold(1.0, |most: f64, r| most.max(r.0));
    let mut shown: Vec<u32> = Vec::new();
    let mut zoom = *zooms.start();
    while zoom < last && !waiting.is_empty() {
        let side = world(apart, zoom);
        // The same places in two sizes of squares: those in the way, and those to differ from.
        let mut near = Near::new(side);
        let mut wide = Near::new(side * widest);
        for (n, &i) in shown.iter().filter_map(|i| Some((at(*i)?, i))) {
            near.add(&n.spot, i);
            wide.add(&n.spot, i);
        }
        let mut around = Near::new(RING.1 * side);
        for (i, n) in (0..).zip(numbers) {
            around.add(&n.spot, i);
        }
        // A shoal has none shallower right by it: a quick look before the thorough one.
        let least = Least::of(numbers, side / 2.0, |_| 0);
        let least_in_area = Least::of(numbers, side / 4.0, |n| n.area.to_bits());

        let mut now: Vec<bool> = vec![false; numbers.len()];
        let mut show = |i: u32, me: &DepthNumber, shoal: bool, near: &mut Near, wide: &mut Near| {
            near.add(&me.spot, i);
            wide.add(&me.spot, i);
            shown.push(i);
            if let (Some(room), Some(now)) = (out.get_mut(i as usize), now.get_mut(i as usize)) {
                room.zoom = zoom as f32;
                room.shore &= !shoal;
                *now = true;
            }
        };
        let close = |near: &Near, me: &DepthNumber, counts: &dyn Fn(&DepthNumber) -> bool| {
            near.around(&me.spot)
                .filter_map(at)
                .any(|o| o.spot.off2(&me.spot) < side * side && counts(o))
        };

        let mut open: Vec<u32> = waiting
            .iter()
            .copied()
            .filter(|&i| at(i).is_some_and(|n| f64::from(n.spot.from) <= zoom))
            .collect();
        let mut shoals: Vec<(u32, &DepthNumber)> = open
            .iter()
            .filter_map(|&i| Some((i, at(i)?)))
            .filter(|(_, n)| n.depth <= least.around(n, 0))
            .filter(|(_, n)| is_shoal(n, numbers, &around, side, coverage))
            .collect();
        shoals.sort_by(|(_, a), (_, b)| a.depth.total_cmp(&b.depth));
        for (i, me) in shoals {
            if !close(&near, me, &|o| o.depth <= me.depth) {
                show(i, me, true, &mut near, &mut wide);
            }
        }
        for (stretch, share) in ROUNDS {
            let reach = side * stretch;
            open.retain(|&i| {
                let Some(me) = at(i) else { return false };
                if close(&near, me, &|_| true) {
                    return false;
                }
                // Not one that would stand right over notably shallower water of its own depth area.
                let hides = || {
                    let least = least_in_area.around(me, me.area.to_bits());
                    me.depth > least * (1.0 + SHOAL_SHARE)
                };
                let again = || {
                    wide.around(&me.spot)
                        .filter_map(at)
                        .any(|o| o.spot.off2(&me.spot) < reach * reach && me.like(o, share))
                };
                if me.shore || hides() || again() {
                    return true;
                }
                show(i, me, false, &mut near, &mut wide);
                false
            });
        }
        for i in open {
            if let Some(me) = at(i)
                && !close(&near, me, &|_| true)
            {
                show(i, me, false, &mut near, &mut wide);
            }
        }
        waiting.retain(|&i| now.get(i as usize).is_some_and(|now| !now));
        zoom += STEP;
    }
    out
}

/// The ring of water around a depth that says whether it's a shoal, in spacings of numbers.
const RING: (f64, f64) = (0.5, 1.5);

/// On how many of the eight sides of a shoal there must be water (or the chart's edge): the others
/// may be land or have no depths. All eight would leave out a shoal by a headland or in a channel,
/// and the number of a deeper spot would then stand over it.
const SIDES: usize = 5;

/// Whether the water is notably deeper than `me` on every side where there is water, [`SIDES`] at
/// least: in each eighth of the ring around it, half of the depths there (a few others may belong
/// to the next shoal, or the shore).
fn is_shoal(
    me: &DepthNumber,
    numbers: &[DepthNumber],
    around: &Near,
    side: f64,
    coverage: &[Polygon],
) -> bool {
    let mut eighths: [Vec<f32>; 8] = Default::default();
    let mut closest = [f64::MAX; 8];
    for o in around
        .around(&me.spot)
        .filter_map(|i| numbers.get(i as usize))
    {
        let off = o.spot.off2(&me.spot).sqrt();
        if off <= 0.0 || off > RING.1 * side {
            continue;
        }
        let angle = (o.spot.y - me.spot.y).atan2(o.spot.x - me.spot.x);
        let k = ((angle + PI) / FRAC_PI_4) as usize % 8;
        if let (Some(depths), Some(c)) = (eighths.get_mut(k), closest.get_mut(k)) {
            *c = c.min(off);
            if off >= RING.0 * side {
                depths.push(o.depth);
            }
        }
    }
    let deeper = me.depth + (me.depth * SHOAL_SHARE).max(SHOAL_M);
    let mut known = 0;
    for depths in eighths.iter_mut().filter(|d| !d.is_empty()) {
        let middle = depths.len() / 2;
        let (_, half, _) = depths.select_nth_unstable_by(middle, f32::total_cmp);
        if *half < deeper {
            return false;
        }
        known += 1;
    }
    let mut sorted = closest;
    sorted.sort_by(f64::total_cmp);
    let usual = sorted.get(3).copied().unwrap_or(f64::MAX);
    if usual == f64::MAX {
        return false;
    }
    // Beyond the chart's edge there may be deep water as well.
    let beyond = |k: usize| {
        let angle = (k as f64 + 0.5) * FRAC_PI_4 - PI;
        let (dy, dx) = angle.sin_cos();
        let p = me.spot.moved(dx * 2.0 * usual, dy * 2.0 * usual);
        !coverage.is_empty() && !coverage::contains(coverage, p)
    };
    let sides = (0..).zip(closest);
    if me.shore {
        // In the shallows only with water close by all around, by how close the depths are here:
        // zoomed out, the ring around a depth along the shore reaches deep water on every side.
        let far = sides
            .clone()
            .filter(|&(k, c)| c > 3.0 * usual && !beyond(k));
        if far.count() > 1 {
            return false;
        }
    }
    known + sides.filter(|&(k, c)| c == f64::MAX && beyond(k)).count() >= SIDES
}

/// The least depth in each square, for each kind of depth.
struct Least {
    side: f64,
    squares: HashMap<(i64, i64, u32), f32>,
}

impl Least {
    fn of(numbers: &[DepthNumber], side: f64, kind: impl Fn(&DepthNumber) -> u32) -> Least {
        let mut least = Least {
            side: side.max(1e-12),
            squares: HashMap::new(),
        };
        for n in numbers {
            let (x, y) = least.square(&n.spot);
            let e = least.squares.entry((x, y, kind(n))).or_insert(f32::MAX);
            *e = e.min(n.depth);
        }
        least
    }

    fn square(&self, s: &Spot) -> (i64, i64) {
        (
            (s.x / self.side).floor() as i64,
            (s.y / self.side).floor() as i64,
        )
    }

    /// In a number's square and the eight around it.
    fn around(&self, n: &DepthNumber, kind: u32) -> f32 {
        let (x, y) = self.square(&n.spot);
        (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy, kind)))
            .filter_map(|q| self.squares.get(&q))
            .fold(f32::MAX, |a, b| a.min(*b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APART: f64 = 36.0;

    /// Depths on a grid of 40 by 40, about 9 pixels apart at zoom 9, off Delaware.
    fn grid(depth: impl Fn(i32, i32) -> (f64, f64)) -> Vec<DepthNumber> {
        (0..1600)
            .map(|i| (i % 40, i / 40))
            .map(|(x, y)| {
                let (depth, area) = depth(x, y);
                DepthNumber::new(at(x, y), depth, Some(area))
            })
            .collect()
    }

    fn at(x: i32, y: i32) -> Pos {
        Pos {
            lon: -75.0 + f64::from(x) * 0.0125,
            lat: 38.0 + f64::from(y) * 0.01,
        }
    }

    fn zooms(numbers: &[DepthNumber], coverage: &[Polygon]) -> Vec<f32> {
        let all = rooms(numbers, APART, 7.0..=16.0, coverage);
        all.iter().map(|r| r.zoom).collect()
    }

    fn shown(numbers: &[DepthNumber], zooms: &[f32], z: f32) -> Vec<f32> {
        let on = numbers.iter().zip(zooms).filter(|(_, room)| **room <= z);
        on.map(|(n, _)| n.depth).collect()
    }

    #[test]
    fn a_shoal_shows_though_there_are_deeper_ones_and_shallower_ones_far_away() {
        // A 6 m bank in 20 m of water, a 3 m one well away from it.
        let numbers = grid(|x, y| match (x, y) {
            (20, 20) => (6.0, 5.0),
            (6, 6) => (3.0, 2.0),
            _ => (20.0 + f64::from((x * 7 + y) % 9), 20.0),
        });
        let zooms = zooms(&numbers, &[]);
        assert_eq!((zooms[20 * 40 + 20], zooms[6 * 40 + 6]), (7.0, 7.0));
    }

    #[test]
    fn a_flat_bay_gives_its_shallowest_once_and_then_its_other_depths() {
        // Half of the bay's depths are 3.7 m, up to 6 between them; a channel of 12 to 15.
        let numbers = grid(|x, y| match x {
            18..=21 => (12.0 + f64::from(y % 4), 10.0),
            _ if (x + y) % 2 == 0 => (3.7, 3.7),
            _ => (3.7 + f64::from((x * 5 + y * 3) % 24) / 10.0, 3.7),
        });
        let on = shown(&numbers, &zooms(&numbers, &[]), 9.0);
        let same = on.iter().filter(|d| **d == 3.7).count();
        // By depth alone nearly all would be.
        assert!(same * 5 < on.len() * 3, "{same} of {} are 3.7 m", on.len());
        assert!(same > 0 && on.iter().any(|d| *d >= 12.0));
    }

    #[test]
    fn as_many_numbers_as_there_is_room_for() {
        let numbers = grid(|x, y| (5.0 + f64::from((x + y) % 2), 5.0));
        let zooms = zooms(&numbers, &[]);
        for z in [8.0, 9.0, 10.0] {
            let side = world(APART, f64::from(z));
            for (n, room) in numbers.iter().zip(&zooms) {
                let mut on = numbers.iter().zip(&zooms).filter(|(_, r)| **r <= z);
                assert!(*room <= z || on.any(|(o, _)| o.spot.off2(&n.spot) < side * side));
            }
        }
    }

    #[test]
    fn a_depth_along_the_shore_is_no_shoal() {
        // Land west of 10; the row along it is half a meter deep.
        let shallow = |x: i32| if x == 10 { (0.5, 0.0) } else { (20.0, 20.0) };
        let mut numbers = grid(|x, _| shallow(x));
        numbers.retain(|n| n.spot.x >= Spot::new(at(10, 0), 0.0).x - 1e-9);
        let all = zooms(&numbers, &[]);
        let first = |shore: bool| {
            let mine = numbers.iter().zip(&all).filter(|(n, _)| n.shore == shore);
            mine.map(|(_, z)| *z).fold(16.0, f32::min)
        };
        assert!(first(false) < first(true));
        // The same half meter with water all around it is one, though its area starts at 0.
        let numbers = grid(|x, y| shallow(if (x, y) == (20, 20) { 10 } else { 11 }));
        assert_eq!(zooms(&numbers, &[])[20 * 40 + 20], 7.0);
    }

    #[test]
    fn a_shoal_by_a_headland_is_one() {
        // Land in a wedge west of it, three of its eight sides.
        let mut numbers = grid(|x, y| match (x, y) {
            (20, 20) => (2.5, 2.0),
            _ => (8.0, 5.0),
        });
        let tip = numbers[20 * 40 + 20].spot;
        numbers.retain(|n| {
            let (east, off) = (n.spot.x - tip.x, (n.spot.y - tip.y).abs());
            east > -1e-9 || off > -2.0 * east
        });
        let shoal = numbers.iter().position(|n| n.depth < 3.0).unwrap();
        assert_eq!(zooms(&numbers, &[])[shoal], 7.0);
    }

    #[test]
    fn only_the_shallows_along_the_shore_give_way_where_two_touch() {
        // The row along the land is half a meter deep; so is a rock with water all around it.
        let numbers = grid(|x, y| match (x, y) {
            (0, _) | (20, 20) => (0.5, 0.0),
            _ => (20.0, 20.0),
        });
        let all = rooms(&numbers, APART, 7.0..=16.0, &[]);
        for (i, (n, room)) in numbers.iter().zip(&all).enumerate() {
            assert_eq!(room.shore, n.shore && i != 20 * 40 + 20, "{i}");
        }
    }

    #[test]
    fn a_shoal_at_the_charts_edge_is_one() {
        // The chart ends right west of the shoal.
        let mut numbers = grid(|x, y| match (x, y) {
            (20, 20) => (2.7, 1.8),
            _ => (6.0 + f64::from((x + y) % 3), 5.4),
        });
        numbers.retain(|n| n.spot.x >= Spot::new(at(20, 0), 0.0).x - 1e-9);
        let shoal = numbers.iter().position(|n| n.depth < 3.0).unwrap();
        let (west, east) = (at(20, 0).lon - 0.001, at(40, 0).lon);
        let ring = [
            (west, 37.9),
            (east, 37.9),
            (east, 38.5),
            (west, 38.5),
            (west, 37.9),
        ];
        let chart: Polygon = vec![ring.map(|(lon, lat)| Pos { lon, lat }).to_vec()];
        assert_eq!(zooms(&numbers, &[chart])[shoal], 7.0);
        assert!(zooms(&numbers, &[])[shoal] > 7.0, "land may be there");
    }
}
