//! Any bytes, as a gateway's lines, through everything a connection does with them: the RAW
//! line reader, fast-packet assembly and the PGN decoders. None may panic (hard rule 5).
//!
//! What decodes also checks the encoder: its output decodes again, and encoding is stable
//! (after one trip through `decode`, encoding gives the same bytes; the first may round).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let mut assembler = n2k::Assembler::default();
    for line in text.lines() {
        let Ok(raw) = n2k::ydraw::parse(line) else {
            continue;
        };
        let Some(packet) = assembler.add(&raw.frame) else {
            continue;
        };
        let Some(first) = n2k::decode(packet.id.pgn, &packet.data) else {
            continue;
        };
        // Whatever a PGN decodes to has a PGN to go back to.
        let (pgn, bytes) = n2k::encode(&first).expect("a decoded PGN encodes");
        let second = n2k::decode(pgn, &bytes)
            .unwrap_or_else(|| panic!("our own output doesn't decode: {pgn} {bytes:02X?}"));
        assert_eq!(
            n2k::encode(&second),
            Some((pgn, bytes)),
            "encoding is not stable for {line:?}"
        );
    }
});
