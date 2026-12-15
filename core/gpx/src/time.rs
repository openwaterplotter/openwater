//! GPX times: ISO 8601 in UTC ("2026-11-07T18:25:00Z"), to and from unix seconds, without a
//! date library (only the proleptic Gregorian calendar is needed).

use units::calendar::{civil_from_days, days_from_civil};

/// Unix seconds from an ISO 8601 date and time: "2026-11-07T18:25:00Z", with or without
/// fractions of a second, "Z" or an offset ("+02:00", "-0700"); none: UTC. None if it isn't one.
pub fn parse_time(text: &str) -> Option<f64> {
    let t = text.trim();
    let num = |s: Option<&str>| s.and_then(|s| s.parse::<i64>().ok());
    let (date, rest) = t.split_once(['T', 't', ' '])?;
    let mut d = date.split('-');
    let (y, m, day) = (num(d.next())?, num(d.next())?, num(d.next())?);
    let (m, day) = (u32::try_from(m).ok()?, u32::try_from(day).ok()?);
    // Years outside 0-9999 aren't ISO 8601's, and a huge one would overflow the arithmetic.
    if d.next().is_some()
        || !(0..=9999).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&day)
        // Not a day of that month (31 February comes back as 3 March).
        || civil_from_days(days_from_civil(y, m, day)) != (y, m, day)
    {
        return None;
    }
    // The zone: "Z", or a sign and hours (and minutes) after the time.
    let (clock, offset_s) = if let Some(c) = rest.strip_suffix(['Z', 'z']) {
        (c, 0)
    } else if let Some(i) = rest.rfind(['+', '-']) {
        let (c, zone) = rest.split_at(i);
        let digits: String = zone.chars().filter(char::is_ascii_digit).collect();
        let (hh, mm) = match digits.len() {
            2 => (num(Some(&digits))?, 0),
            4 => (num(digits.get(..2))?, num(digits.get(2..))?),
            _ => return None,
        };
        let east = seconds(hh, mm)?;
        (
            c,
            if zone.starts_with('-') {
                east.checked_neg()?
            } else {
                east
            },
        )
    } else {
        (rest, 0)
    };
    let mut c = clock.split(':');
    let (hh, mm) = (num(c.next())?, num(c.next())?);
    let sec: f64 = c.next().unwrap_or("0").parse().ok()?;
    if c.next().is_some() || !(0..=23).contains(&hh) || !(0..=59).contains(&mm) {
        return None;
    }
    if !(0.0..61.0).contains(&sec) {
        return None;
    }
    let days = days_from_civil(y, m, day);
    let s = days
        .checked_mul(86_400)?
        .checked_add(seconds(hh, mm)?)?
        .checked_sub(offset_s)?;
    Some(s as f64 + sec)
}

/// Seconds in `h` hours and `m` minutes; None if too many to count.
fn seconds(h: i64, m: i64) -> Option<i64> {
    h.checked_mul(3600)?.checked_add(m.checked_mul(60)?)
}

/// ISO 8601 in UTC to the second, as GPX writes it: "2026-11-07T18:25:00Z". None for a time
/// that isn't a finite number or is outside years 0-9999.
pub fn format_time(unix: f64) -> Option<String> {
    if !unix.is_finite() {
        return None;
    }
    let s = unix.round() as i64;
    let (days, secs) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    if !(0..=9999).contains(&y) {
        return None;
    }
    Some(format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_in_their_usual_forms() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(parse_time("2026-11-07T18:25:00Z"), Some(1_794_075_900.0));
        assert_eq!(parse_time("2026-11-07T18:25:00.5Z"), Some(1_794_075_900.5));
        assert_eq!(
            parse_time("2026-11-07T10:25:00-08:00"),
            Some(1_794_075_900.0)
        );
        assert_eq!(
            parse_time("2026-11-07T19:25:00+0100"),
            Some(1_794_075_900.0)
        );
        assert_eq!(parse_time("2026-11-07T18:25:00"), Some(1_794_075_900.0));
        assert!(parse_time("2024-02-29T00:00:00Z").is_some());
        for bad in [
            "",
            "yesterday",
            "2026-13-01T00:00:00Z",
            "2026-11-07",
            "2026-11-07T25:00:00Z",
            "2026-02-29T00:00:00Z",
            "2026-11-31T00:00:00Z",
            // Found by fuzzing: a year this big overflowed.
            "2777777777777777777-11-07T18:25:00Z",
            "10000-01-01T00:00:00Z",
        ] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn times_are_written_in_utc_and_read_back() {
        assert_eq!(
            format_time(1_794_075_900.0).as_deref(),
            Some("2026-11-07T18:25:00Z")
        );
        assert_eq!(format_time(f64::NAN), None);
        for t in [0.0, 951_782_400.0, 1_794_075_900.0, -86_400.0] {
            assert_eq!(parse_time(&format_time(t).unwrap()), Some(t));
        }
    }
}
