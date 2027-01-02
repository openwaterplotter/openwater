//! enc: reads S-57 ENC cells (ADR-0003). The base edition of a cell with its updates
//! applied, the object classes in [`catalogue`], and feature geometry.
//!
//! ```no_run
//! let cell = enc::read_file("testdata/enc/US5SEAGK/US5SEAGK.000")?;
//! for f in cell.features.iter().filter(|f| f.class == Some("DEPARE")) {
//!     println!("{:?} {:?}", f.attr("DRVAL1"), f.geometry);
//! }
//! # Ok::<(), enc::Error>(())
//! ```
//!
//! Cells come from outside (downloads, USB sticks), so reading never panics: every problem
//! is an [`Error`] (FR-DAT-009; checked by the lints below).

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

pub mod ahead;
pub mod catalogue;
mod cities;
pub mod compile;
pub mod coverage;
pub mod datum;
mod depth_numbers;
pub mod detail;
pub mod enlarged;
pub mod explain;
pub mod geo;
// The modules that read chart files, untrusted input, also deny unchecked integer arithmetic
// (overflow, division by zero). The others work on what these have read.
#[cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]
pub mod geometry;
#[cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]
pub mod iso8211;
pub mod mbtiles;
pub mod names;
pub mod objects;
mod pack;
pub mod palette;
pub mod plan;
pub mod portrayal;
mod repeated_names;
mod rooms;
#[cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]
pub mod s57;
pub mod style;
pub mod symbols;
pub mod tile;
pub mod update;
mod water;

use std::path::Path;

pub use geometry::{Geometry, Pos};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("file ends too early: {0}")]
    Truncated(&'static str),
    #[error("not valid S-57: {0}")]
    Malformed(&'static str),
    #[error("no dataset parameters (DSPM) in the cell")]
    NoParams,
    #[error("update files out of order: have update {have}, next file is update {got}")]
    UpdateOrder { have: u32, got: u32 },
    #[error("update file is for edition {got}, but the chart is edition {have}")]
    UpdateEdition { have: u32, got: u32 },
    #[error("the chart has been withdrawn by its publisher")]
    Cancelled,
    #[error("update targets record version {update}, but the record is at version {current}")]
    UpdateVersion { current: u16, update: u16 },
    #[error("update modifies a {0} that doesn't exist")]
    UpdateTarget(&'static str),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// One charted object.
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    /// Object class code (OBJL).
    pub code: u16,
    /// Acronym, e.g. "DEPARE", for the classes in [`catalogue`].
    pub class: Option<&'static str>,
    /// Attributes by acronym, for the attributes in [`catalogue`]. Values as text, as stored.
    pub attrs: Vec<(&'static str, String)>,
    /// The other attributes, by attribute code: kept so nothing the chart says is lost, for
    /// the sailors who want every detail.
    pub other: Vec<(u16, String)>,
    pub geometry: Geometry,
}

impl Feature {
    pub fn attr(&self, acronym: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(a, _)| *a == acronym)
            .map(|(_, v)| v.as_str())
    }

    /// A numeric attribute, e.g. DRVAL1 (depth range value 1, metres).
    pub fn number(&self, acronym: &str) -> Option<f64> {
        self.attr(acronym)?.trim().parse().ok()
    }
}

/// A read cell.
#[derive(Debug, Clone)]
pub struct Cell {
    /// Edition and update numbers, dates, as in the dataset header (after updates).
    pub id: s57::DatasetId,
    /// Compilation scale, e.g. 12000 for 1:12,000.
    pub scale: u32,
    /// What depths (SDAT) and heights (VDAT) are measured from, as VERDAT codes
    /// ([`catalogue::vertical_datum`]), e.g. 12 for mean lower low water. Parts of the cell
    /// may say otherwise: M_SDAT areas (see [`Cell::sounding_datum_at`]).
    pub sounding_datum: u8,
    pub vertical_datum: u8,
    pub features: Vec<Feature>,
}

impl Cell {
    /// The sounding datum at `p`: the M_SDAT area it's in, else the cell's own.
    pub fn sounding_datum_at(&self, p: Pos) -> u8 {
        self.features
            .iter()
            .filter(|f| f.class == Some("M_SDAT"))
            .find_map(|f| match &f.geometry {
                Geometry::Area(rings) if coverage::contains(std::slice::from_ref(rings), p) => {
                    f.number("VERDAT").and_then(|v| u8::try_from(v as i64).ok())
                }
                _ => None,
            })
            .unwrap_or(self.sounding_datum)
    }
}

/// Read a base cell (`X.000`) and apply the update files found next to it in order, stopping
/// at the first number that's missing. A re-issued base already includes the updates up to its
/// own update number, so the first file looked for is the one after: `X.001` for a new
/// edition, `X.004` for a re-issue that includes update 3. An update file left over from
/// another edition isn't this chart's: reading stops there, as at a missing one.
pub fn read_file(path: impl AsRef<Path>) -> Result<Cell, Error> {
    let path = path.as_ref();
    let base = std::fs::read(path)?;
    let mut ds = s57::decode(&iso8211::records(&base)?)?;
    // Update numbers have three digits (the file extension).
    while let Some(next) = ds.id.update.checked_add(1).filter(|n| *n < 1000) {
        let bytes = match std::fs::read(path.with_extension(format!("{next:03}"))) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.into()),
        };
        match s57::apply_update(&mut ds, &iso8211::records(&bytes)?) {
            Ok(()) => {}
            // Checked before anything is applied, so the chart is as it was.
            Err(Error::UpdateEdition { .. }) => break,
            Err(e) => return Err(e),
        }
    }
    cell(ds)
}

/// Read only the base edition of a cell, ignoring any update files.
pub fn read_base_file(path: impl AsRef<Path>) -> Result<Cell, Error> {
    read(&std::fs::read(path)?)
}

/// Read a base cell from bytes (no updates).
pub fn read(bytes: &[u8]) -> Result<Cell, Error> {
    read_with_updates(bytes, &[])
}

/// Read a base cell and apply update files, which must be in order (the one after the base's
/// own update number first, `.001` for a new edition) and for the base's edition.
pub fn read_with_updates(base: &[u8], updates: &[&[u8]]) -> Result<Cell, Error> {
    let mut ds = s57::decode(&iso8211::records(base)?)?;
    for update in updates {
        s57::apply_update(&mut ds, &iso8211::records(update)?)?;
    }
    cell(ds)
}

/// The chart from a decoded dataset, its updates applied.
fn cell(ds: s57::Dataset) -> Result<Cell, Error> {
    let params = ds.params.ok_or(Error::NoParams)?;
    let features = ds
        .features_in_order()
        .map(|f| Feature {
            code: f.objl,
            class: catalogue::class(f.objl),
            attrs: f
                .attrs
                .iter()
                .filter_map(|(code, v)| Some((catalogue::attribute(*code)?, v.clone())))
                .collect(),
            other: f
                .attrs
                .iter()
                .filter(|(code, _)| catalogue::attribute(*code).is_none())
                .cloned()
                .collect(),
            geometry: geometry::build(f, &ds, &params),
        })
        .collect();
    Ok(Cell {
        id: ds.id.clone(),
        scale: params.scale,
        sounding_datum: params.sounding_datum,
        vertical_datum: params.vertical_datum,
        features,
    })
}
