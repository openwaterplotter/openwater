//! The time zone at a position, for a clock on the boat's time from the GPS: the world's zone
//! boundaries, simplified to about 150 m and shipped in the app (`data/zones.bin`, made by
//! tools/tz/make-zones.py from timezone-boundary-builder, ODbL), and a point-in-polygon lookup.
//! Legal zones ashore and in territorial waters; the nautical zones (Etc/GMT+N) at sea. The
//! zone's offset at a given time (daylight saving) is the shell's to work out, from the
//! operating system's zone database (Qt's QTimeZone).
//!
//! Zones that keep the same time from now on are merged under one name, so the name can be a
//! faraway place with the same clock (the sea off California is "Pacific/Pitcairn"): show the
//! offset, not the name.
//!
//! The file is read with checked slices throughout, so a damaged file is an error, never a
//! panic (hard rule 5).

// Parsers never panic on input (hard rule 5): the usual ways to panic, and integer arithmetic
// that can overflow or divide by zero, are compile errors outside tests. The same lints are in
// every parser crate (nmea0183, n2k, ais, gpx, tz) and enc's modules that read chart files.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::arithmetic_side_effects
    )
)]

use std::sync::OnceLock;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("not a time zone file")]
    NotZones,
    #[error("the time zone file ends early")]
    Short,
}

struct Polygon {
    zone: u16,
    // Bounds in 1e-4 degrees: min lon, min lat, max lon, max lat.
    bounds: [i32; 4],
    rings: Vec<Vec<(i32, i32)>>,
}

pub struct Zones {
    names: Vec<String>,
    polygons: Vec<Polygon>,
}

/// A reader over the file's bytes that says when it runs out.
struct Reader<'a> {
    b: &'a [u8],
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], Error> {
        let (head, rest) = self.b.split_at_checked(n).ok_or(Error::Short)?;
        self.b = rest;
        Ok(head)
    }
    fn u8(&mut self) -> Result<u8, Error> {
        self.take(1)?.first().copied().ok_or(Error::Short)
    }
    fn u16(&mut self) -> Result<u16, Error> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes(s.try_into().map_err(|_| Error::Short)?))
    }
    fn u32(&mut self) -> Result<u32, Error> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes(s.try_into().map_err(|_| Error::Short)?))
    }
    fn i32(&mut self) -> Result<i32, Error> {
        let s = self.take(4)?;
        Ok(i32::from_le_bytes(s.try_into().map_err(|_| Error::Short)?))
    }
    /// A zigzag varint, as the tool writes the steps between points.
    fn delta(&mut self) -> Result<i32, Error> {
        let mut n: u64 = 0;
        for shift in (0..64).step_by(7) {
            let b = self.u8()?;
            n |= u64::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                let v = (n >> 1) as i64 ^ ((n & 1) as i64).wrapping_neg();
                return i32::try_from(v).map_err(|_| Error::NotZones);
            }
        }
        Err(Error::NotZones)
    }
}

impl Zones {
    /// Read a zones file (see tools/tz/make-zones.py for its layout).
    pub fn parse(bytes: &[u8]) -> Result<Zones, Error> {
        let mut r = Reader { b: bytes };
        if r.take(4)? != b"TZB1" {
            return Err(Error::NotZones);
        }
        let zones = r.u16()?;
        let mut names = Vec::with_capacity(usize::from(zones));
        for _ in 0..zones {
            let len = r.u8()?;
            let s = r.take(usize::from(len))?;
            names.push(String::from_utf8_lossy(s).into_owned());
        }
        let count = r.u32()?;
        let mut polygons = Vec::new();
        for _ in 0..count {
            let zone = r.u16()?;
            if usize::from(zone) >= names.len() {
                return Err(Error::NotZones);
            }
            let bounds = [r.i32()?, r.i32()?, r.i32()?, r.i32()?];
            let ring_count = r.u16()?;
            let mut rings = Vec::new();
            for _ in 0..ring_count {
                let points = r.u32()?;
                if points == 0 {
                    rings.push(Vec::new());
                    continue;
                }
                // No more points than bytes left: a damaged count can't ask for gigabytes.
                if points as usize > r.b.len().saturating_add(8) {
                    return Err(Error::Short);
                }
                let (mut x, mut y) = (r.i32()?, r.i32()?);
                let mut ring = Vec::with_capacity(points as usize);
                ring.push((x, y));
                for _ in 1..points {
                    x = x.saturating_add(r.delta()?);
                    y = y.saturating_add(r.delta()?);
                    ring.push((x, y));
                }
                rings.push(ring);
            }
            polygons.push(Polygon {
                zone,
                bounds,
                rings,
            });
        }
        Ok(Zones { names, polygons })
    }

    /// The zone at `lat`, `lon`: the one whose area holds it, else the nautical zone for its
    /// longitude.
    pub fn at(&self, lat: f64, lon: f64) -> String {
        if !(lat.is_finite() && lon.is_finite()) {
            return "Etc/UTC".to_string();
        }
        let lon = (lon + 180.0).rem_euclid(360.0) - 180.0;
        // `as` from a float saturates: never a panic.
        let (x, y) = ((lon * 1e4).round() as i32, (lat * 1e4).round() as i32);
        self.polygons
            .iter()
            .filter(|p| {
                x >= p.bounds[0] && y >= p.bounds[1] && x <= p.bounds[2] && y <= p.bounds[3]
            })
            .find(|p| inside(&p.rings, x, y))
            .and_then(|p| self.names.get(usize::from(p.zone)).cloned())
            .unwrap_or_else(|| nautical(lon))
    }

    pub fn zone_count(&self) -> usize {
        self.names.len()
    }
}

/// Inside a polygon with holes: an odd number of edges crossed going east, over all its rings.
fn inside(rings: &[Vec<(i32, i32)>], x: i32, y: i32) -> bool {
    let (x, y) = (f64::from(x), f64::from(y));
    let mut odd = false;
    for ring in rings {
        // Each point with the next, the last with the first.
        for (&(x1, y1), &(x2, y2)) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (x1, y1, x2, y2) = (f64::from(x1), f64::from(y1), f64::from(x2), f64::from(y2));
            if (y1 > y) != (y2 > y) && x < x1 + (y - y1) * (x2 - x1) / (y2 - y1) {
                odd = !odd;
            }
        }
    }
    odd
}

/// The nautical zone at sea for a longitude: an hour each 15°, as "Etc/GMT+8" (whose sign is
/// the other way round: 8 hours behind).
pub fn nautical(lon: f64) -> String {
    let hours = (lon / 15.0).round().clamp(-12.0, 12.0) as i32;
    match hours {
        0 => "Etc/GMT".to_string(),
        h if h > 0 => format!("Etc/GMT-{h}"),
        h => format!("Etc/GMT+{}", h.unsigned_abs()),
    }
}

/// The zones shipped with the app, read the first time they're asked for (about 30 ms).
pub fn shipped() -> Option<&'static Zones> {
    static ZONES: OnceLock<Option<Zones>> = OnceLock::new();
    ZONES
        .get_or_init(|| Zones::parse(include_bytes!("../data/zones.bin")).ok())
        .as_ref()
}

/// The zone at a position, from the shipped zones (the nautical zone if they can't be read).
pub fn zone_at(lat: f64, lon: f64) -> String {
    shipped().map_or_else(|| nautical(lon), |z| z.at(lat, lon))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_zones_read() {
        assert!(shipped().unwrap().zone_count() > 50);
    }

    #[test]
    fn places_ashore_and_on_inland_water() {
        for (lat, lon, zone) in [
            (47.68, -122.41, "America/Los_Angeles"), // Puget Sound, off Ballard
            (47.61, -122.33, "America/Los_Angeles"), // Seattle
            (40.71, -74.01, "America/New_York"),     // New York
            (51.50, -0.12, "Europe/London"),         // London
            (48.86, 2.35, "Europe/Paris"),           // Paris
            (-33.87, 151.21, "Australia/Sydney"),    // Sydney
            (21.31, -157.86, "Pacific/Honolulu"),    // Honolulu
            (25.77, -80.19, "America/New_York"),     // Miami
        ] {
            assert_eq!(zone_at(lat, lon), zone, "{lat}, {lon}");
        }
    }

    #[test]
    fn at_sea_the_nautical_zones() {
        // Mid-Pacific, far from land: 10 hours behind at 150° W. The "now" data merges zones that
        // agree from now on, so the name may be a place with the same clock: the offset is what
        // counts, and Qt gives it for either.
        let z = zone_at(30.0, -150.0);
        assert!(z == "Etc/GMT+10" || z.starts_with("Pacific/"), "{z}");
        assert_eq!(nautical(-122.4), "Etc/GMT+8");
        assert_eq!(nautical(0.0), "Etc/GMT");
        assert_eq!(nautical(135.0), "Etc/GMT-9");
        assert_eq!(nautical(180.0), "Etc/GMT-12");
    }

    #[test]
    fn a_ring_of_no_points_is_empty() {
        let mut b = b"TZB1".to_vec();
        b.extend(1u16.to_le_bytes());
        b.extend([3]);
        b.extend(b"UTC");
        b.extend(1u32.to_le_bytes());
        b.extend(0u16.to_le_bytes());
        for v in [0i32, 0, 10, 10] {
            b.extend(v.to_le_bytes());
        }
        // Two rings: no points, then one at (5, 6).
        b.extend(2u16.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(5i32.to_le_bytes());
        b.extend(6i32.to_le_bytes());
        let z = Zones::parse(&b).unwrap();
        assert_eq!(z.polygons[0].rings, vec![vec![], vec![(5, 6)]]);
    }

    #[test]
    fn nonsense_is_never_a_panic() {
        assert_eq!(zone_at(f64::NAN, 0.0), "Etc/UTC");
        let _ = zone_at(95.0, 400.0);
        assert_eq!(Zones::parse(b"").err(), Some(Error::Short));
        assert_eq!(Zones::parse(b"NOPE....").err(), Some(Error::NotZones));
        // Cut anywhere, the shipped file is an error, not a panic.
        let all = include_bytes!("../data/zones.bin");
        for cut in [5, 10, 100, 1000, all.len() / 2] {
            assert!(Zones::parse(&all[..cut]).is_err());
        }
    }

    proptest::proptest! {
        #[test]
        fn any_bytes_no_panic(bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..2000)) {
            let mut b = b"TZB1".to_vec();
            b.extend(bytes);
            let _ = Zones::parse(&b);
        }

        #[test]
        fn any_place_has_a_zone(lat in -90.0f64..90.0, lon in -180.0f64..180.0) {
            proptest::prop_assert!(!zone_at(lat, lon).is_empty());
        }
    }
}
