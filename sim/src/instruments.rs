//! The boat's other instruments, for the Signal K server (FR-SIM-004): wind,
//! depth, engine, tanks, batteries, weather and cabin, alarms. Each is a slider on the web
//! page's Instruments tab; some are inputs to values worked out from the boat's motion (the
//! apparent wind from the true wind, the heading and the speed; speed through the water from
//! the current).
//!
//! Values are kept in Signal K's SI units (radians, m/s, Kelvin, pascals, ratios, m³), and
//! the page converts them for people. Paths follow the Signal K 1.7 specification
//! (<https://signalk.org/specification/1.7.0/doc/vesselsBranch.html>).

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::vessel::Vessel;

const KNOT: f64 = units::MS_PER_KNOT;
const C0: f64 = 273.15;
const BAR: f64 = 100_000.0;
const LITRE: f64 = 0.001;
/// Below this the engine counts as stopped (Hz: 300 rpm).
const RUNNING_HZ: f64 = 5.0;
/// The banks with a charge: id, name and capacity (A·h), for the time the charge lasts.
const BANKS: &[(&str, &str, f64)] = &[("house", "House", 400.0), ("thruster", "Thruster", 200.0)];
/// The engines: id, name. "main" is a single-engined boat's; port and starboard a twin's; a
/// generator's engine is one more.
pub const ENGINES: &[(&str, &str)] = &[
    ("main", "Main engine"),
    ("port", "Port engine"),
    ("starboard", "Starboard engine"),
    ("generator", "Generator"),
];
/// Groups that start switched off: a boat has them only if it's set up so.
const OFF_AT_START: &[&str] = &["twin", "generator", "banks", "numbered"];

/// What a value measures: the page picks units (metric or US) and a format from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    /// A direction, 0 to 360°.
    Bearing,
    /// An angle either side of zero (heel, rudder).
    Angle,
    Speed,
    Depth,
    Temperature,
    /// Oil and other engine pressures (bar / psi).
    Pressure,
    /// Air pressure (hPa / inHg).
    AirPressure,
    Ratio,
    Voltage,
    Current,
    Rpm,
    FlowRate,
    /// One of `choices`, by index.
    Choice,
}

/// An alarm limit, as Signal K's `meta.zones`: outside normal, the server raises a
/// notification at `notifications.<path>` (the Signal K server's zones plugin does this).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Zone {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lower: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upper: Option<f64>,
    pub state: &'static str,
    pub message: &'static str,
}

/// One slider.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Spec {
    /// Its name in commands; the Signal K path when it's sent as it is (`direct`).
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub quantity: Quantity,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
    /// How far it drifts about when wobbling, as real sensors do (gusts, a sea running).
    pub wobble: f64,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub choices: &'static [&'static str],
    /// Sent at its own path; otherwise it only feeds worked-out values.
    pub direct: bool,
}

/// The groups, in page order: id and heading. `navigation` and `ships` have no sliders of
/// their own (the boat and ships come from the map) but can be switched off too.
pub const GROUPS: &[(&str, &str)] = &[
    ("navigation", "Position and heading"),
    ("wind", "Wind"),
    ("water", "Depth and water"),
    ("motion", "Speed, log and steering"),
    ("engine", "Engine"),
    ("twin", "Twin engines (port and starboard)"),
    ("generator", "Generator"),
    ("tanks", "Tanks"),
    ("power", "Batteries and power"),
    ("banks", "More battery banks"),
    ("numbered", "Numbered, as an NMEA 2000 gateway sends them"),
    ("weather", "Weather and cabin"),
    ("ships", "AIS ships"),
];

const fn spec(
    id: &'static str,
    group: &'static str,
    label: &'static str,
    quantity: Quantity,
    range: (f64, f64, f64),
    default: f64,
    wobble: f64,
) -> Spec {
    Spec {
        id,
        group,
        label,
        quantity,
        min: range.0,
        max: range.1,
        step: range.2,
        default,
        wobble,
        choices: &[],
        direct: true,
    }
}

/// An input to worked-out values, not sent itself.
const fn input(s: Spec) -> Spec {
    Spec { direct: false, ..s }
}

const fn choice(s: Spec, choices: &'static [&'static str]) -> Spec {
    Spec { choices, ..s }
}

const DEG: f64 = PI / 180.0;
/// The wind sensor's height above the point the boat rolls about, metres.
const MASTHEAD: f64 = 14.0;
use Quantity as Q;

/// Who sends the true wind (FR-DAT-015): the instruments; the Signal K server, which works it
/// out, so none over NMEA; or nobody, and the plotter is left to work it out from the apparent.
const TRUE_WIND: &str = "wind.trueSource";
const TRUE_WIND_PATHS: [&str; 6] = [
    "environment.wind.directionTrue",
    "environment.wind.directionMagnetic",
    "environment.wind.speedOverGround",
    "environment.wind.angleTrueGround",
    "environment.wind.speedTrue",
    "environment.wind.angleTrueWater",
];

/// Every slider.
#[rustfmt::skip]
pub const SPECS: &[Spec] = &[
    // Wind: the true wind over the ground; apparent and the rest are worked out.
    input(spec("wind.directionTrue", "wind", "Wind from (true)", Q::Bearing, (0.0, TAU, DEG), 200.0 * DEG, 6.0 * DEG)),
    input(spec("wind.speed", "wind", "True wind speed", Q::Speed, (0.0, 60.0 * KNOT, 0.1 * KNOT), 12.0 * KNOT, 2.0 * KNOT)),
    // Depth and water.
    input(spec("depth", "water", "Depth below the transducer", Q::Depth, (0.0, 200.0, 0.1), 25.0, 0.3)),
    input(spec("depth.keel", "water", "Keel below the transducer", Q::Depth, (0.0, 5.0, 0.1), 1.2, 0.0)),
    input(spec("depth.transducer", "water", "Transducer below the surface", Q::Depth, (0.0, 3.0, 0.1), 0.5, 0.0)),
    spec("environment.water.temperature", "water", "Water temperature", Q::Temperature, (C0 - 2.0, C0 + 35.0, 0.1), C0 + 12.0, 0.1),
    input(spec("current.setTrue", "water", "Current flowing toward (true)", Q::Bearing, (0.0, TAU, DEG), 30.0 * DEG, 0.0)),
    input(spec("current.drift", "water", "Current speed", Q::Speed, (0.0, 8.0 * KNOT, 0.1 * KNOT), 0.6 * KNOT, 0.05 * KNOT)),
    // Motion and steering (speed through the water, log, rudder: worked out).
    input(spec("heel", "motion", "Heel (starboard side down +)", Q::Angle, (-45.0 * DEG, 45.0 * DEG, DEG), 0.0, 2.0 * DEG)),
    input(spec("pitch", "motion", "Pitch (bow up +)", Q::Angle, (-20.0 * DEG, 20.0 * DEG, DEG), 0.0, 1.0 * DEG)),
    input(spec("roll", "motion", "Rolling in waves (each way)", Q::Angle, (0.0, 20.0 * DEG, DEG), 0.0, 0.0)),
    choice(spec("steering.autopilot.state", "motion", "Autopilot", Q::Choice, (0.0, 3.0, 1.0), 0.0, 0.0), &["standby", "auto", "wind", "route"]),
    // Engine "main".
    spec("propulsion.main.revolutions", "engine", "Engine speed", Q::Rpm, (0.0, 4000.0 / 60.0, 10.0 / 60.0), 0.0, 15.0 / 60.0),
    choice(spec("propulsion.main.transmission.gear", "engine", "Gear", Q::Choice, (0.0, 2.0, 1.0), 1.0, 0.0), &["Forward", "Neutral", "Reverse"]),
    spec("propulsion.main.temperature", "engine", "Engine temperature", Q::Temperature, (C0, C0 + 130.0, 0.5), C0 + 82.0, 0.4),
    spec("propulsion.main.oilPressure", "engine", "Oil pressure", Q::Pressure, (0.0, 7.0 * BAR, 0.05 * BAR), 3.5 * BAR, 0.05 * BAR),
    spec("propulsion.main.oilTemperature", "engine", "Oil temperature", Q::Temperature, (C0, C0 + 150.0, 0.5), C0 + 90.0, 0.3),
    spec("propulsion.main.exhaustTemperature", "engine", "Exhaust temperature", Q::Temperature, (C0, C0 + 700.0, 1.0), C0 + 300.0, 4.0),
    spec("propulsion.main.alternatorVoltage", "engine", "Alternator voltage", Q::Voltage, (0.0, 16.0, 0.05), 14.2, 0.03),
    spec("propulsion.main.fuel.rate", "engine", "Fuel use", Q::FlowRate, (0.0, 40.0 * LITRE / 3600.0, 0.1 * LITRE / 3600.0), 3.5 * LITRE / 3600.0, 0.2 * LITRE / 3600.0),
    spec("propulsion.main.engineLoad", "engine", "Engine load", Q::Ratio, (0.0, 1.0, 0.01), 0.45, 0.03),
    // Twin engines, port and starboard (FR-SIM-004: several engines). Off until
    // switched on; a twin-engined boat switches "Engine" off.
    spec("propulsion.port.revolutions", "twin", "Port engine speed", Q::Rpm, (0.0, 4000.0 / 60.0, 10.0 / 60.0), 0.0, 15.0 / 60.0),
    choice(spec("propulsion.port.transmission.gear", "twin", "Port engine gear", Q::Choice, (0.0, 2.0, 1.0), 1.0, 0.0), &["Forward", "Neutral", "Reverse"]),
    spec("propulsion.port.temperature", "twin", "Port engine temperature", Q::Temperature, (C0, C0 + 130.0, 0.5), C0 + 82.0, 0.4),
    spec("propulsion.port.oilPressure", "twin", "Port engine oil pressure", Q::Pressure, (0.0, 7.0 * BAR, 0.05 * BAR), 3.5 * BAR, 0.05 * BAR),
    spec("propulsion.port.alternatorVoltage", "twin", "Port engine alternator", Q::Voltage, (0.0, 16.0, 0.05), 14.2, 0.03),
    spec("propulsion.port.fuel.rate", "twin", "Port engine fuel use", Q::FlowRate, (0.0, 40.0 * LITRE / 3600.0, 0.1 * LITRE / 3600.0), 3.5 * LITRE / 3600.0, 0.2 * LITRE / 3600.0),
    spec("propulsion.port.engineLoad", "twin", "Port engine load", Q::Ratio, (0.0, 1.0, 0.01), 0.45, 0.03),
    spec("propulsion.starboard.revolutions", "twin", "Starboard engine speed", Q::Rpm, (0.0, 4000.0 / 60.0, 10.0 / 60.0), 0.0, 15.0 / 60.0),
    choice(spec("propulsion.starboard.transmission.gear", "twin", "Starboard engine gear", Q::Choice, (0.0, 2.0, 1.0), 1.0, 0.0), &["Forward", "Neutral", "Reverse"]),
    spec("propulsion.starboard.temperature", "twin", "Starboard engine temperature", Q::Temperature, (C0, C0 + 130.0, 0.5), C0 + 82.0, 0.4),
    spec("propulsion.starboard.oilPressure", "twin", "Starboard engine oil pressure", Q::Pressure, (0.0, 7.0 * BAR, 0.05 * BAR), 3.5 * BAR, 0.05 * BAR),
    spec("propulsion.starboard.alternatorVoltage", "twin", "Starboard engine alternator", Q::Voltage, (0.0, 16.0, 0.05), 14.2, 0.03),
    spec("propulsion.starboard.fuel.rate", "twin", "Starboard engine fuel use", Q::FlowRate, (0.0, 40.0 * LITRE / 3600.0, 0.1 * LITRE / 3600.0), 3.5 * LITRE / 3600.0, 0.2 * LITRE / 3600.0),
    spec("propulsion.starboard.engineLoad", "twin", "Starboard engine load", Q::Ratio, (0.0, 1.0, 0.01), 0.45, 0.03),
    // A generator: its engine (as gateways send a genset's engine: one more under propulsion),
    // its AC output and its start battery. Off until switched on.
    spec("propulsion.generator.revolutions", "generator", "Generator speed", Q::Rpm, (0.0, 3600.0 / 60.0, 10.0 / 60.0), 0.0, 15.0 / 60.0),
    spec("propulsion.generator.temperature", "generator", "Generator temperature", Q::Temperature, (C0, C0 + 130.0, 0.5), C0 + 82.0, 0.4),
    spec("propulsion.generator.oilPressure", "generator", "Generator oil pressure", Q::Pressure, (0.0, 7.0 * BAR, 0.05 * BAR), 3.5 * BAR, 0.05 * BAR),
    spec("propulsion.generator.fuel.rate", "generator", "Generator fuel use", Q::FlowRate, (0.0, 40.0 * LITRE / 3600.0, 0.1 * LITRE / 3600.0), 3.5 * LITRE / 3600.0, 0.2 * LITRE / 3600.0),
    spec("propulsion.generator.engineLoad", "generator", "Generator load", Q::Ratio, (0.0, 1.0, 0.01), 0.45, 0.03),
    spec("electrical.ac.generator.phase.single.current", "generator", "Generator output current", Q::Current, (0.0, 60.0, 0.1), 12.0, 0.5),
    spec("electrical.batteries.generator.voltage", "generator", "Generator battery voltage", Q::Voltage, (10.0, 15.0, 0.01), 12.9, 0.01),
    // Tanks: levels (capacity, volume, name and type are sent with them, from TANKS).
    spec("tanks.fuel.0.currentLevel", "tanks", "Diesel", Q::Ratio, (0.0, 1.0, 0.01), 0.72, 0.004),
    spec("tanks.freshWater.0.currentLevel", "tanks", "Fresh water", Q::Ratio, (0.0, 1.0, 0.01), 0.55, 0.004),
    spec("tanks.wasteWater.0.currentLevel", "tanks", "Gray water", Q::Ratio, (0.0, 1.0, 0.01), 0.2, 0.0),
    spec("tanks.blackWater.0.currentLevel", "tanks", "Holding tank", Q::Ratio, (0.0, 1.0, 0.01), 0.35, 0.0),
    spec("tanks.gas.0.currentLevel", "tanks", "Propane", Q::Ratio, (0.0, 1.0, 0.01), 0.8, 0.0),
    // Batteries and power.
    spec("electrical.batteries.house.voltage", "power", "House battery voltage", Q::Voltage, (10.0, 15.0, 0.01), 12.8, 0.02),
    spec("electrical.batteries.house.current", "power", "House battery current (charging +)", Q::Current, (-150.0, 150.0, 0.1), -6.5, 0.8),
    spec("electrical.batteries.house.capacity.stateOfCharge", "power", "House battery charge", Q::Ratio, (0.0, 1.0, 0.01), 0.86, 0.0),
    spec("electrical.batteries.house.temperature", "power", "House battery temperature", Q::Temperature, (C0 - 10.0, C0 + 60.0, 0.5), C0 + 20.0, 0.1),
    spec("electrical.batteries.start.voltage", "power", "Engine battery voltage", Q::Voltage, (10.0, 15.0, 0.01), 12.7, 0.01),
    spec("electrical.solar.main.current", "power", "Solar charging", Q::Current, (0.0, 40.0, 0.1), 4.2, 0.4),
    spec("electrical.ac.shore.phase.single.lineNeutralVoltage", "power", "Shore power voltage", Q::Voltage, (0.0, 250.0, 1.0), 0.0, 0.0),
    spec("electrical.ac.shore.phase.single.current", "power", "Shore power current", Q::Current, (0.0, 50.0, 0.1), 0.0, 0.2),
    // More battery banks: the bow thruster's and windlass's, off until switched on.
    spec("electrical.batteries.thruster.voltage", "banks", "Thruster battery voltage", Q::Voltage, (10.0, 15.0, 0.01), 12.9, 0.01),
    spec("electrical.batteries.thruster.current", "banks", "Thruster battery current (charging +)", Q::Current, (-400.0, 100.0, 0.1), 0.0, 0.2),
    spec("electrical.batteries.thruster.capacity.stateOfCharge", "banks", "Thruster battery charge", Q::Ratio, (0.0, 1.0, 0.01), 0.95, 0.0),
    // Numbered, as an NMEA 2000 gateway sends instances: a second fuel and
    // fresh water tank, battery banks 0 and 1, and a second engine, all with no names of their
    // own, to see how the plotter names them ("Battery 1", "Engine 2", "Fuel 2"). Off at first.
    spec("tanks.fuel.1.currentLevel", "numbered", "Fuel tank #1", Q::Ratio, (0.0, 1.0, 0.01), 0.4, 0.004),
    spec("tanks.freshWater.1.currentLevel", "numbered", "Fresh water tank #1", Q::Ratio, (0.0, 1.0, 0.01), 0.8, 0.0),
    spec("electrical.batteries.0.voltage", "numbered", "Battery #0 voltage", Q::Voltage, (10.0, 15.0, 0.01), 12.7, 0.02),
    spec("electrical.batteries.0.current", "numbered", "Battery #0 current (charging +)", Q::Current, (-150.0, 150.0, 0.1), -3.2, 0.5),
    spec("electrical.batteries.0.capacity.stateOfCharge", "numbered", "Battery #0 charge", Q::Ratio, (0.0, 1.0, 0.01), 0.78, 0.0),
    spec("electrical.batteries.1.voltage", "numbered", "Battery #1 voltage", Q::Voltage, (10.0, 15.0, 0.01), 12.9, 0.01),
    spec("electrical.batteries.1.current", "numbered", "Battery #1 current (charging +)", Q::Current, (-150.0, 150.0, 0.1), 1.5, 0.2),
    spec("electrical.batteries.1.capacity.stateOfCharge", "numbered", "Battery #1 charge", Q::Ratio, (0.0, 1.0, 0.01), 0.93, 0.0),
    spec("propulsion.1.revolutions", "numbered", "Engine #1 speed", Q::Rpm, (0.0, 4000.0 / 60.0, 10.0 / 60.0), 1500.0 / 60.0, 15.0 / 60.0),
    spec("propulsion.1.temperature", "numbered", "Engine #1 temperature", Q::Temperature, (C0, C0 + 130.0, 0.5), C0 + 80.0, 0.4),
    spec("propulsion.1.oilPressure", "numbered", "Engine #1 oil pressure", Q::Pressure, (0.0, 7.0 * BAR, 0.05 * BAR), 3.4 * BAR, 0.05 * BAR),
    // Weather and cabin.
    spec("environment.outside.temperature", "weather", "Air temperature", Q::Temperature, (C0 - 30.0, C0 + 50.0, 0.1), C0 + 14.0, 0.1),
    spec("environment.outside.pressure", "weather", "Air pressure", Q::AirPressure, (94_000.0, 106_000.0, 10.0), 101_300.0, 3.0),
    spec("environment.outside.relativeHumidity", "weather", "Air humidity", Q::Ratio, (0.0, 1.0, 0.01), 0.72, 0.01),
    spec("environment.inside.temperature", "weather", "Cabin temperature", Q::Temperature, (C0 - 10.0, C0 + 45.0, 0.1), C0 + 20.0, 0.05),
    spec("environment.inside.relativeHumidity", "weather", "Cabin humidity", Q::Ratio, (0.0, 1.0, 0.01), 0.6, 0.005),
    spec("environment.inside.engineRoom.temperature", "weather", "Engine room temperature", Q::Temperature, (C0 - 10.0, C0 + 80.0, 0.5), C0 + 30.0, 0.1),
    spec("environment.inside.refrigerator.temperature", "weather", "Fridge", Q::Temperature, (C0 - 20.0, C0 + 25.0, 0.5), C0 + 4.0, 0.1),
    spec("environment.inside.freezer.temperature", "weather", "Freezer", Q::Temperature, (C0 - 30.0, C0 + 10.0, 0.5), C0 - 18.0, 0.1),
    // Last, though it's shown with the wind: each slider's wobble comes from its place here.
    choice(input(spec(TRUE_WIND, "wind", "True wind", Q::Choice, (0.0, 2.0, 1.0), 0.0, 0.0)), &["From instruments", "From Signal K", "Not sent"]),
];

/// The ways chartsim sends data (FR-SIM-002, FR-SIM-003, FR-SIM-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Signalk,
    Nmea0183,
    Nmea2000,
}

/// The groups NMEA 2000 carries (n2k_out.rs): all but the alarms, whose PGNs no plotter reads
/// alike.
pub const GROUPS_2000: &[&str] = &[
    "navigation",
    "wind",
    "water",
    "motion",
    "engine",
    "twin",
    "generator",
    "tanks",
    "power",
    "banks",
    "numbered",
    "weather",
    "ships",
];

/// Which NMEA 0183 sentences carry each group: every group can go out over both Signal K and
/// NMEA 0183; where NMEA 0183 has no sentence for something, the page says it isn't available. `alarms` is the Alarms card's.
pub const GROUP_0183: &[(&str, &str)] = &[
    (
        "navigation",
        "RMC, GGA, GLL, VTG, GSA, GSV, ZDA, HDT, HDG, ROT",
    ),
    ("wind", "MWV, MWD"),
    ("water", "DPT, DBT, MTW, VDR"),
    ("motion", "VHW, VLW, RSA, XDR"),
    ("engine", "RPM, XDR"),
    ("twin", "RPM, XDR"),
    ("generator", "RPM, XDR"),
    ("banks", "XDR"),
    ("tanks", "XDR"),
    ("power", "XDR"),
    ("weather", "MDA, XDR"),
    ("alarms", "ALR"),
    ("ships", "AIVDM"),
];

/// Each slider's NMEA 0183 sentences; a slider not here has none ("not available"). XDR is
/// the generic transducer sentence: its names (ENGINE#0, FUEL#0...) aren't standardized, so
/// a receiver may not know them all.
pub const SPEC_0183: &[(&str, &str)] = &[
    ("wind.directionTrue", "MWV, MWD"),
    ("wind.speed", "MWV, MWD"),
    ("depth", "DPT, DBT"),
    ("depth.keel", "DPT"),
    ("environment.water.temperature", "MTW, MDA"),
    ("current.setTrue", "VDR"),
    ("current.drift", "VDR"),
    ("heel", "XDR"),
    ("pitch", "XDR"),
    ("propulsion.main.revolutions", "RPM"),
    ("propulsion.main.temperature", "XDR"),
    ("propulsion.main.oilPressure", "XDR"),
    ("propulsion.main.oilTemperature", "XDR"),
    ("propulsion.main.exhaustTemperature", "XDR"),
    ("propulsion.main.alternatorVoltage", "XDR"),
    ("tanks.fuel.0.currentLevel", "XDR"),
    ("tanks.freshWater.0.currentLevel", "XDR"),
    ("tanks.wasteWater.0.currentLevel", "XDR"),
    ("tanks.blackWater.0.currentLevel", "XDR"),
    ("tanks.gas.0.currentLevel", "XDR"),
    ("electrical.batteries.house.voltage", "XDR"),
    ("electrical.batteries.house.current", "XDR"),
    ("electrical.batteries.house.temperature", "XDR"),
    ("electrical.batteries.start.voltage", "XDR"),
    ("electrical.solar.main.current", "XDR"),
    ("electrical.ac.shore.phase.single.lineNeutralVoltage", "XDR"),
    ("electrical.ac.shore.phase.single.current", "XDR"),
    ("environment.outside.temperature", "MDA"),
    ("environment.outside.pressure", "MDA"),
    ("environment.outside.relativeHumidity", "MDA"),
    ("environment.inside.temperature", "XDR"),
    ("environment.inside.relativeHumidity", "XDR"),
    ("environment.inside.engineRoom.temperature", "XDR"),
    ("environment.inside.refrigerator.temperature", "XDR"),
    ("environment.inside.freezer.temperature", "XDR"),
];

/// The group a Signal K path of ours belongs to, for switching it off.
pub fn group_of(path: &str) -> &'static str {
    let starts = |p: &str| path.starts_with(p);
    if starts("notifications.") {
        "alarms"
    } else if starts("environment.wind.") {
        "wind"
    } else if starts("environment.depth.")
        || starts("environment.water.")
        || starts("environment.current")
    {
        "water"
    } else if starts("navigation.speedThroughWater")
        || starts("navigation.log")
        || starts("navigation.trip.")
        || starts("navigation.attitude")
        || starts("steering.")
    {
        "motion"
    } else if starts("propulsion.port.") || starts("propulsion.starboard.") {
        "twin"
    } else if starts("propulsion.generator.")
        || starts("electrical.ac.generator.")
        || starts("electrical.batteries.generator.")
    {
        "generator"
    } else if starts("electrical.batteries.thruster.") {
        "banks"
    } else if starts("tanks.fuel.1.")
        || starts("tanks.freshWater.1.")
        || starts("electrical.batteries.0.")
        || starts("electrical.batteries.1.")
        || starts("propulsion.1.")
    {
        "numbered"
    } else if starts("propulsion.") {
        "engine"
    } else if starts("tanks.") {
        "tanks"
    } else if starts("electrical.") {
        "power"
    } else if starts("environment.outside.") || starts("environment.inside.") {
        "weather"
    } else {
        "navigation"
    }
}

/// Each tank: its Signal K place, name, type and capacity (m³).
const TANKS: &[(&str, &str, &str, f64)] = &[
    ("tanks.fuel.0", "Diesel", "diesel", 150.0 * LITRE),
    (
        "tanks.freshWater.0",
        "Fresh water",
        "fresh water",
        300.0 * LITRE,
    ),
    (
        "tanks.wasteWater.0",
        "Gray water",
        "greywater",
        60.0 * LITRE,
    ),
    (
        "tanks.blackWater.0",
        "Holding tank",
        "blackwater",
        80.0 * LITRE,
    ),
    ("tanks.gas.0", "Propane", "lpg", 18.0 * LITRE),
];

const fn below(limit: f64, state: &'static str, message: &'static str) -> Zone {
    Zone {
        lower: None,
        upper: Some(limit),
        state,
        message,
    }
}
const fn above(limit: f64, state: &'static str, message: &'static str) -> Zone {
    Zone {
        lower: Some(limit),
        upper: None,
        state,
        message,
    }
}

/// Alarm limits by the path they watch (worked-out paths too). `true`: only while the engine
/// runs (a stopped engine has no oil pressure, and that's fine).
#[rustfmt::skip]
pub const ZONES: &[(&str, bool, &[Zone])] = &[
    ("environment.depth.belowKeel", false, &[
        below(1.0, "alarm", "Very shallow water"),
        below(3.0, "warn", "Shallow water"),
    ]),
    ("propulsion.main.temperature", true, &[
        above(C0 + 103.0, "alarm", "Engine overheating"),
        above(C0 + 95.0, "warn", "Engine running hot"),
    ]),
    ("propulsion.main.oilPressure", true, &[below(1.0 * BAR, "alarm", "Low oil pressure")]),
    ("propulsion.main.alternatorVoltage", true, &[below(13.0, "warn", "Alternator not charging")]),
    ("tanks.fuel.0.currentLevel", false, &[below(0.15, "warn", "Diesel low")]),
    ("tanks.freshWater.0.currentLevel", false, &[below(0.1, "warn", "Fresh water low")]),
    ("tanks.wasteWater.0.currentLevel", false, &[above(0.9, "warn", "Gray water tank nearly full")]),
    ("tanks.blackWater.0.currentLevel", false, &[above(0.85, "warn", "Holding tank nearly full")]),
    ("tanks.gas.0.currentLevel", false, &[below(0.1, "warn", "Propane low")]),
    ("electrical.batteries.house.voltage", false, &[
        below(11.5, "alarm", "House battery flat"),
        below(11.9, "warn", "House battery low"),
    ]),
    ("electrical.batteries.house.capacity.stateOfCharge", false, &[below(0.3, "warn", "House battery charge low")]),
    ("environment.inside.refrigerator.temperature", false, &[above(C0 + 8.0, "warn", "Fridge warm")]),
    ("environment.inside.freezer.temperature", false, &[above(C0 - 8.0, "warn", "Freezer warm")]),
];

/// Signal K's standard alarms someone raises by hand (`notifications.<name>`), with the
/// page's label.
pub const ALARMS: &[(&str, &str)] = &[
    ("mob", "Person overboard"),
    ("fire", "Fire"),
    ("flooding", "Flooding"),
    ("sinking", "Sinking"),
    ("collision", "Collision"),
    ("grounding", "Grounding"),
    ("listing", "Listing"),
    ("adrift", "Adrift"),
    ("piracy", "Piracy"),
    ("abandon", "Abandon ship"),
];

/// A scene in one click: values to set, and the boat's speed if it changes.
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub sog_knots: Option<f64>,
    pub values: &'static [(&'static str, f64)],
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "motoring",
        label: "Motoring",
        sog_knots: Some(6.0),
        values: &[
            ("propulsion.main.revolutions", 2200.0 / 60.0),
            ("propulsion.main.transmission.gear", 0.0),
            ("propulsion.main.temperature", C0 + 82.0),
            ("propulsion.main.oilPressure", 3.5 * BAR),
            ("propulsion.main.alternatorVoltage", 14.2),
            ("propulsion.main.fuel.rate", 4.0 * LITRE / 3600.0),
            ("propulsion.main.engineLoad", 0.5),
            ("electrical.batteries.house.voltage", 13.6),
            ("electrical.batteries.house.current", 18.0),
            ("steering.autopilot.state", 1.0),
            ("heel", 0.0),
        ],
    },
    Preset {
        id: "sailing",
        label: "Sailing",
        sog_knots: Some(6.5),
        values: &[
            ("propulsion.main.revolutions", 0.0),
            ("propulsion.main.transmission.gear", 1.0),
            ("wind.speed", 15.0 * KNOT),
            ("heel", 15.0 * DEG),
            ("electrical.batteries.house.voltage", 12.7),
            ("electrical.batteries.house.current", -5.0),
            ("steering.autopilot.state", 2.0),
        ],
    },
    Preset {
        id: "anchored",
        label: "At anchor",
        sog_knots: Some(0.0),
        values: &[
            ("propulsion.main.revolutions", 0.0),
            ("propulsion.main.transmission.gear", 1.0),
            ("heel", 0.0),
            ("depth", 8.0),
            ("electrical.batteries.house.voltage", 12.6),
            ("electrical.batteries.house.current", -3.0),
            ("steering.autopilot.state", 0.0),
        ],
    },
    Preset {
        id: "twin_motoring",
        label: "Twin engines motoring",
        sog_knots: Some(7.0),
        values: &[
            ("propulsion.port.revolutions", 2100.0 / 60.0),
            ("propulsion.starboard.revolutions", 2150.0 / 60.0),
            ("propulsion.port.transmission.gear", 0.0),
            ("propulsion.starboard.transmission.gear", 0.0),
            ("propulsion.main.revolutions", 0.0),
        ],
    },
    Preset {
        id: "generator",
        label: "Generator running",
        sog_knots: None,
        values: &[
            ("propulsion.generator.revolutions", 1800.0 / 60.0),
            ("propulsion.generator.engineLoad", 0.4),
            ("electrical.ac.generator.phase.single.current", 15.0),
            ("electrical.batteries.house.current", 25.0),
        ],
    },
    Preset {
        id: "overheating",
        label: "Engine overheating",
        sog_knots: Some(6.0),
        values: &[
            ("propulsion.main.revolutions", 2200.0 / 60.0),
            ("propulsion.main.transmission.gear", 0.0),
            ("propulsion.main.temperature", C0 + 106.0),
            ("propulsion.main.oilPressure", 2.8 * BAR),
        ],
    },
    Preset {
        id: "low_oil",
        label: "Low oil pressure",
        sog_knots: Some(5.0),
        values: &[
            ("propulsion.main.revolutions", 1800.0 / 60.0),
            ("propulsion.main.transmission.gear", 0.0),
            ("propulsion.main.oilPressure", 0.6 * BAR),
        ],
    },
    Preset {
        id: "low_fuel",
        label: "Low fuel",
        sog_knots: None,
        values: &[("tanks.fuel.0.currentLevel", 0.08)],
    },
    Preset {
        id: "flat_battery",
        label: "Flat battery",
        sog_knots: None,
        values: &[
            ("electrical.batteries.house.voltage", 11.3),
            ("electrical.batteries.house.capacity.stateOfCharge", 0.1),
            ("electrical.batteries.house.current", -15.0),
        ],
    },
    Preset {
        id: "shallow",
        label: "Shallow water",
        sog_knots: None,
        values: &[("depth", 3.2)],
    },
    Preset {
        id: "normal",
        label: "All normal",
        sog_knots: None,
        values: &[],
    },
];

/// A notification's current state, as Signal K sends it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Notice {
    pub state: &'static str,
    pub message: String,
}

/// What the page lists: the specs and the presets' names (sent once, `GET /instruments`).
#[derive(Serialize)]
pub struct Catalog {
    pub groups: Vec<Group>,
    pub specs: &'static [Spec],
    pub presets: Vec<(&'static str, &'static str)>,
    pub alarms: &'static [(&'static str, &'static str)],
    pub zones: Vec<(&'static str, &'static [Zone])>,
    /// Sentences by group and by slider (none: not available in NMEA 0183).
    pub group_nmea0183: &'static [(&'static str, &'static str)],
    pub nmea0183: &'static [(&'static str, &'static str)],
    /// Groups NMEA 2000 carries.
    pub group_nmea2000: &'static [&'static str],
}

#[derive(Serialize)]
pub struct Group {
    pub id: &'static str,
    pub label: &'static str,
}

pub fn catalog() -> Catalog {
    Catalog {
        groups: GROUPS
            .iter()
            .map(|&(id, label)| Group { id, label })
            .collect(),
        specs: SPECS,
        presets: PRESETS.iter().map(|p| (p.id, p.label)).collect(),
        alarms: ALARMS,
        zones: ZONES.iter().map(|&(p, _, z)| (p, z)).collect(),
        group_nmea0183: GROUP_0183,
        nmea0183: SPEC_0183,
        group_nmea2000: GROUPS_2000,
    }
}

/// Commands from the page (or a script, `POST /command`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    /// `{"cmd":"set_instrument","id":"depth","value":4.5}`, in SI units; and/or wobble.
    SetInstrument {
        id: String,
        value: Option<f64>,
        wobble: Option<bool>,
    },
    /// Stop (or start again) sending a whole group over one protocol (both without one), as
    /// if its sensors were unplugged from that network:
    /// `{"cmd":"set_group","group":"engine","protocol":"nmea0183","on":false}`.
    SetGroup {
        group: String,
        on: bool,
        #[serde(default)]
        protocol: Option<Protocol>,
    },
    /// Stop (or start again) sending anything over one protocol, whatever its groups say:
    /// `{"cmd":"set_protocol","protocol":"signalk","on":false}`. The groups' own switches are
    /// kept for when it's on again.
    SetProtocol {
        protocol: Protocol,
        on: bool,
    },
    Preset {
        name: String,
    },
    /// Raise or clear one of [`ALARMS`]: `{"cmd":"alarm","name":"mob","on":true}`.
    Alarm {
        name: String,
        on: bool,
    },
}

/// The sliders' values and what builds up over time (engine hours, the log).
#[derive(Debug, Clone)]
pub struct Instruments {
    values: Vec<f64>,
    wobbling: Vec<bool>,
    /// Groups switched off, per protocol.
    off_signalk: Vec<&'static str>,
    off_nmea0183: Vec<&'static str>,
    off_nmea2000: Vec<&'static str>,
    /// Protocols switched off as a whole (the page's "Sending" row).
    protocols_off: Vec<Protocol>,
    /// Seconds since start, for the wobble.
    clock: f64,
    /// Each engine's hours (ENGINES' order).
    run_time_s: [f64; 4],
    log_m: f64,
    trip_m: f64,
    /// Raised by hand (by name) and by zones (by path).
    alarms: BTreeMap<String, Notice>,
    /// Everything last worked out for our boat, and what of it went out over Signal K.
    last_readings: Vec<(String, Value)>,
    last_sent: Vec<(String, Value)>,
}

impl Default for Instruments {
    fn default() -> Self {
        Instruments {
            values: SPECS.iter().map(|s| s.default).collect(),
            wobbling: SPECS.iter().map(|s| s.wobble > 0.0).collect(),
            off_signalk: OFF_AT_START.to_vec(),
            off_nmea0183: OFF_AT_START.to_vec(),
            off_nmea2000: OFF_AT_START.to_vec(),
            protocols_off: Vec::new(),
            clock: 0.0,
            run_time_s: [
                1234.5 * 3600.0,
                812.3 * 3600.0,
                815.9 * 3600.0,
                402.1 * 3600.0,
            ],
            log_m: 12_345.6 * units::METRES_PER_NM,
            trip_m: 0.0,
            alarms: BTreeMap::new(),
            last_readings: Vec::new(),
            last_sent: Vec::new(),
        }
    }
}

fn index(id: &str) -> Option<usize> {
    SPECS.iter().position(|s| s.id == id)
}

/// The boat's state the worked-out values need.
#[derive(Debug, Clone, Copy)]
pub struct Boat {
    pub vessel: Vessel,
    pub variation_deg: f64,
}

/// The current and the boat's motion as vectors (east, north) in m/s.
fn vector(toward: f64, speed: f64) -> (f64, f64) {
    (speed * toward.sin(), speed * toward.cos())
}

/// Direction a vector points, 0..2π, and its length.
fn polar((e, n): (f64, f64)) -> (f64, f64) {
    (e.atan2(n).rem_euclid(TAU), e.hypot(n))
}

/// -π..π: an angle relative to the bow, starboard positive.
fn relative(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

impl Instruments {
    pub fn apply(&mut self, command: Command) -> Option<f64> {
        match command {
            Command::SetInstrument { id, value, wobble } => {
                if let Some(i) = index(&id) {
                    if let Some(v) = value.filter(|v| v.is_finite()) {
                        self.values[i] = v.clamp(SPECS[i].min, SPECS[i].max);
                    }
                    if let Some(w) = wobble {
                        self.wobbling[i] = w && SPECS[i].wobble > 0.0;
                    }
                }
                None
            }
            Command::SetGroup {
                group,
                on,
                protocol,
            } => {
                let known = GROUPS.iter().map(|(g, _)| *g).chain(["alarms"]);
                if let Some(g) = known.into_iter().find(|g| *g == group) {
                    let protocols = match protocol {
                        Some(p) => vec![p],
                        None => vec![Protocol::Signalk, Protocol::Nmea0183, Protocol::Nmea2000],
                    };
                    for p in protocols {
                        let off = match p {
                            Protocol::Signalk => &mut self.off_signalk,
                            Protocol::Nmea0183 => &mut self.off_nmea0183,
                            Protocol::Nmea2000 => &mut self.off_nmea2000,
                        };
                        off.retain(|o| *o != g);
                        if !on {
                            off.push(g);
                        }
                    }
                }
                None
            }
            Command::SetProtocol { protocol, on } => {
                self.protocols_off.retain(|p| *p != protocol);
                if !on {
                    self.protocols_off.push(protocol);
                }
                None
            }
            Command::Preset { name } => {
                let preset = PRESETS.iter().find(|p| p.id == name)?;
                if preset.id == "normal" {
                    let alarms = std::mem::take(&mut self.alarms);
                    *self = Instruments {
                        run_time_s: self.run_time_s,
                        log_m: self.log_m,
                        trip_m: self.trip_m,
                        clock: self.clock,
                        off_signalk: std::mem::take(&mut self.off_signalk),
                        off_nmea0183: std::mem::take(&mut self.off_nmea0183),
                        off_nmea2000: std::mem::take(&mut self.off_nmea2000),
                        protocols_off: std::mem::take(&mut self.protocols_off),
                        // Kept, so the next deltas clear them (state "normal").
                        alarms,
                        ..Instruments::default()
                    };
                }
                for &(id, v) in preset.values {
                    if let Some(i) = index(id) {
                        self.values[i] = v;
                    }
                }
                preset.sog_knots
            }
            Command::Alarm { name, on } => {
                if let Some(&(n, label)) = ALARMS.iter().find(|(n, _)| *n == name) {
                    let state = if on { "emergency" } else { "normal" };
                    self.alarms.insert(
                        n.to_string(),
                        Notice {
                            state,
                            message: label.to_string(),
                        },
                    );
                }
                None
            }
        }
    }

    /// Time passes: wobble, engine hours, the log.
    pub fn step(&mut self, dt_s: f64, boat: &Boat) {
        self.clock += dt_s;
        for (i, &(id, _)) in ENGINES.iter().enumerate() {
            if self.engine_running(id) {
                self.run_time_s[i] += dt_s;
            }
        }
        let through_water = self.through_water(boat).1;
        self.log_m += through_water * dt_s;
        self.trip_m += through_water * dt_s;
    }

    /// Whether a group goes out over `protocol` (neither switched off on the page).
    pub fn sends(&self, protocol: Protocol, group: &str) -> bool {
        if self.protocols_off.contains(&protocol) {
            return false;
        }
        let off = match protocol {
            Protocol::Signalk => &self.off_signalk,
            Protocol::Nmea0183 => &self.off_nmea0183,
            Protocol::Nmea2000 => &self.off_nmea2000,
        };
        !off.contains(&group)
    }

    /// What of `readings` the instruments send: without the true wind, where that's the Signal K
    /// server's or nobody's.
    pub fn measured(&self, readings: &[(String, Value)]) -> Vec<(String, Value)> {
        let all = self.value(TRUE_WIND) < 0.5;
        readings
            .iter()
            .filter(|(p, _)| all || !TRUE_WIND_PATHS.contains(&p.as_str()))
            .cloned()
            .collect()
    }

    /// Whether the Signal K server gives `path` as worked out by its derived-data plugin.
    pub fn derived(&self, path: &str) -> bool {
        self.value(TRUE_WIND).round() == 1.0 && TRUE_WIND_PATHS.contains(&path)
    }

    /// What of `readings` goes out over Signal K, kept for the page.
    pub fn signalk_values(&mut self, readings: &[(String, Value)]) -> Vec<(String, Value)> {
        let nobody = self.value(TRUE_WIND) > 1.5;
        let sent: Vec<(String, Value)> = readings
            .iter()
            .filter(|(p, _)| self.sends(Protocol::Signalk, group_of(p)))
            .filter(|(p, _)| !(nobody && TRUE_WIND_PATHS.contains(&p.as_str())))
            .cloned()
            .collect();
        self.last_sent.clone_from(&sent);
        sent
    }

    /// A slider's value now, with its wobble: a smooth drift (a few sine waves at odd
    /// periods), not jitter.
    fn value(&self, id: &str) -> f64 {
        let Some(i) = index(id) else { return 0.0 };
        let s = &SPECS[i];
        let mut v = self.values[i];
        if self.wobbling[i] {
            let t = self.clock;
            let k = i as f64;
            let w = 0.6 * (0.71 * t + 1.3 * k).sin()
                + 0.3 * (1.93 * t + 2.1 * k).sin()
                + 0.1 * (5.3 * t + k).sin();
            v += s.wobble * w;
        }
        if s.quantity == Q::Bearing {
            v.rem_euclid(TAU)
        } else {
            v.clamp(s.min, s.max)
        }
    }

    /// The boat rolling in waves: the roll now (starboard side down +), and the masthead's speed
    /// to starboard with it (m/s), which the wind sensor up there feels as wind. Mostly one
    /// period, 4 seconds, and a slower one, so no two rolls are the same.
    fn rolling(&self) -> (f64, f64) {
        let swing = self.value("roll");
        let (fast, slow) = (TAU / 4.0, TAU / 6.7);
        let t = self.clock;
        let roll = swing * (0.75 * (fast * t).sin() + 0.25 * (slow * t).sin());
        let rate = swing * (0.75 * fast * (fast * t).cos() + 0.25 * slow * (slow * t).cos());
        (roll, rate * MASTHEAD)
    }

    /// Whether the main engine runs (its alarms only count then).
    fn running(&self) -> bool {
        self.engine_running("main")
    }

    fn engine_running(&self, id: &str) -> bool {
        self.value(&format!("propulsion.{id}.revolutions")) >= RUNNING_HZ
    }

    /// Whether the boat is under power: any engine sent turning the propeller.
    fn motoring(&self) -> bool {
        ["main", "port", "starboard"].iter().any(|id| {
            self.engine_running(id)
                && self.sends(Protocol::Signalk, group_of(&format!("propulsion.{id}.")))
        })
    }

    /// The boat through the water: direction and speed (m/s). The boat's course over ground
    /// is its heading (chartsim's boat has no leeway), less the current.
    fn through_water(&self, boat: &Boat) -> (f64, f64) {
        let v = &boat.vessel;
        let (ge, gn) = vector(v.heading_deg.to_radians(), v.sog_knots * KNOT);
        let (ce, cn) = self.current();
        polar((ge - ce, gn - cn))
    }

    fn current(&self) -> (f64, f64) {
        vector(self.value("current.setTrue"), self.value("current.drift"))
    }

    /// Everything worked out for our own boat now, as Signal K paths and values in SI units,
    /// whatever is switched off (each protocol picks its groups from it). Alarms from zones
    /// are updated here.
    pub fn values(&mut self, boat: &Boat) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = Vec::new();
        let mut put = |path: &str, value: Value| out.push((path.to_string(), value));
        let v = &boat.vessel;
        let heading = v.heading_deg.to_radians();
        let variation = boat.variation_deg.to_radians();

        {
            put(
                "navigation.position",
                json!({"latitude": v.lat, "longitude": v.lon}),
            );
            put("navigation.courseOverGroundTrue", json!(heading));
            put("navigation.speedOverGround", json!(v.sog_knots * KNOT));
            put("navigation.headingTrue", json!(heading));
            put(
                "navigation.headingMagnetic",
                json!((heading - variation).rem_euclid(TAU)),
            );
            put("navigation.magneticVariation", json!(variation));
            put(
                "navigation.rateOfTurn",
                json!(v.rate_of_turn_dps.to_radians()),
            );
            let state = if v.sog_knots < 0.3 {
                "anchored"
            } else if self.motoring() {
                "motoring"
            } else {
                "sailing"
            };
            put("navigation.state", json!(state));
        }

        // Every slider sent as it is.
        for (i, s) in SPECS.iter().enumerate() {
            if !s.direct {
                continue;
            }
            let value = self.value(s.id);
            let value = if s.quantity == Q::Choice {
                let n = (self.values[i].round() as usize).min(s.choices.len().saturating_sub(1));
                json!(s.choices.get(n).copied().unwrap_or_default())
            } else {
                json!(value)
            };
            put(s.id, value);
        }

        {
            // Air over the ground, toward where the wind blows.
            let from = self.value("wind.directionTrue");
            let speed = self.value("wind.speed");
            let air = vector(from + PI, speed);
            let (ge, gn) = vector(heading, v.sog_knots * KNOT);
            let (ce, cn) = self.current();
            // The sensor swings with the masthead; so does the true wind, worked out from it.
            let (me, mn) = vector(heading + PI / 2.0, self.rolling().1);
            // Apparent: the air as the moving boat feels it; true (water): as the water does.
            let (a_to, a_speed) = polar((air.0 - ge - me, air.1 - gn - mn));
            let (t_to, t_speed) = polar((air.0 - ce - me, air.1 - cn - mn));
            put("environment.wind.directionTrue", json!(from));
            put(
                "environment.wind.directionMagnetic",
                json!((from - variation).rem_euclid(TAU)),
            );
            put("environment.wind.speedOverGround", json!(speed));
            put(
                "environment.wind.angleTrueGround",
                json!(relative(from - heading)),
            );
            put("environment.wind.speedTrue", json!(t_speed));
            put(
                "environment.wind.angleTrueWater",
                json!(relative(t_to + PI - heading)),
            );
            put("environment.wind.speedApparent", json!(a_speed));
            put(
                "environment.wind.angleApparent",
                json!(relative(a_to + PI - heading)),
            );
        }

        {
            let below_transducer = self.value("depth");
            put("environment.depth.belowTransducer", json!(below_transducer));
            put(
                "environment.depth.belowKeel",
                json!(below_transducer - self.value("depth.keel")),
            );
            put(
                "environment.depth.belowSurface",
                json!(below_transducer + self.value("depth.transducer")),
            );
            put(
                "environment.current",
                json!({"setTrue": self.value("current.setTrue"), "drift": self.value("current.drift")}),
            );
        }

        {
            put(
                "navigation.speedThroughWater",
                json!(self.through_water(boat).1),
            );
            put("navigation.log", json!(self.log_m));
            put("navigation.trip.log", json!(self.trip_m));
            put(
                "navigation.attitude",
                json!({"roll": self.value("heel") + self.rolling().0, "pitch": self.value("pitch"), "yaw": heading}),
            );
            // The rudder follows the rate of turn: 4° of rudder per °/s of turn, up to 35° either way.
            let rudder = (v.rate_of_turn_dps * 4.0).clamp(-35.0, 35.0).to_radians();
            put("steering.rudderAngle", json!(rudder));
            if index("steering.autopilot.state").is_some_and(|i| self.values[i] >= 1.0) {
                put(
                    "steering.autopilot.target.headingMagnetic",
                    json!((v.target_heading_deg.to_radians() - variation).rem_euclid(TAU)),
                );
            }
        }

        for (i, &(id, label)) in ENGINES.iter().enumerate() {
            let running = self.engine_running(id);
            let base = format!("propulsion.{id}");
            out.push((format!("{base}.label"), json!(label)));
            out.push((
                format!("{base}.state"),
                json!(if running { "started" } else { "stopped" }),
            ));
            out.push((format!("{base}.runTime"), json!(self.run_time_s[i].round())));
            if !running {
                // A stopped engine: no oil pressure, no fuel, no load, no charging.
                let zeroed = [
                    "revolutions",
                    "oilPressure",
                    "fuel.rate",
                    "engineLoad",
                    "alternatorVoltage",
                ]
                .map(|v| format!("{base}.{v}"));
                for (path, value) in &mut out {
                    if zeroed.contains(path) {
                        *value = json!(0.0);
                    }
                }
            }
            if id == "generator" {
                // Its AC output: 120 V, 60 Hz while it runs; no current when stopped.
                let ac = "electrical.ac.generator.phase.single";
                out.push((
                    format!("{ac}.lineNeutralVoltage"),
                    json!(if running { 120.0 } else { 0.0 }),
                ));
                out.push((
                    format!("{ac}.frequency"),
                    json!(if running { 60.0 } else { 0.0 }),
                ));
                if !running {
                    for (path, value) in &mut out {
                        if path == &format!("{ac}.current") {
                            *value = json!(0.0);
                        }
                    }
                }
                out.push((
                    "electrical.batteries.generator.name".into(),
                    json!("Generator"),
                ));
            }
        }

        {
            for &(base, name, kind, capacity) in TANKS {
                let level = self.value(&format!("{base}.currentLevel"));
                out.push((format!("{base}.name"), json!(name)));
                out.push((format!("{base}.type"), json!(kind)));
                out.push((format!("{base}.capacity"), json!(capacity)));
                out.push((format!("{base}.currentVolume"), json!(level * capacity)));
            }
        }

        {
            for &(id, name, amp_hours) in BANKS {
                let base = format!("electrical.batteries.{id}");
                let current = self.value(&format!("{base}.current"));
                let charge = self.value(&format!("{base}.capacity.stateOfCharge"));
                out.push((format!("{base}.name"), json!(name)));
                out.push((
                    format!("{base}.capacity.nominal"),
                    json!(amp_hours * 3600.0 * 12.0),
                ));
                if current < -0.1 {
                    out.push((
                        format!("{base}.capacity.timeRemaining"),
                        json!((charge * amp_hours / -current * 3600.0).round()),
                    ));
                }
            }
            out.push(("electrical.batteries.start.name".into(), json!("Engine")));
            let house = self.value("electrical.batteries.house.voltage");
            out.push(("electrical.solar.main.voltage".into(), json!(house + 0.3)));
            let shore = self.value("electrical.ac.shore.phase.single.lineNeutralVoltage");
            out.push((
                "electrical.ac.shore.phase.single.frequency".into(),
                json!(if shore > 50.0 { 60.0 } else { 0.0 }),
            ));
        }

        {
            // Dew point from temperature and humidity (Magnus formula).
            let t = self.value("environment.outside.temperature") - C0;
            let rh = self.value("environment.outside.relativeHumidity").max(0.01);
            let g = (17.62 * t) / (243.12 + t) + rh.ln();
            out.push((
                "environment.outside.dewPointTemperature".into(),
                json!(243.12 * g / (17.62 - g) + C0),
            ));
        }

        self.check_zones(&out);
        self.last_readings.clone_from(&out);
        out
    }

    /// Raise or clear the zone alarms for what's being sent.
    fn check_zones(&mut self, out: &[(String, Value)]) {
        let running = self.running();
        for &(path, engine, zones) in ZONES {
            let value = out
                .iter()
                .find(|(p, _)| p == path)
                .and_then(|(_, v)| v.as_f64());
            let hit = value.filter(|_| running || !engine).and_then(|v| {
                zones
                    .iter()
                    .find(|z| z.lower.is_none_or(|l| v >= l) && z.upper.is_none_or(|u| v < u))
            });
            let key = path.to_string();
            match hit {
                Some(z) => {
                    self.alarms.insert(
                        key,
                        Notice {
                            state: z.state,
                            message: z.message.to_string(),
                        },
                    );
                }
                None => {
                    // Cleared: say "normal" (once sent, the entry is dropped by `notices`).
                    if let Some(n) = self.alarms.get_mut(&key)
                        && n.state != "normal"
                    {
                        n.state = "normal";
                    }
                }
            }
        }
    }

    /// The notifications to send, as (path, value); ones back to normal are sent once more
    /// and then forgotten.
    pub fn notices(&mut self) -> Vec<(String, Value)> {
        let out = self
            .alarms
            .iter()
            .map(|(key, n)| {
                let method: &[&str] = match n.state {
                    "normal" => &[],
                    "warn" => &["visual"],
                    _ => &["visual", "sound"],
                };
                (
                    format!("notifications.{key}"),
                    json!({"state": n.state, "method": method, "message": n.message}),
                )
            })
            .collect();
        self.alarms.retain(|_, n| n.state != "normal");
        out
    }

    /// For the page: every slider's value (SI) and whether it wobbles, the groups switched
    /// off, and the alarms up now.
    pub fn view(&self) -> InstrumentsView {
        InstrumentsView {
            values: SPECS.iter().map(|s| (s.id, self.value(s.id))).collect(),
            set: SPECS
                .iter()
                .zip(&self.values)
                .map(|(s, v)| (s.id, *v))
                .collect(),
            wobbling: SPECS
                .iter()
                .zip(&self.wobbling)
                .filter(|(_, w)| **w)
                .map(|(s, _)| s.id)
                .collect(),
            off_signalk: self.off_signalk.clone(),
            off_nmea0183: self.off_nmea0183.clone(),
            off_nmea2000: self.off_nmea2000.clone(),
            protocols_off: self.protocols_off.clone(),
            alarms: self
                .alarms
                .iter()
                .filter(|(_, n)| n.state != "normal")
                .map(|(k, n)| (k.clone(), n.clone()))
                .collect(),
            readings: self.last_readings.iter().cloned().collect(),
            sent: self.last_sent.iter().cloned().collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct InstrumentsView {
    /// What's being sent now (with wobble).
    pub values: BTreeMap<&'static str, f64>,
    /// Where the sliders are.
    pub set: BTreeMap<&'static str, f64>,
    pub wobbling: Vec<&'static str>,
    pub off_signalk: Vec<&'static str>,
    pub off_nmea0183: Vec<&'static str>,
    pub off_nmea2000: Vec<&'static str>,
    pub protocols_off: Vec<Protocol>,
    pub alarms: BTreeMap<String, Notice>,
    /// Everything last worked out for our boat, by path (SI units)...
    pub readings: BTreeMap<String, Value>,
    /// ...and what of it went out over Signal K.
    pub sent: BTreeMap<String, Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boat(heading_deg: f64, sog_knots: f64) -> Boat {
        Boat {
            vessel: Vessel::steady(47.68, -122.41, heading_deg, sog_knots),
            variation_deg: 15.0,
        }
    }

    fn find(out: &[(String, Value)], path: &str) -> Value {
        out.iter()
            .find(|(p, _)| p == path)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("no {path}"))
    }

    fn number(out: &[(String, Value)], path: &str) -> f64 {
        find(out, path).as_f64().unwrap()
    }

    fn still() -> Instruments {
        let mut i = Instruments::default();
        i.wobbling.iter_mut().for_each(|w| *w = false);
        i.apply(Command::SetInstrument {
            id: "current.drift".into(),
            value: Some(0.0),
            wobble: None,
        });
        i
    }

    #[test]
    fn every_spec_is_sensible() {
        for s in SPECS {
            assert!(s.min < s.max && s.step > 0.0, "{}", s.id);
            assert!((s.min..=s.max).contains(&s.default), "{}", s.id);
            assert!(GROUPS.iter().any(|(g, _)| *g == s.group), "{}", s.id);
            assert_eq!(s.quantity == Q::Choice, !s.choices.is_empty(), "{}", s.id);
        }
        for p in PRESETS {
            for (id, _) in p.values {
                assert!(index(id).is_some(), "preset {} sets unknown {id}", p.id);
            }
        }
    }

    #[test]
    fn twin_engines_a_generator_and_more_banks_start_off() {
        let mut i = still();
        let sent = |i: &mut Instruments| {
            let out = i.values(&boat(0.0, 5.0));
            i.signalk_values(&out)
        };
        let has = |out: &[(String, Value)], p: &str| out.iter().any(|(q, _)| q == p);
        let out = sent(&mut i);
        assert!(has(&out, "propulsion.main.revolutions"));
        assert!(!has(&out, "propulsion.port.revolutions"));
        assert!(!has(&out, "propulsion.generator.revolutions"));
        assert!(!has(&out, "electrical.batteries.thruster.voltage"));
        // A twin-engined boat with a generator and a thruster bank, both engines running.
        for (group, on) in [
            ("twin", true),
            ("engine", false),
            ("generator", true),
            ("banks", true),
        ] {
            i.apply(Command::SetGroup {
                group: group.into(),
                on,
                protocol: None,
            });
        }
        i.apply(Command::Preset {
            name: "twin_motoring".into(),
        });
        i.apply(Command::Preset {
            name: "generator".into(),
        });
        let out = sent(&mut i);
        let get = |p: &str| out.iter().find(|(q, _)| q == p).map(|(_, v)| v.clone());
        assert!(!has(&out, "propulsion.main.revolutions"));
        assert_eq!(get("propulsion.port.state"), Some(json!("started")));
        assert_eq!(
            get("propulsion.starboard.label"),
            Some(json!("Starboard engine"))
        );
        assert_eq!(
            get("electrical.ac.generator.phase.single.lineNeutralVoltage"),
            Some(json!(120.0))
        );
        assert_eq!(
            get("electrical.batteries.thruster.name"),
            Some(json!("Thruster"))
        );
        assert_eq!(get("navigation.state"), Some(json!("motoring")));
    }

    #[test]
    fn numbered_values_start_off_and_go_out_without_names() {
        // As an NMEA 2000 gateway sends instances.
        let mut i = still();
        let has = |out: &[(String, Value)], p: &str| out.iter().any(|(q, _)| q == p);
        let out = {
            let v = i.values(&boat(0.0, 5.0));
            i.signalk_values(&v)
        };
        assert!(!has(&out, "electrical.batteries.0.voltage"));
        assert!(!has(&out, "tanks.fuel.1.currentLevel"));
        i.apply(Command::SetGroup {
            group: "numbered".into(),
            on: true,
            protocol: None,
        });
        let out = {
            let v = i.values(&boat(0.0, 5.0));
            i.signalk_values(&v)
        };
        for p in [
            "tanks.fuel.1.currentLevel",
            "tanks.freshWater.1.currentLevel",
            "electrical.batteries.0.voltage",
            "electrical.batteries.1.capacity.stateOfCharge",
            "propulsion.1.revolutions",
        ] {
            assert!(has(&out, p), "{p}");
            assert_eq!(group_of(p), "numbered", "{p}");
        }
        // No names of their own: the plotter's naming is what's being tried.
        assert!(!has(&out, "electrical.batteries.0.name"));
        assert!(!has(&out, "propulsion.1.label"));
        // The first fuel tank and the main engine stay in their own groups.
        assert_eq!(group_of("tanks.fuel.0.currentLevel"), "tanks");
        assert_eq!(group_of("propulsion.main.revolutions"), "engine");
    }

    #[test]
    fn apparent_wind_from_ahead_when_motoring_into_it() {
        let mut i = still();
        // Wind from the north at 10 kn, boat heading north at 5 kn: 15 kn on the nose.
        i.apply(Command::SetInstrument {
            id: "wind.directionTrue".into(),
            value: Some(0.0),
            wobble: None,
        });
        i.apply(Command::SetInstrument {
            id: "wind.speed".into(),
            value: Some(10.0 * KNOT),
            wobble: None,
        });
        let out = i.values(&boat(0.0, 5.0));
        assert!((number(&out, "environment.wind.speedApparent") - 15.0 * KNOT).abs() < 1e-9);
        assert!(number(&out, "environment.wind.angleApparent").abs() < 1e-9);
        assert!((number(&out, "environment.wind.speedTrue") - 10.0 * KNOT).abs() < 1e-9);

        // Wind from the east, boat heading north: true wind 90° to starboard, apparent
        // further forward.
        i.apply(Command::SetInstrument {
            id: "wind.directionTrue".into(),
            value: Some(PI / 2.0),
            wobble: None,
        });
        let out = i.values(&boat(0.0, 5.0));
        assert!((number(&out, "environment.wind.angleTrueWater") - PI / 2.0).abs() < 1e-9);
        let awa = number(&out, "environment.wind.angleApparent");
        assert!(awa > 0.0 && awa < PI / 2.0, "{awa}");
    }

    #[test]
    fn rolling_swings_the_wind_at_the_masthead() {
        let mut i = still();
        for (id, value) in [
            ("wind.directionTrue", PI / 2.0),
            ("wind.speed", 12.0 * KNOT),
            ("roll", 5.0 * DEG),
        ] {
            i.apply(Command::SetInstrument {
                id: id.into(),
                value: Some(value),
                wobble: None,
            });
        }
        // Wind from abeam, the boat still: the masthead rolling into it feels more, and away less.
        let (mut low, mut high, mut sum) = (f64::MAX, f64::MIN, 0.0);
        for _ in 0..1000 {
            i.step(0.1, &boat(0.0, 0.0));
            let out = i.values(&boat(0.0, 0.0));
            let speed = number(&out, "environment.wind.speedApparent") / KNOT;
            (low, high, sum) = (low.min(speed), high.max(speed), sum + speed);
        }
        assert!((8.0..9.5).contains(&low), "{low}");
        assert!((14.5..16.0).contains(&high), "{high}");
        assert!((sum / 1000.0 - 12.0).abs() < 0.1);
    }

    #[test]
    fn the_true_wind_from_whoever_sends_it() {
        let mut i = still();
        let readings = i.values(&boat(0.0, 5.0));
        let sent = |i: &mut Instruments| {
            let has =
                |v: &[(String, Value)]| v.iter().any(|(p, _)| p == "environment.wind.speedTrue");
            let (measured, signalk) = (i.measured(&readings), i.signalk_values(&readings));
            assert!(
                measured
                    .iter()
                    .any(|(p, _)| p == "environment.wind.speedApparent")
            );
            (
                has(&measured),
                has(&signalk),
                i.derived("environment.wind.speedTrue"),
            )
        };
        assert_eq!(sent(&mut i), (true, true, false));
        let mut choose = |n: f64| {
            i.apply(Command::SetInstrument {
                id: TRUE_WIND.into(),
                value: Some(n),
                wobble: None,
            });
            sent(&mut i)
        };
        assert_eq!(choose(1.0), (false, true, true));
        assert_eq!(choose(2.0), (false, false, false));
    }

    #[test]
    fn current_changes_speed_through_water() {
        let mut i = still();
        // 1 kn of current behind a boat making 6 kn over the ground: 5 through the water.
        i.apply(Command::SetInstrument {
            id: "current.setTrue".into(),
            value: Some(0.0),
            wobble: None,
        });
        i.apply(Command::SetInstrument {
            id: "current.drift".into(),
            value: Some(KNOT),
            wobble: None,
        });
        let out = i.values(&boat(0.0, 6.0));
        assert!((number(&out, "navigation.speedThroughWater") - 5.0 * KNOT).abs() < 1e-9);
    }

    #[test]
    fn depth_below_keel_and_surface() {
        let mut i = still();
        let out = i.values(&boat(0.0, 0.0));
        assert!((number(&out, "environment.depth.belowKeel") - 23.8).abs() < 1e-9);
        assert!((number(&out, "environment.depth.belowSurface") - 25.5).abs() < 1e-9);
    }

    #[test]
    fn zones_raise_and_clear_notifications() {
        let mut i = still();
        i.apply(Command::Preset {
            name: "shallow".into(),
        });
        i.values(&boat(0.0, 5.0));
        let n = i.notices();
        let shallow = find(&n, "notifications.environment.depth.belowKeel");
        assert_eq!(shallow["state"], "warn");
        assert_eq!(shallow["message"], "Shallow water");

        i.apply(Command::SetInstrument {
            id: "depth".into(),
            value: Some(30.0),
            wobble: None,
        });
        i.values(&boat(0.0, 5.0));
        // Sent once as normal, then gone.
        assert_eq!(
            find(&i.notices(), "notifications.environment.depth.belowKeel")["state"],
            "normal"
        );
        assert!(i.notices().is_empty());
    }

    #[test]
    fn a_stopped_engine_raises_no_oil_alarm() {
        let mut i = still();
        let out = i.values(&boat(0.0, 0.0));
        assert_eq!(number(&out, "propulsion.main.oilPressure"), 0.0);
        assert_eq!(find(&out, "propulsion.main.state"), "stopped");
        assert!(i.notices().is_empty());

        i.apply(Command::Preset {
            name: "low_oil".into(),
        });
        let out = i.values(&boat(0.0, 5.0));
        assert_eq!(find(&out, "propulsion.main.state"), "started");
        assert_eq!(find(&out, "propulsion.main.transmission.gear"), "Forward");
        let n = i.notices();
        assert_eq!(
            find(&n, "notifications.propulsion.main.oilPressure")["state"],
            "alarm"
        );
    }

    #[test]
    fn groups_switch_off_and_alarms_by_hand() {
        let mut i = still();
        i.apply(Command::SetGroup {
            group: "engine".into(),
            on: false,
            protocol: Some(Protocol::Signalk),
        });
        let all = i.values(&boat(0.0, 5.0));
        let out = i.signalk_values(&all);
        assert!(!out.iter().any(|(p, _)| p.starts_with("propulsion.")));
        assert!(out.iter().any(|(p, _)| p == "navigation.position"));
        // Still worked out, and still on for NMEA 0183.
        assert!(all.iter().any(|(p, _)| p.starts_with("propulsion.")));
        assert!(i.sends(Protocol::Nmea0183, "engine"));
        assert!(!i.sends(Protocol::Signalk, "engine"));

        i.apply(Command::Alarm {
            name: "mob".into(),
            on: true,
        });
        let n = i.notices();
        assert_eq!(find(&n, "notifications.mob")["state"], "emergency");
        assert_eq!(
            find(&n, "notifications.mob")["method"],
            json!(["visual", "sound"])
        );
    }

    #[test]
    fn a_protocol_switched_off_sends_nothing_and_keeps_its_groups() {
        let mut i = still();
        i.apply(Command::SetGroup {
            group: "engine".into(),
            on: false,
            protocol: Some(Protocol::Nmea0183),
        });
        i.apply(Command::SetProtocol {
            protocol: Protocol::Nmea0183,
            on: false,
        });
        assert!(!i.sends(Protocol::Nmea0183, "navigation"));
        assert!(!i.sends(Protocol::Nmea0183, "ships"));
        assert!(i.sends(Protocol::Signalk, "navigation"));
        // A preset doesn't switch it back on.
        i.apply(Command::Preset {
            name: "normal".into(),
        });
        assert!(!i.sends(Protocol::Nmea0183, "navigation"));

        i.apply(Command::SetProtocol {
            protocol: Protocol::Nmea0183,
            on: true,
        });
        assert!(i.sends(Protocol::Nmea0183, "navigation"));
        assert!(!i.sends(Protocol::Nmea0183, "engine"));
    }

    #[test]
    fn tanks_say_their_volume() {
        let mut i = still();
        let out = i.values(&boat(0.0, 0.0));
        assert_eq!(find(&out, "tanks.fuel.0.name"), "Diesel");
        assert!((number(&out, "tanks.fuel.0.currentVolume") - 0.72 * 0.15).abs() < 1e-9);
    }

    #[test]
    fn wobble_stays_near_the_slider() {
        let mut i = Instruments::default();
        let set = i.values[index("wind.speed").unwrap()];
        for _ in 0..100 {
            i.step(0.37, &boat(0.0, 5.0));
            let v = i.value("wind.speed");
            assert!((v - set).abs() <= 2.0 * KNOT + 1e-9);
        }
    }
}
