//! The station bundle: every NOAA tide station, in one file made by `tools/tides/build-bundle.py`
//! (`data/stations.json`). The app reads it, so tides need no internet; it can be refreshed from
//! the tool a few times a year. [`Bundle::nearest`] finds the stations around a place, and
//! [`Bundle::height`] and [`Bundle::extremes`] predict any of them, reference or subordinate.
//!
//! Untrusted input like the other parsers: errors, never panics.

use std::collections::HashMap;

use serde::Deserialize;

use crate::subordinate::{HeightRule, HeightUnit, Offset, Subordinate};
use crate::{Constituent, Extreme, Harmonic, Station, constituents};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a tide station bundle: {0}")]
    Json(String),
    #[error("the bundle is version {0}; this app reads version 1")]
    Version(u32),
    #[error("{0} is not a usable number")]
    Number(&'static str),
}

#[derive(Deserialize)]
struct File {
    version: u32,
    constituents: Vec<String>,
    harmonic: Vec<ReferenceEntry>,
    subordinate: Vec<SubordinateEntry>,
}
#[derive(Deserialize)]
struct ReferenceEntry {
    id: String,
    name: String,
    state: String,
    lat: f64,
    lon: f64,
    msl: f64,
    /// Average high water and average higher high water above MLLW, metres, where NOAA has them.
    #[serde(default)]
    mhw: Option<f64>,
    #[serde(default)]
    mhhw: Option<f64>,
    /// (index into the bundle's constituent names, amplitude m, phase degrees)
    c: Vec<(usize, f64, f64)>,
}
#[derive(Deserialize)]
struct SubordinateEntry {
    id: String,
    name: String,
    state: String,
    lat: f64,
    lon: f64,
    #[serde(rename = "ref")]
    reference: String,
    rule: String,
    hh: f64,
    hl: f64,
    th: f64,
    tl: f64,
}

/// A station of either kind.
#[derive(Debug, Clone)]
pub enum Kind {
    /// Has constants of its own.
    Reference(Station),
    /// Follows a reference station by offsets.
    Subordinate(Subordinate),
}

#[derive(Debug, Clone)]
pub struct Entry {
    /// Two-letter state or territory code, as NOAA lists it (may be empty).
    pub state: String,
    pub kind: Kind,
    /// A reference station's mean high water and mean higher high water ([`Levels`]).
    mhw: Option<f64>,
    mhhw: Option<f64>,
}

/// The levels charted heights are measured from, in metres above MLLW (FR-ENV-001): a bridge's
/// clearance is from average high water, where a depth is from MLLW.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// Mean sea level.
    pub msl: f64,
    /// Mean high water.
    pub mhw: Option<f64>,
    /// Mean higher high water.
    pub mhhw: Option<f64>,
}

impl Entry {
    pub fn id(&self) -> &str {
        match &self.kind {
            Kind::Reference(s) => &s.id,
            Kind::Subordinate(s) => &s.id,
        }
    }
    pub fn name(&self) -> &str {
        match &self.kind {
            Kind::Reference(s) => &s.name,
            Kind::Subordinate(s) => &s.name,
        }
    }
    pub fn lat(&self) -> f64 {
        match &self.kind {
            Kind::Reference(s) => s.lat,
            Kind::Subordinate(s) => s.lat,
        }
    }
    pub fn lon(&self) -> f64 {
        match &self.kind {
            Kind::Reference(s) => s.lon,
            Kind::Subordinate(s) => s.lon,
        }
    }
    pub fn is_subordinate(&self) -> bool {
        matches!(self.kind, Kind::Subordinate(_))
    }
}

/// A station and how far it is from the place asked about.
#[derive(Debug, Clone, Copy)]
pub struct Near<'a> {
    pub entry: &'a Entry,
    pub distance_m: f64,
}

/// All the stations.
#[derive(Debug, Clone)]
pub struct Bundle {
    entries: Vec<Entry>,
    by_id: HashMap<String, usize>,
    /// Stations left out: subordinate ones whose reference station is not in the file, and any
    /// with an id already used.
    pub dropped: usize,
}

fn finite(values: &[f64], what: &'static str) -> Result<(), Error> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(Error::Number(what))
    }
}

/// Metres between two places (haversine on a sphere: ample for choosing a station).
pub(crate) fn distance_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let at = |lat, lon| latlon::LatLon { lat, lon };
    latlon::distance_m(at(lat1, lon1), at(lat2, lon2))
}

/// The bundle built into the app: `data/stations.json`, made by `tools/tides/build-bundle.py`.
const BUILTIN: &str = include_str!("../data/stations.json");

/// The date (e.g. "2026-11-01") the built-in bundle was downloaded from NOAA, for Settings →
/// About. Read from the file's header without building the stations.
pub fn builtin_generated() -> Option<&'static str> {
    #[derive(Deserialize)]
    struct Header {
        generated: String,
    }
    static GENERATED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    GENERATED
        .get_or_init(|| {
            serde_json::from_str::<Header>(BUILTIN)
                .ok()
                .map(|h| h.generated)
        })
        .as_deref()
}

impl Bundle {
    /// The bundle built into the app.
    pub fn builtin() -> Result<Bundle, Error> {
        Bundle::parse(BUILTIN)
    }

    pub fn parse(text: &str) -> Result<Bundle, Error> {
        let file: File = serde_json::from_str(text).map_err(|e| Error::Json(e.to_string()))?;
        if file.version != 1 {
            return Err(Error::Version(file.version));
        }
        let defs: Vec<_> = file
            .constituents
            .iter()
            .map(|n| constituents::find(n))
            .collect();

        let mut entries = Vec::new();
        // A station id is used once: a second with the same id would take over the first's
        // place in `by_id`. It's left out, and counted with the dropped ones.
        let mut dropped = 0;
        let mut seen = std::collections::HashSet::new();
        for r in file.harmonic {
            if !seen.insert(r.id.clone()) {
                dropped += 1;
                continue;
            }
            finite(&[r.lat, r.lon, r.msl], "a position or datum")?;
            finite(
                &[r.mhw.unwrap_or(0.0), r.mhhw.unwrap_or(0.0)],
                "a position or datum",
            )?;
            let mut list = Vec::new();
            let mut skipped = Vec::new();
            for (i, amplitude_m, phase_deg) in r.c {
                finite(&[amplitude_m, phase_deg], "an amplitude or phase")?;
                match defs.get(i) {
                    Some(Some(def)) => list.push(Constituent {
                        def,
                        amplitude: amplitude_m,
                        phase_deg,
                    }),
                    Some(None) => {
                        skipped.push(file.constituents.get(i).cloned().unwrap_or_default())
                    }
                    None => return Err(Error::Number("a constituent index")),
                }
            }
            entries.push(Entry {
                state: r.state,
                mhw: r.mhw,
                mhhw: r.mhhw,
                kind: Kind::Reference(Station {
                    id: r.id,
                    name: r.name,
                    lat: r.lat,
                    lon: r.lon,
                    tide: Harmonic {
                        constituents: list,
                        mean: r.msl,
                    },
                    skipped,
                }),
            });
        }
        let mut by_id: HashMap<String, usize> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id().to_string(), i))
            .collect();

        for s in file.subordinate {
            finite(&[s.lat, s.lon], "a position")?;
            let rule = HeightRule::from_letter(&s.rule).ok_or(Error::Number("a height rule"))?;
            let high = Offset::checked(Some(s.th), Some(s.hh), rule, HeightUnit::Metres)
                .map_err(Error::Number)?;
            let low = Offset::checked(Some(s.tl), Some(s.hl), rule, HeightUnit::Metres)
                .map_err(Error::Number)?;
            let follows_a_reference = by_id
                .get(&s.reference)
                .and_then(|&i| entries.get(i))
                .is_some_and(|e| matches!(e.kind, Kind::Reference(_)));
            if !follows_a_reference || by_id.contains_key(&s.id) {
                dropped += 1;
                continue;
            }
            by_id.insert(s.id.clone(), entries.len());
            entries.push(Entry {
                state: s.state,
                mhw: None,
                mhhw: None,
                kind: Kind::Subordinate(Subordinate {
                    id: s.id,
                    name: s.name,
                    lat: s.lat,
                    lon: s.lon,
                    reference_id: s.reference,
                    rule,
                    high,
                    low,
                }),
            });
        }
        Ok(Bundle {
            entries,
            by_id,
            dropped,
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.by_id.get(id).and_then(|&i| self.entries.get(i))
    }

    /// Up to `limit` stations within `max_m` metres of the place, nearest first.
    pub fn nearest(&self, lat: f64, lon: f64, max_m: f64, limit: usize) -> Vec<Near<'_>> {
        let mut found: Vec<Near<'_>> = self
            .entries
            .iter()
            .map(|entry| Near {
                entry,
                distance_m: distance_m(lat, lon, entry.lat(), entry.lon()),
            })
            .filter(|n| n.distance_m <= max_m)
            .collect();
        found.sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m));
        found.truncate(limit);
        found
    }

    /// The reference station a subordinate one follows.
    fn reference_of(&self, s: &Subordinate) -> Option<&Station> {
        match &self.get(&s.reference_id)?.kind {
            Kind::Reference(r) => Some(r),
            Kind::Subordinate(_) => None,
        }
    }

    /// The height above MLLW in metres at `unix` seconds at station `id`.
    pub fn height(&self, id: &str, unix: f64) -> Option<f64> {
        match &self.get(id)?.kind {
            Kind::Reference(s) => Some(s.height(unix)),
            Kind::Subordinate(s) => s.height(self.reference_of(s)?, unix),
        }
    }

    /// The heights at many times at station `id`, for a curve: use this, not [`Bundle::height`]
    /// in a loop, which is slow at a subordinate station.
    pub fn heights(&self, id: &str, times: &[f64]) -> Option<Vec<Option<f64>>> {
        match &self.get(id)?.kind {
            Kind::Reference(s) => Some(times.iter().map(|&t| Some(s.height(t))).collect()),
            Kind::Subordinate(s) => Some(s.heights(self.reference_of(s)?, times)),
        }
    }

    /// The levels at station `id`. A subordinate station's are its reference's, moved by its
    /// offsets as its highs and lows are; sea level halfway between the two.
    pub fn levels(&self, id: &str) -> Option<Levels> {
        let entry = self.get(id)?;
        match &entry.kind {
            Kind::Reference(s) => Some(Levels {
                msl: s.tide.mean,
                mhw: entry.mhw,
                mhhw: entry.mhhw,
            }),
            Kind::Subordinate(s) => {
                let reference = self.levels(&s.reference_id)?;
                let moved = |level: f64, by: f64| match s.rule {
                    HeightRule::Ratio => level * by,
                    HeightRule::Fixed => level + by,
                };
                Some(Levels {
                    msl: (moved(reference.msl, s.high.height) + moved(reference.msl, s.low.height))
                        / 2.0,
                    mhw: reference.mhw.map(|l| moved(l, s.high.height)),
                    mhhw: reference.mhhw.map(|l| moved(l, s.high.height)),
                })
            }
        }
    }

    /// The highs and lows from `from` to `to` (unix seconds) at station `id`.
    pub fn extremes(&self, id: &str, from: f64, to: f64) -> Option<Vec<Extreme>> {
        match &self.get(id)?.kind {
            Kind::Reference(s) => Some(s.extremes(from, to)),
            Kind::Subordinate(s) => Some(s.extremes(self.reference_of(s)?, from, to)),
        }
    }
}
