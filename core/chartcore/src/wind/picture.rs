//! The wind drawn on a chart: barbs spaced for the zoom, and the speeds as a grid of samples
//! for the colors, both for the box in view at the time shown.

use super::fetch::fill_in_later;
use super::{BarbsView, SpeedsView, choice, models};
use crate::{SharedState, clock, lock};
use std::sync::Arc;
use weather::gfs::{self, Area};
use weather::mosaic::{self, Choice, Kind, Piece};

/// Barbs are about this many pixels apart on the screen.
const BARB_PX: f64 = 60.0;

/// At most this many barbs.
const MOST_BARBS: usize = 1500;

/// GFS's grid, degrees.
const GRID_DEG: f64 = 0.25;

/// The color shading: about this many pixels a sample, at most this many each way, and the
/// value for no forecast there.
const SPEED_PX: f64 = 6.0;

const MOST_SPEEDS: usize = 320;

pub const NO_SPEED: u16 = u16::MAX;

/// The map's edge, north and south.
const MERCATOR_LAT: f64 = 85.051_128_779_806_59;

/// A chart (`view`, docs/10 §10.12) shows wind for this box at this zoom: barbs about 60 pixels
/// apart at the time shown. In the background; ask again as the view or the time moves. While
/// the wind is on the chart, this is also when the view is filled in.
pub fn barbs(
    shared: &SharedState,
    view: &str,
    west: f64,
    south: f64,
    east: f64,
    north: f64,
    zoom: f64,
) {
    let sane = [west, south, east, north, zoom]
        .iter()
        .all(|v| v.is_finite())
        && (0.0..=30.0).contains(&zoom);
    if !sane || east < west || south > north {
        return;
    }
    // Zoomed far out, the box padded past a pole: up to the pole, or such a view has no wind.
    let (south, north) = (south.max(-90.0), north.min(90.0));
    // Wider than the world (zoomed far out, padded): the world, round the view's middle, or
    // such a view has no wind. Longitudes may run past 180 either way.
    let (west, east) = if east - west > 360.0 {
        let mid = (west + east) / 2.0;
        (mid - 180.0, mid + 180.0)
    } else {
        (west, east)
    };
    fill_in_later(shared, [west, south, east, north]);
    let (seq, at, pieces, choice) = {
        let mut s = lock(shared);
        (
            s.weather.barbs.ask(view),
            clock::now_unix(&s),
            Arc::clone(&s.weather.pieces),
            choice(&s),
        )
    };
    let shared = Arc::clone(shared);
    let view = view.to_string();
    tokio::task::spawn_blocking(move || {
        if !lock(&shared).weather.barbs.is_latest(&view, seq) {
            return;
        }
        let box_ = Area {
            west,
            south,
            east,
            north,
        };
        let (json, count, oldest, kinds) = barbs_geojson(&pieces, choice, &box_, zoom, at);
        let speeds = speed_grid(&pieces, choice, &box_, zoom, at);
        let mut s = lock(&shared);
        let (speeds, speed_bytes) = match speeds {
            Some((v, b)) => (Some(v), b),
            None => (None, Vec::new()),
        };
        let answer = BarbsView {
            seq,
            at,
            count,
            speeds,
            json,
            speed_bytes,
        };
        // The forecast shown, on the wind card: the latest answered chart's. Only charts on the
        // screen ask (one hidden clears its question), so it's the one in use, not a hidden
        // Chart page's behind a dashboard.
        if s.weather.barbs.answer(&view, seq, answer) {
            s.weather.shown_in = view;
            let v = &mut s.weather.view;
            v.shown_made_unix = oldest.map(|r| r as f64);
            v.newer_likely = oldest.is_some_and(|r| r < gfs::likely_out(clock::real_unix()));
            v.shown_models = models(&kinds);
        }
    });
}

/// Where barbs go so they're about [`BARB_PX`] apart at `zoom`: zoomed out, every `stride`th
/// grid point; zoomed in past the points (barbs at every zoom), `divide` barbs to each grid
/// step along a row and down a column, interpolated between (the map stretches rows apart away
/// from the equator, by 1 / cos(latitude) at `lat`). Powers of two, so zooming in and out adds
/// or drops every other barb and those left stay put.
fn lattice(dlon: f64, dlat: f64, lat: f64, zoom: f64) -> (usize, (usize, usize)) {
    // MapLibre's world is 512 pixels wide at zoom 0.
    let per_deg = 512.0 * 2f64.powf(zoom) / 360.0;
    let across = dlon.abs() * per_deg;
    let down = dlat.abs() * per_deg / lat.to_radians().cos().max(0.05);
    let mut stride = 1usize;
    while (stride as f64) * across.min(down) < BARB_PX && stride < 1024 {
        stride *= 2;
    }
    let divide = |px: f64| {
        let mut d = 1usize;
        while px / ((d * 2) as f64) >= BARB_PX && d < 4096 {
            d *= 2;
        }
        d
    };
    (stride, (divide(across), divide(down)))
}

/// The barbs as GeoJSON points: `from` (degrees, where the wind comes from), `kn`, `b` (the
/// speed the barb draws, to the nearest 5 knots; 0 is calm), `gust` (knots, if known), and `s`
/// (south of the equator: feathers on the other side). With how many, and the oldest run
/// among them.
fn barbs_geojson(
    pieces: &[Piece],
    choice: Choice,
    box_: &Area,
    zoom: f64,
    at: f64,
) -> (String, usize, Option<i64>, Vec<Kind>) {
    let mid = (box_.south + box_.north) / 2.0;
    let (step_lat, step_lon) = match lattice(GRID_DEG, GRID_DEG, mid, zoom) {
        (1, (di, dj)) => (GRID_DEG / dj as f64, GRID_DEG / di as f64),
        (stride, _) => (GRID_DEG * stride as f64, GRID_DEG * stride as f64),
    };
    let (barbs, oldest, kinds) =
        mosaic::barbs(pieces, choice, at, box_, step_lat, step_lon, MOST_BARBS);
    let features: Vec<serde_json::Value> = barbs
        .iter()
        .map(|b| {
            let kn = b.wind.kn();
            serde_json::json!({
                "type": "Feature",
                "geometry": { "type": "Point", "coordinates": [b.lon, b.lat] },
                "properties": {
                    "from": b.wind.from_deg().round(),
                    "kn": (kn * 10.0).round() / 10.0,
                    "b": barb_kn(kn),
                    "gust": b.wind.gust_kn().map(|g| g.round()),
                    "s": b.lat < 0.0,
                },
            })
        })
        .collect();
    let count = features.len();
    (
        serde_json::json!({ "type": "FeatureCollection", "features": features }).to_string(),
        count,
        oldest,
        kinds,
    )
}

/// The map's y for a latitude (Web Mercator, in radians of longitude), from 85 S to 85 N.
fn mercator_y(lat: f64) -> f64 {
    let lat = lat.clamp(-MERCATOR_LAT, MERCATOR_LAT).to_radians();
    (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln()
}

/// And back.
fn mercator_lat(y: f64) -> f64 {
    (2.0 * y.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees()
}

/// The speed over a box at time `t`, about [`SPEED_PX`] pixels a sample at `zoom` (at most
/// [`MOST_SPEEDS`] each way; the forecast is smooth between its grid points, so the map
/// stretching the samples between shows the same). None when the box is nonsense or holds no
/// wind at all.
fn speed_grid(
    pieces: &[Piece],
    choice: Choice,
    box_: &Area,
    zoom: f64,
    t: f64,
) -> Option<(SpeedsView, Vec<u8>)> {
    let wide = box_.east - box_.west;
    let (south, north) = (box_.south.max(-MERCATOR_LAT), box_.north.min(MERCATOR_LAT));
    if pieces.is_empty() || !(wide > 0.0 && wide <= 360.0) || south >= north {
        return None;
    }
    // MapLibre's world is 512 pixels wide at zoom 0, 2 pi in Mercator y.
    let world_px = 512.0 * 2f64.powf(zoom);
    let (y_south, y_north) = (mercator_y(south), mercator_y(north));
    let across_px = wide / 360.0 * world_px;
    let down_px = (y_north - y_south) / std::f64::consts::TAU * world_px;
    let count = |px: f64| ((px / SPEED_PX).ceil() as usize).clamp(2, MOST_SPEEDS);
    let (cols, rows) = (count(across_px), count(down_px));
    let mut bytes = Vec::with_capacity(cols * rows * 2);
    let mut any = false;
    for r in 0..rows {
        // Samples at the middle of their cells, so the picture's edges are the box's.
        let y = y_north - (r as f64 + 0.5) / rows as f64 * (y_north - y_south);
        let lat = mercator_lat(y);
        for c in 0..cols {
            let lon = box_.west + (c as f64 + 0.5) / cols as f64 * wide;
            let lon = (lon + 180.0).rem_euclid(360.0) - 180.0;
            let b = match mosaic::wind_from(pieces, choice, lat, lon, t) {
                Some((w, _, _)) if w.kn().is_finite() => {
                    any = true;
                    (w.kn() * 100.0).round().clamp(0.0, f64::from(NO_SPEED - 1)) as u16
                }
                _ => NO_SPEED,
            };
            bytes.extend_from_slice(&b.to_le_bytes());
        }
    }
    any.then_some((
        SpeedsView {
            cols,
            rows,
            west: box_.west,
            south,
            east: box_.east,
            north,
        },
        bytes,
    ))
}

/// The speed a barb shows: to the nearest 5 knots, calm under 3, at most 100 (two pennants).
fn barb_kn(kn: f64) -> u32 {
    if kn < 3.0 {
        0
    } else {
        (((kn / 5.0).round() * 5.0) as u32).clamp(5, 100)
    }
}

/// No barbs are showing in `view`.
pub fn barbs_clear(shared: &SharedState, view: &str) {
    let mut s = lock(shared);
    s.weather.barbs.clear(view);
    s.weather.forget_shown(view);
}

#[cfg(test)]
mod tests {
    use super::super::store::summary;
    use super::*;
    const PACIFIC: &[u8] =
        include_bytes!("../../../weather/testdata/gfs-2026110912-f120-pacific.grb2");

    #[test]
    fn barbs_round_to_five_knots() {
        assert_eq!(barb_kn(0.0), 0);
        assert_eq!(barb_kn(2.9), 0);
        assert_eq!(barb_kn(3.0), 5);
        assert_eq!(barb_kn(12.4), 10);
        assert_eq!(barb_kn(12.6), 15);
        assert_eq!(barb_kn(64.0), 65);
        assert_eq!(barb_kn(180.0), 100);
    }

    #[test]
    fn barbs_spread_out_as_the_map_zooms_out() {
        // 0.25 degree points at the equator: about 45 px apart at zoom 7, so every other one.
        let at_equator = |zoom| lattice(0.25, -0.25, 0.0, zoom);
        assert_eq!(at_equator(7.0), (2, (1, 1)));
        assert_eq!(at_equator(8.0), (1, (1, 1)));
        assert_eq!(at_equator(9.0), (1, (2, 2)));
        assert_eq!(at_equator(3.0), (32, (1, 1)));
        assert!(at_equator(-50.0).0 <= 1024);
        // Zoomed in, barbs between the points: about 364 px apart at zoom 10, so 4 to a step
        // (91 px); at zoom 14, 64 to a step.
        assert_eq!(at_equator(10.0), (1, (4, 4)));
        assert_eq!(at_equator(14.0), (1, (64, 64)));
        assert!(at_equator(40.0).1.0 <= 4096);
        // At Seattle the rows are half as far apart again on the map: more barbs down a column
        // (67 px apart) than along a row (91).
        assert_eq!(lattice(0.25, 0.25, 47.6, 10.0), (1, (4, 8)));
        // Near the pole the stretch is capped.
        assert!(lattice(0.25, 0.25, 90.0, 10.0).1.1 <= 4096);
    }

    #[test]
    fn barbs_for_a_view() {
        let f = weather::read(PACIFIC).unwrap();
        let first = f.first_unix();
        let pieces = [Piece {
            run_unix: f.ref_unix as i64,
            kind: Kind::Gfs,
            forecast: f,
        }];
        let view = Area {
            west: -130.0,
            south: 45.0,
            east: -120.0,
            north: 50.0,
        };
        let (json, count, oldest, kinds) = barbs_geojson(&pieces, Choice::Best, &view, 6.0, first);
        assert_eq!(kinds, [Kind::Gfs]);
        assert!(count > 10, "{count}");
        assert_eq!(oldest, Some(pieces[0].run_unix));
        let g: serde_json::Value = serde_json::from_str(&json).unwrap();
        let p = &g["features"][0]["properties"];
        for key in ["from", "kn", "b", "gust", "s"] {
            assert!(p.get(key).is_some(), "{key}");
        }
        // Another time: none.
        assert_eq!(barbs_geojson(&pieces, Choice::Best, &view, 6.0, 0.0).1, 0);
        let a = summary(&pieces, first).unwrap();
        assert_eq!(a.source, "GFS");
        assert_eq!(a.times, [first]);
        assert_eq!(a.pieces, 1);
        assert!(summary(&[], 0.0).is_none());
    }

    #[test]
    fn speeds_for_a_view() {
        for lat in [-80.0, -45.0, 0.0, 12.5, 60.0] {
            assert!((mercator_lat(mercator_y(lat)) - lat).abs() < 1e-9, "{lat}");
        }
        let f = weather::read(PACIFIC).unwrap();
        let first = f.first_unix();
        let pieces = [Piece {
            run_unix: f.ref_unix as i64,
            kind: Kind::Gfs,
            forecast: f,
        }];
        let view = Area {
            west: -130.0,
            south: 45.0,
            east: -120.0,
            north: 50.0,
        };
        let (v, bytes) = speed_grid(&pieces, Choice::Best, &view, 6.0, first).unwrap();
        assert_eq!(bytes.len(), v.cols * v.rows * 2);
        // 10 degrees at zoom 6 is about 910 px: 6 px a sample, so all 152 columns.
        assert_eq!(v.cols, 152);
        assert!(v.rows > 2 && v.rows <= MOST_SPEEDS);
        assert_eq!(
            (v.west, v.east, v.south, v.north),
            (-130.0, -120.0, 45.0, 50.0)
        );
        // A sample in the middle is the wind there, in hundredths of a knot.
        let (r, c) = (v.rows / 2, v.cols / 2);
        let y_n = mercator_y(v.north);
        let y = y_n - (r as f64 + 0.5) / v.rows as f64 * (y_n - mercator_y(v.south));
        let lon = v.west + (c as f64 + 0.5) / v.cols as f64 * (v.east - v.west);
        let (w, _) = mosaic::wind_at(&pieces, mercator_lat(y), lon, first).unwrap();
        let k = (r * v.cols + c) * 2;
        assert_eq!(
            u16::from_le_bytes([bytes[k], bytes[k + 1]]),
            (w.kn() * 100.0).round() as u16
        );
        // Zoomed far in, still at most so many samples each way.
        let (v, _) = speed_grid(&pieces, Choice::Best, &view, 14.0, first).unwrap();
        assert_eq!((v.cols, v.rows), (MOST_SPEEDS, MOST_SPEEDS));
        // Another time, no pieces, or a box inside out: none.
        assert!(speed_grid(&pieces, Choice::Best, &view, 6.0, 0.0).is_none());
        assert!(speed_grid(&[], Choice::Best, &view, 6.0, first).is_none());
        let inside_out = Area {
            west: -120.0,
            east: -130.0,
            ..view
        };
        assert!(speed_grid(&pieces, Choice::Best, &inside_out, 6.0, first).is_none());
    }
}
