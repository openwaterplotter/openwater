//! Any text from a Signal K server: reading never panics, and whatever it gives the store
//! goes in without panicking either (a hello first, so contexts are matched against `self`).
#![no_main]

use std::time::Instant;

use libfuzzer_sys::fuzz_target;
use vessel::from_signalk::{Message, Reader};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut reader = Reader::new(vessel::Source::default(), "c1");
    let mut store = vessel::Store::default();
    let now = Instant::now();
    let _ = reader.read(r#"{"version":"1.7.0","self":"vessels.urn:mrn:imo:mmsi:366000001"}"#, 0);
    // One message, or several, a line each, as a recording would hold them.
    for line in std::iter::once(text).chain(text.lines()) {
        if let Ok(Message::Delta(d)) = reader.read(line, 0) {
            store.apply(&d, now);
            let _ = store.snapshot(now);
            let _ = store.ships(now);
            let _ = store.own_values(now);
        }
    }
});
