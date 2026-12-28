//! The simulator's state and the commands that change it.
//!
//! Same shape as `chartcore`'s API (hard rule 4, ADR-0005): clients see a *state
//! stream* and send *commands*. The web UI uses it over a WebSocket; scripts and tests
//! send the same commands to `POST /command` (FR-SIM-007).

use serde::{Deserialize, Serialize};

use nmea0183::{Date, UtcTime};

use crate::instruments::{self, Boat, Instruments, InstrumentsView, Protocol};
use crate::outputs::StatsSnapshot;
use crate::replay::ReplaySnapshot;
use crate::sentences;
use crate::ships::{self, FIRST_MMSI, MAX_SHIPS, Ship, ShipPlan, Status};
use crate::signalk::{self, Batch};
use crate::vessel::Vessel;

#[derive(Debug, Clone)]
pub struct Sim {
    pub vessel: Vessel,
    /// Magnetic variation at the boat, east positive (sent in RMC and HDG).
    pub variation_deg: f64,
    /// Other ships, sent as AIS (FR-SIM-006).
    pub ships: Vec<Ship>,
    /// The latest second's sentences, for the raw data panel.
    pub last_sentences: Vec<String>,
    /// AIS sequence numbers for messages in more than one sentence, 0-9 in turn.
    ais_sequence: u8,
    /// Wind, depth, engine, tanks and the rest, for Signal K (FR-SIM-004).
    pub instruments: Instruments,
    /// NMEA 2000's fast-packet counters (FR-SIM-003).
    n2k: crate::n2k_out::Output,
}

impl Default for Sim {
    fn default() -> Self {
        Sim {
            vessel: Vessel::default(),
            // About right for Seattle (2026).
            variation_deg: 15.0,
            ships: Vec::new(),
            last_sentences: Vec::new(),
            ais_sequence: 0,
            instruments: Instruments::default(),
            n2k: crate::n2k_out::Output::default(),
        }
    }
}

/// The boat in a scenario.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoatPlan {
    pub lat: f64,
    pub lon: f64,
    pub heading_deg: f64,
    pub sog_knots: f64,
}

/// Everything needed to set up a scene again: the boat, the variation and the ships. Saved
/// from the web page (`GET /scenario`) and loaded with `--scenario file` or the
/// `load_scenario` command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    pub boat: BoatPlan,
    #[serde(default)]
    pub variation_deg: Option<f64>,
    #[serde(default)]
    pub ships: Vec<ShipPlan>,
}

/// A command from a client, as JSON: `{"cmd": "place", "lat": 37.8, "lon": -122.4}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// Put the boat here (a click or drag on the map).
    Place {
        lat: f64,
        lon: f64,
    },
    /// Steer to a heading (the boat turns there naturally) and/or change speed; a
    /// missing field stays as it is.
    Steer {
        heading_deg: Option<f64>,
        sog_knots: Option<f64>,
    },
    SetVariation {
        variation_deg: f64,
    },
    /// Add a ship: `{"cmd":"add_ship","lat":47.7,"lon":-122.4,"name":"Ferry",
    /// "heading_deg":90,"sog_knots":12}`; the rest as in [`ShipPlan`].
    AddShip(ShipPlan),
    /// Change a ship; a missing field stays as it is. A heading is steered to, as the boat
    /// is.
    SetShip {
        mmsi: u32,
        name: Option<String>,
        heading_deg: Option<f64>,
        sog_knots: Option<f64>,
        status: Option<Status>,
        class: Option<ships::Class>,
        ship_type: Option<u8>,
        /// An aid's type and whether it's virtual (an aid stays an aid, a ship a ship).
        aton: Option<u8>,
        virtual_aid: Option<bool>,
        /// A beacon's test mode ("MOB TEST": shown, not alarmed).
        beacon_test: Option<bool>,
    },
    PlaceShip {
        mmsi: u32,
        lat: f64,
        lon: f64,
    },
    /// Point a ship at where our boat will be in `minutes`, at the speed that gets it there
    /// then: a collision course, for close-pass alarms.
    AimShip {
        mmsi: u32,
        minutes: f64,
    },
    RemoveShip {
        mmsi: u32,
    },
    /// Replace the boat and all the ships.
    LoadScenario(Scenario),
}

impl Sim {
    /// Carry out `command`; Err, in words, when it changes nothing (no such ship, a value out
    /// of range), so a test script finds its mistake where it made it.
    pub fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Place { lat, lon } => self.vessel.place(lat, lon),
            Command::Steer {
                heading_deg,
                sog_knots,
            } => self.vessel.steer(heading_deg, sog_knots),
            Command::SetVariation { variation_deg } => {
                if !(-180.0..=180.0).contains(&variation_deg) {
                    return Err(format!("variation {variation_deg} is outside -180 to 180"));
                }
                self.variation_deg = variation_deg;
            }
            Command::AddShip(plan) => self.add_ship(&plan)?,
            Command::SetShip {
                mmsi,
                name,
                heading_deg,
                sog_knots,
                status,
                class,
                ship_type,
                aton,
                virtual_aid,
                beacon_test,
            } => {
                let s = self.ship(mmsi)?;
                {
                    // An aid can't be given a speed.
                    let speed = if s.aton.is_some() { None } else { sog_knots };
                    s.vessel.steer(heading_deg, speed);
                    if let Some(n) = name {
                        s.rename(&n);
                    }
                    s.status = status.unwrap_or(s.status);
                    s.class = class.unwrap_or(s.class);
                    s.ship_type = ship_type.unwrap_or(s.ship_type);
                    if s.aton.is_some() {
                        s.aton = aton.or(s.aton);
                        s.virtual_aid = virtual_aid.unwrap_or(s.virtual_aid);
                    }
                    if s.beacon.is_some() {
                        s.beacon_test = beacon_test.unwrap_or(s.beacon_test);
                    }
                    s.changed();
                }
            }
            Command::PlaceShip { mmsi, lat, lon } => {
                let s = self.ship(mmsi)?;
                s.vessel.place(lat, lon);
                s.changed();
            }
            Command::AimShip { mmsi, minutes } => {
                let seconds = (minutes * 60.0).clamp(30.0, 6.0 * 3600.0);
                let v = self.vessel;
                let meet = ships::ahead(v.lat, v.lon, v.heading_deg, v.sog_knots, seconds);
                let s = self.ship(mmsi)?;
                {
                    let (heading, knots) =
                        ships::course_to((s.vessel.lat, s.vessel.lon), meet, seconds);
                    // At once rather than turning there, so it meets the boat on time.
                    s.vessel.steer(Some(heading), Some(knots));
                    s.vessel.heading_deg = s.vessel.target_heading_deg;
                    s.vessel.rate_of_turn_dps = 0.0;
                    s.status = Status::UnderWay;
                    s.changed();
                }
            }
            Command::RemoveShip { mmsi } => {
                self.ship(mmsi)?;
                self.ships.retain(|s| s.mmsi != mmsi);
            }
            Command::LoadScenario(scenario) => self.load(&scenario),
        }
        Ok(())
    }

    fn ship(&mut self, mmsi: u32) -> Result<&mut Ship, String> {
        self.ships
            .iter_mut()
            .find(|s| s.mmsi == mmsi)
            .ok_or_else(|| format!("no ship {mmsi}"))
    }

    fn add_ship(&mut self, plan: &ShipPlan) -> Result<(), String> {
        if self.ships.len() >= MAX_SHIPS {
            return Err(format!(
                "{MAX_SHIPS} ships already, as many as there can be"
            ));
        }
        // Its own number if it brought one nobody else has (AIS numbers are 9 digits), or
        // the next free one.
        let taken = |m: u32| self.ships.iter().any(|s| s.mmsi == m);
        let mmsi = match (plan.mmsi, plan.beacon) {
            // A beacon's number says what it is (970/972/974...).
            (Some(m), Some(b)) if m / 1_000_000 == b.prefix() && !taken(m) => m,
            (_, Some(b)) => {
                let first = b.prefix() * 1_000_000 + 10_001;
                (first..).find(|&m| !taken(m)).unwrap_or(first)
            }
            (Some(m), None) if (1..1_000_000_000).contains(&m) && !taken(m) => m,
            _ => (FIRST_MMSI..).find(|&m| !taken(m)).unwrap_or(FIRST_MMSI),
        };
        self.ships.push(Ship::new(plan, mmsi));
        Ok(())
    }

    fn load(&mut self, scenario: &Scenario) {
        let b = &scenario.boat;
        self.vessel = Vessel::steady(0.0, 0.0, 0.0, 0.0);
        self.vessel.place(b.lat, b.lon);
        self.vessel.steer(Some(b.heading_deg), Some(b.sog_knots));
        self.vessel.heading_deg = self.vessel.target_heading_deg;
        // What a scenario file asks for that can't be is left out, said on the console.
        if let Some(v) = scenario.variation_deg
            && let Err(e) = self.apply(Command::SetVariation { variation_deg: v })
        {
            eprintln!("scenario: {e}");
        }
        self.ships.clear();
        for plan in &scenario.ships {
            if let Err(e) = self.add_ship(plan) {
                eprintln!("scenario: {e}");
            }
        }
    }

    pub fn scenario(&self) -> Scenario {
        Scenario {
            boat: BoatPlan {
                lat: self.vessel.lat,
                lon: self.vessel.lon,
                heading_deg: self.vessel.target_heading_deg,
                sog_knots: self.vessel.sog_knots,
            },
            variation_deg: Some(self.variation_deg),
            ships: self.ships.iter().map(Ship::plan).collect(),
        }
    }

    /// An Instruments-tab command; a preset may change the boat's speed too.
    pub fn apply_instruments(&mut self, command: instruments::Command) {
        if let Some(knots) = self.instruments.apply(command) {
            self.vessel.steer(None, Some(knots));
        }
    }

    fn boat(&self) -> Boat {
        Boat {
            vessel: self.vessel,
            variation_deg: self.variation_deg,
        }
    }

    /// One second's output, worked out once and sent both ways, each with the groups switched
    /// on for it: the NMEA 0183 sentences (GPS, instruments, AIS; also
    /// kept for the page), and the Signal K data (our boat with its alarms, and the ships).
    pub fn second(
        &mut self,
        date: Date,
        time: UtcTime,
        since_last_s: f64,
        timestamp: String,
    ) -> (Vec<String>, Vec<String>, Batch) {
        let boat = self.boat();
        let readings = self.instruments.values(&boat);
        let notices = self.instruments.notices();
        let measured = self.instruments.measured(&readings);
        // The switches first, as plain values: `self` is changed below.
        let on = |p, g| self.instruments.sends(p, g);
        let (nav_0183, ships_0183) = (
            on(Protocol::Nmea0183, "navigation"),
            on(Protocol::Nmea0183, "ships"),
        );
        let (alarms_k, ships_k) = (
            on(Protocol::Signalk, "alarms"),
            on(Protocol::Signalk, "ships"),
        );
        let ships_2000 = on(Protocol::Nmea2000, "ships");

        let mut lines = Vec::new();
        if nav_0183 {
            lines = sentences::all(&self.vessel, date, time, self.variation_deg);
        }
        lines.extend(sentences::instruments(
            &measured,
            &notices,
            &self.instruments,
            time,
            self.variation_deg,
        ));
        // The ships' AIS in the same stream, as a boat's multiplexer sends what its AIS
        // receiver hears. Worked out every second either way: each ship keeps its own timing.
        let (ais, ais_messages) = self.ais_sentences(since_last_s, time.second);
        if ships_0183 {
            lines.extend(ais);
        }
        // NMEA 2000 (FR-SIM-003): the same readings and ships, as a gateway sends them.
        let time_ms = ((u32::from(time.hour) * 60 + u32::from(time.minute)) * 60
            + u32::from(time.second))
            * 1000;
        let ais_2000: &[ais::Message] = if ships_2000 { &ais_messages } else { &[] };
        let instruments = &self.instruments;
        let n2k = self.n2k.lines(
            &measured,
            |g| instruments.sends(Protocol::Nmea2000, g),
            ais_2000,
            days_since_1970(date),
            time_ms,
        );

        let mut own = vec![(String::new(), serde_json::json!({"name": "Seabird"}))];
        let (derived, values) = self
            .instruments
            .signalk_values(&readings)
            .into_iter()
            .partition(|(p, _)| self.instruments.derived(p));
        own.extend::<Vec<_>>(values);
        if alarms_k {
            own.extend(notices);
        }
        let mut contexts = vec![
            (signalk::self_context(), signalk::INSTRUMENTS, own),
            (signalk::self_context(), signalk::DERIVED, derived),
        ];
        if ships_k {
            contexts.extend(self.ships.iter().map(|s| {
                let (context, values) = s.signalk();
                (context, signalk::AIS, values)
            }));
        }
        self.last_sentences.clone_from(&lines);
        (
            lines,
            n2k,
            Batch {
                timestamp,
                contexts,
            },
        )
    }

    /// Move everything along `dt_s` seconds.
    pub fn step(&mut self, dt_s: f64) {
        let boat = self.boat();
        self.instruments.step(dt_s, &boat);
        self.vessel.step(dt_s);
        for s in &mut self.ships {
            s.vessel.step(dt_s);
        }
    }

    /// The ships' AIS due in the last `dt_s` seconds: as NMEA 0183 sentences, on channels A and B
    /// in turn as a receiver hears them, and the messages themselves. `second` is the UTC second.
    pub fn ais_sentences(&mut self, dt_s: f64, second: u8) -> (Vec<String>, Vec<ais::Message>) {
        let mut out = Vec::new();
        let mut messages = Vec::new();
        for s in &mut self.ships {
            let mut lines = Vec::new();
            let due = s.due(dt_s, second);
            messages.extend(due.iter().cloned());
            for m in due {
                self.ais_sequence = (self.ais_sequence + 1) % 10;
                let channel = if self.ais_sequence.is_multiple_of(2) {
                    'A'
                } else {
                    'B'
                };
                lines.extend(ais::sentences(&m, false, Some(channel), self.ais_sequence));
            }
            // Kept for the page: the latest few, and how long ago.
            if lines.is_empty() {
                s.ais_age_s = s.ais_age_s.map(|a| a + dt_s);
            } else {
                s.ais_lines.extend(lines.iter().cloned());
                let extra = s.ais_lines.len().saturating_sub(ships::KEEP_AIS_LINES);
                s.ais_lines.drain(..extra);
                s.ais_age_s = Some(0.0);
                out.extend(lines);
            }
        }
        (out, messages)
    }

    pub fn view(&self, stats: StatsSnapshot, replays: Vec<ReplaySnapshot>) -> View<'_> {
        View {
            vessel: self.vessel,
            variation_deg: self.variation_deg,
            ships: &self.ships,
            stats,
            replays,
            sentences: &self.last_sentences,
            instruments: self.instruments.view(),
            signalk_ships: if self.instruments.sends(Protocol::Signalk, "ships") {
                self.ships.iter().map(Ship::signalk).collect()
            } else {
                Vec::new()
            },
        }
    }
}

/// What clients are sent a few times a second.
///
/// Borrows from `Sim`, and is turned into JSON at once, while the lock on it is held.
#[derive(Debug, Serialize)]
pub struct View<'a> {
    pub vessel: Vessel,
    pub variation_deg: f64,
    pub ships: &'a [Ship],
    pub stats: StatsSnapshot,
    /// Recordings being played on their own ports (FR-SIM-009).
    pub replays: Vec<ReplaySnapshot>,
    pub sentences: &'a [String],
    /// The Instruments tab's sliders and alarms.
    pub instruments: InstrumentsView,
    /// What the Signal K server says about each ship, aid and beacon: (context, values).
    pub signalk_ships: Vec<(String, Vec<(String, serde_json::Value)>)>,
}

/// A date as days since 1970-01-01 (NMEA 2000's dates), by the civil-calendar formula.
fn days_since_1970(d: nmea0183::Date) -> u32 {
    let days =
        units::calendar::days_from_civil(i64::from(d.year), u32::from(d.month), u32::from(d.day));
    u32::try_from(days).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_since_1970_for_nmea_2000() {
        let day = |year, month, day| days_since_1970(Date { year, month, day });
        assert_eq!(day(1970, 1, 1), 0);
        assert_eq!(day(2000, 2, 29), 11_016);
        assert_eq!(day(2026, 11, 20), 20_777);
    }

    fn command(json: &str) -> Command {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn commands_from_json() {
        assert_eq!(
            command(r#"{"cmd":"place","lat":1.5,"lon":-2}"#),
            Command::Place {
                lat: 1.5,
                lon: -2.0
            }
        );
        assert_eq!(
            command(r#"{"cmd":"steer","sog_knots":7}"#),
            Command::Steer {
                heading_deg: None,
                sog_knots: Some(7.0)
            }
        );
        assert!(serde_json::from_str::<Command>(r#"{"cmd":"sink"}"#).is_err());
    }

    #[test]
    fn apply_changes_the_boat() {
        let mut sim = Sim::default();
        sim.apply(command(r#"{"cmd":"place","lat":50,"lon":-1}"#))
            .unwrap();
        sim.apply(command(r#"{"cmd":"steer","heading_deg":45,"sog_knots":7}"#))
            .unwrap();
        sim.apply(command(r#"{"cmd":"set_variation","variation_deg":-2.5}"#))
            .unwrap();
        // Steering sets where to turn to; the boat gets there as the simulation runs.
        assert_eq!(
            (
                sim.vessel.lat,
                sim.vessel.lon,
                sim.vessel.target_heading_deg
            ),
            (50.0, -1.0, 45.0)
        );
        assert_eq!(sim.vessel.heading_deg, 270.0);
        assert_eq!((sim.vessel.sog_knots, sim.variation_deg), (7.0, -2.5));
    }

    #[test]
    fn ships_are_added_changed_and_removed() {
        let mut sim = Sim::default();
        sim.apply(command(
            r#"{"cmd":"add_ship","lat":47.7,"lon":-122.4,"name":"Ferry","heading_deg":90,"sog_knots":12}"#,
        )).unwrap();
        sim.apply(command(
            r#"{"cmd":"add_ship","lat":47.71,"lon":-122.41,"class":"B","status":"at_anchor"}"#,
        ))
        .unwrap();
        let mmsis: Vec<u32> = sim.ships.iter().map(|s| s.mmsi).collect();
        assert_eq!(mmsis, [FIRST_MMSI, FIRST_MMSI + 1]);
        assert_eq!(sim.ships[0].name, "FERRY");
        assert_eq!(sim.ships[1].status, Status::AtAnchor);

        sim.apply(command(&format!(
            r#"{{"cmd":"set_ship","mmsi":{FIRST_MMSI},"name":"Big ferry","sog_knots":15,"heading_deg":180}}"#
        ))).unwrap();
        let s = &sim.ships[0];
        assert_eq!((s.name.as_str(), s.vessel.sog_knots), ("BIG FERRY", 15.0));
        // Steered there, not spun round at once.
        assert_eq!(
            (s.vessel.heading_deg, s.vessel.target_heading_deg),
            (90.0, 180.0)
        );

        sim.apply(command(&format!(
            r#"{{"cmd":"remove_ship","mmsi":{FIRST_MMSI}}}"#
        )))
        .unwrap();
        assert_eq!(sim.ships.len(), 1);
        // A ship that isn't there, or a value out of range: said, not taken as done.
        for refused in [
            format!(r#"{{"cmd":"set_ship","mmsi":{FIRST_MMSI},"sog_knots":3}}"#),
            format!(r#"{{"cmd":"remove_ship","mmsi":{FIRST_MMSI}}}"#),
            r#"{"cmd":"set_variation","variation_deg":400}"#.to_string(),
        ] {
            assert!(sim.apply(command(&refused)).is_err(), "{refused}");
        }
        // The free number is used again.
        sim.apply(command(r#"{"cmd":"add_ship","lat":47.7,"lon":-122.4}"#))
            .unwrap();
        assert_eq!(sim.ships[1].mmsi, FIRST_MMSI);
    }

    #[test]
    fn ships_move_and_send_ais() {
        let mut sim = Sim::default();
        sim.apply(command(
            r#"{"cmd":"add_ship","lat":47.7,"lon":-122.4,"heading_deg":0,"sog_knots":6}"#,
        ))
        .unwrap();
        let lines = sim.ais_sentences(1.0, 0).0;
        // A position report, then the type 5 in two sentences.
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.starts_with("!AIVDM,")));
        sim.step(600.0);
        // Ten minutes north at 6 knots is a mile: a minute of latitude.
        assert!((sim.ships[0].vessel.lat - (47.7 + 1.0 / 60.0)).abs() < 1e-6);
    }

    #[test]
    fn a_ship_aimed_at_the_boat_meets_it() {
        let mut sim = Sim::default();
        sim.apply(command(r#"{"cmd":"place","lat":47.68,"lon":-122.42}"#))
            .unwrap();
        sim.apply(command(
            r#"{"cmd":"add_ship","lat":47.70,"lon":-122.40,"sog_knots":5}"#,
        ))
        .unwrap();
        sim.apply(command(&format!(
            r#"{{"cmd":"aim_ship","mmsi":{FIRST_MMSI},"minutes":10}}"#
        )))
        .unwrap();
        sim.step(600.0);
        let (boat, ship) = (sim.vessel, sim.ships[0].vessel);
        let apart_nm = ((boat.lat - ship.lat) * 60.0)
            .hypot((boat.lon - ship.lon) * 60.0 * boat.lat.to_radians().cos());
        assert!(apart_nm < 0.01, "{apart_nm} nm apart");
    }

    #[test]
    fn beacons_get_their_numbers_status_14_and_safety_messages() {
        let mut sim = Sim::default();
        sim.apply(command(
            r#"{"cmd":"add_ship","lat":47.7,"lon":-122.4,"beacon":"mob","sog_knots":0.5}"#,
        ))
        .unwrap();
        sim.apply(command(
            r#"{"cmd":"add_ship","lat":47.7,"lon":-122.41,"beacon":"sart"}"#,
        ))
        .unwrap();
        let mmsis: Vec<u32> = sim.ships.iter().map(|s| s.mmsi).collect();
        assert_eq!(mmsis, [972_010_001, 970_010_001]);
        assert_eq!(sim.ships[0].name, "MOB 1");
        let read = |lines: &[String]| -> Vec<ais::Message> {
            lines
                .iter()
                .map(|l| {
                    let nmea0183::Message::Vdm(v) = nmea0183::parse(l).unwrap().message else {
                        panic!("not VDM: {l}")
                    };
                    ais::Assembler::default().add(&v, false).unwrap().unwrap()
                })
                .collect()
        };
        // A position report and a safety message each, no name and size.
        let messages = read(&sim.ais_sentences(1.0, 0).0);
        let kinds: Vec<u8> = messages.iter().map(|m| m.kind()).collect();
        assert_eq!(kinds, [1, 14, 1, 14]);
        assert_eq!(messages[0].position().unwrap().status, Some(14));
        assert_eq!(messages[1].body, ais::Body::SafetyText("MOB ACTIVE".into()));
        let (context, _) = sim.ships[0].signalk();
        assert_eq!(context, "sar.urn:mrn:imo:mmsi:972010001");
        // Its test button: status 15 ("not defined") and "MOB TEST", sent at once.
        sim.apply(command(
            r#"{"cmd":"set_ship","mmsi":972010001,"beacon_test":true}"#,
        ))
        .unwrap();
        let messages = read(&sim.ais_sentences(1.0, 0).0);
        assert_eq!(messages[0].position().unwrap().status, None);
        assert_eq!(messages[1].body, ais::Body::SafetyText("MOB TEST".into()));
    }

    #[test]
    fn a_scenario_comes_back_as_it_was_saved() {
        let mut sim = Sim::default();
        sim.apply(command(
            r#"{"cmd":"add_ship","lat":47.7,"lon":-122.4,"name":"Tug","ship_type":52,"heading_deg":45,"sog_knots":7}"#,
        )).unwrap();
        sim.apply(command(r#"{"cmd":"steer","heading_deg":10,"sog_knots":4}"#))
            .unwrap();
        let saved = sim.scenario();
        let json = serde_json::to_string(&saved).unwrap();

        let mut other = Sim::default();
        other
            .apply(command(&format!(
                r#"{{"cmd":"load_scenario",{}"#,
                &json[1..]
            )))
            .unwrap();
        assert_eq!(other.scenario(), saved);
        assert_eq!(other.vessel.heading_deg, 10.0);
        // A hand-written one needs only the boat and where each ship is.
        let s: Scenario = serde_json::from_str(
            r#"{"boat":{"lat":47.68,"lon":-122.42,"heading_deg":0,"sog_knots":5},
                "ships":[{"lat":47.7,"lon":-122.4}]}"#,
        )
        .unwrap();
        other.apply(Command::LoadScenario(s)).unwrap();
        assert_eq!(other.ships.len(), 1);
        assert_eq!(other.ships[0].name, "SHIP 1");
    }
}
