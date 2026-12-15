//! The proleptic Gregorian calendar as days since 1970-01-01, by Howard Hinnant's algorithms
//! (<https://howardhinnant.github.io/date_algorithms.html>), and unix seconds split into a UTC
//! date and time.
//!
//! Any input gives an answer: years are kept within a million either side of 0 and days to
//! match, so the arithmetic can't overflow.

/// The furthest year either way that the functions take; beyond, clamped.
pub const MOST_YEARS: i64 = 1_000_000;

/// Days in [`MOST_YEARS`] years, roughly: the furthest day either way.
const MOST_DAYS: i64 = MOST_YEARS * 366;

/// Days since 1970-01-01 of a date. A month outside 1 to 12 is clamped to it; a day past the
/// month's end runs on into the next (January 32 is February 1).
#[allow(
    clippy::arithmetic_side_effects,
    reason = "year clamped to a million, month to 1-12, day to a u32: far inside i64"
)]
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = year.clamp(-MOST_YEARS, MOST_YEARS);
    let m = i64::from(month.clamp(1, 12));
    let y = if m <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400; // year of era, 0..=399
    let mp = (m + 9) % 12; // month from March, 0..=11
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1; // day of the year from March 1
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // day of era
    era * 146_097 + doe - 719_468
}

/// The date (year, month 1-12, day 1-31) of a day since 1970-01-01.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "days clamped to a million years: far inside i64"
)]
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days.clamp(-MOST_DAYS, MOST_DAYS) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097; // day of era, 0..=146_096
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // year of era
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of the year from March 1
    let mp = (5 * doy + 2) / 153; // month from March, 0..=11
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    // Both fit: month 1..=12, day 1..=31.
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// A moment in UTC, to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utc {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Utc {
    /// From unix seconds (since 1970-01-01 00:00 UTC; leap seconds aren't counted).
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "divisions and remainders by non-zero constants"
    )]
    pub fn from_unix(secs: i64) -> Utc {
        let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
        let rest = u32::try_from(secs.rem_euclid(86_400)).unwrap_or(0);
        Utc {
            year,
            month,
            day,
            hour: rest / 3600,
            minute: rest / 60 % 60,
            second: rest % 60,
        }
    }

    /// Unix seconds.
    #[allow(
        clippy::arithmetic_side_effects,
        reason = "days within a million years, times 86,400 and the time of day: inside i64"
    )]
    pub fn unix(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day) * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
    }

    /// ISO 8601: "2026-12-09T18:04:05Z".
    pub fn iso8601(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn known_days() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        // A leap day, and a century that isn't a leap year.
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(civil_from_days(days_from_civil(2100, 2, 29)), (2100, 3, 1));
        assert_eq!(days_from_civil(2026, 1, 32), days_from_civil(2026, 2, 1));
    }

    #[test]
    fn a_moment_in_iso_8601() {
        let t = Utc::from_unix(1_765_303_445);
        assert_eq!(t.iso8601(), "2025-12-09T18:04:05Z");
        assert_eq!(t.unix(), 1_765_303_445);
        assert_eq!(Utc::from_unix(-1).iso8601(), "1969-12-31T23:59:59Z");
    }

    #[test]
    fn any_input_gives_an_answer() {
        for v in [i64::MIN, i64::MAX, 0] {
            let _ = civil_from_days(v);
            let _ = days_from_civil(v, u32::MAX, u32::MAX);
            let _ = Utc::from_unix(v).iso8601();
        }
    }

    proptest! {
        #[test]
        fn days_round_trip(days in -MOST_DAYS / 2..MOST_DAYS / 2) {
            let (y, m, d) = civil_from_days(days);
            prop_assert!((1..=12).contains(&m) && (1..=31).contains(&d));
            prop_assert_eq!(days_from_civil(y, m, d), days);
        }
    }
}
