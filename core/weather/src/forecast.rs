//! A wind forecast on a latitude/longitude grid, and what it says at a place and time.

use crate::lambert::Lambert;
use units::MS_PER_KNOT;

/// A forecast's grid, `ni` columns by `nj` rows: the value at point (i, j) is at `j * ni + i`.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub ni: usize,
    pub nj: usize,
    pub shape: Shape,
}

/// Where a grid's points are (a Lambert grid has no spacing in degrees to misread).
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A regular latitude/longitude grid (GFS's): point (i, j) is at `lat0 + j * dlat`,
    /// `lon0 + i * dlon`. Longitudes may run past 180 (GFS uses 0 to 360).
    LatLon {
        lat0: f64,
        lon0: f64,
        /// Degrees between rows (negative when the rows run north to south, as GFS's do).
        dlat: f64,
        /// Degrees between columns, eastwards.
        dlon: f64,
    },
    /// A Lambert conformal grid (HRRR's): where a place falls on it comes from the projection.
    Lambert(Lambert),
}

impl Grid {
    /// Round the whole world (the overview's 1 degree grid, 360 columns): the last column is
    /// followed by the first, so there's no gap at 0 degrees.
    pub fn global(&self) -> bool {
        matches!(self.shape, Shape::LatLon { dlon, .. } if (self.ni as f64 * dlon - 360.0).abs() < 1e-6)
    }

    /// The largest latitude/longitude box inside the grid: west, south, east, north. For a
    /// regular grid its edges; for a Lambert one, whose edges slant, the innermost of each.
    pub fn inner_box(&self) -> (f64, f64, f64, f64) {
        let l = match &self.shape {
            &Shape::LatLon {
                lat0,
                lon0,
                dlat,
                dlon,
            } => {
                let lat_end = lat0 + (self.nj.saturating_sub(1)) as f64 * dlat;
                let lon_end = lon0 + (self.ni.saturating_sub(1)) as f64 * dlon;
                return (lon0, lat0.min(lat_end), lon_end, lat0.max(lat_end));
            }
            Shape::Lambert(l) => l,
        };
        let (ni, nj) = (
            self.ni.saturating_sub(1) as f64,
            self.nj.saturating_sub(1) as f64,
        );
        let edge = |from: (f64, f64), to: (f64, f64)| -> Vec<(f64, f64)> {
            (0..=16)
                .filter_map(|k| {
                    let f = f64::from(k) / 16.0;
                    l.lat_lon(from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f)
                })
                .collect()
        };
        let (first_row, last_row) = (edge((0.0, 0.0), (ni, 0.0)), edge((0.0, nj), (ni, nj)));
        let (first_col, last_col) = (edge((0.0, 0.0), (0.0, nj)), edge((ni, 0.0), (ni, nj)));
        let mean = |e: &[(f64, f64)], k: usize| {
            e.iter()
                .map(|p| if k == 0 { p.0 } else { p.1 })
                .sum::<f64>()
                / e.len().max(1) as f64
        };
        let (south_edge, north_edge) = if mean(&first_row, 0) <= mean(&last_row, 0) {
            (&first_row, &last_row)
        } else {
            (&last_row, &first_row)
        };
        let (west_edge, east_edge) = if mean(&first_col, 1) <= mean(&last_col, 1) {
            (&first_col, &last_col)
        } else {
            (&last_col, &first_col)
        };
        let most = |e: &[(f64, f64)], k: usize| {
            e.iter()
                .map(|p| if k == 0 { p.0 } else { p.1 })
                .fold(f64::MIN, f64::max)
        };
        let least = |e: &[(f64, f64)], k: usize| {
            e.iter()
                .map(|p| if k == 0 { p.0 } else { p.1 })
                .fold(f64::MAX, f64::min)
        };
        (
            most(west_edge, 1),
            most(south_edge, 0),
            least(east_edge, 1),
            least(north_edge, 0),
        )
    }

    /// Where a place falls on the grid, as fractional (i, j); None outside it.
    fn at(&self, lat: f64, lon: f64) -> Option<(f64, f64)> {
        if !(lat.is_finite() && lon.is_finite()) {
            return None;
        }
        let inside = |f: f64, n: usize| f >= 0.0 && f <= (n.saturating_sub(1)) as f64;
        let (lat0, lon0, dlat, dlon) = match &self.shape {
            Shape::Lambert(l) => {
                let (fi, fj) = l.ij(lat, lon)?;
                return (inside(fi, self.ni) && inside(fj, self.nj)).then_some((fi, fj));
            }
            &Shape::LatLon {
                lat0,
                lon0,
                dlat,
                dlon,
            } => (lat0, lon0, dlat, dlon),
        };
        if dlon <= 0.0 || dlat == 0.0 {
            return None;
        }
        let fi = (lon - lon0).rem_euclid(360.0) / dlon;
        let fj = (lat - lat0) / dlat;
        let inside_i = inside(fi, self.ni) || (self.global() && fi < self.ni as f64);
        (inside_i && inside(fj, self.nj)).then_some((fi, fj))
    }
}

/// The forecast for one time.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub valid_unix: f64,
    /// Metres per second, towards the east and the north, one per grid point (NaN: none).
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    /// Gusts, metres per second, where the file has them.
    pub gust: Option<Vec<f32>>,
}

/// A forecast: its grid, when it was made, and its steps in time order.
#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    pub grid: Grid,
    /// When the forecast was made (the model's run), unix seconds.
    pub ref_unix: f64,
    /// Who made it (WMO centre: 7 is NOAA's NCEP, 98 ECMWF).
    pub centre: u16,
    pub steps: Vec<Step>,
}

/// The wind at a place and time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wind {
    /// Metres per second, towards the east and the north.
    pub u: f64,
    pub v: f64,
    pub gust_ms: Option<f64>,
}

impl Wind {
    pub fn ms(&self) -> f64 {
        self.u.hypot(self.v)
    }

    pub fn kn(&self) -> f64 {
        self.ms() / MS_PER_KNOT
    }

    /// Where it blows from, degrees true (0 from the north, 90 from the east).
    pub fn from_deg(&self) -> f64 {
        (-self.u).atan2(-self.v).to_degrees().rem_euclid(360.0)
    }

    pub fn gust_kn(&self) -> Option<f64> {
        self.gust_ms.map(|g| g / MS_PER_KNOT)
    }
}

/// A grid point to draw a barb at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Barb {
    pub lat: f64,
    pub lon: f64,
    pub wind: Wind,
}

/// A single step stands for this long either side of its time.
const ONE_STEP_S: f64 = 1.5 * 3600.0;

impl Forecast {
    pub fn first_unix(&self) -> f64 {
        self.steps.first().map_or(0.0, |s| s.valid_unix)
    }

    pub fn last_unix(&self) -> f64 {
        self.steps.last().map_or(0.0, |s| s.valid_unix)
    }

    /// The steps either side of a time and how far between them (0 at the first); None outside
    /// the forecast.
    fn bracket(&self, t: f64) -> Option<(&Step, &Step, f64)> {
        if !t.is_finite() {
            return None;
        }
        if let [only] = self.steps.as_slice() {
            return ((t - only.valid_unix).abs() <= ONE_STEP_S).then_some((only, only, 0.0));
        }
        self.steps.windows(2).find_map(|w| match w {
            [a, b] if t >= a.valid_unix && t <= b.valid_unix => {
                let span = b.valid_unix - a.valid_unix;
                let w = if span > 0.0 {
                    (t - a.valid_unix) / span
                } else {
                    0.0
                };
                Some((a, b, w))
            }
            _ => None,
        })
    }

    /// The wind at grid point (i, j) of a step.
    fn point(&self, step: &Step, i: usize, j: usize) -> Option<(f64, f64, Option<f64>)> {
        let k = j.checked_mul(self.grid.ni)?.checked_add(i)?;
        let u = f64::from(*step.u.get(k)?);
        let v = f64::from(*step.v.get(k)?);
        if !(u.is_finite() && v.is_finite()) {
            return None;
        }
        let gust = step
            .gust
            .as_ref()
            .and_then(|g| g.get(k))
            .map(|&g| f64::from(g))
            .filter(|g| g.is_finite());
        Some((u, v, gust))
    }

    /// A step's wind between grid points (bilinear on U and V).
    fn sample(&self, step: &Step, fi: f64, fj: f64) -> Option<Wind> {
        let (i0, j0) = (fi.floor() as usize, fj.floor() as usize);
        let i1 = if self.grid.global() {
            (i0 + 1) % self.grid.ni.max(1)
        } else {
            (i0 + 1).min(self.grid.ni.saturating_sub(1))
        };
        let j1 = (j0 + 1).min(self.grid.nj.saturating_sub(1));
        let (wi, wj) = (fi - i0 as f64, fj - j0 as f64);
        let corners = [
            (self.point(step, i0, j0)?, (1.0 - wi) * (1.0 - wj)),
            (self.point(step, i1, j0)?, wi * (1.0 - wj)),
            (self.point(step, i0, j1)?, (1.0 - wi) * wj),
            (self.point(step, i1, j1)?, wi * wj),
        ];
        let (mut u, mut v, mut gust, mut gusts) = (0.0, 0.0, 0.0, 0);
        for ((cu, cv, cg), w) in corners {
            u += cu * w;
            v += cv * w;
            if let Some(g) = cg {
                gust += g * w;
                gusts += 1;
            }
        }
        Some(Wind {
            u,
            v,
            gust_ms: (gusts == 4).then_some(gust),
        })
    }

    fn blend(&self, a: &Step, b: &Step, w: f64, fi: f64, fj: f64) -> Option<Wind> {
        let wa = self.sample(a, fi, fj)?;
        if w == 0.0 {
            return Some(wa);
        }
        let wb = self.sample(b, fi, fj)?;
        Some(Wind {
            u: wa.u + (wb.u - wa.u) * w,
            v: wa.v + (wb.v - wa.v) * w,
            gust_ms: wa
                .gust_ms
                .zip(wb.gust_ms)
                .map(|(ga, gb)| ga + (gb - ga) * w),
        })
    }

    /// The wind at a place and time (unix seconds); None outside the forecast's area or time.
    pub fn wind_at(&self, lat: f64, lon: f64, t: f64) -> Option<Wind> {
        let (fi, fj) = self.grid.at(lat, lon)?;
        let (a, b, w) = self.bracket(t)?;
        self.blend(a, b, w, fi, fj)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3 x 2 grid from 47 N, 236 E (124 W), 1 degree apart, rows northwards.
    fn forecast(steps: Vec<Step>) -> Forecast {
        Forecast {
            grid: Grid {
                ni: 3,
                nj: 2,
                shape: Shape::LatLon {
                    lat0: 47.0,
                    lon0: 236.0,
                    dlat: 1.0,
                    dlon: 1.0,
                },
            },
            ref_unix: 0.0,
            centre: 7,
            steps,
        }
    }

    fn step(t: f64, u: f32, v: f32) -> Step {
        Step {
            valid_unix: t,
            u: vec![u; 6],
            v: vec![v; 6],
            gust: None,
        }
    }

    #[test]
    fn directions_are_where_the_wind_comes_from() {
        let from = |u, v| {
            Wind {
                u,
                v,
                gust_ms: None,
            }
            .from_deg()
            .round()
        };
        // Blowing towards the south is a north wind, and so on round.
        assert_eq!(from(0.0, -5.0), 0.0);
        assert_eq!(from(-5.0, 0.0), 90.0);
        assert_eq!(from(0.0, 5.0), 180.0);
        assert_eq!(from(5.0, 0.0), 270.0);
        let w = Wind {
            u: 3.0,
            v: 4.0,
            gust_ms: Some(10.0),
        };
        assert!((w.kn() - 5.0 / MS_PER_KNOT).abs() < 1e-9);
        assert!((w.gust_kn().unwrap() - 10.0 / MS_PER_KNOT).abs() < 1e-9);
    }

    #[test]
    fn between_points_and_steps() {
        let mut first = step(0.0, 0.0, 0.0);
        // The east column blows 10 m/s eastwards.
        for k in [2, 5] {
            first.u[k] = 10.0;
        }
        let f = forecast(vec![first, step(3600.0, 0.0, 10.0)]);
        // Halfway between the middle and east columns (123.5 W), at the first step.
        let w = f.wind_at(47.5, -122.5, 0.0).unwrap();
        assert!((w.u - 5.0).abs() < 1e-9 && w.v.abs() < 1e-9);
        // Half an hour on, halfway to the second step's northward wind.
        let w = f.wind_at(47.5, -122.5, 1800.0).unwrap();
        assert!((w.u - 2.5).abs() < 1e-9 && (w.v - 5.0).abs() < 1e-9);
        // Outside the area or the time: nothing.
        assert!(f.wind_at(46.9, -123.0, 0.0).is_none());
        assert!(f.wind_at(47.5, -121.9, 0.0).is_none());
        assert!(f.wind_at(47.5, -123.0, 3601.0).is_none());
        assert!(f.wind_at(47.5, -123.0, f64::NAN).is_none());
    }

    #[test]
    fn one_step_stands_for_an_hour_and_a_half_each_way() {
        let f = forecast(vec![step(10_000.0, 1.0, 1.0)]);
        assert!(f.wind_at(47.5, -123.0, 10_000.0 - 5000.0).is_some());
        assert!(f.wind_at(47.5, -123.0, 10_000.0 + 6000.0).is_none());
    }

    #[test]
    fn a_missing_value_is_no_wind_there() {
        let mut s = step(0.0, 1.0, 1.0);
        s.u[0] = f32::NAN;
        let f = forecast(vec![s]);
        assert!(f.wind_at(47.0, -124.0, 0.0).is_none());
        assert!(f.wind_at(48.0, -122.0, 0.0).is_some());
    }
}
