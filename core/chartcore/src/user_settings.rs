//! Settings inside the running core (ADR-0006): the `settings` crate's store, plus a copy of
//! the current values that the state stream reads ten times a second without touching SQLite.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::anchor::Anchor;
use crate::hazards::Hazard;
use crate::mob::Mark;
use crate::{Shared, SharedState, lock};
use settings::keys;

#[derive(Default)]
pub struct SettingsState {
    store: Option<settings::Settings>,
    /// The settings file, once open (bug reports are saved beside it).
    pub path: Option<std::path::PathBuf>,
    pub view: SettingsView,
    /// The navigation kept in the settings, read when they change.
    pub nav: Nav,
}

/// The route, the anchor and the crew overboard mark, kept in the settings as JSON text ([`settings::CORE_ONLY`]) and
/// read from it once each time a setting changes, not each time the state is read.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Nav {
    /// The route's points, [lat, lon] ("nav.route"); empty: no route.
    pub route: Vec<[f64; 2]>,
    /// Its hazards to verify ("nav.route_hazards").
    pub hazards: Vec<Hazard>,
    /// When the trip leaves, unix seconds ("nav.route_leave"); `None`: now.
    pub leave: Option<f64>,
    /// Where the anchor is ("anchor.watch"); `None`: not anchored.
    pub anchor: Option<Anchor>,
    /// The crew overboard mark kept ("mob.mark"); the one in force is mob.rs's.
    pub mob: Option<Mark>,
}

impl Nav {
    fn read(values: &BTreeMap<&'static str, Value>) -> Nav {
        let text = |key| keys::text(values, key);
        Nav {
            route: parsed::<Vec<[f64; 2]>>(keys::NAV_ROUTE, text(keys::NAV_ROUTE))
                .into_iter()
                .filter(|p| vessel::on_earth(p[0], p[1]))
                .collect(),
            hazards: parsed(crate::hazards::KEY, text(crate::hazards::KEY)),
            leave: text(keys::NAV_ROUTE_LEAVE)
                .parse()
                .ok()
                .filter(|t: &f64| t.is_finite()),
            anchor: Anchor::from_setting(values.get(keys::ANCHOR_WATCH)),
            mob: Mark::from_setting(text(keys::MOB_MARK)),
        }
    }
}

/// A setting kept as JSON text: empty is none, and a damaged one is none too, logged, so a lost
/// route or anchor watch can be traced.
pub(crate) fn parsed<T: Default + serde::de::DeserializeOwned>(key: &str, text: &str) -> T {
    if text.is_empty() {
        return T::default();
    }
    serde_json::from_str(text).unwrap_or_else(|e| {
        log::warn!("the setting {key} couldn't be read, so it is left out: {e}");
        T::default()
    })
}

// Written by hand: `settings::Settings` holds a database connection, which has no `Debug`.
impl std::fmt::Debug for SettingsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsState")
            .field("view", &self.view)
            .finish()
    }
}

/// What the shells see.
#[derive(Debug, Serialize)]
pub struct SettingsView {
    /// False until a settings file is open: values are then the defaults.
    pub ready: bool,
    /// Every setting's current value, in canonical units ("boat.safety_depth": 5.0, ...).
    pub values: BTreeMap<&'static str, Value>,
    /// Bumped on every change.
    pub version: u64,
    /// The active boat profile's name.
    pub boat: String,
    /// Why the last change was refused, in plain words.
    pub last_error: Option<String>,
}

impl Default for SettingsView {
    fn default() -> Self {
        SettingsView {
            ready: false,
            values: settings::REGISTRY
                .iter()
                .filter(|d| !settings::CORE_ONLY.contains(&d.key))
                .map(|d| (d.key, d.default.to_value()))
                .collect(),
            version: 0,
            boat: String::new(),
            last_error: None,
        }
    }
}

pub fn open(shared: &SharedState, path: &Path) {
    {
        let mut s = lock(shared);
        match settings::Settings::open(path) {
            Ok(store) => {
                s.settings.store = Some(store);
                s.settings.path = Some(path.to_path_buf());
                s.settings.view.ready = true;
                s.tokens = crate::tokens::Tokens::load(path);
                refresh(&mut s.settings, None);
            }
            Err(e) => {
                s.settings.view.last_error = Some(format!("Couldn't open the settings: {e}"));
                return;
            }
        }
    }
    // The block above let go of the lock: `tidy_tokens` takes it again.
    crate::links::tidy_tokens(shared);
}

pub fn set(shared: &SharedState, key: &str, value: Value) {
    set_in(&mut lock(shared), key, value);
}

/// [`set`], under the lock already held: for a change worked out from what's there now, so
/// nothing changes it between the read and the write.
pub fn set_in(s: &mut Shared, key: &str, value: Value) {
    let result = match s.settings.store.as_mut() {
        Some(store) => store.set(key, value),
        // The shells open the settings before anything else; a change before that has
        // nowhere to go.
        None => {
            log::warn!("{key} not set: the settings aren't open yet");
            return;
        }
    };
    refresh(&mut s.settings, result.err());
}

/// A change asked for by a shell (`settings_set`): the core's own settings are refused.
pub fn set_from_shell(shared: &SharedState, key: &str, value: Value) {
    if settings::CORE_ONLY.contains(&key) {
        log::warn!("settings_set refused for {key}: changed only by its own commands");
        return;
    }
    set(shared, key, value);
}

pub fn reset(shared: &SharedState, key: &str) {
    if settings::CORE_ONLY.contains(&key) {
        log::warn!("settings_reset refused for {key}: changed only by its own commands");
        return;
    }
    let mut s = lock(shared);
    let result = match s.settings.store.as_mut() {
        Some(store) => store.reset(key),
        None => return,
    };
    refresh(&mut s.settings, result.err());
}

/// Copy the store's values into the view after a change.
fn refresh(state: &mut SettingsState, error: Option<settings::Error>) {
    let Some(store) = state.store.as_ref() else {
        return;
    };
    if let Ok(mut values) = store.values() {
        state.nav = Nav::read(&values);
        values.retain(|key, _| !settings::CORE_ONLY.contains(key));
        state.view.values = values;
    }
    state.view.boat = store.boat().map(|(_, name)| name).unwrap_or_default();
    state.view.version += 1;
    state.view.last_error = error.map(|e| plain(&e, &state.view.values));
}

/// A refused change, as the sailor reads it: without the setting's key, which means nothing
/// to them (hard rule 6). The shells stop most bad values before they're sent, so
/// this is for what gets past them. The core's other messages move out with FR-UI-007.
/// A number's limits are in the units the user chose (`values`' "units.*"), as Settings shows
/// the number itself.
fn plain(e: &settings::Error, values: &BTreeMap<&'static str, Value>) -> String {
    match e {
        settings::Error::Invalid { key, reason } => {
            if let Some(settings::Def {
                kind: settings::Kind::Number { unit, min, max, .. },
                ..
            }) = settings::def(key)
            {
                let choice = |k: &str| values.get(k).and_then(Value::as_str).unwrap_or("");
                let u = crate::text::units(
                    choice(keys::UNITS_DEPTH),
                    choice(keys::UNITS_SPEED),
                    choice(keys::UNITS_FUEL),
                    choice(keys::UNITS_TEMPERATURE),
                    choice(keys::UNITS_PRESSURE),
                );
                return format!(
                    "Not saved: it must be from {} to {}.",
                    u.setting(key, unit, *min),
                    u.setting(key, unit, *max)
                );
            }
            // Each reason reads on from "it": "must be one of...", "has a dashboard...".
            format!("Not saved: it {reason}.")
        }
        other => {
            log::warn!("a setting couldn't be changed: {other}");
            "Not saved.".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn opened() -> (SharedState, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let shared = SharedState::default();
        open(&shared, &dir.path().join("settings.db"));
        (shared, dir)
    }

    fn view(shared: &SharedState) -> (bool, u64, Option<String>) {
        let s = lock(shared);
        let v = &s.settings.view;
        (v.ready, v.version, v.last_error.clone())
    }

    #[test]
    fn a_file_that_wont_open_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let shared = SharedState::default();
        // A folder where the file should be.
        open(&shared, dir.path());
        let (ready, _, error) = view(&shared);
        assert!(!ready);
        assert!(error.unwrap().starts_with("Couldn't open the settings"));
    }

    #[test]
    fn a_change_before_the_file_is_open_changes_nothing() {
        let shared = SharedState::default();
        set(&shared, keys::UNITS_DEPTH, json!("feet"));
        reset(&shared, keys::UNITS_DEPTH);
        let s = lock(&shared);
        assert_eq!(s.settings.view.version, 0);
        assert_eq!(s.settings.view.values[keys::UNITS_DEPTH], "metres");
    }

    #[test]
    fn changes_are_kept_and_refusals_say_why_in_plain_words() {
        let (shared, _dir) = opened();
        let (ready, first, _) = view(&shared);
        assert!(ready);
        set(&shared, keys::UNITS_DEPTH, json!("feet"));
        assert_eq!(
            lock(&shared).settings.view.values[keys::UNITS_DEPTH],
            "feet"
        );
        set(&shared, "boat.safety_depth", json!(-1));
        let (_, version, error) = view(&shared);
        assert_eq!(version, first + 2);
        let error = error.unwrap();
        assert!(error.starts_with("Not saved: it "), "{error}");
        assert!(!error.contains("boat.safety_depth"), "no keys: {error}");
        // The next good change clears it.
        reset(&shared, keys::UNITS_DEPTH);
        let (_, _, error) = view(&shared);
        assert_eq!(error, None);
        assert_eq!(
            lock(&shared).settings.view.values[keys::UNITS_DEPTH],
            "metres"
        );
    }

    #[test]
    fn the_cores_own_settings_are_not_the_shells() {
        let (shared, _dir) = opened();
        set(
            &shared,
            keys::NAV_ROUTE,
            json!("[[47.6,-122.4],[47.7,-122.5]]"),
        );
        assert_eq!(lock(&shared).settings.nav.route.len(), 2);
        // Not in what the shells see, and not changed or reset by them.
        assert!(
            !lock(&shared)
                .settings
                .view
                .values
                .contains_key(keys::NAV_ROUTE)
        );
        set_from_shell(&shared, keys::NAV_ROUTE, json!("[]"));
        reset(&shared, keys::NAV_ROUTE);
        assert_eq!(lock(&shared).settings.nav.route.len(), 2);
    }

    #[test]
    fn nav_keeps_only_what_makes_sense() {
        let (shared, _dir) = opened();
        set(
            &shared,
            keys::NAV_ROUTE,
            json!("[[47.6,-122.4],[95,0],[0,200],[47.7,-122.5]]"),
        );
        set(&shared, keys::NAV_ROUTE_LEAVE, json!("soon"));
        let nav = lock(&shared).settings.nav.clone();
        assert_eq!(nav.route, vec![[47.6, -122.4], [47.7, -122.5]]);
        assert_eq!(nav.leave, None);
        set(&shared, keys::NAV_ROUTE_LEAVE, json!("1782000000"));
        assert_eq!(lock(&shared).settings.nav.leave, Some(1_782_000_000.0));
    }
}
