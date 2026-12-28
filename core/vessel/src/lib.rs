//! Boat data in a Signal K-shaped store (ADR-0008 §1, docs/03-architecture.md, `vessel`):
//! vessels by [`Context`], each a set of Signal K [`Path`]s holding a value, where it came
//! from and when it arrived. Every input reaches the store as Signal K deltas
//! ([`signalk`]; NMEA 0183 through [`from0183`]), so a Signal K server is just one more
//! input.
//!
//! Our own boat (`vessels.self`) also gets the rules for showing it: whether it's moving,
//! which way to draw it, and how far each value can be trusted. A [`Snapshot`] taken later
//! reports each value's age and whether it is stale, so a lost GPS shows as "stale" in the
//! UI instead of a boat frozen in place (FR-DAT-005).
//!
//! Time is passed in (`now: Instant`) rather than read from the clock, so tests can say
//! "ten seconds later" without waiting.

// Fed from untrusted input (via nmea0183): no ways to panic outside tests.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

pub mod describe;
pub mod from0183;
pub mod from_ais;
pub mod from_n2k;
pub mod from_signalk;
mod geo;
pub mod signalk;
mod wind;
pub mod xdr;

use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::TAU;
use std::time::{Duration, Instant};

pub use nmea0183::LatLon;
use serde::Serialize;

pub use geo::{
    Approach, Stretch, approach, closest_along, destination, distance_bearing, rhumb_far, velocity,
};
pub use signalk::{Context, Delta, Path, Update};
use units::MS_PER_KNOT;

/// Older than this, a value is shown as stale. Position and course come once a second
/// from a typical GPS, heading up to 10 times a second, satellite info less often.
const STALE_POSITION: Duration = Duration::from_secs(5);
const STALE_MOTION: Duration = Duration::from_secs(5);
const STALE_HEADING: Duration = Duration::from_secs(3);
const STALE_FIX: Duration = Duration::from_secs(10);
/// Paths without a limit of their own.
const STALE_OTHER: Duration = Duration::from_secs(10);

/// How long a value at `path` stays fresh: until then, a lower-priority source can't
/// replace it.
fn stale_after(path: &Path) -> Duration {
    match path {
        Path::Position | Path::MagneticVariation | Path::MagneticDeviation => STALE_POSITION,
        Path::CourseOverGroundTrue | Path::CourseOverGroundMagnetic | Path::SpeedOverGround => {
            STALE_MOTION
        }
        Path::HeadingTrue | Path::HeadingMagnetic => STALE_HEADING,
        Path::GnssSatellites
        | Path::GnssHorizontalDilution
        | Path::GnssMethodQuality
        | Path::GnssAntennaAltitude => STALE_FIX,
        _ => STALE_OTHER,
    }
}

// ---- Is the boat moving? (FR-GPS-011, FR-GPS-016) ----
// A GPS standing still still reports a speed, and sometimes a course: its position wanders
// (metres to tens of metres with a poor fix), and speed and course are worked out from that.
// Measured on a u-blox 7 indoors (testdata/nmea/ublox7-stationary-indoors.nmea):
// 3-5 satellites, HDOP 4-7, position wandering 11 m (median) to 26 m, speed 0.2-2.7 kn
// (over 1 kn half the time), and the course left out in 59 of 60 sentences: the receiver
// knows it's meaningless.
//
// A second recording (ublox7-creeping-indoors.nmea) was worse: with only 3-4 satellites and
// often a 2D fix, the position crept steadily for many seconds, giving speeds up to 9.4 kn with
// a smoothly turning course. Only the fix quality tells that apart from real movement: a boat
// outdoors sees 8-12+ satellites with HDOP under 2.
//
// So "moving" needs (0) a solid fix (at least MIN_SATELLITES, HDOP at most MAX_HDOP; sources
// that don't say are given the benefit of the doubt), (1) a course in every message for at
// least COURSE_FOR (a still GPS gives
// a stray one now and then; one did at the start of that recording), (2) the speed, smoothed, above
// a threshold that grows with a poor fix (speed noise grows with HDOP), with hysteresis so it
// doesn't flicker. When not moving: speed 0, no course, no course line. These become Advanced
// settings later.

/// Speed is smoothed with this time constant, starting from zero, so one noisy reading can't
/// make a still boat "move".
const SPEED_SMOOTHING_S: f64 = 2.0;
/// "Moving" needs at least this smoothed speed with a good fix (HDOP about 1)...
pub const MOVING_ABOVE_KNOTS: f64 = 0.5;
/// ...and this much per unit of HDOP with a poorer one (HDOP 6: 1.5 kn).
const MOVING_PER_HDOP_KNOTS: f64 = 0.25;
/// Once moving, the boat stops only below this share of the threshold (hysteresis).
const STOP_FRACTION: f64 = 0.7;
/// The course must have been given without a break for this long.
const COURSE_FOR: Duration = Duration::from_millis(1500);
/// With no speed from the boat (a GPS or Signal K server sending only positions): speed and
/// course worked out from the positions of the last FROM_POSITIONS, at least
/// FROM_POSITIONS_SPAN apart, as a source below every connection, so a speed the boat sends
/// always wins. "Moving" then works as with a sent speed: smoothed, against the fix's threshold.
const FROM_POSITIONS: Duration = Duration::from_secs(15);
const FROM_POSITIONS_SPAN: Duration = Duration::from_secs(5);
const FROM_POSITIONS_SOURCE: Source = Source {
    id: u8::MAX,
    rank: u8::MAX,
};
/// With fewer satellites than this, or HDOP above MAX_HDOP, speed and course aren't trusted.
const MIN_SATELLITES: u8 = 5;
const MAX_HDOP: f64 = 4.0;
/// A "good" fix, for the signal-strength bars: at least this many satellites and HDOP at most.
const GOOD_SATELLITES: u8 = 7;
const GOOD_HDOP: f64 = 2.0;

/// GPS signal strength in a word, for the bars in the app: "none" (no fix), "weak" (speed and
/// course not trusted, FR-GPS-016), "fair" or "good". Unknown numbers don't count against a fix.
pub fn signal_level(has_fix: bool, satellites: Option<u8>, hdop: Option<f64>) -> &'static str {
    if !has_fix {
        "none"
    } else if satellites.is_some_and(|n| n < MIN_SATELLITES) || hdop.is_some_and(|h| h > MAX_HDOP) {
        "weak"
    } else if satellites.is_some_and(|n| n < GOOD_SATELLITES) || hdop.is_some_and(|h| h > GOOD_HDOP)
    {
        "fair"
    } else {
        "good"
    }
}

/// Where the 6-minute mark on the course line is (FR-NAV-002; to become a setting): how far
/// apart the boat and the mark are shows the speed.
const COG_VECTOR_MINUTES: f64 = 6.0;
/// The course line runs to the edge of any screen, to see exactly where on shore, or which
/// distant route point, the boat is heading to. The heading is shown by which way the boat
/// symbol points, with no line of its own.
const FAR_LINE_NM: f64 = 3000.0;

/// Where a reading came from: which connection (`id`) and how far it's trusted (`rank`,
/// lower is better). FR-DAT-005 / FR-GPS-010: a lower-priority source can't replace a fresh
/// value from a higher-priority one, but takes over as soon as that goes stale. Between
/// sources of the same rank, the one in charge stays in charge while it's fresh: two that
/// disagree (a simulator's broadcast and a GPS 4 km apart) would otherwise take turns, and the
/// boat jump between them every second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Source {
    pub id: u8,
    pub rank: u8,
}

/// The source of this computer's own values (its load, its power). The connections' ids start
/// at 1.
pub const THIS_DEVICE: Source = Source { id: 0, rank: 0 };

/// Who gave a value (FR-DAT-006, FR-DAT-015), so a tile can say when one wasn't measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Sent by an instrument, straight or through a Signal K server. A display that works out
    /// the true wind itself can't be told from one that measures.
    Instruments,
    /// Worked out by the Signal K server, from its instruments' values.
    Signalk,
    /// Worked out here.
    Openwater,
    /// This computer's own.
    Device,
}

/// The `$source` of a Signal K server's plugin that works out values from others
/// (signalk-derived-data; a plugin's values carry its id). Any other plugin may be passing on an
/// instrument's readings, so its values count as sent.
const DERIVED_DATA: &str = "derived-data";

impl Origin {
    /// From a source and its label (`Update::label`; empty: worked out here).
    fn of(source: Source, label: &str) -> Origin {
        if label.is_empty() {
            Origin::Openwater
        } else if source == THIS_DEVICE {
            Origin::Device
        } else if source_name(label) == DERIVED_DATA {
            Origin::Signalk
        } else {
            Origin::Instruments
        }
    }

    /// In words, for under a value's name.
    fn text(self) -> &'static str {
        match self {
            Origin::Instruments => "From instruments",
            Origin::Signalk => "Calculated by Signal K",
            Origin::Openwater => "Calculated by OpenWater",
            Origin::Device => "From this device",
        }
    }
}

/// Signal K's own `$source` in a label: without the connection's id, which comes first.
fn source_name(label: &str) -> &str {
    label.split_once('.').map_or(label, |(_, name)| name)
}

/// The longest label kept with a value; a server may send any.
const MAX_LABEL: usize = 80;

/// A value, when it arrived, and from where.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reading<T> {
    value: T,
    at: Instant,
    source: Source,
}

/// GNSS fix quality, from GGA.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Fix {
    pub satellites: Option<u8>,
    pub hdop: Option<f64>,
    /// e.g. "gps", "dgps", "rtk_fixed", "estimated".
    pub quality: &'static str,
}

// ---- Other ships (AIS, FR-DAT-010) ----
// How often a ship reports depends on its class and speed (ITU-R M.1371): class A every 2-10 s
// under way and every 3 minutes at anchor or moored; class B every 30 s above 2 knots and every
// 3 minutes below. So a ship is "lost" (drawn as such) when it has missed about two reports.

/// A connection's AIS is used while it has sent any within this, and lower connections' is
/// ignored (FR-DAT-005, ADR-0008 §2: no merging).
const AIS_SOURCE_FOR: Duration = Duration::from_secs(360);
/// Lost after this without a position: above FAST_KNOTS...
const LOST_FAST: Duration = Duration::from_secs(90);
/// ...and slower, or still.
const LOST_SLOW: Duration = Duration::from_secs(420);
const FAST_KNOTS: f64 = 2.0;
/// Forgotten after this without a word.
const FORGET_AFTER: Duration = Duration::from_secs(20 * 60);
/// A ship slower than this is drawn as still (ADR-0008 §6), whatever its status says: many at
/// a dock report "under way" at 0 knots.
const STILL_BELOW_KNOTS: f64 = 0.5;
/// The most ships kept: a busy harbor has a few hundred. Past this, the longest silent goes.
const MAX_SHIPS: usize = 2000;
/// How often ships gone quiet are dropped. [`Store::ships`] leaves them out at once; this only
/// frees the memory, so it needn't run for every AIS message.
const FORGET_EVERY: Duration = Duration::from_secs(10);
/// At most this many of our own values under names we don't know (a boat's own may have a
/// few hundred: engines, tanks, batteries, sensors).
const MAX_OWN_OTHER_PATHS: usize = 1000;

/// Every vessel we know of, by context: our own boat, and other ships by MMSI.
#[derive(Debug, Default, Clone)]
pub struct Store {
    own: Vessel,
    ships: BTreeMap<u32, Ship>,
    /// The connection whose AIS is in use, and when it last sent some.
    ais_source: Option<Reading<()>>,
    /// When ships gone quiet were last dropped.
    forgot: Option<Instant>,
}

impl Store {
    /// Take in one delta received at `now`.
    pub fn apply(&mut self, delta: &Delta, now: Instant) {
        match delta.context {
            Context::OwnShip => {
                for update in &delta.updates {
                    self.own.apply(update, now);
                }
                self.own.keep_wind(now);
            }
            Context::Mmsi(mmsi) => {
                for update in &delta.updates {
                    if self.ais_from(update.source, now) {
                        self.ships
                            .entry(mmsi)
                            .or_insert_with(|| Ship::new(now))
                            .apply(update, now);
                    }
                }
                self.forget(now);
            }
            // A vessel named some other way (a Signal K server's): not kept yet.
            Context::Other(_) => {}
        }
    }

    /// Whether any AIS has come in since the store was made (a connection with an AIS receiver
    /// on it): ships passing close and rescue beacons can only warn then.
    pub fn ais_heard(&self) -> bool {
        self.ais_source.is_some()
    }

    /// Whether AIS from `source` is used: it is the source in use, or one ranked higher, or
    /// the one in use has gone quiet.
    fn ais_from(&mut self, source: Source, now: Instant) -> bool {
        let kept = self.ais_source.is_some_and(|r| {
            r.source.id != source.id
                && r.source.rank <= source.rank
                && age(r.at, now) <= AIS_SOURCE_FOR
        });
        if !kept {
            self.ais_source = Some(Reading {
                value: (),
                at: now,
                source,
            });
        }
        !kept
    }

    /// Drop the ships gone quiet (every [`FORGET_EVERY`]), and the longest silent past
    /// [`MAX_SHIPS`] (only when a new one has just made too many).
    fn forget(&mut self, now: Instant) {
        if self.forgot.is_none_or(|t| age(t, now) >= FORGET_EVERY) {
            self.ships.retain(|_, s| age(s.heard, now) <= FORGET_AFTER);
            self.forgot = Some(now);
        }
        while self.ships.len() > MAX_SHIPS {
            let oldest = self
                .ships
                .iter()
                .min_by_key(|(_, s)| s.heard)
                .map(|(mmsi, _)| *mmsi);
            match oldest {
                Some(mmsi) => self.ships.remove(&mmsi),
                None => break,
            };
        }
    }

    /// Every value held for our own boat, by Signal K path, with its age in milliseconds:
    /// what a Signal K server sent beyond navigation (engine, tanks, batteries...), for the
    /// dashboard to come (FR-DAT-003).
    pub fn own_values(&self, now: Instant) -> Vec<(&Path, &signalk::Value, u64)> {
        self.own
            .paths
            .iter()
            .map(|(path, r)| {
                let age_ms = u64::try_from(age(r.at, now).as_millis()).unwrap_or(u64::MAX);
                (path, &r.value, age_ms)
            })
            .collect()
    }

    /// Our own boat's values for the dashboard's tiles (docs/10 §10.12, FR-DAT-011): every
    /// number or text held, named, most useful first (then by name). Speed and course over
    /// ground are the chart's (smoothed; none while not moving), so a tile and the chart agree.
    /// Values stay in SI units, as Signal K has them.
    pub fn boat_values(&self, now: Instant) -> Vec<BoatValue> {
        let snap = self.own.snapshot(now);
        let mut out: Vec<BoatValue> = self
            .own
            .paths
            .iter()
            .filter_map(|(path, r)| {
                let p = path.as_str();
                let stale = age(r.at, now) > stale_after(path);
                let value: serde_json::Value = match (path, &r.value) {
                    (Path::SpeedOverGround, _) => snap
                        .sog_knots
                        .as_ref()
                        .map(|v| (v.value * MS_PER_KNOT).into()),
                    (Path::CourseOverGroundTrue, _) => snap
                        .cog_true_deg
                        .as_ref()
                        .map(|v| v.value.to_radians().into()),
                    (_, signalk::Value::Number(n)) if n.is_finite() => Some((*n).into()),
                    (_, signalk::Value::Text(t)) => Some(t.clone().into()),
                    _ => None,
                }?;
                let (name, kind) = describe::describe(p, value.is_string());
                let label = self.own.labels.get(path).map_or("", String::as_str);
                let origin = Origin::of(r.source, label);
                Some(BoatValue {
                    path: p.to_string(),
                    name,
                    short: describe::short(p),
                    about: describe::about(p),
                    kind,
                    value,
                    stale,
                    low: None,
                    high: None,
                    averages: BTreeMap::new(),
                    origin,
                    origin_text: origin.text(),
                    origin_how: (origin == Origin::Openwater)
                        .then(|| describe::how(p))
                        .flatten(),
                    origin_name: (origin != Origin::Openwater)
                        .then(|| source_name(label).to_string()),
                    true_wind: false,
                })
            })
            .collect();
        for (path, n) in wind::work_out(&self.own.wind_inputs(now)) {
            // One of its inputs has stopped: the others would go on moving a wind marked as not
            // updating. The last one stands, unless one sent since then does.
            let x = if n.fresh {
                n.x
            } else {
                let sent = self.own.number(&Path::from(path.to_string()));
                match self.own.last_wind.get(path) {
                    Some(&(x, at)) if sent.is_none_or(|s| s.at <= at) => x,
                    _ => continue,
                }
            };
            out.retain(|v| v.path != path);
            out.push(BoatValue {
                stale: !n.fresh,
                ..BoatValue::worked_out(path, Some(x), n.how)
            });
        }
        wind::mark_true_wind(&mut out);
        sort_values(&mut out);
        out
    }

    /// Everything a shell needs to draw our own boat, as of `now`.
    pub fn snapshot(&self, now: Instant) -> Snapshot {
        self.own.snapshot(now)
    }

    /// Other ships with a position, as of `now`, for the map (FR-DAT-010). Only those from
    /// the AIS source in use: when a higher connection takes over, the old one's ships go
    /// with it rather than lingering, mixed in (ADR-0008 §2: no merging).
    pub fn ships(&self, now: Instant) -> Vec<ShipView> {
        let Some(source) = self.ais_source.map(|r| r.source.id) else {
            return Vec::new();
        };
        // Our own boat, to tell how each ship stands from us: a fresh position, and its motion
        // (none while it isn't moving, FR-GPS-016).
        let own = self.own.snapshot(now);
        let us = own.position.filter(|p| !p.stale).map(|p| {
            let motion = match (&own.cog_true_deg, &own.sog_knots) {
                (Some(c), Some(s)) if own.moving && !c.stale && !s.stale => {
                    velocity(c.value, s.value * MS_PER_KNOT)
                }
                _ => (0.0, 0.0),
            };
            (p.value, motion)
        });
        self.ships
            .iter()
            .filter(|(_, s)| s.source == source && age(s.heard, now) <= FORGET_AFTER)
            .filter_map(|(mmsi, s)| s.view(*mmsi, now))
            .map(|mut ship| {
                if let Some((here, motion)) = us {
                    ship.set_approach(here, motion);
                }
                ship
            })
            .collect()
    }
}

/// One other ship: its paths as last heard (from the AIS source in use), and when.
#[derive(Debug, Clone)]
struct Ship {
    paths: BTreeMap<Path, Reading<signalk::Value>>,
    heard: Instant,
    /// The connection last heard from (`Source::id`).
    source: u8,
}

impl Ship {
    fn new(now: Instant) -> Self {
        Ship {
            paths: BTreeMap::new(),
            heard: now,
            source: 0,
        }
    }

    fn apply(&mut self, update: &Update, now: Instant) {
        for v in &update.values {
            self.paths.insert(
                v.path.clone(),
                Reading {
                    value: v.value.clone(),
                    at: now,
                    source: update.source,
                },
            );
        }
        self.heard = now;
        self.source = update.source.id;
    }

    fn value(&self, path: &Path) -> Option<&signalk::Value> {
        self.paths.get(path).map(|r| &r.value)
    }

    fn number(&self, path: &Path) -> Option<f64> {
        match self.value(path)? {
            signalk::Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    fn text(&self, path: &Path) -> Option<String> {
        match self.value(path)? {
            signalk::Value::Text(t) => Some(t.clone()),
            _ => None,
        }
    }

    /// A number inside a JSON object value, e.g. `design.length`'s `overall`.
    fn field(&self, path: &Path, key: &str) -> Option<f64> {
        match self.value(path)? {
            signalk::Value::Other(json) => json.get(key)?.as_f64(),
            _ => None,
        }
    }

    fn view(&self, mmsi: u32, now: Instant) -> Option<ShipView> {
        let at = self.paths.get(&Path::Position)?;
        let signalk::Value::Position(p) = at.value else {
            return None;
        };
        // Motion only alongside the position it came with: an old course on a new position
        // would point the wrong way.
        let with_position = |path: &Path| {
            self.paths
                .get(path)
                .filter(|r| r.at == at.at)
                .and_then(|r| match r.value {
                    signalk::Value::Number(n) => Some(n),
                    _ => None,
                })
        };
        let sog_knots = with_position(&Path::SpeedOverGround).map(|s| s / MS_PER_KNOT);
        let state = self.text(&Path::NavigationState);
        let still = matches!(state.as_deref(), Some("moored" | "anchored"))
            || sog_knots.is_none_or(|s| s < STILL_BELOW_KNOTS);
        let since = age(at.at, now);
        let lost_after = if sog_knots.is_some_and(|s| s > FAST_KNOTS) {
            LOST_FAST
        } else {
            LOST_SLOW
        };
        let lost = since > lost_after;
        let cog_deg = with_position(&Path::CourseOverGroundTrue).map(f64::to_degrees);
        let here = LatLon {
            lat: p.latitude,
            lon: p.longitude,
        };
        // Its course line: where it will be in 6 minutes, as for our own boat (FR-NAV-002).
        // None for a still or lost ship (ADR-0008 §6).
        let vector_end = match (cog_deg, sog_knots) {
            (Some(c), Some(s)) if !still && !lost => Some(Point::from(destination(
                here,
                c,
                s * COG_VECTOR_MINUTES / 60.0,
            ))),
            _ => None,
        };
        let aton = self
            .field(&Path::AtonType, "id")
            .and_then(|t| u8::try_from(t as i64).ok());
        let flag = |p: Path| {
            matches!(
                self.value(&p),
                Some(signalk::Value::Other(serde_json::Value::Bool(true)))
            )
        };
        let (virtual_aid, off_position) = (flag(Path::AtonVirtual), flag(Path::AtonOffPosition));
        let safety = self
            .paths
            .get(&Path::AisSafetyText)
            .and_then(|r| match &r.value {
                signalk::Value::Text(t) => Some((t.clone(), age(r.at, now).as_secs())),
                _ => None,
            });
        let beacon_test = beacon(mmsi).is_some()
            && being_tested(
                state.as_deref(),
                safety.as_ref().map(|(t, a)| (t.as_str(), *a)),
            );
        Some(ShipView {
            mmsi,
            name: self.text(&Path::Name),
            call_sign: self.text(&Path::CallSign),
            class: self.text(&Path::AisClass),
            ship_type: self
                .field(&Path::AisShipType, "id")
                .and_then(|t| u8::try_from(t as i64).ok()),
            position: Point::from(here),
            cog_deg,
            sog_knots,
            heading_deg: with_position(&Path::HeadingTrue).map(f64::to_degrees),
            state,
            still,
            length_m: self.field(&Path::Length, "overall"),
            beam_m: self.number(&Path::Beam),
            from_bow_m: self.number(&Path::AisFromBow),
            from_centre_m: self.number(&Path::AisFromCenter),
            draft_m: self.field(&Path::Draft, "current"),
            destination: self.text(&Path::DestinationName),
            age_s: since.as_secs(),
            lost,
            vector_end,
            kind: match (aton, beacon(mmsi)) {
                (Some(t), _) => Some(aton_kind(t)),
                (_, Some(Beacon::Sart)) => Some("Rescue beacon (AIS-SART)"),
                (_, Some(Beacon::Mob)) => Some("Crew overboard beacon"),
                (_, Some(Beacon::Epirb)) => Some("Distress beacon (EPIRB)"),
                (None, None) => self
                    .field(&Path::AisShipType, "id")
                    .and_then(|t| u8::try_from(t as i64).ok())
                    .and_then(ship_kind),
            },
            // A beacon's status is the same whatever kind it is ("AIS-SART active"): its kind is
            // the card's title, so this says only whether it's in earnest.
            doing: if beacon_test {
                Some("Being tested, not a distress")
            } else if beacon(mmsi).is_some() {
                Some("Active")
            } else if off_position {
                Some("Not where it should be: it may have drifted")
            } else if virtual_aid {
                Some("Virtual: shown by radio only, nothing is there")
            } else if aton.is_some() {
                Some("Sends its position by AIS")
            } else {
                self.text(&Path::NavigationState).as_deref().and_then(doing)
            },
            aton,
            virtual_aid,
            off_position,
            distance_m: None,
            bearing_deg: None,
            cpa_m: None,
            tcpa_s: None,
            source: at.source.id,
            beacon: beacon(mmsi),
            alarm: None,
            alarm_in_s: None,
            ghost: None,
            safety_text: safety.as_ref().map(|(t, _)| t.clone()),
            safety_age_s: safety.map(|(_, a)| a),
            beacon_test,
        })
    }
}

/// One vessel's paths, and for our own boat, what's needed to decide whether it's moving.
#[derive(Debug, Default, Clone)]
struct Vessel {
    /// The value in use at each path: from the best source that's fresh (FR-DAT-005).
    paths: BTreeMap<Path, Reading<signalk::Value>>,
    /// Each one's `Update::label`; empty for a value worked out here.
    labels: BTreeMap<Path, String>,
    /// Each wind worked out here (wind.rs) as it last was with all it needs fresh, and when that
    /// was, by path. Not kept up while the wind is sent.
    last_wind: BTreeMap<&'static str, (f64, Instant)>,
    /// The last course seen while moving (FR-GPS-011), radians: used to orient the boat when
    /// it stops.
    last_good_cog: Option<Reading<f64>>,
    /// Speed in knots, smoothed (see SPEED_SMOOTHING_S), from the source whose speed is in
    /// use.
    smooth_sog: Option<Reading<f64>>,
    /// Since when every speed update has carried a course (None: the latest didn't). GPSes
    /// (u-blox) leave the course out when they know it means nothing, e.g. standing still.
    course_since: Option<Instant>,
    moving: bool,
    /// The positions of the last FROM_POSITIONS, for a speed when the boat sends none.
    recent: VecDeque<(Instant, LatLon)>,
}

impl Vessel {
    /// Take in one update. Values in it replace the ones held unless a better source's are
    /// still fresh.
    fn apply(&mut self, update: &Update, now: Instant) {
        let src = update.source;
        for v in &update.values {
            match v.path {
                // Below, together: whether a speed came with a course matters.
                Path::SpeedOverGround | Path::CourseOverGroundTrue => {}
                _ => {
                    self.take(v.path.clone(), v.value.clone(), now, src, &update.label);
                }
            }
        }
        // A magnetic heading becomes a true one with the variation: the update's own (HDG
        // carries it), else the latest known.
        if update.get(&Path::HeadingTrue).is_none()
            && let Some(magnetic) = update.number(&Path::HeadingMagnetic)
        {
            let variation = update
                .number(&Path::MagneticVariation)
                .or_else(|| self.number(&Path::MagneticVariation).map(|r| r.value));
            if let Some(variation) = variation {
                let heading = signalk::Value::Number((magnetic + variation).rem_euclid(TAU));
                self.take(Path::HeadingTrue, heading, now, src, "");
            }
        }
        let cog = update.number(&Path::CourseOverGroundTrue);
        let sog = update.number(&Path::SpeedOverGround);
        self.set_motion(cog, sog, now, src, &update.label);
        if update.get(&Path::Position).is_some() {
            self.motion_from_positions(now);
        }
    }

    /// Speed and course from the recent positions, while no connection sends a speed.
    fn motion_from_positions(&mut self, now: Instant) {
        let Some(here) = self.position().filter(|p| p.at == now).map(|p| p.value) else {
            return;
        };
        self.recent.push_back((now, here));
        while self
            .recent
            .front()
            .is_some_and(|(at, _)| age(*at, now) > FROM_POSITIONS)
        {
            self.recent.pop_front();
        }
        let sent = self
            .number(&Path::SpeedOverGround)
            .is_some_and(|r| r.source != FROM_POSITIONS_SOURCE && age(r.at, now) <= STALE_MOTION);
        let Some(&(then, there)) = self.recent.front() else {
            return;
        };
        let span = age(then, now);
        if sent || span < FROM_POSITIONS_SPAN {
            return;
        }
        let (metres, bearing) = geo::distance_bearing(there, here);
        self.set_motion(
            Some(bearing.to_radians()),
            Some(metres / span.as_secs_f64()),
            now,
            FROM_POSITIONS_SOURCE,
            "",
        );
    }

    /// Store `value` at `path` unless another source as good or better has a value there
    /// that's still fresh. True if it was stored.
    ///
    /// A value a Signal K server worked out gives way to any instrument's, whichever connection
    /// is higher; and on one connection, which may carry several, an instrument's comes first,
    /// then the server's, then ours (FR-DAT-015): they'd take turns otherwise.
    fn take(
        &mut self,
        path: Path,
        value: signalk::Value,
        now: Instant,
        source: Source,
        label: &str,
    ) -> bool {
        // A name not seen before, outside the paths we know (any NMEA XDR name, any Signal K
        // path): only while there's room, or anything on the boat network could send new names
        // without end and fill a 2 GB Pi. Names that stopped coming make room first.
        if matches!(path, Path::Other(_)) && !self.paths.contains_key(&path) {
            let others = self
                .paths
                .keys()
                .filter(|p| matches!(p, Path::Other(_)))
                .count();
            if others >= MAX_OWN_OTHER_PATHS {
                self.paths
                    .retain(|p, r| !matches!(p, Path::Other(_)) || age(r.at, now) <= FORGET_AFTER);
                let others = self
                    .paths
                    .keys()
                    .filter(|p| matches!(p, Path::Other(_)))
                    .count();
                if others >= MAX_OWN_OTHER_PATHS {
                    return false;
                }
                let paths = &self.paths;
                self.labels.retain(|p, _| paths.contains_key(p));
            }
        }
        let stale = stale_after(&path);
        let new = Origin::of(source, label);
        let kept = self.paths.get(&path).is_some_and(|r| {
            let held = Origin::of(r.source, self.labels.get(&path).map_or("", String::as_str));
            let as_good = if r.source.id == source.id {
                let place = |o| match o {
                    Origin::Instruments | Origin::Device => 0,
                    Origin::Signalk => 1,
                    Origin::Openwater => 2,
                };
                place(held) < place(new)
            } else {
                let place = |o, s: Source| (o == Origin::Signalk, s.rank);
                place(held, r.source) <= place(new, source)
            };
            as_good && age(r.at, now) <= stale
        });
        if !kept {
            let label = label
                .char_indices()
                .nth(MAX_LABEL)
                .and_then(|(end, _)| label.get(..end))
                .unwrap_or(label);
            if self.labels.get(&path).is_none_or(|l| l != label) {
                self.labels.insert(path.clone(), label.to_string());
            }
            self.paths.insert(
                path,
                Reading {
                    value,
                    at: now,
                    source,
                },
            );
        }
        !kept
    }

    /// The number held at `path`, if there is one.
    fn number(&self, path: &Path) -> Option<Reading<f64>> {
        let r = self.paths.get(path)?;
        match r.value {
            signalk::Value::Number(value) => Some(Reading {
                value,
                at: r.at,
                source: r.source,
            }),
            _ => None,
        }
    }

    fn position(&self) -> Option<Reading<LatLon>> {
        let r = self.paths.get(&Path::Position)?;
        match r.value {
            signalk::Value::Position(p) => Some(Reading {
                value: LatLon {
                    lat: p.latitude,
                    lon: p.longitude,
                },
                at: r.at,
                source: r.source,
            }),
            _ => None,
        }
    }

    /// The latest fix: its quality, with the satellites and HDOP sent along with it.
    fn fix(&self) -> Option<Reading<Fix>> {
        let q = self.paths.get(&Path::GnssMethodQuality)?;
        let signalk::Value::Text(text) = &q.value else {
            return None;
        };
        let with_it = |path| {
            self.number(path)
                .filter(|r| r.source == q.source && r.at == q.at)
                .map(|r| r.value)
        };
        Some(Reading {
            value: Fix {
                satellites: with_it(&Path::GnssSatellites).and_then(satellite_count),
                hdop: with_it(&Path::GnssHorizontalDilution),
                quality: quality_name(text),
            },
            at: q.at,
            source: q.source,
        })
    }

    /// Course in radians, speed in metres per second.
    fn set_motion(
        &mut self,
        cog: Option<f64>,
        sog: Option<f64>,
        now: Instant,
        src: Source,
        label: &str,
    ) {
        if let Some(s) = sog
            // Only if this source's speed was taken (a better source may be in charge).
            && self.take(Path::SpeedOverGround, signalk::Value::Number(s), now, src, label)
        {
            self.smooth_speed(s / MS_PER_KNOT, now, src);
            self.course_since = match (cog, self.course_since) {
                (Some(_), Some(since)) => Some(since),
                (Some(_), None) => Some(now),
                (None, _) => None,
            };
            self.update_moving(now);
        }
        if let Some(c) = cog {
            let ours = self.take(
                Path::CourseOverGroundTrue,
                signalk::Value::Number(c),
                now,
                src,
                label,
            );
            // Not while slowing down under hysteresis: only while this reading's own speed
            // says the course means something.
            let fast = sog.is_some_and(|s| s / MS_PER_KNOT >= self.moving_threshold(now));
            if ours && self.moving && fast {
                self.last_good_cog = Some(Reading {
                    value: c,
                    at: now,
                    source: src,
                });
            }
        }
    }

    /// Exponential smoothing with time constant SPEED_SMOOTHING_S, restarting from zero when
    /// the source changes or after a long gap.
    fn smooth_speed(&mut self, knots: f64, now: Instant, src: Source) {
        let previous = self
            .smooth_sog
            .filter(|p| p.source == src && age(p.at, now) <= STALE_MOTION)
            .map_or((0.0, Duration::from_secs(1)), |p| (p.value, age(p.at, now)));
        let (value, dt) = previous;
        let weight = 1.0 - (-dt.as_secs_f64() / SPEED_SMOOTHING_S).exp();
        self.smooth_sog = Some(Reading {
            value: value + weight * (knots - value),
            at: now,
            source: src,
        });
    }

    /// The latest fix, if it's fresh.
    fn fresh_fix(&self, now: Instant) -> Option<Fix> {
        self.fix()
            .filter(|f| age(f.at, now) <= STALE_FIX)
            .map(|f| f.value)
    }

    /// The speed in knots above which the boat counts as moving: higher with a poorer fix.
    fn moving_threshold(&self, now: Instant) -> f64 {
        let hdop = self.fresh_fix(now).and_then(|f| f.hdop).unwrap_or(1.0);
        MOVING_ABOVE_KNOTS.max(MOVING_PER_HDOP_KNOTS * hdop)
    }

    /// The latest fix (if any, and fresh) is too weak to trust speed and course.
    fn weak_fix(&self, now: Instant) -> bool {
        self.fresh_fix(now).is_some_and(|f| {
            f.satellites.is_some_and(|n| n < MIN_SATELLITES) || f.hdop.is_some_and(|h| h > MAX_HDOP)
        })
    }

    fn update_moving(&mut self, now: Instant) {
        if self.weak_fix(now) {
            self.moving = false;
            return;
        }
        let threshold = self.moving_threshold(now);
        let speed = self.smooth_sog.map_or(0.0, |r| r.value);
        let course_steady = self
            .course_since
            .is_some_and(|since| age(since, now) >= COURSE_FOR);
        self.moving = course_steady
            && if self.moving {
                speed >= STOP_FRACTION * threshold
            } else {
                speed >= threshold
            };
    }

    /// Moving, with a fresh speed reading (FR-GPS-011).
    fn is_moving(&self, now: Instant) -> bool {
        self.moving
            && self
                .number(&Path::SpeedOverGround)
                .is_some_and(|r| age(r.at, now) <= STALE_MOTION)
    }

    /// What the true wind is worked out from (wind.rs).
    fn wind_inputs(&self, now: Instant) -> wind::Inputs {
        let num = |path: Path| {
            let r = self.number(&path).filter(|r| r.value.is_finite())?;
            Some(wind::Num {
                x: r.value,
                at: r.at,
                fresh: age(r.at, now) <= stale_after(&path),
                how: None,
            })
        };
        // The chart's speed: smoothed, and none while not moving. Not taken from the snapshot,
        // whose speed is zero once the GPS stops: the last wind shown would jump by the boat's
        // speed then.
        let motion = num(Path::SpeedOverGround)
            .filter(|s| !(s.fresh && self.weak_fix(now)))
            .map(|sent| {
                let course = num(Path::CourseOverGroundTrue).filter(|_| self.moving);
                let knots = self.smooth_sog.filter(|_| course.is_some());
                wind::Motion {
                    speed: wind::Num {
                        x: knots.map_or(0.0, |r| r.value * MS_PER_KNOT),
                        ..sent
                    },
                    course,
                }
            });
        wind::Inputs {
            apparent_angle: num(Path::WindAngleApparent),
            apparent_speed: num(Path::WindSpeedApparent),
            through_water: num(Path::SpeedThroughWater),
            motion,
            heading: num(Path::HeadingTrue),
            variation: num(Path::MagneticVariation).map(|v| v.x),
            water_angle: num(Path::WindAngleTrueWater),
            water_speed: num(Path::WindSpeedTrue),
            ground_angle: num(Path::WindAngleTrueGround),
            ground_speed: num(Path::WindSpeedOverGround),
            direction_true: num(Path::WindDirectionTrue),
            direction_magnetic: num(Path::WindDirectionMagnetic),
        }
    }

    /// Keeps the wind worked out now, to show once something it needs stops.
    fn keep_wind(&mut self, now: Instant) {
        for (path, n) in wind::work_out(&self.wind_inputs(now)) {
            if n.fresh {
                self.last_wind.insert(path, (n.x, n.at));
            }
        }
    }

    /// An angle held at `path`, in degrees (what the shells show).
    fn degrees(&self, path: &Path) -> Option<Reading<f64>> {
        self.number(path).map(|r| Reading {
            value: r.value.to_degrees(),
            ..r
        })
    }

    fn snapshot(&self, now: Instant) -> Snapshot {
        let position = view(self.position(), now, STALE_POSITION);
        let moving = self.is_moving(now);
        // Not moving: no course, and a speed of zero rather than the GPS's jitter. Moving:
        // the smoothed speed.
        let cog =
            view(self.degrees(&Path::CourseOverGroundTrue), now, STALE_MOTION).filter(|_| moving);
        let sog = view(self.number(&Path::SpeedOverGround), now, STALE_MOTION).map(|v| Value {
            value: if moving {
                self.smooth_sog.map_or(v.value / MS_PER_KNOT, |r| r.value)
            } else {
                0.0
            },
            ..v
        });
        let heading = view(self.degrees(&Path::HeadingTrue), now, STALE_HEADING);
        let orientation = self.orientation(now);

        let fresh = |v: &Option<Value<LatLon>>| v.as_ref().filter(|v| !v.stale).map(|v| v.value);
        let here = fresh(&position);
        let underway = match (here, &cog, &sog) {
            (Some(p), Some(c), Some(s)) if !c.stale && !s.stale => Some((p, c.value, s.value)),
            _ => None,
        };
        let cog_vector_end =
            underway.map(|(p, c, s)| destination(p, c, s * COG_VECTOR_MINUTES / 60.0));
        let cog_line_end = underway.map(|(p, c, _)| rhumb_far(p, c, FAR_LINE_NM));

        Snapshot {
            position,
            cog_true_deg: cog,
            sog_knots: sog,
            heading_true_deg: heading,
            variation_deg: view(self.degrees(&Path::MagneticVariation), now, Duration::MAX),
            fix: view(self.fix(), now, STALE_FIX),
            orientation,
            moving,
            weak_fix: self.weak_fix(now),
            cog_vector_end: cog_vector_end.map(Point::from),
            cog_line_end: cog_line_end.map(Point::from),
        }
    }

    /// Which way to draw the boat (FR-NAV-001, FR-GPS-011): the heading sensor if it's
    /// fresh; else COG when moving at ≥ 1 kn; else the last good COG, marked uncertain.
    fn orientation(&self, now: Instant) -> Option<Orientation> {
        let fresh =
            |r: Option<Reading<f64>>, limit: Duration| r.filter(|r| age(r.at, now) <= limit);
        if let Some(h) = fresh(self.degrees(&Path::HeadingTrue), STALE_HEADING) {
            return Some(Orientation {
                deg: h.value,
                source: OrientationSource::Heading,
                uncertain: false,
            });
        }
        if self.is_moving(now)
            && let Some(c) = fresh(self.degrees(&Path::CourseOverGroundTrue), STALE_MOTION)
        {
            return Some(Orientation {
                deg: c.value,
                source: OrientationSource::Cog,
                uncertain: false,
            });
        }
        self.last_good_cog.map(|c| Orientation {
            deg: c.value.to_degrees(),
            source: OrientationSource::LastCog,
            uncertain: true,
        })
    }
}

fn age(at: Instant, now: Instant) -> Duration {
    now.saturating_duration_since(at)
}

fn view<T: Copy>(
    reading: Option<Reading<T>>,
    now: Instant,
    stale_after: Duration,
) -> Option<Value<T>> {
    reading.map(|r| {
        let age = age(r.at, now);
        Value {
            value: r.value,
            age_ms: u64::try_from(age.as_millis()).unwrap_or(u64::MAX),
            stale: age > stale_after,
            source: r.source.id,
        }
    })
}

/// A satellite count sent as a number; nonsense (negative, huge, fractional) is ignored.
fn satellite_count(n: f64) -> Option<u8> {
    // `as` from a float saturates; the checks make it exact.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (n.fract() == 0.0 && (0.0..=255.0).contains(&n)).then_some(n as u8)
}

/// Signal K's `methodQuality` words (see `from0183::method_quality`) as the short names the
/// shells get.
fn quality_name(text: &str) -> &'static str {
    match text {
        "no GPS" => "invalid",
        "GNSS Fix" => "gps",
        "DGNSS fix" => "dgps",
        "Precise GNSS" => "pps",
        "RTK fixed integer" => "rtk_fixed",
        "RTK float" => "rtk_float",
        "Estimated (DR) mode" => "estimated",
        "Manual input" => "manual",
        "Simulator mode" => "simulation",
        _ => "unknown",
    }
}

// ---- What shells see (serialised to JSON for the FFI, ADR-0005) ----

/// A value with its age. `stale` means "don't trust this for navigation".
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Value<T> {
    pub value: T,
    pub age_ms: u64,
    pub stale: bool,
    /// The connection it came from (`Source::id`), so the active source can be shown.
    pub source: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
}

/// A position from outside (a shell, a file, the settings) is somewhere on the globe: real
/// numbers, latitude within ±90°, longitude within ±180°. The one check for every position the
/// core is given.
pub fn on_earth(lat: f64, lon: f64) -> bool {
    lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0
}

impl From<Point> for LatLon {
    fn from(p: Point) -> Self {
        LatLon {
            lat: p.lat,
            lon: p.lon,
        }
    }
}

impl From<LatLon> for Point {
    fn from(p: LatLon) -> Self {
        Point {
            lat: p.lat,
            lon: p.lon,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Orientation {
    pub deg: f64,
    pub source: OrientationSource,
    /// True when guessing from an old course (FR-GPS-011): draw it differently.
    pub uncertain: bool,
}

/// Where the way the boat is drawn comes from; the state gives it as "heading", "cog" or
/// "last_cog".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrientationSource {
    /// The heading sensor.
    Heading,
    /// The course over ground, while moving.
    Cog,
    /// The last good course, when still: uncertain.
    LastCog,
}

/// A rescue beacon, told by its MMSI; the state gives it as "sart", "mob" or "epirb".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Beacon {
    /// A search and rescue transmitter, from a life raft.
    Sart,
    /// Man overboard.
    Mob,
    /// A distress beacon with AIS.
    Epirb,
}

/// A ship's alarm, set by the core's alarms; the state gives it as "close" or "silenced".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShipAlarm {
    /// Passing too close, or a beacon heard.
    Close,
    /// The same, acknowledged.
    Silenced,
}

/// Our own boat as the shells draw it: degrees and knots, not Signal K's SI units (those
/// come to the shells with AIS, ADR-0008).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    #[serde(serialize_with = "position_as_point")]
    pub position: Option<Value<LatLon>>,
    pub cog_true_deg: Option<Value<f64>>,
    pub sog_knots: Option<Value<f64>>,
    pub heading_true_deg: Option<Value<f64>>,
    pub variation_deg: Option<Value<f64>>,
    pub fix: Option<Value<Fix>>,
    pub orientation: Option<Orientation>,
    /// Whether the boat is moving, as opposed to a still GPS's jitter (FR-GPS-011, FR-GPS-016).
    pub moving: bool,
    /// The GPS fix is too weak to trust speed and course (few satellites or high HDOP): the
    /// position is still shown, as the best there is, and the shell says "weak GPS signal".
    pub weak_fix: bool,
    /// Where the boat will be after the look-ahead time at this COG/SOG (FR-NAV-002): the
    /// mark on the course line.
    pub cog_vector_end: Option<Point>,
    /// The far end of the course-over-ground line, off any screen (a rhumb line).
    pub cog_line_end: Option<Point>,
}

impl Snapshot {
    /// Where the boat is, [lat, lon], if that's still fresh.
    pub fn fresh_position(&self) -> Option<[f64; 2]> {
        self.position
            .as_ref()
            .filter(|p| !p.stale)
            .map(|p| [p.value.lat, p.value.lon])
    }

    /// Speed over ground (knots), if fresh.
    pub fn fresh_sog(&self) -> Option<f64> {
        self.sog_knots
            .as_ref()
            .filter(|v| !v.stale)
            .map(|v| v.value)
    }

    /// Course over ground (degrees true), if fresh.
    pub fn fresh_cog(&self) -> Option<f64> {
        self.cog_true_deg
            .as_ref()
            .filter(|v| !v.stale)
            .map(|v| v.value)
    }
}

/// One of our own boat's values, for a dashboard tile: SI units, as Signal K sends them; the
/// shell shows it in the user's units for its `kind`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BoatValue {
    /// The Signal K path: what a tile is set to show.
    pub path: String,
    /// In plain words: "Depth", "House battery voltage".
    pub name: String,
    /// What sailors call it for short, where there's a common one: "SOG", "AWA", "HOUSE V".
    pub short: Option<String>,
    /// What it is, in a sentence, where the name alone may not say: shown under a choice of
    /// values.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<&'static str>,
    pub kind: describe::Kind,
    /// A number, or words.
    pub value: serde_json::Value,
    /// Not updated for a while (the instrument off, the connection lost).
    pub stale: bool,
    /// The lowest and highest since the app started or they were reset (chartcore's ranges;
    /// none for directions and words).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
    /// The value averaged over the last so many seconds, for the seconds a tile asks for
    /// (chartcore's averages); in the units of `value`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub averages: BTreeMap<u32, f64>,
    /// Who gave it. It can change at any time: an instrument starts, or stops.
    pub origin: Origin,
    /// The same in words: "Calculated by OpenWater".
    pub origin_text: &'static str,
    /// Worked out here: from what, to follow the words: "from apparent wind and GPS speed".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_how: Option<&'static str>,
    /// Signal K's name for the source, as sent ("derived-data", "WI"), for those who set up
    /// their own; none for one worked out here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_name: Option<String>,
    /// The angle or the speed of the true wind as a wind tile shows it: over the water, else
    /// over the ground (wind.rs).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub true_wind: bool,
}

impl BoatValue {
    /// A value worked out on the plotter rather than sent (e.g. the route's, chartcore): named
    /// as one sent at `path` would be. `None`: none now (a tile shows "--"). `how`: from what,
    /// see `origin_how`.
    pub fn worked_out(path: &str, value: Option<f64>, how: Option<&'static str>) -> BoatValue {
        let (name, kind) = describe::describe(path, false);
        BoatValue {
            path: path.to_string(),
            name,
            short: describe::short(path),
            about: describe::about(path),
            kind,
            value: value
                .filter(|x| x.is_finite())
                .map_or(serde_json::Value::Null, Into::into),
            stale: false,
            low: None,
            high: None,
            averages: BTreeMap::new(),
            origin: Origin::Openwater,
            origin_text: Origin::Openwater.text(),
            origin_how: how,
            origin_name: None,
            true_wind: false,
        }
    }
}

/// The dashboard's order: the most useful first, then by name.
pub fn sort_values(values: &mut [BoatValue]) {
    values.sort_by(|a, b| {
        (describe::usefulness(&a.path), &a.name).cmp(&(describe::usefulness(&b.path), &b.name))
    });
}

/// Another ship as the shells draw it (FR-DAT-010): degrees, knots and metres. `None` is
/// "not sent".
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ShipView {
    pub mmsi: u32,
    pub name: Option<String>,
    pub call_sign: Option<String>,
    /// "A" or "B".
    pub class: Option<String>,
    /// AIS ship and cargo type, e.g. 36 sailing, 37 pleasure craft, 70-79 cargo.
    pub ship_type: Option<u8>,
    pub position: Point,
    pub cog_deg: Option<f64>,
    pub sog_knots: Option<f64>,
    pub heading_deg: Option<f64>,
    /// Signal K's `navigation.state`: "motoring", "moored", "sailing", ...
    pub state: Option<String>,
    /// Moored, anchored or not moving: drawn small, with no course line (ADR-0008 §6).
    pub still: bool,
    pub length_m: Option<f64>,
    pub beam_m: Option<f64>,
    /// Where its position is on the hull: from the bow, and from the centerline (to
    /// starboard), for drawing its outline when zoomed in.
    pub from_bow_m: Option<f64>,
    pub from_centre_m: Option<f64>,
    pub draft_m: Option<f64>,
    pub destination: Option<String>,
    /// Seconds since its position.
    pub age_s: u64,
    /// It has missed about two reports: drawn as lost.
    pub lost: bool,
    /// Where it will be in 6 minutes at its course and speed: the end of its course line.
    /// None when still or lost.
    pub vector_end: Option<Point>,
    /// The connection its position came from.
    pub source: u8,
    /// What it is and what it's doing, in plain words: "Cargo ship", "Sailboat"; "Moored",
    /// "Under way", "Fishing". None when it hasn't said.
    pub kind: Option<&'static str>,
    pub doing: Option<&'static str>,
    /// From our own boat (when its position is known): how far, which way (degrees true), and
    /// how close it will pass and in how long if both hold course and speed (CPA, TCPA). The
    /// last two are None while it isn't getting closer.
    pub distance_m: Option<f64>,
    pub bearing_deg: Option<f64>,
    pub cpa_m: Option<f64>,
    pub tcpa_s: Option<f64>,
    /// Not a ship but a rescue beacon.
    pub beacon: Option<Beacon>,
    pub alarm: Option<ShipAlarm>,
    /// Set by the core's alarms for a ship not alarming yet that will: in how many seconds the
    /// alarm sounds, if both hold course and speed. None otherwise.
    pub alarm_in_s: Option<f64>,
    /// With the timeline ahead of now (FR-UI-013): where it will be then, holding course and
    /// speed, drawn faded beside our boat's ghost. None when still, lost or not asked.
    pub ghost: Option<Point>,
    /// Not a ship but an aid to navigation (AIS type 21): its type (ITU-R M.1371 table 72),
    /// whether it's virtual (nothing physical there, Chart No. 1 S 18) and whether it says it's
    /// off its position.
    pub aton: Option<u8>,
    pub virtual_aid: bool,
    pub off_position: bool,
    /// The last safety message it broadcast (AIS type 14), e.g. "MOB ACTIVE", "SART TEST", and
    /// how many seconds ago.
    pub safety_text: Option<String>,
    pub safety_age_s: Option<u64>,
    /// A rescue beacon saying it's being tested ("MOB TEST", "SART TEST"): shown, but not a
    /// distress, so it doesn't sound the alarm.
    pub beacon_test: bool,
}

/// A rescue beacon's safety message says it's only being tested (IEC 61097-14: "SART TEST",
/// "MOB TEST", "EPIRB TEST"; active ones say "... ACTIVE").
fn testing(text: &str) -> bool {
    let t = text.to_ascii_uppercase();
    t.contains("TEST") && !t.contains("ACTIVE")
}

/// How long a beacon's safety message counts (they repeat it every few minutes).
const SAFETY_TEXT_COUNTS_S: u64 = 600;

/// Whether a rescue beacon is being tested rather than in distress. A "TEST" message mustn't
/// count for ever: a beacon tested in the morning and activated later, its first "ACTIVE"
/// message missed, would never alarm. A test only with a sign of one, its AIS status
/// ("default", 15) or a recent TEST message, and no sign of distress, its status ("ais-sart",
/// 14) or a recent ACTIVE one. Anything in doubt alarms.
fn being_tested(state: Option<&str>, safety: Option<(&str, u64)>) -> bool {
    let recent = safety
        .filter(|(_, age)| *age <= SAFETY_TEXT_COUNTS_S)
        .map(|(t, _)| t);
    let active = state == Some("ais-sart")
        || recent.is_some_and(|t| t.to_ascii_uppercase().contains("ACTIVE"));
    let test = state == Some("default") || recent.is_some_and(testing);
    test && !active
}

/// An aid to navigation's type in a few words (ITU-R M.1371 table 72), as the chart calls them.
fn aton_kind(t: u8) -> &'static str {
    match t {
        1 => "Reference point",
        2 => "Radar beacon (racon)",
        3 => "Offshore structure",
        5 | 6 => "Light",
        7 => "Leading light (front)",
        8 => "Leading light (rear)",
        9 | 20 => "North cardinal mark",
        10 | 21 => "East cardinal mark",
        11 | 22 => "South cardinal mark",
        12 | 23 => "West cardinal mark",
        13 | 24 => "Port hand mark",
        14 | 25 => "Starboard hand mark",
        15 | 26 => "Preferred channel, port",
        16 | 27 => "Preferred channel, starboard",
        17 | 28 => "Isolated danger mark",
        18 | 29 => "Safe water mark",
        19 | 30 => "Special mark",
        31 => "Light vessel or rig",
        _ => "Aid to navigation",
    }
}

/// What a rescue beacon's MMSI says it is (ITU-R M.585: 970xxyyyy AIS-SART, 972xxyyyy MOB,
/// 974xxyyyy EPIRB-AIS).
fn beacon(mmsi: u32) -> Option<Beacon> {
    match mmsi / 1_000_000 {
        970 => Some(Beacon::Sart),
        972 => Some(Beacon::Mob),
        974 => Some(Beacon::Epirb),
        _ => None,
    }
}

impl ShipView {
    /// Where it will be `seconds` from now holding course and speed, reckoned from its last
    /// report; None when still or lost (no course worth following).
    pub fn ahead(&self, seconds: f64) -> Option<Point> {
        match (self.cog_deg, self.sog_knots) {
            (Some(c), Some(s)) if !self.still && !self.lost => {
                let hours = (self.age_s as f64 + seconds) / 3600.0;
                Some(Point::from(destination(
                    LatLon::from(self.position),
                    c,
                    s * hours,
                )))
            }
            _ => None,
        }
    }

    /// Where it is now, reckoned on from its last report at its course and speed (a ship can
    /// report every 3 minutes), and its motion (m/s east, north): none for a lost ship, its
    /// course is a guess.
    fn now_and_motion(&self) -> (LatLon, Option<(f64, f64)>) {
        let its = if self.still {
            Some((0.0, 0.0))
        } else {
            match (self.cog_deg, self.sog_knots) {
                (Some(c), Some(s)) if !self.lost => Some(velocity(c, s * MS_PER_KNOT)),
                _ => None,
            }
        };
        let mut now_at = LatLon::from(self.position);
        if let Some((e, n)) = its {
            let age = self.age_s as f64;
            let m = e.hypot(n) * age;
            if m > 0.0 {
                now_at = destination(now_at, e.atan2(n).to_degrees(), m / 1852.0);
            }
        }
        (now_at, its)
    }

    /// How it stands from our boat at `here`, moving at `motion` (m/s east, north).
    fn set_approach(&mut self, here: LatLon, motion: (f64, f64)) {
        let (now_at, its) = self.now_and_motion();
        let a = approach(here, motion, now_at, its);
        self.distance_m = Some(a.distance_m);
        self.bearing_deg = Some(a.bearing_deg);
        self.cpa_m = a.cpa_m;
        self.tcpa_s = a.tcpa_s;
    }

    /// Its closest pass worked out along our boat's `way` ahead (the route being followed),
    /// instead of our boat holding its course: what the alarms, the card and the timeline then
    /// show. Its distance and bearing stay as they are now.
    pub fn set_approach_along(&mut self, way: &[Stretch]) {
        let (now_at, its) = self.now_and_motion();
        let closest = its.and_then(|v| closest_along(way, now_at, v));
        self.cpa_m = closest.map(|(cpa, _)| cpa);
        self.tcpa_s = closest.map(|(_, tcpa)| tcpa);
    }
}

/// AIS ship and cargo type (ITU-R M.1371 table 53) in a word or two.
fn ship_kind(t: u8) -> Option<&'static str> {
    Some(match t {
        20..=29 => "Wing-in-ground craft",
        30 => "Fishing boat",
        31 | 32 => "Towing",
        33 => "Dredger",
        34 => "Diving boat",
        35 => "Military ship",
        36 => "Sailboat",
        37 => "Pleasure boat",
        40..=49 => "High-speed craft",
        50 => "Pilot boat",
        51 => "Search and rescue",
        52 => "Tug",
        53 => "Port tender",
        54 => "Anti-pollution vessel",
        55 => "Law enforcement",
        58 => "Medical transport",
        60..=69 => "Passenger ship",
        70..=79 => "Cargo ship",
        80..=89 => "Tanker",
        _ => return None,
    })
}

/// Signal K's `navigation.state` (AIS navigational status) in plain words.
fn doing(state: &str) -> Option<&'static str> {
    Some(match state {
        "motoring" => "Under way",
        "anchored" => "At anchor",
        "moored" => "Moored",
        "sailing" => "Sailing",
        "fishing" => "Fishing",
        "not under command" => "Not under command",
        "restricted manouverability" => "Limited in how it can maneuver",
        "constrained by draft" => "Limited by its draft",
        "aground" => "Aground",
        "ais-sart" => "Emergency beacon (AIS-SART)",
        _ => return None,
    })
}

/// `LatLon` lives in nmea0183, which knows nothing of serde; send it as a `Point`.
fn position_as_point<S: serde::Serializer>(
    v: &Option<Value<LatLon>>,
    s: S,
) -> Result<S::Ok, S::Error> {
    let as_point = v.map(|v| Value {
        value: Point::from(v.value),
        age_ms: v.age_ms,
        stale: v.stale,
        source: v.source,
    });
    as_point.serialize(s)
}

#[cfg(test)]
mod tests {
    use nmea0183::{Sentence, parse};

    use super::*;

    fn apply_from(v: &mut Store, sentence: &Sentence, now: Instant, source: Source) {
        if let Some(d) = from0183::delta(sentence, source, "test", 0) {
            v.apply(&d, now);
        }
    }

    fn feed(v: &mut Store, lines: &[&str], now: Instant) {
        for line in lines {
            apply_from(v, &parse(line).unwrap(), now, Source::default());
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// A vessel that has been underway at 22.4 kn for a few seconds (long enough to count as
    /// moving); returns the time of its last reading.
    fn underway(v: &mut Store) -> Instant {
        let t0 = Instant::now();
        for i in 0..4 {
            feed(v, &[RMC], t0 + Duration::from_secs(i));
        }
        t0 + Duration::from_secs(3)
    }

    const RMC: &str = "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A";
    const GGA: &str = "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47";
    const HDT: &str = "$HEHDT,271.5,T*2E";

    fn rmc_at(lat: &str) -> Sentence {
        let body = format!("GPRMC,123519,A,{lat},N,01131.000,E,005.0,084.4,230394,003.1,W");
        parse(&format!("${body}*{:02X}", nmea0183::checksum(&body))).unwrap()
    }

    #[test]
    fn the_better_source_wins_until_it_goes_stale() {
        // FR-DAT-005 / FR-GPS-010: the boat network (rank 0) over a USB GPS (rank 1).
        let network = Source { id: 1, rank: 0 };
        let usb = Source { id: 2, rank: 1 };
        let t0 = Instant::now();
        let mut v = Store::default();
        apply_from(&mut v, &rmc_at("4807.000"), t0, network);
        // The USB GPS can't override a fresh network position...
        apply_from(
            &mut v,
            &rmc_at("4900.000"),
            t0 + Duration::from_secs(1),
            usb,
        );
        let s = v.snapshot(t0 + Duration::from_secs(1));
        let p = s.position.unwrap();
        assert_eq!((p.source, (p.value.lat * 100.0).round()), (1, 4812.0));
        // ...but takes over once the network has been quiet for longer than "stale".
        let later = t0 + STALE_POSITION + Duration::from_secs(1);
        apply_from(&mut v, &rmc_at("4900.000"), later, usb);
        let p = v.snapshot(later).position.unwrap();
        assert_eq!((p.source, p.stale, p.value.lat.round()), (2, false, 49.0));
        // And the network takes back over as soon as it's heard again.
        let again = later + Duration::from_secs(1);
        apply_from(&mut v, &rmc_at("4807.000"), again, network);
        assert_eq!(v.snapshot(again).position.unwrap().source, 1);
    }

    #[test]
    fn sources_of_the_same_rank_dont_take_turns() {
        // Two network sources (rank 0) 4 km apart, each sending every second (a simulator's
        // broadcast and a test feed): the first stays in charge.
        let a = Source { id: 1, rank: 0 };
        let b = Source { id: 5, rank: 0 };
        let t0 = Instant::now();
        let mut v = Store::default();
        for s in 0..10 {
            let t = t0 + Duration::from_millis(500 * s);
            apply_from(&mut v, &rmc_at("4807.000"), t, a);
            apply_from(
                &mut v,
                &rmc_at("4809.000"),
                t + Duration::from_millis(250),
                b,
            );
            let p = v.snapshot(t + Duration::from_millis(250)).position.unwrap();
            assert_eq!(p.source, 1, "at {s}: the boat jumped to the other source");
        }
        // When the one in charge goes quiet, the other takes over.
        let later = t0 + Duration::from_secs(5) + STALE_POSITION + Duration::from_secs(1);
        apply_from(&mut v, &rmc_at("4809.000"), later, b);
        assert_eq!(v.snapshot(later).position.unwrap().source, 5);
    }

    #[test]
    fn position_course_and_fix() {
        let t = Instant::now();
        let mut v = Store::default();
        // Fifteen seconds at 22.4 kn: the smoothed speed has caught up.
        for i in 0..15 {
            feed(&mut v, &[RMC, GGA], t + Duration::from_secs(i));
        }
        let t = t + Duration::from_secs(14);
        let s = v.snapshot(t);
        let p = s.position.unwrap();
        assert!((p.value.lat - 48.1173).abs() < 1e-9 && !p.stale);
        assert!((s.sog_knots.unwrap().value - 22.4).abs() < 0.1);
        assert!(s.moving);
        assert!(close(s.variation_deg.unwrap().value, -3.1));
        let fix = s.fix.unwrap().value;
        assert_eq!(
            (fix.satellites, fix.hdop, fix.quality),
            (Some(8), Some(0.9), "gps")
        );
        // No heading sensor, moving at 22 kn: orient by COG.
        let o = s.orientation.unwrap();
        assert!(close(o.deg, 84.4));
        assert_eq!((o.source, o.uncertain), (OrientationSource::Cog, false));
        assert!(s.cog_vector_end.is_some());
    }

    #[test]
    fn values_go_stale_when_data_stops() {
        let t = Instant::now();
        let mut v = Store::default();
        feed(&mut v, &[RMC, HDT], t);
        let later = v.snapshot(t + Duration::from_secs(6));
        let p = later.position.unwrap();
        assert!(p.stale);
        assert_eq!(p.age_ms, 6000);
        // Stale data draws no COG vector.
        assert!(later.cog_vector_end.is_none());
    }

    #[test]
    fn heading_sensor_wins_over_cog() {
        let mut v = Store::default();
        let t = underway(&mut v);
        feed(&mut v, &[HDT], t);
        let o = v.snapshot(t).orientation.unwrap();
        assert!(close(o.deg, 271.5));
        assert_eq!(o.source, OrientationSource::Heading);
        // Heading stops: back to COG.
        let o = v.snapshot(t + Duration::from_secs(4)).orientation.unwrap();
        assert_eq!(o.source, OrientationSource::Cog);
    }

    #[test]
    fn slow_boat_keeps_last_good_course() {
        let mut v = Store::default();
        let t = underway(&mut v);
        // Now nearly stopped, with a meaningless course of 200°.
        let slow = nmea0183::encode(
            nmea0183::Talker::GP,
            &nmea0183::Message::Vtg(nmea0183::Vtg {
                cog_true_deg: Some(200.0),
                cog_magnetic_deg: None,
                sog_knots: Some(0.3),
                mode: None,
            }),
        );
        // Smoothing and hysteresis keep it "moving" for a few seconds (boats don't stop
        // dead); after that, the meaningless course is ignored and speed reads zero.
        for i in 1..=20 {
            feed(&mut v, &[&slow], t + Duration::from_secs(i));
        }
        let s = v.snapshot(t + Duration::from_secs(20));
        let o = s.orientation.unwrap();
        assert!(close(o.deg, 84.4));
        assert_eq!((o.source, o.uncertain), (OrientationSource::LastCog, true));
        assert!(!s.moving);
        assert_eq!(s.sog_knots.unwrap().value, 0.0);
        assert!(s.cog_true_deg.is_none() && s.cog_line_end.is_none());
    }

    /// Feeds a recording of one GPS, a second per RMC; checks every snapshot with `each`.
    /// Returns the highest speed in the recording, in knots.
    fn play(recording: &str, mut each: impl FnMut(&Snapshot, &str, u64)) -> f64 {
        let t0 = Instant::now();
        let mut v = Store::default();
        let mut second = 0;
        let mut raw_max: f64 = 0.0;
        for line in recording.lines() {
            // One second per RMC, as the GPS sends them.
            if line.contains("RMC") {
                second += 1;
            }
            let now = t0 + Duration::from_secs(second);
            if let Ok(sentence) = parse(line) {
                if let nmea0183::Message::Rmc(rmc) = &sentence.message {
                    raw_max = raw_max.max(rmc.sog_knots.unwrap_or(0.0));
                }
                apply_from(&mut v, &sentence, now, Source::default());
            }
            each(&v.snapshot(now), line, second);
        }
        raw_max
    }

    #[test]
    fn a_still_gps_indoors_is_not_moving() {
        // A u-blox 7, still, indoors, for a minute (positions shifted to open water): speed
        // jitters up to 2.7 kn, one stray course, HDOP 4-7.
        let mut seconds = 0;
        let raw_max = play(
            include_str!("../../../testdata/nmea/ublox7-stationary-indoors.nmea"),
            |s, line, second| {
                assert!(!s.moving, "moving at second {second}: {line}");
                assert!(s.cog_line_end.is_none());
                assert!(s.sog_knots.is_none_or(|v| v.value == 0.0));
                seconds = second;
            },
        );
        assert!(seconds >= 59);
        assert!(raw_max > 2.0, "the recording does have jitter: {raw_max}");
    }

    #[test]
    fn a_gps_creeping_on_a_weak_fix_is_not_moving() {
        // Two minutes of the same GPS with 0-4 satellites: the position creeps up to 108 m,
        // speed up to 9.4 kn with a steady course. Never "moving"; flagged as a weak fix.
        let mut weak_seen = false;
        let raw_max = play(
            include_str!("../../../testdata/nmea/ublox7-creeping-indoors.nmea"),
            |s, line, second| {
                assert!(!s.moving, "moving at second {second}: {line}");
                assert!(s.cog_line_end.is_none());
                weak_seen |= s.weak_fix;
            },
        );
        assert!(
            raw_max > 9.0,
            "the recording does have the creep: {raw_max}"
        );
        assert!(weak_seen);
    }

    /// GGA alone (no speed), at 48°07' N and `lon_min` minutes east of 11° E, good fix.
    fn gga_at(lon_min: f64) -> String {
        let body = format!("GPGGA,123519,4807.000,N,011{lon_min:06.3},E,1,08,0.9,545.4,M,46.9,M,,");
        format!("${body}*{:02X}", nmea0183::checksum(&body))
    }

    #[test]
    fn speed_and_course_from_positions_when_the_boat_sends_none() {
        // 5 kn due east, positions only.
        let per_s = 5.0 * MS_PER_KNOT / (units::METRES_PER_NM * 48.1167f64.to_radians().cos());
        let t = Instant::now();
        let mut v = Store::default();
        let mut moving_at = None;
        for i in 0..20 {
            let now = t + Duration::from_secs(i);
            feed(&mut v, &[&gga_at(i as f64 * per_s)], now);
            if moving_at.is_none() && v.snapshot(now).moving {
                moving_at = Some(i);
            }
        }
        assert!(moving_at.is_some_and(|i| i <= 10), "{moving_at:?}");
        let s = v.snapshot(t + Duration::from_secs(19));
        let sog = s.sog_knots.map(|v| v.value).unwrap_or_default();
        let cog = s.cog_true_deg.map(|v| v.value).unwrap_or_default();
        assert!((sog - 5.0).abs() < 0.3, "{sog}");
        assert!((cog - 90.0).abs() < 1.0, "{cog}");
    }

    #[test]
    fn a_speed_the_boat_sends_wins_over_one_from_positions() {
        let per_s = 5.0 * MS_PER_KNOT / (units::METRES_PER_NM * 48.1167f64.to_radians().cos());
        let body = "GPRMC,123519,A,4807.000,N,01100.000,E,003.0,090.0,230394,003.1,W";
        let rmc = format!("${body}*{:02X}", nmea0183::checksum(body));
        let t = Instant::now();
        let mut v = Store::default();
        for i in 0..20 {
            let now = t + Duration::from_secs(i);
            let other = Source { id: 3, rank: 2 };
            apply_from(
                &mut v,
                &parse(&gga_at(i as f64 * per_s)).unwrap(),
                now,
                other,
            );
            apply_from(&mut v, &parse(&rmc).unwrap(), now, other);
        }
        let s = v.snapshot(t + Duration::from_secs(19));
        let sog = s.sog_knots.map(|v| v.value).unwrap_or_default();
        assert!((sog - 3.0).abs() < 0.05, "{sog}");
    }

    #[test]
    fn a_still_gps_sending_only_positions_is_not_moving() {
        // The indoor recording without its RMC: positions, satellites and HDOP only.
        let t0 = Instant::now();
        let mut v = Store::default();
        let mut second = 0;
        for line in include_str!("../../../testdata/nmea/ublox7-stationary-indoors.nmea").lines() {
            if !line.contains("GGA") {
                continue;
            }
            second += 1;
            let now = t0 + Duration::from_secs(second);
            if let Ok(sentence) = parse(line) {
                apply_from(&mut v, &sentence, now, Source::default());
            }
            assert!(!v.snapshot(now).moving, "moving at second {second}: {line}");
        }
        assert!(second >= 59);
    }

    #[test]
    fn distance_and_bearing_across_the_antimeridian() {
        let (m, b) = distance_bearing(
            LatLon {
                lat: 0.0,
                lon: 179.99,
            },
            LatLon {
                lat: 0.0,
                lon: -179.99,
            },
        );
        assert!((m - 2224.0).abs() < 5.0, "{m}");
        assert!((b - 90.0).abs() < 0.01, "{b}");
    }

    #[test]
    fn signal_levels() {
        assert_eq!(signal_level(false, Some(9), Some(0.8)), "none");
        assert_eq!(signal_level(true, Some(4), Some(1.5)), "weak");
        assert_eq!(signal_level(true, Some(8), Some(5.5)), "weak");
        assert_eq!(signal_level(true, Some(6), Some(1.2)), "fair");
        assert_eq!(signal_level(true, Some(9), Some(2.5)), "fair");
        assert_eq!(signal_level(true, Some(9), Some(0.9)), "good");
        assert_eq!(signal_level(true, None, None), "good");
    }

    #[test]
    fn a_boat_getting_underway_is_moving_within_seconds() {
        // 5 kn with a good fix (HDOP 0.9): moving after a couple of seconds.
        let t = Instant::now();
        let mut v = Store::default();
        let body = "GPRMC,123519,A,4807.038,N,01131.000,E,005.0,084.4,230394,003.1,W";
        let rmc = &format!("${body}*{:02X}", nmea0183::checksum(body));
        let mut moving_at = None;
        for i in 0..10 {
            feed(&mut v, &[rmc, GGA], t + Duration::from_secs(i));
            if moving_at.is_none() && v.snapshot(t + Duration::from_secs(i)).moving {
                moving_at = Some(i);
            }
        }
        // The course has to hold for 1.5 s, so second 2 at the earliest.
        assert!(moving_at.is_some_and(|i| i <= 3), "{moving_at:?}");
    }

    #[test]
    fn magnetic_heading_needs_variation() {
        let t = Instant::now();
        let mut v = Store::default();
        feed(&mut v, &["$HCHDM,238.5,M*25"], t);
        assert!(v.snapshot(t).heading_true_deg.is_none());
        // RMC brings 3.1° W variation: 238.5 - 3.1 = 235.4 true.
        feed(&mut v, &[RMC, "$HCHDM,238.5,M*25"], t);
        assert!(close(v.snapshot(t).heading_true_deg.unwrap().value, 235.4));
        // HDG carries its own variation (12.6° W), which it uses: 98.3 - 12.6 = 85.7 true.
        feed(&mut v, &["$HCHDG,98.3,0.0,E,12.6,W"], t);
        assert!(close(v.snapshot(t).heading_true_deg.unwrap().value, 85.7));
    }

    #[test]
    fn invalid_fix_changes_nothing() {
        let t = Instant::now();
        let mut v = Store::default();
        feed(&mut v, &["$GPRMC,,V,,,,,,,,,,N*53"], t);
        assert_eq!(v.snapshot(t), Store::default().snapshot(t));
    }

    #[test]
    fn other_vessels_dont_touch_our_own() {
        let t = Instant::now();
        let mut v = Store::default();
        let mut d = from0183::delta(&parse(RMC).unwrap(), Source::default(), "test", 0).unwrap();
        d.context = Context::Mmsi(366_123_456);
        v.apply(&d, t);
        assert!(v.snapshot(t).position.is_none());
        assert_eq!(v.ships(t).len(), 1);
    }

    #[test]
    fn boat_values_named_most_useful_first() {
        let mut v = Store::default();
        let t = underway(&mut v);
        let update = |path: &str, value: signalk::Value| Update {
            source: Source::default(),
            label: "test".into(),
            timestamp: None,
            values: vec![signalk::PathValue {
                path: Path::from(path.to_string()),
                value,
            }],
        };
        let d = Delta {
            context: Context::OwnShip,
            updates: vec![
                update(
                    "electrical.batteries.house.voltage",
                    signalk::Value::Number(12.6),
                ),
                update(
                    "environment.depth.belowTransducer",
                    signalk::Value::Number(8.5),
                ),
                update(
                    "steering.autopilot.state",
                    signalk::Value::Text("auto".into()),
                ),
            ],
        };
        v.apply(&d, t);
        let values = v.boat_values(t);
        let paths: Vec<&str> = values.iter().map(|b| b.path.as_str()).collect();
        // Speed and course from the GPS first, then depth, then the rest.
        assert_eq!(
            &paths[..4],
            &[
                "navigation.speedOverGround",
                "navigation.courseOverGroundTrue",
                "environment.depth.belowTransducer",
                "electrical.batteries.house.voltage",
            ]
        );
        let sog = &values[0];
        assert_eq!(sog.kind, describe::Kind::Speed);
        // The chart's speed (smoothed, still catching up with 22.4 kn), so a tile agrees with it.
        let chart = v.snapshot(t).sog_knots.unwrap().value;
        assert!(close(sog.value.as_f64().unwrap(), chart * MS_PER_KNOT));
        let pilot = values
            .iter()
            .find(|b| b.path == "steering.autopilot.state")
            .unwrap();
        assert_eq!(
            (pilot.kind, pilot.value.as_str()),
            (describe::Kind::Text, Some("auto"))
        );
        // A minute on with nothing new: stale.
        assert!(
            v.boat_values(t + Duration::from_secs(60))
                .iter()
                .all(|b| b.stale)
        );
    }

    // ---- Who gave a value (FR-DAT-015) ----

    const AWA: &str = "environment.wind.angleApparent";
    const AWS: &str = "environment.wind.speedApparent";
    const TWS: &str = "environment.wind.speedTrue";
    const STW: &str = "navigation.speedThroughWater";
    const HDG: &str = "navigation.headingTrue";

    fn send(v: &mut Store, source: Source, label: &str, values: &[(&str, f64)], at: Instant) {
        let values = values
            .iter()
            .map(|(path, x)| signalk::PathValue {
                path: Path::from(path.to_string()),
                value: signalk::Value::Number(*x),
            })
            .collect();
        let update = Update {
            source,
            label: label.into(),
            timestamp: None,
            values,
        };
        v.apply(
            &Delta {
                context: Context::OwnShip,
                updates: vec![update],
            },
            at,
        );
    }

    fn value_at(v: &Store, path: &str, at: Instant) -> BoatValue {
        v.boat_values(at)
            .into_iter()
            .find(|b| b.path == path)
            .unwrap()
    }

    #[test]
    fn true_wind_from_the_best_there_is() {
        let start = Instant::now();
        let mut v = Store::default();
        let after = |s: u64| start + Duration::from_secs(s);
        let felt = [(AWA, 0.0), (AWS, 8.0), (STW, 3.0)];
        send(&mut v, FIRST, "c1.WI", &felt, start);
        // Nobody sends it.
        let ours = value_at(&v, TWS, start);
        assert_eq!(ours.origin, Origin::Openwater);
        assert_eq!(ours.origin_text, "Calculated by OpenWater");
        assert!(ours.origin_how.unwrap().contains("speed through the water"));
        assert_eq!(ours.origin_name, None);
        assert!(close(ours.value.as_f64().unwrap(), 5.0) && ours.true_wind);
        assert_eq!(value_at(&v, AWS, start).origin, Origin::Instruments);

        // The Signal K server does.
        send(&mut v, SECOND, "c2.derived-data", &[(TWS, 5.1)], after(1));
        let theirs = value_at(&v, TWS, after(1));
        assert_eq!(theirs.origin, Origin::Signalk);
        assert_eq!(theirs.origin_name.as_deref(), Some("derived-data"));
        assert_eq!(theirs.value, 5.1);

        // An instrument on the same server does too: it wins at once, and goes on winning.
        send(&mut v, SECOND, "c2.nmea.WI", &[(TWS, 5.2)], after(2));
        send(&mut v, SECOND, "c2.derived-data", &[(TWS, 5.1)], after(3));
        let sent = value_at(&v, TWS, after(3));
        assert_eq!(
            (sent.origin, sent.value.as_f64()),
            (Origin::Instruments, Some(5.2))
        );
        assert_eq!(sent.origin_name.as_deref(), Some("nmea.WI"));

        // It stops: its last value until that's stale, then the server's, then ours.
        assert!(!value_at(&v, TWS, after(12)).stale);
        send(&mut v, SECOND, "c2.derived-data", &[(TWS, 5.1)], after(13));
        assert_eq!(value_at(&v, TWS, after(13)).origin, Origin::Signalk);
        send(&mut v, FIRST, "c1.WI", &felt, after(24));
        let ours = value_at(&v, TWS, after(24));
        assert_eq!((ours.origin, ours.stale), (Origin::Openwater, false));
        // Everything has stopped: the last one, not updating.
        let last = value_at(&v, TWS, after(60));
        assert_eq!((last.origin, last.stale), (Origin::Openwater, true));
        assert!(close(last.value.as_f64().unwrap(), 5.0));
    }

    #[test]
    fn an_instrument_wins_over_a_higher_connections_worked_out_value() {
        let t = Instant::now();
        let mut v = Store::default();
        send(&mut v, FIRST, "c1.derived-data", &[(TWS, 5.1)], t);
        send(&mut v, SECOND, "c2.WI", &[(TWS, 5.2)], t);
        send(&mut v, FIRST, "c1.derived-data", &[(TWS, 5.1)], t);
        assert_eq!(value_at(&v, TWS, t).value, 5.2);
        // Two instruments: the higher connection's, as ever.
        send(&mut v, FIRST, "c1.II", &[(TWS, 5.3)], t);
        send(&mut v, SECOND, "c2.WI", &[(TWS, 5.2)], t);
        assert_eq!(value_at(&v, TWS, t).value, 5.3);
    }

    #[test]
    fn a_true_heading_made_here_gives_way_on_its_own_connection_only() {
        let t = Instant::now();
        let mut v = Store::default();
        let compass = [
            ("navigation.headingMagnetic", 1.0),
            ("navigation.magneticVariation", 0.25),
        ];
        send(&mut v, FIRST, "c1.HC", &compass, t);
        let ours = value_at(&v, HDG, t);
        assert_eq!(
            (ours.origin, ours.value.as_f64()),
            (Origin::Openwater, Some(1.25))
        );
        // Lower down, another compass's true heading doesn't take its place.
        send(&mut v, SECOND, "c2.HE", &[(HDG, 2.0)], t);
        assert_eq!(value_at(&v, HDG, t).value, 1.25);
        // On the same connection it does, and stays.
        send(&mut v, FIRST, "c1.HE", &[(HDG, 1.3)], t);
        send(&mut v, FIRST, "c1.HC", &compass, t);
        assert_eq!(value_at(&v, HDG, t).value, 1.3);
    }

    #[test]
    fn a_stopped_gps_doesnt_move_the_last_wind_over_the_ground() {
        const GROUND: &str = "environment.wind.speedOverGround";
        let mut v = Store::default();
        let t = underway(&mut v);
        send(&mut v, FIRST, "c1.WI", &[(AWA, 0.0), (AWS, 20.0)], t);
        let moving = value_at(&v, GROUND, t);
        assert!(!moving.stale && moving.value.as_f64().unwrap() < 19.0);
        let stopped = value_at(&v, GROUND, t + Duration::from_secs(30));
        assert!(stopped.stale);
        assert_eq!(stopped.value, moving.value);
    }

    #[test]
    fn a_stopped_log_holds_the_last_wind_over_the_water() {
        let start = Instant::now();
        let after = |s: u64| start + Duration::from_secs(s);
        let mut v = Store::default();
        send(&mut v, FIRST, "c1.VW", &[(STW, 3.0)], start);
        send(&mut v, FIRST, "c1.WI", &[(AWA, 0.0), (AWS, 8.0)], after(1));
        // The log stops, and the wind goes on changing.
        send(
            &mut v,
            FIRST,
            "c1.WI",
            &[(AWA, 0.0), (AWS, 12.0)],
            after(60),
        );
        let held = value_at(&v, TWS, after(60));
        assert!(held.stale && close(held.value.as_f64().unwrap(), 5.0));

        // A log that had stopped before the wind began: there never was one.
        let mut v = Store::default();
        send(&mut v, FIRST, "c1.VW", &[(STW, 3.0)], start);
        send(&mut v, FIRST, "c1.WI", &[(AWA, 0.0), (AWS, 8.0)], after(60));
        assert!(v.boat_values(after(60)).iter().all(|b| b.path != TWS));
    }

    #[test]
    fn a_wind_sent_after_ours_isnt_replaced_by_an_old_one_of_ours() {
        let start = Instant::now();
        let after = |s: u64| start + Duration::from_secs(s);
        let mut v = Store::default();
        // Ours for a moment, until the instrument's true wind comes, and goes on for an hour.
        send(&mut v, FIRST, "c1.VW", &[(STW, 3.0)], start);
        send(&mut v, FIRST, "c1.WI", &[(AWA, 0.0), (AWS, 8.0)], start);
        assert!(close(value_at(&v, TWS, start).value.as_f64().unwrap(), 5.0));
        send(&mut v, FIRST, "c1.WI", &[(TWS, 9.0)], after(3600));
        // Everything stops, the true wind first.
        let felt = [(AWA, 0.0), (AWS, 12.0), (STW, 3.0)];
        send(&mut v, FIRST, "c1.II", &felt, after(3601));
        let last = value_at(&v, TWS, after(3700));
        assert_eq!((last.value.as_f64(), last.stale), (Some(9.0), true));
        assert_eq!(last.origin, Origin::Instruments);
    }

    #[test]
    fn long_source_names_are_cut() {
        let t = Instant::now();
        let mut v = Store::default();
        send(
            &mut v,
            FIRST,
            &format!("c1.{}", "é".repeat(500)),
            &[(AWS, 1.0)],
            t,
        );
        let name = value_at(&v, AWS, t).origin_name.unwrap();
        assert!(name.chars().count() < MAX_LABEL);
    }

    // ---- Other ships (AIS) ----

    /// A ship at a speed and status, from a source of a rank.
    fn ship(mmsi: u32, knots: f64, status: u8, source: Source) -> Delta {
        let m = ais::Message {
            repeat: 0,
            mmsi,
            body: ais::Body::ClassA {
                kind: ais::ClassAKind::Scheduled,
                report: ais::Position {
                    position: Some(LatLon {
                        lat: 47.66,
                        lon: -122.39,
                    }),
                    sog_knots: Some(knots),
                    cog_deg: Some(90.0),
                    status: Some(status),
                    ..ais::Position::default()
                },
            },
        };
        from_ais::delta(&m, false, source, "test", 0).unwrap()
    }

    const FIRST: Source = Source { id: 1, rank: 0 };

    #[test]
    fn ships_past_the_most_kept_drop_the_longest_silent() {
        let t = Instant::now();
        let mut v = Store::default();
        for (n, mmsi) in (1..=u32::try_from(MAX_SHIPS + 1).unwrap()).enumerate() {
            let at = t + Duration::from_millis(u64::try_from(n).unwrap());
            v.apply(&ship(mmsi, 5.0, 0, FIRST), at);
        }
        assert_eq!(v.ships.len(), MAX_SHIPS);
        assert!(!v.ships.contains_key(&1));
        // Long after, the ships gone quiet are dropped when the next one is heard.
        let later = t + FORGET_AFTER + Duration::from_secs(5);
        v.apply(&ship(9_999_999, 5.0, 0, FIRST), later);
        assert_eq!(v.ships(later).len(), 1);
        assert_eq!(v.ships.len(), 1);
    }
    const SECOND: Source = Source { id: 2, rank: 1 };

    #[test]
    fn a_ship_is_kept_with_its_name() {
        let t = Instant::now();
        let mut v = Store::default();
        v.apply(&ship(366_000_001, 12.0, 0, FIRST), t);
        let details = ais::Message {
            repeat: 0,
            mmsi: 366_000_001,
            body: ais::Body::StaticVoyage(ais::Details {
                name: Some("SEA SPRITE".into()),
                ..ais::Details::default()
            }),
        };
        v.apply(
            &from_ais::delta(&details, false, FIRST, "test", 0).unwrap(),
            t,
        );
        let ships = v.ships(t);
        assert_eq!(ships.len(), 1);
        let s = &ships[0];
        assert_eq!(s.name.as_deref(), Some("SEA SPRITE"));
        assert!((s.sog_knots.unwrap() - 12.0).abs() < 1e-9);
        assert!((s.cog_deg.unwrap() - 90.0).abs() < 1e-9);
        assert_eq!(s.state.as_deref(), Some("motoring"));
        assert!(!s.still && !s.lost);
        // 12 knots for 6 minutes: 1.2 nm east (90°).
        let end = s.vector_end.unwrap();
        let nm = (end.lon - s.position.lon) * 60.0 * s.position.lat.to_radians().cos();
        assert!((nm - 1.2).abs() < 0.01, "{nm}");
        // Its ghost half an hour on: 6 nm east.
        let ghost = s.ahead(1800.0).unwrap();
        let nm = (ghost.lon - s.position.lon) * 60.0 * s.position.lat.to_radians().cos();
        assert!((nm - 6.0).abs() < 0.02, "{nm}");
    }

    #[test]
    fn rescue_beacons_are_told_by_their_number() {
        let t = Instant::now();
        let mut v = Store::default();
        v.apply(&ship(972_011_234, 0.0, 14, FIRST), t);
        v.apply(&ship(970_123_456, 0.0, 14, FIRST), t);
        v.apply(&ship(366_000_001, 5.0, 0, FIRST), t);
        let ships = v.ships(t);
        let what: Vec<(Option<Beacon>, Option<&str>)> =
            ships.iter().map(|s| (s.beacon, s.kind)).collect();
        assert_eq!(
            what,
            [
                (None, None),
                (Some(Beacon::Sart), Some("Rescue beacon (AIS-SART)")),
                (Some(Beacon::Mob), Some("Crew overboard beacon")),
            ]
        );
    }

    #[test]
    fn a_beacon_being_tested_says_so_until_it_goes_active() {
        let t = Instant::now();
        let mut v = Store::default();
        v.apply(&ship(972_011_234, 0.0, 14, FIRST), t);
        let says = |v: &mut Store, text: &str, at: Instant| {
            let m = ais::Message {
                repeat: 0,
                mmsi: 972_011_234,
                body: ais::Body::SafetyText(text.to_string()),
            };
            v.apply(&from_ais::delta(&m, false, FIRST, "test", 0).unwrap(), at);
        };
        // Active (status 14): a distress, also once it says TEST (its status says otherwise).
        assert!(!v.ships(t)[0].beacon_test);
        says(&mut v, "MOB TEST", t);
        assert!(!v.ships(t)[0].beacon_test);
        // In test mode (status 15) and saying so: being tested.
        v.apply(&ship(972_011_234, 0.0, 15, FIRST), t);
        says(&mut v, "MOB TEST", t);
        let s = &v.ships(t + Duration::from_secs(30))[0];
        assert_eq!(s.safety_text.as_deref(), Some("MOB TEST"));
        assert_eq!((s.safety_age_s, s.beacon_test), (Some(30), true));
        assert_eq!(s.doing, Some("Being tested, not a distress"));
        says(&mut v, "MOB ACTIVE", t);
        assert!(!v.ships(t)[0].beacon_test);
        // A ship's safety message is shown, but a ship is never "being tested".
        v.apply(&ship(366_000_001, 5.0, 0, FIRST), t);
        let m = ais::Message {
            repeat: 0,
            mmsi: 366_000_001,
            body: ais::Body::SafetyText("TEST OF NEW RADIO".to_string()),
        };
        v.apply(&from_ais::delta(&m, false, FIRST, "test", 0).unwrap(), t);
        let s = v
            .ships(t)
            .into_iter()
            .find(|s| s.mmsi == 366_000_001)
            .unwrap();
        assert_eq!(s.safety_text.as_deref(), Some("TEST OF NEW RADIO"));
        assert!(!s.beacon_test);
    }

    #[test]
    fn an_aid_to_navigation_is_kept_with_its_kind() {
        let t = Instant::now();
        let mut v = Store::default();
        let m = ais::Message {
            repeat: 0,
            mmsi: 993_669_001,
            body: ais::Body::Aton {
                report: ais::Position {
                    position: Some(LatLon {
                        lat: 47.66,
                        lon: -122.42,
                    }),
                    ..ais::Position::default()
                },
                details: ais::Details {
                    name: Some("NEW WRECK".into()),
                    ..ais::Details::default()
                },
                aton: ais::Aton {
                    kind: 28,
                    virtual_aid: true,
                    off_position: false,
                },
            },
        };
        v.apply(&from_ais::delta(&m, false, FIRST, "test", 0).unwrap(), t);
        let s = &v.ships(t)[0];
        assert_eq!(s.aton, Some(28));
        assert!(s.virtual_aid && !s.off_position && s.still);
        assert_eq!(s.kind, Some("Isolated danger mark"));
        assert_eq!(
            s.doing,
            Some("Virtual: shown by radio only, nothing is there")
        );
        assert_eq!(s.name.as_deref(), Some("NEW WRECK"));

        // As chartsim sends one.
        let nmea0183::Message::Vdm(vdm) =
            parse("!AIVDM,1,1,,B,E5MwBdN72ch;a2QUP0000000000KWhM0=a7d0000003010,4*35")
                .unwrap()
                .message
        else {
            panic!("not VDM")
        };
        let m = ais::Assembler::default().add(&vdm, false).unwrap().unwrap();
        let d = from_ais::delta(&m, false, FIRST, "test", 0).unwrap();
        v.apply(&d, t);
        assert_eq!(v.ships(t).len(), 2, "{:?}", v.ships(t));
    }

    #[test]
    fn a_ship_says_how_close_it_will_pass() {
        let t = Instant::now();
        let mut v = Store::default();
        // Ship 1 sits 0.5 nm east of us, coming west at 6 knots: here in 5 minutes.
        let m = ais::Message {
            repeat: 0,
            mmsi: 1,
            body: ais::Body::ClassA {
                kind: ais::ClassAKind::Scheduled,
                report: ais::Position {
                    position: Some(LatLon {
                        lat: 47.66,
                        lon: -122.39 + 0.5 / 60.0 / 47.66f64.to_radians().cos(),
                    }),
                    sog_knots: Some(6.0),
                    cog_deg: Some(270.0),
                    status: Some(0),
                    ..ais::Position::default()
                },
            },
        };
        v.apply(&from_ais::delta(&m, false, FIRST, "test", 0).unwrap(), t);
        // Its type comes in its static data.
        let cargo = ais::Message {
            repeat: 0,
            mmsi: 1,
            body: ais::Body::StaticVoyage(ais::Details {
                ship_type: Some(70),
                ..ais::Details::default()
            }),
        };
        v.apply(
            &from_ais::delta(&cargo, false, FIRST, "test", 0).unwrap(),
            t,
        );
        // Without our own position: no distance.
        assert_eq!(v.ships(t)[0].distance_m, None);
        feed(
            &mut v,
            &["$GPGGA,120000,4739.600,N,12223.400,W,1,09,0.9,5.0,M,,M,,"],
            t,
        );
        let s = &v.ships(t)[0];
        assert_eq!(s.kind, Some("Cargo ship"));
        assert_eq!(s.doing, Some("Under way"));
        assert!((s.distance_m.unwrap() - 926.0).abs() < 5.0, "{s:?}");
        assert!((s.bearing_deg.unwrap() - 90.0).abs() < 0.5, "{s:?}");
        assert!(s.cpa_m.unwrap() < 5.0, "{s:?}");
        assert!((s.tcpa_s.unwrap() - 300.0).abs() < 3.0, "{s:?}");
        // A minute later, with no new report, it's reckoned a minute closer.
        let later = t + Duration::from_secs(60);
        feed(
            &mut v,
            &["$GPGGA,120100,4739.600,N,12223.400,W,1,09,0.9,5.0,M,,M,,"],
            later,
        );
        let s = &v.ships(later)[0];
        assert!((s.tcpa_s.unwrap() - 240.0).abs() < 3.0, "{s:?}");
    }

    #[test]
    fn moored_or_not_moving_is_still() {
        let t = Instant::now();
        let mut v = Store::default();
        v.apply(&ship(1, 3.0, 5, FIRST), t); // moored, though it says 3 knots
        v.apply(&ship(2, 0.0, 0, FIRST), t); // "under way" at the dock
        v.apply(&ship(3, 6.0, 0, FIRST), t);
        let still: Vec<bool> = v.ships(t).iter().map(|s| s.still).collect();
        assert_eq!(still, [true, true, false]);
    }

    #[test]
    fn a_quiet_ship_is_lost_then_forgotten() {
        let t = Instant::now();
        let mut v = Store::default();
        v.apply(&ship(1, 12.0, 0, FIRST), t);
        v.apply(&ship(2, 0.0, 5, FIRST), t);
        let lost = |v: &Store, after: u64| -> Vec<bool> {
            v.ships(t + Duration::from_secs(after))
                .iter()
                .map(|s| s.lost)
                .collect()
        };
        assert_eq!(lost(&v, 60), [false, false]);
        // The fast one has missed its reports; the moored one reports every 3 minutes.
        assert_eq!(lost(&v, 100), [true, false]);
        assert_eq!(lost(&v, 500), [true, true]);
        assert!(
            v.ships(t + FORGET_AFTER + Duration::from_secs(1))
                .is_empty()
        );
    }

    #[test]
    fn only_the_highest_source_sending_ais_is_used() {
        let t = Instant::now();
        let mut v = Store::default();
        v.apply(&ship(1, 5.0, 0, FIRST), t);
        // A lower connection's AIS is ignored while the first sends some (no merging).
        v.apply(&ship(2, 5.0, 0, SECOND), t + Duration::from_secs(10));
        assert_eq!(v.ships(t).len(), 1);
        // Once the first has been quiet for 6 minutes, the second takes over.
        // Only its ships are shown: the first's don't linger, mixed in.
        let later = t + AIS_SOURCE_FOR + Duration::from_secs(1);
        v.apply(&ship(2, 5.0, 0, SECOND), later);
        let mmsis = |v: &Store| -> Vec<u32> { v.ships(later).iter().map(|s| s.mmsi).collect() };
        assert_eq!(mmsis(&v), [2]);
        // And the first takes back over as soon as it's heard again.
        v.apply(&ship(3, 5.0, 0, FIRST), later);
        v.apply(&ship(4, 5.0, 0, SECOND), later);
        // Its ships again, the earlier one included; none of the second's.
        assert_eq!(mmsis(&v), [1, 3]);
    }

    #[test]
    fn a_signal_k_delta_moves_the_boat() {
        // As a Signal K server would send it (ADR-0008): no conversion needed.
        let t = Instant::now();
        let mut v = Store::default();
        let delta: Delta = serde_json::from_str(
            r#"{"context":"vessels.self","updates":[{"$source":"n2k.115",
                "values":[{"path":"navigation.position",
                           "value":{"latitude":47.68,"longitude":-122.41}},
                          {"path":"navigation.headingTrue","value":1.5707963267948966}]}]}"#,
        )
        .unwrap();
        v.apply(&delta, t);
        let s = v.snapshot(t);
        assert!(close(s.position.unwrap().value.lat, 47.68));
        assert!(close(s.heading_true_deg.unwrap().value, 90.0));
    }

    #[test]
    fn snapshot_json_shape() {
        let mut v = Store::default();
        let t = underway(&mut v);
        let json: serde_json::Value = serde_json::to_value(v.snapshot(t)).unwrap();
        let lat = json["position"]["value"]["lat"].as_f64().unwrap();
        assert!((lat - 48.1173).abs() < 1e-9);
        assert_eq!(json["position"]["stale"], false);
        assert_eq!(json["orientation"]["source"], "cog");
        assert!(json["heading_true_deg"].is_null());
    }

    #[test]
    fn a_beacon_is_a_test_only_while_it_says_so() {
        // A TEST message an hour old, nothing since: a distress.
        assert!(!being_tested(None, Some(("MOB TEST", 3600))));
        assert!(being_tested(None, Some(("MOB TEST", 60))));
        // Its status says test mode, or distress; distress wins over a recent TEST message.
        assert!(being_tested(Some("default"), None));
        assert!(!being_tested(Some("ais-sart"), Some(("SART TEST", 30))));
        assert!(!being_tested(Some("default"), Some(("MOB ACTIVE", 30))));
        // Nothing to go on: a distress.
        assert!(!being_tested(None, None));
    }

    #[test]
    fn our_own_values_under_unknown_names_are_capped() {
        let mut v = Vessel::default();
        let t = Instant::now();
        let src = Source { id: 1, rank: 0 };
        for i in 0..MAX_OWN_OTHER_PATHS + 50 {
            v.take(
                Path::Other(format!("sensors.xdr.x{i}.value")),
                signalk::Value::Number(1.0),
                t,
                src,
                "c1.WI",
            );
        }
        assert_eq!(v.paths.len(), MAX_OWN_OTHER_PATHS);
        // A known path is always kept.
        assert!(v.take(
            Path::SpeedOverGround,
            signalk::Value::Number(2.0),
            t,
            src,
            "c1.WI"
        ));
        // Long after, the ones that stopped coming make room.
        let later = t + FORGET_AFTER + Duration::from_secs(1);
        assert!(v.take(
            Path::Other("sensors.xdr.new.value".into()),
            signalk::Value::Number(1.0),
            later,
            src,
            "c1.WI"
        ));
        assert_eq!(
            v.paths
                .keys()
                .filter(|p| matches!(p, Path::Other(_)))
                .count(),
            1
        );
    }
}
