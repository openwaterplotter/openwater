//! Lines of text through `parse` into a `GsvAssembler`, the only parser state that
//! lives across sentences. It must never panic, and a group it returns must hold no
//! more satellites than its parts could carry.
#![no_main]

use libfuzzer_sys::fuzz_target;
use nmea0183::{GsvAssembler, Message, parse};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut assembler = GsvAssembler::default();
    for line in text.lines() {
        let Ok(s) = parse(line) else { continue };
        if let Message::Gsv(gsv) = &s.message
            && let Some(done) = assembler.add(s.talker, gsv)
        {
            assert_eq!(done.talker, s.talker);
            assert!(done.satellites.len() <= 4 * usize::from(gsv.total_messages));
        }
    }
});
