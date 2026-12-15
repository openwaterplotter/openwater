//! NMEA 4.0 TAG blocks: `\c:1793741652,s:station*hh\` in front of a sentence.
//!
//! Recordings use them for a timestamp per line (chartsim `record`, FR-SIM-009), and some
//! AIS feeds send them (e.g. Kystverket's, with the receiving station in `s:`). Only `c:`
//! (UNIX time) and `s:` (source) are read; other parameters are skipped.

use crate::error::Error;
use crate::frame::{checksum, parse_hex_byte};

/// The parts of a TAG block we use. `source` points into the caller's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagBlock<'a> {
    /// `c:` in milliseconds since 1970. The standard says seconds; some feeds send
    /// milliseconds, told apart by size (seconds stay below 10^11 until the year 5138).
    pub unix_ms: Option<i64>,
    /// `s:`, e.g. the receiving station.
    pub source: Option<&'a str>,
}

/// Split a leading TAG block off `line`. A line without one comes back whole, with `None`.
///
/// As for sentences, a missing checksum is accepted and a wrong one rejected (FR-DAT-009).
pub fn split_tag_block(line: &str) -> Result<(Option<TagBlock<'_>>, &str), Error> {
    let Some(rest) = line.strip_prefix('\\') else {
        return Ok((None, line));
    };
    let (block, sentence) = rest.split_once('\\').ok_or(Error::BadTagBlock)?;
    let params = match block.split_once('*') {
        Some((params, hex)) => {
            let expected = parse_hex_byte(hex).ok_or(Error::BadChecksum)?;
            let computed = checksum(params);
            if expected != computed {
                return Err(Error::ChecksumMismatch { expected, computed });
            }
            params
        }
        None => block,
    };
    let mut tag = TagBlock {
        unix_ms: None,
        source: None,
    };
    for param in params.split(',').filter(|p| !p.is_empty()) {
        match param.split_once(':') {
            Some(("c", value)) => tag.unix_ms = Some(parse_time(value)?),
            Some(("s", value)) => tag.source = Some(value),
            Some(_) => {} // d: destination, g: group, n: line count, r: time, t: text
            None => return Err(Error::BadTagBlock),
        }
    }
    Ok((Some(tag), sentence))
}

fn parse_time(value: &str) -> Result<i64, Error> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::BadTagBlock);
    }
    let n: i64 = value.parse().map_err(|_| Error::BadTagBlock)?;
    Ok(if n < 100_000_000_000 {
        n.saturating_mul(1000)
    } else {
        n
    })
}

/// Build `\c:<unix milliseconds>[,s:<source>]*hh\`, to put in front of a sentence: to the
/// millisecond, so a 10 Hz GPS replays at its own pace. (Seconds, as some devices write, are
/// read too.)
pub fn write_tag_block(unix_ms: i64, source: Option<&str>) -> String {
    let mut params = format!("c:{unix_ms}");
    if let Some(s) = source {
        params.push_str(",s:");
        params.push_str(s);
    }
    format!("\\{params}*{:02X}\\", checksum(&params))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIS: &str = "!AIVDM,1,1,,B,15N9wEPP01G?h>PKAMfbkwvH086q,0*35";

    #[test]
    fn line_without_a_tag_block_is_unchanged() {
        assert_eq!(split_tag_block(AIS), Ok((None, AIS)));
    }

    #[test]
    fn reads_time_and_source() {
        let line = format!(
            "\\s:2573345,c:1793741652*{:02X}\\{AIS}",
            checksum("s:2573345,c:1793741652")
        );
        let (tag, sentence) = split_tag_block(&line).unwrap();
        let tag = tag.unwrap();
        assert_eq!(tag.unix_ms, Some(1_793_741_652_000));
        assert_eq!(tag.source, Some("2573345"));
        assert_eq!(sentence, AIS);
    }

    #[test]
    fn milliseconds_are_kept() {
        let (tag, _) = split_tag_block("\\c:1793741652123\\$GPHDT,1.0,T").unwrap();
        assert_eq!(tag.unwrap().unix_ms, Some(1_793_741_652_123));
    }

    #[test]
    fn write_then_split_round_trips() {
        let line = format!(
            "{}{AIS}",
            write_tag_block(1_793_741_652_123, Some("window"))
        );
        assert_eq!(
            line,
            format!(
                "\\c:1793741652123,s:window*{:02X}\\{AIS}",
                checksum("c:1793741652123,s:window")
            )
        );
        let (tag, sentence) = split_tag_block(&line).unwrap();
        assert_eq!(
            tag,
            Some(TagBlock {
                unix_ms: Some(1_793_741_652_123),
                source: Some("window")
            })
        );
        assert_eq!(sentence, AIS);
        // The recorder's output.
        assert_eq!(
            write_tag_block(1_793_741_652_123, None),
            "\\c:1793741652123*66\\"
        );
    }

    #[test]
    fn rejects_malformed_blocks() {
        assert_eq!(split_tag_block("\\c:1"), Err(Error::BadTagBlock));
        assert_eq!(
            split_tag_block("\\c:12x\\$GPHDT,1,T"),
            Err(Error::BadTagBlock)
        );
        assert_eq!(
            split_tag_block("\\c:-5\\$GPHDT,1,T"),
            Err(Error::BadTagBlock)
        );
        assert_eq!(split_tag_block("\\c\\$GPHDT,1,T"), Err(Error::BadTagBlock));
        assert_eq!(
            split_tag_block("\\c:99999999999999999999\\$GPHDT,1,T"),
            Err(Error::BadTagBlock)
        );
        assert_eq!(
            split_tag_block("\\c:1*5\\$GPHDT,1,T"),
            Err(Error::BadChecksum)
        );
        assert!(matches!(
            split_tag_block("\\c:1*00\\$GPHDT,1,T"),
            Err(Error::ChecksumMismatch { .. })
        ));
    }

    #[test]
    fn parse_skips_a_tag_block() {
        let tagged = format!("{}$GPHDT,271.5,T", write_tag_block(1_793_741_652_000, None));
        assert_eq!(
            crate::parse(&tagged).unwrap(),
            crate::parse("$GPHDT,271.5,T").unwrap()
        );
        assert_eq!(
            crate::parse("\\c:1*00\\$GPHDT,271.5,T").map(|_| ()),
            Err(Error::ChecksumMismatch {
                expected: 0,
                computed: checksum("c:1")
            })
        );
    }
}
