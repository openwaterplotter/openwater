//! The AIS bit string: unpacking the 6-bit "armored" payload into bits and reading fields
//! out of it, and the reverse for the encoder (ITU-R M.1371-5, IEC 61162-1 §8.3.x).

#[cfg(feature = "nmea0183")]
use crate::Error;

/// The bits of one AIS message, one `u8` (0 or 1) per bit. Messages are at most about a
/// thousand bits, so the simple representation costs nothing worth saving.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bits(Vec<u8>);

impl Bits {
    /// Unpack an armored payload; `fill_bits` are dropped from the end.
    #[cfg(feature = "nmea0183")]
    pub fn from_armor(payload: &str, fill_bits: u8) -> Result<Bits, Error> {
        if fill_bits > 5 {
            return Err(Error::BadPayload);
        }
        let mut bits = Vec::with_capacity(payload.len().saturating_mul(6));
        for c in payload.bytes() {
            let v = unarmor(c).ok_or(Error::BadPayload)?;
            for i in (0..6).rev() {
                bits.push((v >> i) & 1);
            }
        }
        let keep = bits
            .len()
            .checked_sub(usize::from(fill_bits))
            .ok_or(Error::BadPayload)?;
        bits.truncate(keep);
        Ok(Bits(bits))
    }

    /// Pack into armored characters, and how many fill bits the last one carries.
    #[cfg(feature = "nmea0183")]
    pub fn to_armor(&self) -> (String, u8) {
        let mut out = String::with_capacity(self.0.len().div_ceil(6));
        for chunk in self.0.chunks(6) {
            let mut v = 0u8;
            for i in 0..6 {
                v = (v << 1) | chunk.get(i).copied().unwrap_or(0);
            }
            out.push(char::from(armor(v)));
        }
        let fill = 6usize.saturating_sub(self.0.len() % 6) % 6;
        // `fill` is 0..=5, so the cast can't truncate.
        (out, fill as u8)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `len` bits (at most 32) from `start` as an unsigned number. Bits past the end read
    /// as 0: some senders cut the spare bits off the end of a message.
    pub fn u(&self, start: usize, len: usize) -> u32 {
        (start..).take(len.min(32)).fold(0, |acc, i| {
            (acc << 1) | u32::from(self.0.get(i).copied().unwrap_or(0))
        })
    }

    /// `len` bits from `start` as a two's-complement signed number.
    pub fn i(&self, start: usize, len: usize) -> i32 {
        let len = len.clamp(1, 32);
        let raw = self.u(start, len);
        // Shift the sign bit to the top, then back down with sign extension (the usual
        // C++ trick; Rust's `>>` on a signed integer is arithmetic, as it is in practice
        // in C++).
        let shift = 32usize.saturating_sub(len);
        ((raw << shift) as i32) >> shift
    }

    pub fn flag(&self, start: usize) -> bool {
        self.u(start, 1) == 1
    }

    /// `chars` 6-bit characters of text. AIS pads text with `@` (and often spaces), so
    /// the text ends at the first `@` and trailing spaces are dropped. `None` when empty.
    pub fn text(&self, start: usize, chars: usize) -> Option<String> {
        let s = self.text_untrimmed(start, chars);
        let s = s.trim_end();
        (!s.is_empty()).then(|| s.to_string())
    }

    /// As [`Bits::text`], keeping trailing spaces: for the first part of a name that goes on
    /// in a second field, where a space at the join is part of the name.
    pub fn text_untrimmed(&self, start: usize, chars: usize) -> String {
        let mut s = String::with_capacity(chars);
        for at in (start..).step_by(6).take(chars) {
            // A 6-bit value always fits a u8.
            let v = self.u(at, 6) as u8;
            if v == 0 {
                break;
            }
            s.push(char::from(text_char(v)));
        }
        s
    }
}

/// Builds a [`Bits`] field by field, for the encoder.
#[derive(Debug, Default)]
pub struct BitWriter(Vec<u8>);

impl BitWriter {
    /// `len` bits of `value`; bits above the 32nd are zeros (a 42-bit spare field).
    pub fn u(&mut self, value: u32, len: usize) -> &mut Self {
        for i in (0..len).rev() {
            // `& 1` keeps it 0 or 1.
            let bit = if i < 32 { (value >> i) & 1 } else { 0 };
            self.0.push(bit as u8);
        }
        self
    }

    pub fn i(&mut self, value: i32, len: usize) -> &mut Self {
        // Two's complement: the low `len` bits of the value as written.
        self.u(value as u32, len)
    }

    pub fn flag(&mut self, value: bool) -> &mut Self {
        self.u(u32::from(value), 1)
    }

    /// Text padded with `@` to `chars` characters; characters AIS can't carry become `?`.
    /// Counted in characters, as callers count them ("Île" is three, one of them `?`).
    pub fn text(&mut self, text: Option<&str>, chars: usize) -> &mut Self {
        let mut letters = text.unwrap_or("").chars();
        for _ in 0..chars {
            let v = letters.next().map_or(0, |c| {
                u8::try_from(c).map_or(b'?', |b| text_value(b.to_ascii_uppercase()))
            });
            self.u(u32::from(v), 6);
        }
        self
    }

    pub fn finish(&mut self) -> Bits {
        Bits(std::mem::take(&mut self.0))
    }
}

/// Armored character → 6-bit value: `0`-`W` are 0-39, `` ` ``-`w` are 40-63.
#[cfg(feature = "nmea0183")]
fn unarmor(c: u8) -> Option<u8> {
    // An armor character is 48 or more.
    nmea0183::is_armor_char(c).then(|| {
        let v = c.saturating_sub(48);
        if v > 40 { v.saturating_sub(8) } else { v }
    })
}

#[cfg(feature = "nmea0183")]
fn armor(v: u8) -> u8 {
    let v = v & 0x3f;
    v.saturating_add(if v < 40 { 48 } else { 56 })
}

/// AIS 6-bit text: 0-31 are `@`, `A`-`Z`, `[\]^_`; 32-63 are space to `?` (ASCII 32-63).
fn text_char(v: u8) -> u8 {
    let v = v & 0x3f;
    if v < 32 { v.saturating_add(64) } else { v }
}

fn text_value(b: u8) -> u8 {
    match b {
        64..=95 => b.saturating_sub(64),
        32..=63 => b,
        _ => b'?',
    }
}

#[cfg(all(test, feature = "nmea0183"))]
mod tests {
    use super::*;

    #[test]
    fn armor_round_trips_every_value() {
        for v in 0..64 {
            assert_eq!(unarmor(armor(v)), Some(v));
        }
        assert_eq!(unarmor(b'X'), None);
        assert_eq!(unarmor(b'x'), None);
    }

    #[test]
    fn reads_signed_and_unsigned_fields() {
        let bits = BitWriter::default().u(5, 4).i(-3, 8).flag(true).finish();
        assert_eq!(bits.u(0, 4), 5);
        assert_eq!(bits.i(4, 8), -3);
        assert!(bits.flag(12));
        assert_eq!(bits.u(13, 10), 0, "past the end reads as 0");
    }

    #[test]
    fn text_stops_at_the_padding() {
        let bits = BitWriter::default().text(Some("Ever Diadem"), 20).finish();
        assert_eq!(bits.text(0, 20).as_deref(), Some("EVER DIADEM"));
        let empty = BitWriter::default().text(None, 7).finish();
        assert_eq!(empty.text(0, 7), None);
    }

    /// What AIS can't carry becomes `?`, one for each character, so a name keeps its length
    /// and nothing after it shifts; lower case goes up.
    #[test]
    fn text_outside_ais_becomes_question_marks() {
        let bits = BitWriter::default()
            .text(Some("Île de Ré ~ 船"), 14)
            .finish();
        assert_eq!(bits.text(0, 14).as_deref(), Some("?LE DE R? ? ?"));
        let bits = BitWriter::default()
            .text(Some("Ré"), 2)
            .text(Some("X"), 1)
            .finish();
        assert_eq!(bits.text(0, 3).as_deref(), Some("R?X"));
    }

    #[test]
    fn fill_bits_are_dropped_and_restored() {
        let bits = BitWriter::default().u(0b1011, 4).finish();
        let (payload, fill) = bits.to_armor();
        assert_eq!(fill, 2);
        assert_eq!(Bits::from_armor(&payload, fill).unwrap(), bits);
        assert_eq!(Bits::from_armor("0", 6), Err(Error::BadPayload));
    }
}
