//! Signal K access tokens, kept apart from the settings (NFR-SEC-003).
//!
//! A token lets whoever holds it read the boat's data, so it's kept out of the settings file,
//! which gets copied, backed up and exported. It lives in its own file next to it,
//! `signalk-tokens.json`, that only this user can read (mode 0600 on Linux and the Pi; on
//! Windows the app's data folder is already the user's alone). Tokens are filed under the
//! connection's device id (its `client_id`, a random UUID made once per connection), not under
//! the connection's own id ("c1"), which is used again after a connection is removed.
//!
//! No platform secure store (DPAPI, a keyring): on the Pi none works when it signs in by
//! itself or runs as a kiosk, and each adds a way to lose the token for little gain with a
//! read-only token. Whatever goes wrong here (the file gone, unreadable, damaged) means no
//! token: the connection asks for access again, as the first time.
//!
//! An access request still waiting for the admin is kept here too (where to ask about it),
//! so the app carries on waiting for it after a restart: the server refuses a second request
//! from a device whose first is still waiting. Whoever has that address gets the token once
//! approved, so it's as secret as the token.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "signalk-tokens.json";

#[derive(Debug, Default)]
pub struct Tokens {
    /// None: kept in memory only (no settings file, as in some tests).
    path: Option<PathBuf>,
    file: File,
}

/// What's in the file, by device id.
#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    tokens: BTreeMap<String, String>,
    /// Access requests still waiting: where to ask about each ("/signalk/v1/requests/...").
    #[serde(default)]
    requests: BTreeMap<String, String>,
}

impl Tokens {
    /// The tokens kept next to the settings file at `settings_path`.
    pub fn load(settings_path: &Path) -> Tokens {
        let path = settings_path.with_file_name(FILE_NAME);
        let file = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Tokens {
            path: Some(path),
            file,
        }
    }

    pub fn get(&self, device: &str) -> Option<&str> {
        self.file.tokens.get(device).map(String::as_str)
    }

    /// Keep (or, with `None`, forget) the token of `device`.
    pub fn set(&mut self, device: &str, token: Option<&str>) {
        if put(&mut self.file.tokens, device, token) {
            self.save();
        }
    }

    /// Where to ask about `device`'s access request still waiting, if any.
    pub fn request(&self, device: &str) -> Option<&str> {
        self.file.requests.get(device).map(String::as_str)
    }

    pub fn set_request(&mut self, device: &str, href: Option<&str>) {
        if put(&mut self.file.requests, device, href) {
            self.save();
        }
    }

    /// Forget what's kept for devices no connection has any more (a connection removed).
    pub fn keep_only(&mut self, devices: &[String]) {
        let before = self.file.tokens.len() + self.file.requests.len();
        self.file.tokens.retain(|d, _| devices.contains(d));
        self.file.requests.retain(|d, _| devices.contains(d));
        if self.file.tokens.len() + self.file.requests.len() != before {
            self.save();
        }
    }

    /// Written whole to a new file that then takes the old one's place, so a crash or a full
    /// card never leaves half a file. A failure only means the tokens aren't kept: the
    /// connections ask for access again next time.
    fn save(&self) {
        let Some(path) = &self.path else { return };
        let Ok(text) = serde_json::to_string_pretty(&self.file) else {
            return;
        };
        let part = path.with_extension("json.part");
        if write_private(&part, text.as_bytes()).is_ok() && std::fs::rename(&part, path).is_err() {
            let _ = std::fs::remove_file(&part);
        }
    }
}

/// Insert or remove `key`; whether anything changed.
fn put(map: &mut BTreeMap<String, String>, key: &str, value: Option<&str>) -> bool {
    match value {
        Some(v) => map.insert(key.into(), v.into()).as_deref() != Some(v),
        None => map.remove(key).is_some(),
    }
}

/// A file only this user can read and write.
#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ow-tokens-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn tokens_are_kept_next_to_the_settings_and_forgotten() {
        let dir = folder("kept");
        let settings = dir.join("settings.db");
        let mut t = Tokens::load(&settings);
        assert_eq!(t.get("a"), None);
        t.set("a", Some("token-a"));
        t.set("b", Some("token-b"));
        t.set_request("c", Some("/signalk/v1/requests/1"));
        let again = Tokens::load(&settings);
        assert_eq!(again.get("a"), Some("token-a"));
        assert_eq!(again.request("c"), Some("/signalk/v1/requests/1"));
        assert!(dir.join(FILE_NAME).exists());
        assert!(!dir.join("signalk-tokens.json.part").exists());

        t.set("a", None);
        t.keep_only(&[]);
        let again = Tokens::load(&settings);
        assert_eq!(again.get("b"), None);
        assert_eq!(again.request("c"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_file_means_no_tokens() {
        let dir = folder("damaged");
        std::fs::write(dir.join(FILE_NAME), "{not json").unwrap();
        let t = Tokens::load(&dir.join("settings.db"));
        assert_eq!(t.get("a"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn only_this_user_can_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder("private");
        Tokens::load(&dir.join("settings.db")).set("a", Some("t"));
        let mode = std::fs::metadata(dir.join(FILE_NAME))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
