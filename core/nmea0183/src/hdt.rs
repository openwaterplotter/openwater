//! HDT: Heading, True. From a gyro or a GNSS compass; orients own-ship (FR-DAT-001,
//! FR-NAV-001).
//!
//! ```text
//! $HEHDT,271.5,T*2E
//!        │     └─ field 1: always `T` (= "true")
//!        └─ field 0: heading in degrees true, 0 ≤ x < 360
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

#[derive(Debug, Clone, PartialEq)]
pub struct Hdt {
    /// Degrees true, 0 ≤ x < 360. `None` when the device sends an empty field.
    pub heading_true_deg: Option<f64>,
}

impl Body for Hdt {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        // The `T` carries no information, so it is checked rather than stored (like the
        // `M` units in GGA). Some devices leave it empty along with the heading.
        f.unit(1, "T")?;
        Ok(Hdt {
            heading_true_deg: f.heading(0, "heading")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let heading = fields::fmt_heading(self.heading_true_deg);
        let t = fields::fmt_unit(&heading, "T");
        vec![heading, t]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, parse};

    use super::*;

    fn heading(line: &str) -> Option<f64> {
        let Message::Hdt(hdt) = parse(line).unwrap().message else {
            panic!("not HDT: {line}")
        };
        hdt.heading_true_deg
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    #[test]
    fn parses_the_classic_example() {
        assert_eq!(heading("$HEHDT,271.5,T*2E"), Some(271.5));
    }

    #[test]
    fn empty_heading_is_not_available() {
        assert_eq!(heading("$HEHDT,,T*01"), None);
        assert_eq!(heading("$HEHDT,,*55"), None);
    }

    #[test]
    fn rejects_non_numeric_heading() {
        assert_eq!(rejected_field("$HEHDT,x.5,T*62"), "heading");
    }

    #[test]
    fn rejects_anything_but_t() {
        assert_eq!(rejected_field("$HEHDT,271.5,F*3C"), "T");
    }

    #[test]
    fn rejects_out_of_range_heading() {
        assert_eq!(rejected_field("$HEHDT,360.0,T*2A"), "heading");
        assert_eq!(rejected_field("$HEHDT,-0.5,T*07"), "heading");
    }

    #[test]
    fn encodes_and_wraps_at_360() {
        let line = |deg| {
            crate::encode(
                crate::Talker::HE,
                &Message::Hdt(Hdt {
                    heading_true_deg: Some(deg),
                }),
            )
        };
        assert_eq!(line(271.5), "$HEHDT,271.5,T*2E");
        assert_eq!(line(359.96), "$HEHDT,0.0,T*2F");
    }
}
