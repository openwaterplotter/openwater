//! XDR, Transducer Measurement (FR-DAT-011): any number of measurements, four fields each.
//!
//! ```text
//! $ERXDR,C,85.00,C,ENGINE#0,P,3.40,B,ENGINEOIL#0*hh
//!        │ │     │ └─ its name: not standard; each maker has its own (`chartcore` maps the
//!        │ │     │    usual ones to Signal K paths)
//!        │ │     └─ unit: C °C, B bar, P pascal or percent, V volt, A amp or ampere-hour,
//!        │ │        D degrees, R rpm, H hertz, M metres or cubic metres, L litres, K kg/m³...
//!        │ └─ value
//!        └─ type: C temperature, P pressure, U voltage, I current, V volume, H humidity,
//!           A angle, T tachometer, G generic, E volume (percent), L salinity, ...
//! ```

use crate::Body;
use crate::error::Error;
use crate::fields::{self, Fields};

/// At most this many measurements from one sentence; any after them are left out, not an
/// error, so the first ones still show. A standard 82-character sentence holds about 10, but
/// nothing here enforces that length (a connection takes lines up to 1024), so this bounds
/// the work and memory for a longer one.
const MOST: usize = 20;

/// One measurement.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// The type letter (`C`, `P`, ...).
    pub kind: char,
    pub value: Option<f64>,
    /// The unit letter, if any.
    pub unit: Option<char>,
    /// Its name, as the device sends it (`ENGINE#0`, `Barometer`, ...).
    pub name: String,
}

/// XDR: a list of measurements.
#[derive(Debug, Clone, PartialEq)]
pub struct Xdr {
    pub measurements: Vec<Measurement>,
}

impl Body for Xdr {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        let mut measurements = Vec::new();
        let mut i = 0;
        while i < f.count() && measurements.len() < MOST {
            // A trailing empty field (a stray comma) ends the list.
            let [value_at, unit_at, name_at, end] = [1, 2, 3, 4].map(|k| i.saturating_add(k));
            if (i..end).all(|j| f.str(j).is_empty()) {
                break;
            }
            let Some(kind) = f.char(i, "type")?.filter(char::is_ascii_alphabetic) else {
                return Err(f.invalid("type", i));
            };
            let unit = f.char(unit_at, "unit")?;
            if unit.is_some_and(|u| !u.is_ascii_alphanumeric()) {
                return Err(f.invalid("unit", unit_at));
            }
            measurements.push(Measurement {
                kind,
                value: f.f64(value_at, "value")?,
                unit,
                name: f.str(name_at).to_string(),
            });
            i = end;
        }
        Ok(Xdr { measurements })
    }

    fn to_fields(&self) -> Vec<String> {
        self.measurements
            .iter()
            .flat_map(|m| {
                [
                    m.kind.to_string(),
                    fields::fmt_f64(m.value.map(round_hundredths), 2),
                    fields::fmt_opt(m.unit),
                    m.name.clone(),
                ]
            })
            .collect()
    }
}

/// `v` to 0.01, as XDR values are usually sent (a huge value as it is: see `round_tenths`).
fn round_hundredths(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r.is_finite() { r } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, Talker, encode, parse};

    #[test]
    fn several_measurements() {
        let Message::Xdr(x) = parse("$ERXDR,C,85.00,C,ENGINE#0,P,3.40,B,ENGINEOIL#0")
            .unwrap()
            .message
        else {
            panic!()
        };
        assert_eq!(
            x.measurements,
            vec![
                Measurement {
                    kind: 'C',
                    value: Some(85.0),
                    unit: Some('C'),
                    name: "ENGINE#0".into()
                },
                Measurement {
                    kind: 'P',
                    value: Some(3.4),
                    unit: Some('B'),
                    name: "ENGINEOIL#0".into()
                },
            ]
        );
        let line = encode(Talker::II, &Message::Xdr(x.clone()));
        assert_eq!(parse(&line).unwrap().message, Message::Xdr(x));
    }

    #[test]
    fn a_short_last_one_and_bad_types() {
        let Message::Xdr(x) = parse("$IIXDR,A,-3.5,D").unwrap().message else {
            panic!()
        };
        assert_eq!(x.measurements.len(), 1);
        assert_eq!(x.measurements[0].name, "");
        assert!(parse("$IIXDR,1,2.0,C,X").is_err());
        assert!(parse("$IIXDR,C,abc,C,X").is_err());
    }
}
