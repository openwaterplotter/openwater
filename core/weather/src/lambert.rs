//! A Lambert conformal conic grid, as HRRR's (GRIB2 template 3.30): where a place falls on it,
//! where a grid point is, and how much its "up" is turned from true north there (HRRR gives its
//! winds along the grid's axes, not east and north).
//!
//! On a sphere, the usual formulas (Snyder, "Map Projections: A Working Manual", 1987, §15):
//! a cone touching or cutting the sphere at one or two standard parallels, unrolled flat. NCEP
//! uses a sphere of 6,371,229 m for its grids (code table 3.2, value 6).

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

/// A Lambert conformal conic grid: point (i, j) is `x0 + i * dx`, `y0 + j * dy` metres on the
/// projection.
#[derive(Debug, Clone, PartialEq)]
pub struct Lambert {
    /// The cone's constant (sin of the standard parallel, for one).
    pub n: f64,
    /// The sphere's radius times the cone's F: rho = rf / tan(pi/4 + lat/2)^n.
    pub rf: f64,
    /// The meridian that's straight up the grid (LoV), radians.
    pub lov: f64,
    /// The first grid point, metres on the projection, and the metres between points (signed:
    /// negative when the grid's rows or columns run the other way).
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
}

impl Lambert {
    /// From the grid's definition, all angles in degrees: the standard parallels, LoV, the
    /// first point, and the metres between points. None for nonsense (no cone, a parallel at a
    /// pole, a step of 0).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        radius_m: f64,
        latin1: f64,
        latin2: f64,
        lov: f64,
        first_lat: f64,
        first_lon: f64,
        dx: f64,
        dy: f64,
    ) -> Option<Lambert> {
        let finite = [radius_m, latin1, latin2, lov, first_lat, first_lon, dx, dy]
            .iter()
            .all(|v| v.is_finite());
        if !finite || radius_m <= 0.0 || dx == 0.0 || dy == 0.0 {
            return None;
        }
        let (p1, p2) = (latin1.to_radians(), latin2.to_radians());
        let t = |p: f64| (FRAC_PI_4 + p / 2.0).tan();
        let n = if (p1 - p2).abs() < 1e-10 {
            p1.sin()
        } else {
            (p1.cos() / p2.cos()).ln() / (t(p2) / t(p1)).ln()
        };
        if !n.is_finite() || n.abs() < 1e-6 || p1.cos().abs() < 1e-10 {
            return None;
        }
        let rf = radius_m * p1.cos() * t(p1).powf(n) / n;
        let mut g = Lambert {
            n,
            rf,
            lov: lov.to_radians(),
            x0: 0.0,
            y0: 0.0,
            dx,
            dy,
        };
        let (x0, y0) = g.xy(first_lat, first_lon)?;
        (g.x0, g.y0) = (x0, y0);
        Some(g)
    }

    /// Metres on the projection for a place; None at the cone's far pole.
    fn xy(&self, lat: f64, lon: f64) -> Option<(f64, f64)> {
        let t = (FRAC_PI_4 + lat.to_radians() / 2.0).tan();
        if !(t.is_finite() && t > 0.0) {
            return None;
        }
        let rho = self.rf / t.powf(self.n);
        let theta = self.n * wrap(lon.to_radians() - self.lov);
        let out = (rho * theta.sin(), -rho * theta.cos());
        (out.0.is_finite() && out.1.is_finite()).then_some(out)
    }

    /// Where a place falls on the grid, as fractional (i, j) (anywhere: the caller checks it's
    /// on the grid).
    pub fn ij(&self, lat: f64, lon: f64) -> Option<(f64, f64)> {
        let (x, y) = self.xy(lat, lon)?;
        Some(((x - self.x0) / self.dx, (y - self.y0) / self.dy))
    }

    /// Where grid point (fi, fj) is: (lat, lon) in degrees, longitude from -180 to 180.
    pub fn lat_lon(&self, fi: f64, fj: f64) -> Option<(f64, f64)> {
        let (x, y) = (self.x0 + fi * self.dx, self.y0 + fj * self.dy);
        let rho = self.n.signum() * x.hypot(y);
        if rho == 0.0 {
            return Some((90.0 * self.n.signum(), self.lov.to_degrees()));
        }
        let theta = if self.n > 0.0 {
            x.atan2(-y)
        } else {
            (-x).atan2(y)
        };
        let lat = 2.0 * (self.rf / rho).powf(1.0 / self.n).atan() - FRAC_PI_2;
        let lon = (self.lov + theta / self.n).to_degrees();
        let out = (lat.to_degrees(), (lon + 180.0).rem_euclid(360.0) - 180.0);
        (out.0.is_finite() && out.1.is_finite()).then_some(out)
    }

    /// How much the grid's "up" is turned from true north at a longitude, radians, clockwise:
    /// a wind along the grid's axes (u_g, v_g) is (cos a u_g + sin a v_g, -sin a u_g + cos a v_g)
    /// towards the east and the north.
    pub fn turn(&self, lon: f64) -> f64 {
        self.n * wrap(lon.to_radians() - self.lov)
    }
}

/// An angle from -pi to pi.
fn wrap(a: f64) -> f64 {
    (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HRRR's grid, as the sample's: tangent at 38.5 N, LoV 262.5 (97.5 W), 3 km.
    fn hrrr() -> Lambert {
        Lambert::new(
            6_371_229.0,
            38.5,
            38.5,
            262.5,
            46.847339,
            237.088123,
            3000.0,
            3000.0,
        )
        .unwrap()
    }

    #[test]
    fn places_and_grid_points_both_ways() {
        let g = hrrr();
        // The first point is (0, 0).
        let (i, j) = g.ij(46.847339, -122.911877).unwrap();
        assert!(i.abs() < 1e-6 && j.abs() < 1e-6, "{i} {j}");
        // The sample's next point along the row, and the end of the first row (as the grib
        // crate's own projection gives them).
        let (i, j) = g.ij(46.85460696195765, -122.87434003608836).unwrap();
        assert!((i - 1.0).abs() < 1e-3 && j.abs() < 1e-3, "{i} {j}");
        let (i, j) = g.ij(47.08155977137044, -121.66863528289547).unwrap();
        assert!((i - 33.0).abs() < 1e-3 && j.abs() < 1e-3, "{i} {j}");
        // The last point, (33, 42).
        let (i, j) = g.ij(48.16063328534193, -122.1030236481398).unwrap();
        assert!(
            (i - 33.0).abs() < 1e-3 && (j - 42.0).abs() < 1e-3,
            "{i} {j}"
        );
        // And back.
        let (lat, lon) = g.lat_lon(33.0, 42.0).unwrap();
        assert!((lat - 48.16063328534193).abs() < 1e-6 && (lon + 122.1030236481398).abs() < 1e-6);
        assert!(Lambert::new(6_371_229.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0).is_none());
    }

    #[test]
    fn the_grid_turns_from_north_away_from_lov() {
        let g = hrrr();
        // The grid's "up" at a point is the way to the point above it: its bearing there, from
        // the points themselves, is the turn.
        let (a_lat, a_lon) = g.lat_lon(10.0, 10.0).unwrap();
        let (b_lat, b_lon) = g.lat_lon(10.0, 11.0).unwrap();
        let (p1, p2, dl) = (
            a_lat.to_radians(),
            b_lat.to_radians(),
            (b_lon - a_lon).to_radians(),
        );
        let bearing =
            (dl.sin() * p2.cos()).atan2(p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos());
        assert!(
            (bearing - g.turn(a_lon)).abs() < 1e-3,
            "{bearing} {}",
            g.turn(a_lon)
        );
        // West of LoV (Puget Sound, 25 degrees west), turned anticlockwise.
        assert!(g.turn(-122.5) < -0.2);
        assert_eq!(g.turn(-97.5), 0.0);
    }
}
