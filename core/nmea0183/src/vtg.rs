//! VTG: Track Made Good and Ground Speed. Course and speed over ground, for the COG/SOG
//! vector (FR-DAT-001, FR-NAV-002).
//!
//! ```text
//! $GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,A*25
//!        │       │       │       │       └─ field 8: mode (NMEA 2.3+)
//!        │       │       │       └─ fields 6, 7: speed, km/h
//!        │       │       └─ fields 4, 5: speed, knots
//!        │       └─ fields 2, 3: course over ground, degrees magnetic
//!        └─ fields 0, 1: course over ground, degrees true
//! ```
//!
//! The pre-NMEA 2.0 form without the unit letters (`$GPVTG,054.7,034.4,005.5,010.2`)
//! is rejected: it is rare now, and accepting it would mean guessing what each
//! field is.

use crate::error::Error;
use crate::fields::{self, Fields};
use crate::{Body, FixMode};
use units::KMH_PER_KNOT;

#[derive(Debug, Clone, PartialEq)]
pub struct Vtg {
    /// Course over ground, degrees true, 0 ≤ x < 360.
    pub cog_true_deg: Option<f64>,
    /// Course over ground, degrees magnetic, 0 ≤ x < 360.
    pub cog_magnetic_deg: Option<f64>,
    /// Speed over ground. Taken from the knots field, or converted from km/h if a
    /// device only sends that.
    pub sog_knots: Option<f64>,
    /// NMEA 2.3+ only; `None` from older devices.
    pub mode: Option<FixMode>,
}

impl Body for Vtg {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        for (i, unit) in [(1, "T"), (3, "M"), (5, "N"), (7, "K")] {
            f.unit(i, unit)?;
        }
        // The km/h value is parsed (and checked) either way, so garbage there is still an error.
        let knots = f.non_negative(4, "speed (knots)")?;
        let kmh = f.non_negative(6, "speed (km/h)")?;
        Ok(Vtg {
            cog_true_deg: f.heading(0, "course (true)")?,
            cog_magnetic_deg: f.heading(2, "course (magnetic)")?,
            sog_knots: knots.or(kmh.map(|v| v / KMH_PER_KNOT)),
            mode: f.mode(8)?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let cog_true = fields::fmt_heading(self.cog_true_deg);
        let cog_magnetic = fields::fmt_heading(self.cog_magnetic_deg);
        // km/h comes from the knots *as sent* (rounded to 0.1), so the two fields agree
        // and a parse → encode round trip gives the same text. Found by fuzzing.
        let knots_sent = self.sog_knots.map(fields::round_tenths);
        let knots = fields::fmt_f64(knots_sent, 1);
        // km/h is optional, so a speed too large to convert just leaves it empty.
        let kmh = knots_sent
            .map(|v| v * KMH_PER_KNOT)
            .filter(|v| v.is_finite());
        let kmh = fields::fmt_f64(kmh, 1);
        let [t, m, n, k] = [
            fields::fmt_unit(&cog_true, "T"),
            fields::fmt_unit(&cog_magnetic, "M"),
            fields::fmt_unit(&knots, "N"),
            fields::fmt_unit(&kmh, "K"),
        ];
        vec![
            cog_true,
            t,
            cog_magnetic,
            m,
            knots,
            n,
            kmh,
            k,
            fields::fmt_mode(self.mode),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    fn vtg(line: &str) -> Vtg {
        let Message::Vtg(vtg) = parse(line).unwrap().message else {
            panic!("not VTG: {line}")
        };
        vtg
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    #[test]
    fn parses_the_classic_example() {
        let v = vtg("$GPVTG,054.7,T,034.4,M,005.5,N,010.2,K*48");
        assert_eq!(v.cog_true_deg, Some(54.7));
        assert_eq!(v.cog_magnetic_deg, Some(34.4));
        assert_eq!(v.sog_knots, Some(5.5));
        assert_eq!(v.mode, None);
        assert_eq!(
            vtg("$GPVTG,054.7,T,034.4,M,005.5,N,010.2,K,A*25").mode,
            Some(FixMode::Autonomous)
        );
    }

    #[test]
    fn empty_and_km_h_only() {
        let v = vtg("$GPVTG,,T,,M,,N,,K,N*2C");
        assert_eq!((v.cog_true_deg, v.sog_knots), (None, None));
        let v = vtg("$GPVTG,,T,,M,,N,10.2,K,A*3E");
        assert!((v.sog_knots.unwrap() - 10.2 / 1.852).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_fields() {
        assert_eq!(
            rejected_field("$GPVTG,054.7,T,034.4,M,-5.5,N,010.2,K,A*08"),
            "speed (knots)"
        );
        assert_eq!(
            rejected_field("$GPVTG,054.7,M,034.4,M,005.5,N,010.2,K,A*3C"),
            "T"
        );
        // Pre-NMEA 2.0 form, without unit letters (see the module docs).
        assert_eq!(rejected_field("$GPVTG,054.7,034.4,005.5,010.2*54"), "T");
    }

    #[test]
    fn km_h_follows_the_knots_sent() {
        // Fuzzer find: 1.2 km/h only → 0.648 kn. Encoding used to send "0.6,N,1.2,K",
        // which parses as 0.6 kn and then encodes as "0.6,N,1.1,K".
        let v = vtg("$GPVTG,,T,,M,,N,01.2,K,A*3E");
        let line = encode(Talker::GP, &Message::Vtg(v));
        assert_eq!(line, "$GPVTG,,,,,0.6,N,1.1,K,A*3C");
        assert_eq!(encode(Talker::GP, &Message::Vtg(vtg(&line))), line);
    }

    #[test]
    fn huge_speeds_encode_as_numbers() {
        // Fuzzer find: 1e308 used to overflow (when rounding, and in the km/h
        // conversion) and send "inf".
        let v = Vtg {
            cog_true_deg: None,
            cog_magnetic_deg: None,
            sog_knots: Some(1e308),
            mode: None,
        };
        let line = encode(Talker::GP, &Message::Vtg(v));
        assert!(!line.contains("inf"), "{line}");
        assert!(parse(&line).is_ok(), "{line}");
    }

    #[test]
    fn encodes_exact_text() {
        let v = Vtg {
            cog_true_deg: Some(54.7),
            cog_magnetic_deg: Some(34.4),
            sog_knots: Some(5.5),
            mode: Some(FixMode::Autonomous),
        };
        // 5.5 kn = 10.186 km/h.
        assert_eq!(
            encode(Talker::GP, &Message::Vtg(v)),
            "$GPVTG,54.7,T,34.4,M,5.5,N,10.2,K,A*15"
        );
    }
}
