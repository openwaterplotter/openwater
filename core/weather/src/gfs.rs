//! NOAA GFS forecasts (public domain), 0.25 degree, cut to an area by NOMADS' GRIB filter
//! (ADR-0010 §3): only the 10 m wind and the surface gusts, a few kilobytes a step.
//!
//! A run starts at 00, 06, 12 and 18 UTC and is out about 4 hours later; steps are every 3
//! hours for 5 days. A run whose last step isn't out yet is passed over for the one before.

use units::calendar::civil_from_days;

/// Steps, hours after the run: every 3 hours for 5 days.
const HOURS: std::ops::RangeInclusive<u32> = 0..=120;
const EVERY_H: usize = 3;
/// The last step, which a run must have to be used.
const LAST_H: u32 = 120;
/// Runs are this far apart.
const RUN_S: i64 = 6 * 3600;
/// The area is at least this many degrees each way, and at most this many.
const LEAST_DEG: f64 = 4.0;
const MOST_DEG: f64 = 40.0;

/// An area to download, degrees: west and east from -180 to 180 (west > east across the date
/// line).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl Area {
    /// The area for a view: padded by a fifth each way, at least 4 degrees and at most 40 each
    /// way about its middle, its edges on the 0.25 degree grid. None for nonsense.
    pub fn around(west: f64, south: f64, east: f64, north: f64) -> Option<Area> {
        let finite = [west, south, east, north].iter().all(|v| v.is_finite());
        if !finite || south > north || south.abs() > 90.0 || north.abs() > 90.0 {
            return None;
        }
        // Width eastwards from west, across the date line if need be.
        let wide = (east - west).rem_euclid(360.0);
        let wide = if wide == 0.0 && east != west {
            360.0
        } else {
            wide
        };
        let mid_lon = west + wide / 2.0;
        let mid_lat = (south + north) / 2.0;
        let half_w = (wide * 1.4).clamp(LEAST_DEG, MOST_DEG) / 2.0;
        let half_h = ((north - south) * 1.4).clamp(LEAST_DEG, MOST_DEG) / 2.0;
        let snap_down = |v: f64| (v * 4.0).floor() / 4.0;
        let snap_up = |v: f64| (v * 4.0).ceil() / 4.0;
        let lon = |v: f64| (v + 180.0).rem_euclid(360.0) - 180.0;
        Some(Area {
            west: lon(snap_down(mid_lon - half_w)),
            east: lon(snap_up(mid_lon + half_w)),
            south: snap_down(mid_lat - half_h).max(-90.0),
            north: snap_up(mid_lat + half_h).min(90.0),
        })
    }
}

/// A run is usually all out this long after it starts.
const OUT_AFTER_S: i64 = 5 * 3600;

/// The newest run that's most likely all out by `now_unix`, from the clock alone: for saying a
/// newer forecast is out without asking NOAA (no internet).
pub fn likely_out(now_unix: f64) -> i64 {
    let at = now_unix.floor() as i64 - OUT_AFTER_S;
    at.div_euclid(RUN_S) * RUN_S
}

/// The runs to try, newest first, for a time (unix seconds): the last four.
pub fn runs(now_unix: f64) -> Vec<i64> {
    let now = now_unix.floor() as i64;
    let latest = now.div_euclid(RUN_S) * RUN_S;
    (0..4).map(|k| latest - k * RUN_S).collect()
}

/// Which of NOAA's GFS grids: the 0.25 degree one, for the detail of the view, or the 1 degree
/// one, for an overview of a wide view: zoomed out, a 0.25 degree point is about a pixel from
/// the next, and the whole world at 1 degree is a few megabytes for five days where at 0.25 it
/// would be a hundred or more, in hundreds of requests.
///
/// Or HRRR: NOAA's 3 km model for the United States, hourly for 48 hours from its 00, 06, 12
/// and 18 UTC runs, on a Lambert grid, through its own filter. Only for small views (it's fine
/// enough that a wide one would be large), inside its domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Res {
    Quarter,
    Whole,
    Hrrr,
}

impl Res {
    /// NOAA's name for a GFS grid, in its file and filter names; HRRR has none.
    fn tag(self) -> Option<&'static str> {
        match self {
            Res::Quarter => Some("0p25"),
            Res::Whole => Some("1p00"),
            Res::Hrrr => None,
        }
    }

    /// Its steps, hours after the run: GFS every 3 hours to 5 days, HRRR every hour to 48.
    pub fn hours(self) -> Vec<u32> {
        match self {
            Res::Hrrr => (0..=HRRR_LAST_H).collect(),
            _ => HOURS.step_by(EVERY_H).collect(),
        }
    }

    /// The last step, which a run must have to be used.
    pub fn last_hour(self) -> u32 {
        match self {
            Res::Hrrr => HRRR_LAST_H,
            _ => LAST_H,
        }
    }

    /// Hours between steps.
    pub fn every_hours(self) -> u32 {
        match self {
            Res::Hrrr => 1,
            _ => EVERY_H as u32,
        }
    }
}

/// HRRR's 00, 06, 12 and 18 UTC runs go to 48 hours (the others to 18).
pub const HRRR_LAST_H: u32 = 48;
/// HRRR covers the United States: its grid's corners lie about here. A view is asked for only
/// where it overlaps this box (the corners of the grid's slanted edges are in it but off the
/// grid: there NOAA sends what it has).
pub const HRRR_DOMAIN: Area = Area {
    west: -134.0,
    south: 21.2,
    east: -61.0,
    north: 52.5,
};
/// HRRR is asked for the view and this many degrees more each way (its slanted edges leave less
/// than asked for inside), for views up to [`HRRR_MOST_DEG`] across.
pub const HRRR_PAD_DEG: f64 = 0.5;
pub const HRRR_MOST_DEG: f64 = 5.0;

/// The area to ask HRRR for a view: the view, padded, cut to HRRR's domain, out to whole
/// degrees. None when the view is wider than [`HRRR_MOST_DEG`] or outside the domain.
pub fn hrrr_area(west: f64, south: f64, east: f64, north: f64) -> Option<Area> {
    let finite = [west, south, east, north].iter().all(|v| v.is_finite());
    if !finite || south > north || east < west {
        return None;
    }
    if east - west > HRRR_MOST_DEG || north - south > HRRR_MOST_DEG {
        return None;
    }
    let lon = |v: f64| (v + 180.0).rem_euclid(360.0) - 180.0;
    let (w, e) = (lon(west), lon(west) + (east - west));
    let d = HRRR_DOMAIN;
    let a = Area {
        west: ((w - HRRR_PAD_DEG).floor()).max(d.west),
        south: ((south - HRRR_PAD_DEG).floor()).max(d.south.floor()),
        east: ((e + HRRR_PAD_DEG).ceil()).min(d.east),
        north: ((north + HRRR_PAD_DEG).ceil()).min(d.north.ceil()),
    };
    (a.west < a.east && a.south < a.north).then_some(a)
}

/// The address of one step of a run for an area, on a grid.
pub fn url(run_unix: i64, hour: u32, area: &Area, res: Res) -> String {
    let (y, m, d) = civil_from_days(run_unix.div_euclid(86_400));
    let h = run_unix.rem_euclid(86_400) / 3600;
    let Some(tag) = res.tag() else {
        return format!(
            "https://nomads.ncep.noaa.gov/cgi-bin/filter_hrrr_2d.pl?dir=%2Fhrrr.{y:04}{m:02}{d:02}%2Fconus\
             &file=hrrr.t{h:02}z.wrfsfcf{hour:02}.grib2\
             &var_UGRD=on&var_VGRD=on&lev_10_m_above_ground=on&var_GUST=on&lev_surface=on\
             &subregion=&toplat={}&leftlon={}&rightlon={}&bottomlat={}",
            area.north, area.west, area.east, area.south
        );
    };
    // The whole world (the overview): 0 to 359, the grid's own columns, each once. Across the
    // date line the filter takes longitudes past 180.
    let world = (area.east - area.west).abs() >= 359.0 || area.east == area.west;
    let (west, east) = if world {
        (0.0, 359.0)
    } else if area.east < area.west {
        (area.west, area.east + 360.0)
    } else {
        (area.west, area.east)
    };
    format!(
        "https://nomads.ncep.noaa.gov/cgi-bin/filter_gfs_{tag}.pl?dir=%2Fgfs.{y:04}{m:02}{d:02}%2F{h:02}%2Fatmos\
         &file=gfs.t{h:02}z.pgrb2.{tag}.f{hour:03}\
         &var_UGRD=on&var_VGRD=on&lev_10_m_above_ground=on&var_GUST=on&lev_surface=on\
         &subregion=&toplat={}&leftlon={}&rightlon={}&bottomlat={}",
        area.north, west, east, area.south
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use units::calendar::days_from_civil;

    #[test]
    fn runs_and_steps() {
        // 2026-11-09 22:09 UTC: the 18 UTC run first.
        let now = days_from_civil(2026, 11, 9) as f64 * 86_400.0 + 22.0 * 3600.0 + 540.0;
        let r = runs(now);
        assert_eq!(r.len(), 4);
        assert_eq!(r[0].rem_euclid(86_400), 18 * 3600);
        assert_eq!(r[0] - r[1], 6 * 3600);
        // At 22:09 the 18 UTC run isn't likely all out yet (until 23:00); the 12 UTC one is.
        assert_eq!(likely_out(now), r[1]);
        assert_eq!(likely_out(now + 3600.0), r[0]);
        assert_eq!(Res::Quarter.hours().len(), 41);
        assert_eq!(Res::Quarter.hours().last(), Some(&Res::Quarter.last_hour()));
    }

    #[test]
    fn the_address_for_puget_sound() {
        let run = days_from_civil(2026, 11, 9) * 86_400 + 12 * 3600;
        let area = Area {
            west: -124.0,
            south: 47.0,
            east: -122.0,
            north: 49.0,
        };
        assert_eq!(
            url(run, 3, &area, Res::Quarter),
            "https://nomads.ncep.noaa.gov/cgi-bin/filter_gfs_0p25.pl?dir=%2Fgfs.20261109%2F12%2Fatmos\
             &file=gfs.t12z.pgrb2.0p25.f003&var_UGRD=on&var_VGRD=on&lev_10_m_above_ground=on\
             &var_GUST=on&lev_surface=on&subregion=&toplat=49&leftlon=-124&rightlon=-122&bottomlat=47"
        );
        // The overview's grid: its own filter and files.
        let u = url(run, 3, &area, Res::Whole);
        assert!(u.contains("filter_gfs_1p00.pl") && u.contains("file=gfs.t12z.pgrb2.1p00.f003"));
        // HRRR: its own filter and files, hourly.
        let u = url(run, 3, &area, Res::Hrrr);
        assert_eq!(
            u,
            "https://nomads.ncep.noaa.gov/cgi-bin/filter_hrrr_2d.pl?dir=%2Fhrrr.20261109%2Fconus\
             &file=hrrr.t12z.wrfsfcf03.grib2&var_UGRD=on&var_VGRD=on&lev_10_m_above_ground=on\
             &var_GUST=on&lev_surface=on&subregion=&toplat=49&leftlon=-124&rightlon=-122&bottomlat=47"
        );
        assert_eq!(Res::Hrrr.hours().len(), 49);
        // Its area: the view padded, on whole degrees; none wide or outside its domain.
        let a = hrrr_area(-122.6, 47.5, -122.2, 47.8).unwrap();
        assert_eq!(
            (a.west, a.south, a.east, a.north),
            (-124.0, 47.0, -121.0, 49.0)
        );
        assert!(hrrr_area(-130.0, 40.0, -120.0, 50.0).is_none());
        assert!(hrrr_area(10.0, 50.0, 12.0, 52.0).is_none());
        // The whole world: its own columns, 0 to 359.
        let world = Area {
            west: -180.0,
            south: -90.0,
            east: 180.0,
            north: 90.0,
        };
        assert!(url(run, 3, &world, Res::Whole).contains("leftlon=0&rightlon=359"));
    }

    #[test]
    fn areas_round_a_view() {
        // A harbor: grown to 4 degrees, then out to the grid.
        let a = Area::around(-122.45, 47.6, -122.3, 47.7).unwrap();
        for size in [a.east - a.west, a.north - a.south] {
            assert!((4.0..=4.5).contains(&size), "{size}");
        }
        assert_eq!(a.west * 4.0, (a.west * 4.0).round());
        // An ocean: at most 40 (and the grid's quarter).
        let a = Area::around(-170.0, -10.0, -100.0, 50.0).unwrap();
        for size in [a.east - a.west, a.north - a.south] {
            assert!((40.0..=40.5).contains(&size), "{size}");
        }
        // Across the date line: west stays east of east.
        let a = Area::around(178.0, 10.0, -178.0, 12.0).unwrap();
        assert!(a.west > a.east && a.west > 170.0 && a.east < -170.0);
        assert!(url(0, 0, &a, Res::Quarter).contains(&format!("rightlon={}", a.east + 360.0)));
        // Nonsense.
        assert!(Area::around(f64::NAN, 0.0, 1.0, 1.0).is_none());
        assert!(Area::around(0.0, 50.0, 1.0, 40.0).is_none());
    }
}
