//! The area the user wants charts for (FR-ACQ-013): a box, by default about 25 nm across
//! around the boat, that the chart manager's handles can grow or shrink.

/// Longitude and latitude in degrees (WGS-84).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pos {
    pub lon: f64,
    pub lat: f64,
}

/// A lat/lon box, west < east. A box across the 180° meridian isn't supported: NOAA
/// charts the western Aleutians (172° E to 180°), so a boat there can't yet ask for the
/// charts on both sides of it. Planning (`enc::plan::bounds`) refuses a route across it as
/// too far. Open question Q25.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// The default area size: 25 nm across.
pub const DEFAULT_SIZE_NM: f64 = 25.0;

impl Area {
    /// A square box `size_nm` across, centred on `centre`. A minute of latitude is a
    /// nautical mile; a minute of longitude shrinks with the cosine of the latitude.
    pub fn around(centre: Pos, size_nm: f64) -> Area {
        let half_lat = size_nm / 2.0 / 60.0;
        let half_lon = half_lat / centre.lat.to_radians().cos().max(0.01);
        Area {
            west: centre.lon - half_lon,
            south: (centre.lat - half_lat).max(-90.0),
            east: centre.lon + half_lon,
            north: (centre.lat + half_lat).min(90.0),
        }
    }

    pub fn contains(&self, p: Pos) -> bool {
        p.lon >= self.west && p.lon <= self.east && p.lat >= self.south && p.lat <= self.north
    }

    /// Does this box overlap a closed ring (e.g. a chart's coverage outline)?
    pub fn overlaps(&self, ring: &[Pos]) -> bool {
        let Some((lo, hi)) = bounds(ring) else {
            return false;
        };
        // Quick reject: bounding boxes apart.
        if hi.lon < self.west || lo.lon > self.east || hi.lat < self.south || lo.lat > self.north {
            return false;
        }
        // A ring corner inside the box, or a box corner inside the ring...
        if ring.iter().any(|&p| self.contains(p)) || self.corners().iter().any(|&c| inside(ring, c))
        {
            return true;
        }
        // ...or edges crossing (a thin cell passing straight through the box).
        let corners = self.corners();
        let box_edges = [
            (corners[0], corners[1]),
            (corners[1], corners[2]),
            (corners[2], corners[3]),
            (corners[3], corners[0]),
        ];
        ring.windows(2).any(|w| match w {
            [a, b] => box_edges.iter().any(|&(c, d)| segments_cross(*a, *b, c, d)),
            _ => false,
        })
    }

    fn corners(&self) -> [Pos; 4] {
        [
            Pos {
                lon: self.west,
                lat: self.south,
            },
            Pos {
                lon: self.east,
                lat: self.south,
            },
            Pos {
                lon: self.east,
                lat: self.north,
            },
            Pos {
                lon: self.west,
                lat: self.north,
            },
        ]
    }
}

fn bounds(ring: &[Pos]) -> Option<(Pos, Pos)> {
    let first = *ring.first()?;
    Some(ring.iter().fold((first, first), |(lo, hi), p| {
        (
            Pos {
                lon: lo.lon.min(p.lon),
                lat: lo.lat.min(p.lat),
            },
            Pos {
                lon: hi.lon.max(p.lon),
                lat: hi.lat.max(p.lat),
            },
        )
    }))
}

/// Point in polygon (ray casting).
pub(crate) fn inside(ring: &[Pos], p: Pos) -> bool {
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

fn segments_cross(a: Pos, b: Pos, c: Pos, d: Pos) -> bool {
    let orient = |p: Pos, q: Pos, r: Pos| {
        (q.lon - p.lon) * (r.lat - p.lat) - (q.lat - p.lat) * (r.lon - p.lon)
    };
    let (d1, d2) = (orient(c, d, a), orient(c, d, b));
    let (d3, d4) = (orient(a, b, c), orient(a, b, d));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(w: f64, s: f64, e: f64, n: f64) -> Vec<Pos> {
        vec![
            Pos { lon: w, lat: s },
            Pos { lon: e, lat: s },
            Pos { lon: e, lat: n },
            Pos { lon: w, lat: n },
            Pos { lon: w, lat: s },
        ]
    }

    #[test]
    fn default_area_is_25_nm_across() {
        let a = Area::around(
            Pos {
                lon: -122.41,
                lat: 47.68,
            },
            DEFAULT_SIZE_NM,
        );
        assert!(((a.north - a.south) * 60.0 - 25.0).abs() < 1e-9);
        // At 47.68°N a degree of longitude is about 0.673 of a degree of latitude.
        let width_nm = (a.east - a.west) * 60.0 * 47.68f64.to_radians().cos();
        assert!((width_nm - 25.0).abs() < 1e-9);
    }

    #[test]
    fn overlap_cases() {
        let a = Area {
            west: 0.0,
            south: 0.0,
            east: 1.0,
            north: 1.0,
        };
        assert!(a.overlaps(&square(0.5, 0.5, 2.0, 2.0))); // corner inside
        assert!(a.overlaps(&square(-1.0, -1.0, 2.0, 2.0))); // box inside the ring
        assert!(a.overlaps(&square(-1.0, 0.4, 2.0, 0.6))); // thin strip straight through
        assert!(!a.overlaps(&square(2.0, 2.0, 3.0, 3.0))); // apart
        // An L-shaped ring whose bounding box overlaps but whose shape doesn't.
        let l = vec![
            Pos {
                lon: 1.5,
                lat: -1.0,
            },
            Pos {
                lon: 3.0,
                lat: -1.0,
            },
            Pos { lon: 3.0, lat: 3.0 },
            Pos {
                lon: -1.0,
                lat: 3.0,
            },
            Pos {
                lon: -1.0,
                lat: 1.5,
            },
            Pos { lon: 1.5, lat: 1.5 },
            Pos {
                lon: 1.5,
                lat: -1.0,
            },
        ];
        assert!(!a.overlaps(&l));
    }
}
