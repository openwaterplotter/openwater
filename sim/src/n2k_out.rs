//! NMEA 2000 output (FR-SIM-003): what the boat's instruments and the ships' AIS would put on
//! an NMEA 2000 backbone, as a network gateway sends it (the Yacht Devices RAW format, one
//! CAN frame a line), over TCP and UDP. Made from the same readings the Signal K server sends
//! (SI units, Signal K paths), so the three protocols always agree.
//!
//! Each group of instruments is a device of its own on the bus (its own source address), as
//! on a boat; engines, tanks and batteries are numbered from 0, as NMEA 2000 numbers them.

use std::collections::{BTreeSet, HashMap};

use n2k::{
    CanId, DcType, Fluid, GnssMethod, HumiditySource, Message, North, PressureSource,
    TemperatureSource, WindReference,
};
use nmea0183::LatLon;
use serde_json::Value;

use crate::instruments::group_of;

/// The source address of each group's device, and of the AIS receiver.
fn address(group: &str) -> u8 {
    match group {
        "navigation" => 1,
        "wind" => 2,
        "water" => 3,
        "motion" => 4,
        "engine" | "twin" | "generator" => 5,
        "tanks" => 6,
        "power" | "banks" => 7,
        "numbered" => 8,
        "weather" => 9,
        "ships" => 43,
        _ => 100,
    }
}

/// Counts each PGN's fast packets (their 3-bit sequence number).
#[derive(Debug, Clone, Default)]
pub struct Output {
    sequence: HashMap<(u8, u32), u8>,
}

impl Output {
    /// One second's frames: our boat's `readings` in the groups `sends` lets through, and the
    /// ships' AIS `messages` (already filtered), as gateway lines at `time_ms` after midnight
    /// on day `date` (days since 1970), which the GPS sends too.
    pub fn lines(
        &mut self,
        readings: &[(String, Value)],
        sends: impl Fn(&str) -> bool,
        ais: &[ais::Message],
        date: u32,
        time_ms: u32,
    ) -> Vec<String> {
        let mut out = Vec::new();
        if sends("navigation") {
            let time = Message::SystemTime {
                date: u16::try_from(date).ok(),
                time: Some(f64::from(time_ms) / 1000.0),
            };
            self.put(&mut out, address("navigation"), &time, time_ms);
        }
        for (group, m) in messages(readings) {
            if sends(group) {
                self.put(&mut out, address(group), &m, time_ms);
            }
        }
        for m in ais {
            self.put(
                &mut out,
                address("ships"),
                &Message::Ais(m.clone()),
                time_ms,
            );
        }
        out
    }

    /// Send `m`, if it has a PGN (a beacon's safety message has none).
    fn put(&mut self, out: &mut Vec<String>, source: u8, m: &Message, time_ms: u32) {
        let Some((pgn, data)) = n2k::encode(m) else {
            return;
        };
        let id = CanId {
            priority: n2k::priority(pgn),
            pgn,
            source,
            destination: 255,
        };
        let seq = self.sequence.entry((source, pgn)).or_insert(0);
        *seq = (*seq + 1) % 8;
        for f in n2k::frames(id, &data, *seq) {
            out.push(n2k::ydraw::encode(
                time_ms,
                n2k::ydraw::Direction::Received,
                &f,
            ));
        }
    }
}

/// The readings as NMEA 2000 messages, each with the group it belongs to.
fn messages(readings: &[(String, Value)]) -> Vec<(&'static str, Message)> {
    let get = |path: &str| {
        readings
            .iter()
            .find(|(p, _)| p == path)
            .and_then(|(_, v)| v.as_f64())
    };
    let part = |path: &str, key: &str| {
        readings
            .iter()
            .find(|(p, _)| p == path)
            .and_then(|(_, v)| v.get(key))
            .and_then(Value::as_f64)
    };
    let mut out: Vec<(&'static str, Message)> = Vec::new();
    let mut put = |path: &str, m: Message| out.push((group_of(path), m));

    // ---- Position and heading: a GPS and a compass ----
    let position = match (
        part("navigation.position", "latitude"),
        part("navigation.position", "longitude"),
    ) {
        (Some(lat), Some(lon)) => Some(LatLon { lat, lon }),
        _ => None,
    };
    if position.is_some() {
        put("navigation.position", Message::Position { position });
        put(
            "navigation.position",
            Message::Gnss {
                position,
                altitude: Some(2.0),
                method: Some(GnssMethod::Gnss),
                satellites: Some(9),
                hdop: Some(0.9),
            },
        );
    }
    if let Some(cog) = get("navigation.courseOverGroundTrue") {
        put(
            "navigation.courseOverGroundTrue",
            Message::CogSog {
                reference: Some(North::True),
                cog: Some(cog),
                sog: get("navigation.speedOverGround"),
            },
        );
    }
    if let Some(heading) = get("navigation.headingTrue") {
        put(
            "navigation.headingTrue",
            Message::Heading {
                heading: Some(heading),
                deviation: None,
                variation: get("navigation.magneticVariation"),
                reference: Some(North::True),
            },
        );
    }
    if let Some(rate) = get("navigation.rateOfTurn") {
        put(
            "navigation.rateOfTurn",
            Message::RateOfTurn { rate: Some(rate) },
        );
    }

    // ---- Wind ----
    let tau = std::f64::consts::TAU;
    for (angle, speed, reference) in [
        (
            "environment.wind.angleApparent",
            "environment.wind.speedApparent",
            WindReference::Apparent,
        ),
        (
            "environment.wind.angleTrueWater",
            "environment.wind.speedTrue",
            WindReference::TrueWater,
        ),
        (
            "environment.wind.directionTrue",
            "environment.wind.speedOverGround",
            WindReference::TrueNorth,
        ),
    ] {
        if let Some(a) = get(angle) {
            put(
                angle,
                Message::Wind {
                    speed: get(speed),
                    angle: Some(a.rem_euclid(tau)),
                    reference: Some(reference),
                },
            );
        }
    }

    // ---- Depth and water ----
    if let Some(depth) = get("environment.depth.belowTransducer") {
        // The keel offset, as a depth sounder set up for it sends it.
        let offset = get("environment.depth.belowKeel").map(|keel| keel - depth);
        put(
            "environment.depth.belowTransducer",
            Message::Depth {
                depth: Some(depth),
                offset,
            },
        );
    }
    if let Some(t) = get("environment.water.temperature") {
        put(
            "environment.water.temperature",
            temperature(0, TemperatureSource::Sea, t),
        );
    }
    if part("environment.current", "drift").is_some() {
        put(
            "environment.current",
            Message::Direction {
                reference: Some(North::True),
                cog: None,
                sog: None,
                heading: None,
                water_speed: None,
                set: part("environment.current", "setTrue"),
                drift: part("environment.current", "drift"),
            },
        );
    }

    // ---- Speed, log and steering ----
    if let Some(water) = get("navigation.speedThroughWater") {
        put(
            "navigation.speedThroughWater",
            Message::Speed {
                water: Some(water),
                ground: None,
            },
        );
    }
    if let Some(log) = get("navigation.log") {
        put(
            "navigation.log",
            Message::DistanceLog {
                log: Some(log),
                trip: get("navigation.trip.log"),
            },
        );
    }
    if part("navigation.attitude", "roll").is_some() {
        put(
            "navigation.attitude",
            Message::Attitude {
                yaw: part("navigation.attitude", "yaw"),
                pitch: part("navigation.attitude", "pitch"),
                roll: part("navigation.attitude", "roll"),
            },
        );
    }
    if let Some(r) = get("steering.rudderAngle") {
        put(
            "steering.rudderAngle",
            Message::Rudder {
                instance: Some(0),
                position: Some(r),
            },
        );
    }

    // ---- Engines, tanks, batteries: each by its number ----
    for id in ids(readings, "propulsion.", ".revolutions") {
        let base = format!("propulsion.{id}");
        let at = |leaf: &str| get(&format!("{base}.{leaf}"));
        let instance = Some(engine_instance(&id));
        put(
            &format!("{base}."),
            Message::EngineRapid {
                instance,
                speed: at("revolutions"),
                boost: None,
                trim: None,
            },
        );
        put(
            &format!("{base}."),
            Message::EngineDynamic {
                instance,
                oil_pressure: at("oilPressure"),
                oil_temperature: at("oilTemperature"),
                temperature: at("temperature"),
                alternator_voltage: at("alternatorVoltage"),
                fuel_rate: at("fuel.rate"),
                run_time: at("runTime"),
                coolant_pressure: None,
                fuel_pressure: None,
                load: at("engineLoad"),
                torque: None,
            },
        );
        if let Some(t) = at("exhaustTemperature") {
            put(
                &format!("{base}."),
                temperature(engine_instance(&id), TemperatureSource::ExhaustGas, t),
            );
        }
    }
    for path in readings
        .iter()
        .map(|(p, _)| p.as_str())
        .filter(|p| p.starts_with("tanks.") && p.ends_with(".currentLevel"))
    {
        let mut parts = path.split('.').skip(1);
        let (Some(fluid), Some(id)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(code) = fluid_of(fluid) else {
            continue;
        };
        let base = format!("tanks.{fluid}.{id}");
        put(
            &format!("{base}."),
            Message::FluidLevel {
                instance: Some(id.parse().unwrap_or(0)),
                fluid: Some(code),
                level: get(path),
                capacity: get(&format!("{base}.capacity")),
            },
        );
    }
    for id in ids(readings, "electrical.batteries.", ".voltage") {
        let base = format!("electrical.batteries.{id}");
        let at = |leaf: &str| get(&format!("{base}.{leaf}"));
        let instance = Some(battery_instance(&id));
        put(
            &format!("{base}."),
            Message::Battery {
                instance,
                voltage: at("voltage"),
                current: at("current"),
                temperature: at("temperature"),
            },
        );
        if at("capacity.stateOfCharge").is_some() {
            put(
                &format!("{base}."),
                Message::DcStatus {
                    instance,
                    dc_type: Some(DcType::Battery),
                    state_of_charge: at("capacity.stateOfCharge"),
                    state_of_health: None,
                    time_remaining: at("capacity.timeRemaining"),
                    ripple: None,
                    remaining: None,
                },
            );
        }
    }

    // ---- Weather and cabin ----
    for (path, source) in [
        (
            "environment.outside.temperature",
            TemperatureSource::Outside,
        ),
        ("environment.inside.temperature", TemperatureSource::Inside),
        (
            "environment.inside.engineRoom.temperature",
            TemperatureSource::EngineRoom,
        ),
        (
            "environment.inside.refrigerator.temperature",
            TemperatureSource::Refrigeration,
        ),
        (
            "environment.inside.freezer.temperature",
            TemperatureSource::Freezer,
        ),
    ] {
        if let Some(t) = get(path) {
            put(path, temperature(0, source, t));
        }
    }
    if let Some(p) = get("environment.outside.pressure") {
        put(
            "environment.outside.pressure",
            Message::Pressure {
                instance: Some(0),
                source: Some(PressureSource::Atmospheric),
                pressure: Some(p),
            },
        );
    }
    for (path, source) in [
        (
            "environment.inside.relativeHumidity",
            HumiditySource::Inside,
        ),
        (
            "environment.outside.relativeHumidity",
            HumiditySource::Outside,
        ),
    ] {
        if let Some(h) = get(path) {
            put(
                path,
                Message::Environment {
                    temperature_source: None,
                    temperature: None,
                    humidity_source: Some(source),
                    humidity: Some(h),
                    pressure: None,
                },
            );
        }
    }
    out
}

fn temperature(instance: u8, source: TemperatureSource, kelvin: f64) -> Message {
    Message::Temperature {
        instance: Some(instance),
        source: Some(source),
        actual: Some(kelvin),
        set: None,
    }
}

/// The ids under `prefix` that have a `suffix` reading ("main" for propulsion.main.revolutions).
fn ids(readings: &[(String, Value)], prefix: &str, suffix: &str) -> BTreeSet<String> {
    readings
        .iter()
        .filter_map(|(p, _)| p.strip_prefix(prefix)?.strip_suffix(suffix))
        .filter(|id| !id.contains('.'))
        .map(String::from)
        .collect()
}

/// NMEA 2000 numbers engines from 0; chartsim's named ones get numbers of their own.
fn engine_instance(id: &str) -> u8 {
    match id {
        "main" => 0,
        "port" => 1,
        "starboard" => 2,
        "generator" => 3,
        n => n.parse().unwrap_or(9),
    }
}

fn battery_instance(id: &str) -> u8 {
    match id {
        "house" => 0,
        "start" => 1,
        "generator" => 2,
        "thruster" => 3,
        n => n.parse().unwrap_or(9),
    }
}

fn fluid_of(fluid: &str) -> Option<Fluid> {
    Some(match fluid {
        "fuel" => Fluid::Fuel,
        "freshWater" => Fluid::FreshWater,
        "wasteWater" => Fluid::GrayWater,
        "liveWell" => Fluid::LiveWell,
        "lubrication" => Fluid::Oil,
        "blackWater" => Fluid::BlackWater,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn readings_go_out_as_frames_that_read_back() {
        let readings = vec![
            (
                "navigation.position".to_string(),
                json!({"latitude": 47.6, "longitude": -122.4}),
            ),
            ("environment.depth.belowTransducer".into(), json!(12.3)),
            ("environment.depth.belowKeel".into(), json!(10.8)),
            ("environment.wind.angleApparent".into(), json!(-0.5)),
            ("environment.wind.speedApparent".into(), json!(6.0)),
            ("propulsion.main.revolutions".into(), json!(40.0)),
            ("tanks.fuel.0.currentLevel".into(), json!(0.7)),
            ("electrical.batteries.house.voltage".into(), json!(12.8)),
        ];
        let mut out = Output::default();
        let lines = out.lines(&readings, |_| true, &[], 20_000, 0);
        let mut assembler = n2k::Assembler::default();
        let mut got = Vec::new();
        for line in &lines {
            let raw = n2k::ydraw::parse(line).unwrap();
            if let Some(p) = assembler.add(&raw.frame) {
                got.push(n2k::decode(p.id.pgn, &p.data).unwrap());
            }
        }
        assert!(
            got.iter()
                .any(|m| matches!(m, Message::Position { position: Some(_) }))
        );
        assert!(got.iter().any(|m| matches!(m, Message::Gnss { .. })));
        let Some(Message::Depth { offset, .. }) =
            got.iter().find(|m| matches!(m, Message::Depth { .. }))
        else {
            panic!("no depth")
        };
        assert!((offset.unwrap() + 1.5).abs() < 0.001);
        let Some(Message::Wind { angle, .. }) =
            got.iter().find(|m| matches!(m, Message::Wind { .. }))
        else {
            panic!("no wind")
        };
        assert!((angle.unwrap() - (std::f64::consts::TAU - 0.5)).abs() < 1e-3);
        assert!(got.iter().any(|m| matches!(
            m,
            Message::EngineDynamic {
                instance: Some(0),
                ..
            }
        )));
        assert!(got.iter().any(|m| matches!(
            m,
            Message::FluidLevel {
                fluid: Some(Fluid::Fuel),
                ..
            }
        )));
        assert!(got.iter().any(|m| matches!(
            m,
            Message::Battery {
                instance: Some(0),
                ..
            }
        )));
        // A group switched off sends nothing.
        let lines = out.lines(&readings, |g| g != "water", &[], 20_000, 0);
        assert!(
            lines
                .iter()
                .all(|l| n2k::ydraw::parse(l).unwrap().frame.id.pgn != 128_267)
        );
    }
}
