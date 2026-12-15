//! Flat metres around a place, for the distances a tap, the look-ahead and route planning
//! measure: a few metres to a couple of hundred kilometres, where the Earth's curve doesn't
//! matter (one copy, with one Earth). x is east, y north. Longitudes aren't wrapped
//! across the 180° meridian (open question Q25).

use units::METRES_PER_DEGREE;

use crate::Pos;

/// Flat metres around `origin`.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    origin: Pos,
    /// A degree of longitude is this much of a degree of latitude; never quite 0, so a place
    /// at a pole still comes back.
    cos: f64,
}

impl Frame {
    pub fn new(origin: Pos) -> Frame {
        Frame {
            origin,
            cos: origin.lat.to_radians().cos().max(0.01),
        }
    }

    /// Where `p` is: metres east and north of the origin.
    pub fn xy(&self, p: Pos) -> (f64, f64) {
        (
            (p.lon - self.origin.lon) * METRES_PER_DEGREE * self.cos,
            (p.lat - self.origin.lat) * METRES_PER_DEGREE,
        )
    }

    /// The place `x` metres east and `y` north of the origin.
    pub fn pos(&self, (x, y): (f64, f64)) -> Pos {
        Pos {
            lon: self.origin.lon + x / (METRES_PER_DEGREE * self.cos),
            lat: self.origin.lat + y / METRES_PER_DEGREE,
        }
    }

    /// Degrees of latitude and of longitude in `m` metres here: a box's half sizes.
    pub fn degrees(&self, m: f64) -> (f64, f64) {
        let dlat = m / METRES_PER_DEGREE;
        (dlat, dlat / self.cos)
    }
}

/// Metres from `p` to the segment a-b (all flat metres).
pub fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let f = Frame::new(Pos {
            lon: -122.4,
            lat: 47.6,
        });
        let p = f.pos((1000.0, -250.0));
        let (x, y) = f.xy(p);
        assert!((x - 1000.0).abs() < 1e-6 && (y + 250.0).abs() < 1e-6);
        // A minute of latitude is a nautical mile.
        assert!(
            (f.xy(Pos {
                lat: 47.6 + 1.0 / 60.0,
                ..p
            })
            .1 - 1852.0)
                .abs()
                < 1e-6
        );
        assert_eq!(segment_distance((0.0, 5.0), (-1.0, 0.0), (1.0, 0.0)), 5.0);
        assert_eq!(segment_distance((3.0, 4.0), (0.0, 0.0), (0.0, 0.0)), 5.0);
    }
}
