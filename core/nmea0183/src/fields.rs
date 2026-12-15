//! Field types shared by many sentences, and helpers to parse and format them.
//!
//! All parsing here is strict: input comes from the outside world (FR-DAT-009), so a
//! field is either exactly what the standard allows or it's an error. Never a guess.

pub use latlon::LatLon;

use crate::FixMode;
use crate::error::Error;

/// UTC time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcTime {
    pub hour: u8,
    pub minute: u8,
    /// 0–60 (60 only during a leap second).
    pub second: u8,
    pub millis: u16,
}

/// Calendar date (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    /// Full year. NMEA only sends two digits: 80–99 → 1980–1999, 00–79 → 2000–2079.
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Date {
    /// The date, if it is one (31 February isn't).
    pub(crate) fn new(year: u16, month: u8, day: u8) -> Option<Date> {
        let leap =
            year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => return None,
        };
        (1..=days)
            .contains(&day)
            .then_some(Date { year, month, day })
    }
}

/// Read access to a sentence's fields, with error messages that name the field.
///
/// Missing trailing fields read as empty. Older devices send fewer fields (e.g. RMC
/// without the mode indicator from NMEA 2.3), and "empty" already means "not available".
pub(crate) struct Fields<'a> {
    sentence: &'static str,
    items: &'a [&'a str],
}

impl<'a> Fields<'a> {
    pub fn new(sentence: &'static str, items: &'a [&'a str]) -> Self {
        Fields { sentence, items }
    }

    /// How many fields the sentence actually has (for GSV's variable length).
    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// The raw text of field `i`, or `""` if the sentence is shorter.
    pub fn str(&self, i: usize) -> &'a str {
        self.items.get(i).copied().unwrap_or_default()
    }

    pub fn invalid(&self, field: &'static str, i: usize) -> Error {
        Error::InvalidField {
            sentence: self.sentence,
            field,
            value: self.str(i).to_string(),
        }
    }

    /// `Ok(None)`: an empty field; `Err`: garbage (the sentence is rejected).
    pub fn f64(&self, i: usize, field: &'static str) -> Result<Option<f64>, Error> {
        self.optional(i, field, parse_decimal)
    }

    pub fn u8(&self, i: usize, field: &'static str) -> Result<Option<u8>, Error> {
        self.optional(i, field, |s| {
            digits_only(s).then(|| s.parse().ok()).flatten()
        })
    }

    /// One hex digit, `0`-`F`: NMEA 4.10's signal and system IDs (BeiDou's B3A is `B`).
    pub fn hex_digit(&self, i: usize, field: &'static str) -> Result<Option<u8>, Error> {
        self.optional(i, field, |s| {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => c.to_digit(16).and_then(|d| u8::try_from(d).ok()),
                _ => None,
            }
        })
    }

    pub fn u16(&self, i: usize, field: &'static str) -> Result<Option<u16>, Error> {
        self.optional(i, field, |s| {
            digits_only(s).then(|| s.parse().ok()).flatten()
        })
    }

    /// `[-]digits`, e.g. the local zone hours in ZDA.
    pub fn i8(&self, i: usize, field: &'static str) -> Result<Option<i8>, Error> {
        self.optional(i, field, |s| {
            digits_only(s.strip_prefix('-').unwrap_or(s))
                .then(|| s.parse().ok())
                .flatten()
        })
    }

    pub fn time(&self, i: usize) -> Result<Option<UtcTime>, Error> {
        self.optional(i, "time", parse_time)
    }

    pub fn date(&self, i: usize) -> Result<Option<Date>, Error> {
        self.optional(i, "date", parse_date)
    }

    /// Field `i` as a single character, e.g. a status flag.
    pub fn char(&self, i: usize, field: &'static str) -> Result<Option<char>, Error> {
        self.optional(i, field, |s| {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(c),
                _ => None,
            }
        })
    }

    /// A value that can't be negative: a speed, a DOP, ...
    pub fn non_negative(&self, i: usize, field: &'static str) -> Result<Option<f64>, Error> {
        match self.f64(i, field)? {
            Some(v) if v < 0.0 => Err(self.invalid(field, i)),
            other => Ok(other),
        }
    }

    /// Status flag (RMC, GLL): `A` (data valid) → true, `V` (warning) or empty → false.
    pub fn status(&self, i: usize) -> Result<bool, Error> {
        match self.str(i) {
            "A" => Ok(true),
            "V" | "" => Ok(false),
            _ => Err(self.invalid("status", i)),
        }
    }

    /// Mode indicator (RMC, GLL, VTG; NMEA 2.3+). Empty from older devices.
    pub fn mode(&self, i: usize) -> Result<Option<FixMode>, Error> {
        match self.char(i, "mode")? {
            None => Ok(None),
            Some(c) => FixMode::from_char(c)
                .map(Some)
                .ok_or_else(|| self.invalid("mode", i)),
        }
    }

    /// A unit letter (`T`, `M`, `N`, ...) that must be exactly `unit` or empty. It
    /// carries no information, so callers check it rather than store it.
    pub fn unit(&self, i: usize, unit: &'static str) -> Result<(), Error> {
        let s = self.str(i);
        if s.is_empty() || s == unit {
            Ok(())
        } else {
            Err(self.invalid(unit, i))
        }
    }

    /// A heading or course in degrees, 0 ≤ x < 360 (HDT, HDM, HDG).
    pub fn heading(&self, i: usize, field: &'static str) -> Result<Option<f64>, Error> {
        match self.f64(i, field)? {
            Some(v) if !(0.0..360.0).contains(&v) => Err(self.invalid(field, i)),
            other => Ok(other),
        }
    }

    /// Two fields starting at `i`: an unsigned angle and `E`/`W`, as east-positive degrees.
    /// Used for magnetic variation and deviation. An empty angle means "not available",
    /// whatever the letter says. The angle must be 0–180; a negative one is rejected,
    /// since the sign belongs in the letter.
    pub fn east_west(
        &self,
        i: usize,
        field: &'static str,
        side_field: &'static str,
    ) -> Result<Option<f64>, Error> {
        let side = i.saturating_add(1);
        match (self.f64(i, field)?, self.str(side)) {
            (None, _) => Ok(None),
            (Some(v), _) if !(0.0..=180.0).contains(&v) => Err(self.invalid(field, i)),
            (Some(v), "E") => Ok(Some(v)),
            (Some(v), "W") => Ok(Some(-v)),
            (Some(_), _) => Err(self.invalid(side_field, side)),
        }
    }

    /// Four fields starting at `i`: latitude, N/S, longitude, E/W.
    /// All four empty means "no position"; anything in between is an error.
    pub fn lat_lon(&self, i: usize) -> Result<Option<LatLon>, Error> {
        let [ns, lon_at, ew, end] = [1, 2, 3, 4].map(|k| i.saturating_add(k));
        if (i..end).all(|j| self.str(j).is_empty()) {
            return Ok(None);
        }
        let lat = parse_coordinate(self.str(i), 90.0).ok_or_else(|| self.invalid("latitude", i))?;
        let lat = match self.str(ns) {
            "N" => lat,
            "S" => -lat,
            _ => return Err(self.invalid("N/S", ns)),
        };
        let lon = parse_coordinate(self.str(lon_at), 180.0)
            .ok_or_else(|| self.invalid("longitude", lon_at))?;
        let lon = match self.str(ew) {
            "E" => lon,
            "W" => -lon,
            _ => return Err(self.invalid("E/W", ew)),
        };
        Ok(Some(LatLon { lat, lon }))
    }

    fn optional<T>(
        &self,
        i: usize,
        field: &'static str,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Result<Option<T>, Error> {
        let s = self.str(i);
        if s.is_empty() {
            return Ok(None);
        }
        parse(s).map(Some).ok_or_else(|| self.invalid(field, i))
    }
}

fn digits_only(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `[-]digits[.digits]` only. Rust's own `str::parse::<f64>` would also accept `inf`,
/// `NaN` and `1e5`, which have no business in an NMEA field.
pub(crate) fn parse_decimal(s: &str) -> Option<f64> {
    let unsigned = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if (int.is_empty() && frac.is_empty()) || !digits(int) || !digits(frac) {
        return None;
    }
    s.parse().ok().filter(|v: &f64| v.is_finite())
}

/// `dddmm.mmmm` (degrees and decimal minutes) → decimal degrees, without sign.
fn parse_coordinate(s: &str, max_degrees: f64) -> Option<f64> {
    if s.starts_with('-') {
        return None;
    }
    let raw = parse_decimal(s)?;
    let degrees = (raw / 100.0).trunc();
    let minutes = raw - degrees * 100.0;
    let value = degrees + minutes / 60.0;
    (minutes < 60.0 && value <= max_degrees).then_some(value)
}

/// `hhmmss[.sss]`
fn parse_time(s: &str) -> Option<UtcTime> {
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    if int.len() != 6 || !digits_only(int) || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let two = |at: usize| int.get(at..)?.get(..2)?.parse::<u8>().ok();
    let (hour, minute, second) = (two(0)?, two(2)?, two(4)?);
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // First three fraction digits, padded with zeros: ".5" → 500 ms.
    let millis: String = frac.chars().chain(std::iter::repeat('0')).take(3).collect();
    let millis = millis.parse::<u16>().ok()?;
    Some(UtcTime {
        hour,
        minute,
        second,
        millis,
    })
}

/// `ddmmyy`
fn parse_date(s: &str) -> Option<Date> {
    if s.len() != 6 || !digits_only(s) {
        return None;
    }
    let two = |at: usize| s.get(at..)?.get(..2)?.parse::<u8>().ok();
    let (day, month, yy) = (two(0)?, two(2)?, two(4)?);
    let century: u16 = if yy >= 80 { 1900 } else { 2000 };
    // Two digits, so at most 2079.
    let year = century.saturating_add(u16::from(yy));
    Date::new(year, month, day)
}

// ---- Formatting (for the encoder / simulator) ----

/// Four strings: latitude, N/S, longitude, E/W, with minutes to 4 decimals (~0.2 m).
pub(crate) fn fmt_lat_lon(pos: Option<LatLon>) -> [String; 4] {
    match pos {
        None => Default::default(),
        Some(p) => {
            let (lat, ns) = fmt_coordinate(p.lat, 2, 'N', 'S');
            let (lon, ew) = fmt_coordinate(p.lon, 3, 'E', 'W');
            [lat, ns, lon, ew]
        }
    }
}

fn fmt_coordinate(value: f64, degree_digits: usize, pos: char, neg: char) -> (String, String) {
    // Work in whole 1/10000ths of a minute so rounding can never produce "60.0000".
    let units = (value.abs() * 60.0 * 10_000.0).round() as u64;
    // Pick the hemisphere *after* rounding: a value that rounds to zero is always
    // N/E, or encoding it, parsing it back (-0.0) and encoding again would flip
    // S → N. Found by fuzzing.
    let hemisphere = if value < 0.0 && units > 0 { neg } else { pos };
    let degrees = units / 600_000;
    let minutes = units % 600_000;
    let text = format!(
        "{degrees:0degree_digits$}{:02}.{:04}",
        minutes / 10_000,
        minutes % 10_000
    );
    (text, hemisphere.to_string())
}

pub(crate) fn fmt_time(t: Option<UtcTime>) -> String {
    t.map(|t| {
        format!(
            "{:02}{:02}{:02}.{:02}",
            t.hour,
            t.minute,
            t.second,
            t.millis / 10
        )
    })
    .unwrap_or_default()
}

pub(crate) fn fmt_date(d: Option<Date>) -> String {
    d.map(|d| format!("{:02}{:02}{:02}", d.day, d.month, d.year % 100))
        .unwrap_or_default()
}

pub(crate) fn fmt_f64(v: Option<f64>, decimals: usize) -> String {
    v.map(|v| format!("{v:.decimals$}")).unwrap_or_default()
}

/// `v` rounded to 0.1, the precision most fields are sent with.
///
/// For a huge value, `v * 10` would overflow to infinity and we'd send "inf". Such a
/// value has no tenths to round anyway, so it is returned as it is. Found by fuzzing.
pub(crate) fn round_tenths(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r.is_finite() { r } else { v }
}

/// A heading to 0.1°, wrapping so 359.96° goes out as `0.0`, not `360.0` (which
/// [`Fields::heading`] would reject).
pub(crate) fn fmt_heading(deg: Option<f64>) -> String {
    fmt_f64(deg.map(|d| round_tenths(d).rem_euclid(360.0)), 1)
}

/// The two strings for [`Fields::east_west`]: unsigned angle to 0.1°, and `E`/`W`.
pub(crate) fn fmt_east_west(deg: Option<f64>) -> [String; 2] {
    match deg {
        None => Default::default(),
        Some(v) => {
            // Round first, then pick the letter, so 0.03° W goes out as "0.0,E" (see
            // `fmt_coordinate`).
            let v = round_tenths(v);
            [
                fmt_f64(Some(v.abs()), 1),
                if v < 0.0 { "W" } else { "E" }.to_string(),
            ]
        }
    }
}

pub(crate) fn fmt_status(valid: bool) -> String {
    if valid { "A" } else { "V" }.to_string()
}

pub(crate) fn fmt_mode(mode: Option<FixMode>) -> String {
    mode.map(|m| m.as_char().to_string()).unwrap_or_default()
}

/// The unit letter that goes after `value`: present only when the value is.
pub(crate) fn fmt_unit(value: &str, unit: &str) -> String {
    if value.is_empty() { "" } else { unit }.to_string()
}

pub(crate) fn fmt_opt<T: ToString>(v: Option<T>) -> String {
    v.map(|v| v.to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_is_strict() {
        assert_eq!(parse_decimal("12.5"), Some(12.5));
        assert_eq!(parse_decimal("-0.75"), Some(-0.75));
        assert_eq!(parse_decimal("7"), Some(7.0));
        assert_eq!(parse_decimal(".5"), Some(0.5));
        for bad in [
            "", "-", ".", "1e5", "inf", "NaN", "+1", "1.2.3", " 1", "--1",
        ] {
            assert_eq!(parse_decimal(bad), None, "{bad:?} should be rejected");
        }
    }

    #[test]
    fn coordinates() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(
            parse_coordinate("4807.038", 90.0).unwrap(),
            48.0 + 7.038 / 60.0
        ));
        assert!(close(
            parse_coordinate("01131.000", 180.0).unwrap(),
            11.0 + 31.0 / 60.0
        ));
        assert_eq!(parse_coordinate("4860.000", 90.0), None); // 60 minutes
        assert_eq!(parse_coordinate("9100.000", 90.0), None); // > 90°
        assert_eq!(parse_coordinate("-4807.038", 90.0), None);
    }

    #[test]
    fn time_and_date() {
        let t = parse_time("123519.5").unwrap();
        assert_eq!((t.hour, t.minute, t.second, t.millis), (12, 35, 19, 500));
        assert_eq!(parse_time("123519").unwrap().millis, 0);
        assert_eq!(parse_time("240000"), None);
        assert_eq!(parse_time("12351"), None);
        assert_eq!(parse_time("12a519"), None);

        assert_eq!(
            parse_date("230394"),
            Some(Date {
                year: 1994,
                month: 3,
                day: 23
            })
        );
        assert_eq!(parse_date("161026").unwrap().year, 2026);
        assert_eq!(parse_date("001026"), None);
        assert_eq!(parse_date("161326"), None);
        assert_eq!(parse_date("310426"), None);
        assert_eq!(parse_date("290226"), None);
        assert_eq!(parse_date("290224").map(|d| d.day), Some(29));
        assert_eq!(parse_date("310126").map(|d| d.day), Some(31));
    }

    #[test]
    fn values_that_round_to_zero_have_no_sign() {
        // Regression tests for a fuzzer find: these used to encode as "S"/"W" and then,
        // after a parse → encode round trip, as "N"/"E".
        let [lat, ns, lon, ew] = fmt_lat_lon(Some(LatLon {
            lat: -1e-9,
            lon: -1e-9,
        }));
        assert_eq!([lat, ns, lon, ew], ["0000.0000", "N", "00000.0000", "E"]);
        assert_eq!(fmt_east_west(Some(-0.031)), ["0.0", "E"]);
        assert_eq!(fmt_east_west(Some(-0.05)), ["0.1", "W"]);
    }

    #[test]
    fn coordinate_formatting_never_shows_60_minutes() {
        // 0.99999999° rounds up to the next whole degree, not "0060.0000".
        let [lat, ns, lon, ew] = fmt_lat_lon(Some(LatLon {
            lat: 0.999_999_999,
            lon: -11.516_666_667,
        }));
        assert_eq!((lat.as_str(), ns.as_str()), ("0100.0000", "N"));
        assert_eq!((lon.as_str(), ew.as_str()), ("01131.0000", "W"));
    }
}
