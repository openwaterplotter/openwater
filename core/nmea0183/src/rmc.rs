//! RMC: Recommended Minimum Specific GNSS Data. The main "where am I, how fast,
//! which way" sentence (FR-DAT-001).

use crate::error::Error;
use crate::fields::{self, Date, Fields, LatLon, UtcTime};
use crate::{Body, FixMode};

#[derive(Debug, Clone, PartialEq)]
pub struct Rmc {
    pub time: Option<UtcTime>,
    /// None when the status is `V` (the receiver's warning), as are the speed and course;
    /// the time, date and variation are kept.
    pub position: Option<LatLon>,
    pub sog_knots: Option<f64>,
    pub cog_true_deg: Option<f64>,
    pub date: Option<Date>,
    /// Magnetic variation, east positive.
    pub magnetic_variation_deg: Option<f64>,
    /// NMEA 2.3+ only; `None` from older devices.
    pub mode: Option<FixMode>,
}

impl Rmc {
    /// True when the receiver says the fix can be used for navigation.
    pub fn is_valid(&self) -> bool {
        self.position.is_some() && self.mode != Some(FixMode::NotValid)
    }
}

impl Body for Rmc {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let fix = f.status(1)?;
        Ok(Rmc {
            time: f.time(0)?,
            position: f.lat_lon(2)?.filter(|_| fix),
            sog_knots: f.non_negative(6, "speed")?.filter(|_| fix),
            cog_true_deg: f.heading(7, "course")?.filter(|_| fix),
            date: f.date(8)?,
            magnetic_variation_deg: f.east_west(9, "magnetic variation", "variation E/W")?,
            mode: f.mode(11)?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let [lat, ns, lon, ew] = fields::fmt_lat_lon(self.position);
        let [variation, variation_ew] = fields::fmt_east_west(self.magnetic_variation_deg);
        vec![
            fields::fmt_time(self.time),
            fields::fmt_status(
                self.position.is_some() || self.sog_knots.is_some() || self.cog_true_deg.is_some(),
            ),
            lat,
            ns,
            lon,
            ew,
            fields::fmt_f64(self.sog_knots, 1),
            fields::fmt_heading(self.cog_true_deg),
            fields::fmt_date(self.date),
            variation,
            variation_ew,
            fields::fmt_mode(self.mode),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    #[test]
    fn parses_the_classic_example() {
        let s =
            parse("$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A").unwrap();
        assert_eq!(s.talker, Talker::GP);
        let Message::Rmc(rmc) = s.message else {
            panic!("expected RMC, got {:?}", s.message)
        };
        assert_eq!(
            rmc.time.map(|t| (t.hour, t.minute, t.second)),
            Some((12, 35, 19))
        );
        let pos = rmc.position.unwrap();
        assert!((pos.lat - 48.1173).abs() < 1e-9);
        assert!((pos.lon - 11.516_666_666).abs() < 1e-6);
        assert_eq!(rmc.sog_knots, Some(22.4));
        assert_eq!(rmc.cog_true_deg, Some(84.4));
        assert_eq!(
            rmc.date,
            Some(Date {
                year: 1994,
                month: 3,
                day: 23
            })
        );
        assert_eq!(rmc.magnetic_variation_deg, Some(-3.1));
        assert_eq!(rmc.mode, None);
        assert!(rmc.is_valid());
    }

    #[test]
    fn no_fix_yet_parses_as_invalid_not_error() {
        // What a receiver sends before it has a fix: everything empty, status V, mode N.
        let s = parse("$GPRMC,,V,,,,,,,,,,N*53").unwrap();
        let Message::Rmc(rmc) = s.message else {
            panic!()
        };
        assert_eq!(rmc.position, None);
        assert!(!rmc.is_valid());
    }

    #[test]
    fn a_warning_leaves_out_the_fix_but_keeps_the_time() {
        // Some receivers send their last position with V when they lose the fix.
        let s =
            parse("$GPRMC,123519,V,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*7D").unwrap();
        let Message::Rmc(rmc) = s.message else {
            panic!()
        };
        assert_eq!(
            (rmc.position, rmc.sog_knots, rmc.cog_true_deg),
            (None, None, None)
        );
        assert!(rmc.time.is_some() && rmc.date.is_some());
        assert_eq!(rmc.magnetic_variation_deg, Some(-3.1));
        assert!(!rmc.is_valid());
    }

    #[test]
    fn rejects_garbage_fields() {
        let err = parse("$GPRMC,123519,X,4807.038,N,01131.000,E,022.4,084.4,230394,,").unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidField {
                field: "status",
                ..
            }
        ));
        let err = parse("$GPRMC,123519,A,4807.038,Q,01131.000,E,022.4,084.4,230394,,").unwrap_err();
        assert!(matches!(err, Error::InvalidField { field: "N/S", .. }));
        let err =
            parse("$GPRMC,123519,A,4807.038,N,01131.000,E,-1.0,084.4,230394,,*39").unwrap_err();
        assert!(matches!(err, Error::InvalidField { field: "speed", .. }));
        let err =
            parse("$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,360.0,230394,,*1C").unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidField {
                field: "course",
                ..
            }
        ));
    }

    #[test]
    fn encodes_exact_text() {
        let rmc = Rmc {
            time: Some(UtcTime {
                hour: 12,
                minute: 35,
                second: 19,
                millis: 0,
            }),
            position: Some(LatLon {
                lat: 48.1173,
                lon: 11.0 + 31.0 / 60.0,
            }),
            sog_knots: Some(22.4),
            cog_true_deg: Some(84.4),
            date: Some(Date {
                year: 1994,
                month: 3,
                day: 23,
            }),
            magnetic_variation_deg: Some(-3.1),
            mode: Some(FixMode::Autonomous),
        };
        assert_eq!(
            encode(Talker::GP, &Message::Rmc(rmc)),
            "$GPRMC,123519.00,A,4807.0380,N,01131.0000,E,22.4,84.4,230394,3.1,W,A*29"
        );
    }
}
