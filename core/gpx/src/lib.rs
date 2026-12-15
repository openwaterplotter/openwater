//! GPX 1.1 for chartcore (FR-NAV-007, ADR-0009): the file format markers, routes and tracks are
//! kept in on the device and exchanged with other apps.
//!
//! - [`read`] turns a file's text into a [`Gpx`], or an [`Error`]. It never panics, whatever
//!   the input (FR-DAT-009). What it doesn't know (extensions, elevation, links) is
//!   skipped, and so is a point with no usable position, so one bad point doesn't lose a file.
//! - [`write()`] does the reverse.
//!
//! GPX calls a marker a *waypoint* (`wpt`) and keeps routes (`rte`, of `rtept`) and tracks
//! (`trk`, of segments `trkseg` of `trkpt`) apart (docs/11).
//!
//! ```
//! let text = gpx::write(&gpx::Gpx {
//!     waypoints: vec![gpx::Point { lat: 47.7, lon: -122.4, ..Default::default() }],
//!     ..Default::default()
//! });
//! let back = gpx::read(&text)?;
//! assert_eq!(back.waypoints.len(), 1);
//! # Ok::<(), gpx::Error>(())
//! ```

// Parsers never panic on input (hard rule 5): the usual ways to panic, and integer arithmetic
// that can overflow or divide by zero, are compile errors outside tests. The same lints are in
// every parser crate (nmea0183, n2k, ais, gpx, tz) and enc's modules that read chart files.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::arithmetic_side_effects
    )
)]

mod read;
mod time;
mod write;

pub use read::read;
pub use time::{format_time, parse_time};
pub use write::write;

/// A GPX file's contents.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gpx {
    /// The file's own name (`metadata/name`).
    pub name: Option<String>,
    /// When the file was made, unix seconds (`metadata/time`).
    pub time: Option<f64>,
    /// Markers.
    pub waypoints: Vec<Point>,
    pub routes: Vec<Route>,
    pub tracks: Vec<Track>,
}

/// A place: a marker, a route point or a track point (GPX's `wptType`, which all three are).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
    /// When, unix seconds (GPX: UTC, ISO 8601).
    pub time: Option<f64>,
    pub name: Option<String>,
    pub desc: Option<String>,
    /// Its symbol's name, as other apps write it ("Fishing Area", "Anchor").
    pub sym: Option<String>,
    /// Its classification (GPX `type`): OpenWater writes its own icon name here.
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Route {
    pub name: Option<String>,
    pub desc: Option<String>,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub name: Option<String>,
    pub desc: Option<String>,
    /// Unbroken runs of points; a gap (the recording stopped, the GPS lost) starts a new one.
    pub segments: Vec<Vec<Point>>,
}

/// Why a file couldn't be read.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("not readable as XML: {0}")]
    Xml(String),
    #[error("not a GPX file")]
    NotGpx,
}
