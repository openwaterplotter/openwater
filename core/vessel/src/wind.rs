//! The true wind worked out from the apparent wind (FR-DAT-015), for a boat whose instruments
//! don't send it. There are two, under Signal K's names for them:
//!
//! - **Over the water**, what a boat sails by: the apparent wind less the headwind the boat makes
//!   by moving through the water. Needs the speed through the water, and no heading.
//! - **Over the ground**, what a forecast gives: the apparent wind less the headwind the boat
//!   makes by moving over the ground. Needs the GPS's speed and course, and the heading to turn
//!   the course into the boat's own directions.
//!
//! A sent value is always used while it's fresh. Leeway, heel and the mast's own motion aren't
//! allowed for: they need sensors few boats have, and heel changes the result by under 2° until
//! the boat is well over 20°.
//!
//! Angles are radians and speeds metres per second. A wind's angle says where it comes *from*,
//! off the bow, positive to starboard.

use std::f64::consts::{PI, TAU};
use std::time::Instant;

use crate::BoatValue;
use crate::describe::Kind;
use units::MS_PER_KNOT;

/// A log that reads under this while the GPS says the boat is going faster than
/// [`STUCK_ABOVE`] is taken for a stuck paddlewheel (weed, a barnacle): the wind over the water
/// can't be worked out from it.
const LOG_STOPPED: f64 = 0.2 * MS_PER_KNOT;
const STUCK_ABOVE: f64 = 3.0 * MS_PER_KNOT;

const FROM_LOG: &str = "from apparent wind and speed through the water";
const FROM_GPS_STILL: &str = "from apparent wind and GPS speed";
const FROM_GPS_STILL_AND_HEADING: &str = "from apparent wind, heading and GPS speed";
const FROM_GPS: &str = "from apparent wind, GPS speed and course";
const FROM_GPS_AND_HEADING: &str = "from apparent wind, heading, and GPS speed and course";
const FROM_DIRECTION: &str = "from the wind's direction and the heading";
const FROM_ANGLE: &str = "from the wind's angle and the heading";
const FROM_VARIATION: &str = "from the wind's direction and magnetic variation";

/// A number, when it's from, and whether it can still be trusted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Num {
    pub x: f64,
    pub at: Instant,
    pub fresh: bool,
    /// What it was worked out from, in words; None: sent.
    pub how: Option<&'static str>,
}

impl Num {
    /// Worked out from this and `other`: as old as the older, and fresh only if both are.
    fn and(self, other: Num, how: &'static str, f: impl Fn(f64, f64) -> f64) -> Num {
        Num {
            x: f(self.x, other.x),
            at: self.at.min(other.at),
            fresh: self.fresh && other.fresh,
            how: Some(how),
        }
    }
}

/// How the boat moves over the ground.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Motion {
    /// Zero while the boat isn't moving, rather than the GPS's jitter (FR-GPS-011).
    pub speed: Num,
    /// None while it isn't moving.
    pub course: Option<Num>,
}

/// What the wind is worked out from, and what's sent of it.
#[derive(Debug, Default)]
pub(crate) struct Inputs {
    pub apparent_angle: Option<Num>,
    pub apparent_speed: Option<Num>,
    pub through_water: Option<Num>,
    /// None too while the GPS is too weak to say whether the boat moves (FR-GPS-016).
    pub motion: Option<Motion>,
    pub heading: Option<Num>,
    /// East positive. It hardly changes, so its age doesn't matter.
    pub variation: Option<f64>,
    pub water_angle: Option<Num>,
    pub water_speed: Option<Num>,
    pub ground_angle: Option<Num>,
    pub ground_speed: Option<Num>,
    pub direction_true: Option<Num>,
    pub direction_magnetic: Option<Num>,
}

pub(crate) const WATER_ANGLE: &str = "environment.wind.angleTrueWater";
pub(crate) const WATER_SPEED: &str = "environment.wind.speedTrue";
pub(crate) const GROUND_ANGLE: &str = "environment.wind.angleTrueGround";
pub(crate) const GROUND_SPEED: &str = "environment.wind.speedOverGround";
pub(crate) const DIRECTION_TRUE: &str = "environment.wind.directionTrue";
pub(crate) const DIRECTION_MAGNETIC: &str = "environment.wind.directionMagnetic";

/// The winds to show in place of what's sent, or where nothing is: by path.
pub(crate) fn work_out(i: &Inputs) -> Vec<(&'static str, Num)> {
    let water = over_water(i);
    let ground = over_ground(i);
    // Where the bow points: under way without a heading, the course stands in for it.
    let course = i.motion.and_then(|m| m.course);
    let pointing = better(i.heading, course);

    // The wind over the ground as sent, in whichever way: a masthead that sends only its compass
    // direction (MWD) still gives an angle off the bow.
    let sent_direction = better(
        i.direction_true,
        i.direction_magnetic.zip(i.variation).map(|(d, v)| Num {
            x: compass(d.x + v),
            how: Some(FROM_VARIATION),
            ..d
        }),
    );
    let sent_angle = better(
        i.ground_angle,
        sent_direction
            .zip(i.heading)
            .map(|(d, h)| d.and(h, FROM_DIRECTION, |d, h| off_bow(d - h))),
    );
    let angle = better(sent_angle, ground.map(|g| g.0));
    let direction = better(
        sent_direction,
        angle.zip(pointing).map(|(a, p)| {
            let how = match a.how {
                Some(FROM_GPS_STILL) => FROM_GPS_STILL_AND_HEADING,
                Some(how @ (FROM_GPS | FROM_GPS_AND_HEADING)) => how,
                _ => FROM_ANGLE,
            };
            a.and(p, how, |a, p| compass(a + p))
        }),
    );
    let magnetic = better(
        i.direction_magnetic,
        direction.zip(i.variation).map(|(d, v)| Num {
            x: compass(d.x - v),
            how: d.how.or(Some(FROM_VARIATION)),
            ..d
        }),
    );

    [
        (WATER_ANGLE, better(i.water_angle, water.map(|w| w.0))),
        (WATER_SPEED, better(i.water_speed, water.map(|w| w.1))),
        (GROUND_ANGLE, angle),
        (GROUND_SPEED, better(i.ground_speed, ground.map(|g| g.1))),
        (DIRECTION_TRUE, direction),
        (DIRECTION_MAGNETIC, magnetic),
    ]
    .into_iter()
    .filter_map(|(path, n)| n.filter(|n| n.how.is_some()).map(|n| (path, n)))
    .collect()
}

/// `first`, unless it has stopped updating and `second` hasn't, or is at least newer.
fn better(first: Option<Num>, second: Option<Num>) -> Option<Num> {
    match (first, second) {
        (Some(a), Some(b)) if !a.fresh && (b.fresh || b.at > a.at) => Some(b),
        (Some(a), _) => Some(a),
        (None, b) => b,
    }
}

/// Angle and speed over the water.
fn over_water(i: &Inputs) -> Option<(Num, Num)> {
    let log = i.through_water?;
    let stuck = log.x.abs() < LOG_STOPPED
        && i.motion
            .is_some_and(|m| m.speed.fresh && m.speed.x > STUCK_ABOVE);
    if stuck {
        return None;
    }
    wind(i, log, (log.x, 0.0), FROM_LOG)
}

/// Angle and speed over the ground.
fn over_ground(i: &Inputs) -> Option<(Num, Num)> {
    let Motion { speed, course } = i.motion?;
    let Some(course) = course else {
        // Lying still: the wind felt is the wind.
        return wind(i, speed, (0.0, 0.0), FROM_GPS_STILL);
    };
    // The course's angle off the bow; none without a fresh heading, a little out in a current
    // across the boat.
    let (sideways, how) = i
        .heading
        .filter(|h| h.fresh)
        .map_or((0.0, FROM_GPS), |h| (course.x - h.x, FROM_GPS_AND_HEADING));
    let (sin, cos) = sideways.sin_cos();
    let moving = speed.and(course, how, |s, _| s);
    wind(i, moving, (speed.x * cos, speed.x * sin), how)
}

/// The apparent wind less the wind made by going `ahead` and `to_starboard`: a boat moving
/// through still air feels a wind from where it's going, as strong as it is fast.
fn wind(
    i: &Inputs,
    moving: Num,
    (ahead, to_starboard): (f64, f64),
    how: &'static str,
) -> Option<(Num, Num)> {
    let (angle, speed) = (i.apparent_angle?, i.apparent_speed?);
    let (sin, cos) = angle.x.sin_cos();
    let x = speed.x * cos - ahead;
    let y = speed.x * sin - to_starboard;
    let made = angle.and(speed, how, |a, _| a).and(moving, how, |a, _| a);
    Some((
        Num {
            x: y.atan2(x),
            ..made
        },
        Num {
            x: x.hypot(y),
            ..made
        },
    ))
}

/// -π to π, negative to port.
fn off_bow(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

/// 0 to 2π.
fn compass(a: f64) -> f64 {
    a.rem_euclid(TAU)
}

/// Marks the angle and speed a tile set to "true wind" shows ([`BoatValue::true_wind`]): over
/// the water, else over the ground; both from the same, as the two differ by the current.
pub(crate) fn mark_true_wind(values: &mut [BoatValue]) {
    // How good a pair is: 3 both fresh, 2 both there, 1 one of them.
    let score = |pair: [&str; 2]| {
        let mut found = 0;
        let mut fresh = 0;
        for v in values.iter().filter(|v| pair.contains(&v.path.as_str())) {
            found += 1;
            fresh += i32::from(!v.stale);
        }
        match (found, fresh) {
            (2, 2) => 3,
            (2, _) => 2,
            (0, _) => 0,
            _ => 1,
        }
    };
    let water = [WATER_ANGLE, WATER_SPEED];
    let ground = [GROUND_ANGLE, GROUND_SPEED];
    let pair = if score(ground) > score(water) {
        ground
    } else {
        water
    };
    for v in values {
        v.true_wind =
            matches!(v.kind, Kind::Angle | Kind::Speed) && pair.contains(&v.path.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::time::Duration;

    fn num(x: f64) -> Num {
        // One moment for every value of a test, so none is older than another.
        static NOW: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        Num {
            x,
            at: *NOW.get_or_init(|| Instant::now() + Duration::from_secs(100)),
            fresh: true,
            how: None,
        }
    }

    fn deg(d: f64) -> Option<Num> {
        Some(num(d.to_radians()))
    }

    fn kn(k: f64) -> Option<Num> {
        Some(num(k * MS_PER_KNOT))
    }

    fn stale(n: Option<Num>, seconds: u64) -> Option<Num> {
        n.map(|n| Num {
            fresh: false,
            at: n.at.checked_sub(Duration::from_secs(seconds)).unwrap(),
            ..n
        })
    }

    fn moving(knots: f64, course: f64) -> Option<Motion> {
        Some(Motion {
            speed: num(knots * MS_PER_KNOT),
            course: deg(course),
        })
    }

    fn apparent(angle: f64, knots: f64) -> Inputs {
        Inputs {
            apparent_angle: deg(angle),
            apparent_speed: kn(knots),
            ..Inputs::default()
        }
    }

    fn get(i: &Inputs, path: &str) -> Option<Num> {
        work_out(i)
            .into_iter()
            .find(|(p, _)| *p == path)
            .map(|(_, n)| n)
    }

    /// Degrees, or knots, to a tenth.
    fn shown(i: &Inputs, path: &str) -> Option<f64> {
        let speed = path == WATER_SPEED || path == GROUND_SPEED;
        get(i, path).map(|n| {
            let x = if speed {
                n.x / MS_PER_KNOT
            } else {
                n.x.to_degrees()
            };
            (x * 10.0).round() / 10.0
        })
    }

    #[test]
    fn over_the_water() {
        // The 3-4-5 triangle: 4 kn of true wind on the beam, making 3 kn.
        let i = Inputs {
            through_water: kn(3.0),
            ..apparent(4f64.atan2(3.0).to_degrees(), 5.0)
        };
        assert_eq!(shown(&i, WATER_ANGLE), Some(90.0));
        assert_eq!(shown(&i, WATER_SPEED), Some(4.0));
        assert_eq!(get(&i, WATER_SPEED).unwrap().how, Some(FROM_LOG));
        // To port, the same way round.
        let i = Inputs {
            through_water: kn(3.0),
            ..apparent(-4f64.atan2(3.0).to_degrees(), 5.0)
        };
        assert_eq!(shown(&i, WATER_ANGLE), Some(-90.0));
        // Running before it: 6 kn felt from astern while making 5 is 11.
        let i = Inputs {
            through_water: kn(5.0),
            ..apparent(180.0, 6.0)
        };
        assert_eq!(shown(&i, WATER_SPEED), Some(11.0));
        assert_eq!(shown(&i, WATER_ANGLE).map(f64::abs), Some(180.0));
        // No GPS: nothing over the ground.
        assert_eq!(work_out(&i).len(), 2);
    }

    #[test]
    fn over_the_ground() {
        // Motoring east at 5 kn in still air: a headwind that is all the boat's own.
        let mut i = Inputs {
            motion: moving(5.0, 90.0),
            heading: deg(90.0),
            variation: Some(15f64.to_radians()),
            ..apparent(0.0, 5.0)
        };
        assert_eq!(shown(&i, GROUND_SPEED), Some(0.0));
        // 15 kn felt from ahead: 10 of them from the east.
        i.apparent_speed = kn(15.0);
        assert_eq!(shown(&i, GROUND_SPEED), Some(10.0));
        assert_eq!(shown(&i, DIRECTION_TRUE), Some(90.0));
        assert_eq!(shown(&i, DIRECTION_MAGNETIC), Some(75.0));
        assert_eq!(
            get(&i, DIRECTION_TRUE).unwrap().how,
            Some(FROM_GPS_AND_HEADING)
        );
        // Set straight sideways by a current, bow east, 3 kn south: 4 kn felt from ahead and
        // none of the 3 from abeam mean a wind from ahead and to port.
        let i = Inputs {
            motion: moving(3.0, 180.0),
            heading: deg(90.0),
            ..apparent(0.0, 4.0)
        };
        assert_eq!(shown(&i, GROUND_SPEED), Some(5.0));
        assert_eq!(shown(&i, GROUND_ANGLE), Some(-36.9));
        assert_eq!(shown(&i, DIRECTION_TRUE), Some(53.1));
    }

    #[test]
    fn under_way_without_a_heading_the_course_stands_in() {
        let mut i = Inputs {
            motion: moving(5.0, 350.0),
            ..apparent(0.0, 15.0)
        };
        assert_eq!(shown(&i, GROUND_SPEED), Some(10.0));
        assert_eq!(shown(&i, DIRECTION_TRUE), Some(350.0));
        assert_eq!(get(&i, DIRECTION_TRUE).unwrap().how, Some(FROM_GPS));
        // One that has stopped updating is no better.
        i.heading = stale(deg(10.0), 60);
        assert_eq!(shown(&i, DIRECTION_TRUE), Some(350.0));
        assert!(get(&i, GROUND_ANGLE).unwrap().fresh);
    }

    #[test]
    fn lying_still_the_wind_felt_is_the_wind() {
        let mut i = Inputs {
            motion: Some(Motion {
                speed: num(0.0),
                course: None,
            }),
            ..apparent(-30.0, 12.0)
        };
        assert_eq!(shown(&i, GROUND_ANGLE), Some(-30.0));
        assert_eq!(shown(&i, GROUND_SPEED), Some(12.0));
        // Which way that is needs a heading.
        assert_eq!(shown(&i, DIRECTION_TRUE), None);
        i.heading = deg(10.0);
        assert_eq!(shown(&i, DIRECTION_TRUE), Some(340.0));
    }

    #[test]
    fn a_stuck_log_gives_no_wind_over_the_water() {
        let mut i = Inputs {
            through_water: kn(0.0),
            motion: moving(6.0, 90.0),
            ..apparent(45.0, 15.0)
        };
        assert_eq!(shown(&i, WATER_SPEED), None);
        assert!(shown(&i, GROUND_SPEED).is_some());
        // Drifting slowly, or in the slip, 0 is believable.
        i.motion = moving(2.0, 90.0);
        assert_eq!(shown(&i, WATER_SPEED), Some(15.0));
    }

    #[test]
    fn what_is_sent_comes_first_while_its_fresh() {
        let mut i = Inputs {
            through_water: kn(5.0),
            water_speed: kn(11.0),
            ..apparent(40.0, 15.0)
        };
        // The angle isn't sent, so only that is worked out.
        assert_eq!(shown(&i, WATER_SPEED), None);
        assert!(shown(&i, WATER_ANGLE).is_some());
        // Stopped: ours takes over.
        i.water_speed = stale(i.water_speed, 11);
        assert!(get(&i, WATER_SPEED).unwrap().fresh);
        // Ours stopped too, later: the newer of the two, and not as fresh.
        i.apparent_speed = stale(i.apparent_speed, 5);
        assert!(!get(&i, WATER_SPEED).unwrap().fresh);
        // Ours stopped first: the one sent is the last known.
        i.apparent_speed = stale(kn(15.0), 60);
        assert_eq!(get(&i, WATER_SPEED), None);
    }

    #[test]
    fn a_wind_direction_sent_alone_gives_its_angle() {
        // MWD, as many mastheads send it: 100° true at 12 kn, the bow at 60°.
        let mut i = Inputs {
            direction_true: deg(100.0),
            ground_speed: kn(12.0),
            heading: deg(60.0),
            ..Inputs::default()
        };
        assert_eq!(shown(&i, GROUND_ANGLE), Some(40.0));
        assert_eq!(get(&i, GROUND_ANGLE).unwrap().how, Some(FROM_DIRECTION));
        assert_eq!(shown(&i, GROUND_SPEED), None);
        // Only the magnetic direction.
        i.direction_true = None;
        i.direction_magnetic = deg(85.0);
        i.variation = Some(15f64.to_radians());
        assert_eq!(shown(&i, DIRECTION_TRUE), Some(100.0));
        assert_eq!(shown(&i, GROUND_ANGLE), Some(40.0));
        // Only the angle (NMEA 2000's "true, boat referenced").
        let i = Inputs {
            ground_angle: deg(-70.0),
            ground_speed: kn(12.0),
            heading: deg(60.0),
            ..Inputs::default()
        };
        assert_eq!(shown(&i, DIRECTION_TRUE), Some(350.0));
        assert_eq!(get(&i, DIRECTION_TRUE).unwrap().how, Some(FROM_ANGLE));
    }

    #[test]
    fn nothing_without_the_apparent_wind() {
        let i = Inputs {
            through_water: kn(5.0),
            motion: moving(5.0, 90.0),
            heading: deg(90.0),
            ..Inputs::default()
        };
        assert_eq!(work_out(&i), []);
    }

    fn values(list: &[(&str, bool)]) -> Vec<BoatValue> {
        let mut v: Vec<BoatValue> = list
            .iter()
            .map(|(path, fresh)| BoatValue {
                stale: !fresh,
                ..BoatValue::worked_out(path, Some(1.0), None)
            })
            .collect();
        mark_true_wind(&mut v);
        v
    }

    fn marked(list: &[(&str, bool)]) -> Vec<String> {
        values(list)
            .into_iter()
            .filter(|v| v.true_wind)
            .map(|v| v.path)
            .collect()
    }

    #[test]
    fn the_true_wind_shown_is_over_the_water_first_and_never_mixed() {
        let water = [(WATER_ANGLE, true), (WATER_SPEED, true)];
        let ground = [(GROUND_ANGLE, true), (GROUND_SPEED, true)];
        let both = [water, ground].concat();
        assert_eq!(marked(&both), [WATER_ANGLE, WATER_SPEED]);
        assert_eq!(marked(&ground), [GROUND_ANGLE, GROUND_SPEED]);
        // Half of the one over the water: the whole of the other.
        assert_eq!(marked(&both[1..]), [GROUND_ANGLE, GROUND_SPEED]);
        // The one over the water has stopped updating.
        let old = [(WATER_ANGLE, false), (WATER_SPEED, false)];
        assert_eq!(
            marked(&[old, ground].concat()),
            [GROUND_ANGLE, GROUND_SPEED]
        );
        // Both have: over the water, as before.
        let older = [(GROUND_ANGLE, false), (GROUND_SPEED, false)];
        assert_eq!(marked(&[old, older].concat()), [WATER_ANGLE, WATER_SPEED]);
        // A wind direction with no heading: a speed is still something to show.
        assert_eq!(marked(&[(GROUND_SPEED, true)]), [GROUND_SPEED]);
        assert!(marked(&[("environment.wind.speedApparent", true)]).is_empty());
    }

    proptest! {
        /// Making the apparent wind from a true one, then working back, gives it again, through
        /// the water and over the ground.
        #[test]
        fn back_to_the_wind_there_was(
            from in 0.0..360.0f64, wind in 0.5..50.0f64, heading in 0.0..360.0f64,
            course in 0.0..360.0f64, sog in 0.0..12.0f64, stw in 0.5..12.0f64,
        ) {
            let felt = |ahead: f64, starboard: f64| {
                let a = (from - heading).to_radians();
                let (x, y) = (wind * a.cos() + ahead, wind * a.sin() + starboard);
                apparent(y.atan2(x).to_degrees(), x.hypot(y))
            };
            let near = |a: f64, b: f64| (off_bow((a - b).to_radians())).to_degrees().abs() < 1e-6;
            let i = Inputs { through_water: kn(stw), ..felt(stw, 0.0) };
            prop_assert!((get(&i, WATER_SPEED).unwrap().x / MS_PER_KNOT - wind).abs() < 1e-6);
            prop_assert!(near(get(&i, WATER_ANGLE).unwrap().x.to_degrees(), from - heading));

            let drift = (course - heading).to_radians();
            let i = Inputs {
                motion: moving(sog, course),
                heading: deg(heading),
                ..felt(sog * drift.cos(), sog * drift.sin())
            };
            prop_assert!((get(&i, GROUND_SPEED).unwrap().x / MS_PER_KNOT - wind).abs() < 1e-6);
            prop_assert!(near(get(&i, DIRECTION_TRUE).unwrap().x.to_degrees(), from));
        }
    }
}
