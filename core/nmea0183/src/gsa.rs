//! GSA: GNSS DOP and Active Satellites. Whether the fix is 2D or 3D, which satellites
//! it uses, and how good their geometry is (FR-DAT-001; feeds the GPS status view,
//! FR-NAV-003).
//!
//! ```text
//! $GPGSA,A,3,04,05,,09,12,,,24,,,,,2.5,1.3,2.1*39
//!        │ │ └─ fields 2–13: IDs of up to 12 satellites used ┘ │   │   └─ 16: VDOP
//!        │ └─ field 1: fix type, 1 = none, 2 = 2D, 3 = 3D      │   └─ 15: HDOP
//!        └─ field 0: selection, M = manual, A = automatic      └─ 14: PDOP
//! ```
//!
//! NMEA 4.10 adds field 17, the GNSS system ID. Multi-GNSS receivers send one GSA
//! per system (often all with the `GN` talker), so the system ID is what tells them
//! apart.

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

/// Satellite slots in one GSA.
const SLOTS: usize = 12;

/// GSA fix type (field 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixType {
    NoFix = 1,
    Fix2d = 2,
    Fix3d = 3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gsa {
    /// `A` (receiver picks 2D/3D) → true, `M` (forced) → false. `None` if empty.
    pub auto_selection: Option<bool>,
    pub fix_type: Option<FixType>,
    /// IDs (PRNs) of the satellites used in the fix, in the order sent; empty slots are
    /// left out. At most 12; the encoder drops any beyond that.
    pub satellites: Vec<u16>,
    pub pdop: Option<f64>,
    pub hdop: Option<f64>,
    pub vdop: Option<f64>,
    /// NMEA 4.10+: 1 = GPS, 2 = GLONASS, 3 = Galileo, 4 = BeiDou, 5 = QZSS, 6 = NavIC.
    pub system_id: Option<u8>,
}

impl Body for Gsa {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let auto_selection = match f.str(0) {
            "A" => Some(true),
            "M" => Some(false),
            "" => None,
            _ => return Err(f.invalid("selection", 0)),
        };
        let fix_type = match f.u8(1, "fix type")? {
            None => None,
            Some(1) => Some(FixType::NoFix),
            Some(2) => Some(FixType::Fix2d),
            Some(3) => Some(FixType::Fix3d),
            Some(_) => return Err(f.invalid("fix type", 1)),
        };
        let satellites = (2..2 + SLOTS)
            .filter_map(|i| f.u16(i, "satellite ID").transpose())
            .collect::<Result<Vec<_>, _>>()?;
        let system_id = match f.hex_digit(17, "system ID")? {
            Some(id) if !(1..=15).contains(&id) => return Err(f.invalid("system ID", 17)),
            id => id,
        };
        Ok(Gsa {
            auto_selection,
            fix_type,
            satellites,
            pdop: f.non_negative(14, "PDOP")?,
            hdop: f.non_negative(15, "HDOP")?,
            vdop: f.non_negative(16, "VDOP")?,
            system_id,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let selection = match self.auto_selection {
            None => "",
            Some(true) => "A",
            Some(false) => "M",
        };
        let mut out = vec![
            selection.to_string(),
            fields::fmt_opt(self.fix_type.map(|t| t as u8)),
        ];
        // Always 12 slots: the IDs we have, then empty strings.
        out.extend(
            self.satellites
                .iter()
                .map(|id| format!("{id:02}"))
                .chain(std::iter::repeat(String::new()))
                .take(SLOTS),
        );
        out.extend([
            fields::fmt_f64(self.pdop, 1),
            fields::fmt_f64(self.hdop, 1),
            fields::fmt_f64(self.vdop, 1),
        ]);
        if let Some(id) = self.system_id {
            out.push(format!("{id:X}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, Talker, encode, parse};

    use super::*;

    fn gsa(line: &str) -> Gsa {
        let Message::Gsa(gsa) = parse(line).unwrap().message else {
            panic!("not GSA: {line}")
        };
        gsa
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    #[test]
    fn parses_the_classic_example() {
        let g = gsa("$GPGSA,A,3,04,05,,09,12,,,24,,,,,2.5,1.3,2.1*39");
        assert_eq!(g.auto_selection, Some(true));
        assert_eq!(g.fix_type, Some(FixType::Fix3d));
        assert_eq!(g.satellites, vec![4, 5, 9, 12, 24]);
        assert_eq!((g.pdop, g.hdop, g.vdop), (Some(2.5), Some(1.3), Some(2.1)));
        assert_eq!(g.system_id, None);
    }

    #[test]
    fn nmea_4_10_system_id() {
        let g = gsa("$GNGSA,A,3,80,71,73,79,69,,,,,,,,1.83,1.09,1.47,2*09");
        assert_eq!(g.satellites, vec![80, 71, 73, 79, 69]);
        assert_eq!(g.system_id, Some(2));
    }

    #[test]
    fn no_fix_yet() {
        let g = gsa("$GPGSA,A,1,,,,,,,,,,,,,,,*1E");
        assert_eq!(g.fix_type, Some(FixType::NoFix));
        assert!(g.satellites.is_empty());
        assert_eq!(g.pdop, None);
    }

    #[test]
    fn rejects_bad_fields() {
        assert_eq!(
            rejected_field("$GPGSA,X,3,04,05,,09,12,,,24,,,,,2.5,1.3,2.1*20"),
            "selection"
        );
        assert_eq!(
            rejected_field("$GPGSA,A,4,04,05,,09,12,,,24,,,,,2.5,1.3,2.1*3E"),
            "fix type"
        );
        assert_eq!(
            rejected_field("$GPGSA,A,3,04,0x,,09,12,,,24,,,,,2.5,1.3,2.1*74"),
            "satellite ID"
        );
        assert_eq!(
            rejected_field("$GPGSA,A,3,04,05,,09,12,,,24,,,,,2.5,1.3,2.1,16*12"),
            "system ID"
        );
        assert_eq!(
            rejected_field("$GPGSA,A,3,04,05,,09,12,,,24,,,,,2.5,1.3,2.1,0*25"),
            "system ID"
        );
    }

    #[test]
    fn encodes_exact_text() {
        let g = Gsa {
            auto_selection: Some(false),
            fix_type: Some(FixType::Fix2d),
            satellites: vec![4, 5, 9, 12, 24],
            pdop: Some(2.5),
            hdop: Some(1.3),
            vdop: Some(2.1),
            system_id: None,
        };
        assert_eq!(
            encode(Talker::GP, &Message::Gsa(g)),
            "$GPGSA,M,2,04,05,09,12,24,,,,,,,,2.5,1.3,2.1*34"
        );
    }
}
