//! AIS messages as Signal K deltas (ADR-0008 §1, FR-DAT-010): each ship is the context
//! `vessels.urn:mrn:imo:mmsi:<n>`, with the same paths and SI units the Signal K server
//! uses for AIS, so targets from a Signal K server (step 6) land in the same place.
//!
//! What our own transponder sent (VDO) is our own boat's position and motion. Aids to
//! navigation (type 21) are kept like ships, under their MMSI, with their type and whether
//! they're virtual; base stations (type 4) aren't kept (nothing for the chart).

use serde_json::json;

use crate::Source;
use crate::from0183::Values;
use crate::signalk::{Context, Delta, Path, Update, Value};

/// One AIS message from `source` as a delta. `own` is for VDO. `None` when it carries
/// nothing we keep (or no MMSI).
pub fn delta(
    m: &ais::Message,
    own: bool,
    source: Source,
    label: &str,
    unix_ms: i64,
) -> Option<Delta> {
    if m.mmsi == 0 {
        return None;
    }
    let mut v = Values(Vec::new());
    if let Some(p) = m.position() {
        v.position(p.position);
        v.angle(Path::CourseOverGroundTrue, p.cog_deg);
        v.speed(p.sog_knots);
        v.angle(Path::HeadingTrue, p.heading_deg.map(f64::from));
        if !own {
            v.number(Path::RateOfTurn, p.rate_of_turn.and_then(turn_rate));
            if let Some(state) = p.status.and_then(state) {
                v.text(Path::NavigationState, state);
            }
        }
    }
    if !own {
        // A safety message (type 14): kept as its sender's latest.
        if let ais::Body::SafetyText(text) = &m.body
            && !text.is_empty()
        {
            v.text(Path::AisSafetyText, text);
        }
        if let Some(class) = class(&m.body) {
            v.text(Path::AisClass, class);
        }
        if let Some(d) = m.details() {
            details(&mut v, d);
        }
        if let ais::Body::Aton { aton: a, .. } = &m.body {
            v.push(Path::AtonType, Value::Other(json!({ "id": a.kind })));
            v.push(Path::AtonVirtual, Value::Other(json!(a.virtual_aid)));
            v.push(Path::AtonOffPosition, Value::Other(json!(a.off_position)));
        }
    }
    if v.0.is_empty() {
        return None;
    }
    Some(Delta {
        context: if own {
            Context::OwnShip
        } else {
            Context::Mmsi(m.mmsi)
        },
        updates: vec![Update {
            source,
            label: format!("{label}.AI"),
            timestamp: Some(unix_ms),
            values: v.0,
        }],
    })
}

fn details(v: &mut Values, d: &ais::Details) {
    for (path, text) in [
        (Path::Name, &d.name),
        (Path::CallSign, &d.call_sign),
        (Path::DestinationName, &d.destination),
    ] {
        if let Some(text) = text {
            v.text(path, text);
        }
    }
    if let Some(t) = d.ship_type {
        v.push(Path::AisShipType, Value::Other(json!({ "id": t })));
    }
    if let Some(s) = d.size {
        let length = f64::from(s.to_bow) + f64::from(s.to_stern);
        let beam = f64::from(s.to_port) + f64::from(s.to_starboard);
        if length > 0.0 {
            v.push(Path::Length, Value::Other(json!({ "overall": length })));
            v.number(Path::AisFromBow, Some(f64::from(s.to_bow)));
        }
        if beam > 0.0 {
            v.number(Path::Beam, Some(beam));
            // The antenna is `to_port` from the port side: that far past the centerline
            // (beam / 2) towards starboard.
            v.number(
                Path::AisFromCenter,
                Some((f64::from(s.to_port) - f64::from(s.to_starboard)) / 2.0),
            );
        }
    }
    if let Some(draft) = d.draught_m {
        v.push(Path::Draft, Value::Other(json!({ "current": draft })));
    }
}

/// Class A sends types 1-3 and 5; class B, 18, 19 and 24.
fn class(body: &ais::Body) -> Option<&'static str> {
    use ais::Body::{ClassA, ClassB, ClassBExtended, ClassBStatic, StaticVoyage};
    match body {
        ClassA { .. } | StaticVoyage(_) => Some("A"),
        ClassB(_) | ClassBExtended(..) | ClassBStatic { .. } => Some("B"),
        _ => None,
    }
}

/// AIS navigational status as Signal K's `navigation.state` words.
fn state(status: u8) -> Option<&'static str> {
    Some(match status {
        0 => "motoring",
        1 => "anchored",
        2 => "not under command",
        3 => "restricted manouverability",
        4 => "constrained by draft",
        5 => "moored",
        6 => "aground",
        7 => "fishing",
        8 => "sailing",
        14 => "ais-sart",
        // "Not defined": what a rescue beacon in test mode sends (an active one sends 14).
        15 => "default",
        _ => return None,
    })
}

/// AIS rate of turn to radians a second: degrees a minute = (value / 4.733)², with its
/// sign. ±127 (turning fast, no turn indicator) says nothing about how fast.
fn turn_rate(raw: i8) -> Option<f64> {
    if raw.unsigned_abs() >= 127 {
        return None;
    }
    let deg_per_min = (f64::from(raw) / 4.733).powi(2).copysign(f64::from(raw));
    Some(deg_per_min.to_radians() / 60.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> ais::Message {
        let nmea0183::Message::Vdm(v) = nmea0183::parse(line).unwrap().message else {
            panic!("not VDM")
        };
        ais::Assembler::default().add(&v, false).unwrap().unwrap()
    }

    fn value<'a>(d: &'a Delta, path: &Path) -> Option<&'a Value> {
        d.updates[0].get(path)
    }

    #[test]
    fn a_position_report_is_a_vessel_context() {
        let m = read("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C");
        let d = delta(&m, false, Source::default(), "c1", 0).unwrap();
        assert_eq!(d.context, Context::Mmsi(477553000));
        assert_eq!(d.updates[0].label, "c1.AI");
        assert_eq!(
            value(&d, &Path::NavigationState),
            Some(&Value::Text("moored".into()))
        );
        assert_eq!(value(&d, &Path::AisClass), Some(&Value::Text("A".into())));
        let Some(Value::Number(heading)) = value(&d, &Path::HeadingTrue) else {
            panic!()
        };
        assert!((heading.to_degrees() - 181.0).abs() < 1e-9);
        assert!(matches!(
            value(&d, &Path::Position),
            Some(Value::Position(_))
        ));
    }

    #[test]
    fn static_data_gives_name_and_size() {
        let m = ais::Message {
            repeat: 0,
            mmsi: 351759000,
            body: ais::Body::StaticVoyage(ais::Details {
                name: Some("EVER DIADEM".into()),
                size: Some(ais::Size {
                    to_bow: 225,
                    to_stern: 70,
                    to_port: 1,
                    to_starboard: 31,
                }),
                ..ais::Details::default()
            }),
        };
        let d = delta(&m, false, Source::default(), "c1", 0).unwrap();
        assert_eq!(
            value(&d, &Path::Name),
            Some(&Value::Text("EVER DIADEM".into()))
        );
        assert_eq!(
            value(&d, &Path::Length),
            Some(&Value::Other(json!({ "overall": 295.0 })))
        );
        assert_eq!(value(&d, &Path::Beam), Some(&Value::Number(32.0)));
        assert_eq!(value(&d, &Path::AisFromCenter), Some(&Value::Number(-15.0)));
    }

    #[test]
    fn our_own_transponder_is_our_boat() {
        let m = read("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C");
        let d = delta(&m, true, Source::default(), "c1", 0).unwrap();
        assert_eq!(d.context, Context::OwnShip);
        assert_eq!(value(&d, &Path::NavigationState), None);
    }

    #[test]
    fn turn_rates() {
        assert_eq!(turn_rate(0), Some(0.0));
        assert_eq!(turn_rate(127), None);
        let r = turn_rate(-10).unwrap();
        assert!(r < 0.0 && (r.to_degrees() * 60.0 + (10.0f64 / 4.733).powi(2)).abs() < 1e-9);
    }
}
