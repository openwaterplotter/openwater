//! A chart drawn simply, for zooms further out than it's made for (FR-CHT-002): its land and water
//! simplified, its shore, and as lines the water too narrow to see as an area, so whatever a
//! detailed chart has as water is never dropped, however far out. A coarser chart takes it from
//! here where it has land, or no more than one depth for all of a river, until the detailed one
//! starts; and a chart that starts before its own zooms, as nothing coarser is there, is drawn so
//! itself. Both ways it looks the same, so no chart's edge shows.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::Pos;
use crate::coverage::{Polygon, along_edge};
use crate::portrayal::{Layer, position_key};
use crate::rooms::{self, Near, Spot, Squares};
use crate::tile::{self, Item, Shape, Value};

/// The first zoom with lines for narrow water.
pub const FROM: u8 = 3;
/// The last: from there on any water a chart has is wide enough by itself.
pub const TO: u8 = 14;
/// Water narrower than this many pixels is also a line.
const NARROW: f64 = 2.0;
/// The shore is judged at points this many pixels apart.
const STEP: f64 = 1.0;
/// Two lines this near each other are the same water, judged from its other bank.
const SAME: f64 = 0.8;

/// A shore shorter than this many pixels isn't drawn: a dot of an island.
const SHORT: f64 = 3.0;
/// See [`is_vague`]; metres.
const VAGUE_M: f64 = 9.0;
/// Areas are simplified by this many pixels.
const SIMPLIFY: f64 = 1.0;
/// An area or an island smaller than this many pixels is left out: the tiles for the first zooms
/// would be mostly those. Water keeps its line ([`Shore::lines`]).
const SPECK: f64 = 0.5;
/// How many times points are put back where edges cross ([`Shore::simplified`]).
const UNCROSS: usize = 12;

type P = (f64, f64);
type Edge = (rooms::Key, rooms::Key);
type Rings = Vec<Vec<Pos>>;
type Properties = [(String, Value)];

/// A water or land area, simplified for a zoom.
pub struct Area {
    pub land: bool,
    pub rings: Rings,
    pub properties: Vec<(String, Value)>,
}

/// A line at a zoom: water too narrow for its own area, along its middle, or a bank.
#[derive(Clone)]
pub struct Line {
    pub line: Vec<Pos>,
    pub properties: Vec<(String, Value)>,
}

/// A cell's land and water at one zoom.
#[derive(Default)]
pub struct Drawn {
    pub areas: Vec<Area>,
    pub streams: Vec<Line>,
    pub banks: Vec<Line>,
}

/// A cell's land and water at the zooms before it starts, for the coarser charts over it. Packed,
/// as every chart's is in memory while a set is compiled: positions as whole tile units at their
/// zoom, each from the last one.
#[derive(Default)]
pub struct Water {
    /// The areas' and lines' properties, each once.
    properties: Vec<Vec<(String, Value)>>,
    /// Per zoom from [`FROM`].
    zooms: Vec<Vec<u8>>,
}

crate::pack::packed!(Water { properties, zooms });

impl Water {
    /// `below`: the zoom from which the cell shows its own.
    pub fn of(items: &[Item], coverage: &[Polygon], below: u8) -> Water {
        let shore = Shore::of(items, coverage);
        let mut water = Water::default();
        for z in FROM..below {
            let (streams, banks) = shore.lines(z);
            water.add(&Drawn {
                areas: shore.areas(z),
                streams,
                banks,
            });
        }
        water
    }

    /// The same, each zoom's changed by `change`.
    pub fn changed(&self, change: impl Fn(u8, Drawn) -> Drawn) -> Water {
        let mut water = Water::default();
        for (z, _) in (FROM..).zip(&self.zooms) {
            water.add(&change(z, self.at(z)));
        }
        water
    }

    /// The next zoom's.
    fn add(&mut self, drawn: &Drawn) {
        let units = f64::from(tile::EXTENT) * f64::from(FROM + self.zooms.len() as u8).exp2();
        let mut out = Vec::new();
        let line = |out: &mut Vec<u8>, points: &[Pos]| {
            put(out, points.len() as i64);
            let mut last = (0, 0);
            for &p in points {
                let (x, y) = to_world(p);
                let at = ((x * units).round() as i64, (y * units).round() as i64);
                put(out, at.0 - last.0);
                put(out, at.1 - last.1);
                last = at;
            }
        };
        put(&mut out, drawn.areas.len() as i64);
        for a in &drawn.areas {
            put(&mut out, i64::from(a.land));
            put(&mut out, self.number_of(&a.properties));
            put(&mut out, a.rings.len() as i64);
            for r in &a.rings {
                line(&mut out, r);
            }
        }
        for lines in [&drawn.streams, &drawn.banks] {
            put(&mut out, lines.len() as i64);
            for l in lines {
                put(&mut out, self.number_of(&l.properties));
                line(&mut out, &l.line);
            }
        }
        out.shrink_to_fit();
        self.zooms.push(out);
    }

    fn number_of(&mut self, properties: &[(String, Value)]) -> i64 {
        let known = self.properties.iter().position(|p| p == properties);
        known.unwrap_or_else(|| {
            self.properties.push(properties.to_vec());
            self.properties.len() - 1
        }) as i64
    }

    /// At zoom `z`: nothing where the cell shows its own.
    pub fn at(&self, z: u8) -> Drawn {
        let units = f64::from(tile::EXTENT) * f64::from(z).exp2();
        let mut packed = z
            .checked_sub(FROM)
            .and_then(|n| self.zooms.get(usize::from(n)))
            .map_or(&[][..], Vec::as_slice)
            .iter();
        let packed = &mut packed;
        let line = |packed: &mut std::slice::Iter<u8>| -> Vec<Pos> {
            let mut at = (0, 0);
            (0..take(packed))
                .map(|_| {
                    at.0 += take(packed);
                    at.1 += take(packed);
                    from_world((at.0 as f64 / units, at.1 as f64 / units))
                })
                .collect()
        };
        let properties = |n: i64| {
            let of = usize::try_from(n).ok().and_then(|n| self.properties.get(n));
            of.cloned().unwrap_or_default()
        };
        let areas = (0..take(packed))
            .map(|_| Area {
                land: take(packed) == 1,
                properties: properties(take(packed)),
                rings: (0..take(packed)).map(|_| line(packed)).collect(),
            })
            .collect();
        let mut lines = || -> Vec<Line> {
            (0..take(packed))
                .map(|_| Line {
                    properties: properties(take(packed)),
                    line: line(packed),
                })
                .collect()
        };
        Drawn {
            areas,
            streams: lines(),
            banks: lines(),
        }
    }
}

/// A number in as few bytes as it needs, seven bits in each, small ones of either sign in one.
fn put(out: &mut Vec<u8>, n: i64) {
    let mut n = ((n << 1) ^ (n >> 63)) as u64;
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

/// The next number [`put`] there; 0 at the end.
fn take(packed: &mut std::slice::Iter<u8>) -> i64 {
    let mut n = 0u64;
    for (i, b) in (0..10).zip(packed) {
        n |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            break;
        }
    }
    (n >> 1) as i64 ^ -((n & 1) as i64)
}

/// The land and the water areas among a cell's items, and which are land.
fn skin(items: &[Item]) -> impl Iterator<Item = (&Rings, &Properties, bool)> {
    items.iter().filter_map(|i| match (&i.layer, &i.shape) {
        (Layer::DepthAreas, Shape::Area(rings)) => Some((rings, i.properties.as_slice(), false)),
        (Layer::Land, Shape::Area(rings)) => Some((rings, i.properties.as_slice(), true)),
        _ => None,
    })
}

/// Whether a depth area says next to nothing: all depths from 0 to [`VAGUE_M`] or more. A coarse
/// chart has one for a whole river, or all along a coast.
pub fn is_vague(properties: &[(String, Value)]) -> bool {
    let number = |key: &str| {
        properties.iter().find_map(|(k, v)| match v {
            Value::Number(d) if k == key => Some(*d),
            _ => None,
        })
    };
    number("drval1").is_some_and(|d| d <= 0.0) && number("drval2").is_some_and(|d| d >= VAGUE_M)
}

/// The water areas among a cell's items.
fn areas(items: &[Item]) -> impl Iterator<Item = (&Rings, &Properties)> {
    items.iter().filter_map(|i| match (&i.layer, &i.shape) {
        (Layer::DepthAreas, Shape::Area(rings)) => Some((rings, i.properties.as_slice())),
        _ => None,
    })
}

fn to_world(p: Pos) -> P {
    let s = Spot::new(p, 0.0);
    (s.x, s.y)
}

fn from_world((x, y): P) -> Pos {
    Pos {
        lon: x * 360.0 - 180.0,
        lat: (std::f64::consts::PI * (1.0 - 2.0 * y))
            .sinh()
            .atan()
            .to_degrees(),
    }
}

fn spot((x, y): P) -> Spot {
    Spot {
        x,
        y,
        ..Spot::new(Pos { lon: 0.0, lat: 0.0 }, 0.0)
    }
}

fn edge(a: Pos, b: Pos) -> Edge {
    let (a, b) = (position_key(a), position_key(b));
    if a <= b { (a, b) } else { (b, a) }
}

/// Part of a ring with one neighbour all along: the next water area, or none. Two areas side by
/// side have the same one, simplified once, so no gap opens between them.
struct Part {
    points: Vec<P>,
}

/// A part in a ring, and whether it runs the other way there.
type PartOf = (usize, bool);

/// One stretch of an area's shore, the water on its left (as the world's axes go).
struct Run {
    points: Vec<P>,
    area: usize,
    /// Those of one shore, in order along it, have the same number.
    shore: usize,
}

struct AreaOf {
    land: bool,
    /// Its rings, outer first, each in parts.
    rings: Vec<Vec<PartOf>>,
    properties: Vec<(String, Value)>,
    /// The whole water it's part of is about this large (the world's units).
    size: f64,
}

/// Where a cell's water meets something else: the edges of its water areas that aren't between
/// two of them (S-57 areas side by side share their edges point for point), nor the chart's own
/// limit.
pub struct Shore {
    runs: Vec<Run>,
    areas: Vec<AreaOf>,
    parts: Vec<Part>,
}

impl Shore {
    /// `coverage`: the chart's own, whose edges are its limit. Often not a plain box: along a
    /// border it has as many corners as the border.
    pub fn of(items: &[Item], coverage: &[Polygon]) -> Shore {
        // The one or two areas with each edge.
        let mut sides: HashMap<Edge, (usize, Option<usize>)> = HashMap::new();
        for (n, (rings, _, _)) in skin(items).enumerate() {
            for w in rings.iter().flat_map(|r| r.windows(2)) {
                if let [a, b] = w {
                    sides
                        .entry(edge(*a, *b))
                        .and_modify(|s| s.1 = Some(n))
                        .or_insert((n, None));
                }
            }
        }
        let beside = |n: usize, a: Pos, b: Pos| match sides.get(&edge(a, b)) {
            Some((one, Some(other))) => Some(if *one == n { *other } else { *one }),
            _ => None,
        };
        let land: Vec<bool> = skin(items).map(|(_, _, land)| land).collect();
        let is_land = |n: usize| land.get(n) == Some(&true);
        let on_limit = |a: Pos, b: Pos| along_edge(coverage, a, b);
        let mut shore = Shore {
            runs: Vec::new(),
            areas: Vec::new(),
            parts: Vec::new(),
        };
        let mut known: HashMap<[rooms::Key; 3], usize> = HashMap::new();
        for (n, (rings, properties, land)) in skin(items).enumerate() {
            let mut in_rings = Vec::with_capacity(rings.len());
            for (i, ring) in rings.iter().enumerate() {
                let world: Vec<P> = ring.iter().map(|&p| to_world(p)).collect();
                let twice_area: f64 = world
                    .windows(2)
                    .map(|w| match w {
                        [a, b] => a.0 * b.1 - b.0 * a.1,
                        _ => 0.0,
                    })
                    .sum();
                let water_on_left = (twice_area > 0.0) == (i == 0);
                let mut add = |mut points: Vec<P>| {
                    if points.len() >= 2 {
                        if !water_on_left {
                            points.reverse();
                        }
                        shore.runs.push(Run {
                            points,
                            area: n,
                            shore: 0,
                        });
                    }
                };
                let mut run: Vec<P> = Vec::new();
                for (w, p) in ring.windows(2).zip(world.windows(2)) {
                    let ([a, b], [pa, pb]) = (w, p) else { continue };
                    if land || beside(n, *a, *b).is_some_and(|o| !is_land(o)) || on_limit(*a, *b) {
                        add(std::mem::take(&mut run));
                    } else {
                        if run.is_empty() {
                            run.push(*pa);
                        }
                        run.push(*pb);
                    }
                }
                add(run);
                let parts = in_parts(ring, |a, b| {
                    // The chart's limit apart from the shore: the next chart's water starts at its corners.
                    beside(n, a, b).or_else(|| on_limit(a, b).then_some(usize::MAX))
                });
                in_rings.push(
                    parts
                        .into_iter()
                        .filter_map(|(points, turned)| {
                            let ([a, b, ..], Some(c)) = (points.as_slice(), points.last()) else {
                                return None;
                            };
                            let key = [position_key(*a), position_key(*b), position_key(*c)];
                            let id = *known.entry(key).or_insert_with(|| {
                                shore.parts.push(Part {
                                    points: points.iter().map(|&p| to_world(p)).collect(),
                                });
                                shore.parts.len() - 1
                            });
                            Some((id, turned))
                        })
                        .collect(),
                );
            }
            shore.areas.push(AreaOf {
                land,
                rings: in_rings,
                properties: properties.to_vec(),
                size: 0.0,
            });
        }
        shore.settle_sizes(
            sides
                .values()
                .filter_map(|(a, b)| Some((*a, (*b)?)))
                .filter(|(a, b)| !is_land(*a) && !is_land(*b)),
        );
        shore.join_runs();
        shore
    }

    /// How large the water each area is part of is: all those that touch, together.
    fn settle_sizes(&mut self, touching: impl Iterator<Item = (usize, usize)>) {
        fn first(of: &mut [usize], mut n: usize) -> usize {
            while let Some(&up) = of.get(n).filter(|up| **up != n) {
                let top = of.get(up).copied().unwrap_or(up);
                if let Some(o) = of.get_mut(n) {
                    *o = top;
                }
                n = up;
            }
            n
        }
        let mut group: Vec<usize> = (0..self.areas.len()).collect();
        for (a, b) in touching {
            let (a, b) = (first(&mut group, a), first(&mut group, b));
            if let Some(g) = group.get_mut(a.max(b)) {
                *g = a.min(b);
            }
        }
        let mut boxes: HashMap<usize, (P, P)> = HashMap::new();
        for (n, a) in self.areas.iter().enumerate() {
            let e = boxes
                .entry(first(&mut group, n))
                .or_insert(((1.0, 1.0), (0.0, 0.0)));
            let outer = a.rings.first().into_iter().flatten();
            for p in outer
                .filter_map(|(id, _)| self.parts.get(*id))
                .flat_map(|p| &p.points)
            {
                e.0 = (e.0.0.min(p.0), e.0.1.min(p.1));
                e.1 = (e.1.0.max(p.0), e.1.1.max(p.1));
            }
        }
        for (n, a) in self.areas.iter_mut().enumerate() {
            if let Some((lo, hi)) = boxes.get(&first(&mut group, n)) {
                a.size = (hi.0 - lo.0).max(hi.1 - lo.1);
            }
        }
    }

    /// Put the runs in order along each shore: where one area's ends, the next one's starts.
    fn join_runs(&mut self) {
        let key = |p: &P| (p.0.to_bits(), p.1.to_bits());
        let mut starts: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
        let mut ends = HashSet::new();
        for (i, r) in self.runs.iter().enumerate() {
            if let (Some(a), Some(b)) = (r.points.first(), r.points.last()) {
                starts.entry(key(a)).or_default().push(i);
                ends.insert(key(b));
            }
        }
        let mut runs: Vec<Option<Run>> = std::mem::take(&mut self.runs)
            .into_iter()
            .map(Some)
            .collect();
        // From where nothing leads to first; what's left then goes round.
        let (open, round): (Vec<usize>, Vec<usize>) = (0..runs.len()).partition(|&i| {
            runs.get(i)
                .and_then(|r| r.as_ref()?.points.first())
                .is_some_and(|p| !ends.contains(&key(p)))
        });
        for (shore, first) in open.into_iter().chain(round).enumerate() {
            let mut next = Some(first);
            while let Some(mut run) = next.and_then(|i| runs.get_mut(i)?.take()) {
                next = run.points.last().and_then(|p| {
                    starts
                        .get(&key(p))?
                        .iter()
                        .copied()
                        .find(|&i| runs.get(i).is_some_and(Option::is_some))
                });
                run.shore = shore;
                self.runs.push(run);
            }
        }
    }

    /// The land and water simplified for zoom `z`, side by side as they were.
    pub fn areas(&self, z: u8) -> Vec<Area> {
        let parts = self.simplified(z);
        let speck = rooms::world(SPECK, f64::from(z));
        let is_speck = |ring: &[P]| {
            let (lo, hi) = ring
                .iter()
                .fold(((1.0f64, 1.0f64), (0.0f64, 0.0f64)), |(l, h), p| {
                    ((l.0.min(p.0), l.1.min(p.1)), (h.0.max(p.0), h.1.max(p.1)))
                });
            (hi.0 - lo.0).max(hi.1 - lo.1) < speck
        };
        self.areas
            .iter()
            .filter_map(|a| {
                let mut rings = Vec::new();
                for (i, of) in a.rings.iter().enumerate() {
                    let mut ring: Vec<P> = Vec::new();
                    for (id, turned) in of {
                        let mut line = parts.get(*id).cloned().unwrap_or_default();
                        if *turned {
                            line.reverse();
                        }
                        let skip = usize::from(!ring.is_empty());
                        ring.extend(line.into_iter().skip(skip));
                    }
                    if ring.len() >= 4 && !is_speck(&ring) {
                        rings.push(ring.into_iter().map(from_world).collect());
                    } else if i == 0 {
                        return None;
                    }
                }
                Some(Area {
                    land: a.land,
                    rings,
                    properties: a.properties.clone(),
                })
            })
            .collect()
    }

    /// Each part simplified for zoom `z`, with points put back where two would cross: the banks of
    /// a creek narrower than the tolerance do, and MapLibre fills an area whose edges cross with
    /// triangles that aren't in it.
    fn simplified(&self, z: u8) -> Vec<Vec<P>> {
        let tolerance = rooms::world(SIMPLIFY, f64::from(z));
        // Which of its points each part keeps.
        let mut kept: Vec<Vec<usize>> = self
            .parts
            .iter()
            .map(|p| {
                let line = if p.points.first() == p.points.last() {
                    tile::simplify_ring(&p.points, tolerance)
                } else {
                    tile::simplify(&p.points, tolerance)
                };
                let mut line = line.into_iter().peekable();
                (0..)
                    .zip(&p.points)
                    .filter_map(|(i, p)| line.next_if_eq(p).map(|_| i))
                    .collect()
            })
            .collect();
        let size = f64::from(tile::EXTENT) * f64::from(z).exp2();
        let rounded = |p: P| ((p.0 * size).round() as i64, (p.1 * size).round() as i64);
        // The pieces changed in the last round, by their part and first point; None: the first round.
        let mut changed: Option<HashSet<(usize, usize)>> = None;
        for _ in 0..UNCROSS {
            // Every piece between two kept points, as its tile will have it.
            let mut pieces: Vec<Piece> = Vec::new();
            for (id, (part, kept)) in self.parts.iter().zip(&kept).enumerate() {
                for (n, w) in kept.windows(2).enumerate() {
                    let &[from, to] = w else { continue };
                    if let (Some(&a), Some(&b)) = (part.points.get(from), part.points.get(to)) {
                        pieces.push(Piece {
                            a: rounded(a),
                            b: rounded(b),
                            part: id,
                            n,
                            new: match &changed {
                                Some(c) => c.contains(&(id, from)),
                                None => to > from + 1,
                            },
                        });
                    }
                }
            }
            let mut wanted: HashSet<(usize, usize)> = HashSet::new();
            for (i, j) in crossing(&pieces) {
                for p in [pieces.get(i), pieces.get(j)].into_iter().flatten() {
                    wanted.insert((p.part, p.n));
                }
            }
            let mut now = HashSet::new();
            let mut wanted: Vec<_> = wanted.into_iter().collect();
            // From the last, so the places of the others stay.
            wanted.sort_unstable_by(|a, b| b.cmp(a));
            for (id, n) in wanted {
                let (Some(part), Some(kept)) = (self.parts.get(id), kept.get_mut(id)) else {
                    continue;
                };
                let (Some(&from), Some(&to)) = (kept.get(n), kept.get(n + 1)) else {
                    continue;
                };
                let (Some(&a), Some(&b)) = (part.points.get(from), part.points.get(to)) else {
                    continue;
                };
                let farthest = (from + 1..to)
                    .filter_map(|i| Some((i, tile::segment_distance(*part.points.get(i)?, a, b))))
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, _)) = farthest {
                    kept.insert(n + 1, i);
                    now.extend([(id, from), (id, i)]);
                }
            }
            if now.is_empty() {
                break;
            }
            changed = Some(now);
        }
        self.parts
            .iter()
            .zip(kept)
            .map(|(p, kept)| {
                kept.into_iter()
                    .filter_map(|i| p.points.get(i).copied())
                    .collect()
            })
            .collect()
    }

    /// Whether a place is within `px` pixels of the shore at zoom `z`; `vague`: also of water
    /// that [`is_vague`].
    pub fn near(&self, z: u8, px: f64, vague: bool) -> impl Fn(Pos) -> bool + use<> {
        let reach = rooms::world(px, f64::from(z));
        let points: Vec<P> = self
            .runs
            .iter()
            .filter(|r| {
                let area = self.areas.get(r.area);
                vague || area.is_some_and(|a| !is_vague(&a.properties))
            })
            .flat_map(|r| in_steps(&r.points, reach / 2.0))
            .collect();
        let mut near = Near::new(reach);
        for (i, p) in (0..).zip(&points) {
            near.add(&spot(*p), i);
        }
        move |p| {
            let s = spot(to_world(p));
            near.around(&s)
                .filter_map(|i| points.get(i as usize))
                .any(|q| (q.0 - s.x).hypot(q.1 - s.y) < reach)
        }
    }

    /// At zoom `z`: the water narrower than [`NARROW`] pixels, as lines along its middle, and
    /// its whole shore.
    pub fn lines(&self, z: u8) -> (Vec<Line>, Vec<Line>) {
        struct At {
            p: P,
            /// Along the shore, a unit long.
            along: P,
            area: usize,
            shore: usize,
        }
        let px = rooms::world(1.0, f64::from(z));
        let mut shore: Vec<At> = Vec::new();
        for r in &self.runs {
            for w in in_steps(&r.points, STEP * px).windows(2) {
                let [a, b] = w else { continue };
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let length = dx.hypot(dy);
                if length > 0.0 {
                    shore.push(At {
                        p: ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                        along: (dx / length, dy / length),
                        area: r.area,
                        shore: r.shore,
                    });
                }
            }
        }
        let mut near = Near::new(NARROW * px);
        for (i, a) in (0..).zip(&shore) {
            near.add(&spot(a.p), i);
        }
        // The nearest point of the shore across the water, within [`NARROW`] pixels.
        let across = |a: &At| -> Option<P> {
            near.around(&spot(a.p))
                .filter_map(|j| shore.get(j as usize))
                .filter_map(|b| {
                    let v = (b.p.0 - a.p.0, b.p.1 - a.p.1);
                    let far = v.0.hypot(v.1);
                    let over = v.1 * a.along.0 - v.0 * a.along.1;
                    let facing = a.along.0 * b.along.0 + a.along.1 * b.along.1 < -0.3;
                    (facing && far <= NARROW * px && over >= 0.5 * far).then_some((far, b.p))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, b)| b)
        };
        let of = |area: usize| self.areas.get(area);
        let mut done = Near::new(SAME * px);
        let mut points: Vec<(P, usize)> = Vec::new();
        let (mut streams, mut banks) = (Vec::new(), Vec::new());
        // The line being made along the middle, with the area each point is from.
        let mut line: Vec<(P, usize)> = Vec::new();
        let mut end = |line: &mut Vec<(P, usize)>| {
            let line = std::mem::take(line);
            let Some(&(p, area)) = line.first() else {
                return;
            };
            // A speck in the corner of wide water isn't narrow water.
            if line.len() < 4 && of(area).is_none_or(|a| a.size > 4.0 * px) {
                return;
            }
            let mut add = |points: Vec<P>, area: usize| {
                streams.push(Line {
                    line: points.into_iter().map(from_world).collect(),
                    properties: of(area).map(|a| a.properties.clone()).unwrap_or_default(),
                });
            };
            if line.len() == 1 {
                add(dot(p, px), area);
                return;
            }
            // A piece for each area, each up to the next one's first point; none shorter than a
            // few points, as more colors than that can't be told apart.
            let mut piece = (vec![p], area);
            for &(p, area) in line.iter().skip(1) {
                piece.0.push(p);
                if area != piece.1 && piece.0.len() > 4 {
                    add(std::mem::replace(&mut piece.0, vec![p]), piece.1);
                    piece.1 = area;
                }
            }
            if piece.0.len() > 1 {
                add(piece.0, piece.1);
            }
        };
        let mut bank: Vec<P> = Vec::new();
        let mut end_bank = |bank: &mut Vec<P>| {
            let bank = std::mem::take(bank);
            if bank.len() as f64 * STEP >= SHORT {
                banks.push(Line {
                    line: bank.into_iter().map(from_world).collect(),
                    properties: Vec::new(),
                });
            }
        };
        let mut on = 0;
        for (i, a) in shore.iter().enumerate() {
            if a.shore != on {
                end(&mut line);
                end_bank(&mut bank);
                on = a.shore;
            }
            bank.push(a.p);
            let Some(b) = across(a) else {
                end(&mut line);
                continue;
            };
            let m = ((a.p.0 + b.0) / 2.0, (a.p.1 + b.1) / 2.0);
            // Drawn already, from the other bank: up to it, so lines meet.
            let same = done
                .around(&spot(m))
                .filter_map(|j| points.get(j as usize))
                .find(|(p, at)| {
                    (p.0 - m.0).hypot(p.1 - m.1) < SAME * px && i.saturating_sub(*at) > 4
                });
            if let Some((p, _)) = same {
                if !line.is_empty() {
                    line.push((*p, a.area));
                    end(&mut line);
                }
                continue;
            }
            if line
                .last()
                .is_some_and(|(l, _)| (l.0 - m.0).hypot(l.1 - m.1) > 3.0 * NARROW * px)
            {
                end(&mut line);
            }
            done.add(&spot(m), points.len() as u32);
            points.push((m, i));
            line.push((m, a.area));
        }
        end(&mut line);
        end_bank(&mut bank);
        // Water smaller than a pixel both ways has no two banks to find: a dot.
        let mut small = BTreeMap::new();
        for r in &self.runs {
            let Some(area) = of(r.area).filter(|a| a.size < px) else {
                continue;
            };
            let Some(&p) = r.points.first() else { continue };
            if done.around(&spot(p)).next().is_none() {
                let square = ((p.0 / px).floor() as i64, (p.1 / px).floor() as i64);
                small.entry(square).or_insert((p, area));
            }
        }
        streams.extend(small.into_values().map(|(p, area)| Line {
            line: dot(p, px).into_iter().map(from_world).collect(),
            properties: area.properties.clone(),
        }));
        (streams, banks)
    }
}

/// From which zoom each of a cell's lines (its depth contours) has room: when most of it is at
/// least `apart` pixels from the others and from the shore, and it's a few times that long. In
/// a narrow river they'd cover the water.
pub fn line_rooms(lines: &[&Vec<Vec<Pos>>], shore: &Shore, apart: f64) -> Vec<f32> {
    const FROM: u8 = 7;
    const LAST: u8 = 15;
    let world: Vec<Vec<Vec<P>>> = lines
        .iter()
        .map(|l| {
            l.iter()
                .map(|l| l.iter().map(|&p| to_world(p)).collect())
                .collect()
        })
        .collect();
    let mut rooms = vec![f32::from(LAST); lines.len()];
    for z in FROM..LAST {
        if rooms.iter().all(|r| *r < f32::from(LAST)) {
            break;
        }
        let reach = rooms::world(apart, f64::from(z));
        let steps = |l: &Vec<P>| in_steps(l, reach / 2.0);
        // Each point with its line's number; the shore's none.
        let mut points: Vec<(P, usize)> = shore
            .runs
            .iter()
            .flat_map(|r| steps(&r.points))
            .map(|p| (p, usize::MAX))
            .collect();
        for (i, l) in world.iter().enumerate() {
            points.extend(l.iter().flat_map(steps).map(|p| (p, i)));
        }
        let mut near = Near::new(reach);
        for (i, (p, _)) in (0..).zip(&points) {
            near.add(&spot(*p), i);
        }
        let mut count = vec![(0usize, 0usize); lines.len()];
        for (p, line) in &points {
            let waiting = rooms.get(*line).is_some_and(|r| *r == f32::from(LAST));
            let Some(c) = count.get_mut(*line).filter(|_| waiting) else {
                continue;
            };
            c.0 += 1;
            let crowded = near
                .around(&spot(*p))
                .filter_map(|j| points.get(j as usize))
                .any(|(q, other)| other != line && (q.0 - p.0).hypot(q.1 - p.1) < reach);
            c.1 += usize::from(crowded);
        }
        for (room, (all, crowded)) in rooms.iter_mut().zip(count) {
            if all >= 8 && crowded * 2 <= all {
                *room = f32::from(z);
            }
        }
    }
    rooms
}

/// A line a pixel long, for a dot.
fn dot(p: P, px: f64) -> Vec<P> {
    vec![(p.0 - px / 2.0, p.1), (p.0 + px / 2.0, p.1)]
}

/// Between two points a part keeps ([`Shore::simplified`]), in the tiles' units.
struct Piece {
    a: (i64, i64),
    b: (i64, i64),
    part: usize,
    /// The number of its first point among those kept.
    n: usize,
    /// It may cross another. The chart's own edges never do, so in a pair that crosses one is new.
    new: bool,
}

/// The pairs of `pieces` that cross, not only touch.
fn crossing(pieces: &[Piece]) -> Vec<(usize, usize)> {
    type Q = (i64, i64);
    let side = |a: Q, b: Q, c: Q| ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).signum();
    let new = || pieces.iter().enumerate().filter(|(_, p)| p.new);
    // Squares about as large as the pieces, so each is in few and few are in each.
    let length = |p: &Piece| (p.a.0 - p.b.0).abs().max((p.a.1 - p.b.1).abs());
    let square = new().map(|(_, p)| length(p)).sum::<i64>() / (new().count().max(1) as i64);
    let square = square.max(16);
    let range = |a: i64, b: i64| a.min(b).div_euclid(square)..=a.max(b).div_euclid(square);
    let mut squares: Squares<Vec<usize>> = Squares::default();
    for (i, p) in new() {
        for x in range(p.a.0, p.b.0) {
            for y in range(p.a.1, p.b.1) {
                squares.entry((x, y)).or_default().push(i);
            }
        }
    }
    let mut found = HashSet::new();
    if squares.is_empty() {
        return Vec::new();
    }
    for (i, p) in pieces.iter().enumerate() {
        for x in range(p.a.0, p.b.0) {
            for y in range(p.a.1, p.b.1) {
                for &j in squares.get(&(x, y)).into_iter().flatten() {
                    // Two new ones once.
                    let Some(q) = pieces.get(j).filter(|_| !p.new || j < i) else {
                        continue;
                    };
                    if side(p.a, p.b, q.a) * side(p.a, p.b, q.b) < 0
                        && side(q.a, q.b, p.a) * side(q.a, q.b, p.b) < 0
                    {
                        found.insert((j, i));
                    }
                }
            }
        }
    }
    found.into_iter().collect()
}

/// A ring in parts ([`Part`]), each kept in one direction from one end whichever area it's from,
/// and whether that isn't the ring's.
fn in_parts(ring: &[Pos], beside: impl Fn(Pos, Pos) -> Option<usize>) -> Vec<(Vec<Pos>, bool)> {
    let mut points = ring.to_vec();
    points.pop();
    if points.len() < 3 {
        return Vec::new();
    }
    let n = points.len();
    let at = |i: usize| {
        points
            .get(i % n)
            .copied()
            .unwrap_or(Pos { lon: 0.0, lat: 0.0 })
    };
    let next_to: Vec<Option<usize>> = (0..n).map(|i| beside(at(i), at(i + 1))).collect();
    let neighbour = |i: usize| next_to.get(i % n).copied().flatten();
    // Each corner where the neighbour changes; none: one part all round, from the same point
    // and the same way round in both areas.
    let mut corners: Vec<usize> = (0..n)
        .filter(|&i| neighbour(i + n - 1) != neighbour(i))
        .collect();
    if corners.is_empty() {
        corners.extend((0..n).min_by_key(|&i| position_key(at(i))));
    }
    let mut out = Vec::with_capacity(corners.len());
    for (c, &from) in corners.iter().enumerate() {
        let to = corners
            .get(c + 1)
            .copied()
            .unwrap_or(corners.first().copied().unwrap_or(0) + n);
        let mut part: Vec<Pos> = (from..=to).map(at).collect();
        let key = |i: usize| part.get(i).map(|&p| position_key(p));
        let last = part.len() - 1;
        let turned = (key(0), key(1)) > (key(last), key(last - 1));
        if turned {
            part.reverse();
        }
        out.push((part, turned));
    }
    out
}

/// `line` as points `step` apart along it, with both its ends.
fn in_steps(line: &[P], step: f64) -> Vec<P> {
    let mut out: Vec<P> = line.first().copied().into_iter().collect();
    let mut left = step;
    for w in line.windows(2) {
        let [a, b] = w else { continue };
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        let mut at = left;
        while at < length {
            let t = at / length;
            out.push((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)));
            at += step;
        }
        left = at - length;
    }
    out.extend(line.last().copied());
    out
}

/// Whether a point is in a chart's water, for many points: its edges in bands of latitude, so
/// each point looks at few of them. Its water areas never overlap, so a line from the point out
/// of them all crosses an odd number of their edges when it's in one.
pub struct Wet {
    south: f64,
    band: f64,
    bands: HashMap<u32, Vec<(Pos, Pos)>>,
}

impl Wet {
    /// Of the water areas `wanted` by their properties.
    pub fn of(
        items: &[Item],
        cover_box: &[f64; 4],
        wanted: impl Fn(&[(String, Value)]) -> bool,
    ) -> Wet {
        const BANDS: f64 = 4096.0;
        let south = cover_box[1];
        let band = ((cover_box[3] - south) / BANDS).max(1e-9);
        let mut bands: HashMap<u32, Vec<(Pos, Pos)>> = HashMap::new();
        for w in areas(items)
            .filter(|(_, p)| wanted(p))
            .flat_map(|(rings, _)| rings)
            .flat_map(|r| r.windows(2))
        {
            let [a, b] = w else { continue };
            let at = |lat: f64| ((lat - south) / band).clamp(0.0, BANDS) as u32;
            for n in at(a.lat.min(b.lat))..=at(a.lat.max(b.lat)) {
                bands.entry(n).or_default().push((*a, *b));
            }
        }
        Wet { south, band, bands }
    }

    pub fn has(&self, p: Pos) -> bool {
        let band = ((p.lat - self.south) / self.band).max(0.0) as u32;
        self.bands.get(&band).is_some_and(|edges| {
            edges
                .iter()
                .filter(|(a, b)| {
                    (a.lat > p.lat) != (b.lat > p.lat)
                        && p.lon < (b.lon - a.lon) * (p.lat - a.lat) / (b.lat - a.lat) + a.lon
                })
                .count()
                % 2
                == 1
        })
    }
}

/// The parts of a line whose points are all `wanted`.
pub fn parts(line: &[Pos], wanted: impl Fn(Pos) -> bool) -> Vec<Vec<Pos>> {
    let mut out: Vec<Vec<Pos>> = vec![Vec::new()];
    for &p in line {
        if wanted(p) {
            if let Some(l) = out.last_mut() {
                l.push(p);
            }
        } else if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(Vec::new());
        }
    }
    out.retain(|l| l.len() >= 2);
    out
}

/// A line without the stretches where nothing is `wanted`, judged at the ends and in the middle of
/// each segment: a pier's first point is on the shore, and often its only other one is its head.
pub fn pieces(line: &[Pos], wanted: impl Fn(Pos) -> bool) -> Vec<Vec<Pos>> {
    let mut out: Vec<Vec<Pos>> = Vec::new();
    let mut going_on = false;
    for w in line.windows(2) {
        let [a, b] = *w else { continue };
        let middle = Pos {
            lon: (a.lon + b.lon) / 2.0,
            lat: (a.lat + b.lat) / 2.0,
        };
        let keep = [a, middle, b].into_iter().any(&wanted);
        match out.last_mut() {
            Some(l) if keep && going_on => l.push(b),
            _ if keep => out.push(vec![a, b]),
            _ => {}
        }
        going_on = keep;
    }
    out
}

/// [`parts`] of a line at zoom `z`, each with its properties; none shorter than a pixel, but for a
/// dot.
pub fn line_parts(line: &Line, z: u8, wanted: impl Fn(Pos) -> bool) -> Vec<Line> {
    let px = rooms::world(1.0, f64::from(z));
    let length = |l: &[Pos]| -> f64 {
        l.windows(2)
            .map(|w| match w {
                [a, b] => {
                    let (a, b) = (to_world(*a), to_world(*b));
                    (b.0 - a.0).hypot(b.1 - a.1)
                }
                _ => 0.0,
            })
            .sum()
    };
    parts(&line.line, wanted)
        .into_iter()
        .filter(|l| l.len() == line.line.len() || length(l) >= px)
        .map(|l| Line {
            line: l,
            properties: line.properties.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: [f64; 4] = [-122.7, 45.5, -122.5, 45.6];

    fn at(lon: f64, lat: f64) -> Pos {
        Pos { lon, lat }
    }

    /// The coverage of a chart that is a plain box.
    fn chart([w, s, e, n]: [f64; 4]) -> Vec<Polygon> {
        vec![vec![vec![at(w, s), at(e, s), at(e, n), at(w, n), at(w, s)]]]
    }

    /// Water between two longitudes and two latitudes.
    fn water(w: f64, s: f64, e: f64, n: f64) -> Item {
        Item {
            layer: Layer::DepthAreas,
            properties: vec![("drval1".to_string(), Value::Number(3.0))],
            shape: Shape::Area(vec![vec![at(w, s), at(e, s), at(e, n), at(w, n), at(w, s)]]),
            minzoom: 0,
            maxzoom: 16,
            source: 0,
        }
    }

    /// How far a stream goes north to south, in degrees.
    fn length(s: &Line) -> f64 {
        let lats = || s.line.iter().map(|p| p.lat);
        lats().fold(f64::MIN, f64::max) - lats().fold(f64::MAX, f64::min)
    }

    /// A river 0.001° (80 m) wide is half a pixel at zoom 9: one line along its middle, from end
    /// to end. At zoom 12 it's about 3 pixels, and its area is enough.
    #[test]
    fn a_narrow_river_is_one_line_until_it_is_wide_enough() {
        let river = [water(-122.601, 45.51, -122.6, 45.59)];
        let shore = Shore::of(&river, &chart(BOX));
        let far = shore.lines(9).0;
        assert_eq!(far.len(), 1);
        assert!(length(&far[0]) > 0.075, "{}", length(&far[0]));
        assert!(far[0].line.iter().all(|p| (p.lon + 122.6005).abs() < 1e-3));
        assert!(shore.lines(12).0.iter().all(|s| length(s) < 0.002));
    }

    /// The shallows along the shore of wide water are a narrow area, but not narrow water.
    #[test]
    fn a_narrow_depth_area_beside_wide_water_is_no_stream() {
        let bay = [
            water(-122.65, 45.51, -122.6, 45.59),
            water(-122.6, 45.51, -122.599, 45.59),
        ];
        assert!(Shore::of(&bay, &chart(BOX)).lines(9).0.is_empty());
    }

    /// Water that goes on in the next chart isn't narrowed by this one's limit.
    #[test]
    fn the_charts_limit_is_no_shore() {
        let strip = [water(-122.501, 45.5, -122.5, 45.6)];
        assert!(Shore::of(&strip, &chart(BOX)).lines(9).0.is_empty());
    }

    /// As along the border with Canada, where the coverage of a chart ends in the middle of a strait.
    #[test]
    fn a_limit_with_corners_is_no_shore_either() {
        let border = [
            at(-122.7, 45.5),
            at(-122.5, 45.5),
            at(-122.5, 45.53),
            at(-122.62, 45.56),
            at(-122.62, 45.6),
            at(-122.7, 45.6),
            at(-122.7, 45.5),
        ];
        let mut strait = water(0.0, 0.0, 0.0, 0.0);
        strait.shape = Shape::Area(vec![border.to_vec()]);
        let strait = [strait];
        let limit = vec![vec![border.to_vec()]];
        assert!(Shore::of(&strait, &limit).lines(9).1.is_empty());
        // The same edges are a shore where the chart goes on beyond them.
        let beyond = chart([-123.0, 45.0, -122.0, 46.0]);
        assert!(!Shore::of(&strait, &beyond).lines(9).1.is_empty());
    }

    #[test]
    fn a_pond_smaller_than_a_pixel_is_a_dot() {
        let pond = [water(-122.6, 45.55, -122.5999, 45.5501)];
        let dots = Shore::of(&pond, &chart(BOX)).lines(7).0;
        assert_eq!(dots.len(), 1);
        assert_eq!(dots[0].line.len(), 2);
    }

    #[test]
    fn wet_is_in_a_water_area_and_not_on_its_island() {
        let mut lake = water(-122.65, 45.51, -122.55, 45.59);
        let island = water(-122.61, 45.54, -122.59, 45.56);
        if let (Shape::Area(rings), Shape::Area(hole)) = (&mut lake.shape, island.shape) {
            rings.extend(hole);
        }
        let wet = Wet::of(&[lake], &BOX, |_| true);
        assert!(wet.has(at(-122.63, 45.55)));
        assert!(!wet.has(at(-122.6, 45.55)));
        assert!(!wet.has(at(-122.52, 45.55)));
    }

    /// Two areas side by side stay side by side: the wiggly edge they share comes out the same
    /// in both, though each ring starts elsewhere.
    #[test]
    fn areas_side_by_side_keep_their_shared_edge() {
        let edge: Vec<Pos> = (0..=80)
            .map(|i| {
                let i = f64::from(i);
                at(-122.6 + 0.004 * (i * 0.7).sin(), 45.51 + i * 0.001)
            })
            .collect();
        let side = |lon: f64, turn: usize| {
            let mut ring = edge.clone();
            ring.extend([at(lon, 45.59), at(lon, 45.51)]);
            ring.rotate_left(turn);
            ring.push(ring[0]);
            let mut item = water(0.0, 0.0, 1.0, 1.0);
            item.shape = Shape::Area(vec![ring]);
            item
        };
        let two = [side(-122.65, 0), side(-122.55, 33)];
        let areas = Shore::of(&two, &chart(BOX)).areas(10);
        let shared = |a: &Area| {
            let mut keys: Vec<_> = a.rings[0]
                .iter()
                .filter(|p| (p.lon + 122.6).abs() < 0.01)
                .map(|&p| position_key(p))
                .collect();
            keys.sort_unstable();
            keys.dedup();
            keys
        };
        assert_eq!(areas.len(), 2);
        assert!(shared(&areas[0]).len() > 5);
        assert_eq!(shared(&areas[0]), shared(&areas[1]));
    }

    /// Simplified, an area keeps the corners where its neighbour changes: here each side of a
    /// square is one straight edge, with another area on one of them.
    #[test]
    fn straight_edges_keep_their_corners() {
        let two = [
            water(-122.65, 45.51, -122.6, 45.59),
            water(-122.6, 45.51, -122.55, 45.59),
        ];
        let areas = Shore::of(&two, &chart(BOX)).areas(9);
        assert_eq!(areas.len(), 2);
        for a in &areas {
            assert_eq!(a.rings[0].len(), 5);
            assert!(crate::coverage::in_area(&a.rings, {
                let lon = a.rings[0].iter().map(|p| p.lon).fold(f64::MAX, f64::min);
                at(lon + 0.001, 45.511)
            }));
        }
    }

    /// A creek 0.0002° (16 m) wide winding north: at zoom 9 its banks are a tenth of a pixel
    /// apart, and simplified each by itself they'd cross.
    #[test]
    fn a_creeks_banks_never_cross() {
        let bank = |lon: f64| -> Vec<Pos> {
            (0..=400)
                .map(|i| {
                    let i = f64::from(i);
                    at(lon + 0.004 * (i * 0.31).sin(), 45.51 + i * 0.0002)
                })
                .collect()
        };
        let mut ring = bank(-122.6);
        ring.extend(bank(-122.5998).into_iter().rev().skip(3));
        ring.push(ring[0]);
        let mut creek = water(0.0, 0.0, 1.0, 1.0);
        creek.shape = Shape::Area(vec![ring]);
        let shore = Shore::of(&[creek], &chart(BOX));
        let size = f64::from(tile::EXTENT) * 512.0;
        let rounded = |p: &P| ((p.0 * size).round() as i64, (p.1 * size).round() as i64);
        let pieces = |line: &[P]| -> Vec<_> {
            line.windows(2)
                .enumerate()
                .map(|(n, w)| Piece {
                    a: rounded(&w[0]),
                    b: rounded(&w[1]),
                    part: 0,
                    n,
                    new: true,
                })
                .collect()
        };
        let plain = tile::simplify_ring(&shore.parts[0].points, rooms::world(SIMPLIFY, 9.0));
        assert!(!crossing(&pieces(&plain)).is_empty());
        assert!(crossing(&pieces(&shore.simplified(9)[0])).len() < 3);
    }

    #[test]
    fn packed_water_comes_back_as_it_was() {
        let numbers = [0, 1, -1, 63, -64, 64, 300, -70_000, 1 << 40, i64::MIN];
        let mut out = Vec::new();
        numbers.iter().for_each(|&n| put(&mut out, n));
        let mut packed = out.iter();
        assert_eq!(numbers.map(|_| take(&mut packed)), numbers);
        assert_eq!(take(&mut packed), 0, "the end");

        let river = [water(-122.61, 45.51, -122.6, 45.59)];
        let shore = Shore::of(&river, &chart(BOX));
        let water = Water::of(&river, &chart(BOX), 10);
        assert!(water.at(10).areas.is_empty() && water.at(FROM - 1).areas.is_empty());
        let drawn = water.at(9);
        let ((streams, banks), areas) = (shore.lines(9), shore.areas(9));
        assert_eq!(drawn.areas.len(), areas.len());
        assert_eq!(drawn.areas[0].properties, areas[0].properties);
        let unit = 180.0 / f64::from(tile::EXTENT) / 512.0;
        let same = |a: &[Pos], b: &[Pos]| {
            let near =
                |(a, b): (&Pos, &Pos)| (a.lon - b.lon).abs() < unit && (a.lat - b.lat).abs() < unit;
            a.len() == b.len() && a.iter().zip(b).all(near)
        };
        assert!(same(&drawn.areas[0].rings[0], &areas[0].rings[0]));
        assert_eq!(drawn.streams.len(), streams.len());
        assert!(
            drawn
                .banks
                .iter()
                .zip(&banks)
                .all(|(a, b)| same(&a.line, &b.line))
        );
    }

    /// A river has both its banks, however narrow.
    #[test]
    fn both_banks_at_every_zoom() {
        let river = [water(-122.61, 45.51, -122.6, 45.59)];
        let shore = Shore::of(&river, &chart(BOX));
        for z in [7, 9] {
            let (streams, banks) = shore.lines(z);
            assert_eq!(streams.is_empty(), z == 9);
            for side in [-122.61, -122.6] {
                let on = banks
                    .iter()
                    .flat_map(|b| &b.line)
                    .filter(|p| (p.lon - side).abs() < 1e-6);
                assert!(on.count() > 10);
            }
        }
    }

    /// A contour close to the bank of a river waits; one in the middle of a bay doesn't.
    #[test]
    fn contours_wait_for_room() {
        let bay = [
            water(-122.7, 45.5, -122.5, 45.6),
            water(-122.45, 45.5, -122.449, 45.6),
        ];
        let north = |lon: f64| vec![vec![at(lon, 45.51), at(lon, 45.59)]];
        let (middle, bank) = (north(-122.6), north(-122.4495));
        let shore = Shore::of(&bay, &chart([-123.0, 45.0, -122.0, 46.0]));
        let rooms = line_rooms(&[&middle, &bank], &shore, 6.0);
        assert!(rooms[0] <= 9.0, "{rooms:?}");
        assert!(rooms[1] >= 12.0, "{rooms:?}");
    }
}
