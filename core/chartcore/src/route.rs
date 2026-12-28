//! The route: one route of numbered waypoints, edited from the chart, and followed. Kept in the
//! settings store as the boat's "nav.route" (a JSON list of [lat, lon]) and
//! "nav.route_following", so it survives a restart like any setting.
//!
//! Following: the route can't be edited; the next waypoint is the one nearest the boat that
//! it can head straight for (no land or ground that dries in the way: [`check`]), or the one
//! after it once the boat is past it (between it and the one after); the state says how far,
//! which way and how long to it, and how long to the last waypoint along the route, at the
//! boat's speed.

use std::path::Path;
use std::time::Instant;

use serde::Serialize;

use crate::{Shared, SharedState, chart_manager, lock, user_settings};

/// Below this speed (knots) there's no time to anywhere: "—".
const MOVING_KNOTS: f64 = 0.3;
/// The way to the waypoints is looked at again once the boat has moved this far (metres).
const RECHECK_M: f64 = 25.0;
/// At most this many waypoints, nearest first, are looked at; all in the way: the nearest.
const MOST_CHECKED: usize = 8;
/// Farther than this (metres, 20 nm) the way to a waypoint isn't looked at: too much chart
/// to read every few seconds, and that far off the nearest is a fair guess.
const FARTHEST_CHECKED_M: f64 = 20.0 * 1852.0;
/// Land or drying ground this close to the waypoint itself (metres) doesn't count: one set
/// by the shore or a dock is still where the boat is going.
const AT_THE_END_M: f64 = 20.0;

/// A distance and the bearing (true) from one place to another.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Leg {
    pub distance_m: f64,
    pub bearing_deg: f64,
}

/// What the shells see of the route.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RouteView {
    /// [lat, lon] of each waypoint, in order: waypoint 1 first.
    pub waypoints: Vec<[f64; 2]>,
    /// From each waypoint to the next (one fewer than the waypoints).
    pub legs: Vec<Leg>,
    pub following: bool,
    /// Following: the waypoint the boat is heading for (0-based), and from the boat to it.
    pub next: Option<usize>,
    pub to_next: Option<Leg>,
    /// Seconds to the next waypoint, and to the last one along the route (none when stopped).
    pub next_eta_s: Option<f64>,
    pub final_eta_s: Option<f64>,
    /// Velocity made good towards the next waypoint, in knots: the part of the boat's speed
    /// that goes towards it (negative: moving away). None when not following or not moving
    /// (FR-NAV-013).
    pub vmg_knots: Option<f64>,
    /// Metres to the last waypoint along the route.
    pub remaining_m: Option<f64>,
    /// Not following: the whole route at the boat's planning speed ("boat.cruise_speed"), in
    /// seconds, and the fuel it takes in litres (none when no burn rate is set). The boat's
    /// actual speed is never used here: it's an estimate for planning.
    pub plan_s: Option<f64>,
    pub plan_fuel_l: Option<f64>,
    /// Following: the fuel to the next waypoint and to the last one, in litres, at the actual
    /// speed (as the times) and the burn rate.
    pub next_fuel_l: Option<f64>,
    pub final_fuel_l: Option<f64>,
    /// Spots to verify along it, from a suggested route (FR-NAV-015; hazards.rs): those it
    /// still passes, until acknowledged.
    pub hazards: Vec<crate::hazards::HazardView>,
}

/// The distance (great circle) and initial bearing from `a` to `b`, [lat, lon] in degrees.
pub fn leg(a: [f64; 2], b: [f64; 2]) -> Leg {
    let at = |p: [f64; 2]| vessel::LatLon {
        lat: p[0],
        lon: p[1],
    };
    let (distance_m, bearing_deg) = vessel::distance_bearing(at(a), at(b));
    Leg {
        distance_m,
        bearing_deg,
    }
}

/// The boat's expected place at a later time on the Clock (docs/10 §10.7), only ever drawn as a
/// ghost. Own-ship stays where the GPS says.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Ghost {
    pub lat: f64,
    pub lon: f64,
    /// Which way it's heading, true.
    pub deg: f64,
    pub phase: GhostPhase,
}

/// Where the ghost is in the trip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GhostPhase {
    /// At its start: the time shown is before the leave time.
    Waiting,
    Underway,
    /// Stopped at the last route point.
    Arrived,
}

/// A trip along the route at the average speed, for the timeline (FR-UI-013).
/// Apart from the route's view as a moving boat changes it often, and the times are rounded to the
/// minute, so the shell's route isn't redrawn at each position.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RoutePlan {
    /// When the trip leaves, unix seconds.
    pub leave_unix: f64,
    /// Whether the sailor can move that: not while following, when it has left.
    pub movable: bool,
    /// When the boat reaches each route point; none for those it goes past to reach the nearest.
    pub arrivals: Vec<Option<f64>>,
    /// How far along the trip each is, in metres.
    pub along_m: Vec<Option<f64>>,
    /// When it reaches the last.
    pub arrive_unix: Option<f64>,
}

/// When the trip leaves: the saved time, or now once that's past, and always now while
/// following.
pub fn leave_unix(saved: Option<f64>, following: bool, now: f64) -> f64 {
    if following {
        return (now / 60.0).floor() * 60.0;
    }
    // Not following, it never leaves before now: the next whole minute (rounded down, the start
    // would sit up to a minute in the past, plain to see on the Fine timeline).
    let now = (now / 60.0).ceil() * 60.0;
    saved.filter(|s| s.is_finite()).map_or(now, |s| s.max(now))
}

/// The trip: from `boat` (following; otherwise none, and it starts on the first route point) to
/// route point `next` and on to the end, leaving at `leave`, at `cruise_knots`. None with no route or no speed.
pub fn plan(
    waypoints: &[[f64; 2]],
    next: Option<usize>,
    boat: Option<[f64; 2]>,
    leave: f64,
    following: bool,
    cruise_knots: f64,
) -> Option<RoutePlan> {
    if waypoints.is_empty() || cruise_knots <= 0.0 {
        return None;
    }
    let speed = cruise_knots * 1852.0 / 3600.0;
    let first = next.unwrap_or(0);
    let mut from = boat.or(waypoints.first().copied())?;
    let mut metres = 0.0;
    let mut out = RoutePlan {
        leave_unix: leave,
        movable: !following,
        arrivals: vec![None; waypoints.len()],
        along_m: vec![None; waypoints.len()],
        arrive_unix: None,
    };
    for (i, &point) in waypoints.iter().enumerate().skip(first) {
        metres += leg(from, point).distance_m;
        from = point;
        let at = ((leave + metres / speed) / 60.0).round() * 60.0;
        if let (Some(a), Some(l)) = (out.arrivals.get_mut(i), out.along_m.get_mut(i)) {
            *a = Some(at);
            *l = Some(metres.round());
        }
        out.arrive_unix = Some(at);
    }
    Some(out)
}

/// The ghost for a trip, `seconds` after it leaves: at its start until then.
pub fn ghost_on_trip(
    waypoints: &[[f64; 2]],
    next: usize,
    boat: Option<[f64; 2]>,
    cruise_knots: f64,
    seconds: f64,
) -> Option<Ghost> {
    let start = boat.or(waypoints.first().copied())?;
    if seconds > 0.0 {
        return ghost(
            waypoints,
            Some(next),
            start,
            None,
            None,
            cruise_knots,
            seconds,
        );
    }
    let towards = waypoints
        .get(next..)?
        .iter()
        .find(|p| leg(start, **p).distance_m > 1.0);
    Some(Ghost {
        lat: start[0],
        lon: start[1],
        deg: towards.map_or(0.0, |p| leg(start, *p).bearing_deg),
        phase: GhostPhase::Waiting,
    })
}

/// Save when the trip leaves; `None` forgets it, so it's now.
pub fn set_leave(shared: &SharedState, unix: Option<f64>) {
    set_leave_in(&mut lock(shared), unix);
}

fn set_leave_in(s: &mut Shared, unix: Option<f64>) {
    let text = unix
        .filter(|u| u.is_finite())
        .map_or_else(String::new, |u| format!("{}", u.round()));
    user_settings::set_in(s, keys::NAV_ROUTE_LEAVE, serde_json::Value::String(text));
}

/// Where the boat is expected `seconds` ahead: if there's a route, to route point `next` and on
/// along it, stopping at the end; else on its course line while it's moving. Always at the
/// average speed (`cruise_knots`), never the boat's own: it's the speed the route's estimate
/// uses, and the setting is how the sailor controls the ghost.
/// None for a time past (no track to go back on) or when it isn't going anywhere.
pub fn ghost(
    waypoints: &[[f64; 2]],
    next: Option<usize>,
    boat: [f64; 2],
    sog_knots: Option<f64>,
    cog_deg: Option<f64>,
    cruise_knots: f64,
    seconds: f64,
) -> Option<Ghost> {
    if seconds <= 0.0 || cruise_knots <= 0.0 {
        return None;
    }
    if let Some(next) = next {
        return along(
            boat,
            waypoints.get(next..)?,
            cruise_knots * 1852.0 / 3600.0 * seconds,
        );
    }
    // Stopped, its last course says nothing about where it's going.
    sog_knots.filter(|s| *s >= MOVING_KNOTS)?;
    // As the course line is drawn (a rhumb line, straight on the chart), so it's on that line.
    let p = vessel::rhumb_far(
        vessel::LatLon {
            lat: boat[0],
            lon: boat[1],
        },
        cog_deg?,
        cruise_knots * seconds / 3600.0,
    );
    Some(Ghost {
        lat: p.lat,
        lon: p.lon,
        deg: cog_deg?,
        phase: GhostPhase::Underway,
    })
}

/// While following a route: our boat's way ahead, from the boat to route point `next` and on
/// through the rest, at its own speed, then stopped at the last, for `horizon_s` seconds. The
/// ships' close passes are worked out along it, so a ship crossing a leg after a turn is warned
/// about before the turn. Empty when it isn't moving.
pub fn way_ahead(
    boat: [f64; 2],
    waypoints: &[[f64; 2]],
    next: usize,
    sog_knots: f64,
    horizon_s: f64,
) -> Vec<vessel::Stretch> {
    let speed = sog_knots * 1852.0 / 3600.0;
    if speed <= 0.05 || horizon_s <= 0.0 {
        return Vec::new();
    }
    let at = |p: [f64; 2]| vessel::LatLon {
        lat: p[0],
        lon: p[1],
    };
    let mut points = vec![boat];
    points.extend(waypoints.get(next..).unwrap_or_default());
    let mut way = Vec::new();
    let mut t = 0.0;
    for pair in points.windows(2) {
        let [a, b] = pair else { continue };
        let l = leg(*a, *b);
        let end = t + l.distance_m / speed;
        way.push(vessel::Stretch {
            start: at(*a),
            velocity: vessel::velocity(l.bearing_deg, speed),
            from_s: t,
            to_s: end.min(horizon_s),
        });
        t = end;
        if t >= horizon_s {
            return way;
        }
    }
    // Arrived: stopped at the last route point for the rest of the time.
    if let Some(last) = points.last() {
        way.push(vessel::Stretch {
            start: at(*last),
            velocity: (0.0, 0.0),
            from_s: t,
            to_s: horizon_s,
        });
    }
    way
}

/// Where the boat will be `seconds` ahead along `way` ([`way_ahead`]): the ghost beside a ship's
/// ghost while following, as far from it as the ship's card says. None for a time past or no
/// way.
pub fn on_way(way: &[vessel::Stretch], seconds: f64) -> Option<Ghost> {
    if seconds <= 0.0 {
        return None;
    }
    let s = way
        .iter()
        .find(|s| seconds <= s.to_s)
        .or_else(|| way.last())?;
    let (e, n) = s.velocity;
    let speed = e.hypot(n);
    // Stopped at the end: facing the way it came.
    let deg = if speed > 0.0 {
        e.atan2(n).to_degrees().rem_euclid(360.0)
    } else {
        way.iter()
            .rev()
            .find(|s| s.velocity != (0.0, 0.0))
            .map_or(0.0, |s| {
                s.velocity
                    .0
                    .atan2(s.velocity.1)
                    .to_degrees()
                    .rem_euclid(360.0)
            })
    };
    let gone_nm = speed * (seconds.min(s.to_s) - s.from_s).max(0.0) / 1852.0;
    let p = vessel::destination(s.start, deg, gone_nm);
    Some(Ghost {
        lat: p.lat,
        lon: p.lon,
        deg,
        phase: GhostPhase::Underway,
    })
}

/// Where the boat will be `seconds` ahead holding its course and its own speed: the motion a
/// ship's close pass is worked out from, so with a ship's card open the two ghosts are as far
/// apart as the card says. The plan's ghost ([`ghost`]) follows the route at the average speed
/// instead. Reckoned as the ships' ghosts are. None for a time past or no speed.
pub fn on_course(boat: [f64; 2], cog_deg: f64, sog_knots: f64, seconds: f64) -> Option<Ghost> {
    if seconds <= 0.0 || sog_knots <= 0.0 {
        return None;
    }
    let p = vessel::destination(
        vessel::LatLon {
            lat: boat[0],
            lon: boat[1],
        },
        cog_deg,
        sog_knots * seconds / 3600.0,
    );
    Some(Ghost {
        lat: p.lat,
        lon: p.lon,
        deg: cog_deg,
        phase: GhostPhase::Underway,
    })
}

/// The point `metres` along from `start` through `points`; the last point if that's further.
fn along(start: [f64; 2], points: &[[f64; 2]], mut metres: f64) -> Option<Ghost> {
    let mut from = start;
    let mut deg = None;
    for &to in points {
        let l = leg(from, to);
        deg = Some(l.bearing_deg);
        if metres < l.distance_m {
            let part = metres / l.distance_m;
            return Some(Ghost {
                lat: from[0] + (to[0] - from[0]) * part,
                lon: from[1] + (to[1] - from[1]) * part,
                deg: l.bearing_deg,
                phase: GhostPhase::Underway,
            });
        }
        metres -= l.distance_m;
        from = to;
    }
    Some(Ghost {
        lat: from[0],
        lon: from[1],
        deg: deg?,
        phase: GhostPhase::Arrived,
    })
}

/// The route's view for a boat at `boat` ([lat, lon]) moving at `sog_knots`, heading for the
/// waypoint picked from where it is now ([`next_waypoint`]; tests). `blocked`: the waypoints the
/// boat can't head straight for ([`Blocked::for_route`]).
#[cfg(test)]
pub fn view(
    waypoints: Vec<[f64; 2]>,
    following: bool,
    boat: Option<[f64; 2]>,
    sog_knots: Option<f64>,
    blocked: &[bool],
) -> RouteView {
    let next = boat.and_then(|b| next_waypoint(&waypoints, b, blocked));
    view_to(waypoints, following, boat, sog_knots, next)
}

/// The route's view for a boat at `boat` ([lat, lon]) moving at `sog_knots`, heading for the
/// waypoint `next` (0-based; [`Progress`]).
pub fn view_to(
    waypoints: Vec<[f64; 2]>,
    following: bool,
    boat: Option<[f64; 2]>,
    sog_knots: Option<f64>,
    next: Option<usize>,
) -> RouteView {
    let legs: Vec<Leg> = waypoints
        .windows(2)
        .filter_map(|w| match w {
            [a, b] => Some(leg(*a, *b)),
            _ => None,
        })
        .collect();
    let mut v = RouteView {
        following: following && !waypoints.is_empty(),
        ..RouteView::default()
    };
    if let (true, Some(boat), Some(next)) = (v.following, boat, next)
        && let Some(&target) = waypoints.get(next)
    {
        let to_next = leg(boat, target);
        let remaining =
            to_next.distance_m + legs.iter().skip(next).map(|l| l.distance_m).sum::<f64>();
        let speed = sog_knots
            .filter(|s| *s >= MOVING_KNOTS)
            .map(|s| s * 1852.0 / 3600.0);
        v.next = Some(next);
        v.to_next = Some(to_next);
        v.remaining_m = Some(remaining);
        v.next_eta_s = speed.map(|s| to_next.distance_m / s);
        v.final_eta_s = speed.map(|s| remaining / s);
    }
    v.waypoints = waypoints;
    v.legs = legs;
    v
}

impl RouteView {
    /// Adds the estimates that come from the boat's settings: its planning speed (knots) and
    /// fuel burned per hour (litres; 0: not set). Before following, the whole route at the
    /// planning speed; following, the fuel for the times already worked out at the actual speed.
    pub fn set_estimates(&mut self, cruise_knots: f64, burn_l_per_h: f64) {
        let fuel = |seconds: f64| (burn_l_per_h > 0.0).then(|| seconds / 3600.0 * burn_l_per_h);
        if self.following {
            self.next_fuel_l = self.next_eta_s.and_then(fuel);
            self.final_fuel_l = self.final_eta_s.and_then(fuel);
        } else if self.legs.iter().any(|l| l.distance_m > 0.0) && cruise_knots > 0.0 {
            let metres: f64 = self.legs.iter().map(|l| l.distance_m).sum();
            let seconds = metres / (cruise_knots * 1852.0 / 3600.0);
            self.plan_s = Some(seconds);
            self.plan_fuel_l = fuel(seconds);
        }
    }

    /// Works out the velocity made good towards the next waypoint from the boat's speed over
    /// the ground and course over the ground (true), once the next waypoint is known.
    pub fn set_vmg(&mut self, sog_knots: Option<f64>, cog_deg: Option<f64>) {
        self.vmg_knots = match (self.to_next, sog_knots, cog_deg) {
            (Some(to), Some(sog), Some(cog)) if sog >= MOVING_KNOTS => {
                Some(sog * (cog - to.bearing_deg).to_radians().cos())
            }
            _ => None,
        };
    }
}

// ---- The route point as dashboard values: bearing, distance, VMG and angle to the waypoint,
// and the racer's Steer Port / Steer Starboard ----

const NEXT_BEARING: &str = "navigation.courseGreatCircle.nextPoint.bearingTrue";
const NEXT_DISTANCE: &str = "navigation.courseGreatCircle.nextPoint.distance";
const NEXT_VMG: &str = "navigation.courseGreatCircle.nextPoint.velocityMadeGood";
/// What they're worked out from, in words (`BoatValue::origin_how`).
const FROM_ROUTE: &str = "from the route and the GPS";
use settings::keys;
use vessel::describe::NEXT_ANGLE;

/// Adds the next route point's bearing, distance, VMG and angle to the boat's values, under
/// Signal K's paths for them. Following our route: ours, in place of any a server sends (the
/// chart shows ours). Not following: a server's (its own route, or an autopilot's) as they
/// come, and the angle worked out from its bearing. Always listed, empty ("--") when there's
/// none, so a tile can be set up before setting off. `sog_knots`, `cog_deg`: the boat's.
pub fn add_values(
    values: &mut Vec<vessel::BoatValue>,
    view: &RouteView,
    sog_knots: Option<f64>,
    cog_deg: Option<f64>,
) {
    use vessel::BoatValue;
    let bearing_deg = if view.following {
        // A server's route point, great circle or rhumb line, gives way to ours (they share
        // the short names BRG, DIST and VMG).
        values.retain(|v| {
            let p = v.path.as_str();
            !(p.starts_with("navigation.courseGreatCircle.nextPoint.")
                || p.starts_with("navigation.courseRhumbline.nextPoint."))
                || p == NEXT_ANGLE
        });
        let to = view.to_next;
        let bearing_deg = to.map(|t| t.bearing_deg);
        values.push(BoatValue::worked_out(
            NEXT_BEARING,
            bearing_deg.map(f64::to_radians),
            Some(FROM_ROUTE),
        ));
        values.push(BoatValue::worked_out(
            NEXT_DISTANCE,
            to.map(|t| t.distance_m),
            Some(FROM_ROUTE),
        ));
        values.push(BoatValue::worked_out(
            NEXT_VMG,
            view.vmg_knots.map(|k| k * 1852.0 / 3600.0),
            Some(FROM_ROUTE),
        ));
        bearing_deg
    } else {
        // A server's true bearing, great circle or rhumb line, while it's fresh.
        values
            .iter()
            .filter(|v| v.path.ends_with("nextPoint.bearingTrue") && !v.stale)
            .find_map(|v| v.value.as_f64())
            .map(f64::to_degrees)
    };
    // Only while moving: a still boat's course over the ground wanders.
    let angle = match (bearing_deg, cog_deg, sog_knots) {
        (Some(b), Some(c), Some(s)) if s >= MOVING_KNOTS => {
            Some((b - c + 540.0).rem_euclid(360.0) - 180.0)
        }
        _ => None,
    };
    values.retain(|v| v.path != NEXT_ANGLE);
    values.push(BoatValue::worked_out(
        NEXT_ANGLE,
        angle.map(f64::to_radians),
        Some(FROM_ROUTE),
    ));
    for p in [NEXT_BEARING, NEXT_DISTANCE, NEXT_VMG] {
        if !values.iter().any(|v| v.path == p) {
            values.push(BoatValue::worked_out(p, None, Some(FROM_ROUTE)));
        }
    }
    vessel::sort_values(values);
}

/// Metres from a waypoint that count as having reached it.
const REACHED_M: f64 = 50.0;

/// The waypoint the boat is heading for while following, kept from one look to the next. Picked
/// afresh from where the boat is (the nearest, or the one after once past it along the leg out)
/// only when following starts or the route changes, then moved on one at a time as each is
/// reached: at a sharp turn (a race course's bottom mark) the leg out runs back the way the
/// boat came in, so a boat still coming to the mark would count as past it.
#[derive(Debug, Default)]
pub struct Progress {
    route: Vec<[f64; 2]>,
    next: Option<usize>,
    /// The pick was made with the land check in: made before the check had run, it could head
    /// across a headland for good.
    checked: bool,
}

impl Progress {
    /// Looks again with the boat at `boat`. `blocked`: as for [`next_waypoint`].
    pub fn update(
        &mut self,
        waypoints: &[[f64; 2]],
        following: bool,
        boat: Option<[f64; 2]>,
        blocked: &[bool],
    ) {
        if !following || waypoints.is_empty() {
            *self = Progress::default();
            return;
        }
        if self.route != waypoints {
            // An edit while following keeps the waypoint headed for when it, and the way to it,
            // didn't change: picking afresh could skip a sharp turn's mark again.
            let same_to_next = self.next.is_some_and(|n| {
                n < waypoints.len() && self.route.get(..=n) == waypoints.get(..=n)
            });
            if !same_to_next {
                self.next = None;
            }
            self.route = waypoints.to_vec();
            self.checked = false;
        }
        let Some(boat) = boat else { return };
        // The land check is in when it has an answer for this route.
        let check_in = !blocked.is_empty();
        self.next = match self.next {
            None => {
                self.checked = check_in;
                next_waypoint(waypoints, boat, blocked)
            }
            // Picked before the check: again only if the check says land is in the way to it.
            Some(n) if !self.checked && check_in => {
                self.checked = true;
                if blocked.get(n) == Some(&true) {
                    next_waypoint(waypoints, boat, blocked)
                } else {
                    Some(n)
                }
            }
            Some(n) if n + 1 < waypoints.len() && reached(waypoints, n, boat) => Some(n + 1),
            kept => kept,
        };
    }

    /// The waypoint being headed for (0-based), none when not following.
    pub fn next(&self) -> Option<usize> {
        self.next
    }
}

/// Whether the boat at `boat` has reached waypoint `n`: close to it, or past it, beyond the line
/// through it square to the leg coming in (the first waypoint: to the leg going out).
fn reached(waypoints: &[[f64; 2]], n: usize, boat: [f64; 2]) -> bool {
    let Some(&here) = waypoints.get(n) else {
        return false;
    };
    if leg(boat, here).distance_m < REACHED_M {
        return true;
    }
    // Flat metres-ish around the waypoint.
    let cos = here[0].to_radians().cos();
    let local = |p: [f64; 2]| ((p[1] - here[1]) * cos, p[0] - here[0]);
    let (bx, by) = local(boat);
    // The leg in from the nearest earlier waypoint that isn't on top of this one (two in one
    // place, a double tap, gave no direction: only the 50 m could move it on).
    let before = waypoints.get(..n).and_then(|earlier| {
        earlier
            .iter()
            .rev()
            .find(|&&p| leg(p, here).distance_m > 1.0)
    });
    match (before, waypoints.get(n + 1)) {
        // Ahead of it the way the leg in goes (from the one before towards it).
        (Some(&from), _) => {
            let (fx, fy) = local(from);
            bx * -fx + by * -fy > 0.0
        }
        (None, Some(&after)) => {
            let (ax, ay) = local(after);
            bx * ax + by * ay > 0.0
        }
        (None, None) => false,
    }
}

/// The waypoint to head for: the nearest not `blocked` (all are: the nearest), or the one
/// after it if the boat is past it (on the far side of it along the leg to the next) and
/// that one isn't blocked either.
fn next_waypoint(waypoints: &[[f64; 2]], boat: [f64; 2], blocked: &[bool]) -> Option<usize> {
    let nearest_of = |open_only: bool| {
        waypoints
            .iter()
            .enumerate()
            .filter(|(i, _)| !open_only || blocked.get(*i) != Some(&true))
            .min_by(|(_, a), (_, b)| {
                leg(boat, **a)
                    .distance_m
                    .total_cmp(&leg(boat, **b).distance_m)
            })
    };
    let (nearest, &here) = nearest_of(true).or_else(|| nearest_of(false))?;
    let Some(&after) = waypoints.get(nearest + 1) else {
        return Some(nearest);
    };
    // Flat metres around the nearest waypoint: is the boat ahead of it along the leg?
    let cos = here[0].to_radians().cos();
    let local = |p: [f64; 2]| ((p[1] - here[1]) * cos, p[0] - here[0]);
    let (bx, by) = local(boat);
    let (lx, ly) = local(after);
    let past = bx * lx + by * ly > 0.0;
    let open = blocked.get(nearest + 1) != Some(&true);
    Some(if past && open { nearest + 1 } else { nearest })
}

// ---- What's in the way: the next waypoint is the nearest without land in the way ----

/// Which waypoints the boat can't head straight for, as last looked at from `from`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Blocked {
    from: [f64; 2],
    waypoints: Vec<[f64; 2]>,
    blocked: Vec<bool>,
}

impl Blocked {
    /// What's known for this route (nothing if it changed since).
    pub fn for_route(&self, waypoints: &[[f64; 2]]) -> &[bool] {
        if self.waypoints == waypoints {
            &self.blocked
        } else {
            &[]
        }
    }
}

/// While following, look at the way from the boat to the nearest waypoints, nearest first,
/// until one has nothing in the way, and to the one after that (which the boat heads for
/// once past it). From the chart set's object index, so off the core's
/// thread (the look-ahead's loop calls it), and only again once the boat has moved or the
/// route changed.
pub fn check(shared: &SharedState) {
    let (wps, boat, path) = {
        let mut s = lock(shared);
        let v = &s.settings.view.values;
        let following = keys::yes(v, keys::NAV_ROUTE_FOLLOWING);
        let wps = s.settings.nav.route.clone();
        let boat = s.vessel.snapshot(Instant::now()).fresh_position();
        match (following, boat, chart_manager::chartset_path(&s.charts)) {
            (true, Some(boat), Some(path)) if !wps.is_empty() => {
                let known = &s.route_blocked;
                if known.waypoints == wps && leg(known.from, boat).distance_m < RECHECK_M {
                    return;
                }
                (wps, boat, path)
            }
            _ => {
                s.route_blocked = Blocked::default();
                return;
            }
        }
    };
    let mut order: Vec<(usize, f64)> = wps
        .iter()
        .map(|w| leg(boat, *w).distance_m)
        .enumerate()
        .collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut blocked = vec![false; wps.len()];
    let in_the_way_to = |i: usize| {
        wps.get(i).is_some_and(|w| {
            leg(boat, *w).distance_m <= FARTHEST_CHECKED_M && in_the_way(&path, boat, *w)
        })
    };
    for (i, _) in order.into_iter().take(MOST_CHECKED) {
        if !in_the_way_to(i) {
            if let Some(b) = blocked.get_mut(i + 1) {
                *b = in_the_way_to(i + 1);
            }
            break;
        }
        if let Some(b) = blocked.get_mut(i) {
            *b = true;
        }
    }
    lock(shared).route_blocked = Blocked {
        from: boat,
        waypoints: wps,
        blocked,
    };
}

/// Land or ground that dries on the straight line from `from` to `to` (the look-ahead's
/// search, along a narrow strip).
fn in_the_way(path: &Path, from: [f64; 2], to: [f64; 2]) -> bool {
    let l = leg(from, to);
    let corridor = enc::ahead::Corridor {
        boat: enc::Pos {
            lat: from[0],
            lon: from[1],
        },
        course_deg: l.bearing_deg,
        length_m: l.distance_m,
        half_width_m: 10.0,
    };
    let Ok(objects) = enc::objects::in_box(path, corridor.bounds(), None) else {
        return false;
    };
    let limits = enc::ahead::Limits {
        // Only what dries: shallow but wet is for the look-ahead to warn of, on the way.
        safety_depth: 0.0,
        mast_height: 0.0,
        harbour: false,
    };
    enc::ahead::hazards(&objects, &corridor, limits)
        .iter()
        .any(|h| matches!(h.kind, "land" | "dries") && h.along_m < l.distance_m - AT_THE_END_M)
}

// ---- Editing (refused while following) ----

/// What a shell asks to do to the route.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    Add([f64; 2]),
    Insert(usize, [f64; 2]),
    Move(usize, [f64; 2]),
    Delete(usize),
    Clear,
}

/// Change the route on the chart. Read and written under one lock, so a route worked out on
/// another thread (suggest.rs) can't land between the two and be lost.
pub fn edit(shared: &SharedState, edit: Edit) {
    let mut s = lock(shared);
    let following = keys::yes(&s.settings.view.values, keys::NAV_ROUTE_FOLLOWING);
    if following {
        return;
    }
    let mut wps = s.settings.nav.route.clone();
    let ok = |p: &[f64; 2]| vessel::on_earth(p[0], p[1]);
    match edit {
        Edit::Add(p) if ok(&p) => wps.push(p),
        Edit::Insert(i, p) if ok(&p) && i <= wps.len() => wps.insert(i, p),
        Edit::Move(i, p) if ok(&p) => match wps.get_mut(i) {
            Some(w) => *w = p,
            None => return,
        },
        Edit::Delete(i) if i < wps.len() => {
            wps.remove(i);
        }
        Edit::Clear => {
            wps.clear();
            set_leave_in(&mut s, None);
            crate::hazards::set(&mut s, &[]);
            // Not linked to a saved file any more (saved.rs): the next route is a new one.
            user_settings::set_in(
                &mut s,
                keys::NAV_ROUTE_SAVED,
                serde_json::Value::String(String::new()),
            );
        }
        _ => return,
    }
    save_in(&mut s, &wps);
}

/// Put `wps` on the chart in place of the route there (a saved route opened, saved.rs): leaving
/// now, until a leave time is set.
pub fn replace(s: &mut Shared, wps: &[[f64; 2]]) {
    set_leave_in(s, None);
    crate::hazards::set(s, &[]);
    save_in(s, wps);
}

fn save_in(s: &mut Shared, wps: &[[f64; 2]]) {
    let json = serde_json::to_string(wps).unwrap_or_else(|_| "[]".to_string());
    let value = if wps.is_empty() { String::new() } else { json };
    user_settings::set_in(s, keys::NAV_ROUTE, serde_json::Value::String(value));
}

/// Follow the route, or stop. Only a route with a waypoint can be followed.
pub fn follow(shared: &SharedState, on: bool) {
    let mut s = lock(shared);
    let has = !s.settings.nav.route.is_empty();
    // It leaves now, and a plan made before is done with.
    if on && has {
        set_leave_in(&mut s, None);
    }
    user_settings::set_in(
        &mut s,
        keys::NAV_ROUTE_FOLLOWING,
        serde_json::Value::Bool(on && has),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_of_latitude_is_a_nautical_mile() {
        let l = leg([47.0, -122.0], [47.0 + 1.0 / 60.0, -122.0]);
        assert!((l.distance_m - 1853.2).abs() < 3.0, "{l:?}");
        assert!(l.bearing_deg.abs() < 1e-6 || (l.bearing_deg - 360.0).abs() < 1e-6);
        let east = leg([0.0, 0.0], [0.0, 0.1]);
        assert!((east.bearing_deg - 90.0).abs() < 1e-6);
    }

    #[test]
    fn the_next_waypoint_and_the_times() {
        // Three waypoints northwards, a nautical mile apart.
        let nm = 1.0 / 60.0;
        let wps = vec![
            [47.0, -122.0],
            [47.0 + nm, -122.0],
            [47.0 + 2.0 * nm, -122.0],
        ];
        // Just short of waypoint 2: heading for it (index 1).
        let v = view(
            wps.clone(),
            true,
            Some([47.0 + 0.9 * nm, -122.0]),
            Some(6.0),
            &[],
        );
        assert_eq!(v.next, Some(1));
        // A tenth of a mile at 6 knots: 60 s; to the end 1.1 nm: 660 s.
        assert!((v.next_eta_s.unwrap() - 60.0).abs() < 1.0, "{v:?}");
        assert!((v.final_eta_s.unwrap() - 660.0).abs() < 2.0, "{v:?}");
        // Just past waypoint 2, nearer to it than to 3: heading for 3.
        let v = view(
            wps.clone(),
            true,
            Some([47.0 + 1.1 * nm, -122.0]),
            Some(6.0),
            &[],
        );
        assert_eq!(v.next, Some(2));
        // Stopped: no times.
        let v = view(wps.clone(), true, Some([47.0, -122.0]), Some(0.0), &[]);
        assert_eq!((v.next_eta_s, v.final_eta_s), (None, None));
        // Not following: just the waypoints and legs.
        let v = view(wps, false, Some([47.0, -122.0]), Some(6.0), &[]);
        assert_eq!((v.next, v.legs.len()), (None, 2));
    }

    #[test]
    fn estimates_use_the_planning_speed_until_following() {
        let nm = 1.0 / 60.0;
        let wps = vec![[47.0, -122.0], [47.0 + 10.0 * nm, -122.0]];
        // Not following: 10 nm at 5 knots is 2 hours, at 8 litres an hour 16 litres,
        // whatever the boat is doing now.
        let mut v = view(wps.clone(), false, Some([47.0, -122.0]), Some(9.0), &[]);
        v.set_estimates(5.0, 8.0);
        assert!((v.plan_s.unwrap() - 7200.0).abs() < 5.0, "{v:?}");
        assert!((v.plan_fuel_l.unwrap() - 16.0).abs() < 0.05, "{v:?}");
        // No burn rate: a time but no fuel. One waypoint: nothing.
        let mut v = view(wps.clone(), false, None, None, &[]);
        v.set_estimates(5.0, 0.0);
        assert!(v.plan_s.is_some() && v.plan_fuel_l.is_none());
        let mut v = view(vec![[47.0, -122.0]], false, None, None, &[]);
        v.set_estimates(5.0, 8.0);
        assert_eq!((v.plan_s, v.plan_fuel_l), (None, None));
        // Following: the actual speed (10 nm to go at 10 knots: 1 hour, 8 litres).
        let mut v = view(wps, true, Some([47.0, -122.0]), Some(10.0), &[]);
        v.set_estimates(5.0, 8.0);
        assert_eq!(v.plan_s, None);
        assert!((v.final_fuel_l.unwrap() - 8.0).abs() < 0.05, "{v:?}");
    }

    #[test]
    fn vmg_is_the_speed_towards_the_next_waypoint() {
        let nm = 1.0 / 60.0;
        let wps = vec![[47.0, -122.0], [47.0 + nm, -122.0]];
        // The boat is south of the last waypoint, which is due north.
        let mut v = view(wps, true, Some([47.0 - nm, -122.0]), Some(6.0), &[]);
        v.set_vmg(Some(6.0), Some(0.0));
        assert!((v.vmg_knots.unwrap() - 6.0).abs() < 0.01);
        // 60 degrees off: half the speed; heading away: negative.
        v.set_vmg(Some(6.0), Some(60.0));
        assert!((v.vmg_knots.unwrap() - 3.0).abs() < 0.01);
        v.set_vmg(Some(6.0), Some(180.0));
        assert!((v.vmg_knots.unwrap() + 6.0).abs() < 0.01);
        // No course, or not moving: nothing.
        v.set_vmg(Some(6.0), None);
        assert_eq!(v.vmg_knots, None);
        v.set_vmg(Some(0.0), Some(0.0));
        assert_eq!(v.vmg_knots, None);
    }

    #[test]
    fn a_leave_time_past_is_now() {
        // To the minute, so the shell isn't told of a new time at every look: up when not
        // following (never before now), down when following.
        assert_eq!(leave_unix(None, false, 1030.0), 1080.0);
        assert_eq!(leave_unix(Some(5000.0), false, 1030.0), 5000.0);
        assert_eq!(leave_unix(Some(500.0), false, 1030.0), 1080.0);
        assert_eq!(leave_unix(Some(5000.0), true, 1030.0), 1020.0);
    }

    #[test]
    fn the_trip_has_a_time_at_each_route_point() {
        let nm = 1.0 / 60.0;
        let wps = [
            [47.0, -122.0],
            [47.0 + nm, -122.0],
            [47.0 + 3.0 * nm, -122.0],
        ];
        // From the first route point, 1 nm at 1 kn takes an hour, then 2 nm two more.
        let p = plan(&wps, Some(0), None, 0.0, false, 1.0).unwrap();
        assert!(p.movable);
        assert_eq!(p.arrivals[0], Some(0.0));
        assert!((p.arrivals[1].unwrap() - 3600.0).abs() <= 60.0, "{p:?}");
        assert!((p.arrivals[2].unwrap() - 10800.0).abs() <= 60.0, "{p:?}");
        assert_eq!(p.arrive_unix, p.arrivals[2]);
        assert!((p.along_m[2].unwrap() - 3.0 * 1853.2).abs() < 10.0);
        // The boat a mile south of the second, heading for it: the first has no time.
        let p = plan(&wps, Some(1), Some([47.0, -122.0]), 100_000.0, true, 1.0).unwrap();
        assert!(!p.movable);
        assert_eq!(p.arrivals[0], None);
        assert!((p.arrivals[1].unwrap() - 103_600.0).abs() <= 60.0, "{p:?}");
        // No route, or no speed: no trip.
        assert_eq!(plan(&[], None, None, 0.0, false, 1.0), None);
        assert_eq!(plan(&wps, None, None, 0.0, false, 0.0), None);
    }

    #[test]
    fn the_ghost_waits_for_the_leave_time_then_goes() {
        let nm = 1.0 / 60.0;
        let wps = [[47.0 + nm, -122.0], [47.0 + 2.0 * nm, -122.0]];
        let boat = Some([47.0, -122.0]);
        let waiting = ghost_on_trip(&wps, 0, boat, 1.0, -60.0).unwrap();
        assert_eq!(waiting.phase, GhostPhase::Waiting);
        assert_eq!(waiting.lat, 47.0);
        assert!(
            waiting.deg < 1.0 || waiting.deg > 359.0,
            "towards the route"
        );
        let under = ghost_on_trip(&wps, 0, boat, 1.0, 1800.0).unwrap();
        assert_eq!(under.phase, GhostPhase::Underway);
        assert!((under.lat - (47.0 + 0.5 * nm)).abs() < 0.001);
        let there = ghost_on_trip(&wps, 0, boat, 1.0, 100_000.0).unwrap();
        assert_eq!(there.phase, GhostPhase::Arrived);
        assert_eq!(there.lat, wps[1][0]);
        // With no position, from the first route point.
        let none = ghost_on_trip(&wps, 0, None, 1.0, -1.0).unwrap();
        assert_eq!(none.lat, wps[0][0]);
    }

    #[test]
    fn the_ghost_goes_on_along_the_route_or_the_course() {
        let nm = 1.0 / 60.0;
        let boat = [47.0, -122.0];
        // A mile north, then a mile north again.
        let wps = [[47.0 + nm, -122.0], [47.0 + 2.0 * nm, -122.0]];
        let hour = 3600.0;
        // At the average speed, whatever the boat is doing: 1.5 nm in an hour is half way along
        // the second leg.
        for sog in [None, Some(0.0), Some(9.0)] {
            let g = ghost(&wps, Some(0), boat, sog, None, 1.5, hour).unwrap();
            assert!((g.lat - (47.0 + 1.5 * nm)).abs() < 0.001, "{g:?}");
            assert!(g.deg < 1.0 || g.deg > 359.0);
        }
        // Past the end: it stops there.
        let g = ghost(&wps, Some(0), boat, Some(6.0), None, 50.0, hour).unwrap();
        assert_eq!(g.lat, wps[1][0]);
        // No route: on its course at the average speed, not its own.
        let g = ghost(&[], None, boat, Some(9.0), Some(0.0), 3.0, hour).unwrap();
        assert!((g.lat - (47.0 + 3.0 * nm)).abs() < 0.001, "{g:?}");
        assert_eq!(g.deg, 0.0);
        // Stopped with no route, no course, no average speed, or a time past: none.
        assert_eq!(
            ghost(&[], None, boat, Some(0.0), Some(90.0), 5.0, hour),
            None
        );
        assert_eq!(ghost(&[], None, boat, Some(6.0), None, 5.0, hour), None);
        assert_eq!(ghost(&wps, Some(0), boat, Some(6.0), None, 0.0, hour), None);
        assert_eq!(
            ghost(&wps, Some(0), boat, Some(6.0), None, 5.0, -hour),
            None
        );
    }

    #[test]
    fn beside_a_ship_the_ghost_holds_the_boats_own_course_and_speed() {
        let nm = 1.0 / 60.0;
        let boat = [47.0, -122.0];
        // 6 kn east for 20 minutes: 2 nm east, whatever the route or the average speed.
        let g = on_course(boat, 90.0, 6.0, 1200.0).unwrap();
        let east = (g.lon - boat[1]) * 60.0 * boat[0].to_radians().cos();
        assert!((east - 2.0).abs() < 0.01, "{g:?}");
        assert!((g.lat - boat[0]).abs() < 0.1 * nm, "{g:?}");
        assert_eq!(g.deg, 90.0);
        // A time past or no speed: none.
        assert_eq!(on_course(boat, 90.0, 6.0, -60.0), None);
        assert_eq!(on_course(boat, 90.0, 0.0, 1200.0), None);
    }

    #[test]
    fn the_way_ahead_follows_the_route_and_stops_at_its_end() {
        let nm = 1.0 / 60.0;
        let east = nm / 47.0_f64.to_radians().cos();
        let boat = [47.0, -122.0];
        // Route point 1 a mile east, 2 a mile north of it; at 6 knots, 10 minutes each.
        let wps = [[47.0, -122.0 + east], [47.0 + nm, -122.0 + east]];
        let way = way_ahead(boat, &wps, 0, 6.0, 3600.0);
        assert_eq!(way.len(), 3);
        assert!((way[0].to_s - 600.0).abs() < 2.0 && (way[1].to_s - 1200.0).abs() < 2.0);
        assert_eq!((way[2].velocity, way[2].to_s), ((0.0, 0.0), 3600.0));
        // The ghost: a mile east at 10 minutes, half a mile up the second leg at 15, and at the
        // end, facing north, after it.
        let g = on_way(&way, 600.0).unwrap();
        assert!((g.lon - wps[0][1]).abs() < 1e-4 && (g.lat - 47.0).abs() < 1e-4);
        let g = on_way(&way, 900.0).unwrap();
        assert!((g.lat - (47.0 + nm / 2.0)).abs() < 1e-4 && (g.deg - 0.0).abs() < 0.5);
        let g = on_way(&way, 3000.0).unwrap();
        assert!((g.lat - wps[1][0]).abs() < 1e-4 && g.deg.abs() < 0.5);
        // Only as far as asked; nothing when stopped; from the next route point on.
        assert_eq!(way_ahead(boat, &wps, 0, 6.0, 300.0).len(), 1);
        assert!(way_ahead(boat, &wps, 0, 0.0, 3600.0).is_empty());
        assert_eq!(way_ahead(boat, &wps, 1, 6.0, 3600.0).len(), 2);
        assert_eq!(on_way(&way, -5.0), None);
    }

    #[test]
    fn a_waypoint_with_land_in_the_way_is_passed_over() {
        let nm = 1.0 / 60.0;
        // Waypoint 1 a mile east (across land, say), waypoint 2 two miles north of it.
        let wps = vec![
            [47.0, -122.0 + nm / 0.682],
            [47.0 + 2.0 * nm, -122.0 + nm / 0.682],
        ];
        let boat = [47.0, -122.0];
        assert_eq!(next_waypoint(&wps, boat, &[]), Some(0));
        assert_eq!(next_waypoint(&wps, boat, &[true, false]), Some(1));
        // All in the way: the nearest after all.
        assert_eq!(next_waypoint(&wps, boat, &[true, true]), Some(0));
        // Past the nearest, but land between the boat and the one after: still the nearest.
        let wps = vec![[47.0 + nm, -122.0], [47.0 - nm, -122.0 + nm / 0.682]];
        let boat = [47.0 - 0.1 * nm, -122.0];
        assert_eq!(next_waypoint(&wps, boat, &[]), Some(1));
        assert_eq!(next_waypoint(&wps, boat, &[false, true]), Some(0));
        // What's known is for the route it was worked out for.
        let known = Blocked {
            from: boat,
            waypoints: wps.clone(),
            blocked: vec![true, false],
        };
        assert_eq!(known.for_route(&wps), &[true, false]);
        assert!(known.for_route(&wps[..1]).is_empty());
    }

    #[test]
    fn route_point_values_ours_while_following_a_servers_otherwise() {
        use vessel::BoatValue;
        let value = |vs: &[BoatValue], p: &str| {
            vs.iter()
                .find(|v| v.path == p)
                .map(|v| v.value.as_f64())
                .expect("listed")
        };
        // Not following, nothing sent: listed, empty.
        let mut vs = Vec::new();
        add_values(&mut vs, &RouteView::default(), Some(5.0), Some(10.0));
        assert_eq!(vs.len(), 4);
        assert!(vs.iter().all(|v| v.value.is_null()));
        // A server's bearing of 350°, the boat going 20°: 30° to port.
        let mut vs = vec![BoatValue::worked_out(
            NEXT_BEARING,
            Some(350f64.to_radians()),
            None,
        )];
        add_values(&mut vs, &RouteView::default(), Some(5.0), Some(20.0));
        let a = value(&vs, NEXT_ANGLE).expect("an angle").to_degrees();
        assert!((a + 30.0).abs() < 1e-9, "{a}");
        // Following ours: ours in place of the server's; to starboard is positive.
        let mut rv = view(
            vec![[47.0, -122.0], [47.1, -122.0]],
            true,
            Some([46.9, -122.0]),
            Some(6.0),
            &[],
        );
        rv.set_vmg(Some(6.0), Some(340.0));
        add_values(&mut vs, &rv, Some(6.0), Some(340.0));
        assert_eq!(vs.iter().filter(|v| v.path == NEXT_BEARING).count(), 1);
        let b = value(&vs, NEXT_BEARING).expect("a bearing").to_degrees();
        assert!(b.abs() < 0.1, "{b}");
        let a = value(&vs, NEXT_ANGLE).expect("an angle").to_degrees();
        assert!((a - 20.0).abs() < 0.1, "{a}");
        let d = value(&vs, NEXT_DISTANCE).expect("a distance");
        assert!((d - 11_119.0).abs() < 50.0, "{d}");
        let vmg = value(&vs, NEXT_VMG).expect("a VMG");
        assert!((vmg - 6.0 * 20f64.to_radians().cos() * 1852.0 / 3600.0).abs() < 0.01);
        // Stopped: no angle.
        add_values(&mut vs, &rv, Some(0.0), Some(340.0));
        assert!(value(&vs, NEXT_ANGLE).is_none());
    }

    #[test]
    fn a_sharp_turn_is_not_skipped() {
        // A race course: 1 at the top, 2, 3 at the bottom, 4 back by 1.
        let wps = [
            [47.69456, -122.41448],
            [47.68129, -122.43390],
            [47.66860, -122.43626],
            [47.69411, -122.41331],
        ];
        let mut p = Progress::default();
        // Coming down from 2 towards 3, north of it: heading for 3 (index 2).
        let coming = [47.67343, -122.43819];
        p.update(&wps, true, Some([47.6800, -122.4345]), &[]);
        assert_eq!(p.next(), Some(2));
        p.update(&wps, true, Some(coming), &[]);
        assert_eq!(p.next(), Some(2));
        // Round it, south of it: on to 4.
        p.update(&wps, true, Some([47.6680, -122.4360]), &[]);
        assert_eq!(p.next(), Some(3));
        // And it stays there, even back near 3.
        p.update(&wps, true, Some(coming), &[]);
        assert_eq!(p.next(), Some(3));
        // Following stopped: picked afresh next time.
        p.update(&wps, false, Some(coming), &[]);
        assert_eq!(p.next(), None);
    }

    #[test]
    fn reached_within_fifty_metres() {
        let wps = [[47.0, -122.0], [47.01, -122.0], [47.02, -122.0]];
        let mut p = Progress::default();
        p.update(&wps, true, Some([47.005, -122.0]), &[]);
        assert_eq!(p.next(), Some(1));
        // 30 m short of it, not yet past: reached.
        p.update(&wps, true, Some([47.01 - 30.0 / 111_120.0, -122.0]), &[]);
        assert_eq!(p.next(), Some(2));
    }

    #[test]
    fn the_first_pick_is_looked_at_again_when_the_land_check_comes_in() {
        let wps = [[47.0, -122.0], [47.01, -122.0], [47.02, -122.0]];
        let boat = [46.995, -122.0];
        let mut p = Progress::default();
        // Before the check: the nearest, waypoint 1 (index 0).
        p.update(&wps, true, Some(boat), &[]);
        assert_eq!(p.next(), Some(0));
        // The check says land is in the way to it: on to the next open one.
        p.update(&wps, true, Some(boat), &[true, false, false]);
        assert_eq!(p.next(), Some(1));
        // Checked once: a later answer doesn't move it back.
        p.update(&wps, true, Some(boat), &[false, false, false]);
        assert_eq!(p.next(), Some(1));
    }

    #[test]
    fn an_edit_past_the_next_waypoint_keeps_it() {
        let wps = vec![[47.0, -122.0], [47.01, -122.0], [47.02, -122.0]];
        let mut p = Progress::default();
        p.update(&wps, true, Some([47.005, -122.0]), &[]);
        assert_eq!(p.next(), Some(1));
        // The last waypoint dragged: still heading for the second.
        let mut edited = wps.clone();
        edited[2] = [47.03, -122.01];
        p.update(&edited, true, Some([47.005, -122.0]), &[]);
        assert_eq!(p.next(), Some(1));
    }

    #[test]
    fn two_waypoints_in_one_place_still_move_on() {
        // Waypoints 2 and 3 on top of each other; the boat passes 3 well off it, to the north.
        let wps = [
            [47.0, -122.0],
            [47.01, -122.0],
            [47.01, -122.0],
            [47.02, -122.0],
        ];
        let mut p = Progress::default();
        p.update(&wps, true, Some([47.005, -122.0]), &[]);
        assert_eq!(p.next(), Some(1));
        p.update(&wps, true, Some([47.0101, -121.999]), &[]);
        assert_eq!(p.next(), Some(2));
        // Past the shared place, 75 m off it: on to the last.
        p.update(&wps, true, Some([47.0105, -121.999]), &[]);
        assert_eq!(p.next(), Some(3));
    }
}
