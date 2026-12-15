//! Steering and turning (FR-DAT-011): RSA (rudder), ROT (rate of turn), RPM (engine or shaft
//! speed).
//!
//! ```text
//! $IIRSA,-5.0,A,,V*hh         starboard (or only) rudder, degrees, negative to port; status;
//!                             port rudder; status
//! $TIROT,-12.0,A*hh           rate of turn, degrees a minute, negative to port; status
//! $ERRPM,E,0,1500,,A*hh       source (S shaft, E engine), number (0 single or centre, odd
//!                             starboard, even port), rpm (negative astern), pitch %, status
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

/// RSA: rudder angles. A value whose status is `V` is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Rsa {
    /// The starboard rudder, or the only one: degrees, negative to port.
    pub starboard_deg: Option<f64>,
    pub port_deg: Option<f64>,
}

impl Body for Rsa {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let angle = |i: usize, field: &'static str| -> Result<Option<f64>, Error> {
            let v = f.f64(i, field)?;
            if v.is_some_and(|v| v.abs() > 180.0) {
                return Err(f.invalid(field, i));
            }
            Ok(if f.status(i.saturating_add(1))? {
                v
            } else {
                None
            })
        };
        Ok(Rsa {
            starboard_deg: angle(0, "starboard rudder")?,
            port_deg: angle(2, "port rudder")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let side = |v: Option<f64>| {
            [
                fields::fmt_f64(v.map(fields::round_tenths), 1),
                fields::fmt_status(v.is_some()),
            ]
        };
        let [s, ss] = side(self.starboard_deg);
        let [p, ps] = side(self.port_deg);
        vec![s, ss, p, ps]
    }
}

/// ROT: how fast the boat is turning. None when the status is `V`.
#[derive(Debug, Clone, PartialEq)]
pub struct Rot {
    /// Degrees a minute, negative to port.
    pub deg_per_min: Option<f64>,
}

impl Body for Rot {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let v = f.f64(0, "rate of turn")?;
        Ok(Rot {
            deg_per_min: if f.status(1)? { v } else { None },
        })
    }

    fn to_fields(&self) -> Vec<String> {
        vec![
            fields::fmt_f64(self.deg_per_min.map(fields::round_tenths), 1),
            fields::fmt_status(self.deg_per_min.is_some()),
        ]
    }
}

/// What an RPM sentence measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpmSource {
    Engine,
    Shaft,
}

/// RPM: an engine's or a shaft's speed. None when the status is `V`.
#[derive(Debug, Clone, PartialEq)]
pub struct Rpm {
    pub source: RpmSource,
    /// 0: a single engine (or the centre one); odd: starboard; even: port.
    pub number: u8,
    /// Revolutions a minute; negative astern.
    pub rpm: Option<f64>,
    /// Propeller pitch, % of the maximum; negative astern.
    pub pitch_percent: Option<f64>,
}

impl Body for Rpm {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let source = match f.str(0) {
            "E" => RpmSource::Engine,
            "S" => RpmSource::Shaft,
            _ => return Err(f.invalid("source", 0)),
        };
        let number = f.u8(1, "number")?.unwrap_or(0);
        let valid = f.status(4)?;
        let rpm = f.f64(2, "rpm")?;
        let pitch = f.f64(3, "pitch")?;
        Ok(Rpm {
            source,
            number,
            rpm: rpm.filter(|_| valid),
            pitch_percent: pitch.filter(|_| valid),
        })
    }

    fn to_fields(&self) -> Vec<String> {
        vec![
            match self.source {
                RpmSource::Engine => "E",
                RpmSource::Shaft => "S",
            }
            .to_string(),
            self.number.to_string(),
            fields::fmt_f64(self.rpm, 0),
            fields::fmt_f64(self.pitch_percent, 1),
            fields::fmt_status(self.rpm.is_some() || self.pitch_percent.is_some()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, parse};

    #[test]
    fn each_reads() {
        let Message::Rsa(r) = parse("$IIRSA,-5.0,A,,V").unwrap().message else {
            panic!()
        };
        assert_eq!((r.starboard_deg, r.port_deg), (Some(-5.0), None));
        let Message::Rsa(r) = parse("$IIRSA,10.0,V,,V").unwrap().message else {
            panic!()
        };
        assert_eq!(r.starboard_deg, None);
        let Message::Rot(r) = parse("$TIROT,-12.0,A").unwrap().message else {
            panic!()
        };
        assert_eq!(r.deg_per_min, Some(-12.0));
        let Message::Rpm(r) = parse("$ERRPM,E,0,1500,,A").unwrap().message else {
            panic!()
        };
        assert_eq!(
            (r.source, r.number, r.rpm),
            (RpmSource::Engine, 0, Some(1500.0))
        );
        assert!(parse("$ERRPM,X,0,1500,,A").is_err());
        assert!(parse("$IIRSA,200.0,A,,V").is_err());
    }
}
