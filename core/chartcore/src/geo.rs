//! Distances between positions for both apps: great circles on a sphere, right across
//! the 180° meridian, so the apps don't each carry a flat-earth copy that breaks there.

use vessel::LatLon;

/// The distance in metres and the initial true bearing (0-360) from one position to another.
pub fn between(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> (f64, f64) {
    vessel::distance_bearing(
        LatLon {
            lat: lat1,
            lon: lon1,
        },
        LatLon {
            lat: lat2,
            lon: lon2,
        },
    )
}

/// The position `metres` from (`lat`, `lon`) towards `bearing` (true), its longitude in
/// -180..180.
pub fn moved(lat: f64, lon: f64, bearing: f64, metres: f64) -> (f64, f64) {
    let p = vessel::destination(LatLon { lat, lon }, bearing, metres / units::METRES_PER_NM);
    (p.lat, p.lon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mile_north() {
        let (m, b) = between(47.0, -122.0, 47.0 + 1.0 / 60.0, -122.0);
        assert!((m - 1853.2).abs() < 1.0, "{m}");
        assert!(b.abs() < 1e-6 || (b - 360.0).abs() < 1e-6, "{b}");
    }

    #[test]
    fn across_the_date_line() {
        // 0.002° of longitude apart near Fiji, about 220 m, not half the world.
        let (m, b) = between(-17.0, 179.999, -17.0, -179.999);
        assert!(m > 200.0 && m < 240.0, "{m}");
        assert!((b - 90.0).abs() < 0.1, "{b}");
        let (lat, lon) = moved(-17.0, 179.999, 90.0, m);
        assert!(
            (lat + 17.0).abs() < 1e-6 && (lon + 179.999).abs() < 1e-6,
            "{lat} {lon}"
        );
    }

    #[test]
    fn moved_and_back() {
        let (lat, lon) = moved(47.7, -122.4, 90.0, 10.0);
        let (m, b) = between(47.7, -122.4, lat, lon);
        assert!(
            (m - 10.0).abs() < 1e-6 && (b - 90.0).abs() < 1e-3,
            "{m} {b}"
        );
    }
}
