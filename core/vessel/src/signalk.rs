//! Signal K-shaped boat data (ADR-0008 §1): every input becomes [`Delta`]s, "this vessel's
//! paths now have these values, from this source, at this time", before it reaches the
//! store. The types are plain Rust, and serialize to and from real Signal K JSON
//! (<https://signalk.org/specification/1.7.0/doc/data_model.html>), so a Signal K server is
//! one more input whose deltas need no conversion.
//!
//! ```json
//! {"context": "vessels.self",
//!  "updates": [{"$source": "network.GP", "timestamp": "2026-11-03T18:04:12.000Z",
//!               "values": [{"path": "navigation.speedOverGround", "value": 3.2}]}]}
//! ```
//!
//! Values are in SI units, as Signal K's are: radians, metres per second, metres.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Source;
use units::calendar::{civil_from_days, days_from_civil};

/// Whose data it is: our own boat, or another vessel (an AIS target).
///
/// In JSON, the plain string Signal K uses ("vessels.self"), through the `From`s below.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Context {
    /// `vessels.self`
    #[default]
    OwnShip,
    /// `vessels.urn:mrn:imo:mmsi:<n>`: an AIS target, by its MMSI.
    Mmsi(u32),
    /// Anything else, as sent (a Signal K server names its own boat by a UUID).
    Other(String),
}

const MMSI_PREFIX: &str = "vessels.urn:mrn:imo:mmsi:";

impl From<String> for Context {
    fn from(s: String) -> Context {
        if s == "vessels.self" {
            Context::OwnShip
        } else if let Some(n) = s.strip_prefix(MMSI_PREFIX).and_then(|n| n.parse().ok()) {
            Context::Mmsi(n)
        } else {
            Context::Other(s)
        }
    }
}

impl From<Context> for String {
    fn from(c: Context) -> String {
        c.to_string()
    }
}

impl fmt::Display for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Context::OwnShip => f.write_str("vessels.self"),
            Context::Mmsi(n) => write!(f, "{MMSI_PREFIX}{n}"),
            Context::Other(s) => f.write_str(s),
        }
    }
}

/// Generates the `Path` enum and its Signal K names from one table, so the two can't
/// drift apart.
macro_rules! paths {
    ($( $(#[$doc:meta])* $name:ident = $sk:literal ),* $(,)?) => {
        /// A Signal K path. The ones the core understands have a name; any other passes
        /// through as `Other` (e.g. from a Signal K server).
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum Path {
            $( $(#[$doc])* $name, )*
            Other(String),
        }

        impl Path {
            pub fn as_str(&self) -> &str {
                match self {
                    $( Path::$name => $sk, )*
                    Path::Other(s) => s,
                }
            }
        }

        impl From<String> for Path {
            fn from(s: String) -> Path {
                match s.as_str() {
                    $( $sk => Path::$name, )*
                    _ => Path::Other(s),
                }
            }
        }
    };
}

paths! {
    /// A [`Position`].
    Position = "navigation.position",
    /// Radians, true.
    CourseOverGroundTrue = "navigation.courseOverGroundTrue",
    /// Radians, magnetic.
    CourseOverGroundMagnetic = "navigation.courseOverGroundMagnetic",
    /// Metres per second.
    SpeedOverGround = "navigation.speedOverGround",
    /// Radians, true.
    HeadingTrue = "navigation.headingTrue",
    /// Radians, magnetic (corrected for deviation).
    HeadingMagnetic = "navigation.headingMagnetic",
    /// Radians, east positive.
    MagneticVariation = "navigation.magneticVariation",
    /// Radians, east positive.
    MagneticDeviation = "navigation.magneticDeviation",
    /// Metres per second.
    SpeedThroughWater = "navigation.speedThroughWater",
    /// Radians off the bow, negative to port: this and the two after it. Where the wind comes
    /// from, as every wind angle and direction.
    WindAngleApparent = "environment.wind.angleApparent",
    /// Over the water.
    WindAngleTrueWater = "environment.wind.angleTrueWater",
    /// Over the ground.
    WindAngleTrueGround = "environment.wind.angleTrueGround",
    /// Metres per second: this and the two after it.
    WindSpeedApparent = "environment.wind.speedApparent",
    /// Over the water.
    WindSpeedTrue = "environment.wind.speedTrue",
    /// Over the ground.
    WindSpeedOverGround = "environment.wind.speedOverGround",
    /// Radians, true.
    WindDirectionTrue = "environment.wind.directionTrue",
    /// Radians, magnetic.
    WindDirectionMagnetic = "environment.wind.directionMagnetic",
    /// Satellites used in the fix.
    GnssSatellites = "navigation.gnss.satellites",
    /// HDOP.
    GnssHorizontalDilution = "navigation.gnss.horizontalDilution",
    /// Text, e.g. "GNSS Fix", "DGNSS fix" (see [`crate::from0183`]).
    GnssMethodQuality = "navigation.gnss.methodQuality",
    /// Metres above mean sea level.
    GnssAntennaAltitude = "navigation.gnss.antennaAltitude",
    /// Radians per second, positive to starboard.
    RateOfTurn = "navigation.rateOfTurn",
    /// Text: "motoring", "anchored", "moored", "sailing", "fishing", ... (AIS status).
    NavigationState = "navigation.state",
    /// Text: where it says it's going.
    DestinationName = "navigation.destination.commonName",
    /// Text: the vessel's name.
    Name = "name",
    /// Text: its VHF call sign.
    CallSign = "communication.callsignVhf",
    /// `{"id": <AIS ship type>}`.
    AisShipType = "design.aisShipType",
    /// `{"overall": <metres>}`.
    Length = "design.length",
    /// Metres.
    Beam = "design.beam",
    /// `{"current": <metres>}`.
    Draft = "design.draft",
    /// Text: "A", "B".
    AisClass = "sensors.ais.class",
    /// Metres from the bow to the AIS position.
    AisFromBow = "sensors.ais.fromBow",
    /// Metres from the centerline to the AIS position, positive to starboard.
    AisFromCenter = "sensors.ais.fromCenter",
    /// An aid to navigation's type: `{"id": <AIS AtoN type>}` (Signal K keeps aids in the
    /// `atons.` context; here they're under their MMSI like ships).
    AtonType = "atonType",
    /// `true`: a virtual aid, nothing physical there.
    AtonVirtual = "virtual",
    /// `true`: a floating aid away from its position.
    AtonOffPosition = "offPosition",
    /// Text: the last AIS safety message it broadcast (type 14), e.g. "MOB ACTIVE". Ours, not
    /// Signal K's: the Signal K server doesn't pass these on.
    AisSafetyText = "communication.aisSafetyText",
}

impl From<Path> for String {
    fn from(p: Path) -> String {
        match p {
            Path::Other(s) => s,
            known => known.as_str().to_string(),
        }
    }
}

/// `navigation.position`, as Signal K writes it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altitude: Option<f64>,
}

/// A path's value.
///
/// Written as just the value (`3.2`, `"GNSS Fix"`, `{"latitude":..}`); read by trying each
/// variant in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(f64),
    Text(String),
    Position(Position),
    /// Any other JSON (objects for paths we don't understand yet, or `null`).
    Other(serde_json::Value),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathValue {
    pub path: Path,
    pub value: Value,
}

/// Values from one source at one time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Update {
    /// The connection it came from, and its rank (FR-DAT-005). Not part of Signal K's JSON.
    #[serde(skip)]
    pub source: Source,
    /// Signal K's `$source`: the connection and talker, e.g. "network.GP".
    #[serde(rename = "$source", default)]
    pub label: String,
    /// When it was measured or received, milliseconds since 1970 (UTC). An ISO 8601 text
    /// in JSON; one that can't be read is left out, not an error.
    #[serde(
        default,
        serialize_with = "write_time",
        deserialize_with = "read_time",
        skip_serializing_if = "Option::is_none"
    )]
    pub timestamp: Option<i64>,
    pub values: Vec<PathValue>,
}

impl Update {
    /// The value at `path` in this update, if it has one.
    pub fn get(&self, path: &Path) -> Option<&Value> {
        self.values
            .iter()
            .find(|v| &v.path == path)
            .map(|v| &v.value)
    }

    /// The number at `path` in this update, if it has one.
    pub fn number(&self, path: &Path) -> Option<f64> {
        match self.get(path) {
            Some(Value::Number(n)) => Some(*n),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    /// Signal K allows leaving it out, meaning our own boat.
    #[serde(default)]
    pub context: Context,
    pub updates: Vec<Update>,
}

// ---- Timestamps: "2026-11-03T18:04:12.345Z" <-> milliseconds since 1970 ----

fn write_time<S: Serializer>(ms: &Option<i64>, s: S) -> Result<S::Ok, S::Error> {
    match ms {
        Some(ms) => s.serialize_str(&iso_time(*ms)),
        None => s.serialize_none(),
    }
}

fn read_time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    let text = Option::<String>::deserialize(d)?;
    Ok(text.as_deref().and_then(parse_iso_time))
}

/// Milliseconds since 1970 as ISO 8601 UTC.
pub fn iso_time(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let ms_of_day = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let s = ms_of_day / 1000;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        s / 3600,
        s / 60 % 60,
        s % 60,
        ms_of_day % 1000
    )
}

/// Reads `YYYY-MM-DDTHH:MM:SS[.fff]Z` (what Signal K servers send). Anything else: `None`.
pub fn parse_iso_time(text: &str) -> Option<i64> {
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.splitn(3, '-');
    let year: i64 = number(date.next()?, 4)?;
    let month: u32 = number(date.next()?, 2)?;
    let day: u32 = number(date.next()?, 2)?;
    let (hms, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut hms = hms.splitn(3, ':');
    let h: i64 = number(hms.next()?, 2)?;
    let min: i64 = number(hms.next()?, 2)?;
    let sec: i64 = number(hms.next()?, 2)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || h > 23 || min > 59 || sec > 60 {
        return None;
    }
    // Milliseconds from the first three digits of the fraction, however many there are.
    let mut ms = 0;
    for (i, c) in fraction.chars().enumerate() {
        let digit = i64::from(c.to_digit(10)?);
        if i < 3 {
            ms = ms * 10 + digit;
        }
    }
    for _ in fraction.len()..3 {
        ms *= 10;
    }
    let days = days_from_civil(year, month, day);
    Some(((days * 24 + h) * 60 + min) * 60_000 + sec * 1000 + ms)
}

/// Exactly `digits` ASCII digits.
fn number<T: std::str::FromStr>(text: &str, digits: usize) -> Option<T> {
    if text.len() != digits || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contexts_and_paths_by_name() {
        assert_eq!(Context::from("vessels.self".to_string()), Context::OwnShip);
        let ship = Context::from("vessels.urn:mrn:imo:mmsi:366123456".to_string());
        assert_eq!(ship, Context::Mmsi(366_123_456));
        assert_eq!(ship.to_string(), "vessels.urn:mrn:imo:mmsi:366123456");
        let uuid = "vessels.urn:mrn:signalk:uuid:c0d79334-4e25-4245-8892-54e8ccc8021d";
        assert_eq!(Context::from(uuid.to_string()).to_string(), uuid);

        assert_eq!(
            Path::from("navigation.speedOverGround".to_string()),
            Path::SpeedOverGround
        );
        assert_eq!(Path::HeadingTrue.as_str(), "navigation.headingTrue");
        let wind = Path::from("environment.wind.speedApparent".to_string());
        assert_eq!(wind.as_str(), "environment.wind.speedApparent");
    }

    #[test]
    fn delta_as_signal_k_json() {
        let delta = Delta {
            context: Context::OwnShip,
            updates: vec![Update {
                source: Source { id: 1, rank: 0 },
                label: "network.GP".into(),
                timestamp: Some(1_793_741_652_345),
                values: vec![
                    PathValue {
                        path: Path::Position,
                        value: Value::Position(Position {
                            latitude: 47.68,
                            longitude: -122.41,
                            altitude: None,
                        }),
                    },
                    PathValue {
                        path: Path::SpeedOverGround,
                        value: Value::Number(3.2),
                    },
                    PathValue {
                        path: Path::GnssMethodQuality,
                        value: Value::Text("GNSS Fix".into()),
                    },
                ],
            }],
        };
        let json = serde_json::to_value(&delta).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "context": "vessels.self",
                "updates": [{
                    "$source": "network.GP",
                    "timestamp": "2026-11-03T21:34:12.345Z",
                    "values": [
                        {"path": "navigation.position",
                         "value": {"latitude": 47.68, "longitude": -122.41}},
                        {"path": "navigation.speedOverGround", "value": 3.2},
                        {"path": "navigation.gnss.methodQuality", "value": "GNSS Fix"}
                    ]
                }]
            })
        );
        // And back (the source isn't in the JSON: it comes from the connection).
        let back: Delta = serde_json::from_value(json).unwrap();
        assert_eq!(back.updates[0].source, Source::default());
        assert_eq!(back.updates[0].values, delta.updates[0].values);
        assert_eq!(back.updates[0].timestamp, delta.updates[0].timestamp);
    }

    #[test]
    fn reads_what_a_signal_k_server_sends() {
        // As the Signal K server sends it: no context (own boat), a whole-number value, an
        // object we don't understand, a null, a timestamp with microseconds.
        let delta: Delta = serde_json::from_str(
            r#"{"updates":[{"$source":"n2k.115","timestamp":"2026-11-03T18:04:12.123456Z",
                "values":[{"path":"navigation.headingTrue","value":2},
                          {"path":"navigation.attitude","value":{"roll":0.1,"pitch":0,"yaw":1}},
                          {"path":"environment.depth.belowTransducer","value":null}]}]}"#,
        )
        .unwrap();
        assert_eq!(delta.context, Context::OwnShip);
        let u = &delta.updates[0];
        assert_eq!(u.number(&Path::HeadingTrue), Some(2.0));
        assert!(matches!(
            u.get(&Path::Other("navigation.attitude".into())),
            Some(Value::Other(_))
        ));
        assert_eq!(
            u.timestamp.map(iso_time).unwrap(),
            "2026-11-03T18:04:12.123Z"
        );
    }

    #[test]
    fn a_bad_timestamp_is_left_out() {
        let delta: Delta =
            serde_json::from_str(r#"{"updates":[{"timestamp":"yesterday","values":[]}]}"#).unwrap();
        assert_eq!(delta.updates[0].timestamp, None);
    }

    #[test]
    fn times() {
        assert_eq!(iso_time(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_time(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso_time(-1), "1969-12-31T23:59:59.999Z");
        for ms in [
            0,
            951_782_400_000,
            1_793_741_652_345,
            -86_400_001,
            4_102_444_800_000,
        ] {
            assert_eq!(parse_iso_time(&iso_time(ms)), Some(ms), "{ms}");
        }
        assert_eq!(
            parse_iso_time("2026-11-03T18:04:12Z"),
            Some(1_793_729_052_000)
        );
        assert_eq!(
            parse_iso_time("2026-11-03T18:04:12.5Z"),
            Some(1_793_729_052_500)
        );
        for bad in [
            "",
            "Z",
            "2026-11-03",
            "2026-11-03T18:04:12",
            "2026-13-03T18:04:12Z",
            "2026-11-03T24:00:00Z",
            "2026-11-03T18:04:1xZ",
            "+026-11-03T18:04:12Z",
            "2026-11-03T18:04:12.1e3Z",
            "２026-11-03T18:04:12Z",
        ] {
            assert_eq!(parse_iso_time(bad), None, "{bad}");
        }
    }
}
