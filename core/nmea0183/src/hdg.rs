//! HDG: Heading, Deviation and Variation. From a magnetic compass; with both
//! corrections present it gives true heading for own-ship (FR-DAT-001, FR-NAV-001).
//!
//! ```text
//! $HCHDG,98.3,0.0,E,12.6,W*57
//!        │    │   │ │    └─ field 4: variation direction
//!        │    │   │ └─ field 3: magnetic variation, degrees
//!        │    │   └─ field 2: deviation direction
//!        │    └─ field 1: deviation, degrees
//!        └─ field 0: magnetic sensor heading, 0 ≤ x < 360
//! ```
//!
//! true = sensor + deviation + variation (east positive). An empty deviation means the
//! compass already corrects for it.

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

#[derive(Debug, Clone, PartialEq)]
pub struct Hdg {
    /// What the compass sensor reads, degrees, 0 ≤ x < 360.
    pub sensor_heading_deg: Option<f64>,
    /// Compass deviation (error caused by the boat itself), east positive.
    pub deviation_deg: Option<f64>,
    /// Magnetic variation (true north vs magnetic north here), east positive.
    pub magnetic_variation_deg: Option<f64>,
}

impl Hdg {
    /// Heading corrected for deviation (if any), degrees magnetic, 0 ≤ x < 360.
    pub fn heading_magnetic_deg(&self) -> Option<f64> {
        let sensor = self.sensor_heading_deg?;
        Some((sensor + self.deviation_deg.unwrap_or(0.0)).rem_euclid(360.0))
    }

    /// True heading, degrees, 0 ≤ x < 360. `None` unless variation is known.
    pub fn heading_true_deg(&self) -> Option<f64> {
        Some((self.heading_magnetic_deg()? + self.magnetic_variation_deg?).rem_euclid(360.0))
    }
}

impl Body for Hdg {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        Ok(Hdg {
            sensor_heading_deg: f.heading(0, "heading")?,
            deviation_deg: f.east_west(1, "deviation", "deviation E/W")?,
            magnetic_variation_deg: f.east_west(3, "magnetic variation", "variation E/W")?,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let [deviation, deviation_ew] = fields::fmt_east_west(self.deviation_deg);
        let [variation, variation_ew] = fields::fmt_east_west(self.magnetic_variation_deg);
        vec![
            fields::fmt_heading(self.sensor_heading_deg),
            deviation,
            deviation_ew,
            variation,
            variation_ew,
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    fn hdg(line: &str) -> Hdg {
        let Message::Hdg(hdg) = parse(line).unwrap().message else {
            panic!("not HDG: {line}")
        };
        hdg
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    fn close(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-9)
    }

    #[test]
    fn parses_the_classic_example() {
        let h = hdg("$HCHDG,98.3,0.0,E,12.6,W*57");
        assert_eq!(h.sensor_heading_deg, Some(98.3));
        assert_eq!(h.deviation_deg, Some(0.0));
        assert_eq!(h.magnetic_variation_deg, Some(-12.6));
        assert!(close(h.heading_true_deg(), 85.7));
    }

    #[test]
    fn corrections_wrap_around_north() {
        // 5° sensor, 2° W deviation, 10° W variation → 353° true.
        let h = hdg("$HCHDG,5.0,2.0,W,10.0,W*74");
        assert!(close(h.heading_magnetic_deg(), 3.0));
        assert!(close(h.heading_true_deg(), 353.0));
    }

    #[test]
    fn missing_corrections() {
        // No deviation: the compass corrects for it already.
        let h = hdg("$HCHDG,98.3,,,12.6,W*3C");
        assert_eq!(h.deviation_deg, None);
        assert!(close(h.heading_true_deg(), 85.7));
        // No variation: no true heading.
        let h = hdg("$HCHDG,98.3,,,,*70");
        assert!(close(h.heading_magnetic_deg(), 98.3));
        assert_eq!(h.heading_true_deg(), None);
    }

    #[test]
    fn rejects_bad_fields() {
        assert_eq!(
            rejected_field("$HCHDG,98.3,1.5,X,12.6,W*4E"),
            "deviation E/W"
        );
        // The sign belongs in the E/W letter, not the number.
        assert_eq!(rejected_field("$HCHDG,98.3,-1.5,E,12.6,W*7E"), "deviation");
    }

    #[test]
    fn encodes_exact_text() {
        let h = Hdg {
            sensor_heading_deg: Some(98.3),
            deviation_deg: Some(0.0),
            magnetic_variation_deg: Some(-12.6),
        };
        assert_eq!(
            encode(Talker::HC, &Message::Hdg(h)),
            "$HCHDG,98.3,0.0,E,12.6,W*57"
        );
    }
}
