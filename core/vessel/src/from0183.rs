//! NMEA 0183 sentences as Signal K deltas (ADR-0008 §1): the same paths, in the same SI
//! units, as the Signal K server's own conversion (`nmea0183-signalk`, read as a
//! specification only), so a boat that moves to a Signal K server sees the same data.
//!
//! A sentence that says "no fix", or carries nothing we use, gives no delta, so the old
//! values simply grow stale (FR-DAT-005).

use nmea0183::{FixMode, FixQuality, LatLon, Message, RpmSource, Sentence, WindReference};
use units::{METRES_PER_NM, MS_PER_KNOT};

use crate::Source;
use crate::signalk::{Context, Delta, Path, PathValue, Position, Update, Value};

/// One sentence from `source` as a delta for our own boat. `label` names the connection
/// (e.g. "network"); the talker is added, giving Signal K's `$source` ("network.GP").
/// `unix_ms` is when it arrived.
pub fn delta(sentence: &Sentence, source: Source, label: &str, unix_ms: i64) -> Option<Delta> {
    let values = values(&sentence.message);
    if values.is_empty() {
        return None;
    }
    Some(Delta {
        context: Context::OwnShip,
        updates: vec![Update {
            source,
            label: format!("{label}.{}", sentence.talker.as_str()),
            timestamp: Some(unix_ms),
            values,
        }],
    })
}

fn values(message: &Message) -> Vec<PathValue> {
    let mut v = Values(Vec::new());
    match message {
        Message::Rmc(rmc) if rmc.is_valid() => {
            v.position(rmc.position);
            v.angle(Path::CourseOverGroundTrue, rmc.cog_true_deg);
            v.speed(rmc.sog_knots);
            v.angle(Path::MagneticVariation, rmc.magnetic_variation_deg);
        }
        Message::Gga(gga) if gga.quality != FixQuality::Invalid => {
            v.position(gga.position);
            v.text(Path::GnssMethodQuality, method_quality(gga.quality));
            v.number(Path::GnssSatellites, gga.satellites.map(f64::from));
            v.number(Path::GnssHorizontalDilution, gga.hdop);
            v.number(Path::GnssAntennaAltitude, gga.altitude_m);
        }
        Message::Gll(gll) if gll.is_valid() => v.position(gll.position),
        Message::Vtg(vtg) if vtg.mode != Some(FixMode::NotValid) => {
            v.angle(Path::CourseOverGroundTrue, vtg.cog_true_deg);
            v.angle(Path::CourseOverGroundMagnetic, vtg.cog_magnetic_deg);
            v.speed(vtg.sog_knots);
        }
        Message::Hdt(hdt) => v.angle(Path::HeadingTrue, hdt.heading_true_deg),
        Message::Hdm(hdm) => v.angle(Path::HeadingMagnetic, hdm.heading_magnetic_deg),
        Message::Hdg(hdg) => {
            v.angle(Path::HeadingMagnetic, hdg.heading_magnetic_deg());
            v.angle(Path::MagneticDeviation, hdg.deviation_deg);
            v.angle(Path::MagneticVariation, hdg.magnetic_variation_deg);
        }
        // ---- The instruments (FR-DAT-011), in their Signal K shapes. Objects Signal K sends
        // whole (environment.current, navigation.attitude) are given here as their parts, the
        // numbers a tile shows. ----
        Message::Dpt(d) => {
            v.at("environment.depth.belowTransducer", d.depth_m);
            match (d.depth_m, d.offset_m) {
                (Some(depth), Some(off)) if off > 0.0 => {
                    v.at("environment.depth.belowSurface", Some(depth + off));
                    v.at("environment.depth.surfaceToTransducer", Some(off));
                }
                (Some(depth), Some(off)) if off < 0.0 => {
                    v.at("environment.depth.belowKeel", Some(depth + off));
                    v.at("environment.depth.transducerToKeel", Some(-off));
                }
                _ => {}
            }
        }
        Message::Dbt(d) => v.at("environment.depth.belowTransducer", d.depth_m),
        Message::Dbs(d) => v.at("environment.depth.belowSurface", d.depth_m),
        Message::Dbk(d) => v.at("environment.depth.belowKeel", d.depth_m),
        Message::Mwv(w) => {
            // Off the bow, -π..π, negative to port, as Signal K has it.
            let angle = w.angle_deg.map(|a| if a > 180.0 { a - 360.0 } else { a });
            let speed = w.speed_knots.map(|k| k * MS_PER_KNOT);
            match w.reference {
                Some(WindReference::Relative) => {
                    v.angle(other("environment.wind.angleApparent"), angle);
                    v.at("environment.wind.speedApparent", speed);
                }
                Some(WindReference::True) => {
                    v.angle(other("environment.wind.angleTrueWater"), angle);
                    v.at("environment.wind.speedTrue", speed);
                }
                None => {}
            }
        }
        Message::Mwd(w) => {
            v.angle(
                other("environment.wind.directionTrue"),
                w.direction_true_deg,
            );
            v.angle(
                other("environment.wind.directionMagnetic"),
                w.direction_magnetic_deg,
            );
            v.at(
                "environment.wind.speedOverGround",
                w.speed_knots.map(|k| k * MS_PER_KNOT),
            );
        }
        Message::Mtw(t) => v.at("environment.water.temperature", t.celsius.map(kelvin)),
        Message::Vhw(w) => {
            v.at(
                "navigation.speedThroughWater",
                w.speed_knots.map(|k| k * MS_PER_KNOT),
            );
            v.angle(Path::HeadingTrue, w.heading_true_deg);
            v.angle(Path::HeadingMagnetic, w.heading_magnetic_deg);
        }
        Message::Vlw(l) => {
            v.at("navigation.log", l.total_nm.map(|n| n * METRES_PER_NM));
            v.at("navigation.trip.log", l.trip_nm.map(|n| n * METRES_PER_NM));
        }
        Message::Vdr(d) => {
            v.angle(other("environment.current.setTrue"), d.set_true_deg);
            v.angle(other("environment.current.setMagnetic"), d.set_magnetic_deg);
            v.at(
                "environment.current.drift",
                d.drift_knots.map(|k| k * MS_PER_KNOT),
            );
        }
        Message::Rsa(r) => v.angle(
            other("steering.rudderAngle"),
            r.starboard_deg.or(r.port_deg),
        ),
        Message::Rot(r) => v.number(
            Path::RateOfTurn,
            r.deg_per_min.map(|d| (d / 60.0).to_radians()),
        ),
        Message::Rpm(r) if r.source == RpmSource::Engine => v.at(
            &format!("propulsion.{}.revolutions", engine_id(r.number)),
            r.rpm.map(|rpm| rpm / 60.0),
        ),
        Message::Mda(m) => {
            v.at(
                "environment.outside.pressure",
                m.pressure_bar.map(|b| b * 1e5),
            );
            v.at("environment.outside.temperature", m.air_celsius.map(kelvin));
            v.at("environment.water.temperature", m.water_celsius.map(kelvin));
            v.at(
                "environment.outside.relativeHumidity",
                m.humidity_percent.map(|h| h / 100.0),
            );
            v.at(
                "environment.outside.dewPointTemperature",
                m.dew_point_celsius.map(kelvin),
            );
            v.angle(other("environment.wind.directionTrue"), m.wind_true_deg);
            v.angle(
                other("environment.wind.directionMagnetic"),
                m.wind_magnetic_deg,
            );
            v.at(
                "environment.wind.speedOverGround",
                m.wind_knots.map(|k| k * MS_PER_KNOT),
            );
        }
        // An alarm as Signal K's notifications have it.
        Message::Alr(a) => v.push(
            other(&format!("notifications.nmea0183.{:03}", a.id)),
            Value::Other(serde_json::json!({
                "state": if a.active { "alarm" } else { "normal" },
                "message": a.text,
            })),
        ),
        Message::Xdr(x) => {
            for m in &x.measurements {
                if let Some((path, value)) = crate::xdr::reading(m) {
                    v.at(&path, Some(value));
                }
            }
        }
        // Invalid fixes and data; ZDA, GSA, GSV, shaft speeds: nothing for the store (yet).
        _ => {}
    }
    v.0
}

/// A Signal K path the `Path` enum doesn't name (it lists only what the core itself uses).
fn other(path: &str) -> Path {
    Path::from(path.to_string())
}

/// °C to kelvin, Signal K's unit.
pub(crate) fn kelvin(c: f64) -> f64 {
    c + 273.15
}

/// An engine's Signal K id from its NMEA number (RPM, XDR `ENGINE#n`): 0 a single engine
/// ("main", as Signal K servers name it), 1 starboard, 2 port (NMEA's odd and even), any
/// other its number.
pub(crate) fn engine_id(n: u8) -> String {
    match n {
        0 => "main".to_string(),
        1 => "starboard".to_string(),
        2 => "port".to_string(),
        n => n.to_string(),
    }
}

/// A list with a few helper methods; `from_ais` uses it too.
pub(crate) struct Values(pub(crate) Vec<PathValue>);

impl Values {
    pub(crate) fn push(&mut self, path: Path, value: Value) {
        self.0.push(PathValue { path, value });
    }

    pub(crate) fn number(&mut self, path: Path, n: Option<f64>) {
        if let Some(n) = n {
            self.push(path, Value::Number(n));
        }
    }

    pub(crate) fn angle(&mut self, path: Path, deg: Option<f64>) {
        self.number(path, deg.map(f64::to_radians));
    }

    pub(crate) fn speed(&mut self, knots: Option<f64>) {
        self.number(Path::SpeedOverGround, knots.map(|k| k * MS_PER_KNOT));
    }

    /// A number at a path named by its text; nothing for a value that isn't finite.
    pub(crate) fn at(&mut self, path: &str, n: Option<f64>) {
        self.number(other(path), n.filter(|n| n.is_finite()));
    }

    pub(crate) fn text(&mut self, path: Path, text: &str) {
        self.push(path, Value::Text(text.to_string()));
    }

    pub(crate) fn position(&mut self, p: Option<LatLon>) {
        if let Some(p) = p {
            self.push(
                Path::Position,
                Value::Position(Position {
                    latitude: p.lat,
                    longitude: p.lon,
                    altitude: None,
                }),
            );
        }
    }
}

/// GGA's fix quality as Signal K's `navigation.gnss.methodQuality` words.
pub fn method_quality(q: FixQuality) -> &'static str {
    match q {
        FixQuality::Invalid => "no GPS",
        FixQuality::Gps => "GNSS Fix",
        FixQuality::Dgps => "DGNSS fix",
        FixQuality::Pps => "Precise GNSS",
        FixQuality::RtkFixed => "RTK fixed integer",
        FixQuality::RtkFloat => "RTK float",
        FixQuality::Estimated => "Estimated (DR) mode",
        FixQuality::Manual => "Manual input",
        FixQuality::Simulation => "Simulator mode",
    }
}

#[cfg(test)]
mod tests {
    use nmea0183::parse;

    use super::*;

    fn convert(line: &str) -> Option<Update> {
        let d = delta(&parse(line).unwrap(), Source::default(), "network", 0)?;
        assert_eq!(d.context, Context::OwnShip);
        d.updates.into_iter().next()
    }

    fn close(a: Option<f64>, b: f64) -> bool {
        a.is_some_and(|a| (a - b).abs() < 1e-9)
    }

    #[test]
    fn rmc() {
        let u = convert("$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A")
            .unwrap();
        assert_eq!(u.label, "network.GP");
        let Some(Value::Position(p)) = u.get(&Path::Position) else {
            panic!("no position");
        };
        assert!((p.latitude - 48.1173).abs() < 1e-9 && (p.longitude - 11.516_666).abs() < 1e-6);
        assert!(close(
            u.number(&Path::SpeedOverGround),
            22.4 * 1852.0 / 3600.0
        ));
        assert!(close(
            u.number(&Path::CourseOverGroundTrue),
            84.4_f64.to_radians()
        ));
        assert!(close(
            u.number(&Path::MagneticVariation),
            (-3.1_f64).to_radians()
        ));
    }

    #[test]
    fn gga() {
        let u =
            convert("$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47").unwrap();
        assert_eq!(
            u.get(&Path::GnssMethodQuality),
            Some(&Value::Text("GNSS Fix".into()))
        );
        assert_eq!(u.number(&Path::GnssSatellites), Some(8.0));
        assert_eq!(u.number(&Path::GnssHorizontalDilution), Some(0.9));
        assert_eq!(u.number(&Path::GnssAntennaAltitude), Some(545.4));
    }

    #[test]
    fn headings() {
        let u = convert("$HEHDT,271.5,T*2E").unwrap();
        assert!(close(u.number(&Path::HeadingTrue), 271.5_f64.to_radians()));
        let u = convert("$HCHDM,238.5,M*25").unwrap();
        assert!(close(
            u.number(&Path::HeadingMagnetic),
            238.5_f64.to_radians()
        ));
        // HDG: sensor 98.3, deviation 0, variation 12.6 W.
        let u = convert("$HCHDG,98.3,0.0,E,12.6,W").unwrap();
        assert!(close(
            u.number(&Path::HeadingMagnetic),
            98.3_f64.to_radians()
        ));
        assert!(close(
            u.number(&Path::MagneticVariation),
            (-12.6_f64).to_radians()
        ));
    }

    fn at(u: &Update, path: &str) -> Option<f64> {
        u.number(&Path::from(path.to_string()))
    }

    #[test]
    fn instruments() {
        // Depth: below the transducer, and the keel 1.2 m under it.
        let u = convert("$SDDPT,25.3,-1.2").unwrap();
        assert!(close(at(&u, "environment.depth.belowTransducer"), 25.3));
        assert!(close(at(&u, "environment.depth.belowKeel"), 24.1));
        let u = convert("$SDDBT,83.0,f,25.3,M,13.8,F").unwrap();
        assert!(close(at(&u, "environment.depth.belowTransducer"), 25.3));
        // Wind: apparent 300° off the bow is 60° to port.
        let u = convert("$WIMWV,300.0,R,10.0,N,A").unwrap();
        assert!(close(
            at(&u, "environment.wind.angleApparent"),
            (-60.0_f64).to_radians()
        ));
        assert!(close(
            at(&u, "environment.wind.speedApparent"),
            10.0 * MS_PER_KNOT
        ));
        let u = convert("$WIMWV,45.0,T,8.0,N,A").unwrap();
        assert!(close(
            at(&u, "environment.wind.angleTrueWater"),
            45.0_f64.to_radians()
        ));
        assert!(convert("$WIMWV,45.0,T,8.0,N,V").is_none());
        let u = convert("$WIMWD,270.0,T,255.0,M,12.0,N,6.2,M").unwrap();
        assert!(close(
            at(&u, "environment.wind.directionTrue"),
            270.0_f64.to_radians()
        ));
        // Water.
        let u = convert("$YXMTW,11.5,C").unwrap();
        assert!(close(at(&u, "environment.water.temperature"), 284.65));
        let u = convert("$VWVHW,,,,,5.40,N,,").unwrap();
        assert!(close(
            at(&u, "navigation.speedThroughWater"),
            5.4 * MS_PER_KNOT
        ));
        let u = convert("$VWVLW,1203.40,N,12.10,N").unwrap();
        assert!(close(at(&u, "navigation.trip.log"), 12.1 * 1852.0));
        let u = convert("$IIVDR,045.0,T,030.0,M,1.2,N").unwrap();
        assert!(close(
            at(&u, "environment.current.setTrue"),
            45.0_f64.to_radians()
        ));
        assert!(close(
            at(&u, "environment.current.drift"),
            1.2 * MS_PER_KNOT
        ));
        // Steering and the engine.
        let u = convert("$IIRSA,-5.0,A,,V").unwrap();
        assert!(close(
            at(&u, "steering.rudderAngle"),
            (-5.0_f64).to_radians()
        ));
        let u = convert("$TIROT,-30.0,A").unwrap();
        assert!(close(u.number(&Path::RateOfTurn), (-0.5_f64).to_radians()));
        let u = convert("$ERRPM,E,0,1500,,A").unwrap();
        assert!(close(at(&u, "propulsion.main.revolutions"), 25.0));
        // Weather.
        let u = convert("$WIMDA,,,1.0176,B,12.5,C,,,78.0,,8.8,C,,,,,,,,").unwrap();
        assert!(close(at(&u, "environment.outside.pressure"), 101_760.0));
        assert!(close(at(&u, "environment.outside.relativeHumidity"), 0.78));
        assert!(close(
            at(&u, "environment.outside.dewPointTemperature"),
            281.95
        ));
        // XDR, several at once.
        let u = convert("$ERXDR,C,85.00,C,ENGINE#0,V,40.00,P,FUEL#0").unwrap();
        assert!(close(at(&u, "propulsion.main.temperature"), 358.15));
        assert!(close(at(&u, "tanks.fuel.0.currentLevel"), 0.4));
        // An alarm.
        let u = convert("$IIALR,100005.00,001,A,V,Person overboard").unwrap();
        assert!(
            u.get(&Path::from("notifications.nmea0183.001".to_string()))
                .is_some()
        );
    }

    #[test]
    fn no_fix_no_delta() {
        assert!(convert("$GPRMC,,V,,,,,,,,,,N*53").is_none());
        assert!(convert("$GPGGA,,,,,,0,,,,,,,,").is_none());
        // An empty heading field: nothing to say.
        assert!(convert("$HEHDT,,T").is_none());
        // ZDA: a time, not boat data.
        assert!(convert("$GPZDA,201530.00,04,07,2002,00,00").is_none());
    }
}
