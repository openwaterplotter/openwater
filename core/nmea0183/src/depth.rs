//! Depth sounders (FR-DAT-011): DPT, and DBT, DBS, DBK (one layout, three references).
//!
//! ```text
//! $SDDPT,25.3,-1.2,100*hh       depth below the transducer (m), offset (m), range (m)
//!         │    │    └─ field 2: maximum range of the sounder (NMEA 3.0+), optional
//!         │    └─ field 1: offset: positive from the transducer up to the waterline,
//!         │       negative from the transducer down to the keel
//!         └─ field 0: depth below the transducer, metres
//!
//! $SDDBT,83.0,f,25.3,M,13.8,F*hh  the same depth in feet, metres and fathoms
//! ```
//!
//! DBT is below the transducer, DBS below the surface, DBK below the keel. The metres field is
//! used; a device that sends only feet or fathoms is converted.

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

const M_PER_FOOT: f64 = 0.3048;
const M_PER_FATHOM: f64 = 1.8288;

/// DPT: depth below the transducer, and where the transducer is.
#[derive(Debug, Clone, PartialEq)]
pub struct Dpt {
    /// Metres below the transducer.
    pub depth_m: Option<f64>,
    /// Metres: positive, from the transducer up to the waterline; negative, from it down to
    /// the keel.
    pub offset_m: Option<f64>,
    /// The sounder's maximum range, metres.
    pub range_m: Option<f64>,
}

impl Body for Dpt {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        Ok(Dpt {
            depth_m: f.non_negative(0, "depth")?,
            offset_m: f.f64(1, "offset")?,
            range_m: f.non_negative(2, "range")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let mut out = vec![
            fields::fmt_f64(self.depth_m, 1),
            fields::fmt_f64(self.offset_m, 1),
        ];
        if self.range_m.is_some() {
            out.push(fields::fmt_f64(self.range_m, 0));
        }
        out
    }
}

/// DBT, DBS or DBK: a depth, metres.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthBelow {
    pub depth_m: Option<f64>,
}

impl Body for DepthBelow {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        for (i, unit) in [(1, "f"), (3, "M"), (5, "F")] {
            f.unit(i, unit)?;
        }
        let feet = f.non_negative(0, "depth (feet)")?;
        let metres = f.non_negative(2, "depth (metres)")?;
        let fathoms = f.non_negative(4, "depth (fathoms)")?;
        Ok(DepthBelow {
            depth_m: metres
                .or(feet.map(|v| v * M_PER_FOOT))
                .or(fathoms.map(|v| v * M_PER_FATHOM))
                .filter(|v| v.is_finite()),
        })
    }

    /// Only the metres: the other two would be worked out from it, and a round trip through
    /// them could change the text.
    fn to_fields(&self) -> Vec<String> {
        let m = fields::fmt_f64(self.depth_m, 1);
        let unit = fields::fmt_unit(&m, "M");
        vec![
            String::new(),
            String::new(),
            m,
            unit,
            String::new(),
            String::new(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    #[test]
    fn dpt_with_and_without_range() {
        let Message::Dpt(d) = parse("$SDDPT,25.3,-1.2").unwrap().message else {
            panic!()
        };
        assert_eq!(
            (d.depth_m, d.offset_m, d.range_m),
            (Some(25.3), Some(-1.2), None)
        );
        let Message::Dpt(d) = parse("$SDDPT,3.6,0.5,100").unwrap().message else {
            panic!()
        };
        assert_eq!(d.range_m, Some(100.0));
        let line = encode(Talker::II, &Message::Dpt(d.clone()));
        assert!(line.starts_with("$IIDPT,3.6,0.5,100*"), "{line}");
        assert_eq!(parse(&line).unwrap().message, Message::Dpt(d));
    }

    #[test]
    fn dbt_metres_or_feet() {
        let Message::Dbt(d) = parse("$SDDBT,83.0,f,25.3,M,13.8,F").unwrap().message else {
            panic!()
        };
        assert_eq!(d.depth_m, Some(25.3));
        let Message::Dbk(d) = parse("$SDDBK,10.0,f,,,,").unwrap().message else {
            panic!()
        };
        assert!((d.depth_m.unwrap() - 3.048).abs() < 1e-9);
        let Message::Dbs(d) = parse("$SDDBS,,,,,2.0,F").unwrap().message else {
            panic!()
        };
        assert!((d.depth_m.unwrap() - 3.6576).abs() < 1e-9);
        assert!(parse("$SDDBT,-1.0,f,,,,").is_err());
    }
}
