//! Markers (FR-NAV-014, the first part): a point dropped on the chart, at the boat's position
//! (the boat's card, "Drop marker") or at a spot tapped (the tap card's "Drop marker", with an
//! icon picked from [`ICONS`]), and deleted from its own card. Kept in `saved/markers.gpx`
//! (ADR-0009, saved.rs): each marker a GPX waypoint, its icon in `type` (ours, exactly) and
//! `sym` (a common symbol name, for other apps), its name in `name`. The app offers what it
//! marks ("Fish") as the name, to change before it's dropped.
//!
//! A marker can be cleared from the chart and shown again, as a track can. Those cleared are
//! listed in [`CLEARED`] beside the file, by where and when they were dropped, so
//! `markers.gpx` stays a plain GPX file other apps read as it is.

use serde::{Deserialize, Serialize};

use crate::{SharedState, lock, saved};
use settings::keys;

/// At most this many.
pub(crate) const MOST: usize = 5000;

/// The markers cleared from the chart, one line each (see [`key`]), in the saved folder.
pub(crate) const CLEARED: &str = "markers-cleared.txt";

/// The icons a marker can have (the shells draw each), with the words for one (its name in a
/// GPX file) and the common GPX symbol other apps know it by (Garmin's names). Anything else is
/// a plain marker.
pub const ICONS: [(&str, &str, &str); 8] = [
    ("marker", "Marker", "Waypoint"),
    ("fish", "Fish", "Fishing Area"),
    ("crab_pot", "Crab pots", "Fishing Area"),
    ("rock", "Rock", "Danger Area"),
    ("obstruction", "Obstruction", "Danger Area"),
    ("anchorage", "Anchorage", "Anchor"),
    ("favorite", "Favorite", "Flag, Blue"),
    ("dive", "Dive site", "Diver Down Flag 1"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub lat: f64,
    pub lon: f64,
    /// When it was dropped, unix seconds.
    pub at_unix: f64,
    /// One of [`ICONS`]; markers saved before icons are plain ones.
    #[serde(default = "plain")]
    pub icon: String,
    /// Its name; empty only for markers kept before they had names, which go by their icon's
    /// words (see [`name_or_label`]).
    #[serde(default)]
    pub name: String,
    /// Drawn on the chart; cleared from it, it's still kept (and listed in Storage).
    #[serde(default = "yes")]
    pub shown: bool,
}

fn yes() -> bool {
    true
}

/// A marker's line in [`CLEARED`]: where and when it was dropped, which no two share.
fn key(m: &Marker) -> String {
    format!("{:.7} {:.7} {}", m.lat, m.lon, m.at_unix.round())
}

/// Mark the markers listed in `text` (a [`CLEARED`] file) as not shown.
pub(crate) fn read_cleared(text: &str, markers: &mut [Marker]) {
    let cleared: std::collections::HashSet<&str> = text.lines().map(str::trim).collect();
    for m in markers.iter_mut() {
        m.shown = !cleared.contains(key(m).as_str());
    }
}

/// The [`CLEARED`] file for `markers`.
pub(crate) fn cleared_text(markers: &[Marker]) -> String {
    markers
        .iter()
        .filter(|m| !m.shown)
        .map(|m| key(m) + "\n")
        .collect()
}

/// The longest name kept, in characters.
const NAME_MOST: usize = 200;

/// The words for `icon` ("Fish"), a marker's name until it's given another.
pub fn label(icon: &str) -> &'static str {
    ICONS.iter().find(|i| i.0 == icon).unwrap_or(&ICONS[0]).1
}

/// `name`, trimmed and cut to [`NAME_MOST`]; the icon's words if that leaves nothing.
fn name_or_label(name: &str, icon: &str) -> String {
    let n: String = name.trim().chars().take(NAME_MOST).collect();
    if n.is_empty() {
        label(icon).to_string()
    } else {
        n
    }
}

fn plain() -> String {
    ICONS[0].0.to_string()
}

/// `icon` if it's one of [`ICONS`], else a plain marker.
fn known(icon: &str) -> String {
    if ICONS.iter().any(|i| i.0 == icon) {
        icon.to_string()
    } else {
        plain()
    }
}

/// Markers kept in the settings before they had a file ("nav.markers", a JSON list), to move
/// them there (saved.rs); nothing if unset or unreadable.
pub fn from_setting(
    values: &std::collections::BTreeMap<&'static str, serde_json::Value>,
) -> Vec<Marker> {
    values
        .get(keys::NAV_MARKERS)
        .and_then(serde_json::Value::as_str)
        .and_then(|s| serde_json::from_str::<Vec<Marker>>(s).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|m| vessel::on_earth(m.lat, m.lon))
        .map(|m| {
            let icon = known(&m.icon);
            Marker {
                name: name_or_label(&m.name, &icon),
                icon,
                ..m
            }
        })
        .collect()
}

/// A GPX file's waypoints as markers: the icon from our `type`, else from a symbol other apps
/// write that we know, else plain. All of them, past [`MOST`] too: any left out as our own file is
/// read would be gone from it at the next save ([`keep_off_chart`] can go past it).
pub fn from_gpx(g: &gpx::Gpx) -> Vec<Marker> {
    g.waypoints
        .iter()
        .map(|w| {
            let icon = icon_of(w);
            Marker {
                lat: w.lat,
                lon: w.lon,
                at_unix: w.time.unwrap_or(0.0),
                name: name_or_label(w.name.as_deref().unwrap_or_default(), &icon),
                icon,
                shown: true,
            }
        })
        .collect()
}

/// The same for a file to import: its first [`MOST`].
pub(crate) fn from_import(g: &gpx::Gpx) -> Vec<Marker> {
    let mut list = from_gpx(g);
    list.truncate(MOST);
    list
}

fn icon_of(w: &gpx::Point) -> String {
    if let Some(k) = w.kind.as_deref()
        && ICONS.iter().any(|i| i.0 == k)
    {
        return k.to_string();
    }
    let sym = w.sym.as_deref().unwrap_or_default().to_ascii_lowercase();
    let by_sym = if sym.contains("fish") {
        "fish"
    } else if sym.contains("anchor") {
        "anchorage"
    } else if sym.contains("diver") || sym.contains("dive") {
        "dive"
    } else if sym.contains("danger") || sym.contains("hazard") || sym.contains("obstruction") {
        "obstruction"
    } else if sym.contains("rock") {
        "rock"
    } else {
        "marker"
    };
    by_sym.to_string()
}

/// The markers as a GPX file's waypoints.
pub fn to_gpx(markers: &[Marker]) -> gpx::Gpx {
    gpx::Gpx {
        name: Some("Markers".into()),
        waypoints: markers
            .iter()
            .map(|m| {
                let (id, _, sym) = ICONS
                    .iter()
                    .copied()
                    .find(|i| i.0 == m.icon)
                    .unwrap_or(ICONS[0]);
                gpx::Point {
                    lat: m.lat,
                    lon: m.lon,
                    time: (m.at_unix > 0.0).then_some(m.at_unix),
                    name: Some(name_or_label(&m.name, id)),
                    sym: Some(sym.into()),
                    kind: Some(id.into()),
                    desc: None,
                }
            })
            .collect(),
        ..gpx::Gpx::default()
    }
}

/// Drop one at the boat's position (from its GPS, never a tap); nothing without a fresh one.
pub fn add_at_boat(shared: &SharedState, now_unix: f64) {
    let at = {
        let s = lock(shared);
        s.vessel
            .snapshot(std::time::Instant::now())
            .fresh_position()
    };
    if let Some([lat, lon]) = at {
        add(shared, lat, lon, ICONS[0].0, "", now_unix);
    }
}

/// Drop one with `icon` and `name` (empty: what it marks) at `lat`, `lon`.
pub fn add(shared: &SharedState, lat: f64, lon: f64, icon: &str, name: &str, now_unix: f64) {
    if !vessel::on_earth(lat, lon) {
        return;
    }
    {
        let mut s = lock(shared);
        if s.saved.markers.len() >= MOST {
            return;
        }
        let icon = known(icon);
        s.saved.markers.push(Marker {
            lat,
            lon,
            at_unix: now_unix.round(),
            name: name_or_label(name, &icon),
            icon,
            shown: true,
        });
    }
    saved::save_markers(shared);
}

/// Keep `at` as a marker called `name` that isn't on the chart: a canceled crew overboard's place
/// (mob.rs), in Storage in case it was real. Kept past [`MOST`]: it's never one too many.
pub fn keep_off_chart(shared: &SharedState, at: [f64; 2], name: &str, at_unix: f64) {
    lock(shared).saved.markers.push(Marker {
        lat: at[0],
        lon: at[1],
        at_unix: at_unix.round(),
        name: name.to_string(),
        icon: plain(),
        shown: false,
    });
    saved::save_markers(shared);
}

/// Delete the one [`keep_off_chart`] kept.
pub fn delete_kept(shared: &SharedState, name: &str, at_unix: f64) {
    {
        let mut s = lock(shared);
        let at = at_unix.round();
        s.saved
            .markers
            .retain(|m| m.at_unix != at || m.name != name);
    }
    saved::save_markers(shared);
}

/// Which marker a command means: the one at `index` in the list the app last saw, checked
/// against when it was dropped (`at`, its `at_unix`). The list may have changed since (another
/// screen deleted one, a file was imported), so a marker that no longer matches is looked for
/// by `at`; if none or several share it, nothing is changed. Without `at`, `index` alone.
fn find(markers: &[Marker], index: usize, at: Option<f64>) -> Option<usize> {
    let Some(at) = at else {
        return (index < markers.len()).then_some(index);
    };
    if markers.get(index).is_some_and(|m| m.at_unix == at) {
        return Some(index);
    }
    let mut same = markers.iter().enumerate().filter(|(_, m)| m.at_unix == at);
    match (same.next(), same.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

/// Give the one at `index` (see [`find`]) a new name (nothing typed: its icon's words again).
pub fn rename(shared: &SharedState, index: usize, at: Option<f64>, name: &str) {
    {
        let mut s = lock(shared);
        let Some(i) = find(&s.saved.markers, index, at) else {
            return;
        };
        let Some(m) = s.saved.markers.get_mut(i) else {
            return;
        };
        let name = name_or_label(name, &m.icon);
        if m.name == name {
            return;
        }
        m.name = name;
    }
    saved::save_markers(shared);
}

/// Show the one at `index` (see [`find`]) on the chart, or clear it from the chart (it's kept).
pub fn show(shared: &SharedState, index: usize, at: Option<f64>, shown: bool) {
    {
        let mut s = lock(shared);
        let Some(i) = find(&s.saved.markers, index, at) else {
            return;
        };
        let Some(m) = s.saved.markers.get_mut(i) else {
            return;
        };
        if m.shown == shown {
            return;
        }
        m.shown = shown;
    }
    saved::save_markers(shared);
}

/// Delete the one at `index` (see [`find`]); nothing for one that isn't there.
pub fn delete(shared: &SharedState, index: usize, at: Option<f64>) {
    {
        let mut s = lock(shared);
        let Some(i) = find(&s.saved.markers, index, at) else {
            return;
        };
        s.saved.markers.remove(i);
    }
    saved::save_markers(shared);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn markers_move_from_the_old_setting_and_bad_ones_are_left_out() {
        let mut v = BTreeMap::new();
        assert!(from_setting(&v).is_empty());
        // One from before icons (plain), one with an icon nobody draws (plain), one off the earth.
        v.insert(
            "nav.markers",
            serde_json::Value::String(
                r#"[{"lat":47.7,"lon":-122.4,"at_unix":1.0},
                    {"lat":47.8,"lon":-122.5,"at_unix":2.0,"icon":"fish"},
                    {"lat":47.9,"lon":-122.6,"at_unix":3.0,"icon":"unicorn"},
                    {"lat":95.0,"lon":0.0,"at_unix":4.0}]"#
                    .into(),
            ),
        );
        let moved = from_setting(&v);
        let icons: Vec<&str> = moved.iter().map(|m| m.icon.as_str()).collect();
        assert_eq!(icons, ["marker", "fish", "marker"]);
        // From before names: named for what they mark.
        let names: Vec<&str> = moved.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Marker", "Fish", "Marker"]);
        v.insert("nav.markers", serde_json::Value::String("not json".into()));
        assert!(from_setting(&v).is_empty());
    }

    #[test]
    fn markers_go_through_gpx_unchanged_and_other_apps_symbols_are_understood() {
        let ms = vec![
            Marker {
                lat: 47.7,
                lon: -122.4,
                at_unix: 1_794_075_900.0,
                icon: "crab_pot".into(),
                name: "Pots off the point".into(),
                shown: true,
            },
            Marker {
                lat: 47.8,
                lon: -122.5,
                at_unix: 1_794_075_960.0,
                icon: "dive".into(),
                name: "Dive site".into(),
                shown: true,
            },
        ];
        let back = from_gpx(&gpx::read(&gpx::write(&to_gpx(&ms))).unwrap());
        assert_eq!(back, ms);
        // From another app: no `type`, only a symbol.
        let w = |sym: &str| gpx::Point {
            sym: Some(sym.into()),
            ..gpx::Point::default()
        };
        let g = gpx::Gpx {
            waypoints: vec![w("Anchor"), w("Fishing Hot Spot Facility"), w("Flag, Red")],
            ..gpx::Gpx::default()
        };
        let icons: Vec<String> = from_gpx(&g).into_iter().map(|m| m.icon).collect();
        assert_eq!(icons, ["anchorage", "fish", "marker"]);
    }

    #[test]
    fn markers_cleared_from_the_chart_are_listed_beside_the_file_and_read_back() {
        let g = gpx::Gpx {
            waypoints: vec![
                gpx::Point {
                    lat: 47.7,
                    lon: -122.4,
                    time: Some(1_794_075_900.0),
                    ..gpx::Point::default()
                },
                gpx::Point {
                    lat: 47.8,
                    lon: -122.5,
                    time: Some(1_794_075_960.0),
                    ..gpx::Point::default()
                },
            ],
            ..gpx::Gpx::default()
        };
        let mut ms = from_gpx(&g);
        assert!(ms.iter().all(|m| m.shown), "shown until cleared");
        ms[1].shown = false;
        let text = cleared_text(&ms);
        assert_eq!(text.lines().count(), 1);
        // Read back from the files: the same one cleared.
        let mut back = from_gpx(&gpx::read(&gpx::write(&to_gpx(&ms))).unwrap());
        read_cleared(&text, &mut back);
        let shown: Vec<bool> = back.iter().map(|m| m.shown).collect();
        assert_eq!(shown, [true, false]);
    }

    #[test]
    fn a_name_left_empty_goes_back_to_what_the_marker_marks() {
        assert_eq!(name_or_label("  Shrimp hole ", "fish"), "Shrimp hole");
        assert_eq!(name_or_label("   ", "fish"), "Fish");
        assert_eq!(name_or_label("", "unicorn"), "Marker");
        assert_eq!(
            name_or_label(&"x".repeat(300), "fish").chars().count(),
            NAME_MOST
        );
    }

    #[test]
    fn a_command_reaches_the_marker_it_was_meant_for_after_the_list_changes() {
        let at = |t: f64| Marker {
            lat: 47.0,
            lon: -122.0,
            at_unix: t,
            icon: "marker".into(),
            name: String::new(),
            shown: true,
        };
        let list = [at(10.0), at(20.0), at(30.0), at(0.0), at(0.0)];
        assert_eq!(find(&list, 1, Some(20.0)), Some(1));
        // The one at 1 was deleted elsewhere: the one meant moved up.
        assert_eq!(find(&list, 2, Some(20.0)), Some(1));
        // Gone altogether: nothing, never the one now at that place.
        assert_eq!(find(&list, 1, Some(25.0)), None);
        // Two share the time (imported without one): only the place they were listed at.
        assert_eq!(find(&list, 4, Some(0.0)), Some(4));
        assert_eq!(find(&list, 1, Some(0.0)), None);
        assert_eq!(find(&list, 2, None), Some(2));
        assert_eq!(find(&list, 9, None), None);
    }
}
