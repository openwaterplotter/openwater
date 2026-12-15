//! A position in degrees, shared by the crates that read positions off the wire (nmea0183, n2k,
//! ais), so none of them depends on another just for it; and the one sphere every distance and
//! bearing in the core is measured on.

/// Position in decimal degrees: north and east are positive (WGS-84).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

/// The Earth's mean radius (IUGG), metres. A sphere is within about 0.5% of WGS-84's ellipsoid
/// for distances, ample for routes, ranges and choosing stations.
pub const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// The distance in metres and the initial true bearing in degrees (0-360) from `a` to `b`,
/// along a great circle (haversine): right across the antimeridian too.
pub fn distance_bearing(a: LatLon, b: LatLon) -> (f64, f64) {
    let (lat1, lat2) = (a.lat.to_radians(), b.lat.to_radians());
    let dlat = lat2 - lat1;
    let dlon = (b.lon - a.lon).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    let angle = 2.0 * h.sqrt().min(1.0).asin();
    let bearing = (dlon.sin() * lat2.cos())
        .atan2(lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * dlon.cos())
        .to_degrees()
        .rem_euclid(360.0);
    (angle * EARTH_RADIUS_M, bearing)
}

/// The great-circle distance in metres from `a` to `b`.
pub fn distance_m(a: LatLon, b: LatLon) -> f64 {
    distance_bearing(a, b).0
}

/// The point `metres` from `from` along the initial bearing `bearing_deg` (true), following a
/// great circle; its longitude in -180..180.
pub fn destination(from: LatLon, bearing_deg: f64, metres: f64) -> LatLon {
    let (lat1, lon1) = (from.lat.to_radians(), from.lon.to_radians());
    let bearing = bearing_deg.to_radians();
    let d = metres / EARTH_RADIUS_M; // angular distance
    let lat2 = (lat1.sin() * d.cos() + lat1.cos() * d.sin() * bearing.cos()).asin();
    let lon2 =
        lon1 + (bearing.sin() * d.sin() * lat1.cos()).atan2(d.cos() - lat1.sin() * lat2.sin());
    LatLon {
        lat: lat2.to_degrees(),
        lon: (lon2.to_degrees() + 540.0).rem_euclid(360.0) - 180.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_degree_of_latitude_and_across_the_date_line() {
        let (m, b) = distance_bearing(LatLon { lat: 0.0, lon: 0.0 }, LatLon { lat: 1.0, lon: 0.0 });
        assert!((m - 111_195.0).abs() < 1.0, "{m}");
        assert!(b.abs() < 1e-9);
        let (m, b) = distance_bearing(
            LatLon {
                lat: 0.0,
                lon: 179.5,
            },
            LatLon {
                lat: 0.0,
                lon: -179.5,
            },
        );
        assert!((m - 111_195.0).abs() < 1.0, "{m}");
        assert!((b - 90.0).abs() < 1e-9);
        let there = destination(
            LatLon {
                lat: 0.0,
                lon: 179.5,
            },
            90.0,
            m,
        );
        assert!(
            (there.lon + 179.5).abs() < 1e-9 && there.lat.abs() < 1e-9,
            "{there:?}"
        );
    }
}
