//! The sun and moon where the boat is, at the Clock's time (docs/10 §10.7: calculated, so it
//! follows the timeline), for the dashboard's sun and moon tiles.
//!
//! The state carries every sunrise, sunset, twilight, moonrise and moonset within a day and a bit
//! either side of that time, so a screen picks "today's" by its own clock and time zone; and the
//! moon's phase with the next full and new moon. Worked out again only when the minute or the
//! boat's place (to about a kilometre) changes: the core looks four times a second.

use serde::Serialize;

/// How far either side of the time shown the events go: a local day around it, wherever the
/// time zone puts its midnight, and a little more.
const WINDOW_S: f64 = 26.0 * 3600.0;
/// The sun's height through that window, this often (the sun path and day-and-night tiles):
/// smooth enough to draw, a few hundred numbers.
const PATH_STEP_S: f64 = 15.0 * 60.0;

/// An event's name in the state the shells read.
fn kind_name(kind: astro::Kind) -> &'static str {
    use astro::Kind as K;
    match kind {
        K::Sunrise => "sunrise",
        K::Sunset => "sunset",
        K::CivilDawn => "civil_dawn",
        K::CivilDusk => "civil_dusk",
        K::NauticalDawn => "nautical_dawn",
        K::NauticalDusk => "nautical_dusk",
        K::Moonrise => "moonrise",
        K::Moonset => "moonset",
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub kind: &'static str,
    pub unix: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MoonView {
    /// The share of its face lit, 0 to 1.
    pub illumination: f64,
    /// Where it is in its month: 0 new, 0.25 first quarter, 0.5 full, 0.75 last quarter.
    pub age: f64,
    pub waxing: bool,
    pub next_full: Option<f64>,
    pub next_new: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkyView {
    /// The time it's for (the Clock's), unix seconds, and where.
    pub at: f64,
    pub lat: f64,
    pub lon: f64,
    /// The sun's height now: above 0 it's up; with no sunrise or sunset in the events, this says
    /// whether it stays up (midnight sun) or down (polar night).
    pub sun_altitude_deg: f64,
    pub events: Vec<Event>,
    /// The sun's height in degrees every [`PATH_STEP_S`] from `sun_path_from` (unix seconds,
    /// on a whole quarter hour), across the same window as `events`: for drawing its path and
    /// the day's light and dark. Tenths of a degree.
    pub sun_path_from: f64,
    pub sun_path_step_s: f64,
    pub sun_path: Vec<f64>,
    pub moon: MoonView,
    /// The time zone where the boat is, e.g. "America/Los_Angeles", "Etc/GMT+8" at sea (tz):
    /// for a clock on the boat's time. Zones keeping the same time from now on share one name,
    /// which may be a faraway place: show its offset, not its name.
    pub zone: String,
}

#[derive(Debug, Default)]
pub struct Cache {
    key: Option<(i64, i64, i64)>,
    view: Option<SkyView>,
    /// What the state shows: the last look's, none without a position.
    shown: Option<SkyView>,
}

impl Cache {
    /// Looks at the sky at `at` over `boat` ([lat, lon]), worked out again only when the minute
    /// or the place (to a hundredth of a degree) changes. On the core's timer (`lib.rs` `advance`).
    pub fn update(&mut self, at: f64, boat: Option<[f64; 2]>) {
        self.shown = self.look(at, boat);
    }

    /// The sky as last looked at.
    pub fn shown(&self) -> Option<SkyView> {
        self.shown.clone()
    }

    fn look(&mut self, at: f64, boat: Option<[f64; 2]>) -> Option<SkyView> {
        let [lat, lon] = boat?;
        // `as` saturates (NaN becomes 0): never a panic.
        let key = (
            (at / 60.0).floor() as i64,
            (lat * 100.0).round() as i64,
            (lon * 100.0).round() as i64,
        );
        if self.key != Some(key) {
            self.key = Some(key);
            self.view = Some(work_out(at, lat, lon));
        }
        self.view.clone()
    }
}

fn work_out(at: f64, lat: f64, lon: f64) -> SkyView {
    let p = astro::phase(at);
    let from = ((at - WINDOW_S) / PATH_STEP_S).floor() * PATH_STEP_S;
    let samples = (2.0 * WINDOW_S / PATH_STEP_S).ceil() as usize + 1;
    let sun_path = (0..samples)
        .map(|i| {
            let t = from + i as f64 * PATH_STEP_S;
            (astro::sun_altitude(t, lat, lon) * 10.0).round() / 10.0
        })
        .collect();
    SkyView {
        at,
        lat,
        lon,
        sun_altitude_deg: astro::sun_altitude(at, lat, lon),
        events: astro::events(at - WINDOW_S, at + WINDOW_S, lat, lon)
            .into_iter()
            .map(|e| Event {
                kind: kind_name(e.kind),
                unix: e.unix,
            })
            .collect(),
        sun_path_from: from,
        sun_path_step_s: PATH_STEP_S,
        sun_path,
        moon: MoonView {
            illumination: p.illumination,
            age: p.age,
            waxing: p.waxing,
            next_full: astro::next_phase(at, 180.0),
            next_new: astro::next_phase(at, 0.0),
        },
        zone: tz::zone_at(lat, lon),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked_out_once_a_minute_per_place_and_none_without_a_position() {
        let mut c = Cache::default();
        assert!(c.look(1_782_000_000.0, None).is_none());
        let a = c.look(1_782_000_000.0, Some([47.61, -122.33])).unwrap();
        assert!(a.events.iter().any(|e| e.kind == "sunrise"));
        assert!(a.events.iter().any(|e| e.kind == "sunset"));
        assert!(a.moon.next_full.is_some() && a.moon.next_new.is_some());
        assert_eq!(a.zone, "America/Los_Angeles");
        // The same minute, a few metres on: the same answer.
        let b = c.look(1_782_000_030.0, Some([47.6101, -122.3301])).unwrap();
        assert_eq!(a.at, b.at);
        // Events from a day before to a day after.
        assert!(a.events.iter().all(|e| (e.unix - a.at).abs() <= WINDOW_S));
        // The sun's height across the same window, up by day and down by night: at each sunrise
        // and sunset it crosses the horizon.
        assert!(a.sun_path_from <= a.at - WINDOW_S && a.sun_path.len() > 200);
        let height_at = |t: f64| {
            let i = ((t - a.sun_path_from) / a.sun_path_step_s).round() as usize;
            a.sun_path[i]
        };
        for e in a
            .events
            .iter()
            .filter(|e| e.kind == "sunrise" || e.kind == "sunset")
        {
            assert!(
                height_at(e.unix).abs() < 4.0,
                "{} {}",
                e.kind,
                height_at(e.unix)
            );
        }
        // Midsummer in Seattle: high by day, never more than about 19° down at night.
        assert!(a.sun_path.iter().any(|h| *h > 60.0) && a.sun_path.iter().any(|h| *h < -10.0));
    }
}
