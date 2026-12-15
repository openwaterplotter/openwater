//! Reading and writing a PGN's fields: little-endian bit fields, each at a bit offset, with
//! the NMEA 2000 conventions for "no value": all ones is "not available" and, for fields of
//! 4 bits or more, all ones but the last is "error" (canboat's database explains them). Both
//! read as `None`.

/// The lowest `bits` bits set: 0 for none, all of them from 64 up.
fn ones(bits: usize) -> u64 {
    u32::try_from(bits)
        .ok()
        .and_then(|b| 1u64.checked_shl(b))
        .map_or(u64::MAX, |b| b.wrapping_sub(1))
}

/// A PGN's bytes, read field by field. Reading past the end is `None` (a shorter PGN than
/// the layout, from an older device, simply lacks the later fields).
pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl Reader<'_> {
    /// `bits` bits (1-64) at bit `offset`, as they are.
    pub(crate) fn raw(&self, offset: usize, bits: usize) -> Option<u64> {
        if bits == 0 || bits > 64 || offset.saturating_add(bits) > self.0.len().saturating_mul(8) {
            return None;
        }
        let mut value: u64 = 0;
        for i in 0..bits {
            // Inside the data, checked above.
            let at = offset.saturating_add(i);
            let byte = *self.0.get(at / 8)?;
            if byte >> (at % 8) & 1 == 1 {
                value |= 1 << i;
            }
        }
        Some(value)
    }

    /// An unsigned field; `None` when it says "no value".
    pub(crate) fn unsigned(&self, offset: usize, bits: usize) -> Option<u64> {
        let v = self.raw(offset, bits)?;
        let most = ones(bits);
        if v == most || (bits >= 4 && v == most.saturating_sub(1)) {
            None
        } else {
            Some(v)
        }
    }

    /// A signed (two's complement) field; `None` when it says "no value" (the largest
    /// positive numbers).
    pub(crate) fn signed(&self, offset: usize, bits: usize) -> Option<i64> {
        let v = self.raw(offset, bits)?;
        // `raw` checked that `bits` is 1-64.
        let top = bits.saturating_sub(1);
        let most = ones(top);
        if v == most || (bits >= 4 && v == most.saturating_sub(1)) {
            return None;
        }
        // Sign-extend: the top bit set is negative.
        Some(if bits < 64 && v >> top & 1 == 1 {
            (v | !ones(bits)) as i64
        } else {
            v as i64
        })
    }

    /// An unsigned number times its resolution.
    pub(crate) fn number(&self, offset: usize, bits: usize, resolution: f64) -> Option<f64> {
        // `as f64` rounds past 2^53; these fields are far smaller, or (64-bit positions) the
        // rounding is below a millimetre.
        #[allow(clippy::cast_precision_loss)]
        self.unsigned(offset, bits).map(|v| v as f64 * resolution)
    }

    /// A signed number times its resolution.
    pub(crate) fn signed_number(&self, offset: usize, bits: usize, resolution: f64) -> Option<f64> {
        #[allow(clippy::cast_precision_loss)]
        self.signed(offset, bits).map(|v| v as f64 * resolution)
    }

    /// A small code (a "lookup": what a reference or a source means), as it is.
    pub(crate) fn code(&self, offset: usize, bits: usize) -> Option<u8> {
        self.unsigned(offset, bits)
            .and_then(|v| u8::try_from(v).ok())
    }

    /// Text in a fixed number of bytes, padded with `@`, spaces, zeros or 0xFF (AIS names).
    pub(crate) fn text(&self, offset: usize, bytes: usize) -> Option<String> {
        let start = offset / 8;
        let raw = self.0.get(start..)?.get(..bytes)?;
        let end = raw
            .iter()
            .position(|&b| b == 0 || b == 0xFF || b == b'@')
            .unwrap_or(raw.len());
        let text: String = raw
            .get(..end)?
            .iter()
            .map(|&b| {
                if b.is_ascii_graphic() || b == b' ' {
                    char::from(b)
                } else {
                    '?'
                }
            })
            .collect();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

/// A PGN's bytes being written. Starts all ones: reserved bits are ones, and an unsigned
/// field left alone says "no value".
pub(crate) struct Writer(pub(crate) Vec<u8>);

impl Writer {
    pub(crate) fn new(len: usize) -> Writer {
        Writer(vec![0xFF; len])
    }

    pub(crate) fn raw(&mut self, offset: usize, bits: usize, value: u64) {
        for i in 0..bits.min(64) {
            let at = offset.saturating_add(i);
            if let Some(byte) = self.0.get_mut(at / 8) {
                let mask = 1u8 << (at % 8);
                if value >> i & 1 == 1 {
                    *byte |= mask;
                } else {
                    *byte &= !mask;
                }
            }
        }
    }

    /// The largest value an unsigned field can hold that isn't "no value".
    fn most_unsigned(bits: usize) -> u64 {
        let all = ones(bits);
        all.saturating_sub(if bits >= 4 { 2 } else { 1 })
    }

    /// An unsigned number in units of `resolution`; `None` (or one that can't be sent) as
    /// "no value". Out of range is held at the field's ends.
    pub(crate) fn number(&mut self, offset: usize, bits: usize, resolution: f64, v: Option<f64>) {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            let n = (v / resolution).round().max(0.0);
            // `as u64` saturates.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = (n as u64).min(Self::most_unsigned(bits));
            self.raw(offset, bits, n);
        }
    }

    pub(crate) fn signed_number(
        &mut self,
        offset: usize,
        bits: usize,
        resolution: f64,
        v: Option<f64>,
    ) {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            // The largest positive number that isn't "no value", and its negative counterpart
            // (`!most` is -most - 1).
            let positive =
                i64::try_from(ones(bits.clamp(1, 64).saturating_sub(1))).unwrap_or(i64::MAX);
            let most = positive
                .saturating_sub(if bits >= 4 { 2 } else { 1 })
                .max(0);
            #[allow(clippy::cast_possible_truncation)]
            let n = ((v / resolution).round() as i64).clamp(!most, most);
            self.raw(offset, bits, n as u64);
        } else if (1..=64).contains(&bits) {
            // "No value" for a signed field is its largest positive number, not all ones
            // (which is -1).
            self.raw(offset, bits, ones(bits.saturating_sub(1)));
        }
    }

    pub(crate) fn code(&mut self, offset: usize, bits: usize, v: Option<u8>) {
        if let Some(v) = v {
            self.raw(offset, bits, u64::from(v).min(Self::most_unsigned(bits)));
        }
    }

    /// Text in `bytes` bytes, padded with `@` as AIS pads it.
    pub(crate) fn text(&mut self, offset: usize, bytes: usize, text: Option<&str>) {
        let start = offset / 8;
        let text = text.unwrap_or("");
        // Up to an `@`, which ends the text.
        let mut chars = text
            .bytes()
            .take_while(|b| *b != b'@')
            .filter(|b| b.is_ascii_graphic() || *b == b' ');
        for i in 0..bytes {
            let b = chars.next().unwrap_or(b'@');
            if let Some(slot) = self.0.get_mut(start.saturating_add(i)) {
                *slot = b;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn little_endian_bit_fields() {
        let r = Reader(&[0x34, 0x12, 0b1010_0000]);
        assert_eq!(r.raw(0, 16), Some(0x1234));
        assert_eq!(r.raw(4, 8), Some(0x23));
        assert_eq!(r.raw(21, 3), Some(0b101));
        assert_eq!(r.raw(20, 8), None);
    }

    #[test]
    fn no_value() {
        let r = Reader(&[0xFF, 0xFF, 0xFE, 0xFF, 0xFF, 0x7F, 0x03]);
        assert_eq!(r.unsigned(0, 16), None);
        assert_eq!(r.unsigned(16, 8), None); // 0xFE: error
        assert_eq!(r.signed(24, 24), None); // 0x7FFFFF
        assert_eq!(r.unsigned(48, 2), None); // 2 bits, 3
        assert_eq!(Reader(&[0x02]).unsigned(0, 2), Some(2));
        assert_eq!(Reader(&[0xFE, 0xFF]).signed(0, 16), Some(-2));
    }

    #[test]
    fn writing_reads_back() {
        let mut w = Writer::new(8);
        w.signed_number(0, 32, 1e-7, Some(-122.4));
        w.number(32, 16, 0.01, Some(5.0));
        w.code(48, 2, Some(1));
        let r = Reader(&w.0);
        assert!((r.signed_number(0, 32, 1e-7).unwrap() + 122.4).abs() < 1e-7);
        assert_eq!(r.number(32, 16, 0.01), Some(5.0));
        assert_eq!(r.code(48, 2), Some(1));
        // Left alone: no value.
        assert_eq!(r.raw(50, 6), Some(0x3F));
    }

    #[test]
    fn text_fields() {
        let mut w = Writer::new(7);
        w.text(0, 7, Some("WDX@1"));
        assert_eq!(Reader(&w.0).text(0, 7).as_deref(), Some("WDX"));
        assert_eq!(Reader(b"AB  @@@").text(0, 7).as_deref(), Some("AB"));
        assert_eq!(Reader(&[0xFF; 7]).text(0, 7), None);
    }

    proptest::proptest! {
        #[test]
        fn never_panics(bytes in proptest::collection::vec(proptest::num::u8::ANY, 0..16),
                        offset in 0usize..200, bits in 0usize..80) {
            let r = Reader(&bytes);
            let _ = (r.unsigned(offset, bits), r.signed(offset, bits), r.text(offset, bits));
        }
    }
}
