//! Many ENC cells at once: where each one has data, its scale, and the zoom levels the app makes
//! tiles of it for, so the page can show how charts lie next to and over each other. Read from the
//! cells themselves by the core's reader and compiler (enc::coverage, enc::compile), so the outlines
//! are the ones the app decides by; only the titles come from NOAA's catalogue, if it's there.
//! With each chart goes a small picture of it, its land and a few names, to recognize it by.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use enc::{Geometry, Pos, compile, coverage};
use serde::Serialize;

use crate::files;

/// Cells read at the same time.
const MOST_THREADS: usize = 8;

/// The land's detail: a chart's longer side over this. About a pixel with the chart filling a
/// window; closer in, the page can read the whole chart (`/cell`).
const LAND_STEPS: f64 = 1000.0;

/// Names kept for each chart, those of the largest places.
const MOST_NAMES: usize = 25;

#[derive(Debug, Serialize)]
pub struct Set {
    pub folder: PathBuf,
    /// Coarsest first, the order in which the app draws them.
    pub charts: Vec<Chart>,
    pub unread: Vec<Unread>,
}

#[derive(Debug, Serialize)]
pub struct Chart {
    /// Its file's, without the extension: what NOAA and the app call it.
    pub name: String,
    pub path: PathBuf,
    /// Bytes, the base file's.
    pub size: u64,
    /// From NOAA's catalogue.
    pub title: Option<String>,
    pub scale: u32,
    /// INTU: 1 overview to 6 berthing.
    pub intended_use: u8,
    pub edition: u32,
    pub update: u32,
    /// The first and last zoom levels the app makes tiles of it for.
    pub zooms: [u8; 2],
    /// Where it has data (M_COVR): polygons, each its outline and then its holes, as longitude,
    /// latitude, longitude, latitude...
    pub coverage: Vec<Vec<Vec<f64>>>,
    /// Its land (LNDARE), simplified ([`LAND_STEPS`]): areas as in `coverage`.
    pub land: Vec<Vec<Vec<f64>>>,
    /// Its waters, land regions, islands and towns with a name, the largest first.
    pub names: Vec<Name>,
}

#[derive(Debug, Serialize)]
pub struct Name {
    pub name: String,
    pub water: bool,
    pub lon: f64,
    pub lat: f64,
}

/// A cell the app can't use, or whose outline is missing.
#[derive(Debug, Serialize)]
pub struct Unread {
    pub name: String,
    pub problem: String,
}

/// The cells in a folder: in folders of their own, as the app keeps them, or side by side.
pub fn read(folder: &Path) -> std::io::Result<Set> {
    let found = files::folder(folder)?;
    let cells: Vec<files::Entry> = found
        .files
        .into_iter()
        .filter(|f| f.path.extension().is_some_and(|e| e == "000"))
        .collect();
    let (mut charts, mut unread) = (Vec::with_capacity(cells.len()), Vec::new());
    for (name, read) in each(&cells, |cell| (cell.name.clone(), chart(cell))) {
        match read {
            Ok(chart) => charts.push(chart),
            Err(problem) => unread.push(Unread { name, problem }),
        }
    }
    let titles = titles(&found.path);
    for c in &mut charts {
        c.title = titles.get(&c.name).cloned();
    }
    charts.sort_by(|a, b| b.scale.cmp(&a.scale).then_with(|| a.name.cmp(&b.name)));
    unread.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Set {
        folder: found.path,
        charts,
        unread,
    })
}

/// Does something with each of many cells, several at the same time. The results come in any order.
pub fn each<C: Sync, T: Send>(cells: &[C], what: impl Fn(&C) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(MOST_THREADS));
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(cells.len()));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(cell) = cells.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let result = what(cell);
                    // Poisoned only by a panic while pushing, which leaves the list usable.
                    done.lock().unwrap_or_else(|e| e.into_inner()).push(result);
                }
            });
        }
    });
    done.into_inner().unwrap_or_else(|e| e.into_inner())
}

fn chart(file: &files::Entry) -> Result<Chart, String> {
    let cell = enc::read_file(&file.path).map_err(|e| e.to_string())?;
    let zooms = compile::cell_zooms(&cell);
    let coverage: Vec<Vec<Vec<f64>>> = coverage::of_cell(&cell)
        .iter()
        .map(|rings| {
            rings
                .iter()
                .map(|ring| ring.iter().flat_map(|p| [p.lon, p.lat]).collect())
                .collect()
        })
        .collect();
    if coverage.is_empty() {
        return Err("it doesn't say where it has data (no M_COVR)".into());
    }
    Ok(Chart {
        name: file.name.trim_end_matches(".000").to_string(),
        path: file.path.clone(),
        size: file.size,
        title: None,
        scale: cell.scale,
        intended_use: cell.id.intended_use,
        edition: cell.id.edition,
        update: cell.id.update,
        zooms: [*zooms.start(), *zooms.end()],
        coverage,
        land: land(&cell),
        names: names(&cell),
    })
}

fn land(cell: &enc::Cell) -> Vec<Vec<Vec<f64>>> {
    let [w, s, e, n] = coverage::bbox(&coverage::of_cell(cell));
    let most = (e - w).max(n - s) / LAND_STEPS;
    cell.features
        .iter()
        .filter(|f| f.class == Some("LNDARE"))
        .filter_map(|f| match &f.geometry {
            Geometry::Area(rings) => Some(rings),
            _ => None,
        })
        .map(|rings| rings.iter().filter_map(|r| simplified(r, most)).collect())
        .filter(|rings: &Vec<_>| !rings.is_empty())
        .collect()
}

/// A ring without the corners that stray less than `most` degrees; None if nothing is left of it.
fn simplified(ring: &[Pos], most: f64) -> Option<Vec<f64>> {
    // Longitudes as wide as they are on the map.
    let wide = ring.first()?.lat.to_radians().cos().max(0.01);
    let points: Vec<(f64, f64)> = ring.iter().map(|p| (p.lon * wide, p.lat)).collect();
    let kept = enc::tile::simplify_ring(&points, most);
    // About 1 m: shorter to send.
    let round = |v: f64| (v * 1e5).round() / 1e5;
    // Three corners and the first again.
    (kept.len() >= 4).then(|| {
        kept.iter()
            .flat_map(|(x, y)| [round(x / wide), round(*y)])
            .collect()
    })
}

fn names(cell: &enc::Cell) -> Vec<Name> {
    let mut found: Vec<(f64, Name)> = cell
        .features
        .iter()
        // An island's name is on its land area.
        .filter(|f| matches!(f.class, Some("SEAARE" | "LNDRGN" | "BUAARE" | "LNDARE")))
        .filter_map(|f| {
            let name = f.attr("OBJNAM")?.trim();
            let (size, at) = match &f.geometry {
                Geometry::Area(rings) => {
                    let [w, s, e, n] = coverage::bbox(std::slice::from_ref(rings));
                    ((e - w) * (n - s), coverage::label_point(rings)?)
                }
                Geometry::Point(p) => (0.0, *p),
                _ => return None,
            };
            let name = Name {
                name: name.to_string(),
                water: f.class == Some("SEAARE"),
                lon: at.lon,
                lat: at.lat,
            };
            (!name.name.is_empty()).then_some((size, name))
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    // A place in several parts has its name on each.
    let mut seen = std::collections::HashSet::new();
    found.retain(|(_, n)| seen.insert(n.name.clone()));
    found.truncate(MOST_NAMES);
    found.into_iter().map(|(_, name)| name).collect()
}

/// Chart titles by name, from the catalogue the app keeps next to its `cells` folder. Empty without
/// one: the page then shows names only.
fn titles(cells: &Path) -> HashMap<String, String> {
    cells
        .parent()
        .and_then(|charts| {
            // ENCProdCat.xml is NOAA's own name for it, as in testdata.
            ["noaa-catalogue.xml", "ENCProdCat.xml"]
                .iter()
                .find_map(|name| std::fs::read_to_string(charts.join(name)).ok())
        })
        .and_then(|xml| charts::catalogue::parse_noaa(&xml).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|c| (c.name, c.title))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
    );

    /// Cells in folders of their own and side by side, with what the compiler makes of them; and a
    /// damaged one doesn't keep the others from being shown.
    #[test]
    fn the_cells_of_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let cells = dir.path().join("cells");
        std::fs::create_dir_all(cells.join("A")).unwrap();
        std::fs::copy(CELL, cells.join("A/A.000")).unwrap();
        std::fs::copy(CELL, cells.join("B.000")).unwrap();
        std::fs::write(cells.join("C.000"), "not a cell").unwrap();
        std::fs::write(cells.join("map.mbtiles"), "").unwrap();

        let set = read(&cells).unwrap();
        let names: Vec<_> = set.charts.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["A", "B"]);
        assert_eq!(set.unread.len(), 1);
        assert_eq!(set.unread[0].name, "C.000");

        let app = enc::read_file(CELL).unwrap();
        let a = &set.charts[0];
        assert_eq!((a.scale, a.intended_use), (app.scale, app.id.intended_use));
        assert_eq!(a.zooms, [11, 16]);
        assert_eq!(a.title, None);
        let outline = coverage::of_cell(&app);
        assert_eq!(a.coverage.len(), outline.len());
        assert_eq!(a.coverage[0][0].len(), outline[0][0].len() * 2);
        assert_eq!(a.coverage[0][0][0], outline[0][0][0].lon);

        // West Seattle is on it, in fewer points than the chart has; and Elliott Bay's name.
        let points = |rings: &[Vec<Pos>]| rings.iter().map(Vec::len).sum::<usize>();
        let whole: usize = app
            .features
            .iter()
            .filter(|f| f.class == Some("LNDARE"))
            .map(|f| match &f.geometry {
                Geometry::Area(rings) => points(rings),
                _ => 0,
            })
            .sum();
        let sent: usize = a.land.iter().flatten().map(|ring| ring.len() / 2).sum();
        assert!(sent > 50 && sent < whole, "{sent} of {whole}");
        let bay = a.names.iter().find(|n| n.name == "Elliott Bay");
        assert!(bay.is_some_and(|n| n.water), "{:?}", a.names);

        assert!(read(&dir.path().join("missing")).is_err());
    }
}
