//! Known answers from another implementation: canboatjs's test fixtures, the bytes
//! in `testdata/canboatjs.txt`, decoded here and checked against the values canboatjs's tests
//! expect. Our own round trips only show that `encode` and `decode` agree with each other; these
//! show that both agree with what devices on a real bus send.
//!
//! canboatjs gives angles in radians, speeds in m/s, temperatures in kelvin and pressures in
//! pascals, as `Message` does. AIS PGNs become `ais::Message`, in degrees and knots.

use crate::PressureSource;
use crate::{Assembler, CanId, Fluid, Frame, GnssMethod, Message, North, TemperatureSource};
use crate::{WindReference, decode};
use ais::{Body, ClassAKind, Part, Size};
use units::MS_PER_KNOT;

const FIXTURES: &str = include_str!("../testdata/canboatjs.txt");

/// The fixture `name`'s bytes.
fn bytes(name: &str) -> Vec<u8> {
    let line = FIXTURES
        .lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("no fixture {name}"));
    line.split(',')
        .map(|b| u8::from_str_radix(b.trim(), 16).unwrap())
        .collect()
}

/// The fixture `name` decoded as PGN `pgn`, which is the name up to any `-a`/`-b`.
fn decoded(name: &str) -> Message {
    let pgn = name.split('-').next().unwrap().parse().unwrap();
    decode(pgn, &bytes(name)).unwrap_or_else(|| panic!("{name} not decoded"))
}

/// `a` is `b`, to the last digit canboatjs gives.
#[track_caller]
fn near(a: Option<f64>, b: f64, within: f64) {
    let a = a.unwrap_or_else(|| panic!("None, expected {b}"));
    assert!((a - b).abs() <= within, "{a} isn't {b}");
}

fn ais(name: &str) -> ais::Message {
    let Message::Ais(m) = decoded(name) else {
        panic!("{name} isn't AIS")
    };
    m
}

#[test]
fn engine() {
    let Message::EngineDynamic {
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
    } = decoded("127489-a")
    else {
        panic!()
    };
    assert_eq!(instance, Some(0));
    near(oil_pressure, 158_300.0, 1e-6);
    near(temperature, 296.67, 1e-9);
    near(alternator_voltage, 13.82, 1e-9);
    near(run_time, 600.0, 1e-9);
    assert_eq!(
        (oil_temperature, fuel_rate, coolant_pressure, fuel_pressure),
        (None, None, None, None)
    );
    assert_eq!((load, torque), (None, None));

    let Message::EngineDynamic {
        oil_pressure,
        temperature,
        alternator_voltage,
        run_time,
        ..
    } = decoded("127489-b")
    else {
        panic!()
    };
    near(oil_pressure, 393_000.0, 1e-6);
    near(temperature, 330.43, 1e-9);
    assert_eq!((alternator_voltage, run_time), (None, None));
}

#[test]
fn tank_battery_and_dc() {
    let Message::FluidLevel {
        instance,
        fluid,
        level,
        capacity,
    } = decoded("127505")
    else {
        panic!()
    };
    assert_eq!((instance, fluid), (Some(0), Some(Fluid::Fuel)));
    near(level, 0.56264, 1e-9);
    near(capacity, 0.049, 1e-12);

    let Message::DcStatus {
        instance,
        state_of_charge,
        state_of_health,
        time_remaining,
        ripple,
        remaining,
        ..
    } = decoded("127506")
    else {
        panic!()
    };
    assert_eq!(instance, Some(3));
    near(state_of_charge, 1.0, 1e-9);
    near(time_remaining, 1200.0, 1e-9);
    assert_eq!((state_of_health, ripple, remaining), (None, None, None));

    let Message::Battery {
        instance,
        voltage,
        current,
        temperature,
    } = decoded("127508")
    else {
        panic!()
    };
    assert_eq!(instance, Some(1));
    near(voltage, 14.62, 1e-9);
    assert_eq!((current, temperature), (None, None));
}

#[test]
fn heading_depth_and_wind() {
    let Message::Heading {
        heading,
        deviation,
        variation,
        reference,
    } = decoded("127250")
    else {
        panic!()
    };
    near(heading, 2.46, 1e-9);
    assert_eq!(
        (deviation, variation, reference),
        (None, None, Some(North::Magnetic))
    );

    let Message::Depth { depth, offset } = decoded("128267") else {
        panic!()
    };
    near(depth, 4.46, 1e-9);
    near(offset, 0.121, 1e-9);

    let Message::Wind {
        speed,
        angle,
        reference,
    } = decoded("130306")
    else {
        panic!()
    };
    near(speed, 6.38, 1e-9);
    near(angle, 0.4014, 1e-9);
    assert_eq!(reference, Some(WindReference::Apparent));
}

#[test]
fn position_course_and_speed() {
    let Message::Position { position: Some(p) } = decoded("129025-a") else {
        panic!()
    };
    near(Some(p.lat), 39.070_093, 1e-9);
    near(Some(p.lon), -76.464_044_5, 1e-9);
    assert_eq!(decoded("129025-b"), Message::Position { position: None });

    let Message::CogSog {
        reference,
        cog,
        sog,
    } = decoded("129026")
    else {
        panic!()
    };
    assert_eq!(reference, Some(North::True));
    near(cog, 2.0961, 1e-9);
    near(sog, 2.46, 1e-9);

    let Message::Direction {
        reference,
        cog,
        sog,
        heading,
        water_speed,
        set,
        drift,
    } = decoded("130577")
    else {
        panic!()
    };
    assert_eq!(reference, Some(North::True));
    near(cog, 2.0961, 1e-9);
    near(sog, 2.46, 1e-9);
    near(set, 2.0914, 1e-9);
    near(drift, 2.45, 1e-9);
    assert_eq!((heading, water_speed), (None, None));
}

#[test]
fn gnss_in_one_message() {
    let Message::Gnss {
        position: Some(p),
        altitude,
        method,
        satellites,
        hdop,
    } = decoded("129029-a")
    else {
        panic!()
    };
    near(Some(p.lat), 39.070_087_5, 1e-7);
    near(Some(p.lon), -76.464_031_9, 1e-7);
    assert_eq!(
        (altitude, method, satellites),
        (None, Some(GnssMethod::Dgnss), Some(18))
    );
    near(hdop, 0.65, 1e-9);
}

#[test]
fn gnss_from_a_fast_packet() {
    // A GPS's 129029 as candump printed it off a real bus: seven frames to one packet.
    let mut assembler = Assembler::default();
    let mut packets = FIXTURES.lines().filter_map(|l| {
        let mut words = l.strip_prefix("can0")?.split_whitespace();
        let id = CanId::from_raw(u32::from_str_radix(words.next()?, 16).unwrap());
        let data = words
            .skip(1)
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        assembler.add(&Frame { id, data })
    });
    let packet = packets.next().expect("no packet");
    assert!(packets.next().is_none());
    assert_eq!((packet.id.pgn, packet.id.source), (129_029, 35));

    let Some(Message::Gnss {
        position: Some(p),
        altitude,
        method,
        satellites,
        hdop,
    }) = decode(packet.id.pgn, &packet.data)
    else {
        panic!()
    };
    near(Some(p.lat), 42.491_316_6, 1e-7);
    near(Some(p.lon), -70.885_073_3, 1e-7);
    near(altitude, 41.4, 1e-6);
    assert_eq!((method, satellites), (Some(GnssMethod::Dgnss), Some(10)));
    near(hdop, 0.9, 1e-9);
}

#[test]
fn navigation_data() {
    let Message::NavigationData {
        distance,
        reference,
        bearing,
        destination: Some(d),
        closing_velocity,
    } = decoded("129284")
    else {
        panic!()
    };
    near(distance, 3234.0, 1e-9);
    assert_eq!(reference, Some(North::True));
    near(bearing, 2.0961, 1e-9);
    near(Some(d.lat), 39.055_474_3, 1e-9);
    near(Some(d.lon), -76.431_630_3, 1e-9);
    near(closing_velocity, 2.46, 1e-9);
}

#[test]
fn humidity_and_temperature() {
    let Message::Environment {
        temperature_source,
        temperature,
        humidity_source,
        humidity,
        pressure,
    } = decoded("130311")
    else {
        panic!()
    };
    near(humidity, 0.56068, 1e-9);
    assert_eq!((temperature, pressure), (None, None));
    // Sent as all ones: not available.
    assert_eq!((temperature_source, humidity_source), (None, None));

    let Message::Temperature {
        instance,
        source,
        actual,
        set,
    } = decoded("130316-a")
    else {
        panic!()
    };
    assert_eq!(
        (instance, source),
        (Some(101), Some(TemperatureSource::Outside))
    );
    near(actual, 281.65, 1e-9);
    assert_eq!(set, None);
    let Message::Temperature { actual, set, .. } = decoded("130316-b") else {
        panic!()
    };
    assert_eq!((actual, set), (None, None));
}

#[test]
fn ais_positions() {
    let m = ais("129038");
    assert_eq!(m.mmsi, 367_306_490);
    let Body::ClassA {
        kind: ClassAKind::Scheduled,
        report,
    } = m.body
    else {
        panic!("{:?}", m.body)
    };
    let p = report.position.unwrap();
    near(Some(p.lat), 39.241_965, 1e-9);
    near(Some(p.lon), -76.537_994_9, 1e-9);
    near(report.cog_deg, 5.4297_f64.to_degrees(), 1e-9);
    near(report.sog_knots, 1.95 / MS_PER_KNOT, 1e-9);
    assert_eq!(report.heading_deg, None);

    let m = ais("129039");
    assert_eq!(m.mmsi, 338_184_312);
    let Body::ClassB(report) = m.body else {
        panic!("{:?}", m.body)
    };
    let p = report.position.unwrap();
    near(Some(p.lat), 39.070_026_7, 1e-9);
    near(Some(p.lon), -76.464_003_2, 1e-9);
    near(report.cog_deg, 2.1206_f64.to_degrees(), 1e-9);
    near(report.sog_knots, 2.46 / MS_PER_KNOT, 1e-9);
}

#[test]
fn ais_static_data() {
    let m = ais("129794");
    assert_eq!(m.mmsi, 367_307_850);
    let Body::StaticVoyage(d) = m.body else {
        panic!("{:?}", m.body)
    };
    assert_eq!(d.imo, None);
    assert_eq!(d.call_sign.as_deref(), Some("WDD9171"));
    assert_eq!(d.name.as_deref(), Some("ATLANTIC COAST"));
    assert_eq!(d.ship_type, Some(52), "a tug");
    // 30 m long, 7 m wide, the antenna 0 m from the starboard side and 9 m from the bow.
    assert_eq!(
        d.size,
        Some(Size {
            to_bow: 9,
            to_stern: 21,
            to_port: 7,
            to_starboard: 0
        })
    );
    near(d.draught_m, 4.2, 1e-9);
    assert_eq!(d.destination.as_deref(), Some("BALTIMORE"));

    let m = ais("129809");
    assert_eq!(m.mmsi, 338_184_312);
    let Body::ClassBStatic {
        part: Part::A,
        details,
    } = m.body
    else {
        panic!("{:?}", m.body)
    };
    assert_eq!(details.name.as_deref(), Some("WILHELM"));

    let m = ais("129810");
    assert_eq!(m.mmsi, 338_254_261);
    let Body::ClassBStatic {
        part: Part::B,
        details,
    } = m.body
    else {
        panic!("{:?}", m.body)
    };
    assert_eq!(details.ship_type, Some(37), "a pleasure craft");
    assert_eq!(details.call_sign, None, "sent as all @");
    // 14 m long, 27 m wide (as sent), 25 m from the starboard side, 6 m from the bow.
    assert_eq!(
        details.size,
        Some(Size {
            to_bow: 6,
            to_stern: 8,
            to_port: 2,
            to_starboard: 25
        })
    );
}

#[test]
fn time_steering_and_attitude() {
    let Message::SystemTime { date, time } = decoded("126992") else {
        panic!()
    };
    assert_eq!(date, Some(17_271), "2017-04-15, in days from 1970");
    near(time, 53_877.0, 1e-9);

    let Message::Rudder { instance, position } = decoded("127245") else {
        panic!()
    };
    assert_eq!(instance, Some(252));
    near(position, -0.0029, 1e-9);

    let Message::RateOfTurn { rate } = decoded("127251") else {
        panic!()
    };
    near(rate, 0.000_691_031_3, 1e-10);

    let Message::Attitude { yaw, pitch, roll } = decoded("127257") else {
        panic!()
    };
    near(yaw, 2.46, 1e-9);
    near(pitch, 0.0303, 1e-9);
    near(roll, 0.0001, 1e-9);

    let Message::Variation { variation } = decoded("127258") else {
        panic!()
    };
    near(variation, -0.1955, 1e-9);
}

#[test]
fn engine_log_and_speed_with_fields_not_available() {
    let Message::EngineRapid {
        instance,
        speed,
        boost,
        trim,
    } = decoded("127488")
    else {
        panic!()
    };
    assert_eq!(instance, Some(1), "dual engine starboard");
    near(speed, 0.0, 1e-9);
    assert_eq!((boost, trim), (None, None));

    let Message::Speed { water, ground } = decoded("128259") else {
        panic!()
    };
    near(water, 0.0, 1e-9);
    assert_eq!(ground, None);

    let Message::DistanceLog { log, trip } = decoded("128275") else {
        panic!()
    };
    near(log, 0.0, 1e-9);
    near(trip, 0.0, 1e-9);
}

#[test]
fn cross_track_and_dops() {
    let Message::CrossTrack { xte } = decoded("129283") else {
        panic!()
    };
    near(xte, -0.75, 1e-9);

    let Message::Dops { hdop } = decoded("129539") else {
        panic!()
    };
    near(hdop, 0.79, 1e-9);
}

#[test]
fn environment_temperature_and_pressure() {
    let Message::EnvironmentOld {
        water_temperature,
        outside_temperature,
        pressure,
    } = decoded("130310")
    else {
        panic!()
    };
    assert_eq!(water_temperature, None);
    near(outside_temperature, 300.85, 1e-9);
    near(pressure, 101_000.0, 1e-6);

    let Message::Temperature {
        instance,
        source,
        actual,
        set,
    } = decoded("130312")
    else {
        panic!()
    };
    assert_eq!(
        (instance, source),
        (Some(0), Some(TemperatureSource::EngineRoom))
    );
    near(actual, 273.15, 1e-9);
    assert_eq!(set, None);

    let Message::Pressure {
        instance,
        source,
        pressure,
    } = decoded("130314")
    else {
        panic!()
    };
    assert_eq!(
        (instance, source),
        (Some(0), Some(PressureSource::Hydraulic))
    );
    near(pressure, 93_633.0, 1e-6);
}

#[test]
fn ais_aid_to_navigation() {
    let m = ais("129041");
    assert_eq!(m.mmsi, 993_672_312);
    let Body::Aton {
        report,
        details,
        aton,
    } = m.body
    else {
        panic!("{:?}", m.body)
    };
    let p = report.position.unwrap();
    near(Some(p.lat), 39.216_066_7, 1e-9);
    near(Some(p.lon), -76.529_583_2, 1e-9);
    assert_eq!(aton.kind, 13, "a fixed beacon, port hand");
    assert!(aton.virtual_aid && !aton.off_position);
    assert_eq!(details.name.as_deref(), Some("SC"), "the padding trimmed");
}
