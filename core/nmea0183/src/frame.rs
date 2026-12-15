//! Sentence framing: `$` + address + `,field`... + `*hh` checksum.
//!
//! This layer knows nothing about RMC or GGA; it only splits a line into talker,
//! sentence type and fields, and checks the checksum.

use crate::error::Error;

/// Two-character talker ID: who sent the sentence, e.g. `GP` (GPS) or `GN` (multi-GNSS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Talker([u8; 2]);

impl Talker {
    pub const AI: Talker = Talker(*b"AI");
    pub const GP: Talker = Talker(*b"GP");
    pub const GN: Talker = Talker(*b"GN");
    pub const II: Talker = Talker(*b"II");
    pub const HC: Talker = Talker(*b"HC");
    pub const HE: Talker = Talker(*b"HE");

    /// Returns `None` unless `id` is exactly two uppercase letters or digits.
    pub fn new(id: &str) -> Option<Talker> {
        match id.as_bytes() {
            [a, b] if is_talker_char(*a) && is_talker_char(*b) => Some(Talker([*a, *b])),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &str {
        // `new` only lets ASCII in, so this never falls back.
        std::str::from_utf8(&self.0).unwrap_or("??")
    }
}

fn is_talker_char(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit()
}

/// A framed sentence whose checksum (if present) is correct.
///
/// Borrows from the caller's line: no allocation or copy per field.
#[derive(Debug, PartialEq)]
pub struct Frame<'a> {
    pub talker: Talker,
    /// Sentence type, e.g. `"RMC"`.
    pub formatter: &'a str,
    pub fields: Vec<&'a str>,
}

/// XOR of every byte between `$` and `*` (the "body").
pub fn checksum(body: &str) -> u8 {
    body.bytes().fold(0, |acc, b| acc ^ b)
}

/// Split a line into a [`Frame`]. Trailing CR/LF is ignored.
///
/// A missing checksum is accepted (some older devices omit it); a present but wrong one
/// is rejected (FR-DAT-009).
pub fn parse_frame(line: &str) -> Result<Frame<'_>, Error> {
    let line = line.trim_end_matches(['\r', '\n']);
    if !line.is_ascii() {
        return Err(Error::NotAscii);
    }
    // `!` starts encapsulated sentences such as AIS VDM (R2); framing is the same.
    let rest = line
        .strip_prefix('$')
        .or_else(|| line.strip_prefix('!'))
        .ok_or(Error::MissingStart)?;

    let body = match rest.split_once('*') {
        Some((body, hex)) => {
            let expected = parse_hex_byte(hex).ok_or(Error::BadChecksum)?;
            let computed = checksum(body);
            if expected != computed {
                return Err(Error::ChecksumMismatch { expected, computed });
            }
            body
        }
        None => rest,
    };

    let mut parts = body.split(',');
    // `split` always yields at least one item, so this `unwrap_or` never fires.
    let address = parts.next().unwrap_or_default();
    if address.starts_with('P') {
        // Proprietary sentences (`$PGRME`, ...) have a manufacturer code instead of a talker.
        return Err(Error::Unsupported(address.to_string()));
    }
    let (talker_id, formatter) = address.split_at_checked(2).ok_or(Error::BadAddress)?;
    let talker = Talker::new(talker_id).ok_or(Error::BadAddress)?;
    if formatter.len() != 3 || !formatter.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(Error::BadAddress);
    }

    Ok(Frame {
        talker,
        formatter,
        fields: parts.collect(),
    })
}

pub(crate) fn parse_hex_byte(s: &str) -> Option<u8> {
    // Check the digits ourselves: `from_str_radix` would also accept a leading '+'.
    if s.len() != 2 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u8::from_str_radix(s, 16).ok()
}

/// Build `<start><talker><formatter>,<fields...>*hh` (no CR/LF; the transport adds that).
/// `start` is `$`, or `!` for AIS.
pub fn write_sentence(start: char, talker: Talker, formatter: &str, fields: &[String]) -> String {
    let mut body = format!("{}{}", talker.as_str(), formatter);
    for field in fields {
        body.push(',');
        body.push_str(field);
    }
    format!("{start}{body}*{:02X}", checksum(&body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_valid_sentence() {
        let frame = parse_frame("$GPGGA,123519,4807.038,N*27\r\n").unwrap();
        assert_eq!(frame.talker, Talker::GP);
        assert_eq!(frame.formatter, "GGA");
        assert_eq!(frame.fields, ["123519", "4807.038", "N"]);
    }

    #[test]
    fn accepts_missing_checksum() {
        let frame = parse_frame("$GPHDT,123.4,T").unwrap();
        assert_eq!(frame.fields, ["123.4", "T"]);
    }

    #[test]
    fn rejects_wrong_checksum() {
        assert_eq!(
            parse_frame("$GPHDT,123.4,T*00"),
            Err(Error::ChecksumMismatch {
                expected: 0x00,
                computed: checksum("GPHDT,123.4,T"),
            })
        );
    }

    #[test]
    fn rejects_malformed_input() {
        assert_eq!(parse_frame(""), Err(Error::MissingStart));
        assert_eq!(parse_frame("GPHDT,1,T"), Err(Error::MissingStart));
        assert_eq!(parse_frame("$GPHDT,1,T*+F"), Err(Error::BadChecksum));
        assert_eq!(parse_frame("$GPHDT,1,T*F"), Err(Error::BadChecksum));
        assert_eq!(parse_frame("$G"), Err(Error::BadAddress));
        assert_eq!(parse_frame("$gphdt,1,T"), Err(Error::BadAddress));
        assert_eq!(parse_frame("$GPHDTX,1,T"), Err(Error::BadAddress));
        assert_eq!(parse_frame("$GPHDT,1°,T"), Err(Error::NotAscii));
        assert_eq!(
            parse_frame("$PGRME,1,M"),
            Err(Error::Unsupported("PGRME".into()))
        );
    }

    #[test]
    fn write_then_parse_round_trips() {
        let line = write_sentence('$', Talker::II, "HDT", &["271.5".into(), "T".into()]);
        let frame = parse_frame(&line).unwrap();
        assert_eq!(frame.talker, Talker::II);
        assert_eq!(frame.formatter, "HDT");
        assert_eq!(frame.fields, ["271.5", "T"]);
    }
}
