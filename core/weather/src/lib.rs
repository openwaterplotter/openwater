//! Wind forecasts for the chart (FR-ENV-003, ADR-0010).
//!
//! - [`read`] turns a GRIB2 file into a [`Forecast`]: the 10 m wind (and gusts, where the file
//!   has them) on a latitude/longitude grid, step by step. It never panics, whatever the input
//!   (FR-DAT-009).
//! - [`Forecast::wind_at`] gives the wind at a place and time, between grid points and steps;
//!   [`mosaic::barbs`] the grid points in a box to draw barbs at.
//! - [`gfs`] makes the addresses of NOAA GFS forecasts, cut to an area (NOMADS' GRIB filter).
//!
//! Wind is kept as GRIB has it, U (towards the east) and V (towards the north) in metres per
//! second, and interpolated that way, so a direction turning through north stays smooth.
//!
//! ```
//! let forecast = weather::read(include_bytes!("../testdata/gfs-2026110912-f003-puget.grb2"))?;
//! let wind = forecast.wind_at(47.6, -122.4, forecast.first_unix()).expect("inside");
//! assert!(wind.kn() >= 0.0 && wind.from_deg() < 360.0);
//! # Ok::<(), weather::Error>(())
//! ```

// Reading must not be able to panic on input, so the usual ways to panic are compile errors
// here (tests may still use them).
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

mod forecast;
pub mod gfs;
pub mod lambert;
pub mod mosaic;
// The GRIB reader, untrusted input, also denies integer arithmetic that can overflow or divide
// by zero, as the parser crates do. The others work on what it has read.
#[cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]
mod read;

pub use forecast::{Barb, Forecast, Grid, Shape, Step, Wind};
pub use read::read;

/// Why a file couldn't be read, in words for the person who chose it.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("This isn't a GRIB weather file.")]
    NotGrib,
    #[error("This is an older kind of GRIB file (GRIB1), which the app can't read yet.")]
    Edition1,
    #[error("This GRIB file has no wind in it.")]
    NoWind,
    #[error("This GRIB file's map grid isn't one the app can read yet.")]
    Grid,
    #[error("This GRIB file is too big.")]
    TooBig,
    #[error("This GRIB file is damaged ({0}).")]
    Damaged(String),
}
