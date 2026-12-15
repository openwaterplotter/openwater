//! The forecasts kept (`weather/` beside the settings): a GRIB file per piece and `pieces.json`,
//! which lists them; read at the start, a piece deleted once its forecast is over or newer runs
//! cover all of it.

use super::{About, WeatherState, models};
use crate::{SharedState, clock, lock};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use weather::gfs::Area;
use weather::mosaic::{self, Kind, Piece};

const INDEX: &str = "pieces.json";

/// From before pieces: one forecast, moved into a piece when opened.
const OLD_FILE: &str = "forecast.grb2";

const OLD_NOTE: &str = "forecast.json";

/// A piece's line in `pieces.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub(super) file: String,
    pub(super) run_unix: i64,
    pub(super) got_unix: f64,
}

/// The settings file is open: the forecast pieces kept beside it.
pub fn open(shared: &SharedState) {
    let dir = {
        let s = lock(shared);
        let Some(path) = s.settings.path.clone() else {
            return;
        };
        path.parent()
            .map_or_else(|| PathBuf::from("weather"), |p| p.join("weather"))
    };
    lock(shared).weather.dir = Some(dir.clone());
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let (pieces, notes) = load(&dir, clock::real_unix());
        let mut s = lock(&shared);
        set_pieces(&mut s.weather, pieces, notes);
    });
}

/// The pieces in `dir`, with an old single forecast moved in as one, the ones spent by `now`
/// (unix seconds) deleted.
fn load(dir: &Path, now: f64) -> (Vec<Piece>, Vec<Note>) {
    let mut notes: Vec<Note> = std::fs::read_to_string(dir.join(INDEX))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if let Ok(bytes) = std::fs::read(dir.join(OLD_FILE))
        && let Ok(f) = weather::read(&bytes)
    {
        let run = f.ref_unix as i64;
        let old = Piece {
            run_unix: run,
            kind: Kind::guess(&f.grid),
            forecast: f,
        };
        let file = piece_file(run, &old.area(), old.kind);
        if std::fs::rename(dir.join(OLD_FILE), dir.join(&file)).is_ok() {
            let _ = std::fs::remove_file(dir.join(OLD_NOTE));
            notes.push(Note {
                file,
                run_unix: run,
                got_unix: clock::real_unix().round(),
            });
        }
    }
    let mut pieces = Vec::new();
    let mut kept = Vec::new();
    for n in notes {
        // A file listed twice (an older app could download one again): kept once.
        if kept.iter().any(|k: &Note| k.file == n.file) {
            continue;
        }
        let read = std::fs::read(dir.join(&n.file))
            .ok()
            .and_then(|b| weather::read(&b).ok());
        if let Some(forecast) = read {
            pieces.push(Piece {
                run_unix: n.run_unix,
                kind: kind_of_file(&n.file).unwrap_or_else(|| Kind::guess(&forecast.grid)),
                forecast,
            });
            kept.push(n);
        }
    }
    prune(dir, &mut pieces, &mut kept, now);
    (pieces, kept)
}

/// Delete the pieces whose forecast is over or that newer runs cover whole, and files no piece
/// is (left by a download cut short), then write the list.
pub(super) fn prune(dir: &Path, pieces: &mut Vec<Piece>, notes: &mut Vec<Note>, now: f64) {
    for i in mosaic::spent(pieces, now) {
        if i < pieces.len() && i < notes.len() {
            pieces.remove(i);
            let n = notes.remove(i);
            let _ = std::fs::remove_file(dir.join(n.file));
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let ours = name.ends_with(".grb2") && !name.starts_with("forecast");
            if ours && !notes.iter().any(|n| n.file == name) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    // Nothing downloaded yet: the folder comes with the first forecast.
    if notes.is_empty() && !dir.exists() {
        return;
    }
    if let Err(e) = std::fs::write(
        dir.join(INDEX),
        serde_json::to_string(notes).unwrap_or_default(),
    ) {
        log::warn!("couldn't save the list of forecasts: {e}");
    }
}

/// The kind [`piece_file`] put in a piece's file name.
fn kind_of_file(file: &str) -> Option<Kind> {
    match file.split('-').next()? {
        "gfs1" => Some(Kind::GfsOverview),
        "gfs" => Some(Kind::Gfs),
        "hrrr" => Some(Kind::Hrrr),
        _ => None,
    }
}

pub(super) fn piece_file(run: i64, a: &Area, kind: Kind) -> String {
    // The overview's pieces (1 degree) apart from the detail's, which may cover the same box,
    // and HRRR's apart from both.
    let grid = match kind {
        Kind::GfsOverview => "gfs1",
        Kind::Gfs => "gfs",
        Kind::Hrrr => "hrrr",
    };
    format!(
        "{grid}-{run}-{}_{}_{}_{}.grb2",
        a.west, a.south, a.east, a.north
    )
}

/// The pieces changed: say so, and ask the map for barbs again.
pub(super) fn set_pieces(w: &mut WeatherState, pieces: Vec<Piece>, notes: Vec<Note>) {
    w.view.forecast = summary(&pieces, clock::real_unix());
    w.pieces = Arc::new(pieces);
    w.notes = notes;
    // Every chart's barbs are out of date: each asks again.
    w.barbs.clear_all();
}

pub(super) fn summary(pieces: &[Piece], now: f64) -> Option<About> {
    let newest = pieces.iter().map(|p| p.run_unix).max()?;
    // From the last time before now (it's interpolated from), on.
    let mut times: Vec<f64> = pieces
        .iter()
        .flat_map(|p| p.forecast.steps.iter().map(|s| s.valid_unix))
        .collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let from = times.iter().rev().find(|&&t| t <= now).copied();
    times.retain(|&t| from.is_none_or(|f| t >= f));
    let kinds: Vec<Kind> = pieces.iter().map(|p| p.kind).collect();
    Some(About {
        source: models(&kinds).join(" + "),
        made_unix: newest as f64,
        first_unix: times.first().copied().unwrap_or(0.0),
        last_unix: times.last().copied().unwrap_or(0.0),
        times,
        pieces: pieces.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const PACIFIC: &[u8] =
        include_bytes!("../../../weather/testdata/gfs-2026110912-f120-pacific.grb2");

    #[test]
    fn pieces_are_kept_listed_and_spent_ones_go() {
        let dir = std::env::temp_dir().join(format!("chartcore-wind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // An old single forecast, from before pieces, moves in as a piece, listed; a file no
        // piece is goes.
        std::fs::write(dir.join(OLD_FILE), PACIFIC).unwrap();
        std::fs::write(dir.join("leftover.grb2"), b"x").unwrap();
        // At the sample's own run time, not the real clock: it would be spent once that passed.
        let now = weather::read(PACIFIC).unwrap().ref_unix;
        let (mut pieces, mut notes) = load(&dir, now);
        assert_eq!((pieces.len(), notes.len()), (1, 1));
        assert!(dir.join(&notes[0].file).exists());
        assert!(!dir.join(OLD_FILE).exists() && !dir.join("leftover.grb2").exists());
        // Read again from the list: the same.
        assert_eq!(load(&dir, now).1, notes);
        // Once its forecast is over, it goes, file and all.
        let file = notes[0].file.clone();
        prune(&dir, &mut pieces, &mut notes, 2e9);
        assert!(pieces.is_empty() && !dir.join(file).exists());
        assert_eq!(std::fs::read_to_string(dir.join(INDEX)).unwrap(), "[]");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_install_has_no_list_to_save() {
        let dir = std::env::temp_dir().join(format!("chartcore-wind-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (pieces, notes) = load(&dir, 2e9);
        assert!(pieces.is_empty() && notes.is_empty());
        assert!(!dir.exists());
    }
}
