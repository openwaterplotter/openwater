//! The simulated boat and how it moves (docs/04-simulator.md, FR-SIM-001).
//!
//! Dead reckoning on a sphere, using the local flat-earth approximation: fine for the
//! tenths of a second between ticks. The boat isn't set by wind or current (the instruments
//! show them, instruments.rs), so the course over ground is the heading.
//!
//! Steering sets a *target* heading, and the boat turns towards it like a real one: the
//! rate of turn builds up, holds at a maximum, and eases off so the boat settles on the
//! new heading without overshooting.

use serde::Serialize;

/// Furthest from the equator the boat may go. Near the poles a degree of longitude
/// shrinks to nothing and the approximation (and real charts) stop making sense.
pub const MAX_LAT: f64 = 85.0;
pub const MAX_SPEED_KNOTS: f64 = 50.0;

/// Fastest turn, degrees per second: a yacht tacking through 90° takes about 15 s.
pub const MAX_RATE_OF_TURN: f64 = 8.0;
/// How quickly the rate of turn can change, degrees per second per second: the time
/// it takes to put the helm over (and back).
pub const TURN_ACCELERATION: f64 = 4.0;
/// Longest step the model takes at once. `step` splits longer times into these, so a
/// turn traces the same arc however often it is called.
const MAX_STEP_S: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Vessel {
    pub lat: f64,
    pub lon: f64,
    /// Where the bow points now, degrees true, 0 ≤ x < 360.
    pub heading_deg: f64,
    /// Where the helmsman is steering to, degrees true, 0 ≤ x < 360.
    pub target_heading_deg: f64,
    /// Degrees per second, positive = turning to starboard (clockwise).
    pub rate_of_turn_dps: f64,
    pub sog_knots: f64,
}

impl Default for Vessel {
    /// Off Shilshole Bay, Seattle (47° 41.055′ N, 122° 24.601′ W), heading west into
    /// Puget Sound. It's in US waters, so NOAA charts (the first source the app
    /// supports) cover it.
    fn default() -> Self {
        Vessel::steady(47.0 + 41.055 / 60.0, -(122.0 + 24.601 / 60.0), 270.0, 5.0)
    }
}

impl Vessel {
    /// A boat at `lat`/`lon` going steadily (not turning) on `heading_deg`.
    pub fn steady(lat: f64, lon: f64, heading_deg: f64, sog_knots: f64) -> Vessel {
        Vessel {
            lat,
            lon,
            heading_deg,
            target_heading_deg: heading_deg,
            rate_of_turn_dps: 0.0,
            sog_knots,
        }
    }

    /// Move the boat along for `dt_s` seconds: turn towards the target heading, and
    /// move along the heading at the current speed.
    pub fn step(&mut self, dt_s: f64) {
        let mut left = dt_s.max(0.0);
        while left > 0.0 {
            let dt = left.min(MAX_STEP_S);
            self.turn(dt);
            self.advance(dt);
            left -= dt;
        }
    }

    fn turn(&mut self, dt: f64) {
        let error = shortest_turn(self.heading_deg, self.target_heading_deg);
        // The rate we'd like: as fast as allowed, but no faster than lets us slow down
        // in time. Coming to a stop from rate r at acceleration a takes r²/2a degrees,
        // so for `error` degrees to go the rate must stay below √(2·a·error).
        let wanted = (2.0 * TURN_ACCELERATION * error.abs())
            .sqrt()
            .min(MAX_RATE_OF_TURN)
            .copysign(error);
        let max_change = TURN_ACCELERATION * dt;
        self.rate_of_turn_dps += (wanted - self.rate_of_turn_dps).clamp(-max_change, max_change);

        let turn = self.rate_of_turn_dps * dt;
        // This step would reach (or pass) the target: finish the turn exactly on it.
        // By now the rate is small, because `wanted` shrinks as the error does.
        let arriving = turn * error >= 0.0 && turn.abs() >= error.abs();
        if error.abs() < 0.01 || arriving {
            self.heading_deg = self.target_heading_deg;
            self.rate_of_turn_dps = 0.0;
        } else {
            self.heading_deg = (self.heading_deg + turn).rem_euclid(360.0);
        }
    }

    fn advance(&mut self, dt: f64) {
        let distance_nm = self.sog_knots * dt / 3600.0;
        let heading = self.heading_deg.to_radians();
        // One minute of latitude is one nautical mile.
        let dlat = distance_nm * heading.cos() / 60.0;
        let dlon = distance_nm * heading.sin() / (60.0 * self.lat.to_radians().cos());
        self.lat = (self.lat + dlat).clamp(-MAX_LAT, MAX_LAT);
        self.lon = wrap_lon(self.lon + dlon);
    }

    /// Put the boat somewhere else (a click or a drag in the UI; a drag is also how to
    /// simulate a position jump). Heading and any turn in progress carry on.
    pub fn place(&mut self, lat: f64, lon: f64) {
        if lat.is_finite() && lon.is_finite() {
            self.lat = lat.clamp(-MAX_LAT, MAX_LAT);
            self.lon = wrap_lon(lon);
        }
    }

    /// Steer to a new heading (the boat turns there over the next seconds) and/or
    /// change speed (at once, for now).
    pub fn steer(&mut self, heading_deg: Option<f64>, sog_knots: Option<f64>) {
        if let Some(h) = heading_deg
            && h.is_finite()
        {
            self.target_heading_deg = h.rem_euclid(360.0);
        }
        if let Some(s) = sog_knots
            && s.is_finite()
        {
            self.sog_knots = s.clamp(0.0, MAX_SPEED_KNOTS);
        }
    }
}

/// Degrees to turn from `from` to `to` the short way: -180 < x ≤ 180, positive =
/// to starboard.
fn shortest_turn(from: f64, to: f64) -> f64 {
    let d = (to - from).rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// Longitude into -180 ≤ x < 180.
fn wrap_lon(lon: f64) -> f64 {
    (lon + 180.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn one_hour_north_at_six_knots_is_six_minutes_of_latitude() {
        let mut v = Vessel::steady(50.0, -1.0, 0.0, 6.0);
        for _ in 0..36_000 {
            v.step(0.1);
        }
        assert!((v.lat - 50.1).abs() < 1e-6, "{}", v.lat);
        assert!(close(v.lon, -1.0));
    }

    #[test]
    fn going_east_covers_more_longitude_further_north() {
        let mut equator = Vessel::steady(0.0, 0.0, 90.0, 60.0);
        let mut north = Vessel::steady(60.0, 0.0, 90.0, 60.0);
        equator.step(60.0);
        north.step(60.0);
        // 1 nm in a minute: 1/60° at the equator, twice that at 60°N (cos 60° = 0.5).
        assert!((equator.lon - 1.0 / 60.0).abs() < 1e-9);
        assert!((north.lon - 2.0 / 60.0).abs() < 1e-9);
    }

    #[test]
    fn wraps_and_clamps() {
        let mut v = Vessel::steady(0.0, 179.999, 90.0, 50.0);
        v.step(60.0);
        assert!(v.lon < -179.0, "{}", v.lon);

        v.place(91.0, 540.0);
        assert_eq!((v.lat, v.lon), (MAX_LAT, -180.0));
        v.place(f64::NAN, 0.0);
        assert_eq!(v.lat, MAX_LAT);

        v.steer(Some(-90.0), Some(99.0));
        assert_eq!(
            (v.target_heading_deg, v.sog_knots),
            (270.0, MAX_SPEED_KNOTS)
        );
        v.steer(None, Some(-1.0));
        assert_eq!((v.target_heading_deg, v.sog_knots), (270.0, 0.0));
    }

    #[test]
    fn starts_off_shilshole() {
        // As sent in RMC: 4741.0550,N and 12224.6010,W.
        let v = Vessel::default();
        assert!(((v.lat - 47.0) * 60.0 - 41.055).abs() < 1e-9);
        assert!(((-v.lon - 122.0) * 60.0 - 24.601).abs() < 1e-9);
    }

    #[test]
    fn shortest_way_round() {
        assert_eq!(shortest_turn(350.0, 10.0), 20.0);
        assert_eq!(shortest_turn(10.0, 350.0), -20.0);
        assert_eq!(shortest_turn(90.0, 270.0), 180.0);
        assert_eq!(shortest_turn(45.0, 45.0), 0.0);
    }

    /// Steer to `target` and run until the boat settles. Returns how long it took and
    /// the furthest it went past the target.
    fn turn_to(v: &mut Vessel, target: f64) -> (f64, f64) {
        let start = shortest_turn(v.heading_deg, target);
        v.steer(Some(target), None);
        let mut overshoot: f64 = 0.0;
        for tick in 1..=600 {
            v.step(0.1);
            assert!(v.rate_of_turn_dps.abs() <= MAX_RATE_OF_TURN + 1e-9);
            // Past the target = the error has changed sign.
            let error = shortest_turn(v.heading_deg, target);
            if error != 0.0 && error.signum() != start.signum() {
                overshoot = overshoot.max(error.abs());
            }
            if v.heading_deg == target && v.rate_of_turn_dps == 0.0 {
                return (f64::from(tick) * 0.1, overshoot);
            }
        }
        panic!("never settled on {target}: {v:?}");
    }

    #[test]
    fn turns_smoothly_and_settles_without_overshoot() {
        let mut v = Vessel::steady(37.8, -122.4, 270.0, 5.0);
        // 90° to starboard: ramp up, hold 8°/s, ease off.
        let (seconds, overshoot) = turn_to(&mut v, 0.0);
        assert!((10.0..20.0).contains(&seconds), "{seconds} s");
        assert_eq!(overshoot, 0.0);
        // Back to port, through north.
        let (_, overshoot) = turn_to(&mut v, 300.0);
        assert_eq!(overshoot, 0.0);
        // A small correction is quick and gentle.
        let (seconds, overshoot) = turn_to(&mut v, 302.0);
        assert!(seconds < 3.0, "{seconds} s");
        assert_eq!(overshoot, 0.0);
    }

    #[test]
    fn changing_your_mind_mid_turn() {
        let mut v = Vessel::steady(37.8, -122.4, 0.0, 5.0);
        v.steer(Some(90.0), None);
        v.step(5.0);
        assert!(v.rate_of_turn_dps > 0.0);
        // Now the other way: the boat slows its turn, then swings back to port.
        let (_, overshoot) = turn_to(&mut v, 300.0);
        assert_eq!(overshoot, 0.0);
    }

    #[test]
    fn the_boat_follows_an_arc() {
        // Turning while moving: the track bends, so the boat ends up east of where a
        // straight run north would have put it.
        let mut v = Vessel::steady(0.0, 0.0, 0.0, 10.0);
        v.steer(Some(90.0), None);
        v.step(30.0);
        assert_eq!(v.heading_deg, 90.0);
        assert!(v.lon > 0.0 && v.lat > 0.0);
    }
}
