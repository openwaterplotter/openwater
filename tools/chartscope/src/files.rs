//! Finding chart files: what the command line names, and the page's Open dialog (a browser
//! doesn't tell a page where a picked file is, so the dialog lists folders through here).

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Folder {
    pub path: PathBuf,
    /// None at the top of a drive.
    pub parent: Option<PathBuf>,
    pub folders: Vec<Entry>,
    pub files: Vec<Entry>,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    /// Bytes; 0 for a folder.
    pub size: u64,
}

fn is_chart(path: &Path) -> bool {
    // An ENC cell's base file; its updates (.001...) are found from it.
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mbtiles") || e == "000")
}

/// A folder the Open dialog has a button for.
#[derive(Debug, Serialize)]
pub struct Place {
    pub name: &'static str,
    pub about: &'static str,
    pub path: PathBuf,
}

/// Where chart files are on this computer: only the folders that exist.
pub fn places() -> Vec<Place> {
    let within = |variable, rest| std::env::var_os(variable).map(|d| Path::new(&d).join(rest));
    // As the app finds them (app-desktop/src/main.cpp).
    let app = within("CHARTPLOTTER_CHARTS", "")
        .or_else(|| within("LOCALAPPDATA", "ChartPlotter/charts"))
        .or_else(|| within("XDG_DATA_HOME", "ChartPlotter/charts"))
        .or_else(|| within("HOME", ".local/share/ChartPlotter/charts"));
    let store = within("LOCALAPPDATA", "Packages").and_then(|p| store_app(&p));
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata");
    [
        (
            "The app's charts",
            "What the app shows on its map: chartset-N.mbtiles, all its charts compiled into one file. N goes up each time it's made again.",
            app.clone(),
        ),
        (
            "The app's ENC cells",
            "The charts the app downloaded from NOAA, which it makes the chart set from.",
            app.map(|p| p.join("cells")),
        ),
        (
            "The Store app's charts",
            "Windows gives an app from the Microsoft Store a folder of its own.",
            store.clone(),
        ),
        (
            "The Store app's ENC cells",
            "The charts that app downloaded from NOAA.",
            store.map(|p| p.join("cells")),
        ),
        (
            "Test data",
            "The repository's testdata folder: a sample cell in enc, and in downloads what's been fetched for testing.",
            Some(repository),
        ),
        (
            "My downloads",
            "Your own Downloads folder, for files from a web browser.",
            within("USERPROFILE", "Downloads").or_else(|| within("HOME", "Downloads")),
        ),
    ]
    .into_iter()
    .filter_map(|(name, about, path)| {
        // absolute() also takes out the ".." of the repository's.
        let path = std::path::absolute(path?).ok().filter(|p| p.is_dir())?;
        Some(Place { name, about, path })
    })
    .collect()
}

/// The charts of the app installed from the Microsoft Store, whose AppData folder Windows keeps
/// within the package's: `Packages/<publisher>.OpenWater_<id>/LocalCache/Local`.
fn store_app(packages: &Path) -> Option<PathBuf> {
    std::fs::read_dir(packages)
        .ok()?
        .filter_map(Result::ok)
        .filter(|p| p.file_name().to_string_lossy().contains(".OpenWater_"))
        .map(|p| p.path().join("LocalCache/Local/ChartPlotter/charts"))
        .find(|p| p.is_dir())
}

/// Where the Open dialog starts the first time.
pub fn start() -> PathBuf {
    let home = || std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
    places()
        .into_iter()
        .next()
        .map(|p| p.path)
        .or_else(|| home().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The subfolders and chart files of a folder, by name. What can't be read is left out. A folder
/// that holds the cell it's named after (`US5SEAGK/US5SEAGK.000`, as the app and NOAA have them)
/// counts as that cell: there are hundreds of them, and nothing else to see inside.
pub fn folder(path: &Path) -> std::io::Result<Folder> {
    // Not canonicalize(), whose \\?\ paths on Windows are unpleasant to read and type.
    let path = std::path::absolute(path)?;
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for entry in std::fs::read_dir(&path)?.filter_map(Result::ok) {
        let at = entry.path();
        let Ok(about) = std::fs::metadata(&at) else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let cell = at.join(format!("{name}.000"));
        if about.is_dir()
            && let Ok(inside) = std::fs::metadata(&cell)
        {
            files.push(Entry {
                name: format!("{name}.000"),
                path: cell,
                size: inside.len(),
            });
        } else if about.is_dir() {
            folders.push(Entry {
                name,
                path: at,
                size: 0,
            });
        } else if is_chart(&at) {
            files.push(Entry {
                name,
                path: at,
                size: about.len(),
            });
        }
    }
    folders.sort_by_key(|e| e.name.to_lowercase());
    files.sort_by_key(|e| e.name.to_lowercase());
    Ok(Folder {
        parent: path.parent().map(Path::to_path_buf),
        path,
        folders,
        files,
    })
}

/// A path from the command line: a file as it is, a folder as the chart files in it.
pub fn expand(path: &Path) -> std::io::Result<Vec<PathBuf>> {
    if std::fs::metadata(path)?.is_dir() {
        Ok(folder(path)?.files.into_iter().map(|e| e.path).collect())
    } else {
        Ok(vec![std::path::absolute(path)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_apps_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(store_app(dir.path()), None);
        let charts = "1Someone.OpenWater_x1/LocalCache/Local/ChartPlotter/charts";
        std::fs::create_dir_all(dir.path().join(charts)).unwrap();
        std::fs::create_dir(dir.path().join("Another.App_x2")).unwrap();
        assert_eq!(store_app(dir.path()), Some(dir.path().join(charts)));
    }

    #[test]
    fn folders_and_chart_files_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("charts")).unwrap();
        for name in ["b.mbtiles", "A.MBTILES", "notes.txt", "C.000", "C.001"] {
            std::fs::write(dir.path().join(name), "1234").unwrap();
        }
        let found = folder(dir.path()).unwrap();
        let names =
            |entries: &[Entry]| -> Vec<String> { entries.iter().map(|e| e.name.clone()).collect() };
        assert_eq!(names(&found.folders), ["charts"]);
        assert_eq!(names(&found.files), ["A.MBTILES", "b.mbtiles", "C.000"]);
        assert_eq!(found.files[0].size, 4);
        assert_eq!(expand(dir.path()).unwrap().len(), 3);

        // A cell in its own folder is listed as the cell.
        std::fs::create_dir(dir.path().join("D")).unwrap();
        std::fs::write(dir.path().join("D/D.000"), "12").unwrap();
        let found = folder(dir.path()).unwrap();
        assert_eq!(names(&found.folders), ["charts"]);
        assert_eq!(found.files[3].path, dir.path().join("D/D.000").as_path());
        assert_eq!(expand(&dir.path().join("notes.txt")).unwrap().len(), 1);
        assert!(expand(&dir.path().join("missing")).is_err());
    }
}
