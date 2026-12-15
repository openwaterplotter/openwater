//! NMEA 2000 PGNs as Signal K deltas (ADR-0008 §1, FR-DAT-002): the same paths, in the same
//! SI units, as the Signal K server's own conversion (`n2k-signalk`, read as a specification
//! only), so a boat that moves to a Signal K server sees the same data.
//!
//! NMEA 2000 numbers its engines, batteries and tanks ("instances") from 0; they're kept
//! under those numbers (`propulsion.0`, `electrical.batteries.1`), as a Signal K server keeps
//! them, and the app names them (Engine 1, Battery 2).
//!
//! AIS PGNs are AIS messages, and go the way AIS from NMEA 0183 goes (`from_ais`).

use std::f64::consts::PI;

use n2k::{
    Fluid, GnssMethod, HumiditySource, Message, North, PressureSource, TemperatureSource,
    WindReference,
};

use crate::Source;
use crate::from0183::Values;
use crate::signalk::{Context, Delta, Path};

/// One PGN from `sender` (its address on the bus) on connection `label`, as a delta.
/// `$source` is the connection and the address, e.g. "c1.35". `None` when it carries nothing
/// we keep.
pub fn delta(
    message: &Message,
    source: Source,
    label: &str,
    sender: u8,
    unix_ms: i64,
) -> Option<Delta> {
    let label = format!("{label}.{sender}");
    if let Message::Ais(m) = message {
        // AIS's own `$source` ends ".AI"; here the sender's address says which device it is.
        let mut d = crate::from_ais::delta(m, false, source, &label, unix_ms)?;
        for u in &mut d.updates {
            u.label.clone_from(&label);
        }
        return Some(d);
    }
    let values = values(message);
    if values.0.is_empty() {
        return None;
    }
    Some(Delta {
        context: Context::OwnShip,
        updates: vec![crate::signalk::Update {
            source,
            label,
            timestamp: Some(unix_ms),
            values: values.0,
        }],
    })
}

fn values(message: &Message) -> Values {
    let mut v = Values(Vec::new());
    match message {
        Message::Rudder { position, .. } => v.at("steering.rudderAngle", *position),
        Message::Heading {
            heading,
            deviation,
            variation,
            reference,
        } => {
            match reference {
                Some(North::True) => v.number(Path::HeadingTrue, *heading),
                Some(North::Magnetic) => v.number(Path::HeadingMagnetic, *heading),
                None => {}
            }
            v.number(Path::MagneticDeviation, *deviation);
            v.number(Path::MagneticVariation, *variation);
        }
        Message::RateOfTurn { rate } => v.number(Path::RateOfTurn, *rate),
        Message::Attitude { yaw, pitch, roll } => {
            v.at("navigation.attitude.roll", *roll);
            v.at("navigation.attitude.pitch", *pitch);
            v.at("navigation.attitude.yaw", *yaw);
        }
        Message::Variation { variation } => v.number(Path::MagneticVariation, *variation),
        Message::EngineRapid {
            instance,
            speed,
            boost,
            trim,
        } => {
            let Some(e) = instance else { return v };
            v.at(&format!("propulsion.{e}.revolutions"), *speed);
            v.at(&format!("propulsion.{e}.boostPressure"), *boost);
            v.at(&format!("propulsion.{e}.drive.trimState"), *trim);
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
            let Some(e) = instance else { return v };
            for (leaf, value) in [
                ("oilPressure", oil_pressure),
                ("oilTemperature", oil_temperature),
                ("temperature", temperature),
                ("alternatorVoltage", alternator_voltage),
                ("fuel.rate", fuel_rate),
                ("runTime", run_time),
                ("coolantPressure", coolant_pressure),
                ("fuel.pressure", fuel_pressure),
                ("engineLoad", load),
                ("engineTorque", torque),
            ] {
                v.at(&format!("propulsion.{e}.{leaf}"), *value);
            }
        }
        Message::FluidLevel {
            instance,
            fluid,
            level,
            capacity,
        } => {
            let (Some(i), Some(name)) = (instance, fluid.and_then(tank)) else {
                return v;
            };
            v.at(&format!("tanks.{name}.{i}.currentLevel"), *level);
            v.at(&format!("tanks.{name}.{i}.capacity"), *capacity);
        }
        Message::DcStatus {
            instance,
            state_of_charge,
            state_of_health,
            time_remaining,
            remaining,
            ..
        } => {
            let Some(b) = instance else { return v };
            for (leaf, value) in [
                ("stateOfCharge", state_of_charge),
                ("stateOfHealth", state_of_health),
                ("timeRemaining", time_remaining),
                ("remaining", remaining),
            ] {
                v.at(&format!("electrical.batteries.{b}.capacity.{leaf}"), *value);
            }
        }
        Message::Battery {
            instance,
            voltage,
            current,
            temperature,
        } => {
            let Some(b) = instance else { return v };
            v.at(&format!("electrical.batteries.{b}.voltage"), *voltage);
            v.at(&format!("electrical.batteries.{b}.current"), *current);
            v.at(
                &format!("electrical.batteries.{b}.temperature"),
                *temperature,
            );
        }
        Message::Speed { water, .. } => v.at("navigation.speedThroughWater", *water),
        Message::Depth { depth, offset } => {
            v.at("environment.depth.belowTransducer", *depth);
            match (depth, offset) {
                (Some(d), Some(off)) if *off > 0.0 => {
                    v.at("environment.depth.belowSurface", Some(d + off));
                    v.at("environment.depth.surfaceToTransducer", Some(*off));
                }
                (Some(d), Some(off)) if *off < 0.0 => {
                    v.at("environment.depth.belowKeel", Some(d + off));
                    v.at("environment.depth.transducerToKeel", Some(-off));
                }
                _ => {}
            }
        }
        Message::DistanceLog { log, trip } => {
            v.at("navigation.log", *log);
            v.at("navigation.trip.log", *trip);
        }
        Message::Position { position } => v.position(*position),
        Message::CogSog {
            reference,
            cog,
            sog,
        } => {
            course(&mut v, *reference, *cog);
            v.number(Path::SpeedOverGround, *sog);
        }
        Message::Gnss {
            position,
            altitude,
            method,
            satellites,
            hdop,
        } => {
            // No fix: nothing, so the last position grows stale (FR-DAT-005).
            if *method == Some(GnssMethod::NoFix) {
                return v;
            }
            v.position(*position);
            if let Some(q) = method.and_then(method_quality) {
                v.text(Path::GnssMethodQuality, q);
            }
            v.number(Path::GnssSatellites, satellites.map(f64::from));
            v.number(Path::GnssHorizontalDilution, *hdop);
            v.number(Path::GnssAntennaAltitude, *altitude);
        }
        Message::CrossTrack { xte } => v.at("navigation.courseGreatCircle.crossTrackError", *xte),
        Message::NavigationData {
            distance,
            reference,
            bearing,
            destination,
            closing_velocity,
        } => {
            let at = "navigation.courseGreatCircle.nextPoint";
            v.at(&format!("{at}.distance"), *distance);
            match reference {
                Some(North::True) => v.at(&format!("{at}.bearingTrue"), *bearing),
                Some(North::Magnetic) => v.at(&format!("{at}.bearingMagnetic"), *bearing),
                None => {}
            }
            v.at(&format!("{at}.velocityMadeGood"), *closing_velocity);
            if let Some(p) = destination {
                v.push(
                    Path::from(format!("{at}.position")),
                    crate::signalk::Value::Position(crate::signalk::Position {
                        latitude: p.lat,
                        longitude: p.lon,
                        altitude: None,
                    }),
                );
            }
        }
        Message::Dops { hdop } => v.number(Path::GnssHorizontalDilution, *hdop),
        Message::Wind {
            speed,
            angle,
            reference,
        } => {
            let (angle_path, speed_path, off_bow) = match reference {
                Some(WindReference::Apparent) => (
                    "environment.wind.angleApparent",
                    "environment.wind.speedApparent",
                    true,
                ),
                Some(WindReference::TrueWater) => (
                    "environment.wind.angleTrueWater",
                    "environment.wind.speedTrue",
                    true,
                ),
                Some(WindReference::TrueBoat) => (
                    "environment.wind.angleTrueGround",
                    "environment.wind.speedOverGround",
                    true,
                ),
                Some(WindReference::TrueNorth) => (
                    "environment.wind.directionTrue",
                    "environment.wind.speedOverGround",
                    false,
                ),
                Some(WindReference::Magnetic) => (
                    "environment.wind.directionMagnetic",
                    "environment.wind.speedOverGround",
                    false,
                ),
                None => return v,
            };
            // Off the bow, -π..π, negative to port, as Signal K has it.
            let angle = angle.map(|a| if off_bow && a > PI { a - 2.0 * PI } else { a });
            v.number(Path::from(angle_path.to_string()), angle);
            v.at(speed_path, *speed);
        }
        Message::EnvironmentOld {
            water_temperature,
            outside_temperature,
            pressure,
        } => {
            v.at("environment.water.temperature", *water_temperature);
            v.at("environment.outside.temperature", *outside_temperature);
            v.at("environment.outside.pressure", *pressure);
        }
        Message::Environment {
            temperature_source,
            temperature,
            humidity_source,
            humidity,
            pressure,
        } => {
            if let Some(path) = temperature_source.and_then(|s| temperature_path(s, 0)) {
                v.at(&path, *temperature);
            }
            match humidity_source {
                Some(HumiditySource::Inside) => {
                    v.at("environment.inside.relativeHumidity", *humidity);
                }
                Some(HumiditySource::Outside) => {
                    v.at("environment.outside.relativeHumidity", *humidity);
                }
                _ => {}
            }
            v.at("environment.outside.pressure", *pressure);
        }
        Message::Temperature {
            instance,
            source,
            actual,
            ..
        } => {
            if let Some(path) = source.and_then(|s| temperature_path(s, instance.unwrap_or(0))) {
                v.at(&path, *actual);
            }
        }
        Message::Pressure {
            source, pressure, ..
        } => {
            if *source == Some(PressureSource::Atmospheric) {
                v.at("environment.outside.pressure", *pressure);
            }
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
            course(&mut v, *reference, *cog);
            v.number(Path::SpeedOverGround, *sog);
            match reference {
                Some(North::True) => {
                    v.number(Path::HeadingTrue, *heading);
                    v.at("environment.current.setTrue", *set);
                }
                Some(North::Magnetic) => {
                    v.number(Path::HeadingMagnetic, *heading);
                    v.at("environment.current.setMagnetic", *set);
                }
                None => {}
            }
            v.at("navigation.speedThroughWater", *water_speed);
            v.at("environment.current.drift", *drift);
        }
        // The time, as NMEA 0183's ZDA: nothing for the store (yet).
        Message::SystemTime { .. } | Message::Ais(_) => {}
    }
    v
}

fn course(v: &mut Values, reference: Option<North>, cog: Option<f64>) {
    match reference {
        Some(North::True) => v.number(Path::CourseOverGroundTrue, cog),
        Some(North::Magnetic) => v.number(Path::CourseOverGroundMagnetic, cog),
        None => {}
    }
}

/// A tank's Signal K name from NMEA 2000's fluid type.
fn tank(fluid: Fluid) -> Option<&'static str> {
    Some(match fluid {
        Fluid::Fuel => "fuel",
        Fluid::FreshWater => "freshWater",
        Fluid::GrayWater => "wasteWater",
        Fluid::LiveWell => "liveWell",
        Fluid::Oil => "lubrication",
        Fluid::BlackWater => "blackWater",
        _ => return None,
    })
}

/// Where a temperature from `source` (PGN 130312's source) goes.
fn temperature_path(source: TemperatureSource, instance: u8) -> Option<String> {
    use TemperatureSource as S;
    Some(
        match source {
            S::Sea => "environment.water.temperature",
            S::Outside => "environment.outside.temperature",
            S::Inside => "environment.inside.temperature",
            S::EngineRoom => "environment.inside.engineRoom.temperature",
            S::MainCabin => "environment.inside.mainCabin.temperature",
            S::Refrigeration => "environment.inside.refrigerator.temperature",
            S::Heating => "environment.inside.heating.temperature",
            S::DewPoint => "environment.outside.dewPointTemperature",
            S::Freezer => "environment.inside.freezer.temperature",
            S::ExhaustGas => return Some(format!("propulsion.{instance}.exhaustTemperature")),
            _ => return None,
        }
        .to_string(),
    )
}

/// PGN 129029's method as Signal K's `navigation.gnss.methodQuality` words (as NMEA 0183's
/// fix qualities are, `from0183::method_quality`).
fn method_quality(method: GnssMethod) -> Option<&'static str> {
    use GnssMethod as M;
    Some(match method {
        M::Gnss => "GNSS Fix",
        M::Dgnss => "DGNSS fix",
        M::Precise => "Precise GNSS",
        M::RtkFixed => "RTK fixed integer",
        M::RtkFloat => "RTK float",
        M::Estimated => "Estimated (DR) mode",
        M::Manual => "Manual input",
        M::Simulated => "Simulator mode",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use nmea0183::LatLon;

    use super::*;
    use crate::signalk::Value;

    fn values_of(m: &Message) -> Vec<(String, Value)> {
        delta(m, Source::default(), "c1", 35, 0)
            .map(|d| {
                d.updates
                    .into_iter()
                    .flat_map(|u| u.values)
                    .map(|v| (v.path.as_str().to_string(), v.value))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn number(values: &[(String, Value)], path: &str) -> Option<f64> {
        values.iter().find_map(|(p, v)| match v {
            Value::Number(n) if p == path => Some(*n),
            _ => None,
        })
    }

    #[test]
    fn the_source_is_the_connection_and_the_sender() {
        let d = delta(
            &Message::RateOfTurn { rate: Some(0.01) },
            Source::default(),
            "c1",
            35,
            0,
        )
        .unwrap();
        assert_eq!(d.updates[0].label, "c1.35");
    }

    #[test]
    fn apparent_wind_is_off_the_bow_signed() {
        let v = values_of(&Message::Wind {
            speed: Some(6.0),
            angle: Some(1.5 * PI),
            reference: Some(WindReference::Apparent),
        });
        assert!((number(&v, "environment.wind.angleApparent").unwrap() + 0.5 * PI).abs() < 1e-9);
        assert_eq!(number(&v, "environment.wind.speedApparent"), Some(6.0));
    }

    #[test]
    fn instances_are_numbers() {
        let v = values_of(&Message::Battery {
            instance: Some(1),
            voltage: Some(12.8),
            current: Some(-6.9),
            temperature: None,
        });
        assert_eq!(number(&v, "electrical.batteries.1.voltage"), Some(12.8));
        let v = values_of(&Message::FluidLevel {
            instance: Some(0),
            fluid: Some(Fluid::FreshWater),
            level: Some(0.5),
            capacity: Some(0.2),
        });
        assert_eq!(number(&v, "tanks.freshWater.0.currentLevel"), Some(0.5));
        let v = values_of(&Message::EngineRapid {
            instance: Some(0),
            speed: Some(40.0),
            boost: None,
            trim: None,
        });
        assert_eq!(number(&v, "propulsion.0.revolutions"), Some(40.0));
    }

    #[test]
    fn no_fix_gives_nothing() {
        let fix = |method| Message::Gnss {
            position: Some(LatLon {
                lat: 47.6,
                lon: -122.4,
            }),
            altitude: None,
            method,
            satellites: Some(8),
            hdop: Some(1.0),
        };
        assert!(values_of(&fix(Some(GnssMethod::NoFix))).is_empty());
        let v = values_of(&fix(Some(GnssMethod::Gnss)));
        assert!(v.iter().any(|(p, _)| p == "navigation.position"));
        assert_eq!(number(&v, "navigation.gnss.satellites"), Some(8.0));
    }

    #[test]
    fn a_ship_from_ais() {
        let m = ais::Message {
            repeat: 0,
            mmsi: 366_123_456,
            body: ais::Body::ClassA {
                kind: ais::ClassAKind::Scheduled,
                report: ais::Position {
                    position: Some(LatLon {
                        lat: 47.6,
                        lon: -122.4,
                    }),
                    sog_knots: Some(10.0),
                    ..ais::Position::default()
                },
            },
        };
        let d = delta(&Message::Ais(m), Source::default(), "c1", 43, 0).unwrap();
        assert_eq!(d.context, Context::Mmsi(366_123_456));
        assert_eq!(d.updates[0].label, "c1.43");
    }

    /// Each PGN to the Signal K paths it fills, with the numbers it gives them.
    #[test]
    fn every_pgn_to_its_paths() {
        let here = Some(LatLon {
            lat: 47.6,
            lon: -122.4,
        });
        let cases: Vec<(Message, Vec<(&str, f64)>)> = vec![
            (
                Message::Heading {
                    heading: Some(1.0),
                    deviation: Some(0.01),
                    variation: Some(-0.27),
                    reference: Some(North::Magnetic),
                },
                vec![
                    ("navigation.headingMagnetic", 1.0),
                    ("navigation.magneticDeviation", 0.01),
                    ("navigation.magneticVariation", -0.27),
                ],
            ),
            (
                Message::Attitude {
                    yaw: Some(0.1),
                    pitch: Some(0.02),
                    roll: Some(-0.2),
                },
                vec![
                    ("navigation.attitude.roll", -0.2),
                    ("navigation.attitude.pitch", 0.02),
                    ("navigation.attitude.yaw", 0.1),
                ],
            ),
            (
                Message::EngineDynamic {
                    instance: Some(1),
                    oil_pressure: Some(300_000.0),
                    oil_temperature: None,
                    temperature: Some(350.0),
                    alternator_voltage: Some(14.1),
                    fuel_rate: None,
                    run_time: Some(3600.0),
                    coolant_pressure: None,
                    fuel_pressure: None,
                    load: Some(0.5),
                    torque: None,
                },
                vec![
                    ("propulsion.1.oilPressure", 300_000.0),
                    ("propulsion.1.temperature", 350.0),
                    ("propulsion.1.alternatorVoltage", 14.1),
                    ("propulsion.1.runTime", 3600.0),
                    ("propulsion.1.engineLoad", 0.5),
                ],
            ),
            (
                Message::DcStatus {
                    instance: Some(0),
                    dc_type: None,
                    state_of_charge: Some(0.8),
                    state_of_health: None,
                    time_remaining: Some(7200.0),
                    ripple: Some(0.1),
                    remaining: None,
                },
                vec![
                    ("electrical.batteries.0.capacity.stateOfCharge", 0.8),
                    ("electrical.batteries.0.capacity.timeRemaining", 7200.0),
                ],
            ),
            (
                Message::Depth {
                    depth: Some(10.0),
                    offset: Some(0.5),
                },
                vec![
                    ("environment.depth.belowTransducer", 10.0),
                    ("environment.depth.belowSurface", 10.5),
                    ("environment.depth.surfaceToTransducer", 0.5),
                ],
            ),
            (
                Message::DistanceLog {
                    log: Some(1000.0),
                    trip: Some(20.0),
                },
                vec![("navigation.log", 1000.0), ("navigation.trip.log", 20.0)],
            ),
            (
                Message::CogSog {
                    reference: Some(North::True),
                    cog: Some(2.0),
                    sog: Some(3.0),
                },
                vec![
                    ("navigation.courseOverGroundTrue", 2.0),
                    ("navigation.speedOverGround", 3.0),
                ],
            ),
            (
                Message::CrossTrack { xte: Some(-12.0) },
                vec![("navigation.courseGreatCircle.crossTrackError", -12.0)],
            ),
            (
                Message::NavigationData {
                    distance: Some(500.0),
                    reference: Some(North::True),
                    bearing: Some(1.5),
                    destination: here,
                    closing_velocity: Some(2.0),
                },
                vec![
                    ("navigation.courseGreatCircle.nextPoint.distance", 500.0),
                    ("navigation.courseGreatCircle.nextPoint.bearingTrue", 1.5),
                    (
                        "navigation.courseGreatCircle.nextPoint.velocityMadeGood",
                        2.0,
                    ),
                ],
            ),
            (
                // Referenced to north: a direction, 0-2π, not folded to off the bow.
                Message::Wind {
                    speed: Some(5.0),
                    angle: Some(4.0),
                    reference: Some(WindReference::TrueNorth),
                },
                vec![
                    ("environment.wind.directionTrue", 4.0),
                    ("environment.wind.speedOverGround", 5.0),
                ],
            ),
            (
                Message::EnvironmentOld {
                    water_temperature: Some(285.0),
                    outside_temperature: Some(290.0),
                    pressure: Some(101_300.0),
                },
                vec![
                    ("environment.water.temperature", 285.0),
                    ("environment.outside.temperature", 290.0),
                    ("environment.outside.pressure", 101_300.0),
                ],
            ),
            (
                Message::Environment {
                    temperature_source: Some(TemperatureSource::Inside),
                    temperature: Some(293.0),
                    humidity_source: Some(HumiditySource::Outside),
                    humidity: Some(0.6),
                    pressure: None,
                },
                vec![
                    ("environment.inside.temperature", 293.0),
                    ("environment.outside.relativeHumidity", 0.6),
                ],
            ),
            (
                // An exhaust temperature is the engine's, by the sensor's instance.
                Message::Temperature {
                    instance: Some(1),
                    source: Some(TemperatureSource::ExhaustGas),
                    actual: Some(600.0),
                    set: None,
                },
                vec![("propulsion.1.exhaustTemperature", 600.0)],
            ),
            (
                Message::Pressure {
                    instance: Some(0),
                    source: Some(PressureSource::Atmospheric),
                    pressure: Some(101_000.0),
                },
                vec![("environment.outside.pressure", 101_000.0)],
            ),
            (
                Message::Direction {
                    reference: Some(North::Magnetic),
                    cog: Some(1.0),
                    sog: Some(2.0),
                    heading: Some(1.1),
                    water_speed: Some(1.8),
                    set: Some(3.0),
                    drift: Some(0.4),
                },
                vec![
                    ("navigation.courseOverGroundMagnetic", 1.0),
                    ("navigation.speedOverGround", 2.0),
                    ("navigation.headingMagnetic", 1.1),
                    ("environment.current.setMagnetic", 3.0),
                    ("navigation.speedThroughWater", 1.8),
                    ("environment.current.drift", 0.4),
                ],
            ),
        ];
        for (message, expected) in cases {
            let v = values_of(&message);
            let numbers = v.iter().filter(|(_, v)| matches!(v, Value::Number(_)));
            assert_eq!(numbers.count(), expected.len(), "{message:?} gave {v:?}");
            for (path, n) in expected {
                assert_eq!(number(&v, path), Some(n), "{path} from {message:?}");
            }
        }
    }

    #[test]
    fn what_has_no_path_gives_nothing() {
        for m in [
            // No tank name for gasoline in Signal K's list; no instance, nowhere to put it.
            Message::FluidLevel {
                instance: Some(0),
                fluid: Some(Fluid::Gasoline),
                level: Some(0.5),
                capacity: None,
            },
            Message::Battery {
                instance: None,
                voltage: Some(12.0),
                current: None,
                temperature: None,
            },
            Message::Pressure {
                instance: Some(0),
                source: Some(PressureSource::Hydraulic),
                pressure: Some(1e6),
            },
            Message::SystemTime {
                date: Some(20_000),
                time: Some(0.0),
            },
        ] {
            assert!(delta(&m, Source::default(), "c1", 1, 0).is_none(), "{m:?}");
        }
    }

    #[test]
    fn depth_with_a_keel_offset() {
        let v = values_of(&Message::Depth {
            depth: Some(10.0),
            offset: Some(-1.5),
        });
        assert_eq!(number(&v, "environment.depth.belowKeel"), Some(8.5));
    }
}
