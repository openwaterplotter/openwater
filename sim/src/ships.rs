//! Other ships (FR-SIM-006, docs/04-simulator.md §4.2): placed, steered and named from the
//! web page or the control API, each moving like the boat (the same turning model), and sent
//! as AIS (`!AIVDM`) with the core's own encoder, so the plotter's decoder is tested by
//! round trip.
//!
//! Each ship reports at the rates ITU-R M.1371 sets (class A every 10 s, faster above 14 kn;
//! class B every 30 s; slower when still), and at once after any change, so a steer shows on
//! the plotter straight away. Its name and size go every minute instead of AIS's 6, so a
//! plotter that has just connected names the ships within a minute (handy in a video).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::vessel::{MAX_SPEED_KNOTS, Vessel};

/// How often a ship's name and size are sent.
const DETAILS_EVERY_S: f64 = 60.0;
/// The first MMSI given out: US-looking (366), and not a real ship's as far as we know.
pub const FIRST_MMSI: u32 = 366_990_001;
/// Most ships at once; enough for any scenario, and a bad script can't flood the plotter.
pub const MAX_SHIPS: usize = 200;

/// Class A (ships that must carry AIS) or class B (leisure boats, smaller sets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Class {
    #[default]
    A,
    B,
}

/// How many of a ship's latest AIS sentences the page is shown.
pub const KEEP_AIS_LINES: usize = 4;

/// A rescue beacon sending AIS, told apart by its number (ITU-R M.585): an AIS-SART from a
/// life raft (970xxyyyy), a man overboard beacon (972xxyyyy) or an EPIRB with AIS (974xxyyyy).
/// It reports navigational status 14, "AIS-SART active", and a safety message once a minute
/// (type 14): "MOB ACTIVE". In test mode (its test button), status 15 and "MOB TEST", as
/// IEC 61097-14 has it: a plotter shows it, but mustn't sound the alarm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Beacon {
    Sart,
    Mob,
    Epirb,
}

impl Beacon {
    /// The first three digits of its MMSI.
    pub fn prefix(self) -> u32 {
        match self {
            Beacon::Sart => 970,
            Beacon::Mob => 972,
            Beacon::Epirb => 974,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Beacon::Sart => "SART",
            Beacon::Mob => "MOB",
            Beacon::Epirb => "EPIRB",
        }
    }
}

/// Navigational status of an active rescue beacon (ITU-R M.1371 table 47).
const BEACON_STATUS: u8 = 14;
/// A beacon reports its position once a minute.
const BEACON_EVERY_S: f64 = 60.0;

/// What the ship says it's doing (class A only; class B sets don't send it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    UnderWay,
    AtAnchor,
    Moored,
}

impl Status {
    /// The navigational status code AIS sends.
    fn code(self) -> u8 {
        match self {
            Status::UnderWay => 0,
            Status::AtAnchor => 1,
            Status::Moored => 5,
        }
    }
}

/// A ship as a scenario or a command describes it. Everything but the position may be left
/// out: it gets a number, a name and a size that suit its class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShipPlan {
    pub mmsi: Option<u32>,
    pub name: Option<String>,
    pub class: Class,
    pub status: Status,
    /// AIS ship type: 30 fishing, 36 sailing, 37 pleasure, 52 tug, 60 passenger, 70 cargo,
    /// 80 tanker. Missing: cargo for class A, pleasure for class B.
    pub ship_type: Option<u8>,
    pub length_m: Option<u16>,
    pub beam_m: Option<u8>,
    pub lat: f64,
    pub lon: f64,
    pub heading_deg: f64,
    pub sog_knots: f64,
    /// Not a ship but an aid to navigation (AIS type 21) of this type (ITU-R M.1371 table 72:
    /// 20-23 cardinal N/E/S/W, 24/25 port/starboard, 28 isolated danger, 29 safe water, 30
    /// special); it doesn't move.
    pub aton: Option<u8>,
    /// An aid with nothing physical there (Chart No. 1 S 18).
    pub virtual_aid: bool,
    /// Not a ship but a rescue beacon; it drifts at `sog_knots`.
    pub beacon: Option<Beacon>,
    /// A beacon in test mode ("MOB TEST").
    pub beacon_test: bool,
}

impl Default for ShipPlan {
    fn default() -> Self {
        ShipPlan {
            mmsi: None,
            name: None,
            class: Class::A,
            status: Status::UnderWay,
            ship_type: None,
            length_m: None,
            beam_m: None,
            lat: 0.0,
            lon: 0.0,
            heading_deg: 0.0,
            sog_knots: 0.0,
            aton: None,
            virtual_aid: false,
            beacon: None,
            beacon_test: false,
        }
    }
}

/// A ship on the move. Serialized for the web page with its motion inline
/// (`{"mmsi":..,"name":..,"lat":..,"heading_deg":..}`).
#[derive(Debug, Clone, Serialize)]
pub struct Ship {
    pub mmsi: u32,
    pub name: String,
    pub class: Class,
    pub status: Status,
    pub ship_type: u8,
    pub length_m: u16,
    pub beam_m: u8,
    #[serde(flatten)]
    pub vessel: Vessel,
    /// An aid to navigation: its type (see [`ShipPlan::aton`]), and whether it's virtual.
    pub aton: Option<u8>,
    pub virtual_aid: bool,
    /// A rescue beacon, not a ship.
    pub beacon: Option<Beacon>,
    /// A beacon in test mode ("MOB TEST", status 15).
    pub beacon_test: bool,
    /// Its latest AIS sentences (at most [`KEEP_AIS_LINES`]) and how many seconds ago the
    /// last went out, for the page: a ship reports only every few seconds, so the latest
    /// second's sentences seldom show any.
    pub ais_lines: Vec<String>,
    pub ais_age_s: Option<f64>,
    /// Seconds until its next position report, and its next name and size.
    #[serde(skip)]
    position_in_s: f64,
    #[serde(skip)]
    details_in_s: f64,
    /// A beacon's next safety message.
    #[serde(skip)]
    safety_in_s: f64,
}

impl Ship {
    /// This ship as a Signal K server sends what its AIS receiver hears: its context, and
    /// (path, value) pairs in SI units. Name and number go at the empty path, as fields of
    /// the vessel itself; an aid to navigation is under `atons`, not `vessels`.
    pub fn signalk(&self) -> (String, Vec<(String, Value)>) {
        let v = &self.vessel;
        let mut out: Vec<(String, Value)> = vec![
            (String::new(), json!({"name": self.name})),
            (String::new(), json!({"mmsi": self.mmsi.to_string()})),
            (
                "navigation.position".into(),
                json!({"latitude": v.lat, "longitude": v.lon}),
            ),
        ];
        if self.beacon.is_some() {
            // Signal K keeps search and rescue beacons apart, under `sar`.
            let v = &self.vessel;
            out.extend([
                ("navigation.state".into(), json!("ais-sart")),
                (
                    "navigation.courseOverGroundTrue".into(),
                    json!(v.heading_deg.to_radians()),
                ),
                (
                    "navigation.speedOverGround".into(),
                    json!(v.sog_knots * units::MS_PER_KNOT),
                ),
            ]);
            return (format!("sar.urn:mrn:imo:mmsi:{}", self.mmsi), out);
        }
        if let Some(kind) = self.aton {
            out.push(("atonType".into(), json!({"id": kind})));
            out.push(("virtual".into(), json!(self.virtual_aid)));
            out.push(("offPosition".into(), json!(false)));
            return (format!("atons.urn:mrn:imo:mmsi:{}", self.mmsi), out);
        }
        let state = match self.status {
            Status::UnderWay => "motoring",
            Status::AtAnchor => "anchored",
            Status::Moored => "moored",
        };
        out.extend([
            (
                "navigation.courseOverGroundTrue".into(),
                json!(v.heading_deg.to_radians()),
            ),
            (
                "navigation.speedOverGround".into(),
                json!(v.sog_knots * units::MS_PER_KNOT),
            ),
            (
                "navigation.headingTrue".into(),
                json!(v.heading_deg.to_radians()),
            ),
            ("navigation.state".into(), json!(state)),
            ("design.aisShipType".into(), json!({"id": self.ship_type})),
            ("design.length".into(), json!({"overall": self.length_m})),
            ("design.beam".into(), json!(self.beam_m)),
            (
                "sensors.ais.class".into(),
                json!(if self.class == Class::B { "B" } else { "A" }),
            ),
        ]);
        if self.class == Class::B {
            out.retain(|(p, _)| p != "navigation.state");
        }
        (format!("vessels.urn:mrn:imo:mmsi:{}", self.mmsi), out)
    }
    pub fn new(plan: &ShipPlan, mmsi: u32) -> Ship {
        let b = plan.class == Class::B;
        let mut ship = Ship {
            mmsi,
            name: String::new(),
            class: plan.class,
            status: plan.status,
            ship_type: plan.ship_type.unwrap_or(if b { 37 } else { 70 }),
            length_m: plan.length_m.unwrap_or(if b { 12 } else { 120 }),
            beam_m: plan.beam_m.unwrap_or(if b { 4 } else { 20 }),
            vessel: Vessel::steady(0.0, 0.0, 0.0, 0.0),
            aton: plan.aton,
            virtual_aid: plan.virtual_aid,
            beacon: plan.beacon,
            beacon_test: plan.beacon_test,
            ais_lines: Vec::new(),
            ais_age_s: None,
            position_in_s: 0.0,
            details_in_s: 0.0,
            safety_in_s: 0.0,
        };
        ship.vessel.place(plan.lat, plan.lon);
        // An aid stays where it's put.
        let speed = if plan.aton.is_some() {
            0.0
        } else {
            plan.sog_knots
        };
        ship.vessel.steer(Some(plan.heading_deg), Some(speed));
        ship.vessel.heading_deg = ship.vessel.target_heading_deg;
        ship.rename(plan.name.as_deref().unwrap_or(""));
        ship
    }

    /// AIS names are at most 20 characters of upper case letters, digits and some
    /// punctuation; anything else would come back as something else, so it's changed here
    /// and the page shows what the plotter will.
    pub fn rename(&mut self, name: &str) {
        let clean: String = name
            .to_uppercase()
            .chars()
            .map(|c| if (' '..='_').contains(&c) { c } else { ' ' })
            .take(20)
            .collect();
        let clean = clean.trim();
        self.name = if clean.is_empty() {
            let what = match (self.aton, self.beacon) {
                (Some(_), _) => "AID",
                (_, Some(b)) => b.name(),
                _ => "SHIP",
            };
            format!("{what} {}", self.mmsi % 1000)
        } else {
            clean.to_string()
        };
        self.details_in_s = 0.0;
    }

    /// Report again at once, name and all (after a change). The burst goes out once a
    /// second, so a slider dragged across doesn't flood the plotter.
    pub fn changed(&mut self) {
        self.position_in_s = 0.0;
        self.details_in_s = 0.0;
        self.safety_in_s = 0.0;
    }

    pub fn plan(&self) -> ShipPlan {
        ShipPlan {
            mmsi: Some(self.mmsi),
            name: Some(self.name.clone()),
            class: self.class,
            status: self.status,
            ship_type: Some(self.ship_type),
            length_m: Some(self.length_m),
            beam_m: Some(self.beam_m),
            lat: self.vessel.lat,
            lon: self.vessel.lon,
            heading_deg: self.vessel.target_heading_deg,
            sog_knots: self.vessel.sog_knots,
            aton: self.aton,
            virtual_aid: self.virtual_aid,
            beacon: self.beacon,
            beacon_test: self.beacon_test,
        }
    }

    /// Seconds between position reports (ITU-R M.1371-5 table 1, without the faster rates
    /// for turning ships).
    fn report_every_s(&self) -> f64 {
        if self.beacon.is_some() {
            return BEACON_EVERY_S;
        }
        let sog = self.vessel.sog_knots;
        match self.class {
            Class::A if self.status != Status::UnderWay && sog <= 3.0 => 180.0,
            Class::A if sog > 23.0 => 2.0,
            Class::A if sog > 14.0 => 6.0,
            Class::A => 10.0,
            Class::B if sog > 2.0 => 30.0,
            Class::B => 180.0,
        }
    }

    /// The AIS messages due after `dt_s` more seconds: its position, and its name and size
    /// when they're due. `second` is the UTC second, sent as the report's time stamp.
    pub fn due(&mut self, dt_s: f64, second: u8) -> Vec<ais::Message> {
        let mut out = Vec::new();
        self.position_in_s -= dt_s;
        self.details_in_s -= dt_s;
        // An aid sends one report with everything in it (type 21): every 3 minutes at sea,
        // every minute here, as names are, so a plotter that joins late shows it soon.
        if let Some(kind) = self.aton {
            if self.position_in_s <= 0.0 {
                self.position_in_s = DETAILS_EVERY_S;
                out.push(self.aton_report(kind, second));
            }
            return out;
        }
        if self.position_in_s <= 0.0 {
            self.position_in_s = self.report_every_s();
            out.push(self.position_report(second));
        }
        // A beacon's safety message, once a minute (IEC 61097-14 has it every 4 minutes; a
        // minute here, so a plotter that joins late soon shows it).
        if let Some(b) = self.beacon {
            self.safety_in_s -= dt_s;
            if self.safety_in_s <= 0.0 {
                self.safety_in_s = BEACON_EVERY_S;
                let mode = if self.beacon_test { "TEST" } else { "ACTIVE" };
                out.push(ais::Message {
                    repeat: 0,
                    mmsi: self.mmsi,
                    body: ais::Body::SafetyText(format!("{} {mode}", b.name())),
                });
            }
        }
        // A beacon has no name or size to send.
        if self.beacon.is_none() && self.details_in_s <= 0.0 {
            self.details_in_s = DETAILS_EVERY_S;
            out.extend(self.details());
        }
        out
    }

    fn position_report(&self, second: u8) -> ais::Message {
        let v = &self.vessel;
        let a = self.class == Class::A;
        let report = ais::Position {
            position: Some(nmea0183::LatLon {
                lat: v.lat,
                lon: v.lon,
            }),
            sog_knots: Some(v.sog_knots),
            cog_deg: Some(v.heading_deg),
            // `% 360` turns a 359.6 rounded up to 360 into 0.
            heading_deg: Some((v.heading_deg.round() as u16) % 360),
            // In test mode, status 15 ("not defined"), as a real one sends.
            status: if self.beacon.is_some() {
                (!self.beacon_test).then_some(BEACON_STATUS)
            } else {
                a.then_some(self.status.code())
            },
            rate_of_turn: a.then(|| rate_of_turn(v.rate_of_turn_dps)),
            accurate: true,
            second: Some(second),
        };
        ais::Message {
            repeat: 0,
            mmsi: self.mmsi,
            body: if a {
                ais::Body::ClassA {
                    kind: ais::ClassAKind::Scheduled,
                    report,
                }
            } else {
                ais::Body::ClassB(report)
            },
        }
    }

    fn aton_report(&self, kind: u8, second: u8) -> ais::Message {
        ais::Message {
            repeat: 0,
            mmsi: self.mmsi,
            body: ais::Body::Aton {
                report: ais::Position {
                    position: Some(nmea0183::LatLon {
                        lat: self.vessel.lat,
                        lon: self.vessel.lon,
                    }),
                    accurate: true,
                    second: Some(second),
                    ..ais::Position::default()
                },
                details: ais::Details {
                    name: Some(self.name.clone()),
                    ..ais::Details::default()
                },
                aton: ais::Aton {
                    kind,
                    virtual_aid: self.virtual_aid,
                    off_position: false,
                },
            },
        }
    }

    /// Name, type and size: one type 5 for class A, the two halves of a type 24 for class B.
    fn details(&self) -> Vec<ais::Message> {
        let to_bow = (f64::from(self.length_m) * 0.6).round() as u16;
        let half_beam = self.beam_m / 2;
        let details = ais::Details {
            name: Some(self.name.clone()),
            ship_type: Some(self.ship_type),
            size: Some(ais::Size {
                to_bow,
                to_stern: self.length_m.saturating_sub(to_bow),
                to_port: half_beam,
                to_starboard: self.beam_m - half_beam,
            }),
            ..ais::Details::default()
        };
        let message = |body| ais::Message {
            repeat: 0,
            mmsi: self.mmsi,
            body,
        };
        match self.class {
            Class::A => vec![message(ais::Body::StaticVoyage(details))],
            Class::B => vec![
                message(ais::Body::ClassBStatic {
                    part: ais::Part::A,
                    details: ais::Details {
                        name: details.name.clone(),
                        ..ais::Details::default()
                    },
                }),
                message(ais::Body::ClassBStatic {
                    part: ais::Part::B,
                    details: ais::Details {
                        name: None,
                        ..details
                    },
                }),
            ],
        }
    }
}

/// AIS's rate-of-turn field: 4.733 √(degrees a minute), signed, at most ±126.
fn rate_of_turn(dps: f64) -> i8 {
    let raw = (4.733 * (dps.abs() * 60.0).sqrt()).round().min(126.0);
    // Already limited to 0..=126: can't overflow.
    (raw as i8) * if dps < 0.0 { -1 } else { 1 }
}

/// Where a boat going steadily at `heading_deg`/`sog_knots` from `lat`/`lon` is after
/// `seconds` (flat earth: fine for the few miles a scenario spans).
pub fn ahead(lat: f64, lon: f64, heading_deg: f64, sog_knots: f64, seconds: f64) -> (f64, f64) {
    let nm = sog_knots * seconds / 3600.0;
    let h = heading_deg.to_radians();
    (
        lat + nm * h.cos() / 60.0,
        lon + nm * h.sin() / (60.0 * lat.to_radians().cos()),
    )
}

/// The heading and speed that take a ship from `from` to `to` in `seconds`, flat earth. The
/// speed is capped at the simulator's top speed, so a ship too far away arrives late.
pub fn course_to(from: (f64, f64), to: (f64, f64), seconds: f64) -> (f64, f64) {
    let north = (to.0 - from.0) * 60.0;
    let east = (to.1 - from.1) * 60.0 * ((from.0 + to.0) / 2.0).to_radians().cos();
    let heading = east.atan2(north).to_degrees().rem_euclid(360.0);
    let knots = north.hypot(east) / (seconds.max(1.0) / 3600.0);
    (heading, knots.min(MAX_SPEED_KNOTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(class: Class) -> ShipPlan {
        ShipPlan {
            class,
            lat: 47.68,
            lon: -122.42,
            heading_deg: 90.0,
            sog_knots: 8.0,
            ..ShipPlan::default()
        }
    }

    /// What a plotter makes of the sentences: decoded with the core's own assembler.
    fn heard(messages: &[ais::Message]) -> Vec<ais::Message> {
        let mut assembler = ais::Assembler::default();
        messages
            .iter()
            .flat_map(|m| ais::sentences(m, false, Some('A'), 1))
            .filter_map(|line| match nmea0183::parse(&line).map(|s| s.message) {
                Ok(nmea0183::Message::Vdm(v)) => assembler.add(&v, false).unwrap(),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_new_ship_reports_at_once_with_its_name() {
        let mut s = Ship::new(&plan(Class::A), FIRST_MMSI);
        let got = heard(&s.due(0.1, 7));
        assert_eq!(got.len(), 2);
        let p = got[0].position().cloned().unwrap();
        assert_eq!((got[0].kind(), got[0].mmsi), (1, FIRST_MMSI));
        assert_eq!(
            (p.heading_deg, p.status, p.second),
            (Some(90), Some(0), Some(7))
        );
        assert!((p.sog_knots.unwrap() - 8.0).abs() < 0.11);
        let d = got[1].details().cloned().unwrap();
        assert_eq!(d.name.as_deref(), Some("SHIP 1"));
        assert_eq!(d.ship_type, Some(70));
        let size = d.size.unwrap();
        assert_eq!(size.to_bow + size.to_stern, 120);
        // Nothing more until the next report is due.
        assert!(s.due(9.0, 16).is_empty());
        assert_eq!(s.due(1.0, 17).len(), 1);
    }

    #[test]
    fn class_b_sends_type_18_and_both_halves_of_24() {
        let mut s = Ship::new(&plan(Class::B), FIRST_MMSI + 1);
        s.rename("Sea sprite!");
        let kinds: Vec<(u8, Option<ais::Part>)> = heard(&s.due(0.1, 0))
            .iter()
            .map(|m| match m.body {
                ais::Body::ClassBStatic { part, .. } => (m.kind(), Some(part)),
                _ => (m.kind(), None),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                (18, None),
                (24, Some(ais::Part::A)),
                (24, Some(ais::Part::B))
            ]
        );
        assert_eq!(s.name, "SEA SPRITE!");
    }

    #[test]
    fn an_aid_sends_one_report_and_stays_put() {
        let mut s = Ship::new(
            &ShipPlan {
                aton: Some(28),
                virtual_aid: true,
                ..plan(Class::A)
            },
            FIRST_MMSI,
        );
        assert_eq!((s.name.as_str(), s.vessel.sog_knots), ("AID 1", 0.0));
        let got = heard(&s.due(0.1, 5));
        assert_eq!(got.len(), 1);
        let ais::Body::Aton {
            details: d, aton, ..
        } = &got[0].body
        else {
            panic!("not an aid: {:?}", got[0])
        };
        assert_eq!(d.name.as_deref(), Some("AID 1"));
        assert_eq!(
            *aton,
            ais::Aton {
                kind: 28,
                virtual_aid: true,
                off_position: false
            }
        );
        assert!(s.due(59.0, 4).is_empty());
        assert_eq!(s.due(1.0, 5).len(), 1);
    }

    #[test]
    fn report_rates_follow_the_class_and_speed() {
        let mut s = Ship::new(&plan(Class::A), FIRST_MMSI);
        assert_eq!(s.report_every_s(), 10.0);
        s.vessel.sog_knots = 20.0;
        assert_eq!(s.report_every_s(), 6.0);
        s.vessel.sog_knots = 0.0;
        s.status = Status::AtAnchor;
        assert_eq!(s.report_every_s(), 180.0);
        s.class = Class::B;
        assert_eq!(s.report_every_s(), 180.0);
    }

    #[test]
    fn names_are_kept_to_what_ais_can_send() {
        let mut s = Ship::new(&plan(Class::A), FIRST_MMSI + 41);
        s.rename("  ");
        assert_eq!(s.name, "SHIP 42");
        s.rename("Ålesund express with a very long name");
        assert_eq!(s.name, "LESUND EXPRESS WITH");
    }

    #[test]
    fn a_ship_can_be_aimed_at_a_point() {
        let from = (47.68, -122.42);
        let to = ahead(from.0, from.1, 45.0, 6.0, 600.0);
        let (heading, knots) = course_to(from, to, 600.0);
        assert!((heading - 45.0).abs() < 0.1, "{heading}");
        assert!((knots - 6.0).abs() < 0.01, "{knots}");
        // Too far to make it in time: as fast as a ship goes.
        assert_eq!(course_to(from, (48.68, -122.42), 60.0).1, MAX_SPEED_KNOTS);
    }

    #[test]
    fn turning_shows_in_the_rate_of_turn() {
        assert_eq!(rate_of_turn(0.0), 0);
        // 1°/s is 60°/min: 4.733 × √60 ≈ 36.7.
        assert_eq!(rate_of_turn(1.0), 37);
        assert_eq!(rate_of_turn(-1.0), -37);
        assert_eq!(rate_of_turn(99.0), 126);
    }
}
