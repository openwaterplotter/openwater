//! Which Wi-Fi this device is on, and whether it's the boat's (ADR-0008 §3, FR-DAT-013).
//!
//! NMEA 0183 has no authentication, so network connections (TCP, UDP broadcast) are opened
//! only on the boat's own Wi-Fi, recognised by its name (the setting
//! "connections.boat_wifi"), and closed on any other. A device on no Wi-Fi at all (a cable to
//! the boat's router, or offline) is trusted, but not an Android device with only mobile data
//! or nothing: boat data never goes over it (see `boat_net`, which also keeps the connections
//! themselves off it). Connections to this computer itself (`localhost`, e.g. AIS-catcher
//! beside the app) never leave it and are always allowed.
//!
//! This keeps our parsers out of reach of a marina's or a café's network, and stops another
//! boat's broadcast being taken for ours. It doesn't stop someone on the boat's own network,
//! or a fake network with the same name (docs/adr/0008-boat-data.md says so).
//!
//! The name is read every few seconds: `netsh` on Windows, NetworkManager (`nmcli`) on Linux,
//! off the core's thread (they take tens of milliseconds).

// On Android the app reads the Wi-Fi (see `watch`): the tools and their parsers go unused there.
#![cfg_attr(target_os = "android", allow(dead_code, unused_imports))]

use std::net::IpAddr;
use std::process::Command;
use std::time::Duration;

use serde::Serialize;

use crate::{SharedState, lock};

const LOOK_EVERY: Duration = Duration::from_secs(3);

/// The Wi-Fi networks this device is joined to now, by name; empty when on none. Usually one;
/// a device with two Wi-Fi adapters can be on two.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct OnWifi {
    pub ssids: Vec<String>,
    /// On neither Wi-Fi nor a cable (Android): mobile data only, or no network. Nothing there is
    /// the boat's.
    pub no_local: bool,
}

/// Network connections may be open: on a cable and no Wi-Fi, or only on the boat's.
pub fn trusted(on: &OnWifi, boat_wifi: &str) -> bool {
    !on.no_local
        && on
            .ssids
            .iter()
            .all(|s| !boat_wifi.is_empty() && s == boat_wifi)
}

/// A host on this computer: the connection never leaves it, whatever the network.
pub fn is_this_computer(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Keep `shared.on_wifi` up to date. Until the first look, and whenever a look can't tell, it's
/// `None`, and network connections wait: not knowing never opens them. On Android the app tells the core instead (`DeviceWifi`): it has neither
/// tool, and only the app may ask the system.
#[cfg(target_os = "android")]
pub async fn watch(_shared: SharedState) {}

#[cfg(not(target_os = "android"))]
pub async fn watch(shared: SharedState) {
    loop {
        if let Ok(on) = tokio::task::spawn_blocking(look).await {
            lock(&shared).on_wifi = on;
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// The Wi-Fi now; `None` when it can't be told.
#[cfg(windows)]
fn look() -> Option<OnWifi> {
    // Without this flag a console window would flash up every few seconds.
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = Command::new("netsh")
        .args(["wlan", "show", "interfaces"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    // netsh not there to run: can't tell. It runs but fails without a Wi-Fi adapter (the WLAN
    // service isn't running): not on Wi-Fi.
    let out = out.ok()?;
    Some(OnWifi {
        ssids: netsh_ssids(&String::from_utf8_lossy(&out.stdout)),
        no_local: false,
    })
}

/// The Wi-Fi now; `None` when it can't be told.
#[cfg(all(not(windows), not(target_os = "android")))]
fn look() -> Option<OnWifi> {
    // NetworkManager (the Pi, the F10R, Linux desktops): the networks marked in use.
    let nm = Command::new("nmcli")
        .args([
            "-t",
            "-f",
            "ACTIVE,SSID",
            "device",
            "wifi",
            "list",
            "--rescan",
            "no",
        ])
        .env("LC_ALL", "C")
        .output();
    if let Ok(out) = nm
        && out.status.success()
    {
        return Some(OnWifi {
            ssids: nmcli_ssids(&String::from_utf8_lossy(&out.stdout)),
            no_local: false,
        });
    }
    // Without NetworkManager: wireless-tools, if there.
    let iwgetid = Command::new("iwgetid").arg("-r").output().ok();
    if let Some(o) = iwgetid.filter(|o| o.status.success()) {
        let name = String::from_utf8_lossy(&o.stdout).trim().to_string();
        return Some(OnWifi {
            ssids: if name.is_empty() {
                Vec::new()
            } else {
                vec![name]
            },
            no_local: false,
        });
    }
    // Neither tool could say: on no Wi-Fi only if no wireless interface is up.
    (!wireless_up()).then(OnWifi::default)
}

/// A wireless interface that is up (Linux: /sys/class/net/<if>/wireless, operstate "up").
#[cfg(all(not(windows), not(target_os = "android")))]
fn wireless_up() -> bool {
    std::fs::read_dir("/sys/class/net").is_ok_and(|interfaces| {
        interfaces.flatten().any(|i| {
            let dir = i.path();
            dir.join("wireless").exists()
                && std::fs::read_to_string(dir.join("operstate")).is_ok_and(|s| s.trim() == "up")
        })
    })
}

/// The joined networks in `netsh wlan show interfaces`: one "SSID : name" line per connected
/// adapter. The labels are the same in every Windows language; "BSSID" (the access point's
/// address) is a different label.
#[cfg_attr(not(windows), allow(dead_code))]
fn netsh_ssids(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let (label, value) = line.split_once(':')?;
            (label.trim() == "SSID").then(|| value.trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// The networks in use in `nmcli -t -f ACTIVE,SSID device wifi list`: "yes:name" lines.
#[cfg_attr(windows, allow(dead_code))]
fn nmcli_ssids(text: &str) -> Vec<String> {
    let mut ssids: Vec<String> = text
        .lines()
        .filter_map(|line| match crate::wifi::terse_fields(line).as_slice() {
            [active, ssid] if active == "yes" && !ssid.is_empty() => Some(ssid.clone()),
            _ => None,
        })
        .collect();
    ssids.dedup();
    ssids
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(ssids: &[&str]) -> OnWifi {
        OnWifi {
            ssids: ssids.iter().map(ToString::to_string).collect(),
            no_local: false,
        }
    }

    #[test]
    fn mobile_data_is_never_trusted() {
        let phone = OnWifi {
            ssids: Vec::new(),
            no_local: true,
        };
        assert!(!trusted(&phone, ""));
        assert!(!trusted(&phone, "Seabird"));
    }

    #[test]
    fn only_the_boats_wifi_or_none_is_trusted() {
        assert!(trusted(&on(&[]), ""), "a cable, or offline");
        assert!(trusted(&on(&[]), "Seabird"));
        assert!(trusted(&on(&["Seabird"]), "Seabird"));
        assert!(!trusted(&on(&["Marina Guest"]), "Seabird"));
        assert!(!trusted(&on(&["Seabird"]), ""), "not set yet");
        // Names are exact: another network called "seabird" isn't the boat's.
        assert!(!trusted(&on(&["seabird"]), "Seabird"));
        // On two networks at once: both must be the boat's.
        assert!(!trusted(&on(&["Seabird", "Marina Guest"]), "Seabird"));
    }

    #[test]
    fn this_computer() {
        for host in ["localhost", "LocalHost", "127.0.0.1", "127.0.0.53", "::1"] {
            assert!(is_this_computer(host), "{host}");
        }
        for host in [
            "192.168.4.1",
            "mux.local",
            "localhost.example.com",
            "",
            "::",
        ] {
            assert!(!is_this_computer(host), "{host}");
        }
    }

    #[test]
    fn reads_netsh() {
        let text = "\r\nThere is 1 interface on the system: \r\n\r\n    Name                   : Wi-Fi\r\n    \
                    State                  : connected\r\n    SSID                   : Seabird: guest\r\n    \
                    BSSID                  : aa:bb:cc:dd:ee:ff\r\n    Network type           : Infrastructure\r\n";
        assert_eq!(netsh_ssids(text), ["Seabird: guest"]);
        // Not connected: no SSID line.
        let text =
            "    Name                   : Wi-Fi\r\n    State                  : disconnected\r\n";
        assert!(netsh_ssids(text).is_empty());
        // No Wi-Fi adapter at all.
        assert!(
            netsh_ssids("The Wireless AutoConfig Service (wlansvc) is not running.").is_empty()
        );
    }

    #[test]
    fn reads_nmcli() {
        let text = "no:Marina Guest\nyes:Seabird\\: guest\nno:\nyes:Seabird\\: guest\n";
        assert_eq!(nmcli_ssids(text), ["Seabird: guest"]);
        assert!(nmcli_ssids("no:Marina Guest\n").is_empty());
    }
}
