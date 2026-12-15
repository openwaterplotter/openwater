//! Wind instruments (FR-DAT-011): MWV and MWD.
//!
//! ```text
//! $WIMWV,054.0,R,13.7,N,A*hh    angle off the bow (0-360, clockwise), R relative (apparent)
//!                               or T true (theoretical), speed, unit K/M/N/S, status A/V
//! $WIMWD,270.0,T,255.0,M,12.0,N,6.2,M*hh   wind from, true and magnetic; speed in knots
//!                               and m/s (true wind over the ground)
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};
use units::{KMH_PER_KNOT, MS_PER_KNOT};

const MPH_PER_KNOT: f64 = 1852.0 / 1609.344;

/// What an MWV angle is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindReference {
    /// Apparent: as felt on the moving boat.
    Relative,
    /// True (theoretical): as if the boat were still in the water.
    True,
}

/// MWV: wind angle off the bow and speed.
#[derive(Debug, Clone, PartialEq)]
pub struct Mwv {
    /// Degrees clockwise from the bow, 0 ≤ x < 360. None when the status is `V`, as is the
    /// speed.
    pub angle_deg: Option<f64>,
    pub reference: Option<WindReference>,
    pub speed_knots: Option<f64>,
}

impl Body for Mwv {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let reference = match f.str(1) {
            "R" => Some(WindReference::Relative),
            "T" => Some(WindReference::True),
            "" => None,
            _ => return Err(f.invalid("reference", 1)),
        };
        let speed = f.non_negative(2, "speed")?;
        let speed_knots = match (speed, f.str(3)) {
            (None, _) => None,
            // No unit: the speed can't be read (knots and m/s differ about twofold).
            (Some(_), "") => None,
            (Some(v), "N") => Some(v),
            (Some(v), "K") => Some(v / KMH_PER_KNOT),
            (Some(v), "M") => Some(v / MS_PER_KNOT),
            (Some(v), "S") => Some(v / MPH_PER_KNOT),
            _ => return Err(f.invalid("speed unit", 3)),
        };
        let good = f.status(4)?;
        Ok(Mwv {
            angle_deg: f.heading(0, "angle")?.filter(|_| good),
            reference,
            speed_knots: speed_knots.filter(|v| good && v.is_finite()),
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let speed = fields::fmt_f64(self.speed_knots.map(fields::round_tenths), 1);
        let unit = fields::fmt_unit(&speed, "N");
        vec![
            fields::fmt_heading(self.angle_deg),
            match self.reference {
                Some(WindReference::Relative) => "R",
                Some(WindReference::True) => "T",
                None => "",
            }
            .to_string(),
            speed,
            unit,
            fields::fmt_status(self.angle_deg.is_some() || self.speed_knots.is_some()),
        ]
    }
}

/// MWD: where the wind comes from, and its speed (over the ground).
#[derive(Debug, Clone, PartialEq)]
pub struct Mwd {
    pub direction_true_deg: Option<f64>,
    pub direction_magnetic_deg: Option<f64>,
    pub speed_knots: Option<f64>,
}

impl Body for Mwd {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        for (i, unit) in [(1, "T"), (3, "M"), (5, "N"), (7, "M")] {
            f.unit(i, unit)?;
        }
        let knots = f.non_negative(4, "speed (knots)")?;
        let ms = f.non_negative(6, "speed (m/s)")?;
        Ok(Mwd {
            direction_true_deg: f.heading(0, "direction (true)")?,
            direction_magnetic_deg: f.heading(2, "direction (magnetic)")?,
            speed_knots: knots
                .or(ms.map(|v| v / MS_PER_KNOT))
                .filter(|v| v.is_finite()),
        })
    }

    /// The knots only, for a stable round trip (as DBT's metres).
    fn to_fields(&self) -> Vec<String> {
        let t = fields::fmt_heading(self.direction_true_deg);
        let m = fields::fmt_heading(self.direction_magnetic_deg);
        let n = fields::fmt_f64(self.speed_knots.map(fields::round_tenths), 1);
        let [tu, mu, nu] = [
            fields::fmt_unit(&t, "T"),
            fields::fmt_unit(&m, "M"),
            fields::fmt_unit(&n, "N"),
        ];
        vec![t, tu, m, mu, n, nu, String::new(), String::new()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, Talker, encode, parse};

    #[test]
    fn mwv_apparent_and_true() {
        let Message::Mwv(w) = parse("$WIMWV,054.0,R,13.7,N,A").unwrap().message else {
            panic!()
        };
        assert_eq!(w.angle_deg, Some(54.0));
        assert_eq!(w.reference, Some(WindReference::Relative));
        assert_eq!(w.speed_knots, Some(13.7));
        let Message::Mwv(w) = parse("$WIMWV,300.0,T,5.0,M,A").unwrap().message else {
            panic!()
        };
        assert!((w.speed_knots.unwrap() - 5.0 / MS_PER_KNOT).abs() < 1e-9);
        let Message::Mwv(w) = parse("$WIMWV,10.0,R,1.0,N,V").unwrap().message else {
            panic!()
        };
        assert_eq!(
            (w.angle_deg, w.speed_knots),
            (None, None),
            "left out when V"
        );
        assert_eq!(w.reference, Some(WindReference::Relative));
        let Message::Mwv(w) = parse("$WIMWV,10.0,R,1.0,,A").unwrap().message else {
            panic!()
        };
        assert_eq!(
            (w.angle_deg, w.speed_knots),
            (Some(10.0), None),
            "no unit, no speed"
        );
        assert!(parse("$WIMWV,10.0,X,1.0,N,A").is_err());
        assert!(parse("$WIMWV,360.0,R,1.0,N,A").is_err());
    }

    #[test]
    fn mwd() {
        let Message::Mwd(w) = parse("$WIMWD,270.0,T,255.0,M,12.0,N,6.2,M")
            .unwrap()
            .message
        else {
            panic!()
        };
        assert_eq!(
            (
                w.direction_true_deg,
                w.direction_magnetic_deg,
                w.speed_knots
            ),
            (Some(270.0), Some(255.0), Some(12.0))
        );
        let line = encode(Talker::II, &Message::Mwd(w.clone()));
        assert_eq!(parse(&line).unwrap().message, Message::Mwd(w));
    }
}
