//! The saved things (ADR-0009): markers, routes and tracks, kept as GPX files in a `saved`
//! folder beside the settings file, the same format they're exported in, so a backup is just
//! those files (ADR-0006): `markers.gpx`, and one file per route in `routes/` and per track in
//! `tracks/` (FR-NAV-005; tracks.rs).
//!
//! Each file is written whole to a temporary file beside it and then renamed over it, so a power
//! cut mid-write leaves the old file, not half a new one.
//!
//! Routes (FR-NAV-013): the route on the chart is the one being edited and followed (kept in
//! the settings, "nav.route"); saving writes it to a file, opening a saved one replaces it.
//! "nav.route_saved" names the file it came from or was saved to, so saving again updates that
//! file.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::markers::{self, Marker};
use crate::{SharedState, lock, route, tide, user_settings};
use settings::keys;

#[derive(Debug, Default)]
pub struct SavedState {
    /// The `saved` folder, once the settings are open; none: nothing is kept (tests, or the
    /// folder couldn't be made).
    pub dir: Option<PathBuf>,
    pub markers: Vec<Marker>,
    /// The saved routes, newest first.
    pub routes: Vec<SavedRoute>,
    /// Why the last read or write failed, in plain words.
    pub last_error: Option<String>,
    /// Exports finished, written or not: a shell waits for it to change, then reads
    /// `last_error`, which can be the same words as last time.
    pub exports_done: u64,
    /// A name for the route on the chart, asked for before saving it under a name of the
    /// user's choice (`suggest_route_name`).
    pub suggested_name: Option<String>,
    /// The saved tracks, newest first (FR-NAV-005).
    pub tracks: Vec<crate::tracks::SavedTrack>,
    /// The track being recorded, if one is.
    pub recording: Option<crate::tracks::Recording>,
    /// Bumped when the tracks drawn on the chart change (one shown or hidden, a point recorded).
    pub tracks_version: u64,
    /// What became of the last recording stopped, once one has been.
    pub track_stopped: Option<crate::tracks::Stopped>,
    /// A GPX file read for importing, until its things are added or it's put away (FR-NAV-007).
    pub import: Option<crate::transfer::Import>,
}

/// A saved route, as the shells list it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SavedRoute {
    /// Its file's name without ".gpx": what commands name it by.
    pub id: String,
    pub name: String,
    pub points: usize,
    /// Along its legs, metres.
    pub length_m: f64,
    /// When it was saved, unix seconds.
    pub saved_unix: Option<f64>,
    /// [south, west, north, east], degrees: to show it whole when it's opened.
    pub bounds: [f64; 4],
    /// Its points, to tell whether the route on the chart has changed since it was saved.
    #[serde(skip)]
    pub wps: Vec<[f64; 2]>,
    /// How many hazards to verify it has (FR-NAV-015): one acknowledged is a change to save.
    #[serde(skip)]
    pub hazards: usize,
}

const MARKERS: &str = "markers.gpx";
pub(crate) const ROUTES: &str = "routes";

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The local date and time of `unix` with the device's offset from UTC: (year, month, day,
/// hour, minute), from GPX's own UTC formatting.
pub(crate) fn local_parts(unix: f64, utc_offset_min: i32) -> Option<(u32, usize, u32, u32, u32)> {
    let t = gpx::format_time(unix + f64::from(utc_offset_min) * 60.0)?;
    let n = |a: usize, b: usize| t.get(a..b).and_then(|s| s.parse::<u32>().ok());
    Some((
        n(0, 4)?,
        n(5, 7)? as usize,
        n(8, 10)?,
        n(11, 13)?,
        n(14, 16)?,
    ))
}

/// "Nov 7, 2026" (always with the year).
fn date_text(y: u32, m: usize, d: u32) -> String {
    let month = MONTHS.get(m.wrapping_sub(1)).copied().unwrap_or("");
    format!("{month} {d}, {y}")
}

/// A name from the places near the start and the end, and the date: "Shilshole Bay to Port
/// Madison, Nov 7, 2026"; one place (or the same at both ends): "Shilshole Bay, Nov 7, 2026";
/// none: "`what` Nov 7, 2026, 10:25" (ADR-0009 §3).
pub fn auto_name(
    what: &str,
    start: Option<String>,
    end: Option<String>,
    unix: f64,
    utc_offset_min: i32,
) -> String {
    let Some((y, m, d, hh, mm)) = local_parts(unix, utc_offset_min) else {
        return what.to_string();
    };
    let date = date_text(y, m, d);
    match (start, end) {
        (Some(a), Some(b)) if a != b => format!("{a} to {b}, {date}"),
        (Some(a), _) | (None, Some(a)) => format!("{a}, {date}"),
        (None, None) => format!("{what} {date}, {hh:02}:{mm:02}"),
    }
}

/// A file name for a thing named `name`, made at `unix`: "2026-11-07 1025 Shilshole Bay to Port
/// Madison", sorting by date. The date the stamp already gives is left out of the name part
/// (an automatic name's ", Nov 7, 2026" or " Nov 7, 2026, 10:25"), and so are characters file
/// systems refuse.
pub(crate) fn file_stem(name: &str, unix: f64, utc_offset_min: i32) -> String {
    let Some((y, m, d, hh, mm)) = local_parts(unix, utc_offset_min) else {
        return clean_for_file(name);
    };
    let date = date_text(y, m, d);
    let base = name
        .strip_suffix(&format!(", {date}"))
        .or_else(|| name.strip_suffix(&format!(" {date}, {hh:02}:{mm:02}")))
        .unwrap_or(name);
    format!(
        "{y:04}-{m:02}-{d:02} {hh:02}{mm:02} {}",
        clean_for_file(base)
    )
    .trim()
    .to_string()
}

/// A name that's safe as a file name on every system: no path or reserved characters, no
/// control characters, at most 80 characters (places and saved routes alike).
pub(crate) fn clean_for_file(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .take(80)
        .collect();
    // Windows refuses a name ending in a dot or a space.
    kept.trim().trim_end_matches('.').to_string()
}

/// A stem nobody has yet in `dir`: `stem`, else "`stem` (2)", "(3)"...
pub(crate) fn unique_stem(dir: &Path, stem: &str) -> String {
    if !dir.join(format!("{stem}.gpx")).exists() {
        return stem.to_string();
    }
    (2..1000)
        .map(|n| format!("{stem} ({n})"))
        .find(|s| !dir.join(format!("{s}.gpx")).exists())
        .unwrap_or_else(|| stem.to_string())
}

/// An id from a command names a file in `dir` only if it's a plain name (no folders, no "..").
pub(crate) fn is_plain(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\', ':']) && id != "." && id != ".."
}

/// Open the `saved` folder beside the settings file and read what's in it. Markers kept in the
/// settings before (`nav.markers`) move into `markers.gpx` the first time.
pub fn open(shared: &SharedState) {
    let (dir, old_markers) = {
        let s = lock(shared);
        let Some(settings_path) = s.settings.path.clone() else {
            return;
        };
        let dir = settings_path
            .parent()
            .map_or_else(|| PathBuf::from("saved"), |p| p.join("saved"));
        (dir, markers::from_setting(&s.settings.view.values))
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        lock(shared).saved.last_error = Some(format!("Couldn't make the saved folder: {e}"));
        return;
    }
    let path = dir.join(MARKERS);
    let (mut list, error) = if path.exists() {
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| gpx::read(&t).map_err(|e| e.to_string()))
        {
            Ok(g) => (markers::from_gpx(&g), None),
            Err(e) => (Vec::new(), Some(format!("Couldn't read the markers: {e}"))),
        }
    } else {
        (old_markers, None)
    };
    if let Ok(text) = std::fs::read_to_string(dir.join(markers::CLEARED)) {
        markers::read_cleared(&text, &mut list);
    }
    if let Err(e) = std::fs::create_dir_all(dir.join(ROUTES)) {
        log::warn!("couldn't make the routes folder: {e}");
    }
    let routes = list_routes(&dir.join(ROUTES));
    let (tracks, recording) = crate::tracks::open(&dir);
    {
        let mut s = lock(shared);
        s.saved.tracks = tracks;
        s.saved.recording = recording;
        s.saved.tracks_version += 1;
        s.saved.dir = Some(dir);
        s.saved.markers = list;
        s.saved.routes = routes;
        s.saved.last_error = error;
    }
    // Moved out of the settings: write them here, then forget the setting.
    if !path.exists() && !lock(shared).saved.markers.is_empty() {
        save_markers(shared);
        if path.exists() {
            user_settings::set(
                shared,
                keys::NAV_MARKERS,
                serde_json::Value::String(String::new()),
            );
        }
    }
}

/// Write the markers to `markers.gpx`, and those cleared from the chart beside it.
pub fn save_markers(shared: &SharedState) {
    let (dir, text, cleared) = {
        let s = lock(shared);
        let Some(dir) = s.saved.dir.clone() else {
            return;
        };
        (
            dir,
            gpx::write(&markers::to_gpx(&s.saved.markers)),
            markers::cleared_text(&s.saved.markers),
        )
    };
    let result = write_whole(&dir.join(MARKERS), &text)
        .and_then(|()| write_whole(&dir.join(markers::CLEARED), &cleared));
    lock(shared).saved.last_error = result
        .err()
        .map(|e| format!("Couldn't save the markers: {e}"));
}

/// The routes in `dir`, newest first (the file names start with the date). A file that can't
/// be read, or has no route in it, isn't listed.
fn list_routes(dir: &Path) -> Vec<SavedRoute> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut routes: Vec<SavedRoute> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("gpx") {
                return None;
            }
            let id = path.file_stem()?.to_str()?.to_string();
            let g = gpx::read(&std::fs::read_to_string(&path).ok()?).ok()?;
            let r = g.routes.first()?;
            let wps: Vec<[f64; 2]> = r.points.iter().map(|p| [p.lat, p.lon]).collect();
            let hazards = crate::hazards::from_gpx(&g.waypoints, &wps).len();
            Some(SavedRoute {
                hazards,
                name: r.name.clone().unwrap_or_else(|| id.clone()),
                id,
                points: wps.len(),
                length_m: wps
                    .iter()
                    .zip(wps.iter().skip(1))
                    .map(|(&a, &b)| route::leg(a, b).distance_m)
                    .sum(),
                saved_unix: g.time,
                bounds: wps.iter().fold(
                    [90.0, 180.0, -90.0, -180.0],
                    |[s, w, n, e]: [f64; 4], &[lat, lon]| {
                        [s.min(lat), w.min(lon), n.max(lat), e.max(lon)]
                    },
                ),
                wps,
            })
        })
        .collect();
    routes.sort_by(|a, b| b.id.cmp(&a.id));
    routes
}

fn route_gpx(
    name: &str,
    wps: &[[f64; 2]],
    hazards: &[crate::hazards::Hazard],
    saved_unix: f64,
) -> gpx::Gpx {
    gpx::Gpx {
        name: Some(name.to_string()),
        time: Some(saved_unix.round()),
        // The hazards to verify are part of the route (FR-NAV-015): waypoints beside it.
        waypoints: crate::hazards::to_gpx(hazards),
        routes: vec![gpx::Route {
            name: Some(name.to_string()),
            desc: None,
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
    }
}

/// The routes folder, and the route on the chart: its points, the file it's linked to, and
/// whether it's being followed.
fn route_now(shared: &SharedState) -> Option<(PathBuf, Vec<[f64; 2]>, String, bool)> {
    let s = lock(shared);
    let dir = s.saved.dir.as_ref()?.join(ROUTES);
    let v = &s.settings.view.values;
    let linked = keys::text(v, keys::NAV_ROUTE_SAVED).to_string();
    let following = keys::yes(v, keys::NAV_ROUTE_FOLLOWING);
    Some((dir, s.settings.nav.route.clone(), linked, following))
}

pub(crate) fn refresh_routes(shared: &SharedState, dir: &Path, error: Option<String>) {
    let routes = list_routes(dir);
    let mut s = lock(shared);
    s.saved.routes = routes;
    s.saved.last_error = error;
}

fn link(shared: &SharedState, id: &str) {
    user_settings::set(
        shared,
        keys::NAV_ROUTE_SAVED,
        serde_json::Value::String(id.to_string()),
    );
}

/// The automatic name for the route on the chart, from its ends and the date
/// (`utc_offset_min`: the device's offset from UTC, for the local date).
fn route_auto_name(wps: &[[f64; 2]], now_unix: f64, utc_offset_min: i32) -> Option<String> {
    let (first, last) = (wps.first()?, wps.last()?);
    Some(auto_name(
        "Route",
        tide::place_near(first[0], first[1]),
        tide::place_near(last[0], last[1]),
        now_unix,
        utc_offset_min,
    ))
}

/// Put a name for the route on the chart in `suggested_name`, for the user to keep or change
/// before saving it (the first Save, and Save as, ask for a name).
pub fn suggest_route_name(shared: &SharedState, now_unix: f64, utc_offset_min: i32) {
    let Some((_, wps, _, _)) = route_now(shared) else {
        return;
    };
    lock(shared).saved.suggested_name = route_auto_name(&wps, now_unix, utc_offset_min);
}

/// Save the route on the chart. With a `name` (Save as, or the first Save): as a new file
/// with that name. Without: over the file it's linked to, keeping its name, else as a new one
/// with the automatic name.
pub fn save_route(shared: &SharedState, now_unix: f64, utc_offset_min: i32, name: Option<&str>) {
    let Some((dir, wps, linked, _)) = route_now(shared) else {
        return;
    };
    let Some(auto) = route_auto_name(&wps, now_unix, utc_offset_min) else {
        return;
    };
    let chosen: Option<String> = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| n.chars().take(200).collect());
    let existing = lock(shared)
        .saved
        .routes
        .iter()
        .find(|r| r.id == linked)
        .cloned();
    let (id, name) = match (chosen, existing) {
        (None, Some(r)) if is_plain(&r.id) => (r.id, r.name),
        (chosen, _) => {
            let name = chosen.unwrap_or(auto);
            (
                unique_stem(&dir, &file_stem(&name, now_unix, utc_offset_min)),
                name,
            )
        }
    };
    let hazards = crate::lock(shared).settings.nav.hazards.clone();
    let text = gpx::write(&route_gpx(&name, &wps, &hazards, now_unix));
    let error = write_whole(&dir.join(format!("{id}.gpx")), &text)
        .err()
        .map(|e| format!("Couldn't save the route: {e}"));
    if error.is_none() {
        link(shared, &id);
    }
    refresh_routes(shared, &dir, error);
}

/// Whether the route on the chart (`wps`) has changes not in a saved file: never saved, or
/// different from the file it's linked to (`linked`). GPX keeps 7 decimals, so points within
/// a hair of each other are the same.
pub fn route_unsaved(saved: &SavedState, linked: &str, wps: &[[f64; 2]], hazards: usize) -> bool {
    if wps.is_empty() || saved.dir.is_none() {
        return false;
    }
    let Some(r) = saved.routes.iter().find(|r| r.id == linked) else {
        return true;
    };
    r.wps.len() != wps.len()
        || r.hazards != hazards
        || r.wps
            .iter()
            .zip(wps)
            .any(|(a, b)| (a[0] - b[0]).abs() > 1e-6 || (a[1] - b[1]).abs() > 1e-6)
}

/// Open a saved route: it replaces the route on the chart. Not while following one.
pub fn open_route(shared: &SharedState, id: &str) {
    let Some((dir, _, _, following)) = route_now(shared) else {
        return;
    };
    if following || !is_plain(id) {
        return;
    }
    let read = std::fs::read_to_string(dir.join(format!("{id}.gpx")))
        .map_err(|e| e.to_string())
        .and_then(|t| gpx::read(&t).map_err(|e| e.to_string()));
    let wps: Option<(Vec<[f64; 2]>, &[gpx::Point])> = read.as_ref().ok().and_then(|g| {
        g.routes.first().map(|r| {
            (
                r.points.iter().map(|p| [p.lat, p.lon]).collect(),
                g.waypoints.as_slice(),
            )
        })
    });
    match wps {
        Some((wps, points)) if !wps.is_empty() => {
            let mut s = lock(shared);
            route::replace(&mut s, &wps);
            crate::hazards::set(&mut s, &crate::hazards::from_gpx(points, &wps));
            user_settings::set_in(
                &mut s,
                keys::NAV_ROUTE_SAVED,
                serde_json::Value::String(id.to_string()),
            );
            s.saved.last_error = None;
        }
        _ => {
            let why = read
                .err()
                .unwrap_or_else(|| "it has no route points".into());
            lock(shared).saved.last_error = Some(format!("Couldn't open the route: {why}"));
        }
    }
}

/// Give the GPX file `id` in `dir` a new name: inside it (`set_name`) and in its file name,
/// keeping the date the file name starts with. The new id, or why it couldn't.
pub(crate) fn rename_file(
    dir: &Path,
    id: &str,
    name: &str,
    set_name: fn(&mut gpx::Gpx, &str),
) -> Result<String, String> {
    let name = name.trim();
    if !is_plain(id) || name.is_empty() {
        return Err("no such name".into());
    }
    let old = dir.join(format!("{id}.gpx"));
    let mut g = std::fs::read_to_string(&old)
        .map_err(|e| e.to_string())
        .and_then(|t| gpx::read(&t).map_err(|e| e.to_string()))?;
    let name: String = name.chars().take(200).collect();
    g.name = Some(name.clone());
    set_name(&mut g, &name);
    // The date part of the old file name stays ("2026-11-07 1025 ").
    let stamp: String = id.chars().take(16).collect();
    let stamp = if stamp.len() == 16 && stamp.as_bytes().get(4) == Some(&b'-') {
        stamp
    } else {
        String::new()
    };
    let wanted = format!("{stamp}{}", clean_for_file(&name))
        .trim()
        .to_string();
    let new_id = if wanted == id {
        wanted
    } else {
        unique_stem(dir, &wanted)
    };
    write_whole(&dir.join(format!("{new_id}.gpx")), &gpx::write(&g)).map_err(|e| e.to_string())?;
    if new_id != id {
        std::fs::remove_file(&old).map_err(|e| e.to_string())?;
    }
    Ok(new_id)
}

/// Give a saved route a new name: inside the file and in its file name (keeping the date).
pub fn rename_route(shared: &SharedState, id: &str, name: &str) {
    let Some((dir, _, linked, _)) = route_now(shared) else {
        return;
    };
    if !is_plain(id) || name.trim().is_empty() {
        return;
    }
    let result = rename_file(&dir, id, name, |g, name| {
        if let Some(r) = g.routes.first_mut() {
            r.name = Some(name.to_string());
        }
    });
    if let Ok(new_id) = &result
        && linked == id
    {
        link(shared, new_id);
    }
    refresh_routes(
        shared,
        &dir,
        result
            .err()
            .map(|e| format!("Couldn't rename the route: {e}")),
    );
}

/// Delete a saved route's file. The route on the chart, if it came from it, stays.
pub fn delete_route(shared: &SharedState, id: &str) {
    let Some((dir, _, linked, _)) = route_now(shared) else {
        return;
    };
    if !is_plain(id) {
        return;
    }
    let error = std::fs::remove_file(dir.join(format!("{id}.gpx")))
        .err()
        .map(|e| format!("Couldn't delete the route: {e}"));
    if linked == id {
        link(shared, "");
    }
    refresh_routes(shared, &dir, error);
}

/// Write `text` to a temporary file beside `path`, then rename it over `path`.
pub(crate) fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    let temp = path.with_extension("gpx.part");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_file_replaces_the_old_one() {
        let dir = std::env::temp_dir().join(format!("chartcore-saved-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.gpx");
        write_whole(&path, "one").unwrap();
        write_whole(&path, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert!(!path.with_extension("gpx.part").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_place_of_a_canceled_crew_overboard_is_there_after_a_restart_with_the_markers_full() {
        let dir = std::env::temp_dir().join(format!("chartcore-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let start = || {
            let shared = SharedState::default();
            user_settings::open(&shared, &dir.join("settings.db"));
            open(&shared);
            shared
        };
        let shared = start();
        lock(&shared).saved.markers = (0..markers::MOST)
            .map(|i| Marker {
                lat: 47.0,
                lon: -122.0,
                at_unix: 1.0 + i as f64,
                icon: "marker".into(),
                name: "Marker".into(),
                shown: true,
            })
            .collect();
        markers::keep_off_chart(&shared, [47.7, -122.4], "Crew overboard", 1_794_075_900.0);
        let again = start();
        let list = lock(&again).saved.markers.clone();
        assert_eq!(list.len(), markers::MOST + 1);
        let kept = list.last().unwrap();
        assert_eq!((kept.name.as_str(), kept.shown), ("Crew overboard", false));
        drop((shared, again));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_route_is_saved_renamed_reopened_and_deleted() {
        let dir = std::env::temp_dir().join(format!("chartcore-routes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shared = SharedState::default();
        user_settings::open(&shared, &dir.join("settings.db"));
        open(&shared);
        let linked = || {
            lock(&shared).settings.view.values["nav.route_saved"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let wps = vec![[47.68, -122.41], [47.70, -122.50]];
        route::replace(&mut lock(&shared), &wps);
        // 10:25 in Seattle.
        save_route(&shared, 1_794_075_900.0, -480, None);
        let first = lock(&shared).saved.routes.clone();
        assert_eq!(first.len(), 1, "{:?}", lock(&shared).saved.last_error);
        assert!(
            first[0].id.starts_with("2026-11-07 1025 "),
            "{}",
            first[0].id
        );
        assert!(first[0].name.ends_with("Nov 7, 2026"), "{}", first[0].name);
        assert_eq!((first[0].points, linked()), (2, first[0].id.clone()));
        assert_eq!(first[0].bounds, [47.68, -122.50, 47.70, -122.41]);
        let unsaved = || {
            let s = lock(&shared);
            saved_unsaved(&s.saved, &s.settings)
        };
        assert!(!unsaved(), "just saved");
        route::edit(&shared, route::Edit::Delete(1));
        assert!(unsaved(), "a point deleted since");
        route::replace(&mut lock(&shared), &wps);
        assert!(!unsaved(), "the same points again");

        // Save as: a new file with the name given, linked in its place; the first one stays.
        save_route(&shared, 1_794_076_500.0, -480, Some("  Copy  "));
        let both = lock(&shared).saved.routes.clone();
        assert_eq!(both.len(), 2);
        assert_eq!(
            (both[0].id.as_str(), both[0].name.as_str()),
            ("2026-11-07 1035 Copy", "Copy")
        );
        assert_eq!(linked(), both[0].id);
        delete_route(&shared, "2026-11-07 1035 Copy");
        assert!(unsaved(), "its file is gone");
        link(&shared, &first[0].id);

        rename_route(&shared, &first[0].id, "Friday sail");
        let renamed = lock(&shared).saved.routes.clone();
        assert_eq!(renamed.len(), 1);
        assert_eq!(renamed[0].id, "2026-11-07 1025 Friday sail");
        assert_eq!(renamed[0].name, "Friday sail");
        assert_eq!(linked(), renamed[0].id, "the link follows the rename");

        // Deleted from the chart, opened again from its file.
        route::edit(&shared, route::Edit::Clear);
        assert_eq!(linked(), "");
        open_route(&shared, "2026-11-07 1025 Friday sail");
        assert_eq!(lock(&shared).settings.nav.route, wps);
        assert_eq!(linked(), "2026-11-07 1025 Friday sail");

        // A name that tries to leave the folder does nothing.
        open_route(&shared, "../settings");
        delete_route(&shared, "../settings");
        assert!(dir.join("settings.db").exists());

        delete_route(&shared, "2026-11-07 1025 Friday sail");
        assert!(lock(&shared).saved.routes.is_empty());
        assert_eq!(linked(), "");
        assert_eq!(
            lock(&shared).settings.nav.route.clone(),
            wps,
            "the chart's route stays"
        );
        drop(shared);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn saved_unsaved(saved: &SavedState, settings: &crate::user_settings::SettingsState) -> bool {
        let linked = settings
            .view
            .values
            .get("nav.route_saved")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        route_unsaved(
            saved,
            linked,
            &settings.nav.route,
            settings.nav.hazards.len(),
        )
    }

    #[test]
    fn names_have_the_places_and_the_date_with_the_year() {
        // 2026-11-07 18:25 UTC is 10:25 in Seattle (UTC-8).
        let t = 1_794_075_900.0;
        let p = |s: &str| Some(s.to_string());
        assert_eq!(
            auto_name("Route", p("Shilshole Bay"), p("Port Madison"), t, -480),
            "Shilshole Bay to Port Madison, Nov 7, 2026"
        );
        assert_eq!(
            auto_name("Route", p("Port Madison"), p("Port Madison"), t, -480),
            "Port Madison, Nov 7, 2026"
        );
        assert_eq!(
            auto_name("Route", None, p("Port Madison"), t, -480),
            "Port Madison, Nov 7, 2026"
        );
        assert_eq!(
            auto_name("Track", None, None, t, -480),
            "Track Nov 7, 2026, 10:25"
        );
        // Late in the evening in Seattle is already tomorrow in UTC: the local date counts.
        assert_eq!(
            auto_name("Track", None, None, 1_794_119_400.0, -480),
            "Track Nov 7, 2026, 22:30"
        );
    }

    #[test]
    fn file_names_sort_by_date_and_hold_no_refused_characters() {
        let t = 1_794_075_900.0;
        assert_eq!(
            file_stem("Shilshole Bay to Port Madison, Nov 7, 2026", t, -480),
            "2026-11-07 1025 Shilshole Bay to Port Madison"
        );
        assert_eq!(
            file_stem("Route Nov 7, 2026, 10:25", t, -480),
            "2026-11-07 1025 Route"
        );
        // A name the sailor chose stays whole.
        assert_eq!(
            file_stem("Friday sail", t, -480),
            "2026-11-07 1025 Friday sail"
        );
        assert_eq!(file_stem("a/b:c?*. ", t, 0), "2026-11-07 1825 abc");
        assert!(is_plain("2026-11-07 1025 Route"));
        assert!(!is_plain("../settings"));
        assert!(!is_plain("C:\\x"));
    }
}
