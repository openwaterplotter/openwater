//! Where a cell has data (its M_COVR objects with CATCOV=1), and the geometry needed to
//! hide a coarser cell's points and lines where a more detailed cell takes over
//! (FR-CHT-002: best scale, no duplicates, no gaps).

use crate::{Cell, Geometry, Pos};

/// A polygon: outer ring first, then holes. Rings are closed.
pub type Polygon = Vec<Vec<Pos>>;

/// The cell's data coverage: M_COVR areas with CATCOV = 1 ("coverage available").
pub fn of_cell(cell: &Cell) -> Vec<Polygon> {
    cell.features
        .iter()
        .filter(|f| f.class == Some("M_COVR") && f.attr("CATCOV").map(str::trim) == Some("1"))
        .filter_map(|f| match &f.geometry {
            Geometry::Area(rings) => Some(rings.clone()),
            _ => None,
        })
        .collect()
}

/// [west, south, east, north] around the polygons; an empty box (west > east) for none.
/// A cheap test before the exact ones: nothing outside it can be inside the polygons or cross
/// their edges.
pub fn bbox(polygons: &[Polygon]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in polygons.iter().flatten().flatten() {
        b = [
            b[0].min(p.lon),
            b[1].min(p.lat),
            b[2].max(p.lon),
            b[3].max(p.lat),
        ];
    }
    b
}

/// Is `p` in the box (its edges count)?
pub fn box_has(b: &[f64; 4], p: Pos) -> bool {
    b[0] <= p.lon && p.lon <= b[2] && b[1] <= p.lat && p.lat <= b[3]
}

/// Do the two boxes touch or overlap?
pub fn boxes_meet(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Is `p` inside any of the polygons (inside the outer ring, not in a hole)?
pub fn contains(polygons: &[Polygon], p: Pos) -> bool {
    polygons.iter().any(|poly| in_area(poly, p))
}

/// Is `p` inside the area `rings` (outer ring first, then holes)?
pub fn in_area(rings: &[Vec<Pos>], p: Pos) -> bool {
    let mut rings = rings.iter();
    rings.next().is_some_and(|outer| in_ring(outer, p)) && !rings.any(|hole| in_ring(hole, p))
}

/// A point inside an area (outer ring first, then holes) to put its name on: the middle of
/// its outline if that's inside, else the middle of the widest stretch of it along the
/// latitude through the middle (a bay's middle can be on land). None for an empty area.
pub fn label_point(rings: &[Vec<Pos>]) -> Option<Pos> {
    let outer = rings.first()?;
    let (mut w, mut s, mut e, mut n) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in outer {
        (w, s, e, n) = (w.min(p.lon), s.min(p.lat), e.max(p.lon), n.max(p.lat));
    }
    if w > e {
        return None;
    }
    let middle = Pos {
        lon: (w + e) / 2.0,
        lat: (s + n) / 2.0,
    };
    if in_area(rings, middle) {
        return Some(middle);
    }
    // The widest inside stretch on a few latitudes, middle one first.
    let mut best: Option<(f64, Pos)> = None;
    for k in [0.5, 0.35, 0.65, 0.2, 0.8] {
        let lat = s + (n - s) * k;
        let mut xs: Vec<f64> = rings
            .iter()
            .flat_map(|r| r.windows(2))
            .filter_map(|pair| match pair {
                [a, b] if (a.lat > lat) != (b.lat > lat) => {
                    Some(a.lon + (lat - a.lat) / (b.lat - a.lat) * (b.lon - a.lon))
                }
                _ => None,
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        // The crossings in pairs (into, out of the area); a lone last one is left out.
        for [a, b] in xs.as_chunks::<2>().0 {
            let width = b - a;
            if best.is_none_or(|(w, _)| width > w) {
                best = Some((
                    width,
                    Pos {
                        lon: (a + b) / 2.0,
                        lat,
                    },
                ));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Ray casting.
fn in_ring(ring: &[Pos], p: Pos) -> bool {
    let mut c = false;
    for w in ring.windows(2) {
        let [a, b] = w else { continue };
        if (a.lat > p.lat) != (b.lat > p.lat)
            && p.lon < (b.lon - a.lon) * (p.lat - a.lat) / (b.lat - a.lat) + a.lon
        {
            c = !c;
        }
    }
    c
}

/// Do two areas (outer ring first, then holes) overlap? Looked at by their middles, their corners
/// and where their edges cross.
pub fn areas_overlap(a: &Polygon, b: &Polygon) -> bool {
    let one = std::slice::from_ref::<Polygon>;
    if !boxes_meet(&bbox(one(a)), &bbox(one(b))) {
        return false;
    }
    let reaches_into = |a: &Polygon, b: &Polygon| {
        label_point(a).is_some_and(|p| in_area(b, p)) || a.iter().flatten().any(|p| in_area(b, *p))
    };
    let edges = |rings: &Polygon| -> Vec<(Pos, Pos)> {
        rings
            .iter()
            .flat_map(|ring| ring.windows(2))
            .filter_map(|w| match w {
                [c, d] => Some((*c, *d)),
                _ => None,
            })
            .collect()
    };
    reaches_into(a, b) || reaches_into(b, a) || {
        let others = edges(b);
        edges(a).iter().any(|(p, q)| {
            others
                .iter()
                .any(|(c, d)| crossing(*p, *q, *c, *d).is_some())
        })
    }
}

/// Does the segment from `a` to `b` run along the polygons' edges? An area that goes on in the
/// next chart is cut there. Its ends and its middle are looked at, to within about 0.1 m: a
/// chord between two places on the edge isn't along it.
pub fn along_edge(polygons: &[Polygon], a: Pos, b: Pos) -> bool {
    let on_edge = |p: Pos| {
        polygons
            .iter()
            .flatten()
            .flat_map(|ring| ring.windows(2))
            .any(|w| matches!(w, [c, d] if on_segment(p, *c, *d)))
    };
    let middle = Pos {
        lon: (a.lon + b.lon) / 2.0,
        lat: (a.lat + b.lat) / 2.0,
    };
    on_edge(a) && on_edge(b) && on_edge(middle)
}

/// Is `p` on the segment from `c` to `d`, to within a millionth of a degree?
fn on_segment(p: Pos, c: Pos, d: Pos) -> bool {
    let (sx, sy) = (d.lon - c.lon, d.lat - c.lat);
    let length2 = sx * sx + sy * sy;
    let t = if length2 > 0.0 {
        (((p.lon - c.lon) * sx + (p.lat - c.lat) * sy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (c.lon + t * sx - p.lon).hypot(c.lat + t * sy - p.lat) < 1e-6
}

/// Split a polyline where it crosses the polygons' boundaries. Returns the pieces inside
/// and the pieces outside; together they are the whole line, cut exactly at the crossings.
pub fn split_line(line: &[Pos], polygons: &[Polygon]) -> (Vec<Vec<Pos>>, Vec<Vec<Pos>>) {
    let edges: Vec<(Pos, Pos)> = polygons
        .iter()
        .flatten()
        .flat_map(|ring| {
            ring.windows(2).filter_map(|w| match w {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
        })
        .collect();

    // Cut every segment at its crossings with polygon edges.
    let mut points: Vec<Pos> = Vec::with_capacity(line.len());
    for w in line.windows(2) {
        let [a, b] = w else { continue };
        if points.is_empty() {
            points.push(*a);
        }
        let mut cuts: Vec<f64> = edges
            .iter()
            .filter_map(|&(c, d)| crossing(*a, *b, c, d))
            .collect();
        cuts.sort_by(f64::total_cmp);
        for t in cuts {
            points.push(Pos {
                lon: a.lon + t * (b.lon - a.lon),
                lat: a.lat + t * (b.lat - a.lat),
            });
        }
        points.push(*b);
    }

    // Group consecutive points by whether the segment between them is inside.
    let (mut inside, mut outside) = (Vec::new(), Vec::new());
    let mut current: Vec<Pos> = Vec::new();
    let mut current_in = None;
    for w in points.windows(2) {
        let [a, b] = w else { continue };
        let mid = Pos {
            lon: (a.lon + b.lon) / 2.0,
            lat: (a.lat + b.lat) / 2.0,
        };
        let is_in = contains(polygons, mid);
        if current_in != Some(is_in) {
            if current.len() >= 2 {
                let piece = std::mem::take(&mut current);
                if current_in == Some(true) {
                    inside.push(piece)
                } else {
                    outside.push(piece)
                }
            }
            current = vec![*a];
            current_in = Some(is_in);
        }
        current.push(*b);
    }
    if current.len() >= 2 {
        if current_in == Some(true) {
            inside.push(current)
        } else {
            outside.push(current)
        }
    }
    (inside, outside)
}

/// Where segment a-b crosses segment c-d, as a fraction 0 < t < 1 along a-b.
fn crossing(a: Pos, b: Pos, c: Pos, d: Pos) -> Option<f64> {
    let (rx, ry) = (b.lon - a.lon, b.lat - a.lat);
    let (sx, sy) = (d.lon - c.lon, d.lat - c.lat);
    let denom = rx * sy - ry * sx;
    if denom == 0.0 {
        return None; // parallel
    }
    let t = ((c.lon - a.lon) * sy - (c.lat - a.lat) * sx) / denom;
    let u = ((c.lon - a.lon) * ry - (c.lat - a.lat) * rx) / denom;
    (t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&u)).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_along_the_chart_s_own_is_a_cut() {
        let p = |lon: f64, lat: f64| Pos { lon, lat };
        let chart = vec![vec![vec![
            p(0.0, 0.0),
            p(1.0, 0.0),
            p(1.0, 1.0),
            p(0.0, 1.0),
            p(0.0, 0.0),
        ]]];
        assert!(along_edge(&chart, p(1.0, 0.2), p(1.0, 0.7)));
        // Between two sides, from the edge inward, and north-south inside the chart.
        assert!(!along_edge(&chart, p(1.0, 0.2), p(0.7, 1.0)));
        assert!(!along_edge(&chart, p(1.0, 0.2), p(0.5, 0.2)));
        assert!(!along_edge(&chart, p(0.5, 0.2), p(0.5, 0.7)));
        assert!(!along_edge(&[], p(1.0, 0.2), p(1.0, 0.7)));
    }

    #[test]
    fn areas_overlap_only_where_they_share_water() {
        let area = |w: f64, s: f64, e: f64, n: f64| -> Polygon {
            let p = |lon: f64, lat: f64| Pos { lon, lat };
            vec![vec![p(w, s), p(e, s), p(e, n), p(w, n), p(w, s)]]
        };
        let a = area(0.0, 0.0, 10.0, 10.0);
        assert!(areas_overlap(&a, &a));
        // One corner in, one inside the other, and a cross (no corner in either).
        assert!(areas_overlap(&a, &area(8.0, 8.0, 12.0, 12.0)));
        assert!(areas_overlap(&a, &area(4.0, 4.0, 5.0, 5.0)));
        assert!(areas_overlap(&area(4.0, 4.0, 5.0, 5.0), &a));
        assert!(areas_overlap(&a, &area(-5.0, 1.0, 15.0, 2.0)));
        assert!(!areas_overlap(&a, &area(11.0, 0.0, 20.0, 10.0)));
        // Boxes that overlap aren't enough: a triangle with the other in its empty corner.
        let p = |lon: f64, lat: f64| Pos { lon, lat };
        let triangle = vec![vec![p(0.0, 0.0), p(10.0, 0.0), p(0.0, 10.0), p(0.0, 0.0)]];
        assert!(!areas_overlap(&triangle, &area(8.0, 8.0, 9.0, 9.0)));
    }

    #[test]
    fn names_go_inside_their_area() {
        let p = |lon: f64, lat: f64| Pos { lon, lat };
        // A "U"-shaped bay: its middle is on the land between the arms.
        let bay = vec![vec![
            p(0.0, 0.0),
            p(3.0, 0.0),
            p(3.0, 3.0),
            p(2.0, 3.0),
            p(2.0, 1.0),
            p(1.0, 1.0),
            p(1.0, 3.0),
            p(0.0, 3.0),
            p(0.0, 0.0),
        ]];
        let at = label_point(&bay).unwrap();
        assert!(contains(std::slice::from_ref(&bay), at), "{at:?}");
        // A square: its middle.
        let square = vec![vec![
            p(0.0, 0.0),
            p(2.0, 0.0),
            p(2.0, 2.0),
            p(0.0, 2.0),
            p(0.0, 0.0),
        ]];
        assert_eq!(label_point(&square), Some(p(1.0, 1.0)));
        assert_eq!(label_point(&[]), None);
    }

    fn p(lon: f64, lat: f64) -> Pos {
        Pos { lon, lat }
    }

    fn square(w: f64, s: f64, e: f64, n: f64) -> Vec<Pos> {
        vec![p(w, s), p(e, s), p(e, n), p(w, n), p(w, s)]
    }

    #[test]
    fn boxes_rule_out_what_is_far_away() {
        let polys = vec![vec![square(2.0, 2.0, 4.0, 4.0)]];
        let b = bbox(&polys);
        assert_eq!(b, [2.0, 2.0, 4.0, 4.0]);
        assert!(box_has(&b, p(3.0, 3.0)) && box_has(&b, p(2.0, 4.0)));
        assert!(!box_has(&b, p(1.9, 3.0)));
        assert!(boxes_meet(&b, &[4.0, 0.0, 6.0, 2.0]));
        assert!(!boxes_meet(&b, &[4.1, 0.0, 6.0, 5.0]));
        // No polygons: a box nothing is in and nothing meets.
        let none = bbox(&[]);
        assert!(!box_has(&none, p(0.0, 0.0)) && !boxes_meet(&none, &[-1.0, -1.0, 1.0, 1.0]));
    }

    #[test]
    fn holes_are_outside() {
        let poly = vec![square(0.0, 0.0, 10.0, 10.0), square(4.0, 4.0, 6.0, 6.0)];
        assert!(contains(std::slice::from_ref(&poly), p(1.0, 1.0)));
        assert!(!contains(std::slice::from_ref(&poly), p(5.0, 5.0)));
        assert!(!contains(&[poly], p(11.0, 1.0)));
    }

    #[test]
    fn a_line_through_a_square_is_cut_at_its_edges() {
        let polys = vec![vec![square(2.0, -1.0, 4.0, 1.0)]];
        let (inside, outside) = split_line(&[p(0.0, 0.0), p(6.0, 0.0)], &polys);
        assert_eq!(inside, vec![vec![p(2.0, 0.0), p(4.0, 0.0)]]);
        assert_eq!(
            outside,
            vec![
                vec![p(0.0, 0.0), p(2.0, 0.0)],
                vec![p(4.0, 0.0), p(6.0, 0.0)]
            ]
        );
    }

    #[test]
    fn lines_entirely_inside_or_outside_stay_whole() {
        let polys = vec![vec![square(0.0, 0.0, 10.0, 10.0)]];
        let line = [p(1.0, 1.0), p(2.0, 2.0), p(3.0, 1.0)];
        assert_eq!(split_line(&line, &polys), (vec![line.to_vec()], vec![]));
        let far = [p(20.0, 1.0), p(22.0, 2.0)];
        assert_eq!(split_line(&far, &polys), (vec![], vec![far.to_vec()]));
    }
}
