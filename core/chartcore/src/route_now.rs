//! The route as of now, from the core's shared state: the way ahead the close passes follow,
//! the trip and its ghost on the timeline, and the route as shown. route.rs works these out;
//! this reads what they need (the route, where it's followed from, the cruise speed) once.

use settings::keys;

use crate::{Shared, alarms, clock, hazards, route, tracks};

/// While following a route and moving: our boat's way ahead along it, as far as the close passes
/// look (route::way_ahead). Empty otherwise: the close passes hold our course.
pub(crate) fn way_ahead(shared: &Shared, vessel: &vessel::Snapshot) -> Vec<vessel::Stretch> {
    let v = &shared.settings.view.values;
    let following = keys::yes(v, keys::NAV_ROUTE_FOLLOWING);
    let boat = vessel.fresh_position();
    let sog = vessel.fresh_sog();
    let (true, true, Some(boat), Some(sog)) = (following, vessel.moving, boat, sog) else {
        return Vec::new();
    };
    let wps = shared.settings.nav.route.clone();
    let Some(next) = shared.route_progress.next() else {
        return Vec::new();
    };
    route::way_ahead(boat, &wps, next, sog, alarms::AHEAD_S)
}

/// The trip along the route, and the ghost at the time shown.
pub(crate) struct Trip {
    pub(crate) plan: Option<route::RoutePlan>,
    pub(crate) ghost: Option<route::Ghost>,
}

pub(crate) fn route_trip(
    shared: &Shared,
    boat: Option<[f64; 2]>,
    sog: Option<f64>,
    cog: Option<f64>,
) -> Trip {
    // Following: from the boat, on from the next route point. A route not being followed is a
    // plan, wherever the boat is: from route point 1.
    let e = Expect::new(shared, boat, sog, cog);
    // Back in time, where the track being recorded says the boat was (tracks::ghost_at); ahead,
    // where it's expected.
    let ghost = if shared.clock_offset_s < 0.0 {
        shared
            .saved
            .recording
            .as_ref()
            .and_then(|r| tracks::ghost_at(r, e.real + shared.clock_offset_s))
    } else if shared.clock_offset_s == 0.0 {
        None
    } else {
        e.at(e.real + shared.clock_offset_s)
    };
    Trip {
        plan: route::plan(&e.wps, e.next, e.start, e.leave, e.following, e.cruise),
        ghost,
    }
}

/// What working out where the boat is expected needs, read from the state once: the wind along
/// the way asks up to 1,200 times, all while holding the core's lock.
pub(crate) struct Expect {
    wps: Vec<[f64; 2]>,
    cruise: f64,
    next: Option<usize>,
    start: Option<[f64; 2]>,
    boat: Option<[f64; 2]>,
    sog: Option<f64>,
    cog: Option<f64>,
    pub(crate) real: f64,
    leave: f64,
    following: bool,
}

impl Expect {
    pub(crate) fn new(
        shared: &Shared,
        boat: Option<[f64; 2]>,
        sog: Option<f64>,
        cog: Option<f64>,
    ) -> Expect {
        let v = &shared.settings.view.values;
        let cruise = keys::number(v, keys::BOAT_CRUISE_SPEED);
        let following = keys::yes(v, keys::NAV_ROUTE_FOLLOWING);
        let (next, start) = if following {
            (shared.route_progress.next(), boat)
        } else {
            (Some(0), None)
        };
        let real = clock::real_unix();
        Expect {
            wps: shared.settings.nav.route.clone(),
            cruise,
            next,
            start,
            boat,
            sog,
            cog,
            real,
            leave: route::leave_unix(shared.settings.nav.leave, following, real),
            following,
        }
    }

    /// Where the boat is expected at `at` (unix seconds), as the ghost on the timeline is:
    /// along the route from route point 1 at the average speed (following: from the boat, on
    /// from the next route point), else on its course line while it moves. None for a time
    /// past, or when it isn't going anywhere.
    pub(crate) fn at(&self, at: f64) -> Option<route::Ghost> {
        if at <= self.real {
            return None;
        }
        if self.wps.is_empty() {
            return self.boat.and_then(|b| {
                route::ghost(
                    &self.wps,
                    None,
                    b,
                    self.sog,
                    self.cog,
                    self.cruise,
                    at - self.real,
                )
            });
        }
        route::ghost_on_trip(
            &self.wps,
            self.next.unwrap_or(0),
            self.start,
            self.cruise,
            at - self.leave,
        )
    }
}

/// The route as shown: its legs from the boat, the point headed for, VMG, hazards on it and the
/// time and fuel estimates.
pub(crate) fn route_view(
    s: &Shared,
    boat: Option<[f64; 2]>,
    sog: Option<f64>,
    cog: Option<f64>,
) -> route::RouteView {
    let v = &s.settings.view.values;
    let wps = s.settings.nav.route.clone();
    let mut view = route::view_to(
        wps.clone(),
        keys::yes(v, keys::NAV_ROUTE_FOLLOWING),
        boat,
        sog,
        s.route_progress.next(),
    );
    view.set_vmg(sog, cog);
    view.hazards = hazards::on_route(s.settings.nav.hazards.clone(), &wps);
    view.set_estimates(
        keys::number(v, keys::BOAT_CRUISE_SPEED),
        keys::number(v, keys::BOAT_FUEL_PER_HOUR),
    );
    view
}
