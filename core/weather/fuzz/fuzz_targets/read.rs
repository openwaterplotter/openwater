//! Any bytes as a GRIB file: reading never panics, and a forecast read answers questions about
//! any place and time without panicking.
//!
//! The `grib` crate (and its decoders) can panic on a damaged file; the app reads inside a
//! panic guard that turns that into "damaged" (weather/src/read.rs). libFuzzer's hook would
//! abort first, so here a panic from those crates is left to the guard, as in the app, and any
//! other panic, ours, is a crash. (This target found overflows in `grib`'s reader.rs:291.)
#![no_main]

use std::sync::Once;

use libfuzzer_sys::fuzz_target;

static HOOK: Once = Once::new();

fuzz_target!(|data: &[u8]| {
    HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let theirs = info.location().is_some_and(|l| {
                ["/grib-", "/png-", "/rust-aec-", "/hayro-"]
                    .iter()
                    .any(|c| l.file().contains(c))
            });
            if !theirs {
                eprintln!("{info}");
                std::process::abort();
            }
        }));
    });
    if let Ok(f) = weather::read(data) {
        let t = f.first_unix();
        for (lat, lon) in [(0.0, 0.0), (47.6, -122.4), (90.0, 180.0), (-90.0, -180.0)] {
            let _ = f.wind_at(lat, lon, t);
        }
    }
});
