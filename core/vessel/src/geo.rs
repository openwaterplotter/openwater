//! Geodesy for own-ship drawing and other craft: great circles on [`latlon`]'s sphere, rhumb
//! lines for lines drawn on the chart, and CPA/TCPA on a flat patch around the boat.

use nmea0183::LatLon;
use units::METRES_PER_DEGREE;

/// The point `distance_nm` from `from` along the initial bearing `bearing_deg` (true),
/// following a great circle.
pub fn destination(from: LatLon, bearing_deg: f64, distance_nm: f64) -> LatLon {
    latlon::destination(from, bearing_deg, distance_nm * units::METRES_PER_NM)
}

/// The distance in metres and the initial true bearing in degrees (0-360) from `a` to `b`,
/// along a great circle: right across the antimeridian too.
pub fn distance_bearing(a: LatLon, b: LatLon) -> (f64, f64) {
    latlon::distance_bearing(a, b)
}

/// Web Mercator's latitude limit: a chart shows nothing beyond it.
const MAX_LAT_DEG: f64 = 85.05;

/// The far end of a line `distance_nm` long from `from` at a constant bearing (a rhumb line):
/// what a straight line on a Mercator chart is, so the drawn line keeps its true bearing all
/// the way. Used for heading and course lines that run off the screen. The line stops at the
/// chart's latitude limit and at half the world east or west, and the longitude isn't wrapped,
/// so the map draws it straight across the date line.
pub fn rhumb_far(from: LatLon, bearing_deg: f64, distance_nm: f64) -> LatLon {
    let mercator = |lat: f64| (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln();
    let (lat1, lon1) = (from.lat.to_radians(), from.lon.to_radians());
    let bearing = bearing_deg.to_radians();
    let max_lat = MAX_LAT_DEG.to_radians();
    let end = |d: f64| {
        let lat2 = (lat1 + d * bearing.cos()).clamp(-max_lat, max_lat);
        let dlon = if bearing.cos().abs() > 1e-9 {
            bearing.tan() * (mercator(lat2) - mercator(lat1))
        } else {
            d * bearing.sin() / lat1.cos().max(1e-9)
        };
        (lat2, dlon)
    };
    let mut d = distance_nm * units::METRES_PER_NM / latlon::EARTH_RADIUS_M;
    let (mut lat2, mut dlon) = end(d);
    // Nearly east or west near the latitude limit, a rhumb line circles the globe: stop it
    // at half way round, which is off any screen anyway.
    if dlon.abs() > std::f64::consts::PI {
        d *= std::f64::consts::PI / dlon.abs();
        (lat2, dlon) = end(d);
    }
    LatLon {
        lat: lat2.to_degrees(),
        lon: (lon1 + dlon).to_degrees(),
    }
}

/// A velocity over the ground, metres per second east and north, from a course and speed.
pub fn velocity(cog_deg: f64, speed_ms: f64) -> (f64, f64) {
    let c = cog_deg.to_radians();
    (speed_ms * c.sin(), speed_ms * c.cos())
}

/// How another craft stands from us, and how close it will come if both hold course and
/// speed (FR-DAT-010: CPA, the closest point of approach, and TCPA, the time until it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Approach {
    pub distance_m: f64,
    /// Which way it is from us, degrees true.
    pub bearing_deg: f64,
    /// How close it will pass, and in how many seconds. None while it isn't getting closer (or
    /// its motion isn't known).
    pub cpa_m: Option<f64>,
    pub tcpa_s: Option<f64>,
}

/// `other` seen from `own`, each with its velocity (metres per second east and north; None for
/// unknown motion). On a flat patch of Earth around `own`: fine for the few miles that matter.
pub fn approach(
    own: LatLon,
    own_velocity: (f64, f64),
    other: LatLon,
    other_velocity: Option<(f64, f64)>,
) -> Approach {
    let mid_lat = ((own.lat + other.lat) / 2.0).to_radians();
    let east = (other.lon - own.lon) * METRES_PER_DEGREE * mid_lat.cos();
    let north = (other.lat - own.lat) * METRES_PER_DEGREE;
    let mut a = Approach {
        distance_m: east.hypot(north),
        bearing_deg: east.atan2(north).to_degrees().rem_euclid(360.0),
        cpa_m: None,
        tcpa_s: None,
    };
    let Some((ve, vn)) = other_velocity else {
        return a;
    };
    let (ve, vn) = (ve - own_velocity.0, vn - own_velocity.1);
    let closing = ve * ve + vn * vn;
    if closing < 1e-6 {
        return a; // the same motion: the distance stays as it is
    }
    let t = -(east * ve + north * vn) / closing;
    if t > 0.0 {
        a.cpa_m = Some((east + ve * t).hypot(north + vn * t));
        a.tcpa_s = Some(t);
    }
    a
}

/// One stretch of our boat's way ahead at a steady velocity, e.g. a leg of the route being
/// followed: where it starts, how it moves (metres per second east and north) and when (seconds
/// from now, `from_s` to `to_s`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub start: LatLon,
    pub velocity: (f64, f64),
    pub from_s: f64,
    pub to_s: f64,
}

/// How close `other` (moving at `other_velocity`) comes to our boat along `way` (its stretches
/// in order from now), and in how many seconds: the closest point of approach when our boat
/// turns as the route does, not only holding its course. Exact on each stretch (both move in a
/// straight line there). None while it isn't getting closer (the closest is now), or with no
/// way. On a flat patch of Earth around the way's start, as [`approach`] is.
pub fn closest_along(
    way: &[Stretch],
    other: LatLon,
    other_velocity: (f64, f64),
) -> Option<(f64, f64)> {
    let origin = way.first()?.start;
    let cos = origin.lat.to_radians().cos();
    let xy = |p: LatLon| {
        (
            (p.lon - origin.lon) * METRES_PER_DEGREE * cos,
            (p.lat - origin.lat) * METRES_PER_DEGREE,
        )
    };
    let b = xy(other);
    let w = other_velocity;
    let mut best: Option<(f64, f64)> = None;
    for s in way.iter().filter(|s| s.to_s >= s.from_s) {
        let a = xy(s.start);
        let u = s.velocity;
        // From our boat to the other at time t on this stretch: c + k t.
        let c = (b.0 - a.0 + u.0 * s.from_s, b.1 - a.1 + u.1 * s.from_s);
        let k = (w.0 - u.0, w.1 - u.1);
        let kk = k.0 * k.0 + k.1 * k.1;
        let t = if kk < 1e-9 {
            s.from_s
        } else {
            (-(c.0 * k.0 + c.1 * k.1) / kk).clamp(s.from_s, s.to_s)
        };
        let d = (c.0 + k.0 * t).hypot(c.1 + k.1 * t);
        if best.is_none_or(|(closest, _)| d < closest) {
            best = Some((d, t));
        }
    }
    // Closest now: it isn't getting closer.
    best.filter(|&(_, t)| t > 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ship_by_the_leg_after_the_turn_is_close_along_the_way() {
        let at = |lat, lon| LatLon { lat, lon };
        let nm_lon = 1.0 / 60.0 / 47.0_f64.to_radians().cos();
        let speed = 6.0 * 1852.0 / 3600.0;
        // A mile east at 6 knots (10 minutes), then a mile north.
        let turn = at(47.0, -122.0 + nm_lon);
        let way = [
            Stretch {
                start: at(47.0, -122.0),
                velocity: (speed, 0.0),
                from_s: 0.0,
                to_s: 600.0,
            },
            Stretch {
                start: turn,
                velocity: (0.0, speed),
                from_s: 600.0,
                to_s: 1200.0,
            },
        ];
        // A ship lying still where the second leg ends.
        let ship = at(47.0 + 1.0 / 60.0, -122.0 + nm_lon);
        let (cpa, tcpa) = closest_along(&way, ship, (0.0, 0.0)).unwrap();
        assert!(cpa < 20.0, "{cpa}");
        assert!((tcpa - 1200.0).abs() < 10.0, "{tcpa}");
        // Holding the first leg's course instead, it would pass a mile off.
        let straight = approach(at(47.0, -122.0), (speed, 0.0), ship, Some((0.0, 0.0)));
        assert!((straight.cpa_m.unwrap() - 1852.0).abs() < 20.0);
        // Behind us and still: the closest is now, so no close pass.
        assert_eq!(closest_along(&way, at(47.0, -122.01), (0.0, 0.0)), None);
        assert_eq!(closest_along(&[], ship, (0.0, 0.0)), None);
    }

    #[test]
    fn closest_approach() {
        let at = |lat, lon| LatLon { lat, lon };
        // A ship 1 nm east, heading west at 10 knots, passing 0.2 nm north of us, still.
        let knots = 1852.0 / 3600.0;
        let ship = at(
            47.0 + 0.2 / 60.0,
            -122.0 + 1.0 / 60.0 / 47f64.to_radians().cos(),
        );
        let a = approach(
            at(47.0, -122.0),
            (0.0, 0.0),
            ship,
            Some(velocity(270.0, 10.0 * knots)),
        );
        assert!((a.bearing_deg - 78.7).abs() < 0.2, "{a:?}");
        assert!((a.cpa_m.unwrap() - 0.2 * 1852.0).abs() < 1.0, "{a:?}");
        assert!((a.tcpa_s.unwrap() - 360.0).abs() < 1.0, "6 minutes: {a:?}");
        // Going away: no closest point ahead.
        let a = approach(
            at(47.0, -122.0),
            (0.0, 0.0),
            ship,
            Some(velocity(90.0, 10.0 * knots)),
        );
        assert_eq!((a.cpa_m, a.tcpa_s), (None, None));
        // Both on the same course and speed: it stays where it is.
        let v = velocity(0.0, 5.0 * knots);
        let a = approach(at(47.0, -122.0), v, ship, Some(v));
        assert_eq!(a.cpa_m, None);
        // We run down on a still ship.
        let a = approach(
            at(47.0, -122.0),
            velocity(90.0, 5.0 * knots),
            at(47.0, -121.99),
            Some((0.0, 0.0)),
        );
        assert!(a.cpa_m.unwrap() < 1.0 && a.tcpa_s.unwrap() > 0.0, "{a:?}");
    }

    fn at(lat: f64, lon: f64) -> LatLon {
        LatLon { lat, lon }
    }

    #[test]
    fn one_minute_of_latitude_is_one_mile() {
        let p = destination(at(47.0, -122.0), 0.0, 1.0);
        assert!(((p.lat - 47.0) * 60.0 - 1.0).abs() < 0.002, "{p:?}");
        assert!((p.lon + 122.0).abs() < 1e-12);
    }

    #[test]
    fn east_at_60_degrees_north() {
        // A minute of longitude is half a mile at 60°N.
        let p = destination(at(60.0, 0.0), 90.0, 1.0);
        assert!((p.lon * 60.0 - 2.0).abs() < 0.01, "{p:?}");
    }

    #[test]
    fn rhumb_lines_keep_their_bearing() {
        // Due north: along the meridian, stopping at the chart's limit.
        let p = rhumb_far(at(47.0, -122.0), 0.0, 3000.0);
        assert!(
            (p.lon + 122.0).abs() < 1e-9 && (p.lat - 85.05).abs() < 1e-9,
            "{p:?}"
        );
        // North-east: equal steps in Mercator x and y, so the straight drawn line is at 45°.
        let mercator_y = |lat: f64| {
            (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0)
                .tan()
                .ln()
        };
        let p = rhumb_far(at(47.0, -122.0), 45.0, 600.0);
        let dx = (p.lon + 122.0).to_radians();
        let dy = mercator_y(p.lat) - mercator_y(47.0);
        assert!((dx - dy).abs() < 1e-9, "{p:?}");
        // A short one matches the great circle to within a metre or so (they part only in
        // second order: about 0.2 m over this 1 nm).
        let (r, g) = (
            rhumb_far(at(47.0, -122.0), 70.0, 1.0),
            destination(at(47.0, -122.0), 70.0, 1.0),
        );
        assert!(
            (r.lat - g.lat).abs() < 1e-5 && (r.lon - g.lon).abs() < 1e-5,
            "{r:?} {g:?}"
        );
        // East across the date line: not wrapped, so it draws straight.
        let p = rhumb_far(at(0.0, 179.0), 90.0, 120.0);
        assert!(p.lon > 180.0, "{p:?}");
        // Nearly east near the pole: stopped at half the world, not wound round it.
        let p = rhumb_far(at(84.0, 0.0), 89.9, 3000.0);
        assert!(p.lon.abs() <= 180.0 + 1e-9, "{p:?}");
    }

    #[test]
    fn wraps_across_the_date_line() {
        let p = destination(at(0.0, 179.99), 90.0, 60.0);
        assert!(p.lon < -179.0, "{p:?}");
    }
}
