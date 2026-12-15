//! Any bytes into `parse`: it must never panic (hard rule 5, FR-DAT-009).
//!
//! When a line does parse, it also checks the encoder against the parser:
//! - what we encode always parses again, and
//! - encoding is stable: after one trip through `parse`, encoding gives the same text.
//!   (The first encode may round, e.g. "12.345" → "12.3"; after that nothing changes.)
#![no_main]

use libfuzzer_sys::fuzz_target;
use nmea0183::{encode, parse};

fuzz_target!(|data: &[u8]| {
    let Ok(line) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(first) = parse(line) else {
        return;
    };
    let encoded = encode(first.talker, &first.message);
    let second = parse(&encoded)
        .unwrap_or_else(|e| panic!("our own output doesn't parse: {encoded:?}: {e}"));
    let again = encode(second.talker, &second.message);
    assert_eq!(encoded, again, "encoding is not stable for input {line:?}");
});
