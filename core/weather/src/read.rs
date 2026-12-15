//! GRIB2 to a [`Forecast`]: the 10 m wind's U and V, and surface gusts, from every message on
//! the first regular latitude/longitude grid found; everything else in the file is skipped.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use grib::codetables::grib2::Table4_4;
use grib::{Code, Grib2SubmessageDecoder, GridDefinitionTemplateValues, LatLons};
use units::calendar::days_from_civil;

use crate::lambert::Lambert;
use crate::{Error, Forecast, Grid, Shape, Step};

/// Bigger files are refused before reading.
const MOST_BYTES: usize = 64 * 1024 * 1024;
/// A grid of more points is refused (a whole-world 0.25 degree grid is about a million).
const MOST_POINTS: usize = 2_000_000;
/// At most this many times.
const MOST_STEPS: usize = 400;
/// At most this many values decoded from one file, all its messages together (128 MB of
/// `f32`). The limits above are each per grid or per file; together they would allow
/// gigabytes, and a message whose values are all one number (packed in 0 bits) takes a few
/// hundred bytes of file for a grid of any size. The app's own biggest downloads, GFS's 1
/// degree world overview (360 × 181 points, 3 values, 41 steps) and HRRR's 6 degree box, are
/// under 10 million.
const MOST_VALUES: usize = 32_000_000;

/// Read a GRIB2 file. Never panics: the `grib` crate isn't ours and can, on a damaged file, so
/// it runs inside a guard (hard rule 5). It also allocates by the lengths written in the file,
/// so those are checked against the file first (`check_layout`): a few damaged bytes can't
/// ask for gigabytes.
pub fn read(bytes: &[u8]) -> Result<Forecast, Error> {
    if bytes.len() > MOST_BYTES {
        return Err(Error::TooBig);
    }
    if !bytes.starts_with(b"GRIB") {
        return Err(Error::NotGrib);
    }
    check_layout(bytes)?;
    catch_unwind(AssertUnwindSafe(|| read_unguarded(bytes, MOST_VALUES)))
        .unwrap_or_else(|_| Err(Error::Damaged("it couldn't be decoded".to_string())))
}

/// Every message's length, and every section's in it, fits inside the file, and each message
/// ends with "7777". Padding after the last message (zeros, spaces) is allowed.
fn check_layout(bytes: &[u8]) -> Result<(), Error> {
    let damaged = |why: &str| Error::Damaged(why.to_string());
    let be = |at: usize, n: usize| -> Option<u64> {
        let b = bytes.get(at..at.checked_add(n)?)?;
        Some(b.iter().fold(0u64, |v, &x| (v << 8) | u64::from(x)))
    };
    let mut pos = 0usize;
    while pos < bytes.len() {
        let rest = bytes.get(pos..).unwrap_or_default();
        if !rest.starts_with(b"GRIB") {
            if rest.iter().all(|b| *b == 0 || b.is_ascii_whitespace()) {
                break;
            }
            return Err(damaged("something that isn't GRIB follows a message"));
        }
        match bytes.get(pos.saturating_add(7)) {
            Some(2) => {}
            Some(1) => return Err(Error::Edition1),
            _ => return Err(damaged("an unknown GRIB edition")),
        }
        let total =
            be(pos.saturating_add(8), 8).ok_or_else(|| damaged("a message is cut short"))?;
        let end = usize::try_from(total)
            .ok()
            .and_then(|t| pos.checked_add(t))
            .filter(|&e| e <= bytes.len() && e >= pos.saturating_add(16 + 4))
            .ok_or_else(|| damaged("a message is longer than the file"))?;
        // Before the closing "7777": at least the 16-byte header in, checked just above.
        let sections_end = end.saturating_sub(4);
        if bytes.get(sections_end..end) != Some(b"7777".as_slice()) {
            return Err(damaged("a message doesn't end as GRIB does"));
        }
        let mut at = pos.saturating_add(16);
        while at < sections_end {
            let len = be(at, 4).ok_or_else(|| damaged("a section is cut short"))? as usize;
            if len < 5 || at.saturating_add(len) > sections_end {
                return Err(damaged("a section is longer than its message"));
            }
            at = at.saturating_add(len);
        }
        pos = end;
    }
    Ok(())
}

/// Which wind value a message holds.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    U,
    V,
    Gust,
}

#[derive(Default)]
struct Parts {
    u: Option<Vec<f32>>,
    v: Option<Vec<f32>>,
    gust: Option<Vec<f32>>,
}

fn read_unguarded(bytes: &[u8], most_values: usize) -> Result<Forecast, Error> {
    let damaged = |e: grib::GribError| Error::Damaged(e.to_string());
    let grib2 = grib::from_bytes(bytes).map_err(damaged)?;
    let mut grid: Option<Grid> = None;
    let mut other_grid = false;
    let mut made: Option<(f64, u16)> = None;
    let mut grid_relative = false;
    let mut times: BTreeMap<i64, Parts> = BTreeMap::new();
    // Times with a wind message that couldn't be decoded or doesn't fill its grid: left out,
    // the rest of the file still used.
    let mut broken: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    let mut decoded = 0usize;
    for (_, message) in grib2.iter() {
        // Meteorology (discipline 0), momentum (category 2): U 2, V 3, gust 22.
        let product = message.prod_def();
        let part = match (
            message.indicator().discipline,
            product.parameter_category(),
            product.parameter_number(),
        ) {
            (0, Some(2), Some(2)) => Part::U,
            (0, Some(2), Some(3)) => Part::V,
            (0, Some(2), Some(22)) => Part::Gust,
            _ => continue,
        };
        // The wind 10 m above the ground (surface type 103), not aloft.
        if part != Part::Gust {
            let at_10_m = product
                .fixed_surfaces()
                .is_some_and(|(s, _)| s.surface_type == 103 && (s.value() - 10.0).abs() < 0.01);
            if !at_10_m {
                continue;
            }
        }
        // Template 3.0: a regular latitude/longitude grid (GFS); 3.30: Lambert conformal
        // (HRRR).
        let this_grid = match message.grid_def().grid_tmpl_num() {
            0 => grid_of(&message)?,
            30 => match lambert_of(&message)? {
                Some(g) => g,
                None => {
                    other_grid = true;
                    continue;
                }
            },
            _ => {
                other_grid = true;
                continue;
            }
        };
        match &grid {
            Some(g) if *g != this_grid => continue,
            Some(_) => {}
            None => grid = Some(this_grid.clone()),
        }
        let Some(reference) = reference_unix(&message) else {
            continue;
        };
        let Some(offset) = product
            .forecast_time()
            .and_then(|f| seconds(&f.unit, f.value))
        else {
            continue;
        };
        made.get_or_insert((reference, message.identification().centre_id()));
        let valid = (reference + offset).round() as i64;
        if !times.contains_key(&valid) && times.len() >= MOST_STEPS {
            continue;
        }
        // Counted before decoding: the grib crate makes the whole grid's values at once.
        // `grid_of` checked the product is at most MOST_POINTS.
        let points = this_grid.ni.saturating_mul(this_grid.nj);
        decoded = decoded.saturating_add(points);
        if decoded > most_values {
            return Err(Error::TooBig);
        }
        let along_grid = part != Part::Gust && winds_along_grid(&message);
        let values: Vec<f32> = match Grib2SubmessageDecoder::from(message)
            .and_then(|d| d.dispatch().map(Iterator::collect))
        {
            Ok(values) => values,
            Err(_) => {
                broken.insert(valid);
                continue;
            }
        };
        if values.len() != points {
            broken.insert(valid);
            continue;
        }
        let parts = times.entry(valid).or_default();
        match part {
            Part::U => parts.u = Some(values),
            Part::V => parts.v = Some(values),
            Part::Gust => parts.gust = Some(values),
        }
        grid_relative |= along_grid;
    }
    // Winds along a Lambert grid's axes, as HRRR's: turned to east and north, once, here.
    if let (true, Some(g)) = (grid_relative, &grid)
        && let Shape::Lambert(l) = &g.shape
    {
        let turns: Vec<(f32, f32)> = (0..g.nj)
            .flat_map(|j| (0..g.ni).map(move |i| (i, j)))
            .map(|(i, j)| {
                let a = l
                    .lat_lon(i as f64, j as f64)
                    .map_or(0.0, |(_, lon)| l.turn(lon));
                (a.cos() as f32, a.sin() as f32)
            })
            .collect();
        for p in times.values_mut() {
            if let (Some(u), Some(v)) = (p.u.as_mut(), p.v.as_mut()) {
                for ((u, v), (c, s)) in u.iter_mut().zip(v.iter_mut()).zip(&turns) {
                    (*u, *v) = (c * *u + s * *v, -s * *u + c * *v);
                }
            }
        }
    }
    let steps: Vec<Step> = times
        .into_iter()
        .filter(|(valid, _)| !broken.contains(valid))
        .filter_map(|(valid, p)| {
            Some(Step {
                valid_unix: valid as f64,
                u: p.u?,
                v: p.v?,
                gust: p.gust,
            })
        })
        .collect();
    match (grid, made) {
        (Some(grid), Some((ref_unix, centre))) if !steps.is_empty() => Ok(Forecast {
            grid,
            ref_unix,
            centre,
            steps,
        }),
        _ if other_grid => Err(Error::Grid),
        _ if !broken.is_empty() => Err(Error::Damaged(
            "its wind values couldn't be read".to_string(),
        )),
        _ => Err(Error::NoWind),
    }
}

/// The grid of a message, from its first points: along a row first (the usual scanning), rows
/// one after another, columns eastwards.
fn grid_of<R>(message: &grib::SubMessage<'_, R>) -> Result<Grid, Error> {
    let (ni, nj) = message.grid_shape().map_err(|_| Error::Grid)?;
    if ni < 2 || nj < 2 || ni.saturating_mul(nj) > MOST_POINTS {
        return Err(if ni.saturating_mul(nj) > MOST_POINTS {
            Error::TooBig
        } else {
            Error::Grid
        });
    }
    let mut points = message.latlons_unchecked().map_err(|_| Error::Grid)?;
    let first = points.next().ok_or(Error::Grid)?;
    let second = points.next().ok_or(Error::Grid)?;
    let next_row = points.nth(ni.saturating_sub(2)).ok_or(Error::Grid)?;
    let dlon = second.1 - first.1;
    let dlat = next_row.0 - first.0;
    let row_first = second.0 == first.0 && next_row.1 == first.1;
    if !row_first || !(dlon > 0.0 && dlon < 90.0) || dlat == 0.0 || !dlat.is_finite() {
        return Err(Error::Grid);
    }
    Ok(Grid {
        ni,
        nj,
        shape: Shape::LatLon {
            lat0: first.0,
            lon0: first.1,
            dlat,
            dlon,
        },
    })
}

/// A Lambert conformal grid (template 3.30, HRRR's); None for one this reader doesn't take (an
/// ellipsoidal Earth, rows that run in an order other than one after another).
fn lambert_of<R>(message: &grib::SubMessage<'_, R>) -> Result<Option<Grid>, Error> {
    let Ok(GridDefinitionTemplateValues::Template30(t)) =
        GridDefinitionTemplateValues::try_from(message.grid_def())
    else {
        return Ok(None);
    };
    let (ni, nj) = (t.ni as usize, t.nj as usize);
    if ni < 2 || nj < 2 || ni.saturating_mul(nj) > MOST_POINTS {
        return Err(if ni.saturating_mul(nj) > MOST_POINTS {
            Error::TooBig
        } else {
            Error::Grid
        });
    }
    // Code table 3.2: 0 a sphere of 6,367,470 m, 6 of 6,371,229 m (NCEP's), 1 one of the
    // radius given.
    let e = &t.earth_shape;
    let radius = match e.shape {
        0 => 6_367_470.0,
        6 => 6_371_229.0,
        1 => {
            f64::from(e.spherical_earth_radius.scaled_value)
                / 10f64.powi(i32::from(e.spherical_earth_radius.scale_factor))
        }
        _ => return Ok(None),
    };
    // Scanning (flag table 3.4): 0x80 columns westwards, 0x40 rows northwards; rows one after
    // another only (no 0x20, 0x10).
    let scan = t.scanning_mode.0;
    if scan & 0x30 != 0 {
        return Ok(None);
    }
    let dx = f64::from(t.dx) / 1000.0 * if scan & 0x80 != 0 { -1.0 } else { 1.0 };
    let dy = f64::from(t.dy) / 1000.0 * if scan & 0x40 != 0 { 1.0 } else { -1.0 };
    let deg = |v: f64| v / 1e6;
    let first_lat = deg(f64::from(t.first_point_lat));
    let first_lon = deg(f64::from(t.first_point_lon));
    let Some(lambert) = Lambert::new(
        radius,
        deg(f64::from(t.latin1)),
        deg(f64::from(t.latin2)),
        deg(f64::from(t.lov)),
        first_lat,
        first_lon,
        dx,
        dy,
    ) else {
        return Ok(None);
    };
    Ok(Some(Grid {
        ni,
        nj,
        shape: Shape::Lambert(lambert),
    }))
}

/// Whether a message's winds run along its grid's axes rather than east and north (flag
/// table 3.3, the 0x08 bit).
fn winds_along_grid<R>(message: &grib::SubMessage<'_, R>) -> bool {
    match GridDefinitionTemplateValues::try_from(message.grid_def()) {
        Ok(GridDefinitionTemplateValues::Template30(t)) => {
            t.resolution_and_component_flags.0 & 0x08 != 0
        }
        _ => false,
    }
}

/// When the message's forecast was made, unix seconds.
fn reference_unix<R>(message: &grib::SubMessage<'_, R>) -> Option<f64> {
    let t = message.identification().ref_time_unchecked();
    let (month, day, hour, minute, second) = (t.month, t.day, t.hour, t.minute, t.second);
    let sane = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 61;
    sane.then(|| {
        days_from_civil(i64::from(t.year), u32::from(month), u32::from(day)) as f64 * 86_400.0
            + f64::from(hour) * 3600.0
            + f64::from(minute) * 60.0
            + f64::from(second)
    })
}

/// A forecast time's offset in seconds, for the units forecasts use.
fn seconds(unit: &Code<Table4_4, u8>, value: u32) -> Option<f64> {
    let each = match unit {
        Code::Name(Table4_4::Second) => 1.0,
        Code::Name(Table4_4::Minute) => 60.0,
        Code::Name(Table4_4::Hour) => 3600.0,
        Code::Name(Table4_4::ThreeHours) => 3.0 * 3600.0,
        Code::Name(Table4_4::SixHours) => 6.0 * 3600.0,
        Code::Name(Table4_4::TwelveHours) => 12.0 * 3600.0,
        Code::Name(Table4_4::Day) => 86_400.0,
        _ => return None,
    };
    Some(f64::from(value) * each)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const PUGET: &[u8] = include_bytes!("../testdata/gfs-2026110912-f003-puget.grb2");
    const PACIFIC: &[u8] = include_bytes!("../testdata/gfs-2026110912-f120-pacific.grb2");

    #[test]
    fn a_gfs_step_for_puget_sound() {
        let f = read(PUGET).unwrap();
        // 47 to 49 N, 124 to 122 W at 0.25 degrees: 9 x 9 (NOMADS' cut-outs run south to
        // north).
        assert_eq!((f.grid.ni, f.grid.nj), (9, 9));
        assert_eq!(
            f.grid.shape,
            Shape::LatLon {
                lat0: 47.0,
                lon0: 236.0,
                dlat: 0.25,
                dlon: 0.25
            }
        );
        assert_eq!(f.centre, 7);
        // The 12 UTC run of 2026-11-09, 3 hours on.
        let run = days_from_civil(2026, 11, 9) as f64 * 86_400.0 + 12.0 * 3600.0;
        assert_eq!(f.ref_unix, run);
        assert_eq!(f.steps.len(), 1);
        assert_eq!(f.steps[0].valid_unix, run + 3.0 * 3600.0);
        assert!(f.steps[0].gust.is_some());
        let w = f.wind_at(47.6, -122.4, run + 3.0 * 3600.0).unwrap();
        assert!(w.kn() < 80.0 && w.gust_kn().unwrap() >= 0.0, "{w:?}");
    }

    #[test]
    fn a_bigger_area_five_days_on() {
        let f = read(PACIFIC).unwrap();
        // 40 to 60 N, 140 to 120 W.
        assert_eq!((f.grid.ni, f.grid.nj), (81, 81));
        assert_eq!(f.steps[0].valid_unix - f.ref_unix, 120.0 * 3600.0);
        assert!(f.wind_at(50.0, -130.0, f.first_unix()).is_some());
    }

    #[test]
    fn two_files_together_are_two_steps() {
        let mut both = PUGET.to_vec();
        both.extend_from_slice(PUGET);
        assert_eq!(read(&both).unwrap().steps.len(), 1);
        // Different grids: the first one's is kept.
        let mut mixed = PUGET.to_vec();
        mixed.extend_from_slice(PACIFIC);
        assert_eq!(read(&mixed).unwrap().grid.ni, 9);
    }

    #[test]
    fn a_broken_wind_message_leaves_out_its_time_only() {
        let first = include_bytes!("../testdata/hrrr-2026111012-f01-puget.grb2");
        let mut both = first.to_vec();
        both.extend_from_slice(include_bytes!("../testdata/hrrr-2026111012-f02-puget.grb2"));
        let whole = read(&both).unwrap();
        assert_eq!(whole.steps.len(), 2);
        // The second hour's second message says it has fewer values than its grid: the number
        // of data points, 5 bytes into section 5 (152 bytes into the message, at 1833).
        let at = first.len() + 1833 + 152 + 5;
        let mut broken = both.clone();
        broken[at..at + 4].copy_from_slice(&3u32.to_be_bytes());
        let f = read(&broken).unwrap();
        assert_eq!(f.steps.len(), 1);
        assert_eq!(f.steps[0].valid_unix, whole.steps[0].valid_unix);
        // Broken alone: no forecast, and why.
        let only = broken.split_off(first.len());
        assert!(matches!(read(&only), Err(Error::Damaged(_))));
    }

    /// `bytes` with every message's scanning mode (section 3, template 3.0's octet 72) set to
    /// `mode`.
    fn scanned(bytes: &[u8], mode: u8) -> Vec<u8> {
        let mut out = bytes.to_vec();
        let mut at = 0;
        while at + 16 <= out.len() && &out[at..at + 4] == b"GRIB" {
            let total = u64::from_be_bytes(out[at + 8..at + 16].try_into().unwrap()) as usize;
            let mut section = at + 16;
            while section + 5 <= at + total {
                let len =
                    u32::from_be_bytes(out[section..section + 4].try_into().unwrap()) as usize;
                if out[section + 4] == 3 {
                    out[section + 71] = mode;
                }
                section += len;
            }
            at += total;
        }
        out
    }

    /// Flag table 3.4 on a latitude/longitude grid: this cut of GFS runs its rows northwards
    /// (0x40, where GFS's own files run southwards), read as a grid going north from its
    /// first row. Columns westwards, which no model sends, are refused rather than read the
    /// wrong way round, as is a flag that contradicts the grid's own corners.
    #[test]
    fn scanning_modes_on_a_lat_lon_grid() {
        assert_eq!(scanned(PUGET, 0x40), PUGET);
        let Shape::LatLon { dlat, dlon, .. } = read(PUGET).unwrap().grid.shape else {
            panic!()
        };
        assert!(dlat > 0.0 && dlon > 0.0);
        for mode in [0x00, 0x80, 0xC0] {
            assert!(read(&scanned(PUGET, mode)).is_err(), "{mode:#x}");
        }
    }

    #[test]
    fn too_many_values_altogether_are_refused() {
        // Puget's step: U, V and gust on one grid.
        let f = read(PUGET).unwrap();
        let one_step = 3 * f.grid.ni * f.grid.nj;
        assert!(read_unguarded(PUGET, one_step).is_ok());
        assert!(matches!(
            read_unguarded(PUGET, one_step - 1),
            Err(Error::TooBig)
        ));
        // Every message counts, a repeated one too.
        let mut many = Vec::new();
        for _ in 0..4 {
            many.extend_from_slice(PUGET);
        }
        assert!(matches!(
            read_unguarded(&many, 3 * one_step),
            Err(Error::TooBig)
        ));
    }

    #[test]
    fn what_isnt_a_forecast_is_refused() {
        assert_eq!(read(b""), Err(Error::NotGrib));
        assert_eq!(read(b"<html>404</html>"), Err(Error::NotGrib));
        assert!(read(b"GRIB\0\0\0\x02").is_err());
        // Cut short anywhere: an error, never a panic.
        for n in (4..PUGET.len()).step_by(7) {
            assert!(read(&PUGET[..n]).is_err(), "cut at {n}");
        }
        // Found by fuzzing: a section claiming 3 GB, which the grib crate would allocate.
        let bomb = include_bytes!("../testdata/fuzz-oom-section-length.grb2");
        assert!(matches!(read(bomb), Err(Error::Damaged(_))));
        // GRIB1 says so; padding after the last message is fine.
        let mut old = PUGET.to_vec();
        if let Some(e) = old.get_mut(7) {
            *e = 1;
        }
        assert_eq!(read(&old), Err(Error::Edition1));
        let mut padded = PUGET.to_vec();
        padded.extend_from_slice(b"\0\0\n");
        assert!(read(&padded).is_ok());
    }

    #[test]
    fn an_hrrr_forecast_on_its_lambert_grid() {
        let mut bytes = include_bytes!("../testdata/hrrr-2026111012-f01-puget.grb2").to_vec();
        bytes.extend_from_slice(include_bytes!("../testdata/hrrr-2026111012-f02-puget.grb2"));
        let f = read(&bytes).unwrap();
        assert!(matches!(f.grid.shape, Shape::Lambert(_)));
        assert_eq!((f.grid.ni, f.grid.nj, f.steps.len()), (34, 43, 2));
        assert_eq!(f.steps[1].valid_unix - f.steps[0].valid_unix, 3600.0);
        assert!(f.steps[0].gust.is_some());
        // Its edges slant: the box inside it is smaller than the one asked for (47-48 N,
        // 122-123 W), so the app asks for more than it needs.
        let (w, s, e, n) = f.grid.inner_box();
        assert!(
            w > -123.0 && w < -122.8 && e < -122.0 && e > -122.2,
            "{w} {e}"
        );
        assert!(s > 47.0 && s < 47.2 && n < 48.0 && n > 47.8, "{s} {n}");
        // Wind inside it, none outside.
        let t = f.first_unix();
        let w = f.wind_at(47.5, -122.5, t).unwrap();
        assert!(w.kn() > 0.0 && w.kn() < 60.0);
        assert!(f.wind_at(47.5, -124.0, t).is_none());
    }

    /// NOAA's own tool turning the same file's winds to east and north, on a lat/lon grid every
    /// 0.05 degrees: `wgrib2 hrrr-2026111012-f01-puget.grb2 -match ":(UGRD|VGRD):10 m above
    /// ground:" -new_grid_winds earth -new_grid latlon 236.85:15:0.05 47.1:17:0.05 out.grb2`,
    /// then `wgrib2 out.grb2 -csv` (wgrib2 3.8.0 with NCEPLIBS-ip, 2026-11-10).
    const WGRIB2_EARTH: &str = include_str!("../testdata/hrrr-2026111012-f01-wgrib2-earth.csv");

    #[test]
    fn hrrrs_winds_agree_with_wgrib2() {
        let mut theirs: BTreeMap<(i64, i64), (f64, f64)> = BTreeMap::new();
        for line in WGRIB2_EARTH.lines() {
            // Trimmed: a checkout may end lines with CRLF.
            let f: Vec<&str> = line.trim().split(',').collect();
            let num = |k: usize| f[k].trim().parse::<f64>().unwrap();
            let key = (
                (num(4) * 1000.0).round() as i64,
                (num(5) * 1000.0).round() as i64,
            );
            let e = theirs.entry(key).or_insert((f64::NAN, f64::NAN));
            if f[2].contains("UGRD") {
                e.0 = num(6);
            } else {
                e.1 = num(6);
            }
        }
        let f = read(include_bytes!("../testdata/hrrr-2026111012-f01-puget.grb2")).unwrap();
        let t = f.first_unix();
        let (mut n, mut sum) = (0, 0.0);
        for (&(lon, lat), &(u, v)) in &theirs {
            if !(u.is_finite() && v.is_finite()) || u.hypot(v) < 1.0 {
                continue;
            }
            let Some(w) = f.wind_at(lat as f64 / 1000.0, lon as f64 / 1000.0, t) else {
                continue;
            };
            // The same wind, to a few centimetres a second (both interpolate a little apart).
            assert!(
                (w.u - u).hypot(w.v - v) < 0.1,
                "{lat} {lon}: {w:?} against {u} {v}"
            );
            let dir = (-u).atan2(-v).to_degrees().rem_euclid(360.0);
            sum += ((w.from_deg() - dir + 540.0) % 360.0) - 180.0;
            n += 1;
        }
        // And no turn between them on the whole (wrongly turned, about 31 degrees here).
        assert!(n > 200, "{n}");
        assert!((sum / f64::from(n)).abs() < 0.2, "{}", sum / f64::from(n));
    }

    #[test]
    fn the_turn_agrees_with_the_grib_crates_own_points() {
        // Independent of our projection: the grid's "up" is the way from a point to the one
        // above it, as the grib crate places them; its bearing there is the turn the winds are
        // rotated by.
        let bytes = include_bytes!("../testdata/hrrr-2026111012-f01-puget.grb2");
        let grib2 = grib::from_bytes(&bytes[..]).unwrap();
        let (_, message) = grib2.iter().next().unwrap();
        let (ni, nj) = message.grid_shape().unwrap();
        let points: Vec<(f64, f64)> = message.latlons_unchecked().unwrap().collect();
        let f = read(bytes).unwrap();
        let Shape::Lambert(l) = &f.grid.shape else {
            panic!("not a Lambert grid");
        };
        for (i, j) in [(0, 0), (10, 20), (33, 41), (20, 5)] {
            let (a, b) = (points[j * ni + i], points[(j + 1) * ni + i]);
            let (p1, p2, dl) = (a.0.to_radians(), b.0.to_radians(), (b.1 - a.1).to_radians());
            let bearing =
                (dl.sin() * p2.cos()).atan2(p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos());
            assert!(
                (bearing - l.turn(a.1)).abs() < 1e-3,
                "{i},{j}: {bearing} {}",
                l.turn(a.1)
            );
        }
        assert!(nj > 41);
    }

    proptest::proptest! {
        #[test]
        fn never_panics(mut bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..2000),
                        at in 0usize..812) {
            // Damage a real file, or read noise that starts like one.
            let mut real = PUGET.to_vec();
            if let Some(b) = real.get_mut(at) {
                *b ^= bytes.first().copied().unwrap_or(1).max(1);
            }
            let _ = read(&real);
            bytes.splice(0..0, *b"GRIB");
            let _ = read(&bytes);
        }
    }
}
