//! One second's worth of NMEA 0183 for the simulated boat (FR-SIM-002): the GPS and heading
//! sentences, built with the core's own encoders (RMC, GGA, GLL, VTG, HDT, HDG, GSA, GSV,
//! ZDA), and the other instruments' sentences further down.

use nmea0183::{
    Date, FixMode, FixQuality, FixType, Gga, Gll, Gsa, Gsv, Hdg, Hdt, LatLon, Message, Rmc,
    SatelliteInfo, Talker, UtcTime, Vtg, Zda, encode,
};

use std::collections::BTreeMap;

use serde_json::Value;

use crate::instruments::{ALARMS, Instruments, Protocol, ZONES};
use crate::vessel::Vessel;

/// Talker IDs a real installation would use: GNSS receiver, gyro, magnetic compass.
const GPS: Talker = Talker::GP;
const GYRO: Talker = Talker::HE;
const COMPASS: Talker = Talker::HC;

/// A fixed, plausible sky: (satellite ID, elevation, azimuth, SNR). Good enough for
/// the GPS status view; the faults panel (FR-SIM-005) will degrade it later.
const SKY: [(u16, u8, u16, u8); 8] = [
    (2, 62, 41, 45),
    (5, 34, 112, 41),
    (12, 71, 205, 47),
    (15, 18, 290, 33),
    (19, 45, 158, 43),
    (24, 27, 330, 38),
    (25, 9, 72, 29),
    (29, 52, 263, 44),
];
const HDOP: f64 = 0.9;

/// Everything we send each second, in the order a typical receiver sends it.
///
/// `variation_deg` is the magnetic variation (east positive), used for HDG and RMC.
pub fn all(v: &Vessel, date: Date, time: UtcTime, variation_deg: f64) -> Vec<String> {
    let position = Some(LatLon {
        lat: v.lat,
        lon: v.lon,
    });
    let satellites: Vec<SatelliteInfo> = SKY
        .iter()
        .map(|&(id, elevation, azimuth, snr)| SatelliteInfo {
            id,
            elevation_deg: Some(elevation),
            azimuth_deg: Some(azimuth),
            snr_db: Some(snr),
        })
        .collect();

    let mut out = vec![
        encode(
            GPS,
            &Message::Rmc(Rmc {
                time: Some(time),
                position,
                sog_knots: Some(v.sog_knots),
                cog_true_deg: Some(v.heading_deg),
                date: Some(date),
                magnetic_variation_deg: Some(variation_deg),
                mode: Some(FixMode::Autonomous),
            }),
        ),
        encode(
            GPS,
            &Message::Gga(Gga {
                time: Some(time),
                position,
                quality: FixQuality::Gps,
                satellites: Some(SKY.len() as u8),
                hdop: Some(HDOP),
                altitude_m: Some(2.0),
                geoid_separation_m: None,
                dgps_age_s: None,
                dgps_station: None,
            }),
        ),
        encode(
            GPS,
            &Message::Gll(Gll {
                position,
                time: Some(time),
                mode: Some(FixMode::Autonomous),
            }),
        ),
        encode(
            GPS,
            &Message::Vtg(Vtg {
                cog_true_deg: Some(v.heading_deg),
                cog_magnetic_deg: Some((v.heading_deg - variation_deg).rem_euclid(360.0)),
                sog_knots: Some(v.sog_knots),
                mode: Some(FixMode::Autonomous),
            }),
        ),
        encode(
            GPS,
            &Message::Gsa(Gsa {
                auto_selection: Some(true),
                fix_type: Some(FixType::Fix3d),
                satellites: SKY.iter().map(|s| s.0).collect(),
                pdop: Some(1.6),
                hdop: Some(HDOP),
                vdop: Some(1.3),
                system_id: None,
            }),
        ),
    ];

    // GSV: 4 satellites per sentence.
    let total = satellites.len().div_ceil(4) as u8;
    for (i, chunk) in satellites.chunks(4).enumerate() {
        out.push(encode(
            GPS,
            &Message::Gsv(Gsv {
                total_messages: total,
                message_number: i as u8 + 1,
                satellites_in_view: Some(satellites.len() as u8),
                satellites: chunk.to_vec(),
                signal_id: None,
            }),
        ));
    }

    out.extend([
        encode(
            GPS,
            &Message::Zda(Zda {
                time: Some(time),
                date: Some(date),
                local_zone_offset_min: Some(0),
            }),
        ),
        encode(
            GYRO,
            &Message::Hdt(Hdt {
                heading_true_deg: Some(v.heading_deg),
            }),
        ),
        // A compass with no deviation: sensor heading = true heading - variation.
        encode(
            COMPASS,
            &Message::Hdg(Hdg {
                sensor_heading_deg: Some((v.heading_deg - variation_deg).rem_euclid(360.0)),
                deviation_deg: Some(0.0),
                magnetic_variation_deg: Some(variation_deg),
            }),
        ),
    ]);
    out
}

#[cfg(test)]
mod tests {
    use nmea0183::{GsvAssembler, parse};

    use super::*;

    fn sample() -> Vec<String> {
        let v = Vessel::steady(37.8125, -122.43, 3.0, 6.5);
        let date = Date {
            year: 2026,
            month: 10,
            day: 17,
        };
        let time = UtcTime {
            hour: 12,
            minute: 32,
            second: 15,
            millis: 0,
        };
        all(&v, date, time, 13.0)
    }

    #[test]
    fn every_line_parses_back() {
        let lines = sample();
        assert_eq!(lines.len(), 10); // 9 sentence types, GSV in 2 parts
        for line in &lines {
            parse(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        }
    }

    #[test]
    fn values_survive_the_round_trip() {
        let mut gsv = GsvAssembler::default();
        let mut sky = None;
        for line in sample() {
            let s = parse(&line).unwrap();
            match &s.message {
                Message::Rmc(rmc) => {
                    let pos = rmc.position.unwrap();
                    assert!((pos.lat - 37.8125).abs() < 1e-5);
                    assert!((pos.lon + 122.43).abs() < 1e-5);
                    assert_eq!(rmc.sog_knots, Some(6.5));
                    assert_eq!(rmc.magnetic_variation_deg, Some(13.0));
                }
                // 3° true with 13° E variation is 350° magnetic.
                Message::Hdg(hdg) => {
                    assert_eq!(hdg.sensor_heading_deg, Some(350.0));
                    assert!((hdg.heading_true_deg().unwrap() - 3.0).abs() < 1e-9);
                }
                Message::Gsv(part) => sky = sky.or(gsv.add(s.talker, part)),
                _ => {}
            }
        }
        assert_eq!(sky.unwrap().satellites.len(), SKY.len());
    }
}

// ---- The other instruments (FR-SIM-004) ----
//
// What the Instruments tab sets, as the NMEA 0183 sentences a boat's instruments send: wind
// (MWV, MWD), depth (DPT, DBT), water temperature (MTW), current (VDR), speed through the
// water and the log (VHW, VLW), rudder (RSA), rate of turn (ROT), weather (MDA), alarms
// (ALR), and XDR, the generic transducer sentence, for the rest (heel, engine, tanks,
// batteries, cabin temperatures). Written here by hand, with their own number formats; the
// core's NMEA 0183 crate reads them all, and a test below checks it does.

const KNOT_MS: f64 = units::MS_PER_KNOT;

/// `$` + address + fields + checksum, as every NMEA 0183 sentence is framed.
fn sentence(address: &str, fields: &[String]) -> String {
    let body = format!("{address},{}", fields.join(","));
    let checksum = body.bytes().fold(0u8, |a, b| a ^ b);
    format!("${body}*{checksum:02X}")
}

/// XDR measurements (type, value, unit, name), several to a sentence but within NMEA 0183's
/// 82 characters.
fn xdr(talker: &str, quads: &[(&str, f64, &str, &str)]) -> Vec<String> {
    let mut out = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    for &(kind, value, unit, name) in quads {
        let quad = [
            kind.to_string(),
            format!("{value:.2}"),
            unit.to_string(),
            name.to_string(),
        ];
        let len: usize = fields.iter().chain(&quad).map(|f| f.len() + 1).sum();
        if !fields.is_empty() && len + 14 > 82 {
            out.push(sentence(&format!("{talker}XDR"), &fields));
            fields.clear();
        }
        fields.extend(quad);
    }
    if !fields.is_empty() {
        out.push(sentence(&format!("{talker}XDR"), &fields));
    }
    out
}

fn deg(rad: f64) -> f64 {
    rad.to_degrees()
}

/// 0..360.
fn bearing(rad: f64) -> f64 {
    rad.to_degrees().rem_euclid(360.0)
}

fn celsius(kelvin: f64) -> f64 {
    kelvin - 273.15
}

/// No commas or `*` in free text (they'd break the sentence).
fn text(t: &str) -> String {
    t.chars()
        .filter(|c| !matches!(c, ',' | '*' | '$' | '!'))
        .take(60)
        .collect()
}

fn f1(v: f64) -> String {
    format!("{v:.1}")
}

/// The second's instrument sentences, for the groups sent over NMEA 0183. `readings` is
/// everything worked out for our boat (Signal K paths, SI units), `notices` the alarms.
pub fn instruments(
    readings: &[(String, Value)],
    notices: &[(String, Value)],
    inst: &Instruments,
    time: UtcTime,
    variation_deg: f64,
) -> Vec<String> {
    let map: BTreeMap<&str, &Value> = readings.iter().map(|(p, v)| (p.as_str(), v)).collect();
    let num = |path: &str| map.get(path).and_then(|v| v.as_f64());
    let field = |path: &str, key: &str| {
        map.get(path)
            .and_then(|v| v.get(key))
            .and_then(Value::as_f64)
    };
    let sends = |group: &str| inst.sends(Protocol::Nmea0183, group);
    let s = |v: &str| v.to_string();
    let mut out = Vec::new();

    if sends("navigation")
        && let Some(rot) = num("navigation.rateOfTurn")
    {
        out.push(sentence("TIROT", &[f1(deg(rot) * 60.0), s("A")]));
    }
    if sends("wind") {
        let wind = |angle: Option<f64>, speed: Option<f64>, kind: &str| {
            angle.zip(speed).map(|(a, v)| {
                sentence(
                    "WIMWV",
                    &[f1(bearing(a)), s(kind), f1(v / KNOT_MS), s("N"), s("A")],
                )
            })
        };
        out.extend(wind(
            num("environment.wind.angleApparent"),
            num("environment.wind.speedApparent"),
            "R",
        ));
        out.extend(wind(
            num("environment.wind.angleTrueWater"),
            num("environment.wind.speedTrue"),
            "T",
        ));
        if let (Some(t), Some(m), Some(v)) = (
            num("environment.wind.directionTrue"),
            num("environment.wind.directionMagnetic"),
            num("environment.wind.speedOverGround"),
        ) {
            out.push(sentence(
                "WIMWD",
                &[
                    f1(bearing(t)),
                    s("T"),
                    f1(bearing(m)),
                    s("M"),
                    f1(v / KNOT_MS),
                    s("N"),
                    f1(v),
                    s("M"),
                ],
            ));
        }
    }
    if sends("water") {
        if let (Some(below), Some(keel)) = (
            num("environment.depth.belowTransducer"),
            num("environment.depth.belowKeel"),
        ) {
            // The offset is negative: from the transducer down to the keel.
            out.push(sentence("SDDPT", &[f1(below), f1(keel - below)]));
            out.push(sentence(
                "SDDBT",
                &[
                    f1(below / 0.3048),
                    s("f"),
                    f1(below),
                    s("M"),
                    f1(below / 1.8288),
                    s("F"),
                ],
            ));
        }
        if let Some(t) = num("environment.water.temperature") {
            out.push(sentence("YXMTW", &[f1(celsius(t)), s("C")]));
        }
        if let (Some(set), Some(drift)) = (
            field("environment.current", "setTrue"),
            field("environment.current", "drift"),
        ) {
            let magnetic = (bearing(set) - variation_deg).rem_euclid(360.0);
            out.push(sentence(
                "IIVDR",
                &[
                    f1(bearing(set)),
                    s("T"),
                    f1(magnetic),
                    s("M"),
                    f1(drift / KNOT_MS),
                    s("N"),
                ],
            ));
        }
    }
    if sends("motion") {
        if let (Some(stw), Some(h)) = (
            num("navigation.speedThroughWater"),
            num("navigation.headingTrue"),
        ) {
            let magnetic = (bearing(h) - variation_deg).rem_euclid(360.0);
            out.push(sentence(
                "VWVHW",
                &[
                    f1(bearing(h)),
                    s("T"),
                    f1(magnetic),
                    s("M"),
                    format!("{:.2}", stw / KNOT_MS),
                    s("N"),
                    format!("{:.2}", stw * 3.6),
                    s("K"),
                ],
            ));
        }
        if let (Some(log), Some(trip)) = (num("navigation.log"), num("navigation.trip.log")) {
            out.push(sentence(
                "VWVLW",
                &[
                    format!("{:.2}", log / units::METRES_PER_NM),
                    s("N"),
                    format!("{:.2}", trip / units::METRES_PER_NM),
                    s("N"),
                ],
            ));
        }
        if let Some(r) = num("steering.rudderAngle") {
            out.push(sentence(
                "IIRSA",
                &[f1(deg(r)), s("A"), String::new(), s("V")],
            ));
        }
        if let (Some(roll), Some(pitch)) = (
            field("navigation.attitude", "roll"),
            field("navigation.attitude", "pitch"),
        ) {
            out.extend(xdr(
                "II",
                &[
                    ("A", deg(roll), "D", "ROLL"),
                    ("A", deg(pitch), "D", "PITCH"),
                ],
            ));
        }
    }
    // XDR quads: (path, type, unit, name, scale, offset): shown = SI * scale + offset.
    let quads = |rows: &[(&str, &'static str, &'static str, &'static str, f64, f64)]| {
        rows.iter()
            .filter_map(|&(path, kind, unit, name, scale, offset)| {
                num(path).map(|v| (kind, v * scale + offset, unit, name))
            })
            .collect::<Vec<_>>()
    };
    if sends("engine") {
        if let Some(hz) = num("propulsion.main.revolutions") {
            out.push(sentence(
                "ERRPM",
                &[
                    s("E"),
                    // 0: a single engine (NMEA: odd numbers starboard, even port).
                    s("0"),
                    format!("{:.0}", hz * 60.0),
                    String::new(),
                    s("A"),
                ],
            ));
        }
        out.extend(xdr(
            "ER",
            &quads(&[
                (
                    "propulsion.main.temperature",
                    "C",
                    "C",
                    "ENGINE#0",
                    1.0,
                    -273.15,
                ),
                (
                    "propulsion.main.oilPressure",
                    "P",
                    "B",
                    "ENGINEOIL#0",
                    1e-5,
                    0.0,
                ),
                (
                    "propulsion.main.oilTemperature",
                    "C",
                    "C",
                    "ENGINEOIL#0",
                    1.0,
                    -273.15,
                ),
                (
                    "propulsion.main.exhaustTemperature",
                    "C",
                    "C",
                    "EXHAUST#0",
                    1.0,
                    -273.15,
                ),
                (
                    "propulsion.main.alternatorVoltage",
                    "U",
                    "V",
                    "ALTERNATOR#0",
                    1.0,
                    0.0,
                ),
            ]),
        ));
    }
    if sends("tanks") {
        out.extend(xdr(
            "II",
            &quads(&[
                ("tanks.fuel.0.currentLevel", "V", "P", "FUEL#0", 100.0, 0.0),
                (
                    "tanks.freshWater.0.currentLevel",
                    "V",
                    "P",
                    "FRESHWATER#0",
                    100.0,
                    0.0,
                ),
                (
                    "tanks.wasteWater.0.currentLevel",
                    "V",
                    "P",
                    "WASTEWATER#0",
                    100.0,
                    0.0,
                ),
                (
                    "tanks.blackWater.0.currentLevel",
                    "V",
                    "P",
                    "BLACKWATER#0",
                    100.0,
                    0.0,
                ),
                ("tanks.gas.0.currentLevel", "V", "P", "LPG#0", 100.0, 0.0),
            ]),
        ));
    }
    if sends("power") {
        out.extend(xdr(
            "II",
            &quads(&[
                (
                    "electrical.batteries.house.voltage",
                    "U",
                    "V",
                    "HOUSE#0",
                    1.0,
                    0.0,
                ),
                (
                    "electrical.batteries.house.current",
                    "I",
                    "A",
                    "HOUSE#0",
                    1.0,
                    0.0,
                ),
                (
                    "electrical.batteries.house.temperature",
                    "C",
                    "C",
                    "HOUSE#0",
                    1.0,
                    -273.15,
                ),
                (
                    "electrical.batteries.start.voltage",
                    "U",
                    "V",
                    "START#0",
                    1.0,
                    0.0,
                ),
                (
                    "electrical.solar.main.current",
                    "I",
                    "A",
                    "SOLAR#0",
                    1.0,
                    0.0,
                ),
                (
                    "electrical.ac.shore.phase.single.lineNeutralVoltage",
                    "U",
                    "V",
                    "SHORE#0",
                    1.0,
                    0.0,
                ),
                (
                    "electrical.ac.shore.phase.single.current",
                    "I",
                    "A",
                    "SHORE#0",
                    1.0,
                    0.0,
                ),
            ]),
        ));
    }
    if sends("weather") {
        let opt = |v: Option<f64>, f: &dyn Fn(f64) -> String| v.map(f).unwrap_or_default();
        let pressure = num("environment.outside.pressure");
        out.push(sentence(
            "WIMDA",
            &[
                opt(pressure, &|p| format!("{:.2}", p / 3386.389)),
                s("I"),
                opt(pressure, &|p| format!("{:.4}", p / 1e5)),
                s("B"),
                opt(num("environment.outside.temperature"), &|t| f1(celsius(t))),
                s("C"),
                opt(num("environment.water.temperature"), &|t| f1(celsius(t))),
                s("C"),
                opt(num("environment.outside.relativeHumidity"), &|h| {
                    f1(h * 100.0)
                }),
                String::new(),
                opt(num("environment.outside.dewPointTemperature"), &|t| {
                    f1(celsius(t))
                }),
                s("C"),
                String::new(),
                s("T"),
                String::new(),
                s("M"),
                String::new(),
                s("N"),
                String::new(),
                s("M"),
            ],
        ));
        out.extend(xdr(
            "II",
            &quads(&[
                (
                    "environment.inside.temperature",
                    "C",
                    "C",
                    "CABIN",
                    1.0,
                    -273.15,
                ),
                (
                    "environment.inside.relativeHumidity",
                    "H",
                    "P",
                    "CABIN",
                    100.0,
                    0.0,
                ),
                (
                    "environment.inside.engineRoom.temperature",
                    "C",
                    "C",
                    "ENGINEROOM",
                    1.0,
                    -273.15,
                ),
                (
                    "environment.inside.refrigerator.temperature",
                    "C",
                    "C",
                    "FRIDGE",
                    1.0,
                    -273.15,
                ),
                (
                    "environment.inside.freezer.temperature",
                    "C",
                    "C",
                    "FREEZER",
                    1.0,
                    -273.15,
                ),
            ]),
        ));
    }
    if sends("alarms") {
        let hms = format!("{:02}{:02}{:02}.00", time.hour, time.minute, time.second);
        for (i, (path, n)) in notices.iter().enumerate() {
            let state = n.get("state").and_then(Value::as_str).unwrap_or("normal");
            let message = n.get("message").and_then(Value::as_str).unwrap_or(path);
            // Condition A: the alarm is on; V: it has cleared. Not acknowledged (V).
            let condition = if state == "normal" { "V" } else { "A" };
            out.push(sentence(
                "IIALR",
                &[
                    hms.clone(),
                    format!("{:03}", alarm_id(path, i)),
                    s(condition),
                    s("V"),
                    text(message),
                ],
            ));
        }
    }
    out
}

/// A steady number for an alarm, so a receiver can tell them apart: the standard ones 1-10,
/// the limits 101 on.
fn alarm_id(path: &str, fallback: usize) -> usize {
    let key = path.strip_prefix("notifications.").unwrap_or(path);
    ALARMS
        .iter()
        .position(|(n, _)| *n == key)
        .map(|i| i + 1)
        .or_else(|| {
            ZONES
                .iter()
                .position(|(p, _, _)| *p == key)
                .map(|i| i + 101)
        })
        .unwrap_or(900 + fallback)
}

#[cfg(test)]
mod instrument_tests {
    use super::*;
    use crate::instruments::{Boat, Command};

    fn checksum_ok(s: &str) -> bool {
        let Some((body, sum)) = s.strip_prefix('$').and_then(|s| s.split_once('*')) else {
            return false;
        };
        format!("{:02X}", body.bytes().fold(0u8, |a, b| a ^ b)) == sum
    }

    fn second(i: &mut Instruments) -> Vec<String> {
        let boat = Boat {
            vessel: Vessel::steady(47.68, -122.41, 0.0, 6.0),
            variation_deg: 15.0,
        };
        let readings = i.values(&boat);
        let notices = i.notices();
        let time = UtcTime {
            hour: 10,
            minute: 0,
            second: 5,
            millis: 0,
        };
        instruments(&readings, &notices, i, time, 15.0)
    }

    #[test]
    fn every_group_in_sentences_that_frame_and_fit() {
        let mut i = Instruments::default();
        i.apply(Command::Preset {
            name: "overheating".into(),
        });
        i.apply(Command::Alarm {
            name: "mob".into(),
            on: true,
        });
        let out = second(&mut i);
        for kind in [
            "ROT", "MWV", "MWD", "DPT", "DBT", "MTW", "VDR", "VHW", "VLW", "RSA", "RPM", "XDR",
            "MDA", "ALR",
        ] {
            assert!(out.iter().any(|s| s.get(3..6) == Some(kind)), "no {kind}");
        }
        for s in &out {
            assert!(checksum_ok(s), "{s}");
            assert!(s.len() <= 82, "{} long: {s}", s.len());
            // What a plotter reads (the core's parser): every one.
            nmea0183::parse(s).unwrap_or_else(|e| panic!("{s}: {e}"));
        }
        assert!(
            out.iter()
                .any(|s| s.starts_with("$IIALR,100005.00,001,A,V,Person overboard*")),
            "{out:?}"
        );
        assert!(out.iter().any(|s| s.contains("ENGINE#0")));
    }

    #[test]
    fn a_group_switched_off_for_0183_sends_none() {
        let mut i = Instruments::default();
        i.apply(Command::SetGroup {
            group: "wind".into(),
            on: false,
            protocol: Some(Protocol::Nmea0183),
        });
        let out = second(&mut i);
        assert!(!out.iter().any(|s| s.contains("MWV") || s.contains("MWD")));
        assert!(out.iter().any(|s| s.contains("DPT")));
    }

    #[test]
    fn depth_offset_is_to_the_keel() {
        let mut i = Instruments::default();
        let out = second(&mut i);
        let dpt = out.iter().find(|s| s.starts_with("$SDDPT")).unwrap();
        assert!(dpt.starts_with("$SDDPT,25."), "{dpt}");
        assert!(dpt.contains(",-1.2*"), "{dpt}");
    }
}
