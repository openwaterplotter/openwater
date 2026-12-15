//! GLL: Geographic Position, Latitude/Longitude. Position and time only; some
//! older plotters and AIS units send it instead of RMC (FR-DAT-001).
//!
//! ```text
//! $GPGLL,4916.45,N,12311.12,W,225444,A,A*5C
//!        └ lat, N/S, lon, E/W ┘ │    │ └─ field 6: mode (NMEA 2.3+)
//!                               │    └─ field 5: status, A = valid, V = warning
//!                               └─ field 4: UTC time
//! ```

use crate::error::Error;
use crate::fields::{self, Fields, LatLon, UtcTime};
use crate::{Body, FixMode};

#[derive(Debug, Clone, PartialEq)]
pub struct Gll {
    /// None when the status is `V` (the receiver's warning); the time is kept.
    pub position: Option<LatLon>,
    pub time: Option<UtcTime>,
    /// NMEA 2.3+ only; `None` from older devices.
    pub mode: Option<FixMode>,
}

impl Gll {
    /// True when the receiver says the fix can be used for navigation (same rule as
    /// [`crate::Rmc::is_valid`]).
    pub fn is_valid(&self) -> bool {
        self.position.is_some() && self.mode != Some(FixMode::NotValid)
    }
}

impl Body for Gll {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let fix = f.status(5)?;
        Ok(Gll {
            position: f.lat_lon(0)?.filter(|_| fix),
            time: f.time(4)?,
            mode: f.mode(6)?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let [lat, ns, lon, ew] = fields::fmt_lat_lon(self.position);
        vec![
            lat,
            ns,
            lon,
            ew,
            fields::fmt_time(self.time),
            fields::fmt_status(self.position.is_some()),
            fields::fmt_mode(self.mode),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    fn gll(line: &str) -> Gll {
        let Message::Gll(gll) = parse(line).unwrap().message else {
            panic!("not GLL: {line}")
        };
        gll
    }

    #[test]
    fn parses_the_classic_example() {
        // NMEA 2.0 style: the mode field is there but empty.
        let g = gll("$GPGLL,4916.45,N,12311.12,W,225444,A,*1D");
        let pos = g.position.unwrap();
        assert!((pos.lat - (49.0 + 16.45 / 60.0)).abs() < 1e-9);
        assert!((pos.lon + (123.0 + 11.12 / 60.0)).abs() < 1e-9);
        assert_eq!(
            g.time.map(|t| (t.hour, t.minute, t.second)),
            Some((22, 54, 44))
        );
        assert_eq!(g.mode, None);
        assert!(g.is_valid());

        let g = gll("$GPGLL,4916.45,N,12311.12,W,225444,A,A*5C");
        assert_eq!(g.mode, Some(FixMode::Autonomous));
    }

    #[test]
    fn no_fix_yet_parses_as_invalid_not_error() {
        let g = gll("$GPGLL,,,,,,V,N*64");
        assert_eq!(g.position, None);
        assert!(!g.is_valid());
        // A last position sent with V is left out.
        let g = gll("$GPGLL,4916.45,N,12311.12,W,225444,V,A*4B");
        assert_eq!(g.position, None);
        assert!(g.time.is_some());
    }

    #[test]
    fn rejects_bad_status() {
        let err = parse("$GPGLL,4916.45,N,12311.12,W,225444,X,A*45").unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidField {
                field: "status",
                ..
            }
        ));
    }

    #[test]
    fn encode_then_parse_gives_the_same_values() {
        let g = gll("$GPGLL,4916.45,N,12311.12,W,225444,A,A*5C");
        let line = encode(Talker::GP, &Message::Gll(g.clone()));
        assert_eq!(line, "$GPGLL,4916.4500,N,12311.1200,W,225444.00,A,A*72");
        assert_eq!(gll(&line), g);
    }
}
