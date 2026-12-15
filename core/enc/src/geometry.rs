//! Builds feature geometry from S-57's shared vectors (S-57 Part 3, section 4).
//!
//! Features don't store coordinates. A point feature points at a node; a line feature at a
//! list of edges; an area feature at the edges around it, each with a direction and a
//! usage (outer boundary or hole). Edges are shared: the edge between a depth area and the
//! next one is stored once. Here the edges are chained back into lines and closed rings.
//! Matching is done on the stored integers, so joins are exact.

use crate::s57::{Dataset, FeatureRecord, Params, RCNM_EDGE, SpatialPointer, Vector};

/// Longitude and latitude in degrees (WGS-84).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pos {
    pub lon: f64,
    pub lat: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Geometry {
    /// No geometry (meta features such as some M_ objects without spatial pointers).
    None,
    Point(Pos),
    /// Depth soundings: positions with depths in metres (positive = below the datum).
    Soundings(Vec<(Pos, f64)>),
    /// One or more polylines.
    Lines(Vec<Vec<Pos>>),
    /// Rings of one area: the first is the outer boundary, the rest are holes. Each ring
    /// is closed (first point = last point).
    Area(Vec<Vec<Pos>>),
}

type Raw = (i32, i32); // (y, x) as stored

pub fn build(feature: &FeatureRecord, ds: &Dataset, params: &Params) -> Geometry {
    let to_pos = |&(y, x): &Raw| Pos {
        lon: f64::from(x) / params.comf,
        lat: f64::from(y) / params.comf,
    };
    match feature.prim {
        1 => point(feature, ds, params),
        2 => {
            let lines: Vec<Vec<Pos>> = chain_lines(edges(feature, ds))
                .iter()
                .map(|l| l.iter().map(to_pos).collect())
                .collect();
            if lines.is_empty() {
                Geometry::None
            } else {
                Geometry::Lines(lines)
            }
        }
        3 => {
            let rings: Vec<Vec<Pos>> = chain_rings(edges(feature, ds))
                .iter()
                .map(|r| r.iter().map(to_pos).collect())
                .collect();
            if rings.is_empty() {
                Geometry::None
            } else {
                Geometry::Area(rings)
            }
        }
        _ => Geometry::None,
    }
}

fn point(feature: &FeatureRecord, ds: &Dataset, params: &Params) -> Geometry {
    let Some(v) = feature
        .spatial
        .first()
        .and_then(|p| ds.vectors.get(&p.name))
    else {
        return Geometry::None;
    };
    let pos = |y: i32, x: i32| Pos {
        lon: f64::from(x) / params.comf,
        lat: f64::from(y) / params.comf,
    };
    if !v.points3.is_empty() {
        return Geometry::Soundings(
            v.points3
                .iter()
                .map(|&(y, x, z)| (pos(y, x), f64::from(z) / params.somf))
                .collect(),
        );
    }
    match v.points.first() {
        Some(&(y, x)) => Geometry::Point(pos(y, x)),
        None => Geometry::None,
    }
}

/// The coordinates of each edge a feature uses, in the direction the feature uses it.
/// The edge's own points are its interior; its begin and end nodes come from VRPT.
fn edges(feature: &FeatureRecord, ds: &Dataset) -> Vec<Vec<Raw>> {
    feature
        .spatial
        .iter()
        .filter(|p| p.name.0 == RCNM_EDGE)
        .filter_map(|p| edge_coords(p, ds))
        .collect()
}

fn edge_coords(p: &SpatialPointer, ds: &Dataset) -> Option<Vec<Raw>> {
    let edge = ds.vectors.get(&p.name)?;
    let node = |topi: u8| -> Option<Raw> {
        let ptr = edge.pointers.iter().find(|ptr| ptr.topi == topi)?;
        node_point(ds.vectors.get(&ptr.name)?)
    };
    let mut coords = Vec::with_capacity(edge.points.len().saturating_add(2));
    coords.push(node(1)?);
    coords.extend_from_slice(&edge.points);
    coords.push(node(2)?);
    if p.ornt == 2 {
        coords.reverse();
    }
    Some(coords)
}

fn node_point(v: &Vector) -> Option<Raw> {
    v.points.first().copied()
}

/// Join edges that follow on from each other into polylines.
fn chain_lines(edges: Vec<Vec<Raw>>) -> Vec<Vec<Raw>> {
    let mut lines: Vec<Vec<Raw>> = Vec::new();
    for edge in edges {
        match lines.last_mut() {
            Some(line) if line.last() == edge.first() => line.extend(edge.into_iter().skip(1)),
            _ => lines.push(edge),
        }
    }
    lines
}

/// Chain an area's edges into closed rings. S-57 lists the outer boundary's edges first,
/// so the first ring is the outer one. Edges are matched end-to-start; a reversed match is
/// accepted too, since producers don't all get orientation right.
///
/// The search for the next edge looks from the end of what's left, where the edge listed next
/// sits: over 307 NOAA cells it took 3 steps an edge on average, 82 ms of the 2.1 s their
/// reading took. An index of the edges by their ends isn't worth it.
fn chain_rings(mut pieces: Vec<Vec<Raw>>) -> Vec<Vec<Raw>> {
    pieces.reverse(); // so pop() takes them in their original order
    let mut rings = Vec::new();
    while let Some(mut ring) = pieces.pop() {
        loop {
            if ring.len() >= 4 && ring.first() == ring.last() {
                break;
            }
            let Some(&end) = ring.last() else { break };
            if let Some(i) = pieces.iter().rposition(|p| p.first() == Some(&end)) {
                let next = pieces.remove(i);
                ring.extend(next.into_iter().skip(1));
            } else if let Some(i) = pieces.iter().rposition(|p| p.last() == Some(&end)) {
                let next = pieces.remove(i);
                ring.extend(next.into_iter().rev().skip(1));
            } else {
                // Couldn't close it from the edges given: close it straight.
                if let Some(&start) = ring.first() {
                    ring.push(start);
                }
                break;
            }
        }
        if ring.len() >= 4 {
            rings.push(ring);
        }
    }
    rings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_from_edges_in_any_direction() {
        // A square from three edges: (0,0)->(0,1)->(1,1), then (1,1)->(1,0) given
        // backwards, then (1,0)->(0,0).
        let edges = vec![
            vec![(0, 0), (0, 1), (1, 1)],
            vec![(1, 0), (1, 1)],
            vec![(1, 0), (0, 0)],
        ];
        let rings = chain_rings(edges);
        assert_eq!(rings, vec![vec![(0, 0), (0, 1), (1, 1), (1, 0), (0, 0)]]);
    }

    #[test]
    fn outer_ring_then_hole() {
        let outer = vec![vec![(0, 0), (0, 10), (10, 10), (10, 0), (0, 0)]];
        let hole = vec![vec![(2, 2), (2, 3), (3, 3), (2, 2)]];
        let rings = chain_rings([outer, hole].concat());
        assert_eq!(rings.len(), 2);
        assert_eq!(rings[1][0], (2, 2));
    }

    #[test]
    fn a_ring_the_edges_cant_close_is_closed_straight() {
        let rings = chain_rings(vec![vec![(0, 0), (0, 5)], vec![(0, 5), (5, 5)]]);
        assert_eq!(rings, vec![vec![(0, 0), (0, 5), (5, 5), (0, 0)]]);
        // Too few points for an area: dropped, the next ring still read.
        let rings = chain_rings(vec![vec![(0, 0), (0, 5)], vec![(9, 9), (9, 8), (8, 8)]]);
        assert_eq!(rings, vec![vec![(9, 9), (9, 8), (8, 8), (9, 9)]]);
        assert!(chain_rings(Vec::new()).is_empty());
    }

    #[test]
    fn a_ring_of_many_edges_listed_out_of_order() {
        // 4000 one-step edges round a square, listed last first so each search goes the
        // whole way: every edge is used once and the ring closes where it began.
        let side = 1000;
        let mut corners = Vec::new();
        corners.extend((0..side).map(|i| (0, i)));
        corners.extend((0..side).map(|i| (i, side)));
        corners.extend((0..side).map(|i| (side, side - i)));
        corners.extend((0..side).map(|i| (side - i, 0)));
        let mut edges: Vec<Vec<Raw>> = (0..corners.len())
            .map(|i| vec![corners[i], corners[(i + 1) % corners.len()]])
            .collect();
        edges[1..].reverse();
        let rings = chain_rings(edges);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), corners.len() + 1);
        assert_eq!(rings[0].first(), rings[0].last());
    }

    #[test]
    fn lines_join_where_edges_meet() {
        let lines = chain_lines(vec![
            vec![(0, 0), (1, 1)],
            vec![(1, 1), (2, 2)],
            vec![(5, 5), (6, 6)],
        ]);
        assert_eq!(
            lines,
            vec![vec![(0, 0), (1, 1), (2, 2)], vec![(5, 5), (6, 6)]]
        );
    }
}
