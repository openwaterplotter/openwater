//! Wi-Fi from the app's own Settings (FR-UI-011): anyone should be able to set up a plotter's
//! Wi-Fi on the plotter itself, without a desktop or a terminal.
//!
//! Through NetworkManager's command-line tool, `nmcli`, where NetworkManager runs Wi-Fi
//! (Linux: the Pi, the F10R panel PC; the user needs permission, e.g. the F10R's
//! 50-chartplotter-network.rules). Elsewhere (Windows, Android: their own settings) the state
//! has no `wifi` and the shells leave the page out.
//!
//! What's around is only looked at while a shell asks (`wifi_watch`: the Wi-Fi page is open);
//! otherwise just whether Wi-Fi is there, on, and joined, now and then.
//!
//! A password never goes on a command line, where other programs on the device can read it:
//! it's handed to NetworkManager in a file only this user can read, deleted straight after
//! (`nmcli connection up ... passwd-file`), and NetworkManager keeps it with the network.

use std::collections::BTreeMap;
use std::fmt;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::{SharedState, lock};

/// While the page is open: the list read again this often, and a fresh scan asked for.
const REFRESH: Duration = Duration::from_secs(3);
const RESCAN: Duration = Duration::from_secs(20);
/// While it's closed: whether Wi-Fi is there, on and joined.
const IDLE_REFRESH: Duration = Duration::from_secs(30);
/// How long a connection attempt may take before it's given up.
const CONNECT_WAIT_S: &str = "30";

/// A Wi-Fi password from a shell. Its own type, so the derived `Debug` of `Command` can't
/// print it by accident (into a log, say): `Debug` for this type is written by hand below.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// What the shells see.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct WifiView {
    /// The Wi-Fi device ("wlan0").
    pub device: String,
    /// Wi-Fi switched on.
    pub enabled: bool,
    /// The network joined, if any.
    pub connected: Option<String>,
    /// What's in range, one per name, strongest first (while the page is open).
    pub networks: Vec<Network>,
    /// A scan asked for lately: results may still come in.
    pub scanning: bool,
    /// The network being joined, while it is.
    pub joining: Option<String>,
    /// The last attempt's outcome in plain words, and NetworkManager's own message.
    pub error: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Network {
    pub ssid: String,
    /// 0-100.
    pub signal: u8,
    /// As NetworkManager says it, e.g. "WPA2", "WPA2 WPA3", "" (open). For Advanced.
    pub security: String,
    /// Needs a password.
    pub secure: bool,
    /// Can be joined from here: open, or a password network (WPA1-3). Not WEP (old and
    /// unsafe) nor enterprise (802.1X: a username too).
    pub supported: bool,
    /// Joined before: its password is kept, so no need to type it again.
    pub saved: bool,
    pub in_use: bool,
}

/// The Wi-Fi state the core keeps.
#[derive(Debug, Default)]
pub struct WifiState {
    /// None: no Wi-Fi here (or not found yet).
    pub view: Option<WifiView>,
    /// The page is open.
    pub watching: bool,
    /// When a scan was last asked for (by the page, or the user).
    scanned: Option<Instant>,
    /// Ask for a fresh read at the next look (after the user did something).
    pub stale: bool,
}

/// Look at Wi-Fi now and then, often while the page is open. Not on other systems.
pub async fn watch(shared: SharedState) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut tick = crate::clock::every(Duration::from_millis(250));
    let mut last: Option<Instant> = None;
    loop {
        tick.tick().await;
        let (watching, stale, rescan) = {
            let s = lock(&shared);
            let rescan = s.wifi.watching
                && s.wifi.view.as_ref().is_some_and(|v| v.enabled)
                && s.wifi.scanned.is_none_or(|t| t.elapsed() >= RESCAN);
            (s.wifi.watching, s.wifi.stale, rescan)
        };
        let every = if watching { REFRESH } else { IDLE_REFRESH };
        if !stale && !rescan && last.is_some_and(|t| t.elapsed() < every) {
            continue;
        }
        last = Some(Instant::now());
        // nmcli waits on NetworkManager: off the core's thread.
        let look = tokio::task::spawn_blocking(move || look(watching, rescan))
            .await
            .unwrap_or_default();
        let mut s = lock(&shared);
        s.wifi.stale = false;
        if rescan {
            s.wifi.scanned = Some(Instant::now());
        }
        let scanning = s
            .wifi
            .scanned
            .is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        s.wifi.view = look.map(|mut v| {
            // What the user is doing stays: the attempt and its outcome.
            if let Some(old) = &s.wifi.view {
                v.joining = old.joining.clone();
                v.error = old.error.clone();
                v.detail = old.detail.clone();
            }
            v.scanning = scanning && v.enabled;
            v
        });
    }
}

/// Ask for a scan now (the user pulled for one, or the page just opened).
pub fn scan_soon(shared: &SharedState) {
    let mut s = lock(shared);
    s.wifi.scanned = None;
    s.wifi.stale = true;
}

/// Join a network: a saved one (no password needed), an open one, or with its password.
pub fn join(shared: &SharedState, ssid: String, password: Option<Secret>) {
    let network = {
        let mut s = lock(shared);
        let Some(view) = s.wifi.view.as_mut() else {
            return;
        };
        if view.joining.is_some() {
            return; // one at a time
        }
        let network = view.networks.iter().find(|n| n.ssid == ssid).cloned();
        view.joining = Some(ssid.clone());
        view.error = None;
        view.detail = None;
        network
    };
    let shared = std::sync::Arc::clone(shared);
    tokio::spawn(async move {
        let name = ssid.clone();
        let outcome =
            tokio::task::spawn_blocking(move || connect(&ssid, network.as_ref(), password))
                .await
                .unwrap_or_else(|_| Err(Failure::plain("Couldn't connect.")));
        let mut s = lock(&shared);
        s.wifi.stale = true;
        if let Some(view) = s.wifi.view.as_mut() {
            view.joining = None;
            if let Err(f) = outcome {
                // Which network, as Wi-Fi may well be back on another: "Connected to X.
                // Couldn't connect" would read as X failing.
                view.error = Some(couldnt_join(&name, &f.words));
                view.detail = f.detail;
            }
        }
    });
}

/// The page was opened: what went wrong last time is old news.
pub fn page_opened(shared: &SharedState) {
    if let Some(view) = lock(shared).wifi.view.as_mut() {
        view.error = None;
        view.detail = None;
    }
}

/// "Couldn't join “Cafe”. <why>", or just the first part when there's no more to say.
fn couldnt_join(ssid: &str, words: &str) -> String {
    if words == "Couldn't connect." {
        format!("Couldn't join “{ssid}”.")
    } else {
        format!("Couldn't join “{ssid}”. {words}")
    }
}

/// Forget a saved network, and its password.
pub fn forget(shared: &SharedState, ssid: String) {
    run_then_refresh(shared, move || {
        for name in saved_profiles().remove(&ssid).unwrap_or_default() {
            nmcli(&["connection", "delete", "id", &name])?;
        }
        Ok(())
    });
}

/// Wi-Fi on or off.
pub fn enable(shared: &SharedState, on: bool) {
    run_then_refresh(shared, move || {
        nmcli(&["radio", "wifi", if on { "on" } else { "off" }]).map(|_| ())
    });
}

fn run_then_refresh(
    shared: &SharedState,
    work: impl FnOnce() -> Result<(), Failure> + Send + 'static,
) {
    let shared = std::sync::Arc::clone(shared);
    tokio::spawn(async move {
        let outcome = tokio::task::spawn_blocking(work)
            .await
            .unwrap_or_else(|_| Err(Failure::plain("That didn't work.")));
        let mut s = lock(&shared);
        s.wifi.stale = true;
        s.wifi.scanned = None;
        if let (Err(f), Some(view)) = (outcome, s.wifi.view.as_mut()) {
            view.error = Some(f.words);
            view.detail = f.detail;
        }
    });
}

// ---- Talking to NetworkManager (blocking: called off the core's thread) ----

/// Something that went wrong: in plain words, with NetworkManager's message as the detail.
#[derive(Debug, Clone, PartialEq)]
struct Failure {
    words: String,
    detail: Option<String>,
}

impl Failure {
    fn plain(words: &str) -> Failure {
        Failure {
            words: words.to_string(),
            detail: None,
        }
    }
}

/// Run nmcli in English (its messages are matched below) and return what it printed.
fn nmcli(args: &[&str]) -> Result<String, Failure> {
    let out = std::process::Command::new("nmcli")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| Failure {
            words: "Wi-Fi can't be set up here.".to_string(),
            detail: Some(e.to_string()),
        })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let message = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(Failure {
            words: in_plain_words(&message),
            detail: Some(message),
        })
    }
}

/// Wi-Fi as it is now; with the networks around when the page is open.
fn look(with_networks: bool, rescan: bool) -> Option<WifiView> {
    let devices = nmcli(&["-t", "-f", "DEVICE,TYPE,STATE", "device"]).ok()?;
    let device = wifi_device(&devices)?;
    let enabled = nmcli(&["-t", "radio", "wifi"]).ok()?.trim() == "enabled";
    let mut view = WifiView {
        device: device.clone(),
        enabled,
        ..WifiView::default()
    };
    if !enabled {
        return Some(view);
    }
    if rescan {
        // Asks for a scan and returns; the results come in over the next seconds. Refused
        // when one ran just before: that's fine.
        let _ = nmcli(&["device", "wifi", "rescan", "ifname", &device]);
    }
    let list = nmcli(&[
        "-t",
        "-f",
        "IN-USE,SSID,SIGNAL,SECURITY",
        "device",
        "wifi",
        "list",
        "ifname",
        &device,
        "--rescan",
        "no",
    ])
    .unwrap_or_default();
    let saved = if with_networks {
        saved_profiles()
    } else {
        BTreeMap::new()
    };
    let networks = networks(&list, &saved);
    view.connected = networks.iter().find(|n| n.in_use).map(|n| n.ssid.clone());
    if with_networks {
        view.networks = networks;
    }
    Some(view)
}

/// Join (see [`join`]).
fn connect(ssid: &str, network: Option<&Network>, password: Option<Secret>) -> Result<(), Failure> {
    let devices = nmcli(&["-t", "-f", "DEVICE,TYPE,STATE", "device"])?;
    let device = wifi_device(&devices).ok_or_else(|| Failure::plain("There's no Wi-Fi here."))?;
    let saved = saved_profiles().remove(ssid).unwrap_or_default();
    let secure = network.is_none_or(|n| n.secure);
    match password {
        // Saved before: its password is kept.
        None if !saved.is_empty() => {
            let name = saved.first().map(String::as_str).unwrap_or(ssid);
            nmcli(&[
                "-w",
                CONNECT_WAIT_S,
                "connection",
                "up",
                "id",
                name,
                "ifname",
                &device,
            ])
            .map(|_| ())
        }
        None if !secure => {
            let up = nmcli(&[
                "-w",
                CONNECT_WAIT_S,
                "device",
                "wifi",
                "connect",
                ssid,
                "ifname",
                &device,
            ]);
            if up.is_err() {
                // nmcli saved it before trying: not joined, so don't keep it, or Wi-Fi would
                // join it by itself later (an open hotspot that won't let the plotter on).
                for name in saved_profiles().remove(ssid).unwrap_or_default() {
                    if let Err(e) = nmcli(&["connection", "delete", "id", &name]) {
                        log::warn!("couldn't remove a network that didn't join: {}", e.words);
                    }
                }
            }
            up.map(|_| ())
        }
        None => Err(Failure::plain("This network needs its password.")),
        Some(password) => {
            check_password(&password)?;
            let key_mgmt = network.map_or("wpa-psk", |n| key_mgmt(&n.security));
            // A new profile each time, so a wrong password from before isn't kept.
            for name in &saved {
                nmcli(&["connection", "delete", "id", name])?;
            }
            nmcli(&[
                "connection",
                "add",
                "type",
                "wifi",
                "con-name",
                ssid,
                "ifname",
                &device,
                "ssid",
                ssid,
                "wifi-sec.key-mgmt",
                key_mgmt,
            ])?;
            let up = with_password_file(&password, |file| {
                nmcli(&[
                    "-w",
                    CONNECT_WAIT_S,
                    "connection",
                    "up",
                    "id",
                    ssid,
                    "ifname",
                    &device,
                    "passwd-file",
                    file,
                ])
            });
            if up.is_err() {
                // Not joined: don't keep a network that doesn't work.
                if let Err(e) = nmcli(&["connection", "delete", "id", ssid]) {
                    log::warn!("couldn't remove a network that didn't join: {}", e.words);
                }
            }
            up.map(|_| ())
        }
    }
}

/// WPA passwords are 8 to 63 characters (or a 64-digit hex key).
fn check_password(password: &Secret) -> Result<(), Failure> {
    let p = &password.0;
    let hex_key = p.len() == 64 && p.chars().all(|c| c.is_ascii_hexdigit());
    if (8..=63).contains(&p.chars().count()) || hex_key {
        if p.contains(['\n', '\r']) {
            return Err(Failure::plain("A Wi-Fi password can't have line breaks."));
        }
        Ok(())
    } else {
        Err(Failure::plain("A Wi-Fi password has 8 to 63 characters."))
    }
}

/// Write the password where only this user can read it, hand the file's path to `use_it`,
/// and delete the file whatever happens.
fn with_password_file<T>(
    password: &Secret,
    use_it: impl FnOnce(&str) -> Result<T, Failure>,
) -> Result<T, Failure> {
    use std::io::Write;
    // The user's own runtime folder (only they can enter it), else the temp folder.
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = dir.join(format!("chartplotter-wifi-{}", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let _ = std::fs::remove_file(&path);
    let written = options
        .open(&path)
        .and_then(|mut f| writeln!(f, "802-11-wireless-security.psk:{}", password.0));
    let result = match written {
        Ok(()) => use_it(&path.to_string_lossy()),
        Err(e) => Err(Failure {
            words: "Couldn't connect.".to_string(),
            detail: Some(e.to_string()),
        }),
    };
    let _ = std::fs::remove_file(&path);
    result
}

/// Saved Wi-Fi networks: their name (SSID) and the profile(s) that join them.
fn saved_profiles() -> BTreeMap<String, Vec<String>> {
    let mut saved: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let list = nmcli(&["-t", "-f", "NAME,TYPE", "connection", "show"]).unwrap_or_default();
    for fields in list.lines().map(terse_fields) {
        if let [name, kind] = fields.as_slice()
            && kind == "802-11-wireless"
        {
            // The network a profile joins (usually its name too).
            let ssid = nmcli(&[
                "-g",
                "802-11-wireless.ssid",
                "connection",
                "show",
                "id",
                name,
            ])
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| name.clone());
            saved.entry(ssid).or_default().push(name.clone());
        }
    }
    saved
}

/// The Wi-Fi device from `nmcli -t -f DEVICE,TYPE,STATE device`: not Wi-Fi Direct (p2p),
/// not one NetworkManager leaves alone.
fn wifi_device(devices: &str) -> Option<String> {
    devices
        .lines()
        .map(terse_fields)
        .find_map(|fields| match fields.as_slice() {
            [device, kind, state]
                if kind == "wifi" && !device.starts_with("p2p") && state != "unmanaged" =>
            {
                Some(device.clone())
            }
            _ => None,
        })
}

/// The networks from `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`: one per name
/// (the one in use, else the strongest), hidden ones (no name) left out, strongest first.
fn networks(list: &str, saved: &BTreeMap<String, Vec<String>>) -> Vec<Network> {
    let mut by_name: BTreeMap<String, Network> = BTreeMap::new();
    for fields in list.lines().map(terse_fields) {
        let [in_use, ssid, signal, security] = fields.as_slice() else {
            continue;
        };
        if ssid.is_empty() {
            continue;
        }
        let security = security.trim().trim_matches('-').trim().to_string();
        let network = Network {
            ssid: ssid.clone(),
            signal: signal.parse().unwrap_or(0),
            secure: !security.is_empty(),
            supported: supported(&security),
            saved: saved.contains_key(ssid),
            in_use: in_use == "*",
            security,
        };
        let keep = by_name
            .get(ssid)
            .is_none_or(|old| !old.in_use && (network.in_use || network.signal > old.signal));
        if keep {
            by_name.insert(ssid.clone(), network);
        }
    }
    let mut networks: Vec<Network> = by_name.into_values().collect();
    networks.sort_by(|a, b| {
        b.in_use
            .cmp(&a.in_use)
            .then(b.signal.cmp(&a.signal))
            .then(a.ssid.cmp(&b.ssid))
    });
    networks
}

/// Open, or a password network (WPA1-3). Not WEP, nor enterprise (802.1X).
fn supported(security: &str) -> bool {
    security.is_empty() || (security.contains("WPA") && !security.contains("802.1X"))
}

/// How NetworkManager should log in: WPA3 only takes SAE; anything with WPA1/2 takes a PSK.
fn key_mgmt(security: &str) -> &'static str {
    if security.contains("WPA3") && !security.contains("WPA2") && !security.contains("WPA1") {
        "sae"
    } else {
        "wpa-psk"
    }
}

/// One line of nmcli's terse output (`-t`): fields split at ':', where `\:` is a colon in a
/// field and `\\` a backslash (network names can have both).
pub(crate) fn terse_fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let (Some(next), Some(field)) = (chars.next(), fields.last_mut()) {
                    field.push(next);
                }
            }
            ':' => fields.push(String::new()),
            c => {
                if let Some(field) = fields.last_mut() {
                    field.push(c);
                }
            }
        }
    }
    fields
}

/// NetworkManager's message, for a sailor.
fn in_plain_words(message: &str) -> String {
    let m = message.to_lowercase();
    let words = if m.contains("secrets were required") {
        "The password wasn't accepted. Check it and try again."
    } else if m.contains("no network with ssid") || m.contains("could not be found") {
        "That network isn't in range any more."
    } else if m.contains("took too long") || m.contains("supplicant") {
        // NetworkManager: "802.1X supplicant took too long to authenticate", also for an open
        // network that won't let the plotter on.
        "It didn't let this plotter join in time. Move closer to it, or try again."
    } else if m.contains("timeout") || m.contains("timed out") {
        "The network didn't answer. Move closer to it, or try again."
    } else if m.contains("not authorized") || m.contains("insufficient privileges") {
        "This device doesn't let the app change Wi-Fi."
    } else if m.contains("not running") {
        "Wi-Fi isn't running on this device."
    } else {
        "Couldn't connect."
    };
    words.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_fields_keep_escaped_colons_and_backslashes() {
        assert_eq!(
            terse_fields("*:Fish&Chips:100:WPA2"),
            ["*", "Fish&Chips", "100", "WPA2"]
        );
        assert_eq!(
            terse_fields(r" :My\:Boat:85:WPA1 WPA2"),
            [" ", "My:Boat", "85", "WPA1 WPA2"]
        );
        assert_eq!(terse_fields(r"a\\b:"), [r"a\b", ""]);
        // A dangling backslash or empty line doesn't panic.
        assert_eq!(terse_fields("x\\"), ["x"]);
        assert_eq!(terse_fields(""), [""]);
    }

    #[test]
    fn the_wifi_device_is_not_wifi_direct() {
        let devices = "eth0:ethernet:connected\np2p0:wifi:unmanaged\np2p-dev-wlan0:wifi-p2p:disconnected\nwlan0:wifi:disconnected\n";
        assert_eq!(wifi_device(devices).as_deref(), Some("wlan0"));
        assert_eq!(wifi_device("eth0:ethernet:connected\n"), None);
    }

    #[test]
    fn networks_one_per_name_strongest_first() {
        let list = "\
 :a1b2c3:87:WPA3
 :Fish&Chips:100:WPA2
 :Fish&Chips:79:WPA2
 ::100:
 :Cafe:40:
*:Home:60:WPA2 WPA3
 :Old:90:WEP
 :Office:70:WPA2 802.1X
";
        let saved = BTreeMap::from([("Home".to_string(), vec!["Home".to_string()])]);
        let n = networks(list, &saved);
        let names: Vec<&str> = n.iter().map(|n| n.ssid.as_str()).collect();
        // In use first, then by signal; the hidden one left out; Fish&Chips once (the 100).
        assert_eq!(
            names,
            ["Home", "Fish&Chips", "Old", "a1b2c3", "Office", "Cafe"]
        );
        let home = &n[0];
        assert!(home.in_use && home.saved && home.secure && home.supported);
        assert_eq!(n[1].signal, 100);
        let cafe = n.iter().find(|n| n.ssid == "Cafe").unwrap();
        assert!(!cafe.secure && cafe.supported && cafe.security.is_empty());
        assert!(!n.iter().find(|n| n.ssid == "Old").unwrap().supported);
        assert!(!n.iter().find(|n| n.ssid == "Office").unwrap().supported);
    }

    #[test]
    fn logging_in_by_the_networks_security() {
        assert_eq!(key_mgmt("WPA3"), "sae");
        assert_eq!(key_mgmt("WPA2 WPA3"), "wpa-psk");
        assert_eq!(key_mgmt("WPA1 WPA2"), "wpa-psk");
    }

    #[test]
    fn passwords_are_checked_and_never_printed() {
        let ok = Secret("correct horse".into());
        assert!(check_password(&ok).is_ok());
        assert!(check_password(&Secret("short".into())).is_err());
        // 64 characters is only a hex key, not a password.
        assert!(check_password(&Secret("z".repeat(64))).is_err());
        assert!(check_password(&Secret("ab".repeat(32))).is_ok()); // a 64-digit hex key
        assert!(check_password(&Secret("line\nbreak!".into())).is_err());
        assert_eq!(format!("{ok:?}"), "Secret(***)");
        let command: crate::Command = serde_json::from_str(
            r#"{"cmd":"wifi_connect","ssid":"Home","password":"correct horse"}"#,
        )
        .unwrap();
        assert!(!format!("{command:?}").contains("horse"));
    }

    #[test]
    fn the_password_file_is_private_and_removed() {
        let mut seen = None;
        let r: Result<(), Failure> = with_password_file(&Secret("correct horse".into()), |path| {
            let text = std::fs::read_to_string(path).unwrap();
            assert_eq!(text, "802-11-wireless-security.psk:correct horse\n");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(path).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600);
            }
            seen = Some(path.to_string());
            Ok(())
        });
        assert!(r.is_ok());
        assert!(!std::path::Path::new(&seen.unwrap()).exists());
    }

    #[test]
    fn messages_in_plain_words() {
        assert_eq!(
            in_plain_words(
                "Error: Connection activation failed: Secrets were required, but not provided."
            ),
            "The password wasn't accepted. Check it and try again."
        );
        assert_eq!(
            in_plain_words("Error: No network with SSID 'Gone' found."),
            "That network isn't in range any more."
        );
        assert_eq!(in_plain_words("Error: something new"), "Couldn't connect.");
        // An open hotspot that wouldn't take the plotter (not a password matter).
        let slow = in_plain_words(
            "Error: Connection activation failed: 802.1X supplicant took too long to authenticate.",
        );
        assert!(
            slow.starts_with("It didn't let this plotter join"),
            "{slow}"
        );
        // The network is named: Wi-Fi may be back on another one.
        assert_eq!(
            couldnt_join("Marina Guest", &slow),
            format!("Couldn't join “Marina Guest”. {slow}")
        );
        assert_eq!(
            couldnt_join("Cafe", "Couldn't connect."),
            "Couldn't join “Cafe”."
        );
    }
}
