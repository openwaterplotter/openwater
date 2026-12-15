//! Any bytes into `Bundle::parse`: it must never panic (hard rule 5), and a bundle it accepts must
//! predict without panicking or hanging (-timeout in tools/fuzz.sh), whatever its numbers are.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tides::bundle::Bundle;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(bundle) = Bundle::parse(text) else {
        return;
    };
    let now = 1_790_000_000.0;
    let ids: Vec<String> = bundle.iter().take(4).map(|e| e.id().to_string()).collect();
    for id in &ids {
        let _ = bundle.height(id, now);
        let _ = bundle.heights(id, &[now, now + 3600.0]);
        let _ = bundle.extremes(id, now, now + 86_400.0);
    }
    let _ = bundle.nearest(47.6, -122.3, 100_000.0, 3);
});
