//! The boat in the water (FR-DAT-011): MTW (water temperature), VHW (speed through the water),
//! VLW (the log), VDR (the current).
//!
//! ```text
//! $YXMTW,11.5,C*hh                                   water temperature, °C
//! $VWVHW,270.0,T,255.0,M,5.40,N,10.00,K*hh            heading true, magnetic; speed, knots, km/h
//! $VWVLW,1203.40,N,12.10,N*hh                         total and trip distance through the
//!                                                     water, nautical miles (NMEA 3: then the
//!                                                     same over the ground)
//! $IIVDR,045.0,T,030.0,M,1.2,N*hh                     current toward (set) true, magnetic;
//!                                                     drift, knots
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};
use units::KMH_PER_KNOT;

/// MTW: the water's temperature, °C.
#[derive(Debug, Clone, PartialEq)]
pub struct Mtw {
    pub celsius: Option<f64>,
}

impl Body for Mtw {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        f.unit(1, "C")?;
        Ok(Mtw {
            celsius: f.f64(0, "temperature")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let t = fields::fmt_f64(self.celsius, 1);
        let unit = fields::fmt_unit(&t, "C");
        vec![t, unit]
    }
}

/// VHW: speed through the water (and the heading it was measured on).
#[derive(Debug, Clone, PartialEq)]
pub struct Vhw {
    pub heading_true_deg: Option<f64>,
    pub heading_magnetic_deg: Option<f64>,
    /// From the knots field, or the km/h one if that's all there is.
    pub speed_knots: Option<f64>,
}

impl Body for Vhw {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        for (i, unit) in [(1, "T"), (3, "M"), (5, "N"), (7, "K")] {
            f.unit(i, unit)?;
        }
        let knots = f.non_negative(4, "speed (knots)")?;
        let kmh = f.non_negative(6, "speed (km/h)")?;
        Ok(Vhw {
            heading_true_deg: f.heading(0, "heading (true)")?,
            heading_magnetic_deg: f.heading(2, "heading (magnetic)")?,
            speed_knots: knots.or(kmh.map(|v| v / KMH_PER_KNOT)),
        })
    }

    /// The knots only (see DBT).
    fn to_fields(&self) -> Vec<String> {
        let t = fields::fmt_heading(self.heading_true_deg);
        let m = fields::fmt_heading(self.heading_magnetic_deg);
        let n = fields::fmt_f64(self.speed_knots, 2);
        let [tu, mu, nu] = [
            fields::fmt_unit(&t, "T"),
            fields::fmt_unit(&m, "M"),
            fields::fmt_unit(&n, "N"),
        ];
        vec![t, tu, m, mu, n, nu, String::new(), String::new()]
    }
}

/// VLW: distance travelled through the water, nautical miles.
#[derive(Debug, Clone, PartialEq)]
pub struct Vlw {
    pub total_nm: Option<f64>,
    pub trip_nm: Option<f64>,
}

impl Body for Vlw {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        for (i, unit) in [(1, "N"), (3, "N"), (5, "N"), (7, "N")] {
            f.unit(i, unit)?;
        }
        // The ground distances (NMEA 3.0, fields 4-7) are checked but not kept.
        f.non_negative(4, "total (ground)")?;
        f.non_negative(6, "trip (ground)")?;
        Ok(Vlw {
            total_nm: f.non_negative(0, "total")?,
            trip_nm: f.non_negative(2, "trip")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let total = fields::fmt_f64(self.total_nm, 2);
        let trip = fields::fmt_f64(self.trip_nm, 2);
        let [tu, ru] = [fields::fmt_unit(&total, "N"), fields::fmt_unit(&trip, "N")];
        vec![total, tu, trip, ru]
    }
}

/// VDR: the current: the way it flows (set) and its speed (drift).
#[derive(Debug, Clone, PartialEq)]
pub struct Vdr {
    pub set_true_deg: Option<f64>,
    pub set_magnetic_deg: Option<f64>,
    pub drift_knots: Option<f64>,
}

impl Body for Vdr {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        for (i, unit) in [(1, "T"), (3, "M"), (5, "N")] {
            f.unit(i, unit)?;
        }
        Ok(Vdr {
            set_true_deg: f.heading(0, "set (true)")?,
            set_magnetic_deg: f.heading(2, "set (magnetic)")?,
            drift_knots: f.non_negative(4, "drift")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let t = fields::fmt_heading(self.set_true_deg);
        let m = fields::fmt_heading(self.set_magnetic_deg);
        let n = fields::fmt_f64(self.drift_knots, 1);
        let [tu, mu, nu] = [
            fields::fmt_unit(&t, "T"),
            fields::fmt_unit(&m, "M"),
            fields::fmt_unit(&n, "N"),
        ];
        vec![t, tu, m, mu, n, nu]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, parse};

    #[test]
    fn each_reads() {
        let Message::Mtw(m) = parse("$YXMTW,11.5,C").unwrap().message else {
            panic!()
        };
        assert_eq!(m.celsius, Some(11.5));
        let Message::Vhw(v) = parse("$VWVHW,270.0,T,255.0,M,5.40,N,10.00,K")
            .unwrap()
            .message
        else {
            panic!()
        };
        assert_eq!(
            (v.heading_true_deg, v.speed_knots),
            (Some(270.0), Some(5.4))
        );
        let Message::Vhw(v) = parse("$VWVHW,,,,,,,18.52,K").unwrap().message else {
            panic!()
        };
        assert!((v.speed_knots.unwrap() - 10.0).abs() < 1e-9);
        let Message::Vlw(l) = parse("$VWVLW,1203.40,N,12.10,N").unwrap().message else {
            panic!()
        };
        assert_eq!((l.total_nm, l.trip_nm), (Some(1203.4), Some(12.1)));
        let Message::Vdr(d) = parse("$IIVDR,045.0,T,030.0,M,1.2,N").unwrap().message else {
            panic!()
        };
        assert_eq!(
            (d.set_true_deg, d.set_magnetic_deg, d.drift_knots),
            (Some(45.0), Some(30.0), Some(1.2))
        );
        assert!(parse("$YXMTW,11.5,F").is_err());
    }
}
