//! Lines of any bytes through `nmea0183::parse` and one `Assembler`, as a connection
//! would: nothing may panic (hard rule 5, FR-DAT-010). Every message that comes out must
//! survive the encoder: its sentences parse, reassemble and decode to the same message.
#![no_main]

use ais::{Assembler, sentences};
use libfuzzer_sys::fuzz_target;
use nmea0183::{Message, parse};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut asm = Assembler::default();
    for line in text.lines() {
        let (vdm, own) = match parse(line).map(|s| s.message) {
            Ok(Message::Vdm(v)) => (v, false),
            Ok(Message::Vdo(v)) => (v, true),
            _ => continue,
        };
        let Ok(Some(message)) = asm.add(&vdm, own) else {
            continue;
        };
        let mut again = Assembler::default();
        let mut out = Vec::new();
        for s in sentences(&message, own, vdm.channel, 3) {
            let parsed = parse(&s).unwrap_or_else(|e| panic!("our sentence {s:?}: {e}"));
            let (Message::Vdm(v) | Message::Vdo(v)) = parsed.message else {
                panic!("not AIS: {s:?}")
            };
            out.extend(again.add(&v, own).unwrap_or_else(|e| panic!("our {s:?}: {e}")));
        }
        assert_eq!(out, vec![message], "round trip of {line:?}");
    }
});
