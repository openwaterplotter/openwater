//! Reading an ENC cell (S-57: a base file `X.000` with its updates `X.001`, `X.002`...) with the
//! core's own reader, so the page shows what the app reads. All of a cell goes to the page at
//! once: the largest of NOAA's is a few MB.

use std::path::{Path, PathBuf};

use enc::compile::{bounds, cell_zooms};
use enc::portrayal::{centre_lat, scamin_zoom};
use enc::{Geometry, Pos, coverage, iso8211, s57};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Cell {
    pub name: String,
    pub edition: u32,
    pub update: u32,
    /// YYYYMMDD, as stored.
    pub issue_date: String,
    pub update_date: String,
    /// INTU: 1 overview to 6 berthing.
    pub intended_use: u8,
    pub scale: u32,
    /// What depths and heights are measured from.
    pub sounding_datum: String,
    pub vertical_datum: String,
    /// [west, south, east, north] of everything in it. None: nothing in it has a place.
    pub bounds: Option<[f64; 4]>,
    /// The same of where it has data (M_COVR).
    pub coverage: Option<[f64; 4]>,
    /// The first and last zoom levels the app makes tiles of it for.
    pub zooms: [u8; 2],
    /// Bytes, the base file's.
    pub size: u64,
    pub updates: Vec<Update>,
    /// Why the app can't use this chart: an update that can't be applied. The cell is then as it
    /// was before that update.
    pub refused: Option<String>,
    pub objects: Vec<Object>,
}

/// An update file next to the base file.
#[derive(Debug, Serialize)]
pub struct Update {
    pub number: u32,
    pub size: u64,
    /// Its issue date (YYYYMMDD), when it applies.
    pub date: Option<String>,
    /// Why it doesn't apply.
    pub problem: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Object {
    /// Object class (OBJL).
    pub code: u16,
    /// The acronym the app's reader has for it. None: the app doesn't read this class.
    pub class: Option<&'static str>,
    pub kind: Kind,
    /// Longitude, latitude, longitude, latitude...: one part for points; for an area its outline,
    /// then its holes.
    pub parts: Vec<Vec<f64>>,
    /// Meters, one for each point of a sounding.
    pub depths: Vec<f64>,
    pub attributes: Vec<(Attribute, String)>,
    /// The map zoom that its display limit (SCAMIN) comes to.
    pub minz: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// No place of its own: it groups other objects, or is about the whole cell.
    None,
    Point,
    Line,
    Area,
}

/// An acronym for those the app's reader knows, else the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(untagged)]
pub enum Attribute {
    Read(&'static str),
    NotRead(u16),
}

/// A cell the app refuses for one of its updates, as it was before that update.
pub fn before_refusal(path: &Path) -> Result<enc::Cell, enc::Error> {
    let base = std::fs::read(path)?;
    let files = apply(&base, path)?.files;
    let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    enc::read_with_updates(&base, &files)
}

/// The cell with its updates applied, or its base file only.
pub fn read(path: &Path, with_updates: bool) -> Result<Cell, enc::Error> {
    let base = std::fs::read(path)?;
    let Applied {
        updates,
        files,
        refused,
    } = apply(&base, path)?;
    let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let cell = enc::read_with_updates(&base, if with_updates { &files } else { &[] })?;

    let lat = centre_lat(&cell);
    let zooms = cell_zooms(&cell);
    let real = |b: [f64; 4]| (b[0] <= b[2]).then_some(b);
    Ok(Cell {
        edition: cell.id.edition,
        update: cell.id.update,
        intended_use: cell.id.intended_use,
        scale: cell.scale,
        sounding_datum: enc::datum::named(cell.sounding_datum),
        vertical_datum: enc::datum::named(cell.vertical_datum),
        bounds: real(bounds(&cell)),
        coverage: real(coverage::bbox(&coverage::of_cell(&cell))),
        zooms: [*zooms.start(), *zooms.end()],
        size: base.len() as u64,
        updates,
        refused,
        objects: cell.features.into_iter().map(|f| object(f, lat)).collect(),
        name: cell.id.name,
        issue_date: cell.id.issue_date,
        update_date: cell.id.update_date,
    })
}

struct Applied {
    updates: Vec<Update>,
    /// The contents of those that apply, in order.
    files: Vec<Vec<u8>>,
    refused: Option<String>,
}

/// Which updates apply, one by one, by the rules of [`enc::read_file`], which only says how it
/// ended.
fn apply(base: &[u8], path: &Path) -> Result<Applied, enc::Error> {
    let mut chart = s57::decode(&iso8211::records(base)?)?;
    let included = chart.id.update;
    let (mut updates, mut files) = (Vec::new(), Vec::new());
    let (mut stopped, mut refused) = (false, None);
    for (number, file) in update_files(path)? {
        let bytes = std::fs::read(&file)?;
        let mut update = Update {
            number,
            size: bytes.len() as u64,
            date: None,
            problem: None,
        };
        let next = chart.id.update.saturating_add(1);
        if number <= included {
            update.problem = Some("already in the base file".into());
        } else if stopped {
            update.problem = Some("one before it doesn't apply".into());
        } else if number != next {
            update.problem = Some(format!("update {next} is missing"));
            stopped = true;
        } else {
            match iso8211::records(&bytes).and_then(|r| s57::apply_update(&mut chart, &r)) {
                Ok(()) => {
                    update.date = Some(chart.id.issue_date.clone());
                    files.push(bytes);
                }
                Err(e) => {
                    // One of another edition is left over, and no fault of this chart.
                    if !matches!(e, enc::Error::UpdateEdition { .. }) {
                        refused = Some(format!("update {number}: {e}"));
                    }
                    update.problem = Some(e.to_string());
                    stopped = true;
                }
            }
        }
        updates.push(update);
    }
    Ok(Applied {
        updates,
        files,
        refused,
    })
}

/// The update files next to a base file, by number.
fn update_files(base: &Path) -> std::io::Result<Vec<(u32, PathBuf)>> {
    let folder = base.parent().unwrap_or(Path::new("."));
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(folder)?
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let number = path.extension()?.to_str().filter(|e| e.len() == 3)?;
            let number = number.parse().ok().filter(|n| *n > 0)?;
            (path.file_stem() == base.file_stem()).then_some((number, path))
        })
        .collect();
    found.sort();
    Ok(found)
}

fn object(f: enc::Feature, lat: f64) -> Object {
    let flat = |part: &Vec<Pos>| part.iter().flat_map(|p| [p.lon, p.lat]).collect();
    let mut depths = Vec::new();
    let (kind, parts) = match &f.geometry {
        Geometry::None => (Kind::None, Vec::new()),
        Geometry::Point(p) => (Kind::Point, vec![vec![p.lon, p.lat]]),
        Geometry::Soundings(s) => {
            depths = s.iter().map(|(_, depth)| *depth).collect();
            let places = s.iter().flat_map(|(p, _)| [p.lon, p.lat]).collect();
            (Kind::Point, vec![places])
        }
        Geometry::Lines(lines) => (Kind::Line, lines.iter().map(flat).collect()),
        Geometry::Area(rings) => (Kind::Area, rings.iter().map(flat).collect()),
    };
    Object {
        minz: scamin_zoom(&f, lat),
        code: f.code,
        class: f.class,
        kind,
        parts,
        depths,
        attributes: (f.attrs.into_iter().map(|(k, v)| (Attribute::Read(k), v)))
            .chain(f.other.into_iter().map(|(k, v)| (Attribute::NotRead(k), v)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/enc/US5SEAGK");

    /// The same chart as the app reads, with every object, and nothing lost from them.
    #[test]
    fn what_the_app_reads() {
        let path = Path::new(FOLDER).join("US5SEAGK.000");
        let ours = read(&path, true).unwrap();
        let app = enc::read_file(&path).unwrap();
        assert_eq!((ours.edition, ours.update), (app.id.edition, app.id.update));
        assert_eq!(ours.objects.len(), app.features.len());
        for (o, f) in ours.objects.iter().zip(&app.features) {
            assert_eq!((o.code, o.class), (f.code, f.class));
            assert_eq!(o.attributes.len(), f.attrs.len() + f.other.len());
        }
        assert!(ours.refused.is_none() && ours.updates[0].problem.is_none());
        assert_eq!(ours.scale, 12_000);
        assert_eq!(ours.zooms, [11, 16]);
        assert_eq!(ours.sounding_datum, enc::datum::named(12));

        let soundings = ours.objects.iter().find(|o| o.class == Some("SOUNDG"));
        let soundings = soundings.unwrap();
        assert_eq!(soundings.parts[0].len(), soundings.depths.len() * 2);

        assert_eq!(read(&path, false).unwrap().update, 0);
    }

    /// As [`enc::read_file`]: a missing number ends the updates, a damaged one refuses the chart.
    #[test]
    fn updates_that_dont_apply() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        for (from, to) in [("000", "A.000"), ("001", "A.001"), ("001", "A.003")] {
            std::fs::copy(format!("{FOLDER}/US5SEAGK.{from}"), at(to)).unwrap();
        }
        std::fs::write(at("A.txt"), "").unwrap();
        std::fs::write(at("B.002"), "").unwrap();
        let cell = read(&at("A.000"), true).unwrap();
        let problems: Vec<_> = cell.updates.iter().map(|u| u.problem.clone()).collect();
        assert_eq!(problems, [None, Some("update 2 is missing".into())]);
        assert_eq!((cell.update, cell.refused), (1, None));

        std::fs::write(at("A.001"), "not an update").unwrap();
        let cell = read(&at("A.000"), true).unwrap();
        assert!(cell.refused.is_some() && enc::read_file(at("A.000")).is_err());
        assert_eq!(cell.update, 0);
        assert!(!cell.objects.is_empty());

        assert!(read(&at("A.txt"), true).is_err());
    }
}
