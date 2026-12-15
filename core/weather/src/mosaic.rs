//! Several forecasts kept together, as pieces (ADR-0010 §3): download only what's missing from
//! the view, and a new run only for what's ahead; delete a piece only when its forecast is over
//! or newer ones replace it.
//!
//! A piece is one download: a box on whole degrees, from one run. Where pieces overlap, the
//! newest run wins. What a view needs is worked out on whole-degree squares ("cells"): those
//! the newest run doesn't cover yet are missing, and one box around them is downloaded.

use crate::forecast::Barb;
use crate::gfs::Area;
use crate::{Forecast, Wind};

/// One download kept: its run (unix seconds) and its forecast.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub run_unix: i64,
    /// Which forecast it is: known when it's downloaded, not guessed from its grid.
    pub kind: Kind,
    pub forecast: Forecast,
}

/// Which forecast a piece is from: GFS's overview (1 degree), GFS's detail (0.25), or HRRR's
/// (3 km, Lambert). Kept apart: each is filled, and replaced, only by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    GfsOverview,
    Gfs,
    Hrrr,
}

impl Kind {
    /// Its name, as the model's own: the names sailors know from other apps.
    pub fn model(self) -> &'static str {
        match self {
            Kind::GfsOverview | Kind::Gfs => "GFS",
            Kind::Hrrr => "HRRR",
        }
    }

    /// How far apart its points are, roughly, in plain words: said where the wind is read, so a
    /// value from the 1 degree overview isn't taken for detail.
    pub fn resolution(self) -> &'static str {
        match self {
            Kind::GfsOverview => "100 km",
            Kind::Gfs => "25 km",
            Kind::Hrrr => "3 km",
        }
    }
}

/// Which forecasts the sailor wants drawn ("map.wind_model"): the best there is at each place
/// and time, or one model alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Best,
    Gfs,
    Hrrr,
}

impl Choice {
    /// Whether a piece of this kind may be drawn.
    pub fn allows(self, kind: Kind) -> bool {
        match self {
            Choice::Best => true,
            Choice::Gfs => kind != Kind::Hrrr,
            Choice::Hrrr => kind == Kind::Hrrr,
        }
    }
}

impl From<crate::gfs::Res> for Kind {
    fn from(res: crate::gfs::Res) -> Kind {
        match res {
            crate::gfs::Res::Whole => Kind::GfsOverview,
            crate::gfs::Res::Quarter => Kind::Gfs,
            crate::gfs::Res::Hrrr => Kind::Hrrr,
        }
    }
}

impl Kind {
    /// The kind a forecast's grid suggests, for one kept before its kind was (the single
    /// forecast file of before November 2026): HRRR's grid is Lambert, GFS's overview 1 degree.
    pub fn guess(grid: &crate::Grid) -> Kind {
        match grid.shape {
            crate::Shape::Lambert(_) => Kind::Hrrr,
            crate::Shape::LatLon { dlat, .. } if dlat.abs() > 0.5 => Kind::GfsOverview,
            crate::Shape::LatLon { .. } => Kind::Gfs,
        }
    }
}

impl Piece {
    /// From the overview's coarse grid (1 degree), not the detail's (0.25; gfs::Res).
    pub fn coarse(&self) -> bool {
        self.kind == Kind::GfsOverview
    }

    /// Where it covers: west, south, east, north (west > east across the date line). For a
    /// Lambert grid, the largest box inside it.
    pub fn area(&self) -> Area {
        let g = &self.forecast.grid;
        let (west, south, east, north) = g.inner_box();
        if g.global() {
            return Area {
                west: -180.0,
                south,
                east: 180.0,
                north,
            };
        }
        Area {
            west: norm(west),
            south,
            east: norm(east),
            north,
        }
    }
}

/// A longitude from -180 to 180.
fn norm(lon: f64) -> f64 {
    (lon + 180.0).rem_euclid(360.0) - 180.0
}

/// Degrees east from `west` to `lon`, 0 to 360.
fn east_of(west: f64, lon: f64) -> f64 {
    (lon - west).rem_euclid(360.0)
}

/// The width of an area, eastwards.
fn width(a: &Area) -> f64 {
    let w = east_of(a.west, a.east);
    if w == 0.0 && a.west != a.east {
        360.0
    } else {
        w
    }
}

/// Whether an area holds a cell (its south-west corner) whole.
fn holds(a: &Area, lat: i32, lon: i32) -> bool {
    const EPS: f64 = 1e-6;
    let (s, n) = (f64::from(lat), f64::from(lat) + 1.0);
    let from = east_of(a.west, f64::from(lon));
    // A cell just west of the area wraps round to ~360: not in it.
    let from = if from > 360.0 - EPS {
        from - 360.0
    } else {
        from
    };
    s >= a.south - EPS && n <= a.north + EPS && from >= -EPS && from + 1.0 <= width(a) + EPS
}

/// The area to fill for a view: as [`Area::around`] (padded, 4 to 40 degrees), out to whole
/// degrees.
pub fn view_area(west: f64, south: f64, east: f64, north: f64) -> Option<Area> {
    let a = Area::around(west, south, east, north)?;
    Some(Area {
        west: norm(a.west.floor()),
        south: a.south.floor().max(-90.0),
        east: norm(a.east.ceil()),
        north: a.north.ceil().min(90.0),
    })
}

/// The whole-degree cells of an area, by their south-west corners.
pub fn cells(a: &Area) -> Vec<(i32, i32)> {
    let wide = width(a).round() as i32;
    let (s, n) = (a.south.floor() as i32, a.north.ceil() as i32);
    let w = a.west.floor() as i32;
    let mut out = Vec::new();
    for lat in s..n {
        for k in 0..wide {
            out.push((lat, (w + k + 180).rem_euclid(360) - 180));
        }
    }
    out
}

/// The area an overview covers for a view: the view padded by half each way, out to whole
/// degrees, up to the whole world.
pub fn overview_area(west: f64, south: f64, east: f64, north: f64) -> Option<Area> {
    let finite = [west, south, east, north].iter().all(|v| v.is_finite());
    if !finite || south > north {
        return None;
    }
    let wide = (east - west).rem_euclid(360.0);
    let wide = if wide == 0.0 && east != west {
        360.0
    } else {
        wide
    };
    let (pad_w, pad_h) = (wide / 2.0, (north - south) / 2.0);
    let south = (south - pad_h).floor().max(-90.0);
    let north = (north + pad_h).ceil().min(90.0);
    if wide + 2.0 * pad_w >= 358.0 {
        return Some(Area {
            west: -180.0,
            south,
            east: 180.0,
            north,
        });
    }
    Some(Area {
        west: norm((west - pad_w).floor()),
        south,
        east: norm((east + pad_w).ceil()),
        north,
    })
}

/// What's missing from `area` for `run`: one box (whole degrees) around the cells no piece of
/// that run covers; None when it's all there. Of GFS's detail only: see [`missing_of`].
pub fn missing(pieces: &[Piece], run_unix: i64, area: &Area) -> Option<Area> {
    missing_of(pieces, run_unix, area, Kind::Gfs)
}

/// As [`missing`], of one kind's pieces: an overview of the whole world mustn't stand in for the
/// detail, nor GFS for HRRR, nor the other way round.
pub fn missing_of(pieces: &[Piece], run_unix: i64, area: &Area, kind: Kind) -> Option<Area> {
    let theirs: Vec<Area> = pieces
        .iter()
        .filter(|p| p.run_unix == run_unix && p.kind == kind)
        .map(Piece::area)
        .collect();
    let gaps: Vec<(i32, i32)> = cells(area)
        .into_iter()
        .filter(|&(lat, lon)| !theirs.iter().any(|a| holds(a, lat, lon)))
        .collect();
    if gaps.is_empty() {
        return None;
    }
    // Eastwards from the area's west edge, so a box across the date line comes out right.
    let offs = gaps
        .iter()
        .map(|&(_, lon)| east_of(area.west, f64::from(lon)));
    let (lo, hi) = offs.fold((f64::MAX, f64::MIN), |(lo, hi), o| (lo.min(o), hi.max(o)));
    let lats = gaps.iter().map(|&(lat, _)| lat);
    let (s, n) = lats.fold((i32::MAX, i32::MIN), |(s, n), l| (s.min(l), n.max(l)));
    Some(Area {
        west: norm(area.west + lo),
        south: f64::from(s),
        east: norm(area.west + hi + 1.0),
        north: f64::from(n) + 1.0,
    })
}

/// Pieces to delete at `now_unix`: those whose forecast is over, and those newer runs of the
/// same grid cover whole (a newer overview doesn't replace the detail). By index, highest
/// first, ready to remove.
pub fn spent(pieces: &[Piece], now_unix: f64) -> Vec<usize> {
    let mut out: Vec<usize> = pieces
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            if p.forecast.last_unix() < now_unix {
                return true;
            }
            let newer: Vec<Area> = pieces
                .iter()
                .enumerate()
                .filter(|(j, q)| j != i && q.run_unix > p.run_unix && q.kind == p.kind)
                .map(|(_, q)| q.area())
                .collect();
            !newer.is_empty()
                && cells(&p.area())
                    .iter()
                    .all(|&(lat, lon)| newer.iter().any(|a| holds(a, lat, lon)))
        })
        .map(|(i, _)| i)
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

/// The wind at a place and time from the piece that has it best (see `best`), and its run.
pub fn wind_at(pieces: &[Piece], lat: f64, lon: f64, t: f64) -> Option<(Wind, i64)> {
    wind_from(pieces, Choice::Best, lat, lon, t).map(|(w, run, _)| (w, run))
}

/// As [`wind_at`], from the pieces a choice allows, with the kind it came from.
pub fn wind_from(
    pieces: &[Piece],
    choice: Choice,
    lat: f64,
    lon: f64,
    t: f64,
) -> Option<(Wind, i64, Kind)> {
    best(pieces.iter().filter(|p| choice.allows(p.kind)), lat, lon, t)
}

/// Of the pieces that have the wind at a place and time, the newest run, and of one run the
/// finest grid: HRRR's, then GFS's detail, then its overview. The overview fills in where
/// there's no detail; a day-old detail drawn over a fresh overview would make the chart say its
/// forecast is old.
fn best<'a>(
    pieces: impl Iterator<Item = &'a Piece>,
    lat: f64,
    lon: f64,
    t: f64,
) -> Option<(Wind, i64, Kind)> {
    pieces
        .filter_map(|p| Some((p.forecast.wind_at(lat, lon, t)?, p.run_unix, p.kind)))
        .max_by_key(|(_, run, kind)| (*run, *kind))
}

/// Barbs in a box at time `t`, on one lattice over the whole world: every `step` degrees north
/// and `step_lon` east, counted from 0, so they line up across pieces and stay put as the box
/// moves; each from the best piece the choice allows there (`best`). At most `most`. With the
/// oldest run among them, for saying how old the forecast shown is, and the kinds they came
/// from, for saying whose.
#[allow(clippy::too_many_arguments)]
pub fn barbs(
    pieces: &[Piece],
    choice: Choice,
    t: f64,
    area: &Area,
    step_lat: f64,
    step_lon: f64,
    most: usize,
) -> (Vec<Barb>, Option<i64>, Vec<Kind>) {
    let finite = [
        area.west, area.south, area.east, area.north, step_lat, step_lon,
    ]
    .iter()
    .all(|v| v.is_finite());
    if !finite || step_lat <= 0.0 || step_lon <= 0.0 {
        return (Vec::new(), None, Vec::new());
    }
    // Only the pieces that reach the box.
    let near: Vec<&Piece> = pieces
        .iter()
        .filter(|p| choice.allows(p.kind))
        .filter(|p| {
            let a = p.area();
            a.south <= area.north
                && a.north >= area.south
                && (east_of(area.west, a.west) <= width(area)
                    || east_of(a.west, area.west) <= width(&a))
        })
        .collect();
    let mut out = Vec::new();
    let mut oldest: Option<i64> = None;
    let mut kinds: Vec<Kind> = Vec::new();
    let rows = (area.south / step_lat).ceil() as i64..=(area.north / step_lat).floor() as i64;
    let first_col = (area.west / step_lon).ceil() as i64;
    let cols = (width(area) / step_lon).floor() as i64 + 1;
    for r in rows {
        let lat = r as f64 * step_lat;
        for c in 0..cols {
            if out.len() >= most {
                return (out, oldest, kinds);
            }
            let lon = norm((first_col + c) as f64 * step_lon);
            if east_of(area.west, lon) > width(area) {
                continue;
            }
            if let Some((wind, run, kind)) = best(near.iter().copied(), lat, lon, t) {
                oldest = Some(oldest.map_or(run, |o| o.min(run)));
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
                out.push(Barb { lat, lon, wind });
            }
        }
    }
    kinds.sort();
    (out, oldest, kinds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Grid, Shape, Step};

    /// A piece of `run` over a box, 0.25 degree points, a steady 5 m/s from the west.
    fn piece(run: i64, west: f64, south: f64, east: f64, north: f64, t: (f64, f64)) -> Piece {
        let ni = ((east - west).rem_euclid(360.0) / 0.25).round() as usize + 1;
        let nj = ((north - south) / 0.25).round() as usize + 1;
        let step = |at| Step {
            valid_unix: at,
            u: vec![5.0; ni * nj],
            v: vec![0.0; ni * nj],
            gust: None,
        };
        Piece {
            run_unix: run,
            kind: Kind::Gfs,
            forecast: Forecast {
                grid: Grid {
                    ni,
                    nj,
                    shape: Shape::LatLon {
                        lat0: south,
                        lon0: west.rem_euclid(360.0),
                        dlat: 0.25,
                        dlon: 0.25,
                    },
                },
                ref_unix: run as f64,
                centre: 7,
                steps: vec![step(t.0), step(t.1)],
            },
        }
    }

    /// As [`piece`], on the overview's 1 degree grid, a steady 10 m/s from the west.
    fn overview(run: i64, west: f64, south: f64, east: f64, north: f64, t: (f64, f64)) -> Piece {
        let mut p = piece(run, west, south, east, north, t);
        p.kind = Kind::GfsOverview;
        let g = &mut p.forecast.grid;
        // Round the world: 360 columns from 0, as NOAA sends it.
        let wide = (east - west).rem_euclid(360.0);
        let wide = if wide == 0.0 { 360.0 } else { wide };
        g.ni = if wide >= 360.0 {
            360
        } else {
            wide.round() as usize + 1
        };
        g.nj = (north - south).round() as usize + 1;
        g.shape = Shape::LatLon {
            lat0: south,
            lon0: if wide >= 360.0 {
                0.0
            } else {
                west.rem_euclid(360.0)
            },
            dlat: 1.0,
            dlon: 1.0,
        };
        let n = g.ni * g.nj;
        for step in &mut p.forecast.steps {
            (step.u, step.v) = (vec![10.0; n], vec![0.0; n]);
        }
        p
    }

    #[test]
    fn the_overview_fills_in_only_where_the_detail_is_not() {
        let view = area(-126.0, 46.0, -122.0, 50.0);
        let world = overview(2, -180.0, -90.0, 180.0, 90.0, (0.0, 100.0));
        let fine = piece(1, -126.0, 46.0, -122.0, 50.0, (0.0, 100.0));
        assert!(world.coarse() && !fine.coarse());
        // The world's overview doesn't stand in for the detail, nor the detail for it.
        assert_eq!(missing(std::slice::from_ref(&world), 2, &view), Some(view));
        assert_eq!(
            missing_of(std::slice::from_ref(&world), 2, &view, Kind::GfsOverview),
            None
        );
        assert_eq!(
            missing_of(std::slice::from_ref(&fine), 1, &view, Kind::GfsOverview),
            Some(view)
        );
        // A newer overview doesn't replace older detail; a newer overview the older one.
        let both = [fine.clone(), world.clone()];
        assert!(spent(&both, 10.0).is_empty());
        let older_world = overview(1, -180.0, -90.0, 180.0, 90.0, (0.0, 100.0));
        assert_eq!(spent(&[older_world, world.clone()], 10.0), [0]);
        // The newest run wins, the overview over older detail; of one run, the detail.
        let (w, run) = wind_at(&both, 48.0, -124.0, 10.0).unwrap();
        assert_eq!((w.u, run), (10.0, 2));
        let same_run = [
            piece(2, -126.0, 46.0, -122.0, 50.0, (0.0, 100.0)),
            world.clone(),
        ];
        let (w, run) = wind_at(&same_run, 48.0, -124.0, 10.0).unwrap();
        assert_eq!((w.u, run), (5.0, 2));
        let (w, run) = wind_at(&both, 10.0, 10.0, 10.0).unwrap();
        assert_eq!((w.u, run), (10.0, 2));
        // Round the world: no gap between its last column and its first.
        assert!(wind_at(std::slice::from_ref(&world), 51.5, -0.5, 10.0).is_some());
        // The overview's area: the view and half again, up to the world.
        let a = overview_area(-130.0, 40.0, -110.0, 50.0).unwrap();
        assert_eq!(
            (a.west, a.south, a.east, a.north),
            (-140.0, 35.0, -100.0, 55.0)
        );
        let a = overview_area(-170.0, -60.0, 100.0, 70.0).unwrap();
        assert_eq!(
            (a.west, a.south, a.east, a.north),
            (-180.0, -90.0, 180.0, 90.0)
        );
        assert!(overview_area(f64::NAN, 0.0, 1.0, 1.0).is_none());
    }

    #[test]
    fn hrrr_before_gfs_of_one_run_and_each_alone_when_chosen() {
        let mut h = include_bytes!("../testdata/hrrr-2026111012-f01-puget.grb2").to_vec();
        h.extend_from_slice(include_bytes!("../testdata/hrrr-2026111012-f02-puget.grb2"));
        let hrrr = crate::read(&h).unwrap();
        let gfs =
            crate::read(include_bytes!("../testdata/gfs-2026111012-f001-puget.grb2")).unwrap();
        let t = gfs.first_unix();
        let run = hrrr.ref_unix as i64;
        let pieces = [
            Piece {
                run_unix: run,
                kind: Kind::Gfs,
                forecast: gfs,
            },
            Piece {
                run_unix: run,
                kind: Kind::Hrrr,
                forecast: hrrr,
            },
        ];
        assert_eq!(pieces[1].kind, Kind::Hrrr);
        // Inside HRRR's piece: HRRR; GFS only when chosen alone.
        let at = |c| wind_from(&pieces, c, 47.5, -122.5, t).map(|(_, _, k)| k);
        assert_eq!(at(Choice::Best), Some(Kind::Hrrr));
        assert_eq!(at(Choice::Gfs), Some(Kind::Gfs));
        assert_eq!(at(Choice::Hrrr), Some(Kind::Hrrr));
        // HRRR's piece doesn't stand in for GFS's, nor GFS's for HRRR's.
        let view = area(-123.0, 47.0, -122.0, 48.0);
        assert_eq!(missing_of(&pieces[1..], run, &view, Kind::Gfs), Some(view));
        assert!(missing_of(&pieces[..1], run, &view, Kind::Hrrr).is_some());
        // Its area is the box inside its slanted edges.
        let a = pieces[1].area();
        assert!(a.west > -123.0 && a.east < -122.0 && a.south > 47.0 && a.north < 48.0);
    }

    fn area(west: f64, south: f64, east: f64, north: f64) -> Area {
        Area {
            west,
            south,
            east,
            north,
        }
    }

    #[test]
    fn a_view_is_cells_of_whole_degrees() {
        let a = view_area(-122.45, 47.6, -122.3, 47.7).unwrap();
        assert_eq!(a.west.fract(), 0.0);
        assert_eq!(a.north.fract(), 0.0);
        let c = cells(&area(-124.0, 47.0, -122.0, 49.0));
        assert_eq!(c.len(), 4);
        assert!(c.contains(&(48, -123)));
        // Across the date line.
        let c = cells(&area(179.0, 0.0, -179.0, 1.0));
        assert_eq!(c, [(0, 179), (0, -180)]);
    }

    #[test]
    fn only_what_the_run_lacks_is_missing() {
        let view = area(-126.0, 46.0, -120.0, 50.0);
        // Nothing yet: all of it.
        assert_eq!(missing(&[], 1, &view), Some(view));
        // The west half from run 1: only the east half is missing.
        let west = piece(1, -126.0, 46.0, -123.0, 50.0, (0.0, 1.0));
        assert_eq!(
            missing(std::slice::from_ref(&west), 1, &view),
            Some(area(-123.0, 46.0, -120.0, 50.0))
        );
        // A newer run: all of it again.
        assert_eq!(missing(std::slice::from_ref(&west), 2, &view), Some(view));
        // Both halves: nothing.
        let east = piece(1, -123.0, 46.0, -120.0, 50.0, (0.0, 1.0));
        assert_eq!(missing(&[west, east], 1, &view), None);
        // Across the date line, a piece on the west side of it.
        let pacific = area(178.0, 0.0, -178.0, 2.0);
        let left = piece(1, 178.0, 0.0, 180.0, 2.0, (0.0, 1.0));
        assert_eq!(
            missing(&[left], 1, &pacific),
            Some(area(-180.0, 0.0, -178.0, 2.0))
        );
    }

    #[test]
    fn pieces_go_when_over_or_replaced() {
        let old = piece(1, -126.0, 46.0, -120.0, 50.0, (0.0, 100.0));
        let half = piece(2, -126.0, 46.0, -123.0, 50.0, (50.0, 200.0));
        let rest = piece(2, -123.0, 46.0, -120.0, 50.0, (50.0, 200.0));
        // Half replaced: kept.
        assert!(spent(&[old.clone(), half.clone()], 10.0).is_empty());
        // All replaced: the old one goes.
        assert_eq!(spent(&[old.clone(), half.clone(), rest.clone()], 10.0), [0]);
        // Over: gone, whatever covers it.
        assert_eq!(spent(&[half.clone(), old], 150.0), [1]);
        assert_eq!(spent(&[half, rest], 250.0), [1, 0]);
    }

    #[test]
    fn pieces_across_the_date_line_go_when_replaced() {
        let old = piece(1, 178.0, -20.0, -178.0, -16.0, (0.0, 100.0));
        let west = piece(2, 178.0, -20.0, 180.0, -16.0, (0.0, 100.0));
        let east = piece(2, -180.0, -20.0, -178.0, -16.0, (0.0, 100.0));
        assert!(spent(&[old.clone(), west.clone()], 10.0).is_empty());
        assert_eq!(spent(&[old.clone(), west, east], 10.0), [0]);
        // A newer overview of the whole world leaves the detail alone.
        let world = overview(2, -180.0, -90.0, 180.0, 90.0, (0.0, 100.0));
        assert!(spent(&[old, world], 10.0).is_empty());
    }

    #[test]
    fn the_newest_run_wins() {
        let mut old = piece(1, -126.0, 46.0, -120.0, 50.0, (0.0, 100.0));
        for u in &mut old.forecast.steps {
            u.u.iter_mut().for_each(|x| *x = 1.0);
        }
        let new = piece(2, -124.0, 47.0, -122.0, 49.0, (0.0, 100.0));
        let both = [old, new];
        let (w, run) = wind_at(&both, 48.0, -123.0, 10.0).unwrap();
        assert_eq!((w.u, run), (5.0, 2));
        let (w, run) = wind_at(&both, 46.5, -125.0, 10.0).unwrap();
        assert_eq!((w.u, run), (1.0, 1));
        assert!(wind_at(&both, 10.0, 10.0, 10.0).is_none());
        // Barbs over both: on one lattice, the oldest run among them said.
        let (b, oldest, _) = barbs(
            &both,
            Choice::Best,
            10.0,
            &area(-126.0, 46.0, -120.0, 50.0),
            1.0,
            1.0,
            1000,
        );
        assert_eq!(b.len(), 5 * 7);
        assert_eq!(oldest, Some(1));
        assert!(
            b.iter()
                .all(|x| x.lat.fract() == 0.0 && x.lon.fract() == 0.0)
        );
        let (b, _, _) = barbs(
            &both,
            Choice::Best,
            10.0,
            &area(-126.0, 46.0, -120.0, 50.0),
            1.0,
            1.0,
            7,
        );
        assert_eq!(b.len(), 7);
        assert!(
            barbs(
                &both,
                Choice::Best,
                10.0,
                &area(0.0, 0.0, 1.0, 1.0),
                0.0,
                1.0,
                9
            )
            .0
            .is_empty()
        );
    }
}
