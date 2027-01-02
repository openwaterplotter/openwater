//! Installing a downloaded cell (FR-ACQ-004): unzip, check it reads with its update files,
//! and swap it in atomically. The cells are compiled together into the chart set afterwards
//! (see `chartset`).
//!
//! Layout under the charts folder:
//!   `cells/<NAME>/<NAME>.000`, `.001`, ...   the source files
//!   `chartset-<n>.mbtiles`, `.style.json`    all installed cells, compiled (ADR-0003)

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Error, InstalledCell};

/// Folder of one installed cell.
pub fn cell_dir(charts_dir: &Path, name: &str) -> PathBuf {
    charts_dir.join("cells").join(name)
}

/// Install cell `name` from a NOAA-style zip. Replaces an older install of the same cell
/// only once the new one is complete.
pub fn install_zip(
    zip_path: &Path,
    source: &str,
    name: &str,
    charts_dir: &Path,
) -> Result<InstalledCell, Error> {
    if !is_cell_name(name) {
        return Err(Error::Install(format!("not a cell name: {name:?}")));
    }
    let final_dir = cell_dir(charts_dir, name);
    let work = final_dir.with_extension("installing");
    let old = final_dir.with_extension("old");
    // Left by a crash in the middle of the swap below: the install before it, put back.
    if old.exists() {
        if final_dir.exists() {
            fs::remove_dir_all(&old)?;
        } else {
            fs::rename(&old, &final_dir)?;
        }
    }
    if work.exists() {
        fs::remove_dir_all(&work)?;
    }
    fs::create_dir_all(&work)?;
    // Run at once, so `?` inside stops only this closure, and its error is handled below
    // (the work folder is removed).
    let checked = (|| {
        extract(zip_path, name, &work)?;
        let base = work.join(format!("{name}.000"));
        if !base.exists() {
            return Err(Error::Install(format!(
                "{name}.000 not found in the download"
            )));
        }
        // Read it (with its updates) now, so a broken download is caught here and not when
        // the chart set is rebuilt. Compiling happens for all cells together (chartset).
        Ok(enc::read_file(&base)?)
    })();
    let cell = match checked {
        Ok(cell) => cell,
        Err(e) => {
            let _ = fs::remove_dir_all(&work);
            return Err(e);
        }
    };

    // Swap: the old install aside, the new one in its place, then the old one gone. A crash
    // in between leaves the old one beside it, put back by the next install of the cell.
    if final_dir.exists() {
        fs::rename(&final_dir, &old)?;
    }
    if let Err(e) = fs::rename(&work, &final_dir) {
        if old.exists() {
            let _ = fs::rename(&old, &final_dir);
        }
        let _ = fs::remove_dir_all(&work);
        return Err(e.into());
    }
    if old.exists() {
        let _ = fs::remove_dir_all(&old);
    }

    Ok(InstalledCell {
        source: source.to_string(),
        name: name.to_string(),
        edition: cell.id.edition,
        update: cell.id.update,
        issue_date: cell.id.issue_date.clone(),
        size: dir_size(&final_dir),
        installed_at: now_utc(),
    })
}

/// Remove an installed cell's files.
pub fn uninstall(charts_dir: &Path, name: &str) -> Result<(), Error> {
    if !is_cell_name(name) {
        return Err(Error::Install(format!("not a cell name: {name:?}")));
    }
    let dir = cell_dir(charts_dir, name);
    // With what an install may have left beside it.
    for d in [
        dir.with_extension("installing"),
        dir.with_extension("old"),
        dir,
    ] {
        if d.exists() {
            fs::remove_dir_all(d)?;
        }
    }
    Ok(())
}

/// Copy the cell's own files (NAME.000, NAME.001, ...) out of the zip, wherever they sit
/// in it. Only names of that exact form are accepted, and folders in the zip are ignored,
/// so a hostile zip can't write outside `dest` ("zip slip").
fn extract(zip_path: &Path, name: &str, dest: &Path) -> Result<(), Error> {
    let mut archive =
        zip::ZipArchive::new(File::open(zip_path)?).map_err(|e| Error::Install(e.to_string()))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| Error::Install(e.to_string()))?;
        let entry_name = entry
            .name()
            .map_err(|e| Error::Install(e.to_string()))?
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_string();
        let wanted = entry_name
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('.'))
            .is_some_and(|ext| ext.len() == 3 && ext.bytes().all(|b| b.is_ascii_digit()));
        if !wanted || !entry.is_file() {
            continue;
        }
        // Cells are a few MB; refuse anything absurd (a "zip bomb"), whatever its entry says it
        // holds: read through a limit, straight to the file.
        if entry.size() > MOST_CELL_BYTES {
            return Err(Error::Install(format!("{entry_name} is too big")));
        }
        let mut out = fs::File::create(dest.join(&entry_name))?;
        let copied = std::io::copy(&mut (&mut entry).take(MOST_CELL_BYTES + 1), &mut out)?;
        if copied > MOST_CELL_BYTES {
            drop(out);
            let _ = fs::remove_file(dest.join(&entry_name));
            return Err(Error::Install(format!("{entry_name} is too big")));
        }
    }
    Ok(())
}

/// The most a cell may unpack to: the largest NOAA cells are a few tens of MB.
const MOST_CELL_BYTES: u64 = 128 * 1024 * 1024;

/// S-57 cell names: 8 characters, letters and digits (e.g. US5SEAGK).
pub(crate) fn is_cell_name(name: &str) -> bool {
    name.len() == 8 && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn dir_size(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

/// UTC now as ISO 8601 (e.g. 2026-10-17T18:04:05Z).
fn now_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    units::calendar::Utc::from_unix(i64::try_from(secs).unwrap_or(i64::MAX)).iso8601()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const CELL_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/enc/US5SEAGK");

    /// A zip laid out like NOAA's, plus some hostile entries.
    fn noaa_like_zip(path: &Path) {
        let mut z = zip::ZipWriter::new(File::create(path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for ext in ["000", "001"] {
            z.start_file(format!("ENC_ROOT/US5SEAGK/US5SEAGK.{ext}"), opts)
                .unwrap();
            z.write_all(&fs::read(format!("{CELL_DIR}/US5SEAGK.{ext}")).unwrap())
                .unwrap();
        }
        z.start_file("ENC_ROOT/../../evil.000", opts).unwrap();
        z.write_all(b"no").unwrap();
        z.start_file("ENC_ROOT/README.TXT", opts).unwrap();
        z.write_all(b"readme").unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn installs_a_cell_from_a_zip() {
        let dir = std::env::temp_dir().join(format!("charts-install-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("US5SEAGK.zip");
        noaa_like_zip(&zip_path);

        let installed = install_zip(&zip_path, "noaa", "US5SEAGK", &dir).unwrap();
        assert_eq!((installed.edition, installed.update), (1, 1));
        let cell = cell_dir(&dir, "US5SEAGK");
        for f in ["US5SEAGK.000", "US5SEAGK.001"] {
            assert!(cell.join(f).exists(), "{f}");
        }
        // Only the cell's files were extracted, and nothing escaped.
        assert_eq!(fs::read_dir(&cell).unwrap().count(), 2);

        // The chart set compiles from the installed cells.
        let all = std::slice::from_ref(&installed);
        let set = crate::chartset::rebuild(&dir, all, &|_| true).unwrap();
        assert_eq!((set.cells, set.name.as_str()), (1, "chartset-1"));
        // It knows what it was made from: not stale with the same cells, stale without them.
        assert!(!crate::chartset::is_stale(&dir, &set.name, all));
        assert!(crate::chartset::is_stale(&dir, &set.name, &[]));
        assert!(crate::chartset::path(&dir, &set.name).exists());
        let style = fs::read_to_string(dir.join("chartset-1.style.json")).unwrap();
        assert!(style.contains("mbtiles://{TILES_DIR}/chartset-1.mbtiles"));
        assert!(!style.contains("building"));
        // A rebuild is a new generation; the old one goes once nothing holds it.
        let again = crate::chartset::rebuild(&dir, all, &|_| true).unwrap();
        assert_eq!(again.name, "chartset-2");
        // Nothing changed, so the cell wasn't made again.
        assert_eq!((set.updated, again.updated), (None, Some(0)));
        assert_eq!(again.tiles, set.tiles);
        assert_eq!(
            crate::chartset::current(&dir).as_deref(),
            Some("chartset-2")
        );
        crate::chartset::remove_old(&dir);
        assert!(!dir.join("chartset-1.mbtiles").exists());
        assert!(dir.join("chartset-2.mbtiles").exists());
        assert!(!dir.join("evil.000").exists());
        // With the set damaged, every cell is compiled.
        fs::write(dir.join("chartset-2.mbtiles"), "not a database").unwrap();
        let whole = crate::chartset::rebuild(&dir, all, &|_| true).unwrap();
        assert_eq!((whole.updated, whole.tiles), (None, set.tiles));
        assert!(installed.installed_at.ends_with('Z'));

        // Reinstalling replaces it cleanly.
        install_zip(&zip_path, "noaa", "US5SEAGK", &dir).unwrap();
        assert!(!cell.with_extension("old").exists());

        // A download that isn't the cell leaves nothing behind, and the install before it
        // stands.
        let junk = dir.join("junk.zip");
        fs::write(&junk, b"not a zip").unwrap();
        assert!(install_zip(&junk, "noaa", "US5SEAGK", &dir).is_err());
        assert!(!cell.with_extension("installing").exists());
        assert!(cell.join("US5SEAGK.000").exists());

        // A zip with the cell's file in it, damaged: refused when read, before the swap.
        let damaged = dir.join("damaged.zip");
        {
            let mut z = zip::ZipWriter::new(File::create(&damaged).unwrap());
            z.start_file(
                "US5SEAGK/US5SEAGK.000",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            let base = fs::read(format!("{CELL_DIR}/US5SEAGK.000")).unwrap();
            z.write_all(&base[..base.len() / 3]).unwrap();
            z.finish().unwrap();
        }
        assert!(install_zip(&damaged, "noaa", "US5SEAGK", &dir).is_err());
        assert!(!cell.with_extension("installing").exists());
        assert_eq!(
            enc::read_file(cell.join("US5SEAGK.000")).unwrap().id.update,
            1
        );

        // A crash in the middle of a swap left the old install aside: it's put back.
        fs::rename(&cell, cell.with_extension("old")).unwrap();
        assert!(install_zip(&junk, "noaa", "US5SEAGK", &dir).is_err());
        assert!(cell.join("US5SEAGK.000").exists());
        assert!(!cell.with_extension("old").exists());

        uninstall(&dir, "US5SEAGK").unwrap();
        assert!(!cell.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_bad_names() {
        let dir = std::env::temp_dir();
        assert!(install_zip(&dir.join("x.zip"), "noaa", "../etc", &dir).is_err());
        assert!(uninstall(&dir, "..").is_err());
    }
}
