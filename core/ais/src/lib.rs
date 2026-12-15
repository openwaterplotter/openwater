//! AIS for chartcore (FR-DAT-010): what other ships broadcast about themselves.
//!
//! An AIS message reaches us wrapped in one or more `!AIVDM` sentences (`nmea0183` reads
//! those). [`Assembler`] puts the fragments of a message back together and [`decode`]s
//! its bits into a [`Message`]: who sent it, where it is, how it's moving, and what it is.
//! [`sentences`] does the reverse; the simulator (`chartsim`) and the round-trip tests use
//! it.
//!
//! ```
//! use ais::Assembler;
//! use nmea0183::{Message as Nmea, parse};
//!
//! let line = "!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C";
//! let Nmea::Vdm(vdm) = parse(line)?.message else { unreachable!() };
//! let ship = Assembler::default().add(&vdm, false).unwrap().unwrap();
//! assert_eq!(ship.mmsi, 477553000);
//! # Ok::<(), nmea0183::Error>(())
//! ```
//!
//! Like the NMEA parsers, nothing here may panic on what a radio receives (hard rule 5).

// Parsers never panic on input (hard rule 5): the usual ways to panic, and integer arithmetic
// that can overflow or divide by zero, are compile errors outside tests. The same lints are in
// every parser crate (nmea0183, n2k, ais, gpx, tz) and enc's modules that read chart files.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::arithmetic_side_effects
    )
)]

mod bits;
mod message;
#[cfg(feature = "nmea0183")]
mod sentences;

pub use bits::{BitWriter, Bits};
pub use message::{Aton, Body, ClassAKind, Details, Message, Part, Position, Size, decode, encode};
#[cfg(feature = "nmea0183")]
pub use sentences::{Assembler, sentences};

/// Why a message could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("AIS payload has characters outside the 6-bit set, or bad fill bits")]
    BadPayload,
    #[error("AIS message type {kind} is too short ({bits} bits)")]
    TooShort { kind: u8, bits: usize },
    #[error("AIS message type 24 with a reserved part number")]
    ReservedPart,
}

#[cfg(all(test, feature = "nmea0183"))]
mod tests {
    use nmea0183::{LatLon, parse};

    use super::*;

    /// Feed lines through `parse` and an assembler; the messages that come out.
    fn read(lines: &[&str]) -> Vec<Message> {
        let mut asm = Assembler::default();
        lines
            .iter()
            .filter_map(|line| match parse(line).unwrap().message {
                nmea0183::Message::Vdm(v) => asm.add(&v, false).unwrap(),
                nmea0183::Message::Vdo(v) => asm.add(&v, true).unwrap(),
                other => panic!("not AIS: {other:?}"),
            })
            .collect()
    }

    fn one(line: &str) -> Message {
        read(&[line]).remove(0)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn class_a_position() {
        // A ship moored in Seattle (a widely used test message).
        let m = one("!AIVDM,1,1,,B,177KQJ5000G?tO`K>RA1wUbN0TKH,0*5C");
        assert_eq!((m.kind(), m.mmsi), (1, 477553000));
        let Body::ClassA { kind, report: p } = m.body else {
            panic!("not class A: {m:?}")
        };
        assert_eq!(kind, ClassAKind::Scheduled);
        assert_eq!(p.status, Some(5));
        assert!(p.is_moored());
        assert_eq!(p.sog_knots, Some(0.0));
        let pos = p.position.unwrap();
        assert!(
            close(pos.lat, 47.582833) && close(pos.lon, -122.345832),
            "{pos:?}"
        );
        assert_eq!(p.cog_deg, Some(51.0));
        assert_eq!(p.heading_deg, Some(181));
        assert_eq!(p.second, Some(15));
    }

    #[test]
    fn static_and_voyage_data_in_two_sentences() {
        let ms = read(&[
            "!AIVDM,2,1,1,A,55?MbV02;H;s<HtKR20EHE:0@T4@Dn2222222216L961O5Gf0NSQEp6ClRp8,0",
            "!AIVDM,2,2,1,A,88888888880,2",
        ]);
        assert_eq!(ms.len(), 1);
        let m = &ms[0];
        assert_eq!((m.kind(), m.mmsi), (5, 351759000));
        let Body::StaticVoyage(d) = &m.body else {
            panic!("not type 5: {m:?}")
        };
        assert_eq!(d.imo, Some(9134270));
        assert_eq!(d.call_sign.as_deref(), Some("3FOF8"));
        assert_eq!(d.name.as_deref(), Some("EVER DIADEM"));
        assert_eq!(d.ship_type, Some(70));
        assert_eq!(
            d.size,
            Some(Size {
                to_bow: 225,
                to_stern: 70,
                to_port: 1,
                to_starboard: 31
            })
        );
        assert_eq!(d.draught_m, Some(12.2));
        assert_eq!(d.destination.as_deref(), Some("NEW YORK"));
    }

    #[test]
    fn class_b_position() {
        let m = one("!AIVDM,1,1,,A,B52K>;h00Fc>jpUlNV@ikwpUoP06,0");
        assert_eq!((m.kind(), m.mmsi), (18, 338087471));
        let Body::ClassB(p) = m.body else {
            panic!("not class B: {m:?}")
        };
        assert_eq!(p.sog_knots, Some(0.1));
        let pos = p.position.unwrap();
        assert!(
            close(pos.lat, 40.68454) && close(pos.lon, -74.072133),
            "{pos:?}"
        );
        assert_eq!(p.cog_deg, Some(79.6));
        assert_eq!(p.heading_deg, None);
        assert_eq!(p.second, Some(49));
        assert_eq!(p.status, None);
    }

    #[test]
    fn class_b_static_data_in_two_parts() {
        let a = one("!AIVDM,1,1,,A,H42O55i18tMET00000000000000,2");
        let Body::ClassBStatic {
            part: Part::A,
            details,
        } = &a.body
        else {
            panic!("not part A: {a:?}")
        };
        assert_eq!((a.kind(), a.mmsi), (24, 271041815));
        assert_eq!(details.name.as_deref(), Some("PROGUY"));
        let b = one("!AIVDM,1,1,,A,H42O55lti4hhhilD3nink000?050,0");
        let Body::ClassBStatic {
            part: Part::B,
            details: d,
        } = b.body
        else {
            panic!("not part B: {b:?}")
        };
        assert_eq!(d.ship_type, Some(60));
        assert_eq!(d.call_sign.as_deref(), Some("TC6163"));
        assert_eq!(
            d.size,
            Some(Size {
                to_bow: 0,
                to_stern: 15,
                to_port: 0,
                to_starboard: 5
            })
        );
    }

    #[test]
    fn a_fragment_without_its_first_is_counted() {
        let mut asm = Assembler::default();
        let nmea0183::Message::Vdm(second) = parse("!AIVDM,2,2,1,A,88888888880,2").unwrap().message
        else {
            panic!()
        };
        assert_eq!(asm.add(&second, false), Ok(None));
        assert_eq!(asm.orphans(), 1);
    }

    #[test]
    fn other_types_say_who_sent_them() {
        // Type 4, a base station report.
        let m = one("!AIVDM,1,1,,A,403OviQuMGCqWrRO9>E6fE700@GO,0");
        assert_eq!(m.body, Body::Other { kind: 4 });
        assert_eq!(m.position(), None);
    }

    #[test]
    fn a_reserved_class_b_part_is_refused() {
        // Part A's sample with its part number made 2 ("H42O55i" → "H42O55q").
        let nmea0183::Message::Vdm(v) = parse("!AIVDM,1,1,,A,H42O55q18tMET00000000000000,2")
            .unwrap()
            .message
        else {
            panic!()
        };
        assert_eq!(
            Assembler::default().add(&v, false),
            Err(Error::ReservedPart)
        );
    }

    #[test]
    fn a_safety_message() {
        // Type 14 (pyais's and gpsd's sample): a broadcast text.
        let m = one("!AIVDM,1,1,,A,>5?Per18=HB1U:1@E=B0m<L,2");
        assert_eq!(m.mmsi, 351_809_000);
        assert_eq!(m.body, Body::SafetyText("RCVD YR TEST MSG".into()));
        // A beacon's, through our own encoding and the sentences it goes out in.
        let beacon = Message {
            repeat: 0,
            mmsi: 972_011_234,
            body: Body::SafetyText("MOB TEST".into()),
        };
        let lines = sentences(&beacon, false, Some('A'), 1);
        let line = lines.first().unwrap();
        assert_eq!(one(line.split('*').next().unwrap()), beacon);
    }

    #[test]
    fn an_aid_to_navigation() {
        // A Canadian Coast Guard aid (pyais's test message for type 21).
        let m = read(&[
            "!AIVDM,2,1,7,B,E4eHJhPR37q0000000000000000KUOSc=rq4h00000a,0",
            "!AIVDM,2,2,7,B,@20,4",
        ])
        .remove(0);
        let Body::Aton {
            report,
            details: d,
            aton,
        } = &m.body
        else {
            panic!("not an aid: {m:?}")
        };
        let p = report.position.unwrap();
        assert_eq!(m.mmsi, 316021442);
        assert_eq!(d.name.as_deref(), Some("DFO2"));
        assert_eq!(
            *aton,
            Aton {
                kind: 1,
                virtual_aid: false,
                off_position: true
            }
        );
        // Off Sidney, British Columbia.
        assert!(close(p.lat, 48.65457) && close(p.lon, -123.429155), "{p:?}");
        // A virtual one, with a name past 20 characters, and back the same.
        let made = Message {
            repeat: 0,
            mmsi: 993_669_001,
            body: Body::Aton {
                report: Position {
                    position: Some(LatLon {
                        lat: 47.65,
                        lon: -122.45,
                    }),
                    second: Some(12),
                    ..Position::default()
                },
                details: Details {
                    name: Some("WRECK WEST POINT EAST SIDE".into()),
                    ..Details::default()
                },
                aton: Aton {
                    kind: 28,
                    virtual_aid: true,
                    off_position: false,
                },
            },
        };
        let lines = sentences(&made, false, Some('A'), 3);
        let back = read(&lines.iter().map(String::as_str).collect::<Vec<_>>()).remove(0);
        assert_eq!(back, made);
        // A space just where the name goes on into its second field is kept (a case proptest
        // found).
        let mut spaced = made.clone();
        if let Body::Aton { details, .. } = &mut spaced.body {
            details.name = Some("NORTH JETTY LIGHT NO 12".into());
        }
        let lines = sentences(&spaced, false, Some('A'), 3);
        let back = read(&lines.iter().map(String::as_str).collect::<Vec<_>>()).remove(0);
        assert_eq!(back, spaced);
        // Letters AIS can't carry are counted as one character each, and sent as `?`.
        let mut accented = made.clone();
        if let Body::Aton { details, .. } = &mut accented.body {
            details.name = Some("ÎLE DE RÉ PHARE DES BALEINES".into());
        }
        let lines = sentences(&accented, false, Some('A'), 3);
        let back = read(&lines.iter().map(String::as_str).collect::<Vec<_>>()).remove(0);
        assert_eq!(
            back.details().and_then(|d| d.name.as_deref()),
            Some("?LE DE R? PHARE DES BALEINES")
        );
    }

    #[test]
    fn short_messages_are_rejected() {
        assert_eq!(
            decode(&Bits::from_armor("1", 0).unwrap()),
            Err(Error::TooShort { kind: 1, bits: 6 })
        );
    }

    #[test]
    fn encoded_messages_read_back() {
        let ship = Message {
            repeat: 0,
            mmsi: 366123456,
            body: Body::ClassA {
                kind: ClassAKind::Scheduled,
                report: Position {
                    position: Some(LatLon {
                        lat: 47.6,
                        lon: -122.4,
                    }),
                    sog_knots: Some(12.3),
                    cog_deg: Some(270.5),
                    heading_deg: Some(271),
                    status: Some(0),
                    rate_of_turn: Some(0),
                    second: Some(30),
                    ..Position::default()
                },
            },
        };
        let lines = sentences(&ship, false, Some('A'), 0);
        assert_eq!(lines.len(), 1);
        assert_eq!(read(&[&lines[0]]), [ship]);

        let details = Message {
            repeat: 0,
            mmsi: 366123456,
            body: Body::StaticVoyage(Details {
                name: Some("SEA SPRITE".into()),
                call_sign: Some("WDE1234".into()),
                ship_type: Some(37),
                destination: Some("FRIDAY HARBOR".into()),
                ..Details::default()
            }),
        };
        let lines = sentences(&details, false, Some('B'), 4);
        assert_eq!(lines.len(), 2);
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert_eq!(read(&refs), [details]);
    }
}
