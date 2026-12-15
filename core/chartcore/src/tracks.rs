//! Tracks (FR-NAV-005, ADR-0009 phase 3): where the boat has been, recorded by hand (Record
//! track on the boat's card, Stop on the chip it shows).
//!
//! While recording, each point is appended to `tracks/recording.log` as it's taken, so a power
//! cut or a restart loses nothing: the app opens with the recording still going (a new segment,
//! since there's a gap). Stopping writes the track as a GPX file in `tracks/`, named like a
//! route from the places near its ends and the date, and removes the log.
//!
//! A point is taken when the boat has moved `boat.track_spacing` metres (default 20) from the
//! last one, checked every 2 s; a boat at anchor adds nothing.
//!
//! A line of the log that doesn't parse is skipped, so a half-written last line (the power
//! went mid-write) does no harm (hard rule 5).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;

use crate::saved::{self, SavedState};
use crate::{SharedState, lock, route, tide};
use settings::keys;

pub(crate) const TRACKS: &str = "tracks";
const LOG: &str = "recording.log";
/// The ids of the tracks shown on the chart, one a line: they stay until cleared, across
/// restarts.
const SHOWN: &str = "shown.txt";
const EVERY: Duration = Duration::from_secs(2);

/// The track being recorded: when it started, and its points ([lat, lon, unix]) in unbroken
/// runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recording {
    pub start_unix: f64,
    pub segments: Vec<Vec<[f64; 3]>>,
}

impl Recording {
    fn points(&self) -> impl Iterator<Item = &[f64; 3]> {
        self.segments.iter().flatten()
    }
    fn length_m(&self) -> f64 {
        self.segments
            .iter()
            .map(|seg| length(seg.iter().map(|p| [p[0], p[1]])))
            .sum()
    }
}

/// What the shells see of a recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordingView {
    pub start_unix: f64,
    pub points: usize,
    pub length_m: f64,
    /// The newest point [lat, lon], if the current run has one: the shell draws on from it to
    /// the boat, so the line doesn't stop short of the boat between points.
    pub last: Option<[f64; 2]>,
    /// When its first point was taken, unix seconds: how far back the timeline can show the boat
    /// along it.
    pub first_unix: Option<f64>,
}

pub fn view(r: &Recording) -> RecordingView {
    RecordingView {
        start_unix: r.start_unix,
        points: r.points().count(),
        length_m: r.length_m(),
        last: r
            .segments
            .last()
            .and_then(|s| s.last())
            .map(|p| [p[0], p[1]]),
        first_unix: r.points().next().map(|p| p[2]),
    }
}

/// Where the track being recorded says the boat was at `unix`, for the timeline moved back (a
/// ghost boat following the track it left behind it): between the two points either side of it,
/// at the time between them; at the last point before a gap, or before the first move of a new
/// run. None before the first point.
pub fn ghost_at(r: &Recording, unix: f64) -> Option<route::Ghost> {
    // Each run is in time order: the last run that started by then, and within it the points
    // either side, found by halving (this runs on every state read while the timeline is moved
    // back).
    let run = r
        .segments
        .iter()
        .rev()
        .find(|s| s.first().is_some_and(|p| p[2] <= unix))?;
    let heading = |a: &[f64; 3], b: &[f64; 3]| route::leg([a[0], a[1]], [b[0], b[1]]).bearing_deg;
    let after = run.partition_point(|p| p[2] <= unix);
    let (lat, lon, deg) = match (run.get(after.wrapping_sub(1)), run.get(after)) {
        (Some(a), Some(b)) if b[2] > a[2] => {
            let f = ((unix - a[2]) / (b[2] - a[2])).clamp(0.0, 1.0);
            (
                a[0] + (b[0] - a[0]) * f,
                a[1] + (b[1] - a[1]) * f,
                heading(a, b),
            )
        }
        // Past the run's last point (or its only one): there, heading as it came.
        (Some(a), _) => {
            let deg = after
                .checked_sub(2)
                .and_then(|i| run.get(i))
                .map_or(0.0, |before| heading(before, a));
            (a[0], a[1], deg)
        }
        (None, _) => return None,
    };
    Some(route::Ghost {
        lat,
        lon,
        deg,
        phase: route::GhostPhase::Underway,
    })
}

/// What became of the last recording stopped, for the shells to say so: `seq` changes at each
/// stop. Saved: `id` is the new track's. Not saved: no `id`, and `error` says why, or neither
/// when it was too short to keep (fewer than 2 points).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stopped {
    pub seq: u64,
    pub id: Option<String>,
    pub error: Option<String>,
}

/// A saved track, as the shells list it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SavedTrack {
    /// Its file's name without ".gpx".
    pub id: String,
    pub name: String,
    pub points: usize,
    pub length_m: f64,
    pub start_unix: Option<f64>,
    pub end_unix: Option<f64>,
    /// [south, west, north, east], degrees.
    pub bounds: [f64; 4],
    /// Drawn on the chart (Show on the chart in Storage).
    pub shown: bool,
    /// Its points, [lat, lon], in unbroken runs: drawn when shown.
    #[serde(skip)]
    pub segments: Vec<Vec<[f64; 2]>>,
}

pub(crate) fn length(points: impl Iterator<Item = [f64; 2]>) -> f64 {
    let mut total = 0.0;
    let mut last: Option<[f64; 2]> = None;
    for p in points {
        if let Some(a) = last {
            total += route::leg(a, p).distance_m;
        }
        last = Some(p);
    }
    total
}

/// The saved tracks in `dir` (the `saved` folder), and a recording left going, if any.
pub fn open(dir: &Path) -> (Vec<SavedTrack>, Option<Recording>) {
    let tracks = dir.join(TRACKS);
    if let Err(e) = std::fs::create_dir_all(&tracks) {
        log::warn!("couldn't make the tracks folder: {e}");
    }
    let log = tracks.join(LOG);
    let recording = std::fs::read_to_string(&log)
        .ok()
        .and_then(|text| read_log(&text))
        .map(|mut r| {
            // The app was closed (or the power went): what follows is after a gap.
            r.segments.push(Vec::new());
            append(&log, "seg\n");
            r
        });
    let mut list = list(&tracks);
    let shown = read_shown(&tracks);
    for t in &mut list {
        t.shown = shown.contains(&t.id);
    }
    (list, recording)
}

fn read_shown(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(SHOWN))
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// Which tracks are shown, written down for the next start.
fn write_shown(dir: &Path, tracks: &[SavedTrack]) {
    let text: String = tracks
        .iter()
        .filter(|t| t.shown)
        .map(|t| format!("{}\n", t.id))
        .collect();
    if let Err(e) = saved::write_whole(&dir.join(SHOWN), &text) {
        log::warn!("couldn't save which tracks are shown: {e}");
    }
}

/// A recording from its log: "start <unix>", then "seg" before each run of points and
/// "<unix> <lat> <lon>" for each point.
fn read_log(text: &str) -> Option<Recording> {
    let mut r: Option<Recording> = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next(), parts.next()) {
            (Some("start"), Some(t), None) => {
                r = t
                    .parse()
                    .ok()
                    .filter(|t: &f64| t.is_finite())
                    .map(|start_unix| Recording {
                        start_unix,
                        segments: vec![Vec::new()],
                    });
            }
            (Some("seg"), None, None) => {
                if let Some(r) = r.as_mut() {
                    r.segments.push(Vec::new());
                }
            }
            (Some(t), Some(lat), Some(lon)) => {
                let (Ok(t), Ok(lat), Ok(lon)) = (t.parse(), lat.parse(), lon.parse()) else {
                    continue;
                };
                if vessel::on_earth(lat, lon)
                    && let Some(seg) = r.as_mut().and_then(|r| r.segments.last_mut())
                {
                    seg.push([lat, lon, t]);
                }
            }
            _ => {}
        }
    }
    if let Some(r) = r.as_mut() {
        r.segments.retain(|s| !s.is_empty());
    }
    r
}

/// Add `line` to the recording's log. A failure (a full card) is logged once, not for every
/// point after it, until a line is written again. One flag for the process: it only spares
/// the log, and one card holds every core's recordings.
fn append(path: &Path, line: &str) {
    static FAILING: AtomicBool = AtomicBool::new(false);
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| f.write_all(line.as_bytes()));
    match written {
        Ok(()) => FAILING.store(false, Ordering::Relaxed),
        Err(e) if !FAILING.swap(true, Ordering::Relaxed) => {
            log::warn!("the track being recorded couldn't be saved: {e}");
        }
        Err(_) => {}
    }
}

/// The tracks in `dir`, newest first. A file that can't be read, or has no track, isn't listed.
fn list(dir: &Path) -> Vec<SavedTrack> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut tracks: Vec<SavedTrack> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("gpx") {
                return None;
            }
            let id = path.file_stem()?.to_str()?.to_string();
            let g = gpx::read(&std::fs::read_to_string(&path).ok()?).ok()?;
            let t = g.tracks.first()?;
            let segments: Vec<Vec<[f64; 2]>> = t
                .segments
                .iter()
                .map(|s| s.iter().map(|p| [p.lat, p.lon]).collect::<Vec<_>>())
                .filter(|s| !s.is_empty())
                .collect();
            let times = t.segments.iter().flatten().filter_map(|p| p.time);
            let (start, end) = times.fold((None, None), |(a, b): (Option<f64>, Option<f64>), t| {
                (
                    Some(a.map_or(t, |a| a.min(t))),
                    Some(b.map_or(t, |b| b.max(t))),
                )
            });
            Some(SavedTrack {
                name: t
                    .name
                    .clone()
                    .or(g.name.clone())
                    .unwrap_or_else(|| id.clone()),
                id,
                points: segments.iter().map(Vec::len).sum(),
                length_m: segments.iter().map(|s| length(s.iter().copied())).sum(),
                start_unix: start,
                end_unix: end,
                bounds: segments.iter().flatten().fold(
                    [90.0, 180.0, -90.0, -180.0],
                    |[s, w, n, e]: [f64; 4], &[lat, lon]| {
                        [s.min(lat), w.min(lon), n.max(lat), e.max(lon)]
                    },
                ),
                shown: false,
                segments,
            })
        })
        .collect();
    tracks.sort_by(|a, b| b.id.cmp(&a.id));
    tracks
}

fn tracks_dir(saved: &SavedState) -> Option<PathBuf> {
    saved.dir.as_ref().map(|d| d.join(TRACKS))
}

/// The list read again, keeping which tracks are shown (and `also_shown`, a track just saved).
pub(crate) fn refresh(
    shared: &SharedState,
    dir: &Path,
    error: Option<String>,
    also_shown: Option<&str>,
) {
    let mut fresh = list(dir);
    let mut s = lock(shared);
    for t in &mut fresh {
        t.shown = also_shown == Some(t.id.as_str())
            || s.saved.tracks.iter().any(|old| old.id == t.id && old.shown);
    }
    write_shown(dir, &fresh);
    s.saved.tracks = fresh;
    s.saved.last_error = error;
    s.saved.tracks_version += 1;
}

/// Start recording, from the boat's position now if it has one.
pub fn start(shared: &SharedState, now_unix: f64) {
    {
        let mut s = lock(shared);
        let Some(dir) = tracks_dir(&s.saved) else {
            return;
        };
        if s.saved.recording.is_some() {
            return;
        }
        let _ = std::fs::create_dir_all(&dir);
        let log = dir.join(LOG);
        let _ = std::fs::remove_file(&log);
        append(&log, &format!("start {}\n", now_unix.round()));
        s.saved.recording = Some(Recording {
            start_unix: now_unix.round(),
            segments: vec![Vec::new()],
        });
        s.saved.tracks_version += 1;
    }
    tick(shared, now_unix);
}

/// Every 2 s while the core runs: a point, if recording and the boat has moved far enough.
pub async fn watch(shared: SharedState) {
    let mut every = crate::clock::every(EVERY);
    loop {
        every.tick().await;
        tick(&shared, crate::clock::real_unix());
    }
}

fn tick(shared: &SharedState, now_unix: f64) {
    let mut s = lock(shared);
    if s.saved.recording.is_none() {
        return;
    }
    let Some(here) = s
        .vessel
        .snapshot(std::time::Instant::now())
        .fresh_position()
    else {
        return;
    };
    let spacing = keys::number(&s.settings.view.values, keys::BOAT_TRACK_SPACING).max(1.0);
    let Some(log) = tracks_dir(&s.saved).map(|d| d.join(LOG)) else {
        return;
    };
    let Some(r) = s.saved.recording.as_mut() else {
        return;
    };
    let far_enough = r
        .points()
        .last()
        .is_none_or(|p| route::leg([p[0], p[1]], here).distance_m >= spacing);
    if !far_enough {
        return;
    }
    if r.segments.is_empty() {
        r.segments.push(Vec::new());
    }
    let t = now_unix.round();
    if let Some(seg) = r.segments.last_mut() {
        seg.push([here[0], here[1], t]);
    }
    append(&log, &format!("{t} {:.7} {:.7}\n", here[0], here[1]));
    s.saved.tracks_version += 1;
}

/// Stop recording and save the track (`utc_offset_min`: the device's offset from UTC, for the
/// local date in its name). A track of fewer than 2 points isn't kept.
pub fn stop(shared: &SharedState, utc_offset_min: i32) {
    let (dir, recording) = {
        let mut s = lock(shared);
        let Some(dir) = tracks_dir(&s.saved) else {
            return;
        };
        s.saved.tracks_version += 1;
        (dir, s.saved.recording.take())
    };
    let Some(r) = recording else {
        return;
    };
    let mut error: Option<String> = None;
    let mut saved_as = None;
    let points: Vec<&[f64; 3]> = r.points().collect();
    if let (true, Some(first), Some(last)) = (points.len() >= 2, points.first(), points.last()) {
        let name = saved::auto_name(
            "Track",
            tide::place_near(first[0], first[1]),
            tide::place_near(last[0], last[1]),
            r.start_unix,
            utc_offset_min,
        );
        let stem = saved::unique_stem(&dir, &saved::file_stem(&name, r.start_unix, utc_offset_min));
        let text = gpx::write(&track_gpx(&name, &r));
        error = saved::write_whole(&dir.join(format!("{stem}.gpx")), &text)
            .err()
            .map(|e| format!("Couldn't save the track: {e}"));
        saved_as = Some(stem);
    }
    // Kept if the file couldn't be written, so the recording isn't lost.
    if error.is_none() {
        let _ = std::fs::remove_file(dir.join(LOG));
    }
    // Still on the chart, now as the saved track, until cleared.
    refresh(shared, &dir, error.clone(), saved_as.as_deref());
    let mut s = lock(shared);
    let seq = s.saved.track_stopped.as_ref().map_or(1, |t| t.seq + 1);
    s.saved.track_stopped = Some(Stopped {
        seq,
        id: saved_as.filter(|_| error.is_none()),
        error,
    });
}

fn track_gpx(name: &str, r: &Recording) -> gpx::Gpx {
    gpx::Gpx {
        name: Some(name.to_string()),
        time: Some(r.start_unix),
        tracks: vec![gpx::Track {
            name: Some(name.to_string()),
            desc: None,
            segments: r
                .segments
                .iter()
                .filter(|s| !s.is_empty())
                .map(|s| {
                    s.iter()
                        .map(|&[lat, lon, t]| gpx::Point {
                            lat,
                            lon,
                            time: Some(t),
                            ..gpx::Point::default()
                        })
                        .collect()
                })
                .collect(),
        }],
        ..gpx::Gpx::default()
    }
}

/// Draw a saved track on the chart, or clear it from the chart; remembered across restarts.
pub fn show(shared: &SharedState, id: &str, on: bool) {
    let mut s = lock(shared);
    if let Some(t) = s.saved.tracks.iter_mut().find(|t| t.id == id) {
        t.shown = on;
    }
    if let Some(dir) = tracks_dir(&s.saved) {
        write_shown(&dir, &s.saved.tracks);
    }
    s.saved.tracks_version += 1;
}

pub fn rename(shared: &SharedState, id: &str, name: &str) {
    let Some(dir) = tracks_dir(&lock(shared).saved) else {
        return;
    };
    if !saved::is_plain(id) || name.trim().is_empty() {
        return;
    }
    let result = saved::rename_file(&dir, id, name, |g, name| {
        if let Some(t) = g.tracks.first_mut() {
            t.name = Some(name.to_string());
        }
    });
    // Still shown under its new name.
    if let Ok(new_id) = &result {
        let mut s = lock(shared);
        if let Some(t) = s.saved.tracks.iter_mut().find(|t| t.id == id) {
            t.id.clone_from(new_id);
        }
    }
    refresh(
        shared,
        &dir,
        result
            .err()
            .map(|e| format!("Couldn't rename the track: {e}")),
        None,
    );
}

pub fn delete(shared: &SharedState, id: &str) {
    let Some(dir) = tracks_dir(&lock(shared).saved) else {
        return;
    };
    if !saved::is_plain(id) {
        return;
    }
    let error = std::fs::remove_file(dir.join(format!("{id}.gpx")))
        .err()
        .map(|e| format!("Couldn't delete the track: {e}"));
    refresh(shared, &dir, error, None);
}

/// A track's line; `id` empty for the one being recorded. The app finds a tapped track by it.
fn line_feature(segments: Vec<Vec<[f64; 2]>>, id: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "Feature",
        "properties": { "id": id, "recording": id.is_empty() },
        "geometry": {
            "type": "MultiLineString",
            // A line needs two points: MapLibre drops the whole feature for one shorter.
            "coordinates": segments
                .into_iter()
                .filter(|s| s.len() >= 2)
                .map(|s| s.into_iter().map(|[lat, lon]| [lon, lat]).collect::<Vec<_>>())
                .collect::<Vec<_>>()
        }
    })
}

/// The tracks shown on the chart, and the one being recorded, as GeoJSON lines; fetched again
/// when `tracks_version` changes.
pub fn geojson(saved: &SavedState) -> String {
    let mut features: Vec<serde_json::Value> = saved
        .tracks
        .iter()
        .filter(|t| t.shown)
        .map(|t| line_feature(t.segments.clone(), &t.id))
        .collect();
    if let Some(r) = &saved.recording {
        let segments = r
            .segments
            .iter()
            .map(|s| s.iter().map(|p| [p[0], p[1]]).collect())
            .collect();
        features.push(line_feature(segments, ""));
    }
    serde_json::json!({ "type": "FeatureCollection", "features": features }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_survives_a_torn_last_line() {
        let r = read_log(
            "start 100\n100 47.6 -122.4\n110 47.61 -122.4\nseg\n200 47.62 -122.4\n210 47.6",
        )
        .unwrap();
        assert_eq!(r.start_unix, 100.0);
        assert_eq!(r.segments.len(), 2);
        assert_eq!(r.segments[1], vec![[47.62, -122.4, 200.0]]);
        assert!(
            read_log("100 47.6 -122.4\n").is_none(),
            "no start: no recording"
        );
        assert!(read_log("start x\n").is_none());
        // Nonsense skipped, not a panic.
        let r = read_log("start 1\n1 999 0\n2 NaN 1\nseg seg seg\n3 1 1\n").unwrap();
        assert_eq!(r.points().count(), 1);
    }

    #[test]
    fn a_track_is_recorded_resumed_saved_shown_renamed_and_deleted() {
        let dir = std::env::temp_dir().join(format!("chartcore-tracks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shared = SharedState::default();
        crate::user_settings::open(&shared, &dir.join("settings.db"));
        saved::open(&shared);
        let tracks = dir.join("saved").join(TRACKS);

        // No position: started, but no points yet.
        start(&shared, 1_794_075_900.0);
        assert_eq!(
            lock(&shared)
                .saved
                .recording
                .as_ref()
                .map(|r| r.points().count()),
            Some(0)
        );
        // Points as if taken, through the log (positions come from the GPS in the app).
        append(
            &tracks.join(LOG),
            "1794075910 47.68 -122.41\n1794075920 47.69 -122.42\n",
        );
        // A restart: the recording goes on, after a gap.
        lock(&shared).saved.recording = None;
        saved::open(&shared);
        {
            let s = lock(&shared);
            let r = s.saved.recording.as_ref().expect("still recording");
            assert_eq!((r.points().count(), r.segments.len()), (2, 2));
        }
        stop(&shared, -480);
        assert!(!tracks.join(LOG).exists());
        let list = lock(&shared).saved.tracks.clone();
        let stopped = lock(&shared).saved.track_stopped.clone().expect("told");
        assert_eq!(
            (stopped.seq, stopped.id.as_ref(), stopped.error),
            (1, Some(&list[0].id), None)
        );
        assert_eq!(list.len(), 1, "{:?}", lock(&shared).saved.last_error);
        assert!(list[0].id.starts_with("2026-11-07 1025 "), "{}", list[0].id);
        assert_eq!(
            (list[0].points, list[0].start_unix, list[0].end_unix),
            (2, Some(1_794_075_910.0), Some(1_794_075_920.0))
        );
        assert!(list[0].length_m > 1000.0);

        // Left on the chart once saved, and still after a restart, until cleared.
        assert!(list[0].shown);
        assert!(geojson(&lock(&shared).saved).contains("MultiLineString"));
        saved::open(&shared);
        assert!(lock(&shared).saved.tracks[0].shown);
        show(&shared, &list[0].id, false);
        saved::open(&shared);
        assert!(!lock(&shared).saved.tracks[0].shown);
        show(&shared, &list[0].id, true);
        let one_point = line_feature(vec![vec![[1.0, 2.0], [1.5, 2.5]], vec![[3.0, 4.0]]], "x");
        assert_eq!(
            one_point["geometry"]["coordinates"]
                .as_array()
                .map(Vec::len),
            Some(1)
        );
        rename(&shared, &list[0].id, "Friday sail");
        let renamed = lock(&shared).saved.tracks.clone();
        assert_eq!(
            (renamed[0].id.as_str(), renamed[0].shown),
            ("2026-11-07 1025 Friday sail", true)
        );
        saved::open(&shared);
        assert!(
            lock(&shared).saved.tracks[0].shown,
            "shown under its new name"
        );

        // Too short to keep: said so, with no track and no error.
        start(&shared, 1_794_080_000.0);
        stop(&shared, -480);
        assert_eq!(lock(&shared).saved.tracks.len(), 1);
        let stopped = lock(&shared).saved.track_stopped.clone().expect("told");
        assert_eq!((stopped.seq, stopped.id, stopped.error), (2, None, None));

        delete(&shared, "../settings");
        assert!(dir.join("settings.db").exists());
        delete(&shared, "2026-11-07 1025 Friday sail");
        assert!(lock(&shared).saved.tracks.is_empty());
        drop(shared);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_ghost_goes_back_along_the_track() {
        let r = Recording {
            start_unix: 100.0,
            segments: vec![
                vec![[47.0, -122.0, 100.0], [47.01, -122.0, 200.0]],
                vec![[47.02, -122.0, 400.0], [47.02, -121.99, 500.0]],
            ],
        };
        assert!(ghost_at(&r, 50.0).is_none());
        // Half way along the first stretch, heading north.
        let g = ghost_at(&r, 150.0).expect("a ghost");
        assert!((g.lat - 47.005).abs() < 1e-9 && g.deg.abs() < 1.0);
        // In the gap between runs: where the first run ended.
        let g = ghost_at(&r, 300.0).expect("a ghost");
        assert!((g.lat - 47.01).abs() < 1e-9);
        // On the second run, heading east; after the last point, at it.
        let g = ghost_at(&r, 450.0).expect("a ghost");
        assert!((g.lon + 121.995).abs() < 1e-9 && (g.deg - 90.0).abs() < 1.0);
        let g = ghost_at(&r, 900.0).expect("a ghost");
        assert!((g.lon + 121.99).abs() < 1e-9);
    }
}
