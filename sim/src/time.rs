//! UTC date and time from the system clock, as the NMEA field types.
//!
//! The standard library only gives "seconds since 1970"; the calendar is the core's
//! (`units::calendar`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nmea0183::{Date, UtcTime};

pub fn now() -> (Date, UtcTime) {
    // A clock set before 1970 is the only failure; treat it as 1970.
    from_unix(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO),
    )
}

pub fn from_unix(since_epoch: Duration) -> (Date, UtcTime) {
    let u =
        units::calendar::Utc::from_unix(i64::try_from(since_epoch.as_secs()).unwrap_or(i64::MAX));
    // Each value here is known to fit (hour < 24, a millisecond < 1000).
    let time = UtcTime {
        hour: u.hour as u8,
        minute: u.minute as u8,
        second: u.second as u8,
        millis: since_epoch.subsec_millis() as u16,
    };
    let date = Date {
        year: u16::try_from(u.year).unwrap_or(u16::MAX),
        month: u8::try_from(u.month).unwrap_or(1),
        day: u8::try_from(u.day).unwrap_or(1),
    };
    (date, time)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: u16, m: u8, d: u8) -> Date {
        Date {
            year: y,
            month: m,
            day: d,
        }
    }

    #[test]
    fn known_dates() {
        let day = |n: u64| from_unix(Duration::from_secs(n * 86_400)).0;
        assert_eq!(day(0), date(1970, 1, 1));
        assert_eq!(day(59), date(1970, 3, 1));
        assert_eq!(day(11_016), date(2000, 2, 29)); // leap day, century rule
        assert_eq!(day(20_743), date(2026, 10, 17));
    }

    #[test]
    fn time_of_day() {
        let (d, t) = from_unix(Duration::from_millis(1_792_240_335_250));
        assert_eq!(d, date(2026, 10, 17));
        assert_eq!((t.hour, t.minute, t.second, t.millis), (12, 32, 15, 250));
    }
}
