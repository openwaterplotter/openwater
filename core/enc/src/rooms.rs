//! From which zoom each buoy, light, danger and depth number has room on the map among the more
//! important ones around it, for the table of what shows when (detail.rs). Worked out when charts
//! are compiled, over all of them together, so a chart's edge makes no difference.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::detail::{FAR_NM, SHORE_M};
use crate::portrayal::{Layer, position_key};
use crate::tile::{Item, Shape, Value};
use crate::{Cell, Pos};

/// A thing to find room for: where in the world (Web Mercator, 0 to 1 each way), and its rank,
/// lower more important; and the first zoom it can be shown at.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub rank: f32,
    pub from: f32,
    /// A depth number's depth (metres), when it's outside the shallows along the shore: where it's
    /// the shallowest around, it goes before all others.
    pub shoal: Option<f32>,
}

impl Spot {
    pub fn new(p: Pos, rank: f32) -> Spot {
        let s = p.lat.clamp(-85.0, 85.0).to_radians().sin();
        Spot {
            x: (p.lon + 180.0) / 360.0,
            y: 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI),
            rank,
            from: 0.0,
            shoal: None,
        }
    }

    /// A depth number. In its own depth area the shallowest first, so it says how deep the area
    /// is at least; the deepest area first, as that's where boats go; the shallows along the
    /// shore last, which the colors show already. Shallowest of all first would put a row of
    /// 0.3 along each shore and leave the channels without a number. `around`: the least its depth
    /// area says; None when it's in none.
    pub fn depth(p: Pos, depth: f64, around: Option<f64>) -> Spot {
        let around = around.unwrap_or(0.0);
        let shore = around < SHORE_M;
        let mut spot = Spot::new(
            p,
            if shore {
                1.0e6 + depth as f32
            } else {
                // Within an area by the depth, which is under 1 there.
                (-around + (depth - around).clamp(0.0, 9.0e3) / 1.0e4) as f32
            },
        );
        spot.shoal = (!shore).then_some(depth as f32);
        spot
    }

    /// How far another place is, squared, in the world's units.
    pub fn off2(&self, o: &Spot) -> f64 {
        (self.x - o.x).powi(2) + (self.y - o.y).powi(2)
    }
}

/// `px` pixels at `zoom` in the world's units (MapLibre's world is 512 px wide at zoom 0).
pub fn world(px: f64, zoom: f64) -> f64 {
    px / (512.0 * zoom.exp2())
}

/// Things by the square they're in. With a plain hash: finding squares is most of the work of
/// compiling, and their numbers come from charts already read, so no one can choose them to be slow.
pub type Squares<T> = HashMap<(i64, i64), T, BuildHasherDefault<SquareHash>>;

#[derive(Default)]
pub struct SquareHash(u64);

impl Hasher for SquareHash {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_i64(&mut self, n: i64) {
        self.write_u64(n as u64);
    }

    fn write_u64(&mut self, n: u64) {
        // Times an odd number with its bits spread (2^64 over the golden ratio).
        self.0 = (self.0.rotate_left(32) ^ n).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }

    fn finish(&self) -> u64 {
        // The high bits depend on all of the number, the low ones only on its low ones.
        self.0 ^ (self.0 >> 32)
    }
}

/// Places in squares, to find those near one.
pub struct Near {
    side: f64,
    squares: Squares<Vec<u32>>,
}

impl Near {
    pub fn new(side: f64) -> Near {
        Near {
            side: side.max(1e-12),
            squares: Squares::default(),
        }
    }

    fn square(&self, s: &Spot) -> (i64, i64) {
        (
            (s.x / self.side).floor() as i64,
            (s.y / self.side).floor() as i64,
        )
    }

    pub fn add(&mut self, s: &Spot, i: u32) {
        self.squares.entry(self.square(s)).or_default().push(i);
    }

    /// Those that may be within a side of `s`: in its square and the eight around it.
    pub fn around(&self, s: &Spot) -> impl Iterator<Item = u32> + '_ {
        let (x, y) = self.square(s);
        (-1..=1)
            .flat_map(move |dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
            .filter_map(|q| self.squares.get(&q))
            .flatten()
            .copied()
    }
}

/// A place's position, rounded to find those at one spot.
pub type Key = (i64, i64);

/// A buoy, beacon, light or danger, or several at one spot: they show together.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub key: Key,
    pub at: Pos,
    pub rank: f32,
    /// With a light seen from [`FAR_NM`].
    pub far: bool,
}

/// A cell's aids to navigation, one per spot, most important: far lights by their range, then as
/// the map draws them where they'd overlap (style.rs), the lit ones first.
pub fn aids(cell: &Cell, items: &[Item]) -> Vec<Place> {
    let mut places: HashMap<Key, (Place, bool, f64)> = HashMap::new();
    for item in items {
        let Shape::Points(points) = &item.shape else {
            continue;
        };
        let Some(&at) = points.first() else { continue };
        let (rank, lit) = match item.layer {
            Layer::Marks => (mark_rank(item), false),
            Layer::Lights => (3.0, true),
            _ => continue,
        };
        let range = cell
            .features
            .get(item.source)
            .filter(|_| lit)
            .and_then(|f| f.number("VALNMR"))
            .unwrap_or(0.0);
        let key = position_key(at);
        let new = Place {
            key,
            at,
            rank,
            far: false,
        };
        let e = places.entry(key).or_insert((new, false, 0.0));
        e.0.rank = e.0.rank.min(rank);
        e.1 |= lit;
        e.2 = e.2.max(range);
    }
    places
        .into_values()
        .map(|(mut p, lit, range)| {
            p.far = range >= FAR_NM;
            if p.far {
                p.rank = -(range as f32);
            } else if lit {
                p.rank -= 0.5;
            }
            p
        })
        .collect()
}

fn mark_rank(item: &Item) -> f32 {
    let cat = item.properties.iter().find_map(|(k, v)| match v {
        Value::Text(t) if k == "cat" => Some(t.as_str()),
        _ => None,
    });
    match cat {
        Some("cardinal" | "isolated_danger") => 1.0,
        Some("lateral" | "safe_water") => 2.0,
        Some("special") => 3.0,
        _ => 4.0,
    }
}

/// In water at least this deep (metres) a danger is one a boat doesn't expect.
const OPEN_WATER_M: f64 = 5.0;
/// A danger with this much water over it (metres) is no danger to any boat this app is for.
const NO_DANGER_M: f64 = 10.0;

/// A cell's dangers charted as points: first those near the surface, or at an unknown depth, in
/// open water, then the rest by depth, the rocks along the shore last. By the chart alone, as the
/// boat's own depth can change without new charts.
pub fn dangers(items: &[Item]) -> Vec<Place> {
    let mut seen = HashMap::new();
    for item in items.iter().filter(|i| i.layer == Layer::Dangers) {
        let Shape::Points(points) = &item.shape else {
            continue;
        };
        let Some(&at) = points.first() else { continue };
        let number = |key: &str| {
            item.properties.iter().find_map(|(k, v)| match v {
                Value::Number(n) if k == key => Some(*n),
                _ => None,
            })
        };
        let (depth, around) = (number("depth"), number("area"));
        let deep = (depth.unwrap_or(0.0).clamp(0.0, 1000.0) / 1000.0) as f32;
        let open = around.is_some_and(|a| a >= OPEN_WATER_M);
        let rank = match crate::detail::kind_of(item) {
            Some(crate::detail::Kind::ShoreRocks) => 3.0,
            _ if open && depth.is_none_or(|d| d < NO_DANGER_M) => deep,
            _ if depth.is_none_or(|d| d < NO_DANGER_M) => 1.0 + deep,
            _ => 2.0 + deep,
        };
        let key = position_key(at);
        let new = Place {
            key,
            at,
            rank,
            far: false,
        };
        let e = seen.entry(key).or_insert(new);
        if rank < e.rank {
            *e = new;
        }
    }
    seen.into_values().collect()
}

/// How finely [`rooms`] looks, in zoom levels.
const STEP: f64 = 0.5;

/// Which of `spots` are depths shallower than all others within about `side`: the shallowest of
/// its square and the eight around it.
fn shoals(spots: &[Spot], side: f64) -> Vec<bool> {
    if spots.iter().all(|s| s.shoal.is_none()) {
        return Vec::new();
    }
    let square = |s: &Spot| ((s.x / side).floor() as i64, (s.y / side).floor() as i64);
    let mut least: HashMap<(i64, i64), f32> = HashMap::new();
    for s in spots {
        if let Some(d) = s.shoal {
            let e = least.entry(square(s)).or_insert(f32::MAX);
            *e = e.min(d);
        }
    }
    spots
        .iter()
        .map(|s| {
            let (x, y) = square(s);
            s.shoal.is_some_and(|d| {
                (-1..=1).all(|dx| {
                    (-1..=1).all(|dy| least.get(&(x + dx, y + dy)).is_none_or(|l| *l >= d))
                })
            })
        })
        .collect()
}

/// From which zoom each of `spots` has room, `apart` pixels from every one shown by then
/// that's at least as important; for depth numbers from any, but for a shoal, which only another as
/// shallow keeps waiting. Zoom by zoom from the first of `zooms`, the most important first; one that's
/// shown stays. So a place is never left without: whatever is left out has a more important one
/// close by. One without room by the last zoom gets that.
pub fn rooms(spots: &[Spot], apart: f64, zooms: std::ops::RangeInclusive<f64>) -> Vec<f32> {
    let last = *zooms.end();
    let mut out = vec![last as f32; spots.len()];
    let mut waiting: Vec<u32> = (0..u32::try_from(spots.len()).unwrap_or(u32::MAX)).collect();
    let at = |i: u32| spots.get(i as usize);
    waiting.sort_by(|a, b| match (at(*a), at(*b)) {
        (Some(a), Some(b)) => a
            .rank
            .total_cmp(&b.rank)
            // The same order whatever chart comes first.
            .then(a.x.total_cmp(&b.x))
            .then(a.y.total_cmp(&b.y)),
        _ => std::cmp::Ordering::Equal,
    });
    let depths = spots.iter().any(|s| s.shoal.is_some());
    let mut shown: Vec<u32> = Vec::new();
    let mut zoom = *zooms.start();
    while zoom < last && !waiting.is_empty() {
        let side = world(apart, zoom);
        let mut near = Near::new(side);
        for &i in &shown {
            if let Some(s) = at(i) {
                near.add(s, i);
            }
        }
        // The shoals: shallower than all around them, two spacings each way at least.
        let shoals = shoals(spots, 2.0 * side);
        let shoal = |i: u32| shoals.get(i as usize).copied().unwrap_or(false);
        let mut order: Vec<u32> = waiting.iter().copied().filter(|i| shoal(*i)).collect();
        order.extend(waiting.iter().copied().filter(|i| !shoal(*i)));
        waiting = order;
        waiting.retain(|&i| {
            let Some(me) = at(i) else { return false };
            if f64::from(me.from) > zoom {
                return true;
            }
            let others = || {
                near.around(me)
                    .filter_map(at)
                    .filter(|o| o.off2(me) < side * side)
            };
            let taken = if shoal(i) {
                // Nothing deeper keeps a shoal off the map.
                others().any(|o| o.shoal.is_some_and(|d| me.shoal.is_some_and(|m| d <= m)))
            } else if depths {
                others().next().is_some()
            } else {
                others().any(|o| o.rank <= me.rank)
            };
            if !taken {
                near.add(me, i);
                shown.push(i);
                if let Some(z) = out.get_mut(i as usize) {
                    *z = zoom as f32;
                }
            }
            taken
        });
        zoom += STEP;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(x: f64, rank: f32) -> Spot {
        Spot {
            x,
            y: 0.5,
            rank,
            from: 0.0,
            shoal: None,
        }
    }

    #[test]
    fn what_is_left_out_has_a_more_important_one_close_by() {
        // A line of depths, one shoal among them.
        let spots: Vec<Spot> = (0..200)
            .map(|i| {
                spot(
                    0.3 + f64::from(i) * 1e-5,
                    if i == 90 { 1.0 } else { 20.0 + (i % 7) as f32 },
                )
            })
            .collect();
        let zooms = rooms(&spots, 48.0, 8.0..=16.0);
        assert_eq!(zooms[90], 8.0);
        for z in [8.0, 10.5, 13.0] {
            let side = world(48.0, z);
            for (i, s) in spots.iter().enumerate() {
                if f64::from(zooms[i]) > z {
                    assert!(spots.iter().zip(&zooms).any(|(o, &oz)| f64::from(oz) <= z
                        && o.rank <= s.rank
                        && o.off2(s) < side * side));
                }
            }
        }
        // More of them the closer in.
        let count = |z: f32| zooms.iter().filter(|r| **r <= z).count();
        assert!(count(8.0) < count(11.0) && count(11.0) < count(14.0));
    }

    #[test]
    fn a_shoal_shows_though_deeper_water_had_room_first() {
        let at = |i: u32| Pos {
            lon: -75.0 + f64::from(i) * 1e-4,
            lat: 39.0,
        };
        // A 3 m bank in 20 m of water, whose own area is found last by the depth of the areas.
        let spots: Vec<Spot> = (0..300)
            .map(|i| match i {
                140 => Spot::depth(at(i), 3.0, Some(2.0)),
                _ => Spot::depth(at(i), 20.0 + f64::from(i % 9), Some(20.0)),
            })
            .collect();
        assert_eq!(rooms(&spots, 36.0, 8.0..=16.0)[140], 8.0);
    }
}
