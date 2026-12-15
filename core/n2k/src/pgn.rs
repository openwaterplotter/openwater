//! The PGNs we read, as [`Message`]s in SI units: radians, m/s, metres, kelvin, pascals,
//! seconds, m³, and ratios (0-1) for percentages. `None` is "not available", as the sender
//! said. Field layouts: canboat's PGN database (Apache-2.0), read as a specification.

use latlon::LatLon;

use crate::codes::{DcType, Fluid, GnssMethod, HumiditySource, PressureSource, TemperatureSource};
use crate::fields::{Reader, Writer};

/// What an angle is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum North {
    True,
    Magnetic,
}

/// What a wind angle and speed are measured against (PGN 130306's reference).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindReference {
    /// A direction from true north, the wind over the ground.
    TrueNorth,
    /// A direction from magnetic north.
    Magnetic,
    /// Off the bow, as the boat feels it.
    Apparent,
    /// Off the bow, the wind over the ground.
    TrueBoat,
    /// Off the bow, the wind over the water.
    TrueWater,
}

/// One PGN's content.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// PGN 126992: UTC as a GPS or a clock on the bus has it. `date` in days since 1970,
    /// `time` seconds since midnight.
    SystemTime {
        date: Option<u16>,
        time: Option<f64>,
    },
    /// PGN 127245: Rudder position, radians, positive to starboard.
    Rudder {
        instance: Option<u8>,
        position: Option<f64>,
    },
    /// PGN 127250.
    Heading {
        heading: Option<f64>,
        deviation: Option<f64>,
        variation: Option<f64>,
        reference: Option<North>,
    },
    /// PGN 127251: Radians a second, positive turning to starboard.
    RateOfTurn { rate: Option<f64> },
    /// PGN 127257.
    Attitude {
        yaw: Option<f64>,
        pitch: Option<f64>,
        roll: Option<f64>,
    },
    /// PGN 127258.
    Variation { variation: Option<f64> },
    /// PGN 127488: `speed` in revolutions a second, `boost` Pa, `trim` -1..1.
    EngineRapid {
        instance: Option<u8>,
        speed: Option<f64>,
        boost: Option<f64>,
        trim: Option<f64>,
    },
    /// PGN 127489: Pressures Pa, temperatures K, `fuel_rate` m³/s, `run_time` s, load and
    /// torque ratios.
    EngineDynamic {
        instance: Option<u8>,
        oil_pressure: Option<f64>,
        oil_temperature: Option<f64>,
        temperature: Option<f64>,
        alternator_voltage: Option<f64>,
        fuel_rate: Option<f64>,
        run_time: Option<f64>,
        coolant_pressure: Option<f64>,
        fuel_pressure: Option<f64>,
        load: Option<f64>,
        torque: Option<f64>,
    },
    /// PGN 127505: `level` a ratio, `capacity` m³.
    FluidLevel {
        instance: Option<u8>,
        fluid: Option<Fluid>,
        level: Option<f64>,
        capacity: Option<f64>,
    },
    /// PGN 127506: Charge and health ratios, `time_remaining` s, `ripple` V, `remaining`
    /// capacity in coulombs (as Signal K has it).
    DcStatus {
        instance: Option<u8>,
        dc_type: Option<DcType>,
        state_of_charge: Option<f64>,
        state_of_health: Option<f64>,
        time_remaining: Option<f64>,
        ripple: Option<f64>,
        remaining: Option<f64>,
    },
    /// PGN 127508.
    Battery {
        instance: Option<u8>,
        voltage: Option<f64>,
        current: Option<f64>,
        temperature: Option<f64>,
    },
    /// PGN 128259.
    Speed {
        water: Option<f64>,
        ground: Option<f64>,
    },
    /// PGN 128267: Below the transducer; `offset` positive to the surface, negative to the keel.
    Depth {
        depth: Option<f64>,
        offset: Option<f64>,
    },
    /// PGN 128275: Metres.
    DistanceLog { log: Option<f64>, trip: Option<f64> },
    /// PGN 129025.
    Position { position: Option<LatLon> },
    /// PGN 129026.
    CogSog {
        reference: Option<North>,
        cog: Option<f64>,
        sog: Option<f64>,
    },
    /// PGN 129029.
    Gnss {
        position: Option<LatLon>,
        altitude: Option<f64>,
        method: Option<GnssMethod>,
        satellites: Option<u8>,
        hdop: Option<f64>,
    },
    /// PGN 129283: Metres off the course line, as the navigator sends it.
    CrossTrack { xte: Option<f64> },
    /// PGN 129284: the route point a navigator is steering to.
    NavigationData {
        distance: Option<f64>,
        reference: Option<North>,
        /// From the boat to the route point.
        bearing: Option<f64>,
        destination: Option<LatLon>,
        closing_velocity: Option<f64>,
    },
    /// PGN 129539.
    Dops { hdop: Option<f64> },
    /// PGN 130306: Angle 0-2π.
    Wind {
        speed: Option<f64>,
        angle: Option<f64>,
        reference: Option<WindReference>,
    },
    /// PGN 130310.
    EnvironmentOld {
        water_temperature: Option<f64>,
        outside_temperature: Option<f64>,
        pressure: Option<f64>,
    },
    /// PGN 130311.
    Environment {
        temperature_source: Option<TemperatureSource>,
        temperature: Option<f64>,
        humidity_source: Option<HumiditySource>,
        humidity: Option<f64>,
        pressure: Option<f64>,
    },
    /// PGN 130312 (and 130316, which has more range).
    Temperature {
        instance: Option<u8>,
        source: Option<TemperatureSource>,
        actual: Option<f64>,
        set: Option<f64>,
    },
    /// PGN 130314.
    Pressure {
        instance: Option<u8>,
        source: Option<PressureSource>,
        pressure: Option<f64>,
    },
    /// PGN 130577.
    Direction {
        reference: Option<North>,
        cog: Option<f64>,
        sog: Option<f64>,
        heading: Option<f64>,
        water_speed: Option<f64>,
        set: Option<f64>,
        drift: Option<f64>,
    },
    /// PGNs 129038, 129039, 129041, 129794, 129809 and 129810, as the AIS message they carry.
    Ais(ais::Message),
}

// Each field's resolution, in the SI unit its `Message` field has (canboat's database gives
// them in the field's own unit: hPa, L/h, %). Decode and encode name the same constant.
/// Radians.
pub(crate) const ANGLE: f64 = 1e-4;
const SPEED: f64 = 0.01;
/// Degrees, 32 bits.
pub(crate) const COORD: f64 = 1e-7;
/// Degrees, 64 bits (PGN 129029).
const COORD_64: f64 = 1e-16;
const KELVIN: f64 = 0.01;
/// Radians a second, 32 bits (PGN 127251).
pub(crate) const RATE_32: f64 = 3.125e-8;
/// Radians a second, 16 bits (AIS PGN 129038).
pub(crate) const RATE_16: f64 = 3.125e-5;
/// Pascals: 1 hPa.
const HECTOPASCAL: f64 = 100.0;
/// Pascals: 1 kPa.
const KILOPASCAL: f64 = 1000.0;
/// A ratio: 0.004 %.
const PERCENT_004: f64 = 0.004 / 100.0;
/// m³/s: 0.1 L/h.
const FUEL_RATE: f64 = 0.1 / 1000.0 / 3600.0;
/// m³: 0.1 L.
const DECILITRE: f64 = 0.1 / 1000.0;

/// The PGN `pgn`'s bytes as a message, or `None` for a PGN this crate doesn't read. That
/// isn't an error: a bus carries many PGNs nobody asked for. A field the bytes don't hold,
/// or mark as not available, is `None` in the message.
pub fn decode(pgn: u32, data: &[u8]) -> Option<Message> {
    let r = Reader(data);
    let north = |offset| r.code(offset, 2).and_then(north_of);
    Some(match pgn {
        126_992 => Message::SystemTime {
            date: r.unsigned(16, 16).and_then(|d| u16::try_from(d).ok()),
            time: r.number(32, 32, 1e-4),
        },
        127_245 => Message::Rudder {
            instance: r.code(0, 8),
            position: r.signed_number(32, 16, ANGLE),
        },
        127_250 => Message::Heading {
            heading: r.number(8, 16, ANGLE),
            deviation: r.signed_number(24, 16, ANGLE),
            variation: r.signed_number(40, 16, ANGLE),
            reference: north(56),
        },
        127_251 => Message::RateOfTurn {
            rate: r.signed_number(8, 32, RATE_32),
        },
        127_257 => Message::Attitude {
            yaw: r.signed_number(8, 16, ANGLE),
            pitch: r.signed_number(24, 16, ANGLE),
            roll: r.signed_number(40, 16, ANGLE),
        },
        127_258 => Message::Variation {
            variation: r.signed_number(32, 16, ANGLE),
        },
        127_488 => Message::EngineRapid {
            instance: r.code(0, 8),
            speed: r.number(8, 16, 0.25 / 60.0),
            boost: r.number(24, 16, HECTOPASCAL),
            trim: r.signed_number(40, 8, 0.01),
        },
        127_489 => Message::EngineDynamic {
            instance: r.code(0, 8),
            oil_pressure: r.number(8, 16, HECTOPASCAL),
            oil_temperature: r.number(24, 16, 0.1),
            temperature: r.number(40, 16, KELVIN),
            alternator_voltage: r.signed_number(56, 16, 0.01),
            fuel_rate: r.signed_number(72, 16, FUEL_RATE),
            run_time: r.number(88, 32, 1.0),
            coolant_pressure: r.number(120, 16, HECTOPASCAL),
            fuel_pressure: r.number(136, 16, KILOPASCAL),
            load: r.signed_number(192, 8, 0.01),
            torque: r.signed_number(200, 8, 0.01),
        },
        127_505 => Message::FluidLevel {
            instance: r.code(0, 4),
            fluid: r.code(4, 4).map(Fluid::from_code),
            level: r.signed_number(8, 16, PERCENT_004),
            capacity: r.number(24, 32, DECILITRE),
        },
        127_506 => Message::DcStatus {
            instance: r.code(8, 8),
            dc_type: r.code(16, 8).map(DcType::from_code),
            state_of_charge: r.number(24, 8, 0.01),
            state_of_health: r.number(32, 8, 0.01),
            time_remaining: r.number(40, 16, 60.0),
            ripple: r.number(56, 16, 0.001),
            remaining: r.number(72, 16, 3600.0),
        },
        127_508 => Message::Battery {
            instance: r.code(0, 8),
            voltage: r.signed_number(8, 16, 0.01),
            current: r.signed_number(24, 16, 0.1),
            temperature: r.number(40, 16, KELVIN),
        },
        128_259 => Message::Speed {
            water: r.number(8, 16, SPEED),
            ground: r.number(24, 16, SPEED),
        },
        128_267 => Message::Depth {
            depth: r.number(8, 32, 0.01),
            offset: r.signed_number(40, 16, 0.001),
        },
        128_275 => Message::DistanceLog {
            log: r.number(48, 32, 1.0),
            trip: r.number(80, 32, 1.0),
        },
        129_025 => Message::Position {
            position: lat_lon(
                r.signed_number(0, 32, COORD),
                r.signed_number(32, 32, COORD),
            ),
        },
        129_026 => Message::CogSog {
            reference: north(8),
            cog: r.number(16, 16, ANGLE),
            sog: r.number(32, 16, SPEED),
        },
        129_029 => Message::Gnss {
            position: lat_lon(
                r.signed_number(56, 64, COORD_64),
                r.signed_number(120, 64, COORD_64),
            ),
            altitude: r.signed_number(184, 64, 1e-6),
            method: r.code(252, 4).map(GnssMethod::from_code),
            satellites: r.code(264, 8),
            hdop: r.signed_number(272, 16, 0.01),
        },
        129_283 => Message::CrossTrack {
            xte: r.signed_number(16, 32, 0.01),
        },
        129_284 => Message::NavigationData {
            distance: r.number(8, 32, 0.01),
            reference: north(40),
            bearing: r.number(112, 16, ANGLE),
            destination: lat_lon(
                r.signed_number(192, 32, COORD),
                r.signed_number(224, 32, COORD),
            ),
            closing_velocity: r.signed_number(256, 16, SPEED),
        },
        129_539 => Message::Dops {
            hdop: r.signed_number(16, 16, 0.01),
        },
        130_306 => Message::Wind {
            speed: r.number(8, 16, SPEED),
            angle: r.number(24, 16, ANGLE),
            reference: r.code(40, 3).and_then(wind_reference_of),
        },
        130_310 => Message::EnvironmentOld {
            water_temperature: r.number(8, 16, KELVIN),
            outside_temperature: r.number(24, 16, KELVIN),
            pressure: r.number(40, 16, HECTOPASCAL),
        },
        130_311 => Message::Environment {
            temperature_source: r.code(8, 6).map(TemperatureSource::from_code),
            humidity_source: r.code(14, 2).map(HumiditySource::from_code),
            temperature: r.number(16, 16, KELVIN),
            humidity: r.signed_number(32, 16, PERCENT_004),
            pressure: r.number(48, 16, HECTOPASCAL),
        },
        130_312 => Message::Temperature {
            instance: r.code(8, 8),
            source: r.code(16, 8).map(TemperatureSource::from_code),
            actual: r.number(24, 16, KELVIN),
            set: r.number(40, 16, KELVIN),
        },
        130_316 => Message::Temperature {
            instance: r.code(8, 8),
            source: r.code(16, 8).map(TemperatureSource::from_code),
            actual: r.number(24, 24, 0.001),
            set: r.number(48, 16, 0.1),
        },
        130_314 => Message::Pressure {
            instance: r.code(8, 8),
            source: r.code(16, 8).map(PressureSource::from_code),
            pressure: r.signed_number(24, 32, 0.1),
        },
        130_577 => Message::Direction {
            reference: r.code(4, 2).and_then(north_of),
            cog: r.number(16, 16, ANGLE),
            sog: r.number(32, 16, SPEED),
            heading: r.number(48, 16, ANGLE),
            water_speed: r.number(64, 16, SPEED),
            set: r.number(80, 16, ANGLE),
            drift: r.number(96, 16, SPEED),
        },
        _ => return crate::ais_pgn::decode(pgn, &r).map(Message::Ais),
    })
}

/// A message as its PGN and bytes, as a device would send it. None for an AIS message with no
/// PGN of its own (see `ais_pgn::encode`).
pub fn encode(message: &Message) -> Option<(u32, Vec<u8>)> {
    let mut w = Writer::new(8);
    let pgn = match message {
        Message::SystemTime { date, time } => {
            // Source: GPS.
            w.code(8, 4, Some(0));
            w.number(16, 16, 1.0, date.map(f64::from));
            w.number(32, 32, 1e-4, *time);
            126_992
        }
        Message::Rudder { instance, position } => {
            w.code(0, 8, *instance);
            w.signed_number(32, 16, ANGLE, *position);
            127_245
        }
        Message::Heading {
            heading,
            deviation,
            variation,
            reference,
        } => {
            w.number(8, 16, ANGLE, *heading);
            w.signed_number(24, 16, ANGLE, *deviation);
            w.signed_number(40, 16, ANGLE, *variation);
            w.code(56, 2, reference.map(north_code));
            127_250
        }
        Message::RateOfTurn { rate } => {
            w.signed_number(8, 32, RATE_32, *rate);
            127_251
        }
        Message::Attitude { yaw, pitch, roll } => {
            w.signed_number(8, 16, ANGLE, *yaw);
            w.signed_number(24, 16, ANGLE, *pitch);
            w.signed_number(40, 16, ANGLE, *roll);
            127_257
        }
        Message::Variation { variation } => {
            w.signed_number(32, 16, ANGLE, *variation);
            127_258
        }
        Message::EngineRapid {
            instance,
            speed,
            boost,
            trim,
        } => {
            w.code(0, 8, *instance);
            w.number(8, 16, 0.25 / 60.0, *speed);
            w.number(24, 16, HECTOPASCAL, *boost);
            w.signed_number(40, 8, 0.01, *trim);
            127_488
        }
        Message::EngineDynamic {
            instance,
            oil_pressure,
            oil_temperature,
            temperature,
            alternator_voltage,
            fuel_rate,
            run_time,
            coolant_pressure,
            fuel_pressure,
            load,
            torque,
        } => {
            w = Writer::new(26);
            w.code(0, 8, *instance);
            w.number(8, 16, HECTOPASCAL, *oil_pressure);
            w.number(24, 16, 0.1, *oil_temperature);
            w.number(40, 16, KELVIN, *temperature);
            w.signed_number(56, 16, 0.01, *alternator_voltage);
            w.signed_number(72, 16, FUEL_RATE, *fuel_rate);
            w.number(88, 32, 1.0, *run_time);
            w.number(120, 16, HECTOPASCAL, *coolant_pressure);
            w.number(136, 16, KILOPASCAL, *fuel_pressure);
            // No warnings: the status bits all clear.
            w.raw(160, 32, 0);
            w.signed_number(192, 8, 0.01, *load);
            w.signed_number(200, 8, 0.01, *torque);
            127_489
        }
        Message::FluidLevel {
            instance,
            fluid,
            level,
            capacity,
        } => {
            w.code(0, 4, *instance);
            w.code(4, 4, fluid.map(Fluid::code));
            w.signed_number(8, 16, PERCENT_004, *level);
            w.number(24, 32, DECILITRE, *capacity);
            127_505
        }
        Message::DcStatus {
            instance,
            dc_type,
            state_of_charge,
            state_of_health,
            time_remaining,
            ripple,
            remaining,
        } => {
            w = Writer::new(11);
            w.code(8, 8, *instance);
            w.code(16, 8, dc_type.map(DcType::code));
            w.number(24, 8, 0.01, *state_of_charge);
            w.number(32, 8, 0.01, *state_of_health);
            w.number(40, 16, 60.0, *time_remaining);
            w.number(56, 16, 0.001, *ripple);
            w.number(72, 16, 3600.0, *remaining);
            127_506
        }
        Message::Battery {
            instance,
            voltage,
            current,
            temperature,
        } => {
            w.code(0, 8, *instance);
            w.signed_number(8, 16, 0.01, *voltage);
            w.signed_number(24, 16, 0.1, *current);
            w.number(40, 16, KELVIN, *temperature);
            127_508
        }
        Message::Speed { water, ground } => {
            w.number(8, 16, SPEED, *water);
            w.number(24, 16, SPEED, *ground);
            // Speed through the water measured by a paddle wheel.
            w.code(40, 8, Some(0));
            128_259
        }
        Message::Depth { depth, offset } => {
            w.number(8, 32, 0.01, *depth);
            w.signed_number(40, 16, 0.001, *offset);
            128_267
        }
        Message::DistanceLog { log, trip } => {
            w = Writer::new(14);
            w.number(48, 32, 1.0, *log);
            w.number(80, 32, 1.0, *trip);
            128_275
        }
        Message::Position { position } => {
            w.signed_number(0, 32, COORD, position.map(|p| p.lat));
            w.signed_number(32, 32, COORD, position.map(|p| p.lon));
            129_025
        }
        Message::CogSog {
            reference,
            cog,
            sog,
        } => {
            w.code(8, 2, reference.map(north_code));
            w.number(16, 16, ANGLE, *cog);
            w.number(32, 16, SPEED, *sog);
            129_026
        }
        Message::Gnss {
            position,
            altitude,
            method,
            satellites,
            hdop,
        } => {
            w = Writer::new(43);
            w.signed_number(56, 64, COORD_64, position.map(|p| p.lat));
            w.signed_number(120, 64, COORD_64, position.map(|p| p.lon));
            w.signed_number(184, 64, 1e-6, *altitude);
            // GPS + GLONASS.
            w.code(248, 4, Some(2));
            w.code(252, 4, method.map(GnssMethod::code));
            // Integrity: no checking.
            w.code(256, 2, Some(0));
            w.code(264, 8, *satellites);
            w.signed_number(272, 16, 0.01, *hdop);
            // No reference stations (the repeated part, empty).
            w.code(336, 8, Some(0));
            129_029
        }
        Message::CrossTrack { xte } => {
            w.signed_number(16, 32, 0.01, *xte);
            129_283
        }
        Message::NavigationData {
            distance,
            reference,
            bearing,
            destination,
            closing_velocity,
        } => {
            w = Writer::new(34);
            w.number(8, 32, 0.01, *distance);
            w.code(40, 2, reference.map(north_code));
            w.number(112, 16, ANGLE, *bearing);
            w.signed_number(192, 32, COORD, destination.map(|p| p.lat));
            w.signed_number(224, 32, COORD, destination.map(|p| p.lon));
            w.signed_number(256, 16, SPEED, *closing_velocity);
            129_284
        }
        Message::Dops { hdop } => {
            w.signed_number(16, 16, 0.01, *hdop);
            129_539
        }
        Message::Wind {
            speed,
            angle,
            reference,
        } => {
            w.number(8, 16, SPEED, *speed);
            w.number(24, 16, ANGLE, *angle);
            w.code(40, 3, reference.map(wind_reference_code));
            130_306
        }
        Message::EnvironmentOld {
            water_temperature,
            outside_temperature,
            pressure,
        } => {
            w.number(8, 16, KELVIN, *water_temperature);
            w.number(24, 16, KELVIN, *outside_temperature);
            w.number(40, 16, HECTOPASCAL, *pressure);
            130_310
        }
        Message::Environment {
            temperature_source,
            temperature,
            humidity_source,
            humidity,
            pressure,
        } => {
            w.code(8, 6, temperature_source.map(TemperatureSource::code));
            w.code(14, 2, humidity_source.map(HumiditySource::code));
            w.number(16, 16, KELVIN, *temperature);
            w.signed_number(32, 16, PERCENT_004, *humidity);
            w.number(48, 16, HECTOPASCAL, *pressure);
            130_311
        }
        Message::Temperature {
            instance,
            source,
            actual,
            set,
        } => {
            w.code(8, 8, *instance);
            w.code(16, 8, source.map(TemperatureSource::code));
            w.number(24, 16, KELVIN, *actual);
            w.number(40, 16, KELVIN, *set);
            130_312
        }
        Message::Pressure {
            instance,
            source,
            pressure,
        } => {
            w.code(8, 8, *instance);
            w.code(16, 8, source.map(PressureSource::code));
            w.signed_number(24, 32, 0.1, *pressure);
            130_314
        }
        Message::Direction {
            reference,
            cog,
            sog,
            heading,
            water_speed,
            set,
            drift,
        } => {
            w = Writer::new(14);
            // Data mode: autonomous.
            w.code(0, 4, Some(0));
            w.code(4, 2, reference.map(north_code));
            w.number(16, 16, ANGLE, *cog);
            w.number(32, 16, SPEED, *sog);
            w.number(48, 16, ANGLE, *heading);
            w.number(64, 16, SPEED, *water_speed);
            w.number(80, 16, ANGLE, *set);
            w.number(96, 16, SPEED, *drift);
            130_577
        }
        Message::Ais(m) => return crate::ais_pgn::encode(m),
    };
    Some((pgn, w.0))
}

/// The priority a device usually sends a PGN at: 2 for the fast-changing ones, 6 otherwise.
pub fn priority(pgn: u32) -> u8 {
    match pgn {
        127_245 | 127_250 | 127_251 | 127_257 | 127_488 | 129_025 | 129_026 | 130_306 => 2,
        129_038 | 129_039 | 129_041 => 4,
        _ => 6,
    }
}

fn lat_lon(lat: Option<f64>, lon: Option<f64>) -> Option<LatLon> {
    match (lat, lon) {
        (Some(lat), Some(lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => {
            Some(LatLon { lat, lon })
        }
        _ => None,
    }
}

fn north_of(code: u8) -> Option<North> {
    match code {
        0 => Some(North::True),
        1 => Some(North::Magnetic),
        _ => None,
    }
}

fn north_code(n: North) -> u8 {
    match n {
        North::True => 0,
        North::Magnetic => 1,
    }
}

fn wind_reference_of(code: u8) -> Option<WindReference> {
    Some(match code {
        0 => WindReference::TrueNorth,
        1 => WindReference::Magnetic,
        2 => WindReference::Apparent,
        3 => WindReference::TrueBoat,
        4 => WindReference::TrueWater,
        _ => return None,
    })
}

fn wind_reference_code(r: WindReference) -> u8 {
    match r {
        WindReference::TrueNorth => 0,
        WindReference::Magnetic => 1,
        WindReference::Apparent => 2,
        WindReference::TrueBoat => 3,
        WindReference::TrueWater => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Option<f64>, b: f64, within: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() <= within)
    }

    #[test]
    fn a_position_from_bytes() {
        // canboat's example of 129025: 47.6 N, 122.4 W.
        let lat: i32 = 476_000_000;
        let lon: i32 = -1_224_000_000;
        let mut data = lat.to_le_bytes().to_vec();
        data.extend_from_slice(&lon.to_le_bytes());
        let Some(Message::Position { position: Some(p) }) = decode(129_025, &data) else {
            panic!("no position")
        };
        assert!((p.lat - 47.6).abs() < 1e-9 && (p.lon + 122.4).abs() < 1e-9);
    }

    #[test]
    fn not_available_is_none() {
        // A signed field's "no value" is its largest number (0x7FFFFFFF), not all ones.
        let none = [0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF, 0xFF, 0x7F];
        let Some(Message::Position { position }) = decode(129_025, &none) else {
            panic!()
        };
        assert_eq!(position, None);
        let Some(Message::Wind { speed, angle, .. }) =
            decode(130_306, &[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFA, 0xFF, 0xFF])
        else {
            panic!()
        };
        assert_eq!((speed, angle), (None, None));
    }

    #[test]
    fn apparent_wind_both_ways() {
        let m = Message::Wind {
            speed: Some(7.2),
            angle: Some(5.5),
            reference: Some(WindReference::Apparent),
        };
        let (pgn, data) = encode(&m).unwrap();
        assert_eq!((pgn, data.len()), (130_306, 8));
        let Some(Message::Wind {
            speed,
            angle,
            reference,
        }) = decode(pgn, &data)
        else {
            panic!()
        };
        assert!(close(speed, 7.2, 0.005) && close(angle, 5.5, 5e-5));
        assert_eq!(reference, Some(WindReference::Apparent));
    }

    #[test]
    fn a_gnss_fix_both_ways() {
        let m = Message::Gnss {
            position: Some(LatLon {
                lat: 47.612_345_678,
                lon: -122.398_765_432,
            }),
            altitude: Some(3.5),
            method: Some(GnssMethod::Gnss),
            satellites: Some(9),
            hdop: Some(0.9),
        };
        let (pgn, data) = encode(&m).unwrap();
        let Some(
            got @ Message::Gnss {
                position: Some(p), ..
            },
        ) = decode(pgn, &data)
        else {
            panic!()
        };
        assert!((p.lat - 47.612_345_678).abs() < 1e-12 && (p.lon + 122.398_765_432).abs() < 1e-12);
        assert_eq!(encode(&got), Some((pgn, data)));
    }

    #[test]
    fn depth_and_engine() {
        let (pgn, data) = encode(&Message::Depth {
            depth: Some(12.34),
            offset: Some(-0.5),
        })
        .unwrap();
        let Some(Message::Depth { depth, offset }) = decode(pgn, &data) else {
            panic!()
        };
        assert!(close(depth, 12.34, 0.005) && close(offset, -0.5, 0.0005));
        let (pgn, data) = encode(&Message::EngineRapid {
            instance: Some(0),
            speed: Some(2400.0 / 60.0),
            boost: None,
            trim: None,
        })
        .unwrap();
        let Some(Message::EngineRapid { speed, boost, .. }) = decode(pgn, &data) else {
            panic!()
        };
        assert!(close(speed, 40.0, 1e-9) && boost.is_none());
    }

    #[test]
    fn short_data_lacks_the_later_fields() {
        // An old device's 4-byte 128267.
        let Some(Message::Depth { depth, offset }) = decode(128_267, &[0, 0xE8, 0x03, 0, 0]) else {
            panic!()
        };
        assert!(close(depth, 10.0, 1e-9));
        assert_eq!(offset, None);
    }

    proptest::proptest! {
        #[test]
        fn never_panics_and_encoding_is_stable(
            pgn in proptest::sample::select(vec![
                126_992u32, 127_245, 127_250, 127_251, 127_257, 127_258, 127_488, 127_489, 127_505,
                127_506, 127_508, 128_259, 128_267, 128_275, 129_025, 129_026, 129_029,
                129_038, 129_039, 129_041, 129_283, 129_284, 129_539, 129_794, 129_809,
                129_810, 130_306, 130_310, 130_311, 130_312, 130_314, 130_316, 130_577,
            ]),
            data in proptest::collection::vec(proptest::num::u8::ANY, 0..80),
        ) {
            if let Some(first) = decode(pgn, &data) {
                // Everything these PGNs decode to has a PGN to go back to.
                let (p, bytes) = encode(&first).unwrap();
                let second = decode(p, &bytes).unwrap();
                proptest::prop_assert_eq!(encode(&second), Some((p, bytes)));
            }
        }
    }
}
