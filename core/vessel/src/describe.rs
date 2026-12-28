//! What a value of our own boat is, in plain words, for the dashboard's tiles (docs/10 §10.4,
//! §10.12, FR-DAT-011): a name ("Depth", "House battery voltage") and a [`Kind`] the shells
//! pick the unit from (the user's Units settings; values stay in Signal K's SI units).
//!
//! Known Signal K paths are listed; others are worked out from how Signal K names things
//! (`electrical.batteries.<id>.voltage`, `tanks.<type>.<n>.currentLevel`, a path ending in
//! `temperature`...), so a value a server sends that we've never heard of still gets a
//! sensible name and unit instead of a raw path.

use serde::Serialize;

/// What kind of quantity a value is, so a shell knows its unit (all values are SI, as
/// Signal K sends them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// m/s.
    Speed,
    /// Radians, 0 to 2π: a direction (heading, course, wind from).
    Bearing,
    /// Radians, signed: wind angle off the bow, heel, rudder.
    Angle,
    /// Metres of water.
    Depth,
    /// Metres along the way (the log).
    Distance,
    /// Kelvin.
    Temperature,
    Voltage,
    /// Amps; charging is positive.
    Current,
    /// A ratio, 0 to 1, shown as a percentage.
    Percent,
    /// Pascals (oil, coolant).
    Pressure,
    /// Pascals, of the air (the barometer).
    AirPressure,
    /// Hertz (revolutions a second), shown as rpm.
    Rpm,
    /// m³/s (fuel use).
    Flow,
    /// Seconds, shown in hours (engine hours).
    Hours,
    /// Watts.
    Power,
    /// A plain number.
    Number,
    /// Words ("motoring", "auto").
    Text,
}

/// The angle from where the boat is going (its course over the ground) to the next route point,
/// radians, positive to starboard ("angle to the waypoint", the racer's Steer Port / Steer
/// Starboard). Ours: the Signal K specification has no such path, so it's worked out here, from
/// our route or a server's bearing to its route point.
pub const NEXT_ANGLE: &str = "navigation.courseGreatCircle.nextPoint.angle";

/// The values a Default dashboard shows first, most useful first (docs/10 §10.12: "SOG,
/// heading, depth, wind, speed through water..."). A boat that sends none of these still gets
/// its other values, after these.
pub const USEFUL_FIRST: &[&str] = &[
    "navigation.speedOverGround",
    "navigation.headingTrue",
    "navigation.courseOverGroundTrue",
    "environment.depth.belowTransducer",
    "environment.depth.belowKeel",
    "environment.depth.belowSurface",
    "environment.wind.speedApparent",
    "environment.wind.angleApparent",
    "environment.wind.speedTrue",
    "environment.wind.directionTrue",
    "navigation.speedThroughWater",
    "environment.water.temperature",
    "electrical.batteries.house.voltage",
    "propulsion.main.revolutions",
];

/// How useful a value is on a dashboard, for ordering: its place in [`USEFUL_FIRST`], or after
/// all of those.
pub fn usefulness(path: &str) -> usize {
    USEFUL_FIRST
        .iter()
        .position(|p| *p == path)
        .unwrap_or(USEFUL_FIRST.len())
}

/// The name and kind of the value at `path`. `text` says the value is words, not a number.
pub fn describe(path: &str, text: bool) -> (String, Kind) {
    let (name, kind) = known(path).map_or_else(|| worked_out(path), |(n, k)| (n.to_string(), k));
    (name, if text { Kind::Text } else { kind })
}

/// The short name sailors use for a value, where there is a common one ("SOG", "AWA", "DBT"),
/// for a dashboard set to short labels, read across a cockpit or on a mast display. None: the
/// full name is used.
pub fn short(path: &str) -> Option<String> {
    let known = match path {
        "navigation.speedOverGround" => "SOG",
        "navigation.speedThroughWater" => "STW",
        "navigation.courseOverGroundTrue" => "COG",
        "navigation.courseOverGroundMagnetic" => "COG M",
        "navigation.headingTrue" => "HDG",
        "navigation.headingMagnetic" => "HDG M",
        // The compass's own reading, deviation and all: "CMP" fits a button and a tile.
        "navigation.headingCompass" => "CMP",
        "navigation.attitude.yaw" => "YAW",
        "environment.current.setMagnetic" => "SET M",
        "steering.autopilot.target.headingTrue" => "AP HDG",
        "steering.autopilot.target.headingMagnetic" => "AP HDG M",
        "navigation.courseGreatCircle.nextPoint.bearingTrue" => "BRG",
        "navigation.courseGreatCircle.nextPoint.bearingMagnetic" => "BRG M",
        "navigation.courseRhumbline.nextPoint.bearingTrue" => "BRG",
        "navigation.courseRhumbline.nextPoint.bearingMagnetic" => "BRG M",
        "navigation.courseGreatCircle.nextPoint.distance"
        | "navigation.courseRhumbline.nextPoint.distance" => "DIST",
        "navigation.courseGreatCircle.nextPoint.velocityMadeGood"
        | "navigation.courseRhumbline.nextPoint.velocityMadeGood" => "VMG",
        // Which way to turn for the route point, as a racer's display says it.
        NEXT_ANGLE => "STEER",
        "navigation.magneticVariation" => "VAR",
        "navigation.rateOfTurn" => "ROT",
        "navigation.log" => "LOG",
        "navigation.trip.log" => "TRIP",
        "navigation.gnss.satellites" => "SATS",
        "navigation.gnss.horizontalDilution" => "HDOP",
        "environment.depth.belowTransducer" => "DBT",
        "environment.depth.belowKeel" => "DBK",
        "environment.depth.belowSurface" => "DBS",
        "environment.wind.speedApparent" => "AWS",
        "environment.wind.angleApparent" => "AWA",
        "environment.wind.speedTrue" => "TWS",
        "environment.wind.angleTrueWater" => "TWA",
        "environment.wind.directionTrue" => "TWD",
        "environment.wind.directionMagnetic" => "TWD M",
        "environment.water.temperature" => "SEA",
        "environment.current.drift" => "DRIFT",
        "environment.current.setTrue" => "SET",
        "environment.outside.temperature" => "AIR",
        "environment.outside.pressure" => "BARO",
        "environment.outside.relativeHumidity" => "RH",
        "steering.rudderAngle" => "RUD",
        "navigation.attitude.roll" => "HEEL",
        "environment.plotter.cpu.utilisation" => "CPU",
        "environment.plotter.cpu.temperature" => "CPU TEMP",
        "environment.plotter.memory.utilisation" => "MEM",
        "environment.plotter.disk.utilisation" => "DISK",
        "navigation.attitude.pitch" => "PITCH",
        "steering.autopilot.state" => "AP",
        _ => "",
    };
    if !known.is_empty() {
        return Some(known.to_string());
    }
    let parts: Vec<&str> = path.split('.').collect();
    let upper = |s: &str| words(s).to_uppercase();
    match parts.as_slice() {
        ["electrical", "batteries", id, "voltage"] => Some(format!("{} V", bank_short(id))),
        ["electrical", "batteries", id, "current"] => Some(format!("{} A", bank_short(id))),
        ["electrical", "batteries", id, "capacity", "stateOfCharge"] => {
            Some(format!("{} %", bank_short(id)))
        }
        ["propulsion", "main" | "0", "revolutions"] => Some("RPM".to_string()),
        ["propulsion", id, "revolutions"] => Some(match numbered(id) {
            Some(n) => format!("RPM {}", n + 1),
            None => format!("RPM {}", upper(id)),
        }),
        ["tanks", fluid, n, "currentLevel"] => {
            Some(format!("{}{}", upper(&tank(fluid)), number_suffix(n)))
        }
        _ => None,
    }
}

/// What a value is, in a sentence, for the directions a Direction tile can also show: the
/// short names alone leave the reader guessing. None where the name says it all.
pub fn about(path: &str) -> Option<&'static str> {
    Some(match path {
        "navigation.headingTrue" => {
            "Where the bow points, from true north: the compass's heading corrected for the boat's own magnetism and the local variation."
        }
        "navigation.headingMagnetic" => {
            "Where the bow points, from magnetic north: the compass's heading corrected for the boat's own magnetism."
        }
        "navigation.headingCompass" => {
            "What the compass itself reads, before it's corrected for the boat's own magnetism (deviation)."
        }
        "navigation.courseOverGroundTrue" => {
            "Where the boat is actually going over the ground, from the GPS. It differs from the heading when current or wind push the boat sideways."
        }
        "navigation.courseOverGroundMagnetic" => {
            "Where the boat is actually going over the ground, from the GPS, from magnetic north."
        }
        "environment.wind.directionTrue" => {
            "The compass direction the true wind blows from, as a forecast gives it."
        }
        "environment.wind.directionMagnetic" => {
            "The compass direction the true wind blows from, from magnetic north."
        }
        "environment.current.setTrue" | "environment.current.setMagnetic" => {
            "The direction the current flows toward."
        }
        "navigation.attitude.yaw" => "Where the bow points, from a motion sensor.",
        "steering.autopilot.target.headingTrue" | "steering.autopilot.target.headingMagnetic" => {
            "The heading the autopilot is set to steer."
        }
        "navigation.courseGreatCircle.nextPoint.bearingTrue"
        | "navigation.courseGreatCircle.nextPoint.bearingMagnetic"
        | "navigation.courseRhumbline.nextPoint.bearingTrue"
        | "navigation.courseRhumbline.nextPoint.bearingMagnetic" => {
            "The direction from the boat to the next point of the route being followed."
        }
        "navigation.courseGreatCircle.nextPoint.distance"
        | "navigation.courseRhumbline.nextPoint.distance" => {
            "How far the boat is from the next point of the route being followed."
        }
        "navigation.courseGreatCircle.nextPoint.velocityMadeGood"
        | "navigation.courseRhumbline.nextPoint.velocityMadeGood" => {
            "How fast the boat is closing on the next route point: the part of its speed that takes it there."
        }
        NEXT_ANGLE => {
            "How far to turn, to port or starboard, to head straight for the next route point from where the boat is going now."
        }
        _ => return None,
    })
}

/// What a value of the store's own making was worked out from (`Vessel::apply`; the wind's say
/// it themselves). None: nothing to add.
pub fn how(path: &str) -> Option<&'static str> {
    match path {
        "navigation.headingTrue" => Some("from the magnetic heading and variation"),
        "navigation.speedOverGround" | "navigation.courseOverGroundTrue" => {
            Some("from GPS positions")
        }
        _ => None,
    }
}

/// Paths from the Signal K specification we name ourselves.
fn known(path: &str) -> Option<(&'static str, Kind)> {
    use Kind::*;
    Some(match path {
        "navigation.speedOverGround" => ("Speed over ground", Speed),
        "navigation.speedThroughWater" => ("Speed through water", Speed),
        "navigation.courseOverGroundTrue" => ("Course over ground", Bearing),
        "navigation.courseOverGroundMagnetic" => ("Course over ground (magnetic)", Bearing),
        "navigation.headingTrue" => ("Heading", Bearing),
        "navigation.headingMagnetic" => ("Heading (magnetic)", Bearing),
        "navigation.headingCompass" => ("Compass heading", Bearing),
        "navigation.courseGreatCircle.nextPoint.bearingTrue" => ("Bearing to route point", Bearing),
        "navigation.courseGreatCircle.nextPoint.bearingMagnetic" => {
            ("Bearing to route point (magnetic)", Bearing)
        }
        "navigation.courseRhumbline.nextPoint.bearingTrue" => ("Bearing to route point", Bearing),
        "navigation.courseRhumbline.nextPoint.bearingMagnetic" => {
            ("Bearing to route point (magnetic)", Bearing)
        }
        "navigation.courseGreatCircle.nextPoint.distance"
        | "navigation.courseRhumbline.nextPoint.distance" => ("Distance to route point", Distance),
        "navigation.courseGreatCircle.nextPoint.velocityMadeGood"
        | "navigation.courseRhumbline.nextPoint.velocityMadeGood" => ("VMG to route point", Speed),
        NEXT_ANGLE => ("Angle to route point", Angle),
        "navigation.magneticVariation" => ("Magnetic variation", Angle),
        "navigation.magneticDeviation" => ("Magnetic deviation", Angle),
        "navigation.rateOfTurn" => ("Rate of turn", Angle),
        "navigation.log" => ("Log", Distance),
        "navigation.trip.log" => ("Trip log", Distance),
        "navigation.gnss.satellites" => ("Satellites", Number),
        "navigation.gnss.horizontalDilution" => ("GPS precision (HDOP)", Number),
        "navigation.gnss.antennaAltitude" => ("GPS antenna height", Distance),
        "navigation.state" => ("Underway", Text),
        "environment.depth.belowTransducer" => ("Depth", Depth),
        "environment.depth.belowKeel" => ("Depth below keel", Depth),
        "environment.depth.belowSurface" => ("Depth below surface", Depth),
        "environment.wind.speedApparent" => ("Apparent wind speed", Speed),
        "environment.wind.angleApparent" => ("Apparent wind angle", Angle),
        "environment.wind.speedTrue" => ("True wind speed", Speed),
        "environment.wind.angleTrueWater" => ("True wind angle", Angle),
        "environment.wind.angleTrueGround" => ("True wind angle (ground)", Angle),
        "environment.wind.speedOverGround" => ("Wind speed (ground)", Speed),
        "environment.wind.directionTrue" => ("Wind from", Bearing),
        "environment.wind.directionMagnetic" => ("Wind from (magnetic)", Bearing),
        "environment.water.temperature" => ("Water temperature", Temperature),
        "environment.current.drift" => ("Current speed", Speed),
        "environment.current.setTrue" => ("Current toward", Bearing),
        "environment.current.setMagnetic" => ("Current toward (magnetic)", Bearing),
        "environment.depth.surfaceToTransducer" => ("Depth sounder below waterline", Depth),
        "environment.depth.transducerToKeel" => ("Keel below depth sounder", Depth),
        "environment.outside.dewPointTemperature" => ("Dew point", Temperature),
        // This computer's own (chartcore::system).
        "environment.plotter.cpu.utilisation" => ("Plotter CPU use", Percent),
        "environment.plotter.cpu.temperature" => ("Plotter CPU temperature", Temperature),
        "environment.plotter.memory.utilisation" => ("Plotter memory use", Percent),
        "environment.plotter.disk.utilisation" => ("Plotter storage use", Percent),
        "environment.plotter.power" => ("Plotter power", Text),
        "navigation.attitude.roll" => ("Heel", Angle),
        "navigation.attitude.pitch" => ("Pitch", Angle),
        "navigation.attitude.yaw" => ("Yaw", Bearing),
        "environment.outside.temperature" => ("Air temperature", Temperature),
        "environment.outside.pressure" => ("Air pressure", AirPressure),
        "environment.outside.relativeHumidity" => ("Air humidity", Percent),
        "environment.inside.temperature" => ("Cabin temperature", Temperature),
        "environment.inside.relativeHumidity" => ("Cabin humidity", Percent),
        "steering.rudderAngle" => ("Rudder", Angle),
        "steering.autopilot.state" => ("Autopilot", Text),
        "steering.autopilot.target.headingTrue" => ("Autopilot heading", Bearing),
        "steering.autopilot.target.headingMagnetic" => ("Autopilot heading (magnetic)", Bearing),
        _ => return None,
    })
}

/// A name and kind from how Signal K builds its paths.
fn worked_out(path: &str) -> (String, Kind) {
    let parts: Vec<&str> = path.split('.').collect();
    let last = parts.last().copied().unwrap_or(path);
    let kind = kind_from_end(path, last);
    let name = match parts.as_slice() {
        ["environment", "plotter", "cpu", "core", n, "utilisation"] => {
            format!("Plotter CPU core {n} use")
        }
        ["tanks", fluid, n, "currentLevel"] => format!("{}{} level", tank(fluid), number_suffix(n)),
        ["tanks", fluid, n, rest @ ..] => format!(
            "{}{} {}",
            tank(fluid),
            number_suffix(n),
            words(&rest.join(" "))
        ),
        ["electrical", "batteries", id, "capacity", "stateOfCharge"] => {
            format!("{} charge", bank(id))
        }
        ["electrical", "batteries", id, rest @ ..] => {
            format!("{} {}", bank(id), words(&rest.join(" ")))
        }
        ["electrical", "solar", id, rest @ ..] => {
            format!("Solar{} {}", own_name(id), words(&rest.join(" ")))
        }
        ["propulsion", id, rest @ ..] => format!("{} {}", engine(id), engine_part(rest)),
        ["environment", "inside", room, rest @ ..] => {
            format!("{} {}", sentence(&words(room)), words(&rest.join(" ")))
        }
        _ => {
            // The last two parts read well enough: "electrical.ac.shore.phase.single.current" is
            // "Single current", so take three where the second-last is "phase"-like filler.
            let tail: Vec<&str> = parts.iter().rev().take(2).rev().copied().collect();
            sentence(&words(&tail.join(" ")))
        }
    };
    (sentence(&name), kind)
}

/// The kind from a path's last part (and the whole path, where the last part isn't enough).
fn kind_from_end(path: &str, last: &str) -> Kind {
    use Kind::*;
    let lower = last.to_ascii_lowercase();
    if lower.ends_with("voltage") {
        Voltage
    } else if lower == "current" && !path.starts_with("environment.current") {
        Current
    } else if lower.ends_with("temperature") {
        Temperature
    } else if lower.ends_with("pressure") {
        if path.starts_with("environment.") {
            AirPressure
        } else {
            Pressure
        }
    } else if lower == "currentlevel"
        || lower == "stateofcharge"
        || lower.ends_with("humidity")
        || lower.ends_with("load")
        || lower == "ratio"
        || lower == "utilisation"
        || lower == "utilization"
    {
        Percent
    } else if lower == "revolutions" {
        Rpm
    } else if lower == "rate" && path.contains(".fuel.") {
        Flow
    } else if lower == "runtime" || lower == "timeremaining" {
        Hours
    } else if lower == "power" {
        Power
    } else if lower.starts_with("speed") || lower == "drift" {
        Speed
    } else if lower.starts_with("heading")
        || lower.starts_with("direction")
        || lower.starts_with("course")
        || lower == "settrue"
    {
        Bearing
    } else if lower.starts_with("angle") || lower.ends_with("angle") {
        Angle
    } else if path.contains(".depth.") {
        Depth
    } else {
        Number
    }
}

fn tank(fluid: &str) -> String {
    match fluid {
        "fuel" => "Fuel".to_string(),
        "freshWater" => "Fresh water".to_string(),
        "wasteWater" => "Gray water".to_string(),
        "blackWater" => "Holding tank".to_string(),
        "gas" => "Propane".to_string(),
        "lubrication" => "Oil tank".to_string(),
        "liveWell" => "Live well".to_string(),
        "baitWell" => "Bait well".to_string(),
        other => format!("{} tank", sentence(&words(other))),
    }
}

/// A battery's name: "house", "start" are the usual ones.
fn battery(id: &str) -> String {
    match id {
        "start" | "starter" | "engine" => "Engine".to_string(),
        other => sentence(&words(other)),
    }
}

/// An id that's a number, as NMEA 2000 gateways send battery (and some engine) instances:
/// `electrical.batteries.0`, `.1`.
fn numbered(id: &str) -> Option<u32> {
    id.parse().ok()
}

/// A battery bank as named in a value's name: "House battery", "Engine battery"; a numbered one
/// counted from 1 as tanks are, "Battery 1" (not "0 battery voltage").
fn bank(id: &str) -> String {
    match numbered(id) {
        Some(n) => format!("Battery {}", u64::from(n) + 1),
        None => format!("{} battery", battery(id)),
    }
}

/// A bank in a short label: "HOUSE", "BAT 1".
fn bank_short(id: &str) -> String {
    match numbered(id) {
        Some(n) => format!("BAT {}", u64::from(n) + 1),
        None => words(&battery(id)).to_uppercase(),
    }
}

/// An engine: "main" is the engine, others say which; a numbered one counted from 1, the first
/// being "Engine" (`propulsion.0`), the next "Engine 2".
fn engine(id: &str) -> String {
    if let Some(n) = numbered(id).filter(|n| *n > 0) {
        return format!("Engine {}", u64::from(n) + 1);
    }
    match id {
        "main" | "0" => "Engine".to_string(),
        "port" => "Port engine".to_string(),
        "starboard" => "Starboard engine".to_string(),
        // A generator's engine, as gateways send it (one more under propulsion).
        "generator" | "genset" | "gen" => "Generator".to_string(),
        other => format!("{} engine", sentence(&words(other))),
    }
}

fn engine_part(rest: &[&str]) -> String {
    match rest {
        ["revolutions"] => "speed".to_string(),
        ["fuel", "rate"] => "fuel use".to_string(),
        ["engineLoad"] => "load".to_string(),
        ["runTime"] => "hours".to_string(),
        ["transmission", "gear"] => "gear".to_string(),
        other => words(&other.join(" ")),
    }
}

/// " 2" for the second of something (Signal K counts from 0), "" for the first.
fn number_suffix(n: &str) -> String {
    match n.parse::<u32>() {
        Ok(0) => String::new(),
        Ok(i) => format!(" {}", i + 1),
        Err(_) => format!(" {}", words(n)),
    }
}

/// " (name)" for a named one, "" for the usual.
fn own_name(id: &str) -> String {
    match id {
        "main" | "0" => String::new(),
        other => format!(" ({})", words(other)),
    }
}

/// camelCase to lower-case words: "oilPressure" to "oil pressure".
fn words(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_uppercase() {
            out.push(' ');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// The first letter capitalized.
fn sentence(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(path: &str) -> (String, Kind) {
        describe(path, false)
    }

    #[test]
    fn known_paths() {
        assert_eq!(
            d("environment.depth.belowTransducer"),
            ("Depth".into(), Kind::Depth)
        );
        assert_eq!(
            d("navigation.headingTrue"),
            ("Heading".into(), Kind::Bearing)
        );
        assert_eq!(
            d("environment.wind.angleApparent"),
            ("Apparent wind angle".into(), Kind::Angle)
        );
        assert_eq!(describe("steering.autopilot.state", true).1, Kind::Text);
    }

    #[test]
    fn worked_out_from_signal_k_names() {
        assert_eq!(
            d("electrical.batteries.house.voltage"),
            ("House battery voltage".into(), Kind::Voltage)
        );
        assert_eq!(
            d("electrical.batteries.start.voltage"),
            ("Engine battery voltage".into(), Kind::Voltage)
        );
        assert_eq!(
            d("electrical.batteries.house.current"),
            ("House battery current".into(), Kind::Current)
        );
        assert_eq!(
            d("electrical.batteries.house.capacity.stateOfCharge"),
            ("House battery charge".into(), Kind::Percent)
        );
        assert_eq!(
            d("tanks.fuel.0.currentLevel"),
            ("Fuel level".into(), Kind::Percent)
        );
        assert_eq!(
            d("tanks.freshWater.1.currentLevel"),
            ("Fresh water 2 level".into(), Kind::Percent)
        );
        assert_eq!(
            d("propulsion.main.revolutions"),
            ("Engine speed".into(), Kind::Rpm)
        );
        assert_eq!(
            d("propulsion.main.oilPressure"),
            ("Engine oil pressure".into(), Kind::Pressure)
        );
        assert_eq!(
            d("propulsion.port.temperature"),
            ("Port engine temperature".into(), Kind::Temperature)
        );
        assert_eq!(
            d("propulsion.generator.revolutions"),
            ("Generator speed".into(), Kind::Rpm)
        );
        assert_eq!(
            d("electrical.batteries.house.capacity.timeRemaining"),
            ("House battery capacity time remaining".into(), Kind::Hours)
        );
        assert_eq!(
            d("propulsion.main.fuel.rate"),
            ("Engine fuel use".into(), Kind::Flow)
        );
        assert_eq!(
            d("propulsion.main.runTime"),
            ("Engine hours".into(), Kind::Hours)
        );
        assert_eq!(
            d("environment.inside.refrigerator.temperature"),
            ("Refrigerator temperature".into(), Kind::Temperature)
        );
        assert_eq!(
            d("electrical.solar.main.current"),
            ("Solar current".into(), Kind::Current)
        );
    }

    #[test]
    fn numbered_banks_engines_and_tanks_count_from_one() {
        // As an NMEA 2000 gateway sends instances.
        assert_eq!(d("electrical.batteries.0.voltage").0, "Battery 1 voltage");
        assert_eq!(
            d("electrical.batteries.1.capacity.stateOfCharge").0,
            "Battery 2 charge"
        );
        assert_eq!(d("propulsion.0.revolutions").0, "Engine speed");
        assert_eq!(d("propulsion.1.revolutions").0, "Engine 2 speed");
        assert_eq!(d("tanks.fuel.1.currentLevel").0, "Fuel 2 level");
        assert_eq!(
            short("electrical.batteries.0.voltage").as_deref(),
            Some("BAT 1 V")
        );
        assert_eq!(
            short("electrical.batteries.1.capacity.stateOfCharge").as_deref(),
            Some("BAT 2 %")
        );
        assert_eq!(short("propulsion.1.revolutions").as_deref(), Some("RPM 2"));
        assert_eq!(
            short("tanks.fuel.1.currentLevel").as_deref(),
            Some("FUEL 2")
        );
        // A huge number is still a number, never an overflow.
        assert_eq!(
            d("electrical.batteries.4294967295.voltage").0,
            "Battery 4294967296 voltage"
        );
    }

    #[test]
    fn anything_else_still_gets_words() {
        let (name, kind) = d("some.vendorThing.fanSpeed");
        assert_eq!(
            (name.as_str(), kind),
            ("Vendor thing fan speed", Kind::Number)
        );
        assert_eq!(d("a").0, "A");
        assert_eq!(d("").0, "");
    }

    #[test]
    fn short_names_sailors_use() {
        assert_eq!(short("navigation.speedOverGround").as_deref(), Some("SOG"));
        assert_eq!(
            short("environment.wind.angleApparent").as_deref(),
            Some("AWA")
        );
        assert_eq!(
            short("electrical.batteries.house.voltage").as_deref(),
            Some("HOUSE V")
        );
        assert_eq!(short("tanks.fuel.0.currentLevel").as_deref(), Some("FUEL"));
        assert_eq!(short("propulsion.main.revolutions").as_deref(), Some("RPM"));
        assert_eq!(
            short("propulsion.port.revolutions").as_deref(),
            Some("RPM PORT")
        );
        assert_eq!(short("some.vendorThing.fanSpeed"), None);
    }

    #[test]
    fn most_useful_first() {
        assert!(
            usefulness("navigation.speedOverGround")
                < usefulness("environment.depth.belowTransducer")
        );
        assert_eq!(usefulness("tanks.fuel.0.currentLevel"), USEFUL_FIRST.len());
    }
}
