//! Import and export (FR-NAV-007, ADR-0009 §4): saved things to and from one GPX file of the
//! user's choosing, on the Storage page.
//!
//! **Export** writes the routes, tracks and markers chosen into one file. **Import** reads a
//! file first (`read`) and shows what's in it (the state's `import`), then adds what's chosen
//! (`add`): each route and track as a new file in `saved/`, the waypoints as markers. Files from
//! other apps hold loose waypoints and extras we don't use: waypoints become markers (their
//! symbol picks the icon, markers.rs), the rest is left out. The file is untrusted: the `gpx`
//! crate never panics on it (hard rule 5), and a file over [`MOST_BYTES`] isn't read.
//!
//! The shell picks the file (a Save or Open dialog, or a list on a kiosk) and sends its path.
//!
//! **Dashboards** go to and from a file of their own ([`settings::dashfile`], ".owdash"): a
//! file with that extension is read as one, and shows its dashboards in `import`; the shell
//! adds the ones ticked to setting "dashboards.list" itself (it alone knows the Default
//! dashboard, made for its screen). Export writes the dashboards the shell sends.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use settings::dashfile;

use crate::markers::{self, Marker};
use crate::saved::{self, SavedState};
use crate::{SharedState, lock, route, tracks};

/// A GPX file larger than this isn't read: far more than any route or season of tracks.
const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// Markers closer than this to one already there, degrees (about a meter), are the same one:
/// importing a file twice doesn't double them.
const SAME_SPOT_DEG: f64 = 1e-5;

/// A file read for importing, held until its things are added or it's put away.
#[derive(Debug, Clone, Default)]
pub struct Import {
    pub gpx: gpx::Gpx,
    pub view: ImportView,
}

/// What the shells see of a file read for importing.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ImportView {
    /// The file's name, to show.
    pub file_name: String,
    /// Its routes and tracks, in the file's order: what `add` names by index.
    pub routes: Vec<Item>,
    pub tracks: Vec<Item>,
    /// Its waypoints, as the markers they'd become.
    pub markers: Vec<MarkerItem>,
    /// A dashboards file's dashboards, each as setting "dashboards.list" keeps it.
    pub dashboards: Vec<Value>,
    /// Dashboards in the file that couldn't be added (damaged, or past the most there can be).
    pub dashboards_left_out: usize,
    /// Why it couldn't be read, in plain words; then nothing else is filled in.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub name: String,
    pub points: usize,
    pub length_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MarkerItem {
    #[serde(flatten)]
    pub marker: Marker,
    /// A marker is at this spot already: adding it adds nothing.
    pub here: bool,
}

fn on_earth(p: &gpx::Point) -> bool {
    vessel::on_earth(p.lat, p.lon)
}

fn route_points(r: &gpx::Route) -> Vec<[f64; 2]> {
    r.points
        .iter()
        .filter(|p| on_earth(p))
        .map(|p| [p.lat, p.lon])
        .collect()
}

fn track_segments(t: &gpx::Track) -> Vec<Vec<gpx::Point>> {
    t.segments
        .iter()
        .map(|s| {
            s.iter()
                .filter(|p| on_earth(p))
                .cloned()
                .collect::<Vec<_>>()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

fn route_length(wps: &[[f64; 2]]) -> f64 {
    wps.iter()
        .zip(wps.iter().skip(1))
        .map(|(&a, &b)| route::leg(a, b).distance_m)
        .sum()
}

fn track_length(segments: &[Vec<gpx::Point>]) -> f64 {
    segments
        .iter()
        .map(|s| tracks::length(s.iter().map(|p| [p.lat, p.lon])))
        .sum()
}

/// A route or track's name: its own, else the file's, else "Route 2" (its place in the file).
fn name_of(own: &Option<String>, g: &gpx::Gpx, what: &str, index: usize) -> String {
    own.as_deref()
        .or(g.name.as_deref())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map_or_else(|| format!("{what} {}", index + 1), str::to_string)
}

fn is_new(m: &Marker, have: &[Marker]) -> bool {
    !have
        .iter()
        .any(|h| (h.lat - m.lat).abs() < SAME_SPOT_DEG && (h.lon - m.lon).abs() < SAME_SPOT_DEG)
}

fn view_of(g: &gpx::Gpx, file_name: String, have: &[Marker]) -> ImportView {
    let waypoints = markers::from_import(g);
    ImportView {
        file_name,
        routes: g
            .routes
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let wps = route_points(r);
                Item {
                    name: name_of(&r.name, g, "Route", i),
                    points: wps.len(),
                    length_m: route_length(&wps),
                }
            })
            .collect(),
        tracks: g
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let segments = track_segments(t);
                Item {
                    name: name_of(&t.name, g, "Track", i),
                    points: segments.iter().map(Vec::len).sum(),
                    length_m: track_length(&segments),
                }
            })
            .collect(),
        markers: waypoints
            .into_iter()
            .map(|m| MarkerItem {
                here: !is_new(&m, have),
                marker: m,
            })
            .collect(),
        error: None,
        ..ImportView::default()
    }
}

/// Whether the file at `path` is a dashboards file, by its extension.
pub fn is_dashboards(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(dashfile::EXTENSION))
}

/// Read a dashboards file to show its dashboards; the shell adds them.
fn read_dashboards(shared: &SharedState, path: &Path, file_name: String) {
    let read = std::fs::metadata(path)
        .map_err(|e| e.to_string())
        .and_then(|m| {
            if m.len() > dashfile::MOST_BYTES {
                Err("it's too large".to_string())
            } else {
                std::fs::read(path).map_err(|e| e.to_string())
            }
        })
        .and_then(|bytes| dashfile::read(&String::from_utf8_lossy(&bytes)));
    let view = match read {
        Ok(r) => ImportView {
            file_name,
            dashboards: r.dashboards,
            dashboards_left_out: r.left_out,
            ..ImportView::default()
        },
        Err(e) => ImportView {
            file_name,
            error: Some(format!("Couldn't read this file: {e}")),
            ..ImportView::default()
        },
    };
    lock(shared).saved.import = Some(Import {
        gpx: gpx::Gpx::default(),
        view,
    });
}

/// Read the GPX file (or dashboards file) at `path` to show what's in it, before adding any of it.
pub fn read(shared: &SharedState, path: &Path) {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if is_dashboards(path) {
        read_dashboards(shared, path, file_name);
        return;
    }
    let read = std::fs::metadata(path)
        .map_err(|e| e.to_string())
        .and_then(|m| {
            if m.len() > MOST_BYTES {
                Err("it's too large".to_string())
            } else {
                std::fs::read(path).map_err(|e| e.to_string())
            }
        })
        .and_then(|bytes| gpx::read(&String::from_utf8_lossy(&bytes)).map_err(|e| e.to_string()));
    let mut s = lock(shared);
    s.saved.import = Some(match read {
        Ok(g) => {
            let view = view_of(&g, file_name, &s.saved.markers);
            Import { gpx: g, view }
        }
        Err(e) => Import {
            gpx: gpx::Gpx::default(),
            view: ImportView {
                file_name,
                error: Some(format!("Couldn't read this file: {e}")),
                ..ImportView::default()
            },
        },
    });
}

/// Put the file read for importing away, adding nothing.
pub fn close(shared: &SharedState) {
    lock(shared).saved.import = None;
}

/// "2 routes", "1 track".
fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "a, b and c".
fn listed(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Add the routes, tracks and waypoints at these indexes in the file read; waypoints only where
/// there isn't a marker already. `utc_offset_min`: the device's offset from UTC, for the
/// date in the new files' names.
pub fn add(
    shared: &SharedState,
    route_indexes: &[usize],
    track_indexes: &[usize],
    marker_indexes: &[usize],
    now_unix: f64,
    utc_offset_min: i32,
) {
    let (dir, import) = {
        let mut s = lock(shared);
        let (Some(dir), Some(import)) = (s.saved.dir.clone(), s.saved.import.take()) else {
            return;
        };
        (dir, import)
    };
    let g = &import.gpx;
    let mut errors = Vec::new();
    let mut added = (0, 0, 0);

    let routes_dir = dir.join(saved::ROUTES);
    for &i in route_indexes {
        let Some(r) = g.routes.get(i) else { continue };
        let wps = route_points(r);
        if wps.len() < 2 {
            continue;
        }
        let name = name_of(&r.name, g, "Route", i);
        let when = g.time.unwrap_or(now_unix);
        let stem = saved::unique_stem(&routes_dir, &saved::file_stem(&name, when, utc_offset_min));
        let file = gpx::Gpx {
            name: Some(name.clone()),
            time: Some(when.round()),
            routes: vec![gpx::Route {
                name: Some(name),
                desc: r.desc.clone(),
                points: wps
                    .iter()
                    .map(|&[lat, lon]| gpx::Point {
                        lat,
                        lon,
                        ..gpx::Point::default()
                    })
                    .collect(),
            }],
            ..gpx::Gpx::default()
        };
        match saved::write_whole(&routes_dir.join(format!("{stem}.gpx")), &gpx::write(&file)) {
            Ok(()) => added.0 += 1,
            Err(e) => errors.push(e.to_string()),
        }
    }

    let tracks_dir = dir.join(tracks::TRACKS);
    for &i in track_indexes {
        let Some(t) = g.tracks.get(i) else { continue };
        let segments = track_segments(t);
        if segments.iter().map(Vec::len).sum::<usize>() < 2 {
            continue;
        }
        let name = name_of(&t.name, g, "Track", i);
        // Named by when it was sailed, if its points say.
        let when = segments
            .iter()
            .flatten()
            .find_map(|p| p.time)
            .or(g.time)
            .unwrap_or(now_unix);
        let stem = saved::unique_stem(&tracks_dir, &saved::file_stem(&name, when, utc_offset_min));
        let file = gpx::Gpx {
            name: Some(name.clone()),
            time: Some(when.round()),
            tracks: vec![gpx::Track {
                name: Some(name),
                desc: t.desc.clone(),
                segments,
            }],
            ..gpx::Gpx::default()
        };
        match saved::write_whole(&tracks_dir.join(format!("{stem}.gpx")), &gpx::write(&file)) {
            Ok(()) => added.1 += 1,
            Err(e) => errors.push(e.to_string()),
        }
    }

    if !marker_indexes.is_empty() {
        let waypoints = markers::from_import(g);
        let mut s = lock(shared);
        for &i in marker_indexes {
            let Some(mut m) = waypoints.get(i).cloned() else {
                continue;
            };
            if s.saved.markers.len() >= markers::MOST {
                break;
            }
            if is_new(&m, &s.saved.markers) {
                if m.at_unix <= 0.0 {
                    m.at_unix = now_unix.round();
                }
                s.saved.markers.push(m);
                added.2 += 1;
            }
        }
    }
    if added.2 > 0 {
        saved::save_markers(shared);
    }

    let error = errors
        .first()
        .map(|e| format!("Couldn't add everything: {e}"));
    saved::refresh_routes(shared, &routes_dir, error.clone());
    tracks::refresh(shared, &tracks_dir, error, None);
    let mut parts = Vec::new();
    if added.0 > 0 {
        parts.push(counted(added.0, "route", "routes"));
    }
    if added.1 > 0 {
        parts.push(counted(added.1, "track", "tracks"));
    }
    if added.2 > 0 {
        parts.push(counted(added.2, "marker", "markers"));
    }
    let text = if parts.is_empty() {
        "Nothing new to add".to_string()
    } else {
        format!("Added {}", listed(&parts))
    };
    lock(shared).notice(text);
}

/// Write `dashboards` (as the shell has them) into a dashboards file at `path` (".owdash" added
/// if it has no extension).
fn export_dashboards(shared: &SharedState, path: &Path, dashboards: &[Value]) {
    let path: PathBuf = if path.extension().is_none() {
        path.with_extension(dashfile::EXTENSION)
    } else {
        path.to_path_buf()
    };
    let result = saved::write_whole(&path, &dashfile::write(dashboards));
    let mut s = lock(shared);
    match result {
        Ok(()) => {
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            s.saved.last_error = None;
            s.notice(format!(
                "Exported {} to {file}",
                counted(dashboards.len(), "dashboard", "dashboards")
            ));
        }
        Err(e) => s.saved.last_error = Some(format!("Couldn't export: {e}")),
    }
    s.saved.exports_done += 1;
}

/// Write the routes and tracks with these ids, and the markers at these indexes, into one GPX
/// file at `path` (".gpx" added if it has no extension); or, with `dashboards`, those into a
/// dashboards file instead.
pub fn export(
    shared: &SharedState,
    path: &Path,
    route_ids: &[String],
    track_ids: &[String],
    marker_indexes: &[usize],
    dashboards: &[Value],
    now_unix: f64,
) {
    if !dashboards.is_empty() {
        export_dashboards(shared, path, dashboards);
        return;
    }
    let (dir, chosen_markers) = {
        let mut s = lock(shared);
        let Some(dir) = s.saved.dir.clone() else {
            s.saved.last_error =
                Some("Couldn't export: there's no folder for saved things.".into());
            s.saved.exports_done += 1;
            return;
        };
        let chosen: Vec<Marker> = marker_indexes
            .iter()
            .filter_map(|&i| s.saved.markers.get(i).cloned())
            .collect();
        (dir, chosen)
    };
    let read = |folder: &str, id: &str| -> Option<gpx::Gpx> {
        if !saved::is_plain(id) {
            return None;
        }
        let text = std::fs::read_to_string(dir.join(folder).join(format!("{id}.gpx"))).ok()?;
        gpx::read(&text).ok()
    };
    let mut out = gpx::Gpx {
        name: Some("OpenWater".into()),
        time: Some(now_unix.round()),
        waypoints: markers::to_gpx(&chosen_markers).waypoints,
        ..gpx::Gpx::default()
    };
    for id in route_ids {
        if let Some(r) = read(saved::ROUTES, id).and_then(|g| g.routes.into_iter().next()) {
            out.routes.push(r);
        }
    }
    for id in track_ids {
        if let Some(t) = read(tracks::TRACKS, id).and_then(|g| g.tracks.into_iter().next()) {
            out.tracks.push(t);
        }
    }
    let path: PathBuf = if path.extension().is_none() {
        path.with_extension("gpx")
    } else {
        path.to_path_buf()
    };
    let result = saved::write_whole(&path, &gpx::write(&out));
    let mut s = lock(shared);
    match result {
        Ok(()) => {
            let mut parts = Vec::new();
            if !out.routes.is_empty() {
                parts.push(counted(out.routes.len(), "route", "routes"));
            }
            if !out.tracks.is_empty() {
                parts.push(counted(out.tracks.len(), "track", "tracks"));
            }
            if !out.waypoints.is_empty() {
                parts.push(counted(out.waypoints.len(), "marker", "markers"));
            }
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            s.saved.last_error = None;
            s.notice(format!("Exported {} to {file}", listed(&parts)));
        }
        Err(e) => s.saved.last_error = Some(format!("Couldn't export: {e}")),
    }
    s.saved.exports_done += 1;
}

/// The view of the file read for importing, for the state.
pub fn view(saved: &SavedState) -> Option<&ImportView> {
    saved.import.as_ref().map(|i| &i.view)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OTHER_APP: &str = r#"<?xml version="1.0"?>
<gpx version="1.1" creator="Another app" xmlns="http://www.topografix.com/GPX/1/1">
  <metadata><name>Weekend</name><time>2026-11-01T17:00:00Z</time></metadata>
  <wpt lat="47.70" lon="-122.40"><name>Good fishing</name><sym>Fishing Area</sym></wpt>
  <wpt lat="47.71" lon="-122.41"><name>WP 2</name></wpt>
  <wpt lat="999" lon="0"><name>Nonsense</name></wpt>
  <rte><name>To Kingston</name>
    <rtept lat="47.68" lon="-122.41"/><rtept lat="47.79" lon="-122.49"/>
  </rte>
  <rte><rtept lat="47.68" lon="-122.41"/></rte>
  <trk><trkseg>
    <trkpt lat="47.68" lon="-122.41"><time>2026-11-01T17:05:00Z</time></trkpt>
    <trkpt lat="47.69" lon="-122.42"><time>2026-11-01T17:15:00Z</time></trkpt>
  </trkseg><extensions><something/></extensions></trk>
</gpx>"#;

    #[test]
    fn a_file_from_another_app_is_imported_and_everything_exported() {
        let dir = std::env::temp_dir().join(format!("chartcore-transfer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shared = SharedState::default();
        crate::user_settings::open(&shared, &dir.join("settings.db"));
        saved::open(&shared);
        let file = dir.join("weekend.gpx");
        std::fs::write(&file, OTHER_APP).unwrap();

        read(&shared, &file);
        let v = view(&lock(&shared).saved).cloned().unwrap();
        assert_eq!(v.error, None);
        assert_eq!(v.file_name, "weekend.gpx");
        let names: Vec<&str> = v.routes.iter().map(|r| r.name.as_str()).collect();
        // The second route has no name of its own: the file's.
        assert_eq!(names, ["To Kingston", "Weekend"]);
        assert_eq!(v.tracks[0].name, "Weekend");
        assert_eq!(v.tracks[0].points, 2);
        assert_eq!(v.markers.len(), 2, "the one off the earth left out");
        assert!(v.markers.iter().all(|m| !m.here));

        // Both routes asked for: the one-point route isn't kept.
        add(&shared, &[0, 1, 7], &[0], &[0, 1, 5], 1_794_100_000.0, -480);
        {
            let s = lock(&shared);
            assert!(s.saved.import.is_none());
            assert_eq!(s.saved.routes.len(), 1);
            assert_eq!(s.saved.routes[0].name, "To Kingston");
            assert_eq!(s.saved.tracks.len(), 1);
            assert!(
                s.saved.tracks[0].id.starts_with("2026-11-01 0905 "),
                "named by when it was sailed: {}",
                s.saved.tracks[0].id
            );
            assert_eq!(s.saved.markers.len(), 2);
            assert_eq!(s.saved.markers[0].icon, "fish");
            assert_eq!(
                s.notice.as_ref().map(|n| n.text.as_str()),
                Some("Added 1 route, 1 track and 2 markers")
            );
        }

        // The same file again: the markers are there already; routes come as new copies.
        read(&shared, &file);
        assert!(
            view(&lock(&shared).saved)
                .unwrap()
                .markers
                .iter()
                .all(|m| m.here)
        );
        add(&shared, &[], &[], &[0, 1], 1_794_100_000.0, -480);
        assert_eq!(lock(&shared).saved.markers.len(), 2);
        assert_eq!(
            lock(&shared).notice.as_ref().map(|n| n.text.as_str()),
            Some("Nothing new to add")
        );

        // Not GPX, and not there: said, not a panic.
        std::fs::write(dir.join("notes.gpx"), "hello").unwrap();
        read(&shared, &dir.join("notes.gpx"));
        assert!(view(&lock(&shared).saved).unwrap().error.is_some());
        read(&shared, &dir.join("missing.gpx"));
        assert!(view(&lock(&shared).saved).unwrap().error.is_some());
        close(&shared);
        assert!(view(&lock(&shared).saved).is_none());

        // Export all of it into one file, which reads back the same.
        let (route_ids, track_ids): (Vec<String>, Vec<String>) = {
            let s = lock(&shared);
            (
                s.saved.routes.iter().map(|r| r.id.clone()).collect(),
                s.saved.tracks.iter().map(|t| t.id.clone()).collect(),
            )
        };
        let out = dir.join("OpenWater 2026-11-08");
        let mut ids = route_ids.clone();
        ids.push("../settings".into());
        export(
            &shared,
            &out,
            &ids,
            &track_ids,
            &[0, 1, 9],
            &[],
            1_794_100_000.0,
        );
        let back =
            gpx::read(&std::fs::read_to_string(dir.join("OpenWater 2026-11-08.gpx")).unwrap())
                .unwrap();
        assert_eq!(
            (back.routes.len(), back.tracks.len(), back.waypoints.len()),
            (1, 1, 2)
        );
        assert_eq!(
            lock(&shared).notice.as_ref().map(|n| n.text.as_str()),
            Some("Exported 1 route, 1 track and 2 markers to OpenWater 2026-11-08.gpx")
        );

        // Dashboards: into a file of their own, which reads back as them.
        let dash = serde_json::json!({ "id": "d1", "name": "Sailing", "layouts": [{ "cols": 30, "rows": 18,
            "tiles": [{ "id": "t1", "type": "number", "x": 0, "y": 0, "w": 3, "h": 2 }] }] });
        export(
            &shared,
            &dir.join("Boards"),
            &[],
            &[],
            &[],
            std::slice::from_ref(&dash),
            1_794_100_000.0,
        );
        assert_eq!(
            lock(&shared).notice.as_ref().map(|n| n.text.as_str()),
            Some("Exported 1 dashboard to Boards.owdash")
        );
        read(&shared, &dir.join("Boards.owdash"));
        {
            let s = lock(&shared);
            let v = view(&s.saved).unwrap();
            assert_eq!((v.dashboards.clone(), v.error.clone()), (vec![dash], None));
            assert!(v.routes.is_empty());
        }
        // A GPX file named as one: said, not a panic.
        std::fs::copy(
            dir.join("OpenWater 2026-11-08.gpx"),
            dir.join("wrong.owdash"),
        )
        .unwrap();
        read(&shared, &dir.join("wrong.owdash"));
        assert_eq!(
            view(&lock(&shared).saved).unwrap().error.as_deref(),
            Some("Couldn't read this file: it isn't a dashboards file")
        );
        drop(shared);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
