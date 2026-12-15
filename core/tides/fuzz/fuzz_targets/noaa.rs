//! Any bytes as NOAA's station files, split into the files by a zero byte: the parsers must never
//! panic (hard rule 5), and what they accept must predict without panicking.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tides::noaa;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut files = text.split('\0');
    let (a, b, c) = (
        files.next().unwrap_or(""),
        files.next().unwrap_or(""),
        files.next().unwrap_or(""),
    );
    let now = 1_790_000_000.0;
    if let Ok(station) = noaa::station(a, b, c) {
        let _ = station.height(now);
        let _ = station.extremes(now, now + 86_400.0);
        if let Ok(sub) = noaa::subordinate(a, c) {
            let _ = sub.height(&station, now);
        }
    }
    let _ = noaa::subordinate(a, b);
});
