//! Where the map draws a chart at twice its own scale or more (FR-CHT-011). It looks as sharp
//! there as anywhere, but has no more detail than its scale allowed: fewer depths, and small rocks
//! left out. As S-52 has it, that water gets stripes where it fills in beside a more detailed chart
//! in view (a depth area's "from" in the tiles, its chart's [`from`]), and the app says how many
//! times the chart in the middle is enlarged ([`Outlines::view`]).
//!
//! A more detailed chart's coverage is cut out by half planes only, one trapezoid of it at a time.
//! General area libraries find it in one go, but the one tried (`geo`, `i_overlay` 4.5) never
//! finished on one of NOAA's charts, and no chart may keep the app from having a map.

use std::path::Path;

use rusqlite::{Connection, OpenFlags, params};

use crate::Pos;
use crate::coverage::{self, Polygon};
use crate::objects::ObjectsError;
use crate::tile::{EXTENT, TileGeometry, TileId, project};

/// The map zoom at which a chart whose tiles are made for `natural` (compile.rs) is drawn at its
/// own scale: one less, as the map's tiles are 512 pixels wide where that counts on 256.
pub fn own_zoom(natural: f64) -> f64 {
    natural - 1.0
}

/// The zoom from which a chart counts as enlarged: twice its own scale, to the nearest whole zoom,
/// as tiles have it.
pub fn from(own_zoom: f64) -> u8 {
    (own_zoom + 1.0).round().clamp(0.0, 30.0) as u8
}

type P = (f64, f64);

/// Part of a chart's coverage: between two heights, from one straight side to another. In world
/// units: zoom 0's tile, 0 to [`EXTENT`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slab {
    top: f64,
    bottom: f64,
    /// x at the top and at the bottom.
    left: (f64, f64),
    right: (f64, f64),
}

/// A coverage in [`Slab`]s, between the heights of its corners. It always ends, whatever the
/// outline: one that crosses itself only gives odd slabs.
fn slabs(polygon: &Polygon) -> Vec<Slab> {
    let corners = |r: &Vec<Pos>| -> Vec<P> { r.iter().map(|&p| project(p, 0)).collect() };
    let rings: Vec<Vec<P>> = polygon.iter().map(corners).collect();
    let mut edges: Vec<(P, P)> = rings
        .iter()
        .flat_map(|r| r.iter().zip(r.iter().skip(1)))
        .filter(|(a, b)| a.1 != b.1)
        .map(|(&a, &b)| if a.1 < b.1 { (a, b) } else { (b, a) })
        .collect();
    edges.sort_by(|a, b| a.0.1.total_cmp(&b.0.1));
    let mut heights: Vec<f64> = edges.iter().flat_map(|(a, b)| [a.1, b.1]).collect();
    heights.sort_by(f64::total_cmp);
    heights.dedup();
    let x = |&(a, b): &(P, P), y: f64| a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1);
    let mut out = Vec::new();
    let mut coming = edges.into_iter().peekable();
    let mut here: Vec<(P, P)> = Vec::new();
    for (&top, &bottom) in heights.iter().zip(heights.iter().skip(1)) {
        here.retain(|e| e.1.1 > top);
        while let Some(e) = coming.next_if(|e| e.0.1 <= top) {
            here.push(e);
        }
        let middle = f64::midpoint(top, bottom);
        here.sort_by(|a, b| x(a, middle).total_cmp(&x(b, middle)));
        out.extend(here.as_chunks::<2>().0.iter().map(|[l, r]| Slab {
            top,
            bottom,
            left: (x(l, top), x(l, bottom)),
            right: (x(r, top), x(r, bottom)),
        }));
    }
    out
}

/// A side of a line: the points where `a * x + b * y <= c` (`a`, `b` of length 1).
#[derive(Clone, Copy)]
struct Half {
    a: f64,
    b: f64,
    c: f64,
}

impl Half {
    /// How far outside `p` is.
    fn past(&self, p: P) -> f64 {
        self.a * p.0 + self.b * p.1 - self.c
    }

    fn other_side(&self) -> Half {
        Half {
            a: -self.a,
            b: -self.b,
            c: -self.c,
        }
    }
}

/// A slab in one tile's units.
struct Cut([Half; 4]);

impl Cut {
    fn new(s: &Slab, id: TileId) -> Cut {
        let size = f64::from(1u32 << id.z);
        let e = f64::from(EXTENT);
        let (dx, dy) = (f64::from(id.x) * e, f64::from(id.y) * e);
        let (top, bottom) = (s.top * size - dy, s.bottom * size - dy);
        let side = |(at_top, at_bottom): (f64, f64), sign: f64| {
            let (x0, x1) = (at_top * size - dx, at_bottom * size - dx);
            let (a, b) = (bottom - top, x0 - x1);
            let long = a.hypot(b).max(f64::MIN_POSITIVE);
            let (a, b) = (sign * a / long, sign * b / long);
            Half {
                a,
                b,
                c: a * x0 + b * top,
            }
        };
        Cut([
            Half {
                a: 0.0,
                b: -1.0,
                c: -top,
            },
            Half {
                a: 0.0,
                b: 1.0,
                c: bottom,
            },
            side(s.left, -1.0),
            side(s.right, 1.0),
        ])
    }
}

/// An area in a tile: its outer ring, then its holes; not closed.
type Piece = Vec<Vec<P>>;

/// How far inside a cut a hole ends: with an edge along the outer ring's, MapLibre fills other holes
/// of the tile (as tile/mod.rs's HOLE_INSET).
const HOLE_INSET: f64 = 1.0;

fn keep(ring: &[P], half: Half) -> Vec<P> {
    let mut out = Vec::with_capacity(ring.len() + 2);
    let Some(&last) = ring.last() else {
        return out;
    };
    let mut before = (last, half.past(last));
    for &p in ring {
        let now = (p, half.past(p));
        if (before.1 <= 0.0) != (now.1 <= 0.0) {
            let t = before.1 / (before.1 - now.1);
            let (a, b) = (before.0, p);
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
        if now.1 <= 0.0 {
            out.push(p);
        }
        before = now;
    }
    out
}

fn clip(piece: &Piece, half: Half) -> Option<Piece> {
    let (outer, holes) = piece.split_first()?;
    let outer = keep(outer, half);
    let inside = Half {
        c: half.c - HOLE_INSET,
        ..half
    };
    (outer.len() >= 3).then(|| {
        std::iter::once(outer)
            .chain(holes.iter().map(|h| keep(h, inside)))
            .filter(|r| r.len() >= 3)
            .collect()
    })
}

/// More pieces than this in one tile are too many to go on with: an outline made to be awkward.
const MOST_PIECES: usize = 2000;

/// The more detailed charts over one chart, to cut out of what it draws.
pub struct Finer {
    /// Each with the first zoom it's drawn at, and its box in world units.
    slabs: Vec<(u8, Slab, [f64; 4])>,
}

impl Finer {
    /// `charts`: each one's first zoom and its coverage.
    pub fn new<'a>(charts: impl Iterator<Item = (u8, &'a [Polygon])>) -> Finer {
        let slabs = charts
            .flat_map(|(start, cover)| cover.iter().flat_map(slabs).map(move |s| (start, s)))
            .map(|(start, s)| {
                let w = s.left.0.min(s.left.1);
                let e = s.right.0.max(s.right.1);
                (start, s, [w, s.top, e, s.bottom])
            })
            .collect();
        Finer { slabs }
    }

    /// What's left of an area in tile `id` once the charts drawn there are cut out of it; None:
    /// all of it, as none is there.
    pub fn left_of(&self, id: TileId, geometry: &TileGeometry) -> Option<Vec<TileGeometry>> {
        let TileGeometry::Polygons(rings) = geometry else {
            return None;
        };
        let size = f64::from(1u32 << id.z);
        let e = f64::from(EXTENT);
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for &(x, y) in rings.first()? {
            let x = (f64::from(id.x) * e + f64::from(x)) / size;
            let y = (f64::from(id.y) * e + f64::from(y)) / size;
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        let over: Vec<Cut> = self
            .slabs
            .iter()
            .filter(|(start, _, s)| {
                *start <= id.z && s[0] < b[2] && b[0] < s[2] && s[1] < b[3] && b[1] < s[3]
            })
            .map(|(_, s, _)| Cut::new(s, id))
            .collect();
        if over.is_empty() {
            return None;
        }
        let open = |r: &Vec<(i32, i32)>| -> Vec<P> {
            let shut = r.len() > 1 && r.first() == r.last();
            r.iter()
                .skip(usize::from(shut))
                .map(|&(x, y)| (f64::from(x), f64::from(y)))
                .collect()
        };
        let whole: Piece = rings.iter().map(open).collect();
        let mut pieces = vec![whole];
        let mut touched = false;
        for cut in over {
            let mut next = Vec::with_capacity(pieces.len() + 3);
            for piece in pieces {
                // Wholly on the outer side of one of its edges: it isn't in this slab.
                let clear = cut.0.iter().any(|h| {
                    piece
                        .first()
                        .is_none_or(|outer| outer.iter().all(|&p| h.past(p) >= 0.0))
                });
                if clear {
                    next.push(piece);
                    continue;
                }
                touched = true;
                let mut rest = Some(piece);
                for half in cut.0 {
                    let Some(r) = rest else { break };
                    next.extend(clip(&r, half.other_side()));
                    rest = clip(&r, half);
                }
            }
            pieces = next;
            if pieces.len() > MOST_PIECES {
                return Some(Vec::new());
            }
        }
        touched.then(|| pieces.iter().filter_map(shut).collect())
    }
}

/// A piece as a tile has it; None for one that's too thin to draw.
fn shut(piece: &Piece) -> Option<TileGeometry> {
    let mut rings = Vec::with_capacity(piece.len());
    for (i, ring) in piece.iter().enumerate() {
        let mut r: Vec<(i32, i32)> = ring
            .iter()
            .map(|p| (p.0.round() as i32, p.1.round() as i32))
            .collect();
        r.dedup();
        if r.len() > 1 && r.first() == r.last() {
            r.pop();
        }
        let double: i64 = r
            .iter()
            .zip(r.iter().cycle().skip(1))
            .map(|(a, b)| i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1))
            .sum();
        if r.len() < 3 || double == 0 {
            if i == 0 {
                return None;
            }
            continue;
        }
        r.extend(r.first().copied());
        rings.push(r);
    }
    Some(TileGeometry::Polygons(rings))
}

/// A chart set's outlines, each with its chart's own zoom, for [`Outlines::view`].
#[derive(Debug, Default)]
pub struct Outlines(Vec<Outline>);

#[derive(Debug)]
struct Outline {
    own_zoom: f64,
    /// The first zoom it's drawn at.
    first: u8,
    cover: Vec<Polygon>,
    bbox: [f64; 4],
}

/// What a view of the map shows enlarged.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Enlarged {
    /// How many times its own scale the chart in the middle is drawn at; None without one.
    pub times: Option<f64>,
    /// [`from`] of the most detailed chart in view, where a coarser one in view is enlarged: water
    /// whose "from" is lower fills in beside it. None with nothing to tell apart.
    pub finest: Option<u8>,
}

impl Outlines {
    /// Write a chart set's outlines into it: own zoom, first zoom and coverage of each chart.
    pub(crate) fn write<'a>(
        path: &Path,
        charts: impl Iterator<Item = (f64, u8, &'a [Polygon])>,
    ) -> Result<(), ObjectsError> {
        let mut db = Connection::open(path)?;
        db.execute_batch(
            "DROP TABLE IF EXISTS chart_outlines;
             CREATE TABLE chart_outlines (own_zoom REAL, first INTEGER, cover TEXT);",
        )?;
        let all = db.transaction()?;
        for (own_zoom, first, cover) in charts {
            let cover: Vec<Vec<Vec<[f64; 2]>>> = cover
                .iter()
                .map(|p| {
                    p.iter()
                        .map(|r| r.iter().map(|p| [p.lon, p.lat]).collect())
                        .collect()
                })
                .collect();
            all.prepare_cached("INSERT INTO chart_outlines VALUES (?1, ?2, ?3)")?
                .execute(params![
                    own_zoom,
                    first,
                    serde_json::json!(cover).to_string()
                ])?;
        }
        all.commit()?;
        Ok(())
    }

    pub fn read(path: &Path) -> Result<Outlines, ObjectsError> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut all = db.prepare("SELECT own_zoom, first, cover FROM chart_outlines")?;
        let rows = all.query_map([], |r| {
            Ok((
                r.get::<_, f64>(0)?,
                r.get::<_, u8>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (own_zoom, first, cover) = row?;
            let Ok(cover) = serde_json::from_str::<Vec<Vec<Vec<[f64; 2]>>>>(&cover) else {
                continue;
            };
            let cover: Vec<Polygon> = cover
                .into_iter()
                .map(|p| {
                    p.into_iter()
                        .map(|r| r.into_iter().map(|[lon, lat]| Pos { lon, lat }).collect())
                        .collect()
                })
                .collect();
            out.push(Outline {
                own_zoom,
                first,
                bbox: coverage::bbox(&cover),
                cover,
            });
        }
        Ok(Outlines(out))
    }

    /// A view of the map: its middle, its box [west, south, east, north] and its zoom. The box may
    /// go past 180 either way; charts end at the date line, so those beyond it are looked for a
    /// turn of the world further.
    pub fn view(&self, middle: Pos, view: [f64; 4], zoom: f64) -> Enlarged {
        let [w, s, e, n] = view;
        let corner = |lon, lat| Pos { lon, lat };
        let boxes = [0.0, -360.0, 360.0].map(|turn| {
            let (w, e) = (w + turn, e + turn);
            let shape: Polygon = vec![vec![
                corner(w, s),
                corner(w, n),
                corner(e, n),
                corner(e, s),
                corner(w, s),
            ]];
            ([w, s, e, n], shape)
        });
        let drawn = || self.0.iter().filter(|o| f64::from(o.first) <= zoom);
        let in_view: Vec<u8> = drawn()
            .filter(|o| {
                boxes.iter().any(|(b, shape)| {
                    coverage::boxes_meet(&o.bbox, b)
                        && o.cover.iter().any(|p| coverage::areas_overlap(p, shape))
                })
            })
            .map(|o| from(o.own_zoom))
            .collect();
        Enlarged {
            times: drawn()
                .filter(|o| {
                    coverage::box_has(&o.bbox, middle) && coverage::contains(&o.cover, middle)
                })
                .map(|o| o.own_zoom)
                .max_by(f64::total_cmp)
                .map(|own| (zoom - own).exp2()),
            finest: in_view
                .iter()
                .copied()
                .max()
                .filter(|max| in_view.iter().any(|f| f < max && f64::from(*f) <= zoom)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn pos(lon: f64, lat: f64) -> Pos {
        Pos { lon, lat }
    }

    fn boxed(w: f64, s: f64, e: f64, n: f64) -> Polygon {
        vec![vec![pos(w, s), pos(w, n), pos(e, n), pos(e, s), pos(w, s)]]
    }

    /// The tile of zoom 10 at 47.6 N, 122.4 W, and a place in it by its units.
    const ID: TileId = TileId {
        z: 10,
        x: 163,
        y: 357,
    };

    fn at(x: f64, y: f64) -> Pos {
        let world = f64::from(EXTENT) * 1024.0;
        let (x, y) = (
            (163.0 * f64::from(EXTENT) + x) / world,
            (357.0 * f64::from(EXTENT) + y) / world,
        );
        let lat = (std::f64::consts::PI * (1.0 - 2.0 * y)).sinh().atan();
        pos(x * 360.0 - 180.0, lat.to_degrees())
    }

    fn whole_tile() -> TileGeometry {
        TileGeometry::Polygons(vec![vec![
            (0, 0),
            (4096, 0),
            (4096, 4096),
            (0, 4096),
            (0, 0),
        ]])
    }

    fn inside(ring: &[P], (x, y): P) -> bool {
        let mut c = false;
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
                c = !c;
            }
        }
        c
    }

    /// How many of the pieces have the point.
    fn covering(pieces: &[TileGeometry], p: P) -> usize {
        pieces
            .iter()
            .filter(|g| {
                let TileGeometry::Polygons(rings) = g else {
                    return false;
                };
                let has = |r: &Vec<(i32, i32)>| {
                    let r: Vec<P> = r.iter().map(|p| (f64::from(p.0), f64::from(p.1))).collect();
                    inside(&r, p)
                };
                rings.iter().filter(|r| has(r)).count() % 2 == 1
            })
            .count()
    }

    fn distance(ring: &[P], p: P) -> f64 {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(&a, &b)| crate::tile::segment_distance(p, a, b))
            .fold(f64::MAX, f64::min)
    }

    #[test]
    fn a_chart_counts_as_enlarged_from_twice_its_scale() {
        // NOAA's harbor scale at Seattle: its own at zoom 14 of the map, twice that at 15.
        let natural = (559_082_264.0_f64 * 47.6_f64.to_radians().cos() / 12_000.0).log2();
        assert!((own_zoom(natural) - 14.0).abs() < 0.1);
        assert_eq!(from(own_zoom(natural)), 15);
    }

    #[test]
    fn no_chart_over_an_area_leaves_it_as_it_is() {
        let far = boxed(10.0, 10.0, 11.0, 11.0);
        let finer = Finer::new([(0, std::slice::from_ref(&far))].into_iter());
        assert_eq!(finer.left_of(ID, &whole_tile()), None);
        // Nor one that isn't drawn yet at this zoom.
        let here = boxed(-130.0, 40.0, -120.0, 50.0);
        let finer = Finer::new([(11, std::slice::from_ref(&here))].into_iter());
        assert_eq!(finer.left_of(ID, &whole_tile()), None);
        // Drawn, it takes all of it.
        let finer = Finer::new([(10, std::slice::from_ref(&here))].into_iter());
        assert_eq!(finer.left_of(ID, &whole_tile()), Some(vec![]));
    }

    #[test]
    fn an_awkward_outline_still_ends() {
        // A star of a thousand points, crossing itself everywhere.
        let star: Polygon = vec![
            (0..=1000)
                .map(|i| {
                    let turn = f64::from(i * 499 % 1000) / 1000.0 * std::f64::consts::TAU;
                    at(2048.0 + 2000.0 * turn.cos(), 2048.0 + 2000.0 * turn.sin())
                })
                .collect(),
        ];
        let finer = Finer::new([(0, std::slice::from_ref(&star))].into_iter());
        assert!(finer.left_of(ID, &whole_tile()).is_some());
    }

    #[test]
    fn a_view_says_how_much_its_middle_is_enlarged_and_what_is_in_it() {
        let outline = |own_zoom, first, cover: Polygon| Outline {
            own_zoom,
            first,
            bbox: coverage::bbox(std::slice::from_ref(&cover)),
            cover: vec![cover],
        };
        let all = Outlines(vec![
            outline(11.0, 6, boxed(-125.0, 47.0, -124.0, 48.0)),
            outline(14.0, 10, boxed(-124.2, 47.4, -124.1, 47.5)),
        ]);
        let view = |lon, lat, half: f64, zoom| {
            let b = [lon - half, lat - half, lon + half, lat + half];
            all.view(pos(lon, lat), b, zoom)
        };
        // At sea beside the harbor chart; then far from it; then on it.
        let beside = view(-124.25, 47.45, 0.1, 13.0);
        assert_eq!((beside.times, beside.finest), (Some(4.0), Some(15)));
        let away = view(-124.8, 47.8, 0.1, 13.0);
        assert_eq!((away.times, away.finest), (Some(4.0), None));
        let harbor = view(-124.15, 47.45, 0.01, 16.0);
        assert_eq!((harbor.times, harbor.finest), (Some(4.0), Some(15)));
        // Both in view, the coarser one not enlarged yet.
        assert_eq!(view(-124.15, 47.45, 0.5, 11.9).finest, None);
        assert_eq!(view(-124.15, 47.45, 0.5, 12.0).finest, Some(15));
        // No chart there.
        assert_eq!(view(-100.0, 47.45, 0.1, 9.0), Enlarged::default());
    }

    #[test]
    fn a_view_across_the_date_line_has_the_charts_on_both_sides() {
        let outline = |own_zoom, cover: Polygon| Outline {
            own_zoom,
            first: 6,
            bbox: coverage::bbox(std::slice::from_ref(&cover)),
            cover: vec![cover],
        };
        let (west, east) = (
            boxed(178.0, 50.0, 180.0, 53.0),
            boxed(-180.0, 50.0, -178.0, 53.0),
        );
        // The more detailed chart beyond the line, seen from either side, and from the line itself
        // (where no chart has the middle: it's on their edges).
        for (coarse, fine, middle) in [
            (&west, &east, 179.9),
            (&west, &east, 180.0),
            (&east, &west, -179.9),
            (&east, &west, -180.0),
        ] {
            let all = Outlines(vec![
                outline(8.0, coarse.clone()),
                outline(12.0, fine.clone()),
            ]);
            let b = [middle - 0.5, 51.0, middle + 0.5, 52.0];
            let seen = all.view(pos(middle, 51.5), b, 10.0);
            assert_eq!(seen.finest, Some(13), "{middle}");
            if middle.abs() < 180.0 {
                assert_eq!(seen.times, Some(4.0), "{middle}");
            }
        }
    }

    proptest! {
        /// Each point of a tile is in one piece, or in the charts cut out of it: with their
        /// outlines any shape round a middle, also overlapping, and a hole in the tile's area.
        #[test]
        fn what_is_left_is_what_the_charts_leave(
            charts in proptest::collection::vec(
                (0.0..4096.0, 0.0..4096.0, proptest::collection::vec(200.0..2500.0, 3..12)), 1..4),
            points in proptest::collection::vec((1.0..4095.0, 1.0..4095.0), 60),
        ) {
            let rings: Vec<Vec<P>> = charts.iter().map(|(x, y, reach)| {
                reach.iter().enumerate().map(|(i, r)| {
                    let turn = i as f64 / reach.len() as f64 * std::f64::consts::TAU;
                    (x + r * turn.cos(), y + r * turn.sin())
                }).collect()
            }).collect();
            let covers: Vec<Vec<Polygon>> = rings.iter().map(|r| {
                let mut ring: Vec<Pos> = r.iter().map(|&(x, y)| at(x, y)).collect();
                ring.extend(ring.first().copied());
                vec![vec![ring]]
            }).collect();
            let hole = [(1000, 1000), (1000, 1600), (1600, 1600), (1600, 1000)];
            let mut area = whole_tile();
            if let TileGeometry::Polygons(r) = &mut area {
                r.push(hole.iter().chain(&hole[..1]).copied().collect());
            }
            let finer = Finer::new(covers.iter().map(|c| (0, c.as_slice())));
            let left = finer.left_of(ID, &area).unwrap_or(vec![area]);
            let hole: Vec<P> = hole.iter().map(|p| (f64::from(p.0), f64::from(p.1))).collect();
            for p in points {
                // Beside an edge, rounding to whole units decides.
                if rings.iter().chain([&hole]).any(|r| distance(r, p) < 4.0) {
                    continue;
                }
                let wanted = !inside(&hole, p) && !rings.iter().any(|r| inside(r, p));
                let n = covering(&left, p);
                // Between two pieces rounding may leave a point in neither, or in both.
                if n != usize::from(wanted) {
                    let near = left.iter().any(|g| match g {
                        TileGeometry::Polygons(r) => r.iter().any(|r| {
                            let r: Vec<P> = r.iter().map(|p| (f64::from(p.0), f64::from(p.1))).collect();
                            distance(&r, p) < 2.0
                        }),
                        _ => false,
                    });
                    prop_assert!(near, "{p:?}: in {n} pieces, wanted {wanted}");
                }
            }
        }
    }
}
