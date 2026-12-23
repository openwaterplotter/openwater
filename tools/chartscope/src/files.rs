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

/// Where the Open dialog starts the first time: the app's charts, or else the home folder.
pub fn start() -> PathBuf {
    let within = |variable, rest| std::env::var_os(variable).map(|d| Path::new(&d).join(rest));
    [
        within("LOCALAPPDATA", "ChartPlotter/charts"),
        within("USERPROFILE", ""),
        within("HOME", ""),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_dir())
    .unwrap_or_else(|| PathBuf::from("."))
}

/// The subfolders and chart files of a folder, by name. What can't be read is left out.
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
        if about.is_dir() {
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
        assert_eq!(expand(&dir.path().join("notes.txt")).unwrap().len(), 1);
        assert!(expand(&dir.path().join("missing")).is_err());
    }
}
