//! Files to try the tool on, from public places: a few maps in MBTiles, and any of NOAA's ENC
//! cells. Fetched and unpacked by the app's own code (core/charts), into the temporary folder.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use charts::download::{agent, download};
use charts::install::{cell_dir, install_zip};
use serde::Serialize;

/// Sizes in bytes, as the servers gave them in December 2026.
const MAPS: [Map; 3] = [
    Map {
        file: "countries.mbtiles",
        title: "Countries of the world, as shapes",
        about: "Vector tiles. Natural Earth data, from Klokan Technologies on GitHub.",
        url: "https://github.com/klokantech/vector-tiles-sample/releases/download/v1.0/countries.mbtiles",
        size: 9_376_768,
    },
    Map {
        file: "countries-raster.mbtiles",
        title: "Countries of the world, as pictures",
        about: "Raster tiles, to compare with the shapes. The same source.",
        url: "https://github.com/klokantech/vector-tiles-sample/releases/download/v1.0/countries-raster.mbtiles",
        size: 9_633_792,
    },
    Map {
        file: "zurich_switzerland.mbtiles",
        title: "Streets of Zurich",
        about: "Vector tiles with many layers. © OpenMapTiles © OpenStreetMap contributors, from MapTiler on GitHub.",
        url: "https://github.com/maptiler/tileserver-gl/releases/download/v1.3.0/zurich_switzerland.mbtiles",
        size: 35_414_016,
    },
];

struct Map {
    file: &'static str,
    title: &'static str,
    about: &'static str,
    url: &'static str,
    size: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("ENC cells have names of 8 letters and digits, such as US5SEAGK")]
    CellName,
    #[error("NOAA has no chart {0}, or its server can't be reached: {1}")]
    Cell(String, charts::Error),
    #[error(transparent)]
    Charts(#[from] charts::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Serialize)]
pub struct Listed {
    pub file: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub size: u64,
    /// Where it is, once downloaded.
    pub path: Option<PathBuf>,
    /// Bytes of it so far, of a download that's running or was cut short.
    pub part: u64,
}

pub fn folder() -> PathBuf {
    std::env::temp_dir().join("chartscope").join("downloads")
}

pub fn list() -> Vec<Listed> {
    list_in(&folder())
}

fn list_in(folder: &Path) -> Vec<Listed> {
    let size = |path: &Path| std::fs::metadata(path).map_or(0, |m| m.len());
    MAPS.iter()
        .map(|m| {
            let path = folder.join(m.file);
            Listed {
                file: m.file,
                title: m.title,
                about: m.about,
                size: m.size,
                part: size(&folder.join(format!("{}.part", m.file))),
                path: path.is_file().then_some(path),
            }
        })
        .collect()
}

/// One at a time: two windows asking for the same file would write over each other.
static BUSY: Mutex<()> = Mutex::new(());
static STOP: AtomicBool = AtomicBool::new(false);

/// Ends a download that's running, so that it doesn't keep the program going once its last window
/// is closed. The next try carries on from there.
pub fn stop() {
    STOP.store(true, Ordering::Relaxed);
}

/// Downloads one of the maps, unless it's there already.
pub fn map(file: &str) -> Result<Option<PathBuf>, Error> {
    let Some(map) = MAPS.iter().find(|m| m.file == file) else {
        return Ok(None);
    };
    let _one = BUSY.lock();
    let path = folder().join(map.file);
    if !path.is_file() {
        std::fs::create_dir_all(folder())?;
        download(&agent(), map.url, &path, None, &STOP, &mut |_, _| {})?;
    }
    Ok(Some(path))
}

/// Downloads a NOAA cell and its updates, again if it's there already, as it may have changed.
pub fn cell(name: &str) -> Result<PathBuf, Error> {
    let name = name.trim().to_ascii_uppercase();
    // Part of an address and of a path below.
    if name.len() != 8 || !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::CellName);
    }
    let _one = BUSY.lock();
    std::fs::create_dir_all(folder())?;
    let zip = folder().join(format!("{name}.zip"));
    let url = format!("https://www.charts.noaa.gov/ENCs/{name}.zip");
    download(&agent(), &url, &zip, None, &STOP, &mut |_, _| {})
        .map_err(|e| Error::Cell(name.clone(), e))?;
    let installed = install_zip(&zip, "NOAA", &name, &folder());
    std::fs::remove_file(&zip)?;
    installed?;
    Ok(cell_dir(&folder(), &name).join(format!("{name}.000")))
}

/// Deletes all that was downloaded here.
pub fn delete() -> std::io::Result<()> {
    let _one = BUSY.lock();
    match std::fs::remove_dir_all(folder()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_there_and_what_is_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            list_in(dir.path())
                .iter()
                .all(|m| m.path.is_none() && m.part == 0)
        );
        std::fs::write(dir.path().join("countries.mbtiles"), "whole").unwrap();
        std::fs::write(dir.path().join("countries-raster.mbtiles.part"), "123").unwrap();
        let found = list_in(dir.path());
        assert!(found[0].path.is_some());
        assert_eq!((found[1].path.is_none(), found[1].part), (true, 3));

        // Only what's listed, and only names that stay in the folder.
        assert!(map("../else.mbtiles").unwrap().is_none());
        for name in ["", "US5SEAG", "../../AB", "US5SEAGK1"] {
            assert!(matches!(cell(name), Err(Error::CellName)), "{name}");
        }
    }
}
