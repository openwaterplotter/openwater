//! The AIS PGNs: an AIS receiver or transponder on the bus passes on what it hears as these,
//! already decoded. Each becomes the [`ais::Message`] the same report over the air would be,
//! so ships from NMEA 2000 are kept exactly like ships from NMEA 0183 (`vessel::from_ais`).
//!
//! - 129038 class A position (AIS types 1-3), 129039 class B position (18)
//! - 129041 aid to navigation (21)
//! - 129794 class A static and voyage data (5)
//! - 129809 / 129810 class B static data, parts A and B (24)

use crate::pgn::{ANGLE, COORD, RATE_16};
use ais::{Aton, Body, ClassAKind, Details, Message, Part, Position, Size};
use latlon::LatLon;
use units::MS_PER_KNOT;

use crate::fields::{Reader, Writer};

pub(crate) fn decode(pgn: u32, r: &Reader) -> Option<Message> {
    let mmsi = u32::try_from(r.raw(8, 32)?).ok()?;
    let repeat = r.raw(6, 2).and_then(|v| u8::try_from(v).ok()).unwrap_or(0);
    let body = match pgn {
        129_038 => {
            // The AIS message type it came in (1, 2 or 3).
            let kind = match r.raw(0, 6) {
                Some(2) => ClassAKind::Assigned,
                Some(3) => ClassAKind::Interrogated,
                _ => ClassAKind::Scheduled,
            };
            let mut report = position(r);
            report.rate_of_turn = r.signed_number(184, 16, RATE_16).map(ais_turn);
            // Read as it is: 14 (a rescue beacon) isn't "error" here.
            report.status = r
                .raw(200, 4)
                .and_then(|s| u8::try_from(s).ok())
                .filter(|s| *s != 15);
            Body::ClassA { kind, report }
        }
        129_039 => Body::ClassB(position(r)),
        129_041 => Body::Aton {
            report: Position {
                position: lat_lon(r),
                accurate: r.raw(104, 1) == Some(1),
                second: second(r),
                ..Position::default()
            },
            details: Details {
                name: aton_name(r),
                size: size(r, 112, 128, 144, 160),
                ..Details::default()
            },
            aton: Aton {
                kind: r
                    .raw(176, 5)
                    .and_then(|v| u8::try_from(v).ok())
                    .unwrap_or(0),
                off_position: r.raw(181, 1) == Some(1),
                virtual_aid: r.raw(182, 1) == Some(1),
            },
        },
        129_794 => Body::StaticVoyage(Details {
            imo: r
                .unsigned(40, 32)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v != 0),
            call_sign: r.text(72, 7),
            name: r.text(128, 20),
            ship_type: r.code(288, 8).filter(|t| *t != 0),
            size: size(r, 296, 312, 328, 344),
            draught_m: r.number(408, 16, 0.01),
            destination: r.text(424, 20),
        }),
        129_809 => Body::ClassBStatic {
            part: Part::A,
            details: Details {
                name: r.text(40, 20),
                ..Details::default()
            },
        },
        129_810 => Body::ClassBStatic {
            part: Part::B,
            details: Details {
                ship_type: r.code(40, 8).filter(|t| *t != 0),
                call_sign: r.text(104, 7),
                size: size(r, 160, 176, 192, 208),
                ..Details::default()
            },
        },
        _ => return None,
    };
    Some(Message { repeat, mmsi, body })
}

/// A position report's common part (classes A and B).
fn position(r: &Reader) -> Position {
    Position {
        position: lat_lon(r),
        accurate: r.raw(104, 1) == Some(1),
        second: second(r),
        cog_deg: r.number(112, 16, ANGLE).map(f64::to_degrees),
        sog_knots: r.number(128, 16, 0.01).map(|v| v / MS_PER_KNOT),
        heading_deg: r.number(168, 16, ANGLE).map(|h| {
            // `as u16` saturates; a heading is 0-359 here.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let d = h.to_degrees().round().rem_euclid(360.0) as u16;
            d
        }),
        ..Position::default()
    }
}

fn lat_lon(r: &Reader) -> Option<LatLon> {
    let lon = r.signed_number(40, 32, COORD)?;
    let lat = r.signed_number(72, 32, COORD)?;
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some(LatLon { lat, lon })
}

fn second(r: &Reader) -> Option<u8> {
    r.raw(106, 6)
        .and_then(|v| u8::try_from(v).ok())
        .filter(|s| *s < 60)
}

/// Where the antenna is, from the length, beam and its distances from the starboard side and
/// the bow (0.1 m each), as AIS has it: metres to each end and side.
fn size(r: &Reader, length: usize, beam: usize, starboard: usize, bow: usize) -> Option<Size> {
    let get = |at| r.number(at, 16, 0.1).map(f64::round);
    let (l, b) = (get(length), get(beam));
    if l.is_none() && b.is_none() {
        return None;
    }
    let (l, b) = (l.unwrap_or(0.0), b.unwrap_or(0.0));
    let to_bow = get(bow).unwrap_or(0.0).min(l);
    let to_starboard = get(starboard).unwrap_or(0.0).min(b);
    // Float `as` casts saturate, so a huge value is held at the type's largest.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = Size {
        to_bow: to_bow.min(511.0) as u16,
        to_stern: (l - to_bow).min(511.0) as u16,
        to_port: (b - to_starboard).min(63.0) as u8,
        to_starboard: to_starboard.min(63.0) as u8,
    };
    Some(s)
}

/// An aid's name: a length byte, an encoding byte (1: ASCII), then the text.
fn aton_name(r: &Reader) -> Option<String> {
    let len = usize::from(*r.0.get(26)?);
    if len < 2 || *r.0.get(27)? != 1 {
        return None;
    }
    r.text(
        28 * 8,
        len.saturating_sub(2).min(r.0.len().saturating_sub(28)),
    )
}

/// Radians a second as AIS's rate of turn: ±(4.733 × √(degrees a minute)), held within ±126
/// (±127 says "turning fast, no indicator", which N2K would say as a number).
fn ais_turn(rad_s: f64) -> i8 {
    let per_min = (rad_s.to_degrees() * 60.0).abs();
    #[allow(clippy::cast_possible_truncation)]
    let raw = (4.733 * per_min.sqrt()).round().min(126.0) as i8;
    if rad_s < 0.0 {
        raw.saturating_neg()
    } else {
        raw
    }
}

fn n2k_turn(raw: i8) -> f64 {
    let per_min = (f64::from(raw) / 4.733).powi(2);
    (per_min / 60.0).to_radians().copysign(f64::from(raw))
}

/// The PGN for `m`, and its bytes. None for a message with no PGN here (a safety message, a
/// long-range report, a base station's): sending it as another kind would make it a ship on
/// another plotter.
pub(crate) fn encode(m: &Message) -> Option<(u32, Vec<u8>)> {
    let none = Details::default();
    let (p, d) = (
        m.position().cloned().unwrap_or_default(),
        m.details().unwrap_or(&none),
    );
    let (pgn, len) = match &m.body {
        Body::ClassA { .. } => (129_038, 28),
        // Type 19's name and size go in its own static data; its position as class B's.
        Body::ClassB(_) | Body::ClassBExtended(..) => (129_039, 27),
        Body::Aton { details, .. } => (
            129_041,
            details
                .name
                .as_ref()
                .map_or(0, String::len)
                .min(34)
                .saturating_add(28),
        ),
        Body::StaticVoyage(_) => (129_794, 76),
        Body::ClassBStatic { part: Part::A, .. } => (129_809, 27),
        Body::ClassBStatic { part: Part::B, .. } => (129_810, 35),
        Body::SafetyText(_) | Body::LongRange(_) | Body::Other { .. } => return None,
    };
    let mut w = Writer::new(len);
    // 129039 and the static PGNs carry the AIS type too.
    w.raw(0, 6, u64::from(m.kind()));
    w.raw(6, 2, u64::from(m.repeat));
    w.raw(8, 32, u64::from(m.mmsi));
    let write_position = |w: &mut Writer| {
        w.signed_number(40, 32, COORD, p.position.map(|x| x.lon));
        w.signed_number(72, 32, COORD, p.position.map(|x| x.lat));
        w.raw(104, 1, u64::from(p.accurate));
        w.raw(106, 6, u64::from(p.second.unwrap_or(60)));
    };
    match pgn {
        129_038 | 129_039 => {
            write_position(&mut w);
            w.number(112, 16, ANGLE, p.cog_deg.map(f64::to_radians));
            w.number(128, 16, 0.01, p.sog_knots.map(|k| k * MS_PER_KNOT));
            w.number(
                168,
                16,
                ANGLE,
                p.heading_deg.map(|h| f64::from(h).to_radians()),
            );
            if pgn == 129_038 {
                w.signed_number(184, 16, RATE_16, p.rate_of_turn.map(n2k_turn));
                w.raw(200, 4, u64::from(p.status.unwrap_or(15)));
            }
        }
        129_041 => {
            write_position(&mut w);
            write_size(&mut w, d.size, 112, 128, 144, 160);
            let a = match &m.body {
                Body::Aton { aton, .. } => *aton,
                _ => Aton {
                    kind: 0,
                    virtual_aid: false,
                    off_position: false,
                },
            };
            w.raw(176, 5, u64::from(a.kind));
            w.raw(181, 1, u64::from(a.off_position));
            w.raw(182, 1, u64::from(a.virtual_aid));
            let name = d.name.as_deref().unwrap_or("");
            let n = len.saturating_sub(28);
            w.raw(208, 8, n.saturating_add(2) as u64);
            w.raw(216, 8, 1);
            w.text(224, n, Some(name));
        }
        129_794 => {
            w.number(40, 32, 1.0, d.imo.map(f64::from).or(Some(0.0)));
            w.text(72, 7, d.call_sign.as_deref());
            w.text(128, 20, d.name.as_deref());
            w.code(288, 8, Some(d.ship_type.unwrap_or(0)));
            write_size(&mut w, d.size, 296, 312, 328, 344);
            w.number(408, 16, 0.01, d.draught_m);
            w.text(424, 20, d.destination.as_deref());
        }
        129_809 => w.text(40, 20, d.name.as_deref()),
        _ => {
            w.code(40, 8, Some(d.ship_type.unwrap_or(0)));
            w.text(104, 7, d.call_sign.as_deref());
            write_size(&mut w, d.size, 160, 176, 192, 208);
        }
    }
    Some((pgn, w.0))
}

fn write_size(
    w: &mut Writer,
    size: Option<Size>,
    length: usize,
    beam: usize,
    starboard: usize,
    bow: usize,
) {
    if let Some(s) = size {
        let m = |v: u16| Some(f64::from(v));
        // AIS sends them in 9 and 6 bits, so the sums fit.
        w.number(length, 16, 0.1, m(s.to_bow.saturating_add(s.to_stern)));
        w.number(
            beam,
            16,
            0.1,
            m(u16::from(s.to_port).saturating_add(u16::from(s.to_starboard))),
        );
        w.number(starboard, 16, 0.1, m(u16::from(s.to_starboard)));
        w.number(bow, 16, 0.1, m(s.to_bow));
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message as N2k, decode, encode};

    use super::*;

    fn back(m: &Message) -> Message {
        let (pgn, data) = encode(&N2k::Ais(m.clone())).unwrap();
        let Some(N2k::Ais(m)) = decode(pgn, &data) else {
            panic!("not AIS")
        };
        m
    }

    #[test]
    fn a_class_a_report_both_ways() {
        let q = Position {
            position: Some(LatLon {
                lat: 47.65,
                lon: -122.41,
            }),
            sog_knots: Some(12.0),
            cog_deg: Some(271.5),
            heading_deg: Some(270),
            status: Some(0),
            rate_of_turn: Some(-20),
            accurate: true,
            second: Some(34),
        };
        let m = Message {
            repeat: 0,
            mmsi: 366_123_456,
            body: Body::ClassA {
                kind: ClassAKind::Assigned,
                report: q.clone(),
            },
        };
        let got = back(&m);
        let Body::ClassA { kind, report: p } = got.body else {
            panic!("not class A: {got:?}")
        };
        assert_eq!((kind, got.mmsi), (ClassAKind::Assigned, 366_123_456));
        assert!((p.sog_knots.unwrap() - 12.0).abs() < 0.02);
        assert!((p.cog_deg.unwrap() - 271.5).abs() < 0.01);
        assert_eq!(
            (p.heading_deg, p.status, p.second, p.accurate),
            (q.heading_deg, q.status, q.second, true)
        );
        assert_eq!(p.rate_of_turn, Some(-20));
        let pos = p.position.unwrap();
        assert!((pos.lat - 47.65).abs() < 1e-6 && (pos.lon + 122.41).abs() < 1e-6);
    }

    #[test]
    fn static_data_both_ways() {
        let m = Message {
            repeat: 0,
            mmsi: 366_123_456,
            body: Body::StaticVoyage(Details {
                name: Some("WENATCHEE".into()),
                call_sign: Some("WCY2728".into()),
                imo: Some(9_618_331),
                ship_type: Some(60),
                size: Some(Size {
                    to_bow: 50,
                    to_stern: 152,
                    to_port: 13,
                    to_starboard: 13,
                }),
                draught_m: Some(5.2),
                destination: Some("SEATTLE".into()),
            }),
        };
        assert_eq!(back(&m), m);
    }

    #[test]
    fn class_b_parts_and_an_aid() {
        for m in [
            Message {
                repeat: 0,
                mmsi: 338_000_001,
                body: Body::ClassBStatic {
                    part: Part::A,
                    details: Details {
                        name: Some("SEA DOG".into()),
                        ..Details::default()
                    },
                },
            },
            Message {
                repeat: 0,
                mmsi: 993_669_001,
                body: Body::Aton {
                    report: Position {
                        position: Some(LatLon {
                            lat: 47.6,
                            lon: -122.4,
                        }),
                        ..Position::default()
                    },
                    details: Details {
                        name: Some("WEST POINT LIGHTED BUOY".into()),
                        ..Details::default()
                    },
                    aton: Aton {
                        kind: 24,
                        virtual_aid: true,
                        off_position: false,
                    },
                },
            },
        ] {
            // The same, but for a last bit of floating point in the position.
            let got = back(&m);
            assert_eq!(got.details(), m.details());
            assert_eq!(encode(&N2k::Ais(got)), encode(&N2k::Ais(m)));
        }
    }

    /// A message with no PGN of its own isn't sent as another kind (a beacon's safety message
    /// used to go out as a class A ship).
    #[test]
    fn what_has_no_pgn_isnt_sent() {
        for body in [
            Body::SafetyText("MOB TEST".into()),
            Body::LongRange(Position::default()),
            Body::Other { kind: 4 },
        ] {
            let m = Message {
                repeat: 0,
                mmsi: 972_011_234,
                body,
            };
            assert_eq!(encode(&N2k::Ais(m)), None);
        }
    }
}
