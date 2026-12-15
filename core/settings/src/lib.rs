//! settings: every user setting, declared once, stored, validated and versioned (ADR-0006).
//!
//! ```no_run
//! let mut s = settings::Settings::open(std::path::Path::new("settings.db"))?;
//! s.set("boat.safety_depth", serde_json::json!(3.0))?;
//! assert_eq!(s.get("boat.safety_depth")?, serde_json::json!(3.0));
//! # Ok::<(), settings::Error>(())
//! ```
//!
//! Storage is SQLite (NFR-REL-002: every change is one transaction, so a power cut never
//! leaves half of it). Only values that differ from the default are stored, so a user who
//! never touched a setting gets an improved default after an upgrade.
//!
//! A change returns before it reaches the disk: a thread of its own (`Syncer`) then makes it
//! safe there. The core changes settings while holding its one lock, and waiting for a Pi's
//! SD card in there (6 ms a change, up to 57 ms) would hold up the screen reading the state.

// Reads files that may come from other versions or other people (imports): no panics.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

pub mod connection;
pub mod dashfile;
pub mod keys;
mod registry;
mod report;
mod wind;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

pub use registry::{
    CORE_ONLY, Def, Entry, Item, Kind, Lit, REGISTRY, Scope, def, invalid_connection,
};
pub use report::report;
use rusqlite::{Connection, OptionalExtension, Transaction, params, params_from_iter};
use serde_json::Value;

/// The settings schema version: raised when a key is renamed, removed, split or changes
/// meaning, with a migration in `MIGRATIONS`. Adding a key doesn't need one.
pub const SCHEMA: u32 = 4;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error("there is no setting called {0:?}")]
    UnknownKey(String),
    #[error("{key} {reason}")]
    Invalid { key: String, reason: String },
}

pub struct Settings {
    db: Connection,
    /// Makes each change safe on the disk after it's made; none for one in memory.
    syncer: Option<Syncer>,
    /// This device, the user, and the active boat profile: random ids made on first use.
    device: String,
    user: String,
    boat: String,
    /// Bumped on every change, so a shell knows when to read the values again.
    version: u64,
}

impl Settings {
    /// Open (or create) the settings file, bringing it up to the current schema.
    pub fn open(path: &Path) -> Result<Settings, Error> {
        let mut s = Self::init(Connection::open(path)?)?;
        // From here a commit writes the log but doesn't wait for the disk; the syncer does that.
        // In WAL mode a cut-off sync can lose the change, never spoil the file (sqlite.org/wal).
        s.db.pragma_update(None, "synchronous", "NORMAL")?;
        s.syncer = Some(Syncer::start(path));
        Ok(s)
    }

    pub fn in_memory() -> Result<Settings, Error> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut db: Connection) -> Result<Settings, Error> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        migrate(&mut db)?;
        let device = id(&db, "device_id")?;
        let user = id(&db, "user_id")?;
        let boat = match meta(&db, "active_boat")? {
            Some(boat) => boat,
            None => {
                // First start: one boat profile, "My boat", active.
                let boat = id(&db, "active_boat")?;
                db.execute(
                    "INSERT OR IGNORE INTO boats (id, name) VALUES (?1, 'My boat')",
                    [&boat],
                )?;
                boat
            }
        };
        Ok(Settings {
            db,
            syncer: None,
            device,
            user,
            boat,
            version: 0,
        })
    }

    /// The effective value of `key`: what's stored for its scope, else the default.
    pub fn get(&self, key: &str) -> Result<Value, Error> {
        let d = def(key).ok_or_else(|| Error::UnknownKey(key.to_string()))?;
        Ok(self.stored(d)?.unwrap_or_else(|| d.default.to_value()))
    }

    /// Every setting's effective value, from one read of what's stored.
    pub fn values(&self) -> Result<BTreeMap<&'static str, Value>, Error> {
        let mut stmt = self.db.prepare(
            "SELECT scope, key, value FROM settings
             WHERE (scope = 'user' AND owner = ?1) OR (scope = 'boat' AND owner = ?2)
                OR (scope = 'device' AND owner = ?3)",
        )?;
        let rows = stmt.query_map(params![self.user, self.boat, self.device], |r| {
            Ok((
                (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut stored: HashMap<(String, String), String> = HashMap::new();
        for row in rows {
            let (at, text) = row?;
            stored.insert(at, text);
        }
        Ok(REGISTRY
            .iter()
            .map(|d| {
                let text = stored.remove(&(scope_name(d.scope).to_string(), d.key.to_string()));
                (d.key, effective(d, text))
            })
            .collect())
    }

    /// Change a setting. Refused, with the reason in plain words, if the value isn't valid.
    /// Setting the default removes the stored value (sparse storage).
    pub fn set(&mut self, key: &str, value: Value) -> Result<(), Error> {
        let d = def(key).ok_or_else(|| Error::UnknownKey(key.to_string()))?;
        if let Some(reason) = registry::invalid(d, &value) {
            return Err(Error::Invalid {
                key: key.to_string(),
                reason,
            });
        }
        let Some(value) = self.wind_rules(key, value)? else {
            return Ok(());
        };
        if value == d.default.to_value() {
            return self.reset(key);
        }
        self.db.execute(
            "INSERT INTO settings (scope, owner, key, value, changed_at, changed_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (scope, owner, key) DO UPDATE SET
               value = excluded.value, changed_at = excluded.changed_at,
               changed_by = excluded.changed_by",
            params![
                scope_name(d.scope),
                self.owner(d.scope),
                key,
                value.to_string(),
                now_ms(),
                self.device
            ],
        )?;
        self.written();
        Ok(())
    }

    /// Back to the default.
    pub fn reset(&mut self, key: &str) -> Result<(), Error> {
        let d = def(key).ok_or_else(|| Error::UnknownKey(key.to_string()))?;
        self.db.execute(
            "DELETE FROM settings WHERE scope = ?1 AND owner = ?2 AND key = ?3",
            params![scope_name(d.scope), self.owner(d.scope), key],
        )?;
        self.written();
        Ok(())
    }

    /// After a change: a new version, and the change on its way to the disk.
    fn written(&mut self) {
        self.version += 1;
        if let Some(syncer) = &self.syncer {
            syncer.nudge();
        }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// A true/false setting's value; `default` if it isn't one.
    /// The wind's two rules (wind.rs), the one place a setting changes another. Each chart
    /// tile's wind is its own: a dashboard list without it (an older `.owdash` file, a screen
    /// that doesn't set it) gets it as it showed. The wind key's switch, "map.wind_drawn", is
    /// still the desktop's: turned off, it is the wind off, and the switch is back on, as
    /// schema 3 left them. None: done here, nothing more to store.
    fn wind_rules(&mut self, key: &str, value: Value) -> Result<Option<Value>, Error> {
        match key {
            keys::DASHBOARDS_LIST => {
                let (wind, drawn) = (
                    self.flag(keys::MAP_WIND, false)?,
                    self.flag(keys::MAP_WIND_DRAWN, true)?,
                );
                Ok(Some(wind::keep_wind(&value, wind, drawn).unwrap_or(value)))
            }
            keys::MAP_WIND_DRAWN if value == Value::Bool(false) => {
                self.set(keys::MAP_WIND, Value::Bool(false))?;
                self.reset(key)?;
                Ok(None)
            }
            _ => Ok(Some(value)),
        }
    }

    fn flag(&self, key: &str, default: bool) -> Result<bool, Error> {
        Ok(self.get(key)?.as_bool().unwrap_or(default))
    }

    /// The active boat profile: (id, name).
    pub fn boat(&self) -> Result<(String, String), Error> {
        let name: Option<String> = self
            .db
            .query_row("SELECT name FROM boats WHERE id = ?1", [&self.boat], |r| {
                r.get(0)
            })
            .optional()?;
        Ok((self.boat.clone(), name.unwrap_or_default()))
    }

    fn owner(&self, scope: Scope) -> &str {
        match scope {
            Scope::User => &self.user,
            Scope::Boat => &self.boat,
            Scope::Device => &self.device,
        }
    }

    fn stored(&self, d: &Def) -> Result<Option<Value>, Error> {
        let text: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE scope = ?1 AND owner = ?2 AND key = ?3",
                params![scope_name(d.scope), self.owner(d.scope), d.key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(valid(d, text))
    }
}

/// A stored value, if it still parses and validates: one edited by hand, or from a version
/// with other limits, falls back to the default rather than failing.
fn valid(d: &Def, text: Option<String>) -> Option<Value> {
    text.and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| registry::invalid(d, v).is_none())
}

/// What a setting is: its stored value ([`valid`]), else its default.
fn effective(d: &Def, text: Option<String>) -> Value {
    valid(d, text).unwrap_or_else(|| d.default.to_value())
}

/// Makes the settings file's changes safe on the disk, on a thread of its own: each nudge
/// checkpoints the write-ahead log on a second connection, which syncs it first (SQLite's
/// checkpoint). Nudges that come while one runs are one more checkpoint, not one each. It ends
/// when its `Settings` is dropped.
struct Syncer {
    nudges: mpsc::Sender<()>,
}

impl Syncer {
    fn start(path: &Path) -> Syncer {
        let (nudges, waiting) = mpsc::channel::<()>();
        let path = path.to_path_buf();
        let started = std::thread::Builder::new()
            .name("settings-sync".into())
            .spawn(move || {
                let db = match Connection::open(&path) {
                    Ok(db) => db,
                    Err(e) => {
                        log::warn!("settings won't be synced to the disk: {e}");
                        return;
                    }
                };
                while waiting.recv().is_ok() {
                    while waiting.try_recv().is_ok() {}
                    if let Err(e) = db.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(())) {
                        log::warn!("settings couldn't be synced to the disk: {e}");
                    }
                }
            });
        if let Err(e) = started {
            log::warn!("settings won't be synced to the disk: {e}");
        }
        Syncer { nudges }
    }

    fn nudge(&self) {
        // Gone only if its thread couldn't start (logged then).
        let _ = self.nudges.send(());
    }
}

/// The registry as JSON, for the shells: keys, kinds, units, limits, defaults, scopes.
pub fn schema_json() -> String {
    serde_json::json!({ "schema": SCHEMA, "settings": REGISTRY }).to_string()
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::User => "user",
        Scope::Boat => "boat",
        Scope::Device => "device",
    }
}

/// Ordered migrations: `MIGRATIONS[n]` takes a file from schema n to n + 1. A file from a
/// newer version is opened as it is: keys this version doesn't know are kept, not dropped.
type Migration = fn(&Transaction) -> rusqlite::Result<()>;
const MIGRATIONS: &[Migration] = &[v0_to_v1, v1_to_v2, v2_to_v3, v3_to_v4];

fn v0_to_v1(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE boats (id TEXT PRIMARY KEY, name TEXT NOT NULL);
         CREATE TABLE settings (
             scope TEXT NOT NULL,       -- user, boat, device
             owner TEXT NOT NULL,       -- the user, boat or device id
             key TEXT NOT NULL,
             value TEXT NOT NULL,       -- JSON, canonical units
             changed_at INTEGER NOT NULL,  -- ms since 1970 (for merging copies, ADR-0006 §6)
             changed_by TEXT NOT NULL,     -- device id
             PRIMARY KEY (scope, owner, key)
         );",
    )
}

/// The settings schema 2 replaced (ADR-0008 §2).
const V1_CONNECTIONS: [&str; 4] = [
    "connections.network",
    "connections.network_host",
    "connections.network_port",
    "connections.udp",
];

/// Schema 2 (ADR-0008): the boat network's switch, address and port, and the broadcast
/// switch, become entries of "connections.list", in each boat profile.
fn v1_to_v2(tx: &Transaction) -> rusqlite::Result<()> {
    let mut by_boat: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    {
        let mut query = tx.prepare(
            "SELECT owner, key, value FROM settings
             WHERE scope = 'boat' AND key IN (?1, ?2, ?3, ?4)",
        )?;
        let rows = query.query_map(params_from_iter(V1_CONNECTIONS), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (boat, key, text) = row?;
            if let Ok(value) = serde_json::from_str(&text) {
                by_boat.entry(boat).or_default().insert(key, value);
            }
        }
    }
    for (boat, old) in &by_boat {
        if let Some(list) = v1_list(old) {
            tx.execute(
                "INSERT OR REPLACE INTO settings VALUES ('boat', ?1, 'connections.list', ?2, ?3, 'migration')",
                params![boat, list.to_string(), now_ms()],
            )?;
        }
    }
    tx.execute(
        "DELETE FROM settings WHERE key IN (?1, ?2, ?3, ?4)",
        params_from_iter(V1_CONNECTIONS),
    )?;
    Ok(())
}

/// One boat's old connection settings as a list; `None` if there's nothing to keep (the
/// default list).
fn v1_list(old: &BTreeMap<String, Value>) -> Option<Value> {
    let mut list = Vec::new();
    let host = old
        .get("connections.network_host")
        .and_then(Value::as_str)
        .map_or("", str::trim);
    if !host.is_empty() {
        // Stored as typed: a number, maybe with a fraction.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let port = old
            .get("connections.network_port")
            .and_then(Value::as_f64)
            .filter(|p| (1.0..=65535.0).contains(p))
            .map_or(10110, |p| p.round() as u64);
        let on = old.get("connections.network").and_then(Value::as_bool) == Some(true);
        list.push(serde_json::json!({
            "type": "nmea0183_tcp", "id": "network", "host": host, "port": port, "on": on
        }));
    }
    if old.get("connections.udp").and_then(Value::as_bool) == Some(true) {
        list.push(serde_json::json!({
            "type": "nmea0183_udp", "id": "udp", "port": 10110, "on": true
        }));
    }
    if list.is_empty() {
        return None;
    }
    list.push(serde_json::json!({"type": "usb_gps"}));
    list.push(serde_json::json!({"type": "gpsd"}));
    Some(Value::Array(list))
}

/// Schema 3 (wind.rs): each boat's dashboard chart tiles get their own wind, as they
/// showed with this device's Chart page wind and its switch; then the switch's "not drawn" is the
/// wind off.
fn v2_to_v3(tx: &Transaction) -> rusqlite::Result<()> {
    let device: Option<String> = tx
        .query_row("SELECT value FROM meta WHERE key = 'device_id'", [], |r| {
            r.get(0)
        })
        .optional()?;
    let flag = |key: &str, default: bool| -> rusqlite::Result<bool> {
        let Some(device) = &device else {
            return Ok(default);
        };
        let text: Option<String> = tx
            .query_row(
                "SELECT value FROM settings WHERE scope = 'device' AND owner = ?1 AND key = ?2",
                params![device, key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(text
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_bool())
            .unwrap_or(default))
    };
    let (wind, drawn) = (flag("map.wind", false)?, flag("map.wind_drawn", true)?);
    let lists: Vec<(String, String)> = {
        let mut query = tx.prepare(
            "SELECT owner, value FROM settings WHERE scope = 'boat' AND key = 'dashboards.list'",
        )?;
        query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (boat, text) in lists {
        let kept = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|list| wind::keep_wind(&list, wind, drawn));
        if let Some(list) = kept {
            tx.execute(
                "UPDATE settings SET value = ?1, changed_at = ?2, changed_by = 'migration'
                 WHERE scope = 'boat' AND owner = ?3 AND key = 'dashboards.list'",
                params![list.to_string(), now_ms(), boat],
            )?;
        }
    }
    if !drawn && let Some(device) = &device {
        // The wind off is "map.wind"'s default, and the switch on is its own: nothing stored.
        tx.execute(
            "DELETE FROM settings WHERE scope = 'device' AND owner = ?1
             AND key IN ('map.wind', 'map.wind_drawn')",
            params![device],
        )?;
    }
    Ok(())
}

/// Schema 4: "dashboards.views" and "dashboards.offsets" hold their objects themselves, not
/// JSON text of them. A text that isn't a valid one is dropped: the shells then start from their
/// default view, or the dashboard's top left.
fn v3_to_v4(tx: &Transaction) -> rusqlite::Result<()> {
    let rows: Vec<(String, String, String, String)> = {
        let mut query = tx.prepare(
            "SELECT scope, owner, key, value FROM settings
             WHERE key IN ('dashboards.views', 'dashboards.offsets')",
        )?;
        query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (scope, owner, key, value) in rows {
        let inner = serde_json::from_str::<Value>(&value).ok().and_then(|v| {
            v.as_str()
                .and_then(|t| serde_json::from_str::<Value>(t).ok())
        });
        let valid = inner
            .filter(|v| registry::def(&key).is_some_and(|d| registry::invalid(d, v).is_none()));
        match valid {
            Some(v) => tx.execute(
                "UPDATE settings SET value = ?1, changed_at = ?2, changed_by = 'migration'
                 WHERE scope = ?3 AND owner = ?4 AND key = ?5",
                params![v.to_string(), now_ms(), scope, owner, key],
            )?,
            None => tx.execute(
                "DELETE FROM settings WHERE scope = ?1 AND owner = ?2 AND key = ?3",
                params![scope, owner, key],
            )?,
        };
    }
    Ok(())
}

fn migrate(db: &mut Connection) -> Result<(), Error> {
    let version: u32 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (n, step) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        // Each step in a transaction: rolled back if it fails part way.
        let tx = db.transaction()?;
        step(&tx)?;
        tx.pragma_update(
            None,
            "user_version",
            u32::try_from(n + 1).unwrap_or(u32::MAX),
        )?;
        tx.commit()?;
    }
    Ok(())
}

fn meta(db: &Connection, key: &str) -> Result<Option<String>, Error> {
    Ok(db
        .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .optional()?)
}

/// The id stored under `key`, made (random, 128 bits) on first use.
fn id(db: &Connection, key: &str) -> Result<String, Error> {
    db.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES (?1, lower(hex(randomblob(16))))",
        [key],
    )?;
    Ok(meta(db, key)?.unwrap_or_default())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_db(name: &str) -> std::path::PathBuf {
        let p =
            std::env::temp_dir().join(format!("settings-test-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn defaults_then_changes_that_survive_a_restart() {
        let path = temp_db("restart");
        let (device, boat) = {
            let mut s = Settings::open(&path).unwrap();
            assert_eq!(s.get("boat.safety_depth").unwrap(), json!(5.0));
            assert_eq!(s.get("units.depth").unwrap(), json!("metres"));
            s.set("boat.safety_depth", json!(3.5)).unwrap();
            s.set("units.depth", json!("feet")).unwrap();
            assert_eq!(s.version(), 2);
            (s.device.clone(), s.boat().unwrap())
        };
        let s = Settings::open(&path).unwrap();
        assert_eq!(s.get("boat.safety_depth").unwrap(), json!(3.5));
        assert_eq!(s.get("units.depth").unwrap(), json!("feet"));
        // The same device, and the same boat profile, after a restart.
        assert_eq!(s.device, device);
        assert_eq!(s.boat().unwrap(), boat);
        assert_eq!(boat.1, "My boat");
        assert_eq!(boat.0.len(), 32);
    }

    #[test]
    fn all_values_at_once_are_each_ones_own() {
        let mut s = Settings::in_memory().unwrap();
        s.set("boat.safety_depth", json!(3.5)).unwrap();
        s.set("units.depth", json!("feet")).unwrap();
        s.set("connections.device_gps", json!(false)).unwrap();
        // Another boat's and another device's values, and one no longer valid: not this one's.
        s.db.execute(
            "INSERT INTO settings (scope, owner, key, value, changed_at, changed_by)
             VALUES ('boat', 'other', 'boat.mast_height', '30.0', 0, 'x'),
                    ('device', 'other', 'connections.device_gps', 'true', 0, 'x'),
                    ('user', ?1, 'units.speed', '\"warp\"', 0, 'x')",
            [&s.user],
        )
        .unwrap();
        let all = s.values().unwrap();
        assert_eq!(all.len(), REGISTRY.len());
        for d in REGISTRY {
            assert_eq!(all[d.key], s.get(d.key).unwrap(), "{}", d.key);
        }
        assert_eq!(all["boat.safety_depth"], json!(3.5));
        assert_eq!(all["connections.device_gps"], json!(false));
    }

    #[test]
    fn invalid_values_are_refused_with_a_reason() {
        let mut s = Settings::in_memory().unwrap();
        let e = s.set("boat.safety_depth", json!(-2)).unwrap_err();
        assert_eq!(e.to_string(), "boat.safety_depth must be from 0 to 200 m");
        assert!(matches!(
            s.set("units.depth", json!("cubits")),
            Err(Error::Invalid { .. })
        ));
        assert!(matches!(
            s.set("no.such", json!(1)),
            Err(Error::UnknownKey(_))
        ));
        assert_eq!(s.get("boat.safety_depth").unwrap(), json!(5.0));
    }

    #[test]
    fn only_changed_values_are_stored() {
        let mut s = Settings::in_memory().unwrap();
        let rows = |s: &Settings| -> i64 {
            s.db.query_row("SELECT count(*) FROM settings", [], |r| r.get(0))
                .unwrap()
        };
        s.set("boat.safety_depth", json!(3.0)).unwrap();
        assert_eq!(rows(&s), 1);
        // Back to the default: nothing stored.
        s.set("boat.safety_depth", json!(5.0)).unwrap();
        assert_eq!(rows(&s), 0);
        s.set("units.speed", json!("kmh")).unwrap();
        s.reset("units.speed").unwrap();
        assert_eq!(rows(&s), 0);
    }

    #[test]
    fn unknown_and_bad_stored_values_are_kept_but_not_used() {
        let path = temp_db("unknown");
        {
            let s = Settings::open(&path).unwrap();
            // As if written by a newer version: a key we don't know, a value out of range,
            // and a newer schema number.
            for (key, value) in [("future.thing", "1"), ("boat.safety_depth", "9999")] {
                s.db.execute(
                    "INSERT INTO settings VALUES ('boat', ?1, ?2, ?3, 0, 'x')",
                    params![s.boat, key, value],
                )
                .unwrap();
            }
            s.db.pragma_update(None, "user_version", SCHEMA + 5)
                .unwrap();
        }
        let mut s = Settings::open(&path).unwrap();
        assert_eq!(s.get("boat.safety_depth").unwrap(), json!(5.0)); // bad value: default
        assert!(!s.values().unwrap().contains_key("future.thing"));
        s.set("units.depth", json!("feet")).unwrap();
        let kept: i64 =
            s.db.query_row(
                "SELECT count(*) FROM settings WHERE key = 'future.thing'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 1, "a newer version's setting must survive");
    }

    /// A schema-1 file with `rows` (key, JSON value) stored for its boat.
    fn v1_file(rows: &[(&str, &str)]) -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        v0_to_v1(&tx).unwrap();
        tx.execute_batch(
            "INSERT INTO meta VALUES ('active_boat', 'b1');
             INSERT INTO boats VALUES ('b1', 'My boat');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        for (key, value) in rows {
            tx.execute(
                "INSERT INTO settings VALUES ('boat', 'b1', ?1, ?2, 0, 'x')",
                params![key, value],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        db
    }

    #[test]
    fn old_connection_settings_become_the_list() {
        // Settings from before ADR-0008: chartsim on the boat network, broadcast on.
        let s = Settings::init(v1_file(&[
            ("connections.network", "true"),
            ("connections.network_host", "\"192.168.1.20\""),
            ("connections.network_port", "10110.0"),
            ("connections.udp", "true"),
            ("boat.safety_depth", "3.5"),
        ]))
        .unwrap();
        assert_eq!(
            s.get("connections.list").unwrap(),
            json!([
                {"type": "nmea0183_tcp", "id": "network", "host": "192.168.1.20", "port": 10110, "on": true},
                {"type": "nmea0183_udp", "id": "udp", "port": 10110, "on": true},
                {"type": "usb_gps"},
                {"type": "gpsd"}
            ])
        );
        let old: i64 =
            s.db.query_row(
                "SELECT count(*) FROM settings WHERE key LIKE 'connections.network%' OR key = 'connections.udp'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old, 0);
        // Other settings are untouched.
        assert_eq!(s.get("boat.safety_depth").unwrap(), json!(3.5));
    }

    #[test]
    fn a_network_turned_off_is_kept_off_and_nothing_set_is_the_default() {
        let s = Settings::init(v1_file(&[("connections.network_host", "\"mux.local\"")])).unwrap();
        let list = s.get("connections.list").unwrap();
        assert_eq!(list[0]["host"], "mux.local");
        assert_eq!(list[0]["on"], false);
        let s = Settings::init(v1_file(&[("connections.network", "true")])).unwrap();
        assert_eq!(
            s.get("connections.list").unwrap(),
            def("connections.list").unwrap().default.to_value()
        );
    }

    #[test]
    fn connection_lists_are_checked() {
        let mut s = Settings::in_memory().unwrap();
        let good = json!([
            {"type": "nmea0183_tcp", "id": "c1", "host": "localhost", "port": 10113, "name": "AIS", "on": true},
            {"type": "usb_gps"},
            {"type": "signalk", "id": "c2", "host": "openplotter.local", "port": 3000, "on": true, "token": "abc", "client_id": "1b4e28ba-2fa1-11d2-883f-0016d3cca427"},
            // A newer version's kind: kept.
            {"type": "nmea2000_gateway", "id": "n2k", "anything": 1}
        ]);
        s.set("connections.list", good.clone()).unwrap();
        assert_eq!(s.get("connections.list").unwrap(), good);
        for bad in [
            json!([{"type": "nmea0183_tcp", "id": "c1", "host": "", "port": 10110}]),
            json!([{"type": "nmea0183_tcp", "id": "c1", "host": "x", "port": 70000}]),
            json!([{"type": "nmea0183_udp", "id": "Bad Id", "port": 10110}]),
            json!([{"host": "x"}]),
            json!([{"type": "signalk", "id": "c2", "host": "pi"}]),
            json!([{"type": "signalk", "id": "c2", "host": "pi", "port": 3000, "token": 5}]),
            json!({"type": "usb_gps"}),
        ] {
            assert!(s.set("connections.list", bad.clone()).is_err(), "{bad}");
        }
    }

    fn dashboard(tile: Value) -> Value {
        json!([{"id": "d1", "name": "Sailing", "layouts": [{"cols": 15, "rows": 8, "tiles": [tile]}]}])
    }

    /// A schema-2 file with this device's Chart page wind and its switch, and a dashboard list
    /// for its boat with one chart tile from before tiles had their own wind.
    fn v2_file(wind: bool, drawn: bool) -> Connection {
        let s = Settings::in_memory().unwrap();
        for (key, value) in [("map.wind", wind), ("map.wind_drawn", drawn)] {
            s.db.execute(
                "INSERT INTO settings VALUES ('device', ?1, ?2, ?3, 0, 'x')",
                params![s.device, key, value.to_string()],
            )
            .unwrap();
        }
        let tile = json!({"id": "t1", "type": "chart", "x": 0, "y": 0, "w": 15, "h": 8});
        s.db.execute(
            "INSERT INTO settings VALUES ('boat', ?1, 'dashboards.list', ?2, 0, 'x')",
            params![s.boat, dashboard(tile).to_string()],
        )
        .unwrap();
        s.db.pragma_update(None, "user_version", 2).unwrap();
        s.db
    }

    #[test]
    fn views_and_offsets_kept_as_text_become_objects() {
        let s = Settings::in_memory().unwrap();
        let text = |v: Value| Value::String(v.to_string()).to_string();
        for (key, value) in [
            (
                "dashboards.views",
                text(json!({"chart_d1_t1": "47.6,-122.4,11.00,true"})),
            ),
            ("dashboards.offsets", text(json!({"d1": [3, 0], "d2": "x"}))),
        ] {
            s.db.execute(
                "INSERT INTO settings VALUES ('device', ?1, ?2, ?3, 0, 'x')",
                params![s.device, key, value],
            )
            .unwrap();
        }
        s.db.pragma_update(None, "user_version", 3).unwrap();
        let mut s = Settings::init(s.db).unwrap();
        assert_eq!(
            s.get("dashboards.views").unwrap(),
            json!({"chart_d1_t1": "47.6,-122.4,11.00,true"})
        );
        // Not a valid one (a cell that isn't one): back to the default.
        assert_eq!(s.get("dashboards.offsets").unwrap(), json!({}));
        s.set("dashboards.offsets", json!({"d1": [2, 5]})).unwrap();
        for bad in [
            json!({"d1": [2]}),
            json!({"d1": [-1, 0]}),
            json!("{}"),
            json!({"": [0, 0]}),
        ] {
            assert!(s.set("dashboards.offsets", bad.clone()).is_err(), "{bad}");
        }
        assert!(s.set("dashboards.views", json!({"a": 3})).is_err());
    }

    fn tile_wind(s: &Settings) -> Value {
        s.get("dashboards.list").unwrap()[0]["layouts"][0]["tiles"][0]["wind"].clone()
    }

    #[test]
    fn chart_tiles_keep_the_wind_they_showed_after_the_upgrade() {
        let s = Settings::init(v2_file(true, true)).unwrap();
        assert_eq!(tile_wind(&s), json!(true));
        assert_eq!(s.get("map.wind").unwrap(), json!(true));
        // Hidden by the old switch: the tile's wind and the Chart page's are off, and the
        // switch is back to its default.
        let s = Settings::init(v2_file(true, false)).unwrap();
        assert_eq!(tile_wind(&s), json!(false));
        assert_eq!(s.get("map.wind").unwrap(), json!(false));
        assert_eq!(s.get("map.wind_drawn").unwrap(), json!(true));
        let rows: i64 =
            s.db.query_row(
                "SELECT count(*) FROM settings WHERE key LIKE 'map.wind%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn a_saved_dashboard_gets_the_wind_and_the_old_switch_turns_it_off() {
        let mut s = Settings::in_memory().unwrap();
        s.set("map.wind", json!(true)).unwrap();
        let tile = json!({"id": "t1", "type": "chart", "x": 0, "y": 0, "w": 15, "h": 8});
        s.set("dashboards.list", dashboard(tile.clone())).unwrap();
        assert_eq!(tile_wind(&s), json!(true));
        // A tile's own wind is kept as it is.
        let mut off = tile;
        off["wind"] = json!(false);
        s.set("dashboards.list", dashboard(off)).unwrap();
        assert_eq!(tile_wind(&s), json!(false));
        s.set("map.wind_drawn", json!(false)).unwrap();
        assert_eq!(s.get("map.wind").unwrap(), json!(false));
        assert_eq!(s.get("map.wind_drawn").unwrap(), json!(true));
    }

    #[test]
    fn schema_json_lists_every_setting() {
        let v: Value = serde_json::from_str(&schema_json()).unwrap();
        assert_eq!(v["schema"], SCHEMA);
        let first = &v["settings"][0];
        assert_eq!(first["key"], "boat.safety_depth");
        assert_eq!(first["type"], "number");
        assert_eq!(first["unit"], "m");
        assert_eq!(first["scope"], "boat");
        assert_eq!(v["settings"].as_array().unwrap().len(), REGISTRY.len());
    }
}
