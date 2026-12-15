//! Any bytes into the current station file's parser: it must never panic (hard rule 5), and a file
//! it accepts must predict (speeds, turns, a track) without panicking or hanging (-timeout in
//! tools/fuzz.sh), whatever its numbers are.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tides::currents::Bundle;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(bundle) = Bundle::parse(text) else {
        return;
    };
    let now = 1_790_000_000.0;
    let ids: Vec<String> = bundle.iter().take(4).map(|s| s.id.clone()).collect();
    for id in &ids {
        let _ = bundle.speed(id, now);
        let _ = bundle.speeds(id, &[now, now + 3600.0, now - 7200.0]);
        let _ = bundle.events(id, now, now + 86_400.0);
        let _ = bundle.track(id, now, now + 86_400.0);
    }
    let _ = bundle.nearest(47.6, -122.3, 100_000.0);
});
