//! ZDA: Time and Date. UTC with a full four-digit year, plus the local time zone the
//! device is set to (FR-DAT-001). Unlike RMC's two-digit year, there's no century to
//! guess.
//!
//! ```text
//! $GPZDA,201530.00,04,07,2002,-05,30*4B
//!        │         │  │  │    │   └─ field 5: local zone minutes (same sign as hours)
//!        │         │  │  │    └─ field 4: local zone hours, -14..=14
//!        │         └ day, month, year ┘
//!        └─ field 0: UTC time
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Date, Fields, UtcTime};

#[derive(Debug, Clone, PartialEq)]
pub struct Zda {
    pub time: Option<UtcTime>,
    pub date: Option<Date>,
    /// Local time minus UTC, in minutes (e.g. -330 for "-05,30"). `None` if not sent.
    pub local_zone_offset_min: Option<i16>,
}

impl Body for Zda {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        Ok(Zda {
            time: f.time(0)?,
            date: date(f)?,
            local_zone_offset_min: zone(f)?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let (day, month, year) = match self.date {
            None => Default::default(),
            Some(d) => (
                format!("{:02}", d.day),
                format!("{:02}", d.month),
                format!("{:04}", d.year),
            ),
        };
        let (hours, minutes) = match self.local_zone_offset_min {
            None => Default::default(),
            Some(m) => {
                let sign = if m < 0 { "-" } else { "" };
                let abs = m.unsigned_abs();
                (format!("{sign}{:02}", abs / 60), format!("{:02}", abs % 60))
            }
        };
        vec![
            fields::fmt_time(self.time),
            day,
            month,
            year,
            hours,
            minutes,
        ]
    }
}

/// Fields 1–3. All empty is "no date"; anything in between is an error.
fn date(f: &Fields<'_>) -> Result<Option<Date>, Error> {
    if (1..=3).all(|i| f.str(i).is_empty()) {
        return Ok(None);
    }
    let day = f.u8(1, "day")?.filter(|d| (1..=31).contains(d));
    let month = f.u8(2, "month")?.filter(|m| (1..=12).contains(m));
    let year = f.u16(3, "year")?.filter(|_| f.str(3).len() == 4);
    // Any `None` (missing or out of range) falls to the error arm, which names the first bad
    // field.
    match (day, month, year) {
        (Some(day), Some(month), Some(year)) => Date::new(year, month, day)
            .map(Some)
            .ok_or_else(|| f.invalid("day", 1)),
        (None, _, _) => Err(f.invalid("day", 1)),
        (_, None, _) => Err(f.invalid("month", 2)),
        (_, _, None) => Err(f.invalid("year", 3)),
    }
}

/// Fields 4–5. The sign is on the hours, so "-00,30" is half an hour *behind* UTC:
/// the minus sign has to be read from the text, since -0 as a number is just 0.
fn zone(f: &Fields<'_>) -> Result<Option<i16>, Error> {
    let hours = match f.i8(4, "zone hours")? {
        // Kiribati's Line Islands are 14 hours ahead of UTC.
        Some(h) if !(-14..=14).contains(&h) => return Err(f.invalid("zone hours", 4)),
        h => h,
    };
    let minutes = match f.u8(5, "zone minutes")? {
        Some(m) if m > 59 => return Err(f.invalid("zone minutes", 5)),
        m => m,
    };
    Ok(match (hours, minutes) {
        (None, None) => None,
        (None, Some(_)) => return Err(f.invalid("zone hours", 4)),
        (Some(h), m) => {
            let m = i16::from(m.unwrap_or(0));
            let m = if f.str(4).starts_with('-') {
                m.saturating_neg()
            } else {
                m
            };
            // Both checked above: at most 13 × 60 + 59 minutes.
            Some(i16::from(h).saturating_mul(60).saturating_add(m))
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    fn zda(line: &str) -> Zda {
        let Message::Zda(zda) = parse(line).unwrap().message else {
            panic!("not ZDA: {line}")
        };
        zda
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    #[test]
    fn parses_the_classic_example() {
        let z = zda("$GPZDA,201530.00,04,07,2002,00,00*60");
        assert_eq!(
            z.time.map(|t| (t.hour, t.minute, t.second)),
            Some((20, 15, 30))
        );
        assert_eq!(
            z.date,
            Some(Date {
                year: 2002,
                month: 7,
                day: 4
            })
        );
        assert_eq!(z.local_zone_offset_min, Some(0));
    }

    #[test]
    fn local_zone() {
        assert_eq!(
            zda("$GPZDA,201530.00,04,07,2002,-05,30*4B").local_zone_offset_min,
            Some(-330)
        );
        assert_eq!(
            zda("$GPZDA,201530.00,04,07,2002,-00,30*4E").local_zone_offset_min,
            Some(-30)
        );
        assert_eq!(
            zda("$GPZDA,201530.00,04,07,2002,,*60").local_zone_offset_min,
            None
        );
        // Kiribati's Line Islands.
        assert_eq!(
            zda("$GPZDA,201530.00,04,07,2002,14,00").local_zone_offset_min,
            Some(840)
        );
        assert_eq!(
            zda("$GPZDA,201530.00,29,02,2000,,").date.map(|d| d.day),
            Some(29)
        );
    }

    #[test]
    fn time_only_is_fine() {
        assert_eq!(zda("$GPZDA,201530.00,,,,,*63").date, None);
    }

    #[test]
    fn rejects_bad_fields() {
        assert_eq!(rejected_field("$GPZDA,201530.00,04,,2002,,*67"), "month");
        assert_eq!(rejected_field("$GPZDA,201530.00,32,07,2002,,*65"), "day");
        assert_eq!(rejected_field("$GPZDA,201530.00,04,07,02,,*62"), "year");
        assert_eq!(
            rejected_field("$GPZDA,201530.00,04,07,2002,15,00"),
            "zone hours"
        );
        assert_eq!(rejected_field("$GPZDA,201530.00,31,02,2002,,"), "day");
        assert_eq!(rejected_field("$GPZDA,201530.00,29,02,2100,,"), "day");
        assert_eq!(
            rejected_field("$GPZDA,201530.00,04,07,2002,05,60*63"),
            "zone minutes"
        );
    }

    #[test]
    fn encode_then_parse_gives_the_same_values() {
        for line in [
            "$GPZDA,201530.00,04,07,2002,-05,30*4B",
            "$GPZDA,201530.00,04,07,2002,-00,30*4E",
            "$GPZDA,201530.00,04,07,2002,00,00*60",
            "$GPZDA,201530.00,,,,,*63",
        ] {
            assert_eq!(encode(Talker::GP, &Message::Zda(zda(line))), line);
        }
    }
}
