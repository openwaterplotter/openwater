//! Cutting features into Web Mercator vector tiles (ADR-0003: compile once at import).
//!
//! For each zoom level, every feature is projected to "world" coordinates (tile units at
//! that zoom), then clipped to each tile it touches, with a small buffer so lines and
//! areas join seamlessly across tile edges. Detail smaller than about half a screen pixel
//! is simplified away. Coordinates stay floating point until the last step.

pub mod mvt;
pub mod part;

use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use crate::Pos;
pub use mvt::{EXTENT, Layer, TileFeature, TileGeometry, Value};

/// Tile units outside the tile that are kept, so features join across tile edges.
const BUFFER: f64 = 64.0;
/// How far inside that a hole ends, in tile units. MapLibre's triangulation (earcut) goes wrong on a
/// hole with an edge along the outer ring's, as an island and the water around it have where both
/// are cut at the same line: it fills other islands of the tile with water.
const HOLE_INSET: f64 = 1.0;
/// Simplification tolerance in tile units: 4096 units span 256 screen pixels, so this
/// is half a pixel.
const SIMPLIFY: f64 = 8.0;

/// A tile address (XYZ scheme: y = 0 at the north).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

/// A feature ready for tiling.
#[derive(Debug, Clone)]
pub struct Item {
    pub layer: crate::portrayal::Layer,
    pub properties: Vec<(String, Value)>,
    pub shape: Shape,
    /// Lowest and highest zoom the feature appears at (highest: where a more detailed
    /// cell takes over, or the cell's own last level).
    pub minzoom: u8,
    pub maxzoom: u8,
    /// Which feature of its cell it was made from (its index in `Cell::features`), for the
    /// chart set's object index (objects.rs); not written into the tiles.
    pub source: usize,
}

#[derive(Debug, Clone)]
pub enum Shape {
    Points(Vec<Pos>),
    Lines(Vec<Vec<Pos>>),
    /// One area: outer ring first, then holes.
    Area(Vec<Vec<Pos>>),
}

/// Web Mercator: degrees to world tile units at zoom `z` (0..2^z * EXTENT on each axis).
pub fn project(p: Pos, z: u8) -> (f64, f64) {
    let size = f64::from(EXTENT) * f64::from(1u32 << z);
    let lat = p.lat.clamp(-85.051_128_78, 85.051_128_78).to_radians();
    let x = (p.lon + 180.0) / 360.0 * size;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0 * size;
    (x, y)
}

type P = (f64, f64);

/// The pieces of one shape in each tile it touches, in that tile's coordinates.
pub fn cut(shape: &Shape, z: u8) -> Vec<(TileId, TileGeometry)> {
    cut_in(shape, z, None)
}

/// [`cut`], of a shape already simplified for zoom `z`.
pub fn cut_as_is(shape: &Shape, z: u8) -> Vec<(TileId, TileGeometry)> {
    cut_to(shape, z, None, 0.0)
}

/// The tile columns and rows of zoom `z` that the box [west, south, east, north] touches.
fn tiles_box_ranges(b: [f64; 4], z: u8) -> (RangeInclusive<u32>, RangeInclusive<u32>) {
    let e = f64::from(EXTENT);
    let last = (1u32 << z) - 1;
    // Mercator y grows southward: the north edge is the low tile row.
    let at = |lon: f64, lat: f64| project(Pos { lon, lat }, z);
    let (x0, y0) = at(b[0], b[3]);
    let (x1, y1) = at(b[2], b[1]);
    let index = |v: f64| ((v / e).floor().max(0.0) as u32).min(last);
    (index(x0)..=index(x1), index(y0)..=index(y1))
}

/// The box [west, south, east, north] of tile `(x, y)` at zoom `z`.
pub fn box_of_tile(z: u8, x: u32, y: u32) -> [f64; 4] {
    let n = f64::from(1u32 << z);
    let lon = |x: f64| x / n * 360.0 - 180.0;
    let lat = |y: f64| {
        (std::f64::consts::PI * (1.0 - 2.0 * y / n))
            .sinh()
            .atan()
            .to_degrees()
    };
    [
        lon(f64::from(x)),
        lat(f64::from(y) + 1.0),
        lon(f64::from(x) + 1.0),
        lat(f64::from(y)),
    ]
}

/// The tiles `(y, x)` of zoom `z` that the box [west, south, east, north] touches.
pub fn tiles_of_box(b: [f64; 4], z: u8) -> BTreeSet<(u32, u32)> {
    let (xs, ys) = tiles_box_ranges(b, z);
    ys.flat_map(|ty| xs.clone().map(move |tx| (ty, tx)))
        .collect()
}

/// [`cut`], only into the tiles `(y, x)` in `only` (None: every tile the shape touches).
pub fn cut_in(
    shape: &Shape,
    z: u8,
    only: Option<&BTreeSet<(u32, u32)>>,
) -> Vec<(TileId, TileGeometry)> {
    cut_to(shape, z, only, SIMPLIFY)
}

/// [`cut_in`], simplified by `tolerance` tile units (0: not at all).
fn cut_to(
    shape: &Shape,
    z: u8,
    only: Option<&BTreeSet<(u32, u32)>>,
    tolerance: f64,
) -> Vec<(TileId, TileGeometry)> {
    // Wanted tiles only: a shape whose box (two corners projected) holds none of them is
    // skipped before every vertex is projected.
    if let Some(only) = only {
        let (mut w, mut s, mut e, mut n) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let points: &mut dyn Iterator<Item = &Pos> = match shape {
            Shape::Points(pts) => &mut pts.iter(),
            Shape::Lines(parts) | Shape::Area(parts) => &mut parts.iter().flatten(),
        };
        for p in points {
            (w, s, e, n) = (w.min(p.lon), s.min(p.lat), e.max(p.lon), n.max(p.lat));
        }
        if w > e {
            return Vec::new();
        }
        let (xs, ys) = tiles_box_ranges([w, s, e, n], z);
        if !only
            .range((*ys.start(), 0)..=(*ys.end(), u32::MAX))
            .any(|(_, tx)| xs.contains(tx))
        {
            return Vec::new();
        }
    }
    let projected: Vec<Vec<P>> = match shape {
        Shape::Points(pts) => vec![pts.iter().map(|&p| project(p, z)).collect()],
        Shape::Lines(parts) | Shape::Area(parts) => parts
            .iter()
            .map(|part| part.iter().map(|&p| project(p, z)).collect())
            .collect(),
    };
    let Some((min, max)) = bounds(projected.iter().flatten()) else {
        return Vec::new();
    };
    let e = f64::from(EXTENT);
    let tiles = 1u32 << z;
    let range = |lo: f64, hi: f64| {
        let a = ((lo - BUFFER) / e).floor().max(0.0) as u32;
        let b = (((hi + BUFFER) / e).floor().max(0.0) as u32).min(tiles - 1);
        a..=b
    };
    let mut out = Vec::new();
    let (xs, ys) = (range(min.0, max.0), range(min.1, max.1));
    // Tile (tx, ty)'s geometry from `parts`: the shape, projected, or the part of it in the
    // tile's row.
    let tile = |parts: &[Vec<P>], ty: u32, tx: u32| -> Option<TileGeometry> {
        let origin = (f64::from(tx) * e, f64::from(ty) * e);
        let local = |part: &Vec<P>| -> Vec<P> {
            part.iter()
                .map(|&(x, y)| (x - origin.0, y - origin.1))
                .collect()
        };
        {
            match shape {
                Shape::Points(_) => {
                    let pts: Vec<(i32, i32)> = parts
                        .iter()
                        .flat_map(&local)
                        .filter(|&(x, y)| inside(x, y))
                        .map(round)
                        .collect();
                    (!pts.is_empty()).then_some(TileGeometry::Points(pts))
                }
                Shape::Lines(_) => {
                    let lines: Vec<Vec<(i32, i32)>> = parts
                        .iter()
                        .flat_map(|part| clip_line(&local(part)))
                        .map(|l| finish(&simplify(&l, tolerance)))
                        .filter(|l| l.len() >= 2)
                        .collect();
                    (!lines.is_empty()).then_some(TileGeometry::Lines(lines))
                }
                Shape::Area(_) => {
                    let mut rings = Vec::new();
                    for (i, ring) in parts.iter().enumerate() {
                        let inset = if i == 0 { 0.0 } else { HOLE_INSET };
                        let clipped = clip_ring(&local(ring), inset);
                        let mut r = if tolerance > 0.0 {
                            finish(&simplify_ring(&clipped, tolerance))
                        } else {
                            finish(&clipped)
                        };
                        if r.len() < 4 || area2(&r) == 0 {
                            if i == 0 {
                                break; // no outer ring here: no holes either
                            }
                            continue;
                        }
                        // MVT: outer rings clockwise on screen (positive area), holes not.
                        let outer = i == 0;
                        if (area2(&r) > 0) != outer {
                            r.reverse();
                        }
                        rings.push(r);
                    }
                    (!rings.is_empty()).then_some(TileGeometry::Polygons(rings))
                }
            }
        }
    };
    match only {
        // Only the wanted tiles, looked up, not looped over: a big polygon's box can hold
        // millions of tiles.
        Some(o) => {
            for &(ty, tx) in o
                .range((*ys.start(), 0)..=(*ys.end(), u32::MAX))
                .filter(|(_, tx)| xs.contains(tx))
            {
                if let Some(g) = tile(&projected, ty, tx) {
                    out.push((TileId { z, x: tx, y: ty }, g));
                }
            }
        }
        // Every tile in the shape's box, a row at a time: the shape is clipped to the row
        // first, so each tile clips only that row's part of it, not the whole shape. Clipping
        // to the row then the tile is clipping to the tile (clipping the whole shape
        // for each tile was most of a large compile's time).
        None => {
            for ty in ys {
                let (lo, hi) = (
                    f64::from(ty) * e - BUFFER,
                    (f64::from(ty) + 1.0) * e + BUFFER,
                );
                let row: Vec<Vec<P>> = match shape {
                    Shape::Points(_) => vec![
                        projected
                            .iter()
                            .flatten()
                            .filter(|p| p.1 >= lo && p.1 <= hi)
                            .copied()
                            .collect(),
                    ],
                    Shape::Lines(_) => projected
                        .iter()
                        .flat_map(|l| clip_line_to(l, [f64::NEG_INFINITY, lo, f64::INFINITY, hi]))
                        .collect(),
                    // Each ring kept in its place, even empty: the first is the outer one.
                    Shape::Area(_) => projected
                        .iter()
                        .map(|r| clip_ring_to(r, [f64::NEG_INFINITY, lo, f64::INFINITY, hi]))
                        .collect(),
                };
                if row.first().is_none_or(Vec::is_empty) {
                    continue;
                }
                for tx in xs.clone() {
                    if let Some(g) = tile(&row, ty, tx) {
                        out.push((TileId { z, x: tx, y: ty }, g));
                    }
                }
            }
        }
    }
    out
}

fn bounds<'a>(points: impl Iterator<Item = &'a P>) -> Option<(P, P)> {
    points.fold(None, |acc, &(x, y)| match acc {
        None => Some(((x, y), (x, y))),
        Some((lo, hi)) => Some(((lo.0.min(x), lo.1.min(y)), (hi.0.max(x), hi.1.max(y)))),
    })
}

fn inside(x: f64, y: f64) -> bool {
    let (lo, hi) = (-BUFFER, f64::from(EXTENT) + BUFFER);
    x >= lo && x <= hi && y >= lo && y <= hi
}

fn round(p: P) -> (i32, i32) {
    (p.0.round() as i32, p.1.round() as i32)
}

/// Round to integers and drop repeated points.
fn finish(points: &[P]) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(points.len());
    for &p in points {
        let r = round(p);
        if out.last() != Some(&r) {
            out.push(r);
        }
    }
    out
}

/// Twice the signed area of a closed ring (shoelace). Positive = clockwise on screen.
fn area2(ring: &[(i32, i32)]) -> i64 {
    ring.windows(2)
        .map(|w| match w {
            [a, b] => i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1),
            _ => 0,
        })
        .sum()
}

/// Clip a closed ring to the buffered tile box (Sutherland–Hodgman, one box edge at a
/// time), `inset` units inside it. The result is closed again, or empty.
fn clip_ring(ring: &[P], inset: f64) -> Vec<P> {
    let (lo, hi) = (-BUFFER + inset, f64::from(EXTENT) + BUFFER - inset);
    clip_ring_to(ring, [lo, lo, hi, hi])
}

/// [`clip_ring`] to the box [x min, y min, x max, y max]; an infinite side is no side.
fn clip_ring_to(ring: &[P], [x0, y0, x1, y1]: [f64; 4]) -> Vec<P> {
    // Each edge: is a point inside, and where does a segment cross it.
    type Edge = (fn(P, f64) -> bool, fn(P, P, f64) -> P, f64);
    let all: [Edge; 4] = [
        (|p, v| p.0 >= v, |a, b, v| cross_x(a, b, v), x0),
        (|p, v| p.0 <= v, |a, b, v| cross_x(a, b, v), x1),
        (|p, v| p.1 >= v, |a, b, v| cross_y(a, b, v), y0),
        (|p, v| p.1 <= v, |a, b, v| cross_y(a, b, v), y1),
    ];
    let edges = all.into_iter().filter(|e| e.2.is_finite());
    let mut pts: Vec<P> = ring.to_vec();
    if pts.first() == pts.last() {
        pts.pop();
    }
    for (is_in, crossing, v) in edges {
        let Some(&last) = pts.last() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(pts.len() + 4);
        let mut prev = last;
        for &p in &pts {
            match (is_in(prev, v), is_in(p, v)) {
                (true, true) => out.push(p),
                (true, false) => out.push(crossing(prev, p, v)),
                (false, true) => {
                    out.push(crossing(prev, p, v));
                    out.push(p);
                }
                (false, false) => {}
            }
            prev = p;
        }
        pts = out;
    }
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    pts
}

fn cross_x(a: P, b: P, x: f64) -> P {
    let t = (x - a.0) / (b.0 - a.0);
    (x, a.1 + t * (b.1 - a.1))
}

fn cross_y(a: P, b: P, y: f64) -> P {
    let t = (y - a.1) / (b.1 - a.1);
    (a.0 + t * (b.0 - a.0), y)
}

/// Clip a polyline to the buffered tile box (Liang–Barsky per segment). Returns the
/// pieces that are inside, joined where they're continuous.
fn clip_line(line: &[P]) -> Vec<Vec<P>> {
    let (lo, hi) = (-BUFFER, f64::from(EXTENT) + BUFFER);
    clip_line_to(line, [lo, lo, hi, hi])
}

/// [`clip_line`] to the box [x min, y min, x max, y max]; an infinite side is no side.
fn clip_line_to(line: &[P], bounds: [f64; 4]) -> Vec<Vec<P>> {
    let mut pieces: Vec<Vec<P>> = Vec::new();
    let mut current: Vec<P> = Vec::new();
    for w in line.windows(2) {
        let [a, b] = w else { continue };
        match clip_segment(*a, *b, bounds) {
            Some((p, q)) => {
                if current.last() != Some(&p) {
                    if current.len() >= 2 {
                        pieces.push(std::mem::take(&mut current));
                    }
                    current = vec![p];
                }
                current.push(q);
            }
            None => {
                if current.len() >= 2 {
                    pieces.push(std::mem::take(&mut current));
                }
                current.clear();
            }
        }
    }
    if current.len() >= 2 {
        pieces.push(current);
    }
    pieces
}

fn clip_segment(a: P, b: P, [x0, y0, x1, y1]: [f64; 4]) -> Option<(P, P)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    // An infinite side gives an infinite q, which never narrows t0 or t1.
    for (p, q) in [
        (-dx, a.0 - x0),
        (dx, x1 - a.0),
        (-dy, a.1 - y0),
        (dy, y1 - a.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    let at = |t: f64| (a.0 + t * dx, a.1 + t * dy);
    Some((
        if t0 > 0.0 { at(t0) } else { a },
        if t1 < 1.0 { at(t1) } else { b },
    ))
}

/// Douglas–Peucker: drop points closer than `tol` to the line through their neighbours.
pub(crate) fn simplify(points: &[P], tol: f64) -> Vec<P> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    let last = points.len() - 1;
    if let Some(k) = keep.first_mut() {
        *k = true;
    }
    if let Some(k) = keep.last_mut() {
        *k = true;
    }
    let mut stack = vec![(0usize, last)];
    while let Some((s, e)) = stack.pop() {
        let (Some(&a), Some(&b)) = (points.get(s), points.get(e)) else {
            continue;
        };
        let mut best = (0.0, 0usize);
        for (i, &p) in points.iter().enumerate().take(e).skip(s + 1) {
            let d = segment_distance(p, a, b);
            if d > best.0 {
                best = (d, i);
            }
        }
        if best.0 > tol {
            if let Some(k) = keep.get_mut(best.1) {
                *k = true;
            }
            stack.push((s, best.1));
            stack.push((best.1, e));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

/// Simplify a closed ring, keeping it closed (split at the point farthest from the start).
pub fn simplify_ring(ring: &[P], tol: f64) -> Vec<P> {
    let Some(&start) = ring.first() else {
        return Vec::new();
    };
    let far = ring
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| dist2(**a, start).total_cmp(&dist2(**b, start)))
        .map_or(0, |(i, _)| i);
    let (first, second) = ring.split_at(far.min(ring.len()));
    let mut a = simplify(&[first, second.get(..1).unwrap_or(&[])].concat(), tol);
    let b = simplify(second, tol);
    a.pop();
    a.extend(b);
    a
}

fn dist2(a: P, b: P) -> f64 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)
}

pub(crate) fn segment_distance(p: P, a: P, b: P) -> f64 {
    let len2 = dist2(a, b);
    if len2 == 0.0 {
        return dist2(p, a).sqrt();
    }
    let t = (((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / len2).clamp(0.0, 1.0);
    dist2(p, (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cutting a row at a time gives the tiles cutting the whole shape into each tile does:
    /// every area and line of a real harbor cell, at several zooms.
    #[test]
    fn rows_first_cut_the_same_tiles() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
        );
        let cell = crate::read_file(path).unwrap();
        let mut compared = 0;
        let mut same = 0;
        for f in &cell.features {
            let shape = match &f.geometry {
                crate::Geometry::Area(rings) => Shape::Area(rings.clone()),
                crate::Geometry::Lines(lines) => Shape::Lines(lines.clone()),
                _ => continue,
            };
            let pts: Vec<Pos> = match &shape {
                Shape::Area(p) | Shape::Lines(p) => p.iter().flatten().copied().collect(),
                Shape::Points(p) => p.clone(),
            };
            let (w, s, e, n) = pts.iter().fold(
                (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                |(w, s, e, n), p| (w.min(p.lon), s.min(p.lat), e.max(p.lon), n.max(p.lat)),
            );
            for z in [10, 13, 15] {
                let every = tiles_of_box([w - 0.01, s - 0.01, e + 0.01, n + 0.01], z);
                let mut whole = cut_in(&shape, z, Some(&every));
                let mut rows = cut(&shape, z);
                let key = |t: &(TileId, TileGeometry)| (t.0.y, t.0.x);
                whole.sort_by_key(key);
                rows.sort_by_key(key);
                assert_eq!(
                    rows.iter().map(key).collect::<Vec<_>>(),
                    whole.iter().map(key).collect::<Vec<_>>(),
                    "{:?} z{z}",
                    f.class
                );
                // The points may differ by the rounding of where an edge crosses the row.
                for (a, b) in rows.iter().zip(&whole) {
                    let size = |g: &TileGeometry| match g {
                        TileGeometry::Polygons(r) | TileGeometry::Lines(r) => r.len(),
                        TileGeometry::Points(p) => p.len(),
                    };
                    assert_eq!(size(&a.1), size(&b.1), "{:?} z{z} {:?}", f.class, a.0);
                }
                compared += rows.len();
                same += rows.iter().zip(&whole).filter(|(a, b)| a == b).count();
            }
        }
        assert!(compared > 1000, "{compared}");
        // Most are the same to the unit (3,408 of 3,973 when written).
        assert!(same * 5 >= compared * 4, "{same} of {compared}");
    }

    #[test]
    fn projection_known_points() {
        // (0,0) is the middle of the world at every zoom.
        let (x, y) = project(Pos { lon: 0.0, lat: 0.0 }, 1);
        assert!((x - 4096.0).abs() < 1e-9 && (y - 4096.0).abs() < 1e-9);
        // Shilshole Bay at z16: tile 10483 / 22866, from the standard slippy-map formula
        // computed independently (in Python).
        let (x, y) = project(
            Pos {
                lon: -122.410_02,
                lat: 47.684_25,
            },
            16,
        );
        assert_eq!(((x / 4096.0) as u32, (y / 4096.0) as u32), (10483, 22866));
    }

    #[test]
    fn ring_clipped_to_tile_stays_closed_and_inside() {
        // A square much larger than the tile.
        let big = vec![
            (-1000.0, -1000.0),
            (5000.0, -1000.0),
            (5000.0, 5000.0),
            (-1000.0, 5000.0),
            (-1000.0, -1000.0),
        ];
        let c = clip_ring(&big, 0.0);
        assert_eq!(c.first(), c.last());
        assert!(c.iter().all(|&(x, y)| inside(x, y)));
        assert_eq!(c.len(), 5);
    }

    #[test]
    fn an_island_across_a_tiles_edge_keeps_off_the_waters_edge() {
        let ring = |w: f64, s: f64, e: f64, n: f64| -> Vec<Pos> {
            [(w, s), (e, s), (e, n), (w, n), (w, s)]
                .map(|(lon, lat)| Pos { lon, lat })
                .to_vec()
        };
        // Water over several tiles, an island over the corner of four (at 90 W, 41 N) of zoom 5.
        let shape = Shape::Area(vec![
            ring(-110.0, 20.0, -70.0, 60.0),
            ring(-95.0, 38.0, -85.0, 44.0),
        ]);
        let mut both = 0;
        for (_, g) in cut(&shape, 5) {
            let TileGeometry::Polygons(rings) = g else {
                panic!()
            };
            let [water, island] = rings.as_slice() else {
                continue;
            };
            both += 1;
            let (lo, hi) = (-64, 4096 + 64);
            assert!(water.iter().any(|p| p.0 == lo || p.0 == hi));
            assert!(
                island
                    .iter()
                    .all(|p| p.0 > lo && p.0 < hi && p.1 > lo && p.1 < hi)
            );
        }
        assert_eq!(both, 4);
    }

    #[test]
    fn line_leaving_and_reentering_gives_two_pieces() {
        let line = vec![
            (100.0, 100.0),
            (100.0, -500.0),
            (200.0, -500.0),
            (200.0, 100.0),
        ];
        let pieces = clip_line(&line);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].first(), Some(&(100.0, 100.0)));
    }

    #[test]
    fn simplify_drops_tiny_wiggles() {
        let wiggly: Vec<P> = (0..100)
            .map(|i| (f64::from(i) * 10.0, if i % 2 == 0 { 0.0 } else { 1.0 }))
            .collect();
        assert_eq!(simplify(&wiggly, SIMPLIFY).len(), 2);
    }

    #[test]
    fn outer_ring_is_clockwise_in_tiles() {
        let square = vec![vec![
            Pos {
                lon: -122.42,
                lat: 47.68,
            },
            Pos {
                lon: -122.41,
                lat: 47.68,
            },
            Pos {
                lon: -122.41,
                lat: 47.69,
            },
            Pos {
                lon: -122.42,
                lat: 47.69,
            },
            Pos {
                lon: -122.42,
                lat: 47.68,
            },
        ]];
        for (_, g) in cut(&Shape::Area(square), 14) {
            let TileGeometry::Polygons(rings) = g else {
                panic!()
            };
            assert!(area2(&rings[0]) > 0);
        }
    }
}
