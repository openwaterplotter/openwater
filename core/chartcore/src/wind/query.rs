//! The wind at one spot, and along the way the boat is expected to go.

use super::{AlongView, Place, WindView, choice};
use crate::{SharedState, clock, lock, route, route_now};
use std::sync::Arc;
use std::time::Instant;
use weather::mosaic::{self, Choice, Piece};

/// The wind along the way: every this many seconds, at most this many (100 hours). Every 5
/// minutes: every half hour, the timeline's band would change color well after the ghost boat
/// crossed into other wind on the chart.
pub const ALONG_STEP_S: f64 = 300.0;

pub const ALONG_MOST: usize = 1200;

/// The wind at a spot at the time shown (or at `at`: a route point's arrival), for the tap
/// panel; none outside the forecast.
pub fn wind_at(shared: &SharedState, lat: f64, lon: f64, at: Option<f64>) {
    let mut s = lock(shared);
    let at = at
        .filter(|a| a.is_finite())
        .unwrap_or_else(|| clock::now_unix(&s));
    s.weather.wind_asked += 1;
    let seq = s.weather.wind_asked;
    let choice = choice(&s);
    s.weather.wind =
        mosaic::wind_from(&s.weather.pieces, choice, lat, lon, at).map(|(w, run, kind)| WindView {
            seq,
            lat,
            lon,
            at,
            kn: (w.kn() * 10.0).round() / 10.0,
            from_deg: w.from_deg().round(),
            gust_kn: w.gust_kn().map(|g| (g * 10.0).round() / 10.0),
            made_unix: run as f64,
            model: kind.model().to_string(),
            resolution: kind.resolution().to_string(),
        });
}

/// The wind at each place and time, in the background: `[{t, kn, from, gust, heading}]`,
/// those with no forecast left out.
pub fn along(shared: &SharedState, places: Vec<Place>) {
    let (seq, pieces, choice) = {
        let mut s = lock(shared);
        s.weather.along_asked += 1;
        (
            s.weather.along_asked,
            Arc::clone(&s.weather.pieces),
            choice(&s),
        )
    };
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let samples = along_samples(&pieces, choice, &places);
        let count = samples.len();
        let json = serde_json::Value::Array(samples).to_string();
        let mut s = lock(&shared);
        if s.weather.along_asked == seq {
            s.weather.along_json = json;
            s.weather.along = Some(AlongView { seq, count });
        }
    });
}

fn along_samples(pieces: &[Piece], choice: Choice, places: &[Place]) -> Vec<serde_json::Value> {
    places
        .iter()
        .filter_map(|p| {
            let (w, _, _) = mosaic::wind_from(pieces, choice, p.lat, p.lon, p.at)?;
            Some(serde_json::json!({
                "t": p.at,
                "kn": (w.kn() * 10.0).round() / 10.0,
                "from": w.from_deg().round(),
                "gust": w.gust_kn().map(|g| (g * 10.0).round() / 10.0),
                "heading": p.heading.map(f64::round),
            }))
        })
        .collect()
}

/// Nothing is showing the wind at a spot.
pub fn wind_clear(shared: &SharedState) {
    let mut s = lock(shared);
    s.weather.wind_asked += 1;
    s.weather.wind = None;
}

/// The places and times for the wind along the way (`Command::WindAlong`): every 5 minutes
/// from now to the end of the forecast kept, where the boat is expected then, or at the boat,
/// or at the map's middle.
pub(crate) fn wind_along(shared: &SharedState, lat: f64, lon: f64) {
    let places = {
        let s = lock(shared);
        let vessel = s.vessel.snapshot(Instant::now());
        let s = &*s;
        let boat = vessel.fresh_position();
        let sog = vessel.fresh_sog();
        let cog = vessel.fresh_cog();
        let last = s.weather.view.forecast.as_ref().map(|f| f.last_unix);
        (route_now::Expect::new(s, boat, sog, cog), boat, last)
    };
    // The places worked out with the lock let go.
    let (expect, boat, last) = places;
    along(shared, along_places(&expect, boat, last, lat, lon));
}

/// Every [`ALONG_STEP_S`] from now to `last` (the forecast's end), at most [`ALONG_MOST`]: where
/// `expect` has the boat then, or at `boat`, or at `lat`, `lon`. None without a forecast.
fn along_places(
    expect: &route_now::Expect,
    boat: Option<[f64; 2]>,
    last: Option<f64>,
    lat: f64,
    lon: f64,
) -> Vec<Place> {
    let real = expect.real;
    let mut out = Vec::new();
    let Some(last) = last.filter(|_| lat.is_finite() && lon.is_finite()) else {
        return out;
    };
    let mut t = (real / ALONG_STEP_S).floor() * ALONG_STEP_S;
    while t <= last && out.len() < ALONG_MOST {
        let place = match expect.at(t.max(real + 1.0)) {
            // Past the last route point: done. The wind at the end, on and on, says
            // nothing anyone could make out.
            Some(g) if matches!(g.phase, route::GhostPhase::Arrived) => break,
            Some(g) => (g.lat, g.lon, Some(g.deg)),
            None => match boat {
                Some(b) => (b[0], b[1], None),
                None => (lat, lon, None),
            },
        };
        out.push(Place {
            at: t,
            lat: place.0,
            lon: place.1,
            heading: place.2,
        });
        t += ALONG_STEP_S;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Six hours of forecast, no route and no boat: a place every 5 minutes at the map's
    /// middle; none without a forecast or a real middle; never more than 100 hours' worth.
    #[test]
    fn places_along_the_way_step_and_stop() {
        let shared = crate::Shared::default();
        let expect = route_now::Expect::new(&shared, None, None, None);
        let now = expect.real;
        let six_hours = along_places(&expect, None, Some(now + 6.0 * 3600.0), 47.6, -122.4);
        assert!((72..=73).contains(&six_hours.len()), "{}", six_hours.len());
        assert!(
            six_hours
                .windows(2)
                .all(|w| w[1].at - w[0].at == ALONG_STEP_S)
        );
        assert!(
            six_hours
                .iter()
                .all(|p| (p.lat, p.lon, p.heading) == (47.6, -122.4, None))
        );
        assert!(along_places(&expect, None, None, 47.6, -122.4).is_empty());
        assert!(along_places(&expect, None, Some(now + 3600.0), f64::NAN, 0.0).is_empty());
        let years = along_places(&expect, None, Some(now + 1e9), 47.6, -122.4);
        assert_eq!(years.len(), ALONG_MOST);
        // At the boat, when there is one.
        let at_boat = along_places(&expect, Some([10.0, 20.0]), Some(now + 600.0), 47.6, -122.4);
        assert!(at_boat.iter().all(|p| (p.lat, p.lon) == (10.0, 20.0)));
    }

    /// Along a route the places follow it, heading as it goes, and stop at its end.
    #[test]
    fn places_along_a_route_end_with_it() {
        let mut shared = crate::Shared::default();
        // About 6 nm due north.
        shared.settings.nav.route = vec![[47.6, -122.4], [47.7, -122.4]];
        let expect = route_now::Expect::new(&shared, None, None, None);
        let places = along_places(&expect, None, Some(expect.real + 1e6), 0.0, 0.0);
        assert!(!places.is_empty() && places.len() < 100, "{}", places.len());
        assert!(
            places
                .iter()
                .all(|p| p.heading.is_some_and(|h| h.abs() < 1.0 || h > 359.0))
        );
        assert!(places.windows(2).all(|w| w[1].lat >= w[0].lat));
        assert!(places.last().is_some_and(|p| p.lat <= 47.7));
    }
    use weather::mosaic::Kind;
    const PACIFIC: &[u8] =
        include_bytes!("../../../weather/testdata/gfs-2026110912-f120-pacific.grb2");

    #[test]
    fn the_wind_along_the_way() {
        let f = weather::read(PACIFIC).unwrap();
        let first = f.first_unix();
        let pieces = [Piece {
            run_unix: f.ref_unix as i64,
            kind: Kind::Gfs,
            forecast: f,
        }];
        let place = |at, lat| Place {
            at,
            lat,
            lon: -125.0,
            heading: Some(90.0),
        };
        // In the forecast's area and time: a sample each; outside it, none.
        let out = along_samples(
            &pieces,
            Choice::Best,
            &[place(first, 47.0), place(first, 10.0), place(0.0, 47.0)],
        );
        assert_eq!(out.len(), 1);
        let (w, _) = mosaic::wind_at(&pieces, 47.0, -125.0, first).unwrap();
        assert_eq!(out[0]["kn"], (w.kn() * 10.0).round() / 10.0);
        assert_eq!(out[0]["heading"], 90.0);
        assert_eq!(out[0]["t"], first);
    }
}
