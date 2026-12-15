//! GGA: Global Positioning System Fix Data. Position plus fix quality, satellites and
//! altitude (FR-DAT-001; fix quality feeds FR-GPS-002).

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields, LatLon, UtcTime};

/// GGA quality indicator (field 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixQuality {
    Invalid = 0,
    Gps = 1,
    Dgps = 2,
    Pps = 3,
    RtkFixed = 4,
    RtkFloat = 5,
    Estimated = 6,
    Manual = 7,
    Simulation = 8,
}

impl FixQuality {
    pub fn from_digit(d: u8) -> Option<FixQuality> {
        use FixQuality::*;
        Some(match d {
            0 => Invalid,
            1 => Gps,
            2 => Dgps,
            3 => Pps,
            4 => RtkFixed,
            5 => RtkFloat,
            6 => Estimated,
            7 => Manual,
            8 => Simulation,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gga {
    pub time: Option<UtcTime>,
    pub position: Option<LatLon>,
    pub quality: FixQuality,
    pub satellites: Option<u8>,
    pub hdop: Option<f64>,
    /// Antenna altitude above mean sea level, metres.
    pub altitude_m: Option<f64>,
    /// Geoid separation (WGS-84 ellipsoid minus mean sea level), metres.
    pub geoid_separation_m: Option<f64>,
    pub dgps_age_s: Option<f64>,
    pub dgps_station: Option<u16>,
}

impl Body for Gga {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let quality = match f.u8(5, "quality")? {
            None => FixQuality::Invalid,
            Some(d) => FixQuality::from_digit(d).ok_or_else(|| f.invalid("quality", 5))?,
        };
        // Units fields (9 and 11, counting from 0) must be metres if present.
        for i in [9, 11] {
            if !matches!(f.str(i), "" | "M") {
                return Err(f.invalid("units", i));
            }
        }
        Ok(Gga {
            time: f.time(0)?,
            position: f.lat_lon(1)?,
            quality,
            satellites: f.u8(6, "satellites")?,
            hdop: f.non_negative(7, "HDOP")?,
            altitude_m: f.f64(8, "altitude")?,
            geoid_separation_m: f.f64(10, "geoid separation")?,
            dgps_age_s: f.f64(12, "DGPS age")?,
            dgps_station: f.u16(13, "DGPS station")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let [lat, ns, lon, ew] = fields::fmt_lat_lon(self.position);
        let metres = |v: Option<f64>| if v.is_some() { "M" } else { "" }.to_string();
        vec![
            fields::fmt_time(self.time),
            lat,
            ns,
            lon,
            ew,
            (self.quality as u8).to_string(),
            self.satellites
                .map(|n| format!("{n:02}"))
                .unwrap_or_default(),
            fields::fmt_f64(self.hdop, 1),
            fields::fmt_f64(self.altitude_m, 1),
            metres(self.altitude_m),
            fields::fmt_f64(self.geoid_separation_m, 1),
            metres(self.geoid_separation_m),
            fields::fmt_f64(self.dgps_age_s, 1),
            fields::fmt_opt(self.dgps_station),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, parse};

    use super::*;

    #[test]
    fn parses_the_classic_example() {
        let s = parse("$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47").unwrap();
        let Message::Gga(gga) = s.message else {
            panic!()
        };
        assert_eq!(gga.quality, FixQuality::Gps);
        assert_eq!(gga.satellites, Some(8));
        assert_eq!(gga.hdop, Some(0.9));
        assert_eq!(gga.altitude_m, Some(545.4));
        assert_eq!(gga.geoid_separation_m, Some(46.9));
        assert_eq!(gga.dgps_age_s, None);
        assert!((gga.position.unwrap().lat - 48.1173).abs() < 1e-9);
    }

    #[test]
    fn rejects_unknown_quality_and_units() {
        let err =
            parse("$GPGGA,123519,4807.038,N,01131.000,E,9,08,0.9,545.4,M,46.9,M,,").unwrap_err();
        assert!(matches!(
            err,
            Error::InvalidField {
                field: "quality",
                ..
            }
        ));
        let err =
            parse("$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,F,46.9,M,,").unwrap_err();
        assert!(matches!(err, Error::InvalidField { field: "units", .. }));
        let err =
            parse("$GPGGA,123519,4807.038,N,01131.000,E,1,08,-0.9,545.4,M,46.9,M,,").unwrap_err();
        assert!(matches!(err, Error::InvalidField { field: "HDOP", .. }));
    }
}
