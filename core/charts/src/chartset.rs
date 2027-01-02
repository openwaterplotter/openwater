//! The chart set: every installed cell compiled together into one MBTiles file and its
//! style, with best-scale selection (FR-CHT-002, ADR-0003). One map source keeps MapLibre
//! fast (measured in spikes S1 and S2, docs/05-roadmap.md).
//!
//! Each rebuild is a new generation, `chartset-<n>.mbtiles` with `chartset-<n>.style.json`,
//! rather than an overwrite: the app may have the previous one open (Windows won't replace
//! an open file), and it switches over when it sees the new name. Older generations are
//! removed once nothing holds them. After a chart update the new one is a copy of the last with
//! only what changed made again (enc::update, FR-CUR-002).

use std::fs;
use std::path::{Path, PathBuf};

use enc::compile::CompileError;
use enc::update::Version;

use crate::{Error, InstalledCell, install};

const PREFIX: &str = "chartset-";

/// What a rebuild produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Rebuilt {
    /// The chart name to load, e.g. "chartset-3" (`<name>.mbtiles`, `<name>.style.json`).
    pub name: String,
    pub cells: usize,
    pub tiles: usize,
    /// How many of the cells were made again, the others being as in the set before; None: all.
    pub updated: Option<usize>,
    /// Size of the chart set file, bytes.
    pub size: u64,
    /// Cells left out because they couldn't be read: (name, what was wrong).
    pub skipped: Vec<(String, String)>,
}

/// The newest complete chart set in the charts folder, e.g. "chartset-3", if any.
pub fn current(charts_dir: &Path) -> Option<String> {
    generations(charts_dir)
        .into_iter()
        .filter(|&n| style_path(charts_dir, n).exists())
        .max()
        .map(name)
}

/// Whether chart set `name` was compiled by an older compiler than this one (its style's
/// "chartplotter:format" is lower, or missing: before formats were stamped). Its charts
/// should then be compiled again, to get what's new.
pub fn is_outdated(charts_dir: &Path, name: &str) -> bool {
    let style = charts_dir.join(format!("{name}.style.json"));
    let format = fs::read_to_string(style)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("metadata")?.get("chartplotter:format")?.as_u64())
        .unwrap_or(1);
    format < u64::from(enc::compile::FORMAT)
}

/// The tiles file of chart set `name`.
pub fn path(charts_dir: &Path, name: &str) -> PathBuf {
    charts_dir.join(format!("{name}.mbtiles"))
}

/// Compile all installed cells into a new chart set generation. Its style is written last,
/// so a generation with a style is complete (see [`current`]). `progress` hears how far it
/// has got and returns false to stop ([`Error::Cancelled`]; the previous set stays).
///
/// It starts from the current set where that saves time; if that goes wrong (the set is damaged),
/// every cell is compiled.
///
/// The cells are read one at a time as the compiler gets to them (enc::compile::
/// compile_with), not all first: 398 cells in memory at once was more than the Pi had.
pub fn rebuild(
    charts_dir: &Path,
    installed: &[InstalledCell],
    progress: &(dyn Fn(enc::compile::Progress) -> bool + Sync),
) -> Result<Rebuilt, Error> {
    let paths: Vec<PathBuf> = installed
        .iter()
        .map(|c| install::cell_dir(charts_dir, &c.name).join(format!("{}.000", c.name)))
        .collect();
    let n = generations(charts_dir).into_iter().max().unwrap_or(0) + 1;
    let tiles = path(charts_dir, &name(n));
    // compile_with writes <tiles> and <tiles>.style.json; write it under a temporary name
    // and rename, so a crash midway never leaves a style pointing at half a file.
    let work = charts_dir.join(format!("{}.building.mbtiles", name(n)));
    let load = |i: usize| match paths.get(i) {
        Some(p) => enc::read_file(p),
        None => Err(enc::Error::Malformed("no such cell")),
    };
    let versions: Vec<Version> = installed.iter().map(version).collect();
    let compile =
        |old: Option<&Path>| enc::compile::update(&versions, &load, old, &name(n), &work, progress);
    let old = current(charts_dir)
        .filter(|name| !is_outdated(charts_dir, name))
        .map(|name| path(charts_dir, &name));
    let compiled = match compile(old.as_deref()) {
        Err(e) if old.is_some() && !matches!(e, CompileError::Cancelled) => {
            log::warn!("couldn't update the chart set, compiling all charts: {e}");
            compile(None)
        }
        done => done,
    };
    let compiled = match compiled {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_file(&work);
            let _ = fs::remove_file(work.with_extension("style.json"));
            return Err(match e {
                CompileError::Cancelled => Error::Cancelled,
                CompileError::Enc(e) => Error::Enc(e),
                other => Error::Install(other.to_string()),
            });
        }
    };
    let work_style = work.with_extension("style.json");
    let mut style: serde_json::Value = serde_json::from_str(&fs::read_to_string(&work_style)?)
        .map_err(|e| Error::Install(e.to_string()))?;
    // The tiles' address names the file they're renamed to below, not the one being written
    // (set in the style, not found and replaced in its text).
    let building = format!("mbtiles://{{TILES_DIR}}/{}.building.mbtiles", name(n));
    if let Some(sources) = style.get_mut("sources").and_then(|s| s.as_object_mut()) {
        for source in sources.values_mut() {
            if source.get("url").and_then(|u| u.as_str()) == Some(building.as_str()) {
                source["url"] = format!("mbtiles://{{TILES_DIR}}/{}.mbtiles", name(n)).into();
            }
        }
    }
    // Which cells (and editions) it was made from, so a set missing some is noticed
    // (`is_stale`), e.g. when the app stopped while compiling after a download.
    if let Some(meta) = style.get_mut("metadata").and_then(|m| m.as_object_mut()) {
        meta.insert(
            "chartplotter:cells".to_string(),
            cells_list(installed).into(),
        );
    }
    fs::rename(&work, &tiles)?;
    fs::write(
        style_path(charts_dir, n),
        serde_json::to_string_pretty(&style).map_err(|e| Error::Install(e.to_string()))?,
    )?;
    fs::remove_file(work_style)?;
    Ok(Rebuilt {
        name: name(n),
        cells: paths.len(),
        tiles: compiled.tiles,
        updated: compiled.updated,
        size: fs::metadata(&tiles)?.len(),
        skipped: compiled
            .skipped
            .into_iter()
            .map(|(i, e)| {
                (
                    installed
                        .get(i)
                        .map_or_else(String::new, |c| c.name.clone()),
                    e,
                )
            })
            .collect(),
    })
}

/// The installed cell as the compiler tells it from others: another one after every install, also
/// of an edition and update it had before.
fn version(c: &InstalledCell) -> Version {
    Version {
        name: c.name.clone(),
        version: format!("{}/{}/{}/{}", c.edition, c.update, c.installed_at, c.size),
    }
}

/// "NAME/edition/update" for each cell, sorted.
fn cells_list(installed: &[InstalledCell]) -> Vec<String> {
    let mut v: Vec<String> = installed
        .iter()
        .map(|c| format!("{}/{}/{}", c.name, c.edition, c.update))
        .collect();
    v.sort();
    v
}

/// Whether chart set `name` wasn't made from exactly the cells installed now (or doesn't
/// say what it was made from: before this was recorded). It should then be compiled again.
pub fn is_stale(charts_dir: &Path, name: &str, installed: &[InstalledCell]) -> bool {
    let style = charts_dir.join(format!("{name}.style.json"));
    let made_from: Option<Vec<String>> = fs::read_to_string(style)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            v.get("metadata")?
                .get("chartplotter:cells")?
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|c| c.as_str().map(str::to_string))
                        .collect()
                })
        });
    made_from.is_none_or(|m| m != cells_list(installed))
}

/// Remove every generation but the newest. A file still open (on Windows) stays and is
/// tried again next time.
pub fn remove_old(charts_dir: &Path) {
    let Some(newest) = generations(charts_dir).into_iter().max() else {
        return;
    };
    for n in generations(charts_dir).into_iter().filter(|&n| n != newest) {
        let _ = fs::remove_file(style_path(charts_dir, n));
        let _ = fs::remove_file(path(charts_dir, &name(n)));
        // Its symbol sprites: <name>-sprite-<palette>[@2x].png/.json.
        let sprites = format!("{}-sprite-", name(n));
        if let Ok(entries) = fs::read_dir(charts_dir) {
            for e in entries.filter_map(Result::ok) {
                if e.file_name().to_string_lossy().starts_with(&sprites) {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
    }
}

fn name(n: u64) -> String {
    format!("{PREFIX}{n}")
}

fn style_path(charts_dir: &Path, n: u64) -> PathBuf {
    charts_dir.join(format!("{}.style.json", name(n)))
}

/// Generation numbers that have a tiles file.
fn generations(charts_dir: &Path) -> Vec<u64> {
    fs::read_dir(charts_dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let file = e.file_name().into_string().ok()?;
                    file.strip_prefix(PREFIX)?
                        .strip_suffix(".mbtiles")?
                        .parse()
                        .ok()
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_chart_sets_are_outdated() {
        let dir = std::env::temp_dir().join(format!("chartset-format-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, style: &str| {
            fs::write(dir.join(format!("{name}.style.json")), style).unwrap();
        };
        write("chartset-1", r#"{"metadata":{"chartplotter:contours":[]}}"#);
        write("chartset-2", r#"{"metadata":{"chartplotter:format":1}}"#);
        let now = enc::compile::FORMAT;
        write(
            "chartset-3",
            &format!(r#"{{"metadata":{{"chartplotter:format":{now}}}}}"#),
        );
        assert!(
            is_outdated(&dir, "chartset-1"),
            "no format: from before formats"
        );
        assert!(is_outdated(&dir, "chartset-2"));
        assert!(!is_outdated(&dir, "chartset-3"));
        // No style at all (not a chart set): outdated too, harmlessly (it gets rebuilt).
        assert!(is_outdated(&dir, "chartset-9"));
        let _ = fs::remove_dir_all(&dir);
    }
}
