//! Any bytes after the zones file's magic: reading never panics, and neither does looking up
//! a place in whatever was read, wherever it is (the poles and the date line included).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut bytes = b"TZB1".to_vec();
    bytes.extend_from_slice(data);
    if let Ok(zones) = tz::Zones::parse(&bytes) {
        for (lat, lon) in [(0.0, 0.0), (47.6, -122.4), (-33.9, 151.2), (90.0, 180.0), (-90.0, -180.0)] {
            let _ = zones.at(lat, lon);
        }
    }
});
