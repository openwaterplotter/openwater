//! What AIS messages say, and their bit layouts (ITU-R M.1371-5). Decoded for the chart:
//! positions (types 1, 2, 3, 18, 19, 27), ship details (types 5, 19, 24), aids to
//! navigation (type 21) and safety messages broadcast to all (type 14: a rescue beacon's
//! "MOB ACTIVE" or "SART TEST"). Every other type is read only as far as who sent it.

use latlon::LatLon;

use crate::Error;
use crate::bits::{BitWriter, Bits};

/// One AIS message, from one ship (or base station, or aid to navigation): who sent it, and
/// what it says, by its type (each type carries only the fields it has).
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// How many times a repeater has passed it on, 0-3.
    pub repeat: u8,
    /// Maritime Mobile Service Identity: who sent it.
    pub mmsi: u32,
    pub body: Body,
}

/// What a message says, by its type.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Types 1, 2 and 3: a class A position report.
    ClassA { kind: ClassAKind, report: Position },
    /// Type 5: a class A ship's static and voyage data.
    StaticVoyage(Details),
    /// Type 14: a safety message broadcast to all, e.g. "MOB ACTIVE", "SART TEST".
    SafetyText(String),
    /// Type 18: a class B position report.
    ClassB(Position),
    /// Type 19: a class B position report with the ship's name, type and size.
    ClassBExtended(Position, Details),
    /// Type 21: an aid to navigation's report: where it is, its name and size, and what kind
    /// of mark it is.
    Aton {
        report: Position,
        details: Details,
        aton: Aton,
    },
    /// Type 24: a class B ship's static data, in two parts.
    ClassBStatic { part: Part, details: Details },
    /// Type 27: a long-range position report (satellite AIS), coarser.
    LongRange(Position),
    /// Any other type (a base station's report, say): read only as far as who sent it. Not a
    /// type with a body above.
    Other { kind: u8 },
}

/// Which of types 1, 2 and 3 a class A report came as (ITU-R M.1371 table 46).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassAKind {
    /// Type 1.
    Scheduled,
    /// Type 2: on a schedule a base station assigned.
    Assigned,
    /// Type 3: in answer to being asked.
    Interrogated,
}

/// The parts of a type 24. Part A has the name; part B the type, call sign and size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    A,
    B,
}

impl Message {
    /// The message type, 1-27 (63 at most, from its 6 bits).
    pub fn kind(&self) -> u8 {
        match &self.body {
            Body::ClassA { kind, .. } => match kind {
                ClassAKind::Scheduled => 1,
                ClassAKind::Assigned => 2,
                ClassAKind::Interrogated => 3,
            },
            Body::StaticVoyage(_) => 5,
            Body::SafetyText(_) => 14,
            Body::ClassB(_) => 18,
            Body::ClassBExtended(..) => 19,
            Body::Aton { .. } => 21,
            Body::ClassBStatic { .. } => 24,
            Body::LongRange(_) => 27,
            Body::Other { kind } => *kind,
        }
    }

    /// Where the sender is and how it's moving, for the types that say.
    pub fn position(&self) -> Option<&Position> {
        match &self.body {
            Body::ClassA { report, .. } | Body::Aton { report, .. } => Some(report),
            Body::ClassB(p) | Body::ClassBExtended(p, _) | Body::LongRange(p) => Some(p),
            _ => None,
        }
    }

    /// Name, size, destination..., for the types that say.
    pub fn details(&self) -> Option<&Details> {
        match &self.body {
            Body::StaticVoyage(d)
            | Body::ClassBExtended(_, d)
            | Body::Aton { details: d, .. }
            | Body::ClassBStatic { details: d, .. } => Some(d),
            _ => None,
        }
    }
}

/// A position report. `None` is "not available", as the sender said.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Position {
    pub position: Option<LatLon>,
    pub sog_knots: Option<f64>,
    /// Course over ground, degrees true.
    pub cog_deg: Option<f64>,
    /// True heading, whole degrees.
    pub heading_deg: Option<u16>,
    /// Navigational status (class A, and type 27): see [`Position::is_moored`].
    pub status: Option<u8>,
    /// Rate of turn as sent (class A only): ±127 is turning fast with no turn indicator;
    /// otherwise degrees a minute = (value / 4.733)², with its sign.
    pub rate_of_turn: Option<i8>,
    /// Position accuracy better than 10 m (a differential fix).
    pub accurate: bool,
    /// The second of the minute (UTC) when the position was taken.
    pub second: Option<u8>,
}

impl Position {
    /// At anchor (status 1) or moored (5): drawn small, without a course line (ADR-0008 §6).
    pub fn is_moored(&self) -> bool {
        matches!(self.status, Some(1 | 5))
    }
}

/// Static and voyage data. `None` is "not given".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Details {
    pub name: Option<String>,
    pub call_sign: Option<String>,
    pub imo: Option<u32>,
    /// Ship and cargo type, e.g. 36 sailing, 37 pleasure craft, 60-69 passenger, 70-79 cargo.
    pub ship_type: Option<u8>,
    pub size: Option<Size>,
    pub draught_m: Option<f64>,
    pub destination: Option<String>,
}

/// What an aid to navigation says about itself (type 21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aton {
    /// Its type (ITU-R M.1371 table 72): e.g. 5 light, 9-12 cardinal beacons N/E/S/W, 13/14
    /// port/starboard beacons, 20-23 cardinal buoys, 24/25 port/starboard buoys, 28 isolated
    /// danger, 29 safe water, 30 special mark; 0 not given.
    pub kind: u8,
    /// Nothing is there: a mark broadcast to show something, e.g. a new wreck (Chart No. 1 S 18).
    pub virtual_aid: bool,
    /// A floating aid that is away from where it should be.
    pub off_position: bool,
}

/// Where the AIS antenna (the reported position) is on the ship, in meters from each end
/// and side. The ship is `to_bow + to_stern` long and `to_port + to_starboard` wide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub to_bow: u16,
    pub to_stern: u16,
    pub to_port: u8,
    pub to_starboard: u8,
}

/// The fewest bits each type may have. Type 5 is 424, but some senders drop the last few
/// spare bits; type 24 part A is 160 + 8 spare.
fn min_bits(kind: u8, part: u8) -> usize {
    match (kind, part) {
        (1..=3 | 18, _) => 168,
        (5, _) => 420,
        (19, _) => 312,
        (24, 0) => 160,
        (24, _) => 168,
        (27, _) => 96,
        (21, _) => 272,
        (14, _) => 40,
        _ => 38,
    }
}

/// Read a message out of its bits.
pub fn decode(bits: &Bits) -> Result<Message, Error> {
    // A u32 field of 6 bits always fits a u8 (and 2 bits, and so on), so the `as u8`
    // casts below never lose anything.
    let kind = bits.u(0, 6) as u8;
    let part = if kind == 24 { bits.u(38, 2) as u8 } else { 0 };
    // Type 24 parts 2 and 3 are reserved: not something to read.
    if part > 1 {
        return Err(Error::ReservedPart);
    }
    if bits.len() < min_bits(kind, part) {
        return Err(Error::TooShort {
            kind,
            bits: bits.len(),
        });
    }
    let body = match kind {
        1..=3 => {
            let rot = bits.i(42, 8);
            let kind = match kind {
                1 => ClassAKind::Scheduled,
                2 => ClassAKind::Assigned,
                _ => ClassAKind::Interrogated,
            };
            let report = Position {
                status: status(bits.u(38, 4)),
                rate_of_turn: (rot != -128).then_some(rot as i8),
                sog_knots: sog(bits.u(50, 10)),
                accurate: bits.flag(60),
                position: lat_lon(bits.i(61, 28), bits.i(89, 27), 600_000.0),
                cog_deg: cog(bits.u(116, 12)),
                heading_deg: heading(bits.u(128, 9)),
                second: second(bits.u(137, 6)),
            };
            Body::ClassA { kind, report }
        }
        18 | 19 => {
            let report = Position {
                sog_knots: sog(bits.u(46, 10)),
                accurate: bits.flag(56),
                position: lat_lon(bits.i(57, 28), bits.i(85, 27), 600_000.0),
                cog_deg: cog(bits.u(112, 12)),
                heading_deg: heading(bits.u(124, 9)),
                second: second(bits.u(133, 6)),
                ..Position::default()
            };
            if kind == 18 {
                Body::ClassB(report)
            } else {
                let details = Details {
                    name: bits.text(143, 20),
                    ship_type: nonzero(bits.u(263, 8)).map(|t| t as u8),
                    size: size(bits, 271),
                    ..Details::default()
                };
                Body::ClassBExtended(report, details)
            }
        }
        5 => Body::StaticVoyage(Details {
            imo: nonzero(bits.u(40, 30)),
            call_sign: bits.text(70, 7),
            name: bits.text(112, 20),
            ship_type: nonzero(bits.u(232, 8)).map(|t| t as u8),
            size: size(bits, 240),
            draught_m: nonzero(bits.u(294, 8)).map(|d| f64::from(d) / 10.0),
            destination: bits.text(302, 20),
        }),
        24 => match part {
            0 => Body::ClassBStatic {
                part: Part::A,
                details: Details {
                    name: bits.text(40, 20),
                    ..Details::default()
                },
            },
            1 => Body::ClassBStatic {
                part: Part::B,
                details: Details {
                    ship_type: nonzero(bits.u(40, 8)).map(|t| t as u8),
                    call_sign: bits.text(90, 7),
                    size: size(bits, 132),
                    ..Details::default()
                },
            },
            // Refused above.
            _ => return Err(Error::ReservedPart),
        },
        21 => {
            let report = Position {
                accurate: bits.flag(163),
                position: lat_lon(bits.i(164, 28), bits.i(192, 27), 600_000.0),
                second: second(bits.u(253, 6)),
                ..Position::default()
            };
            // A name longer than 20 characters goes on after the fixed part, up to 14 more.
            let more = (bits.len().saturating_sub(272) / 6).min(14);
            // A space where the two parts meet belongs to the name ("BUOY" + " 12"), so the
            // first part is joined untrimmed.
            let name = match bits.text(272, more) {
                None => bits.text(43, 20),
                Some(rest) => Some(bits.text_untrimmed(43, 20) + &rest),
            };
            Body::Aton {
                report,
                details: Details {
                    name,
                    size: size(bits, 219),
                    ..Details::default()
                },
                aton: Aton {
                    kind: bits.u(38, 5) as u8,
                    off_position: bits.flag(259),
                    virtual_aid: bits.flag(269),
                },
            }
        }
        // Safety related broadcast: two spare bits, then the text, as long as the message
        // (up to 161 characters over five slots).
        14 => {
            let chars = (bits.len().saturating_sub(40) / 6).min(161);
            Body::SafetyText(bits.text(40, chars).unwrap_or_default())
        }
        27 => {
            let sog = bits.u(79, 6);
            let cog = bits.u(85, 9);
            Body::LongRange(Position {
                accurate: bits.flag(38),
                status: status(bits.u(40, 4)),
                position: lat_lon(bits.i(44, 18), bits.i(62, 17), 600.0),
                sog_knots: (sog != 63).then_some(f64::from(sog)),
                cog_deg: (cog < 360).then_some(f64::from(cog)),
                ..Position::default()
            })
        }
        _ => Body::Other { kind },
    };
    Ok(Message {
        repeat: bits.u(6, 2) as u8,
        mmsi: bits.u(8, 30),
        body,
    })
}

/// Write a message as bits; [`decode`] gives it back. Fields we don't decode (spare and
/// radio bits, class B flags) are written as zeros, except that a class B report says it
/// comes from a "CS" (carrier-sense) unit, as nearly all do.
pub fn encode(m: &Message) -> Bits {
    let mut w = BitWriter::default();
    w.u(u32::from(m.kind()), 6)
        .u(u32::from(m.repeat), 2)
        .u(m.mmsi, 30);
    let none = Details::default();
    let (p, d) = (
        m.position().cloned().unwrap_or_default(),
        m.details().unwrap_or(&none),
    );
    match &m.body {
        Body::ClassA { .. } => {
            w.u(u32::from(p.status.unwrap_or(15)), 4)
                .i(p.rate_of_turn.map_or(-128, i32::from), 8)
                .u(write_sog(p.sog_knots), 10)
                .flag(p.accurate);
            write_lat_lon(&mut w, p.position, 600_000.0, 28, 27);
            w.u(write_cog(p.cog_deg), 12)
                .u(u32::from(p.heading_deg.unwrap_or(511)), 9)
                .u(u32::from(p.second.unwrap_or(60)), 6)
                .u(0, 2 + 3 + 1 + 19);
        }
        Body::ClassB(_) | Body::ClassBExtended(..) => {
            w.u(0, 8).u(write_sog(p.sog_knots), 10).flag(p.accurate);
            write_lat_lon(&mut w, p.position, 600_000.0, 28, 27);
            w.u(write_cog(p.cog_deg), 12)
                .u(u32::from(p.heading_deg.unwrap_or(511)), 9)
                .u(u32::from(p.second.unwrap_or(60)), 6);
            if matches!(m.body, Body::ClassB(_)) {
                // Reserved, then the CS unit flag; display, DSC, band, message 22,
                // assigned all off.
                w.u(0, 2).flag(true).u(0, 5 + 1 + 20);
            } else {
                w.u(0, 4)
                    .text(d.name.as_deref(), 20)
                    .u(u32::from(d.ship_type.unwrap_or(0)), 8);
                write_size(&mut w, d.size);
                w.u(0, 4 + 1 + 1 + 1 + 4);
            }
        }
        Body::StaticVoyage(_) => {
            w.u(0, 2)
                .u(d.imo.unwrap_or(0), 30)
                .text(d.call_sign.as_deref(), 7)
                .text(d.name.as_deref(), 20)
                .u(u32::from(d.ship_type.unwrap_or(0)), 8);
            write_size(&mut w, d.size);
            w.u(0, 4)
                // ETA not given: month 0, day 0, hour 24, minute 60.
                .u(0, 4 + 5)
                .u(24, 5)
                .u(60, 6)
                .u(
                    d.draught_m
                        .map_or(0, |m| (m * 10.0).round().clamp(0.0, 255.0) as u32),
                    8,
                )
                .text(d.destination.as_deref(), 20)
                .u(0, 2);
        }
        Body::ClassBStatic { part, .. } => {
            if *part == Part::A {
                w.u(0, 2).text(d.name.as_deref(), 20).u(0, 8);
            } else {
                w.u(1, 2);
                w.u(u32::from(d.ship_type.unwrap_or(0)), 8)
                    .u(0, 42)
                    .text(d.call_sign.as_deref(), 7);
                write_size(&mut w, d.size);
                w.u(0, 6);
            }
        }
        Body::Aton { aton: a, .. } => {
            let name: Vec<char> = d.name.as_deref().unwrap_or("").chars().collect();
            let (first, rest): (String, String) = (
                name.iter().take(20).collect(),
                name.iter().skip(20).take(14).collect(),
            );
            w.u(u32::from(a.kind), 5)
                .text(Some(&first), 20)
                .flag(p.accurate);
            write_lat_lon(&mut w, p.position, 600_000.0, 28, 27);
            write_size(&mut w, d.size);
            // Fix type not given; then regional bits, RAIM, assigned mode and a spare, all 0.
            w.u(0, 4)
                .u(u32::from(p.second.unwrap_or(60)), 6)
                .flag(a.off_position)
                .u(0, 8 + 1)
                .flag(a.virtual_aid)
                .u(0, 2);
            if !rest.is_empty() {
                let chars = rest.chars().count();
                w.text(Some(&rest), chars);
                w.u(0, spare_bits(chars));
            }
        }
        Body::LongRange(_) => {
            // RAIM off.
            w.flag(p.accurate)
                .flag(false)
                .u(u32::from(p.status.unwrap_or(15)), 4);
            write_lat_lon(&mut w, p.position, 600.0, 18, 17);
            w.u(
                p.sog_knots
                    .map_or(63, |s| s.round().clamp(0.0, 62.0) as u32),
                6,
            )
            .u(
                p.cog_deg
                    .map_or(511, |c| c.round().clamp(0.0, 359.0) as u32),
                9,
            )
            .u(0, 2);
        }
        Body::SafetyText(text) => {
            // Up to 161 characters (one AIS can't carry becomes `?`).
            let chars = text.chars().count().min(161);
            w.u(0, 2).text(Some(text), chars);
            // Decoded, the spare bits read as padding.
            w.u(0, spare_bits(chars));
        }
        Body::Other { .. } => {}
    }
    w.finish()
}

fn status(v: u32) -> Option<u8> {
    (v != 15).then_some(v as u8)
}

fn nonzero(v: u32) -> Option<u32> {
    (v != 0).then_some(v)
}

/// Tenths of a knot; 1023 is not available, 1022 is "102.2 knots or more".
fn sog(v: u32) -> Option<f64> {
    (v != 1023).then(|| f64::from(v) / 10.0)
}

fn write_sog(knots: Option<f64>) -> u32 {
    knots.map_or(1023, |k| (k * 10.0).round().clamp(0.0, 1022.0) as u32)
}

/// Tenths of a degree; 3600 is not available.
fn cog(v: u32) -> Option<f64> {
    (v < 3600).then(|| f64::from(v) / 10.0)
}

fn write_cog(deg: Option<f64>) -> u32 {
    deg.map_or(3600, |c| (c * 10.0).round().clamp(0.0, 3599.0) as u32)
}

/// 511 is not available.
fn heading(v: u32) -> Option<u16> {
    (v < 360).then_some(v as u16)
}

/// 60 is not available; 61-63 say the positioning system is in manual, dead reckoning or
/// out of order mode, which for us is the same.
fn second(v: u32) -> Option<u8> {
    (v < 60).then_some(v as u8)
}

/// Longitude and latitude in units of `per_degree` (1/10 000 minute, or 1/10 minute in
/// type 27). 181° and 91° mean not available; anything else out of range is treated so.
fn lat_lon(lon: i32, lat: i32, per_degree: f64) -> Option<LatLon> {
    let (lat, lon) = (f64::from(lat) / per_degree, f64::from(lon) / per_degree);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon))
        .then_some(LatLon { lat, lon })
}

fn write_lat_lon(
    w: &mut BitWriter,
    p: Option<LatLon>,
    per_degree: f64,
    lon_bits: usize,
    lat_bits: usize,
) {
    let (lat, lon) = p.map_or((91.0, 181.0), |p| (p.lat, p.lon));
    w.i((lon * per_degree).round() as i32, lon_bits)
        .i((lat * per_degree).round() as i32, lat_bits);
}

/// Spare bits after `chars` 6-bit characters, to a whole number of bytes.
fn spare_bits(chars: usize) -> usize {
    8usize.saturating_sub(chars.saturating_mul(6) % 8) % 8
}

fn size(bits: &Bits, at: usize) -> Option<Size> {
    let s = Size {
        to_bow: bits.u(at, 9) as u16,
        to_stern: bits.u(at.saturating_add(9), 9) as u16,
        to_port: bits.u(at.saturating_add(18), 6) as u8,
        to_starboard: bits.u(at.saturating_add(24), 6) as u8,
    };
    (s != Size {
        to_bow: 0,
        to_stern: 0,
        to_port: 0,
        to_starboard: 0,
    })
    .then_some(s)
}

fn write_size(w: &mut BitWriter, s: Option<Size>) {
    let s = s.unwrap_or(Size {
        to_bow: 0,
        to_stern: 0,
        to_port: 0,
        to_starboard: 0,
    });
    w.u(u32::from(s.to_bow), 9)
        .u(u32::from(s.to_stern), 9)
        .u(u32::from(s.to_port), 6)
        .u(u32::from(s.to_starboard), 6);
}
