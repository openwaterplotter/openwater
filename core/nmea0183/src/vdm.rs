//! VDM / VDO: AIS VHF Data-link Message, the sentence an AIS receiver sends (FR-DAT-010).
//! VDM carries what other ships broadcast; VDO, what our own transponder sent.
//!
//! ```text
//! !AIVDM,2,1,3,B,55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,0*3E
//!        │ │ │ │ │                                                       └─ field 5: fill bits
//!        │ │ │ │ └─ field 4: the AIS message, 6 bits per character ("armored")
//!        │ │ │ └─ field 3: radio channel, A or B (sometimes 1 or 2, or empty)
//!        │ │ └─ field 2: sequential message ID, ties the fragments together (0-9, or empty)
//!        │ └─ field 1: this fragment's number
//!        └─ field 0: fragments in this message
//! ```
//!
//! This layer only checks and carries the fragment; the `ais` crate puts fragments back
//! together and reads the bits.

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

/// One fragment of an AIS message (a long one, like a ship's name and destination, takes
/// two sentences).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vdm {
    /// 1-9.
    pub fragments: u8,
    /// 1-based, at most `fragments`.
    pub fragment: u8,
    /// 0-9; only multi-fragment messages need one.
    pub sequence_id: Option<u8>,
    /// `A`, `B`, `1` or `2`.
    pub channel: Option<char>,
    /// The armored payload: characters `0`-`W` and `` ` ``-`w`, 6 bits each.
    pub payload: String,
    /// Bits to drop from the end of the last character, 0-5.
    pub fill_bits: u8,
}

/// A payload character carries 6 bits: `0`-`W` and `` ` ``-`w` (ITU-R M.1371, IEC 61162-1).
pub fn is_armor_char(c: u8) -> bool {
    matches!(c, b'0'..=b'W' | b'`'..=b'w')
}

impl Body for Vdm {
    const START: char = '!';

    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let fragments = match f.u8(0, "fragments")? {
            Some(n @ 1..=9) => n,
            _ => return Err(f.invalid("fragments", 0)),
        };
        let fragment = match f.u8(1, "fragment number")? {
            Some(n) if (1..=fragments).contains(&n) => n,
            _ => return Err(f.invalid("fragment number", 1)),
        };
        let sequence_id = match f.u8(2, "sequential message ID")? {
            Some(n) if n > 9 => return Err(f.invalid("sequential message ID", 2)),
            n => n,
        };
        let channel = match f.char(3, "channel")? {
            Some(c) if !matches!(c, 'A' | 'B' | '1' | '2') => {
                return Err(f.invalid("channel", 3));
            }
            c => c,
        };
        let payload = f.str(4);
        if payload.is_empty() || !payload.bytes().all(is_armor_char) {
            return Err(f.invalid("payload", 4));
        }
        // Some senders leave the fill bits empty; that means none.
        let fill_bits = match f.u8(5, "fill bits")? {
            Some(n) if n > 5 => return Err(f.invalid("fill bits", 5)),
            n => n.unwrap_or(0),
        };
        Ok(Vdm {
            fragments,
            fragment,
            sequence_id,
            channel,
            payload: payload.to_string(),
            fill_bits,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        vec![
            self.fragments.to_string(),
            self.fragment.to_string(),
            fields::fmt_opt(self.sequence_id),
            fields::fmt_opt(self.channel),
            self.payload.clone(),
            self.fill_bits.to_string(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    fn vdm(line: &str) -> Vdm {
        match parse(line).unwrap().message {
            Message::Vdm(v) | Message::Vdo(v) => v,
            other => panic!("not VDM: {other:?}"),
        }
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    #[test]
    fn reads_a_single_fragment() {
        let v = vdm("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C");
        assert_eq!(v.fragments, 1);
        assert_eq!(v.fragment, 1);
        assert_eq!(v.sequence_id, None);
        assert_eq!(v.channel, Some('B'));
        assert_eq!(v.payload, "177KQJ5000G?tO`K>RA1wUbN0TKH");
        assert_eq!(v.fill_bits, 0);
    }

    #[test]
    fn reads_a_second_fragment() {
        let v = vdm("!AIVDM,2,2,3,B,1@0000000000000,2");
        assert_eq!((v.fragments, v.fragment, v.sequence_id), (2, 2, Some(3)));
        assert_eq!(v.fill_bits, 2);
    }

    #[test]
    fn vdo_is_our_own_transponder() {
        let s = parse("!AIVDO,1,1,,,B5NJ;PP005l4ot5Isbl03wsUkP06,0").unwrap();
        assert!(matches!(s.message, Message::Vdo(_)));
    }

    #[test]
    fn rejects_broken_fragments() {
        assert_eq!(rejected_field("!AIVDM,0,1,,B,1,0"), "fragments");
        assert_eq!(rejected_field("!AIVDM,2,3,,B,1,0"), "fragment number");
        assert_eq!(
            rejected_field("!AIVDM,2,1,12,B,1,0"),
            "sequential message ID"
        );
        assert_eq!(rejected_field("!AIVDM,1,1,,C,1,0"), "channel");
        assert_eq!(rejected_field("!AIVDM,1,1,,A,,0"), "payload");
        assert_eq!(rejected_field("!AIVDM,1,1,,A,1X,0"), "payload");
        assert_eq!(rejected_field("!AIVDM,1,1,,A,1,6"), "fill bits");
    }

    #[test]
    fn encodes_with_an_exclamation_mark() {
        let line = "!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C";
        let s = parse(line).unwrap();
        assert_eq!(encode(Talker::new("AI").unwrap(), &s.message), line);
    }
}
