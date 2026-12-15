//! HDM: Heading, Magnetic. From a fluxgate compass (FR-DAT-001). Older than HDG, which
//! also carries deviation and variation; still sent by many autopilots.
//!
//! ```text
//! $HCHDM,238.5,M*25
//!        │     └─ field 1: always `M` (= "magnetic")
//!        └─ field 0: heading in degrees magnetic, 0 ≤ x < 360
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

#[derive(Debug, Clone, PartialEq)]
pub struct Hdm {
    /// Degrees magnetic, 0 ≤ x < 360. `None` when the device sends an empty field.
    pub heading_magnetic_deg: Option<f64>,
}

impl Body for Hdm {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        // Checked, not stored, like the `T` in HDT.
        f.unit(1, "M")?;
        Ok(Hdm {
            heading_magnetic_deg: f.heading(0, "heading")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let heading = fields::fmt_heading(self.heading_magnetic_deg);
        let m = fields::fmt_unit(&heading, "M");
        vec![heading, m]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    fn heading(line: &str) -> Option<f64> {
        let Message::Hdm(hdm) = parse(line).unwrap().message else {
            panic!("not HDM: {line}")
        };
        hdm.heading_magnetic_deg
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    #[test]
    fn parses_the_classic_example() {
        assert_eq!(heading("$HCHDM,238.5,M*25"), Some(238.5));
        assert_eq!(heading("$HCHDM,,M*07"), None);
    }

    #[test]
    fn rejects_bad_fields() {
        assert_eq!(rejected_field("$HCHDM,238.5,T*3C"), "M");
        assert_eq!(rejected_field("$HCHDM,360.0,M*2C"), "heading");
    }

    #[test]
    fn encodes_exact_text() {
        let hdm = Hdm {
            heading_magnetic_deg: Some(238.5),
        };
        assert_eq!(encode(Talker::HC, &Message::Hdm(hdm)), "$HCHDM,238.5,M*25");
    }
}
