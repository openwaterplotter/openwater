//! Any bytes: reading never panics, and what's read writes out and reads back, after which
//! writing is stable (the same text every time).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(g) = gpx::read(text) {
        let once = gpx::write(&g);
        let back = gpx::read(&once).expect("our own output reads");
        let settled = gpx::write(&back);
        let again = gpx::write(&gpx::read(&settled).expect("settled output reads"));
        assert_eq!(again, settled, "writing is stable");
    }
});
