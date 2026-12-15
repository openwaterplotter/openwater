//! The Yacht Devices RAW format: one CAN frame a line, as the gateway's time of day, R
//! (received from the bus) or T (sent to it), the 29-bit identifier and up to 8 data bytes,
//! all in hexadecimal:
//!
//! ```text
//! 17:33:21.107 R 19F51323 01 2F 30 70 00 2F 30 70
//! ```
//!
//! (YDWG-02 manual, appendix E.) Other gateways that speak it (e.g. the YDEN-02 and
//! several of its imitators) send the same.

use crate::{CanId, Error, Frame};

/// Whether the gateway saw the frame on the bus or put it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Received,
    Sent,
}

/// One line read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Milliseconds since midnight, by the gateway's clock (often not set: not to be trusted).
    pub time_ms: u32,
    pub direction: Direction,
    pub frame: Frame,
}

/// Read one line (without its line end).
pub fn parse(line: &str) -> Result<Line, Error> {
    let mut words = line.split_ascii_whitespace();
    let time_ms = words.next().and_then(time_of_day).ok_or(Error::NotRaw)?;
    let direction = match words.next() {
        Some("R") => Direction::Received,
        Some("T") => Direction::Sent,
        _ => return Err(Error::NotRaw),
    };
    let id = words
        .next()
        .filter(|w| (1..=8).contains(&w.len()) && hex_only(w))
        .and_then(|w| u32::from_str_radix(w, 16).ok())
        .filter(|id| *id < 1 << 29)
        .ok_or(Error::BadId)?;
    let mut data = Vec::with_capacity(8);
    for word in words {
        if data.len() == 8 {
            return Err(Error::TooLong);
        }
        let byte = Some(word)
            .filter(|w| w.len() == 2 && hex_only(w))
            .and_then(|w| u8::from_str_radix(w, 16).ok())
            .ok_or(Error::BadByte)?;
        data.push(byte);
    }
    Ok(Line {
        time_ms,
        direction,
        frame: Frame {
            id: CanId::from_raw(id),
            data,
        },
    })
}

/// Hex digits only: `from_str_radix` would also take a leading `+`.
fn hex_only(word: &str) -> bool {
    word.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether a line looks like this format (its first word starts with the hour, one or two
/// digits, and a colon): a quick test to tell it from NMEA 0183, which starts with `$` or `!`.
pub fn looks_like(line: &[u8]) -> bool {
    matches!(
        line,
        [b'0'..=b'9', b':', ..] | [b'0'..=b'9', b'0'..=b'9', b':', ..]
    )
}

/// A frame as the gateway would send it, `time_ms` after midnight.
pub fn encode(time_ms: u32, direction: Direction, frame: &Frame) -> String {
    use std::fmt::Write;
    let t = time_ms % 86_400_000;
    let mut s = format!(
        "{:02}:{:02}:{:02}.{:03} {} {:08X}",
        t / 3_600_000,
        t / 60_000 % 60,
        t / 1000 % 60,
        t % 1000,
        match direction {
            Direction::Received => 'R',
            Direction::Sent => 'T',
        },
        frame.id.to_raw()
    );
    for b in frame.data.iter().take(8) {
        // Writing into a String can't fail.
        let _ = write!(s, " {b:02X}");
    }
    s
}

/// `hh:mm:ss.ddd` (the fraction may be shorter or missing) as milliseconds.
fn time_of_day(word: &str) -> Option<u32> {
    let (hms, fraction) = word.split_once('.').unwrap_or((word, ""));
    let mut parts = hms.split(':');
    let mut number = |most: u32| {
        parts
            .next()
            .filter(|p| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|p| p.parse::<u32>().ok())
            .filter(|n| *n <= most)
    };
    let (h, m, s) = (number(23)?, number(59)?, number(60)?);
    if parts.next().is_some() || fraction.len() > 3 || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    // "1" is 100 ms, "12" 120 ms.
    let ms = format!("{fraction:0<3}").parse::<u32>().ok()?;
    // All checked above: at most a day's worth, well inside u32.
    let seconds = h
        .saturating_mul(3600)
        .saturating_add(m.saturating_mul(60))
        .saturating_add(s);
    Some(seconds.saturating_mul(1000).saturating_add(ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manuals_example() {
        let line = parse("17:33:21.107 R 19F51323 01 2F 30 70 00 2F 30 70").unwrap();
        assert_eq!(line.time_ms, ((17 * 60 + 33) * 60 + 21) * 1000 + 107);
        assert_eq!(line.direction, Direction::Received);
        assert_eq!(line.frame.id.pgn, 128_275);
        assert_eq!(line.frame.id.source, 0x23);
        assert_eq!(
            line.frame.data,
            [0x01, 0x2F, 0x30, 0x70, 0x00, 0x2F, 0x30, 0x70]
        );
        assert_eq!(
            encode(line.time_ms, line.direction, &line.frame),
            "17:33:21.107 R 19F51323 01 2F 30 70 00 2F 30 70"
        );
    }

    #[test]
    fn not_this_format() {
        for line in [
            "",
            "$GPGLL,4916.45,N,12311.12,W,225444,A,*1D",
            "17:33:21.107 X 19F51323 01",
            "17:33:21.107 R 3FFFFFFF 01",
            "17:33:21.107 R 19F51323 01 2F 30 70 00 2F 30 70 00",
            "17:33:21.107 R 19F51323 1",
            "25:00:00.000 R 19F51323",
            "17:33:21.1077 R 19F51323",
            "17:33:21.107 R +9F80102 01",
            "17:33:21.107 R 09F80102 +F",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
        assert!(looks_like(b"17:33:21.107 R 19F51323"));
        assert!(looks_like(b"7:33:21.107 R 19F51323"));
        assert!(parse("7:33:21.107 R 19F51323").is_ok());
        assert!(!looks_like(b"733:21.107 R 19F51323"));
        assert!(!looks_like(b"$GPGLL"));
    }

    proptest::proptest! {
        #[test]
        fn never_panics(line in "\\PC*") {
            let _ = parse(&line);
        }

        #[test]
        fn what_we_write_reads_back(
            ms in 0u32..86_400_000,
            raw in 0u32..(1 << 29),
            data in proptest::collection::vec(proptest::num::u8::ANY, 0..=8),
        ) {
            let frame = Frame { id: CanId::from_raw(raw), data };
            let line = parse(&encode(ms, Direction::Received, &frame)).unwrap();
            proptest::prop_assert_eq!(line.time_ms, ms);
            proptest::prop_assert_eq!(line.frame, frame);
        }
    }
}
