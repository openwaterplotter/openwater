//! Property tests: any payload decodes without panicking, and whatever decodes survives a
//! trip through the encoder unchanged (hard rule 5, FR-DAT-010).
#![cfg(feature = "nmea0183")]

use ais::{Assembler, Bits, decode, encode, sentences};
use proptest::prelude::*;

/// Any armored payload: characters from the 6-bit set, up to 3 sentences' worth.
fn payload() -> impl Strategy<Value = String> {
    prop::collection::vec(0u8..64, 0..180).prop_map(|vs| {
        vs.into_iter()
            .map(|v| char::from(if v < 40 { v + 48 } else { v + 56 }))
            .collect()
    })
}

/// Aids to navigation (type 21: "E" first), with or without a name past 20 characters.
fn aton_payload() -> impl Strategy<Value = String> {
    prop::collection::vec(0u8..64, 45..62).prop_map(|vs| {
        std::iter::once('E')
            .chain(
                vs.into_iter()
                    .map(|v| char::from(if v < 40 { v + 48 } else { v + 56 })),
            )
            .collect()
    })
}

/// Safety messages (type 14: ">" first), of any length up to five slots.
fn safety_payload() -> impl Strategy<Value = String> {
    prop::collection::vec(0u8..64, 6..170).prop_map(|vs| {
        std::iter::once('>')
            .chain(
                vs.into_iter()
                    .map(|v| char::from(if v < 40 { v + 48 } else { v + 56 })),
            )
            .collect()
    })
}

proptest! {
    #[test]
    fn safety_messages_encode_and_decode_the_same(p in safety_payload(), fill in 0u8..6) {
        let Ok(bits) = Bits::from_armor(&p, fill) else { return Ok(()) };
        let Ok(first) = decode(&bits) else { return Ok(()) };
        prop_assert_eq!(first.kind(), 14);
        let again = decode(&encode(&first)).expect("our own encoding decodes");
        prop_assert_eq!(&first, &again);
    }

    #[test]
    fn aids_to_navigation_encode_and_decode_the_same(p in aton_payload(), fill in 0u8..6) {
        let Ok(bits) = Bits::from_armor(&p, fill) else { return Ok(()) };
        let Ok(first) = decode(&bits) else { return Ok(()) };
        prop_assert_eq!(first.kind(), 21);
        let again = decode(&encode(&first)).expect("our own encoding decodes");
        prop_assert_eq!(&first, &again);
    }

    #[test]
    fn decoded_messages_encode_and_decode_the_same(p in payload(), fill in 0u8..6) {
        let Ok(bits) = Bits::from_armor(&p, fill) else { return Ok(()) };
        let Ok(first) = decode(&bits) else { return Ok(()) };
        let again = decode(&encode(&first)).expect("our own encoding decodes");
        prop_assert_eq!(&first, &again);

        // And through sentences, split and reassembled.
        let mut asm = Assembler::default();
        let mut out = Vec::new();
        for line in sentences(&first, false, Some('A'), 7) {
            let nmea0183::Message::Vdm(vdm) = nmea0183::parse(&line).expect("parses").message
            else { panic!("not VDM: {line}") };
            out.extend(asm.add(&vdm, false).expect("decodes"));
        }
        prop_assert_eq!(out, vec![first]);
    }
}
