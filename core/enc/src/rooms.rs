//! From which zoom each buoy, light and danger has room on the map among the more
//! important ones around it, for the table of what shows when (detail.rs); depth numbers have rules of their own
//! (depth_numbers.rs). Worked out when charts
//! are compiled, over all of them together, so a chart's edge makes no difference.

use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

use crate::detail::FAR_NM;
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
}

impl Spot {
    pub fn new(p: Pos, rank: f32) -> Spot {
        let s = p.lat.clamp(-85.0, 85.0).to_radians().sin();
        Spot {
            x: (p.lon + 180.0) / 360.0,
            y: 0.5 - ((1.0 + s) / (1.0 - s)).ln() / (4.0 * std::f64::consts::PI),
            rank,
            from: 0.0,
        }
    }

    /// The more important first, and the same order whatever chart comes first.
    pub fn before(&self, o: &Spot) -> std::cmp::Ordering {
        self.rank
            .total_cmp(&o.rank)
            .then(self.x.total_cmp(&o.x))
            .then(self.y.total_cmp(&o.y))
    }

    /// The position this far from it, in the world's units.
    pub fn moved(&self, dx: f64, dy: f64) -> Pos {
        let y = std::f64::consts::PI * (1.0 - 2.0 * (self.y + dy));
        Pos {
            lon: (self.x + dx) * 360.0 - 180.0,
            lat: y.sinh().atan().to_degrees(),
        }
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
    /// The most important mark's own rank ([`mark_rank`]), for a spot with several: only that one
    /// is drawn. Infinite for a light without a mark.
    pub mark: f32,
    pub lit: bool,
    /// With a light seen from [`FAR_NM`].
    pub far: bool,
    /// The side of a channel it marks, for [`facing`].
    pub side: Option<Side>,
}

/// The side of a channel a lateral mark is on (S-57 CATLAM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Port,
    Starboard,
}

crate::pack::packed!(Place {
    key,
    at,
    rank,
    mark,
    lit,
    far,
    side,
});

impl crate::pack::Pack for Side {
    fn put(&self, out: &mut Vec<u8>) {
        (*self == Side::Starboard).put(out);
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some(if bool::take(from)? {
            Side::Starboard
        } else {
            Side::Port
        })
    }
}

/// A cell's aids to navigation, one per spot, most important: far lights by their range, then as
/// the map draws them where they'd overlap (style.rs), the lit ones first.
pub fn aids(cell: &Cell, items: &[Item]) -> Vec<Place> {
    // In order, so that the same chart always gives the same places (update.rs).
    let mut places: BTreeMap<Key, (Place, f64)> = BTreeMap::new();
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
            mark: f32::INFINITY,
            lit: false,
            far: false,
            side: None,
        };
        let e = places.entry(key).or_insert((new, 0.0));
        e.0.rank = e.0.rank.min(rank);
        e.0.side = e.0.side.or(side(item));
        if !lit {
            e.0.mark = e.0.mark.min(rank);
        }
        e.0.lit |= lit;
        e.1 = e.1.max(range);
    }
    places
        .into_values()
        .map(|(mut p, range)| {
            p.far = range >= FAR_NM;
            if p.far {
                p.rank = -(range as f32);
                // Shown on its own from far out, long before the mark across the channel.
                p.side = None;
            } else if p.lit {
                p.rank -= 0.5;
            }
            p
        })
        .collect()
}

/// A preferred-channel mark counts with the side it looks like.
fn side(item: &Item) -> Option<Side> {
    item.properties.iter().find_map(|(k, v)| match v {
        Value::Int(1 | 3) if k == "catlam" => Some(Side::Port),
        Value::Int(2 | 4) if k == "catlam" => Some(Side::Starboard),
        _ => None,
    })
}

/// How important a buoy, beacon or daymark is, lower more so.
pub fn mark_rank(item: &Item) -> f32 {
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
    let mut seen = BTreeMap::new();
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
            mark: f32::INFINITY,
            lit: false,
            far: false,
            side: None,
        };
        let e = seen.entry(key).or_insert(new);
        if rank < e.rank {
            *e = new;
        }
    }
    seen.into_values().collect()
}

/// Two marks further apart than this (metres) aren't taken for a pair: a wide channel's have room of
/// their own early on, and past it the nearest mark of the other colour is mostly another channel's.
const PAIR_M: f64 = 400.0;

/// For each place, the one facing it across a channel, if any: a port-hand and a starboard-hand
/// mark, each the nearest of the other side to the other, with none of their own side nearer.
/// Charts don't say which marks belong together (S-57 has no such relation in NOAA's cells).
pub fn facing(places: &[Place]) -> Vec<Option<u32>> {
    /// The width of the world at the equator, in metres.
    const WORLD_M: f64 = 40_075_016.7;
    let spots: Vec<Spot> = places.iter().map(|p| Spot::new(p.at, p.rank)).collect();
    // A metre is more of the world's width the further from the equator.
    let reach = |p: &Place| PAIR_M / (WORLD_M * p.at.lat.to_radians().cos().max(0.1));
    let side = places
        .iter()
        .filter(|p| p.side.is_some())
        .map(reach)
        .fold(0.0, f64::max);
    let mut near = Near::new(side);
    for (i, (s, p)) in (0u32..).zip(spots.iter().zip(places)) {
        if p.side.is_some() {
            near.add(s, i);
        }
    }
    // The nearest mark of the other side, with none of its own nearer.
    let across: Vec<Option<u32>> = (0u32..)
        .zip(spots.iter().zip(places))
        .map(|(i, (s, p))| {
            p.side?;
            let (_, nearest) = near
                .around(s)
                .filter(|&j| j != i)
                .filter_map(|j| Some((spots.get(j as usize)?.off2(s), j)))
                .filter(|(off2, _)| *off2 <= reach(p).powi(2))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
            (places.get(nearest as usize)?.side != p.side).then_some(nearest)
        })
        .collect();
    (0u32..)
        .zip(&across)
        .map(|(i, j)| j.filter(|j| across.get(*j as usize) == Some(&Some(i))))
        .collect()
}

/// How finely [`rooms`] looks, in zoom levels.
pub const STEP: f64 = 0.5;

/// From which zoom each of `spots` has room, `apart` pixels (at that zoom) from every one shown by
/// then that's at least as important. Zoom by zoom from the first of `zooms`, the most important first;
/// one that's shown stays. So a place is never left without: whatever is left out has a more
/// important one close by. One without room by the last zoom gets that. Two that are `paired`
/// (each has the other's index) are placed as one, when both have room, however close to each
/// other: never one side of a channel without the other. Each finds room by its own rank, as the
/// map draws a pair over what's there.
pub fn rooms(
    spots: &[Spot],
    paired: &[Option<u32>],
    apart: impl Fn(f64) -> f64,
    zooms: std::ops::RangeInclusive<f64>,
) -> Vec<f32> {
    let last = *zooms.end();
    let mut out = vec![last as f32; spots.len()];
    let mut waiting: Vec<u32> = (0..u32::try_from(spots.len()).unwrap_or(u32::MAX)).collect();
    let at = |i: u32| spots.get(i as usize);
    waiting.sort_by(|a, b| match (at(*a), at(*b)) {
        (Some(a), Some(b)) => a.before(b),
        _ => std::cmp::Ordering::Equal,
    });
    let mut shown: Vec<u32> = Vec::new();
    let mut is_shown = vec![false; spots.len()];
    let mate = |i: u32| paired.get(i as usize).copied().flatten();
    let mut zoom = *zooms.start();
    while zoom < last && !waiting.is_empty() {
        let side = world(apart(zoom), zoom);
        let mut near = Near::new(side);
        for &i in &shown {
            if let Some(s) = at(i) {
                near.add(s, i);
            }
        }
        waiting.retain(|&i| {
            let Some(me) = at(i) else { return false };
            if is_shown.get(i as usize) == Some(&true) {
                return false;
            }
            if f64::from(me.from) > zoom {
                return true;
            }
            let both = [Some((i, me)), mate(i).and_then(|j| Some((j, at(j)?)))];
            let taken = both.iter().flatten().any(|(_, s)| {
                near.around(s)
                    .filter_map(at)
                    .any(|o| o.rank <= s.rank && o.off2(s) < side * side)
            });
            if !taken {
                for (j, s) in both.into_iter().flatten() {
                    near.add(s, j);
                    shown.push(j);
                    if let Some(z) = out.get_mut(j as usize) {
                        *z = zoom as f32;
                    }
                    if let Some(done) = is_shown.get_mut(j as usize) {
                        *done = true;
                    }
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
        let zooms = rooms(&spots, &[], |_| 48.0, 8.0..=16.0);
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

    /// A mark so many metres east of 47.67 N, 122.41 W.
    fn mark(east: f64, side: Option<Side>) -> Place {
        let lat = 47.67_f64;
        let lon = -122.41 + east / (111_320.0 * lat.to_radians().cos());
        let at = Pos { lat, lon };
        Place {
            key: position_key(at),
            at,
            rank: 2.0,
            mark: 2.0,
            lit: false,
            far: false,
            side,
        }
    }

    #[test]
    fn a_red_and_a_green_mark_across_a_channel_are_a_pair() {
        let (red, green) = (Some(Side::Starboard), Some(Side::Port));
        // Two gates 1 km apart, with a mark of no side between the second one's.
        let gates = [
            mark(0.0, red),
            mark(130.0, green),
            mark(1100.0, red),
            mark(1150.0, None),
            mark(1200.0, green),
        ];
        assert_eq!(facing(&gates), [Some(1), Some(0), Some(4), None, Some(2)]);
        // Along one side of a channel the nearest is the next of the same side: no pair.
        let staggered = [mark(0.0, green), mark(100.0, green), mark(250.0, red)];
        assert_eq!(facing(&staggered), [None, None, None]);
        // Too far across to belong together.
        assert_eq!(facing(&[mark(0.0, red), mark(450.0, green)]), [None, None]);
    }

    #[test]
    fn a_pair_shows_both_sides_from_the_same_zoom() {
        let (red, green) = (Some(Side::Starboard), Some(Side::Port));
        let mut lit = mark(0.0, red);
        lit.rank -= 0.5;
        let places = [lit, mark(130.0, green), mark(700.0, green)];
        let spots: Vec<Spot> = places.iter().map(|p| Spot::new(p.at, p.rank)).collect();
        let alone = rooms(&spots, &[], |_| 28.0, 8.0..=16.0);
        assert!(alone[1] > alone[0]);
        let paired = rooms(&spots, &facing(&places), |_| 28.0, 8.0..=16.0);
        assert_eq!(paired[..2], [8.0, 8.0]);
        // The next mark keeps its distance from both of them.
        let gap = spots[1].off2(&spots[2]).sqrt();
        assert!(gap >= world(28.0, f64::from(paired[2])));
        assert!(paired[2] > 8.0 && paired[2] < 16.0);
    }

    #[test]
    fn a_pair_waits_for_what_already_shows_beside_its_lesser_side() {
        let (red, green) = (Some(Side::Starboard), Some(Side::Port));
        // A gate, its red one lit, between a more important mark 200 m off the red one and
        // another green one 150 m past the gate's.
        let mut lit = mark(0.0, red);
        lit.rank -= 0.5;
        let mut cardinal = mark(-200.0, None);
        cardinal.rank = 1.0;
        let places = [lit, mark(130.0, green), cardinal, mark(280.0, green)];
        let spots: Vec<Spot> = places.iter().map(|p| Spot::new(p.at, p.rank)).collect();
        let paired = facing(&places);
        assert_eq!(paired, [Some(1), Some(0), None, None]);
        let zooms = rooms(&spots, &paired, |_| 28.0, 8.0..=16.0);
        assert!(zooms[3] < zooms[0], "{zooms:?}");
        let gap = spots[1].off2(&spots[3]).sqrt();
        assert!(gap >= world(28.0, f64::from(zooms[1])), "{zooms:?}");
    }
}
