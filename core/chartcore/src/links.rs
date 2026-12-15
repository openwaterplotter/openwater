//! The list of connections (ADR-0008 §2, setting "connections.list"): what the boat's data
//! comes from, in priority order. For each kind of data, the highest connection sending it is
//! used (the vessel store's rule, by each connection's [`Source`] rank).
//!
//! The user adds the boat network's connections (an NMEA 0183 or NMEA 2000 gateway over TCP,
//! or its broadcast over UDP, or a Signal K server, FR-DAT-002, FR-DAT-003);
//! the USB GPS and gpsd are found by themselves, and are in the list only as places in the
//! order. The `--nmea` test connection comes first, outside the list.
//!
//! [`run`] keeps the running connections in step with the list and with the Wi-Fi: a network
//! connection is open only on the boat's Wi-Fi ([`crate::boat_wifi`]); elsewhere it waits.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use vessel::Source;

use crate::connection::{self, ConnectionStatus, Kind, Status};
use crate::{Shared, SharedState, boat_wifi, lock, user_settings};
use settings::connection::{Broadcast, Connection, Gateway, Server, UsbDevice};
use settings::keys;

const LIST: &str = keys::CONNECTIONS_LIST;
/// The ids of what isn't a list entry of its own.
pub const MANUAL: &str = "manual";
pub const USB_GPS: &str = "usb_gps";
/// The device's own GPS (Android's; FR-GPS-001): its NMEA, handed over by the app
/// (`device_nmea`).
pub const DEVICE_GPS: &str = "device_gps";
pub const GPSD: &str = "gpsd";
/// The most USB devices remembered (each with its own entry); past this, one not plugged in
/// is forgotten to make room.
const MAX_USB_DEVICES: usize = 6;
/// The longest connection list: more than a boat has, and it keeps each pass over the list
/// (on the 500 ms timer) small.
const MAX_CONNECTIONS: usize = 16;

/// One entry of the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// A gateway taking connections. `n2k`: an NMEA 2000 gateway ("nmea2000_tcp"), else NMEA
    /// 0183 ("nmea0183_tcp"). Either reads both (`connection::handle_line`); the kind is what
    /// the user said it is, for its name and usual port.
    Tcp {
        id: String,
        name: String,
        host: String,
        port: u16,
        on: bool,
        n2k: bool,
    },
    /// A gateway's broadcast ("nmea0183_udp", "nmea2000_udp").
    Udp {
        id: String,
        name: String,
        port: u16,
        on: bool,
        n2k: bool,
    },
    /// A Signal K server (`signalk.rs`). The entry keeps the "client_id" we ask as; the token
    /// the server gives once its admin approves us is filed under it in tokens.rs.
    SignalK {
        id: String,
        name: String,
        host: String,
        port: u16,
        on: bool,
    },
    /// The USB place: where a USB device seen for the first time goes, and its switch says
    /// whether new ones are used ("connections.usb_gps").
    UsbGps,
    /// A USB GPS or AIS receiver seen before ("usb_device"): a card of its own, with its own
    /// switch and place, shown while it's plugged in. Known by what it is (`device`: USB
    /// vendor, product and serial number, usb_gps::identity), not by its port.
    UsbDevice {
        id: String,
        device: String,
        on: bool,
    },
    Gpsd,
    DeviceGps,
    /// A kind from a newer version: kept in its place, not run.
    Other,
}

impl Entry {
    /// The entry in `v`, as the settings crate reads it ([`Connection`]). The list
    /// is checked before it's saved, so one that doesn't read only means a newer version's.
    pub fn from_value(v: &Value) -> Entry {
        match Connection::read(v) {
            Some(Connection::Nmea0183Tcp(g)) => Entry::tcp(g, false),
            Some(Connection::Nmea2000Tcp(g)) => Entry::tcp(g, true),
            Some(Connection::Nmea0183Udp(b)) => Entry::udp(b, false),
            Some(Connection::Nmea2000Udp(b)) => Entry::udp(b, true),
            Some(Connection::SignalK(c)) => Entry::SignalK {
                id: c.id,
                name: c.name,
                host: c.host.trim().to_string(),
                port: c.port,
                on: c.on,
            },
            Some(Connection::UsbGps) => Entry::UsbGps,
            Some(Connection::UsbDevice(u)) => Entry::UsbDevice {
                id: u.id,
                device: u.device,
                on: u.on,
            },
            Some(Connection::Gpsd) => Entry::Gpsd,
            Some(Connection::DeviceGps) => Entry::DeviceGps,
            Some(Connection::Other) | None => Entry::Other,
        }
    }

    fn tcp(g: Gateway, n2k: bool) -> Entry {
        Entry::Tcp {
            id: g.id,
            name: g.name,
            host: g.host.trim().to_string(),
            port: g.port,
            on: g.on,
            n2k,
        }
    }

    fn udp(b: Broadcast, n2k: bool) -> Entry {
        Entry::Udp {
            id: b.id,
            name: b.name,
            port: b.port,
            on: b.on,
            n2k,
        }
    }

    pub fn id(&self) -> Option<&str> {
        match self {
            Entry::Tcp { id, .. }
            | Entry::Udp { id, .. }
            | Entry::SignalK { id, .. }
            | Entry::UsbDevice { id, .. } => Some(id),
            Entry::UsbGps => Some(USB_GPS),
            Entry::Gpsd => Some(GPSD),
            Entry::DeviceGps => Some(DEVICE_GPS),
            Entry::Other => None,
        }
    }

    /// A connection over the network (not this device's own GPS).
    fn is_network(&self) -> bool {
        matches!(
            self,
            Entry::Tcp { .. } | Entry::Udp { .. } | Entry::SignalK { .. } | Entry::Other
        )
    }

    /// In plain words, for the connections page and the status on the chart.
    fn label(&self) -> String {
        match self {
            Entry::Tcp { name, .. } | Entry::Udp { name, .. } | Entry::SignalK { name, .. }
                if !name.trim().is_empty() =>
            {
                name.trim().to_string()
            }
            Entry::SignalK { .. } => "Signal K server".to_string(),
            // The protocol, as on the gear, on this computer too; where it is and TCP or
            // broadcast are in the card's words below.
            Entry::Tcp { n2k: true, .. } | Entry::Udp { n2k: true, .. } => {
                "NMEA 2000 gateway".to_string()
            }
            Entry::Tcp { .. } | Entry::Udp { .. } => "NMEA 0183 gateway".to_string(),
            // Until one is plugged in; then the device's own name, by what it sends (usb_gps.rs).
            Entry::UsbGps | Entry::UsbDevice { .. } => "USB GPS or AIS receiver".to_string(),
            Entry::Gpsd => "gpsd".to_string(),
            Entry::DeviceGps => "This device's GPS".to_string(),
            Entry::Other => String::new(),
        }
    }
}

/// What connection `id` is called once it turns out to send NMEA 2000: an NMEA 0183 gateway the
/// user hasn't named is said as it is; `None` keeps the label it has.
pub(crate) fn n2k_label(s: &Shared, id: &str) -> Option<String> {
    let mut entry = list(s)
        .iter()
        .map(Entry::from_value)
        .find(|e| e.id() == Some(id))?;
    match &mut entry {
        Entry::Tcp { name, n2k, .. } | Entry::Udp { name, n2k, .. }
            if !*n2k && name.trim().is_empty() =>
        {
            *n2k = true;
        }
        _ => return None,
    }
    Some(entry.label())
}

/// The list as stored, with the USB GPS and gpsd added at the end if it lacks them, and on
/// Android the device's own GPS after them (the boat's instruments come first).
pub fn list(s: &Shared) -> Vec<Value> {
    let mut list = s
        .settings
        .view
        .values
        .get(LIST)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let device = cfg!(target_os = "android").then_some((DEVICE_GPS, Connection::DeviceGps));
    for (id, entry) in [
        Some((USB_GPS, Connection::UsbGps)),
        Some((GPSD, Connection::Gpsd)),
        device,
    ]
    .into_iter()
    .flatten()
    {
        if !list.iter().any(|v| Entry::from_value(v).id() == Some(id)) {
            list.push(entry.to_value());
        }
    }
    list
}

/// A USB device's connection (one of several the USB place can have).
pub fn is_usb_device(id: &str) -> bool {
    id.strip_prefix(USB_GPS)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Where `id` stands: the test connection first (0), then the list in order; 255 if not in
/// it.
fn rank(list: &[Value], id: &str) -> u8 {
    if id == MANUAL {
        return 0;
    }
    // Every USB device ("usb_gps/COM4", usb_gps.rs) takes the USB place.
    let id = if is_usb_device(id) { USB_GPS } else { id };
    list.iter()
        .position(|v| Entry::from_value(v).id() == Some(id))
        .and_then(|i| u8::try_from(i + 1).ok())
        .unwrap_or(u8::MAX)
}

/// The vessel store's [`Source`] for `id`: a number of its own for this run, and its rank.
pub fn source(s: &mut Shared, id: &str) -> Source {
    let next = u8::try_from(s.source_ids.len() + 1).unwrap_or(u8::MAX);
    let number = *s.source_ids.entry(id.to_string()).or_insert(next);
    Source {
        id: number,
        rank: rank(&list(s), id),
    }
}

/// This device's own GPS is on (the setting "connections.device_gps"; on unless turned off).
pub fn device_gps_on(s: &Shared) -> bool {
    keys::yes(&s.settings.view.values, keys::CONNECTIONS_DEVICE_GPS)
}

/// gpsd is read (the setting "connections.gpsd"; on unless turned off). Off, the core still
/// asks gpsd which devices it has, to leave them alone (usb_gps.rs).
pub fn gpsd_on(s: &Shared) -> bool {
    keys::yes(&s.settings.view.values, keys::CONNECTIONS_GPSD)
}

/// Entry `id` is on.
pub fn entry_on(s: &Shared, id: &str) -> bool {
    list(s)
        .iter()
        .find(|v| Entry::from_value(v).id() == Some(id))
        .is_some_and(|v| v.get("on").and_then(Value::as_bool).unwrap_or(true))
}

/// Why a USB device is plugged in but not being read, for its card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbPresent {
    /// Turned off.
    Off,
    /// gpsd has it (FR-GPS-008): two programs reading one port each get only part of it.
    Gpsd,
}

/// The entry of the USB device `device` (usb_gps::identity), if it has been seen before: its
/// id and whether it's on.
pub fn usb_entry(s: &Shared, device: &str) -> Option<(String, bool)> {
    list(s).iter().find_map(|v| match Entry::from_value(v) {
        Entry::UsbDevice { id, device: d, on } if d == device => Some((id, on)),
        _ => None,
    })
}

/// Remember a USB device seen for the first time: an entry of its own, where the USB place is
/// (just above it), on unless new devices are turned off. Its id, or `None` if the list has
/// no room (it's then read under the USB place, as before).
pub fn remember_usb(shared: &SharedState, device: &str, name: &str) -> Option<String> {
    let mut list = {
        let s = lock(shared);
        if let Some((id, _)) = usb_entry(&s, device) {
            return Some(id);
        }
        let mut list = list(&s);
        // Too many remembered: forget one that isn't plugged in now.
        let usb: Vec<usize> = list
            .iter()
            .enumerate()
            .filter(|(_, v)| matches!(Entry::from_value(v), Entry::UsbDevice { .. }))
            .map(|(i, _)| i)
            .collect();
        if usb.len() >= MAX_USB_DEVICES {
            let gone = usb.into_iter().find(|&i| {
                list.get(i).is_some_and(|v| {
                    Entry::from_value(v).id().is_some_and(|id| {
                        !s.usb_present.contains_key(id) && !s.connections.contains_key(id)
                    })
                })
            });
            if let Some(i) = gone {
                list.remove(i);
            }
        }
        list
    };
    if list.len() >= MAX_CONNECTIONS {
        return None;
    }
    let id = (1..)
        .map(|n| format!("usb{n}"))
        .find(|id| !list.iter().any(|v| Entry::from_value(v).id() == Some(id)))?;
    let on = keys::yes(
        &lock(shared).settings.view.values,
        keys::CONNECTIONS_USB_GPS,
    );
    let at = list
        .iter()
        .position(|v| Entry::from_value(v).id() == Some(USB_GPS))
        .unwrap_or(list.len());
    let name: String = name.chars().take(40).collect();
    list.insert(
        at,
        Connection::UsbDevice(UsbDevice {
            id: id.clone(),
            device: device.to_string(),
            name,
            on,
        })
        .to_value(),
    );
    user_settings::set(shared, LIST, Value::Array(list));
    Some(id)
}

/// The list for the connections page: each entry with its id, and the USB GPS's on/off (a
/// setting of this screen's: the GPS is plugged into it).
pub fn view(s: &Shared) -> Vec<Value> {
    let usb_on = keys::yes(&s.settings.view.values, keys::CONNECTIONS_USB_GPS);
    let device_on = device_gps_on(s);
    list(s)
        .into_iter()
        .filter_map(|mut v| {
            let entry = Entry::from_value(&v);
            let id = entry.id()?.to_string();
            let object = v.as_object_mut()?;
            object.insert("id".into(), json!(id));
            // Added as an NMEA 0183 gateway, it sends NMEA 2000: said as it is.
            let label = match (&entry, s.connections.get(&id)) {
                (Entry::Tcp { name, .. } | Entry::Udp { name, .. }, Some(c))
                    if c.nmea2000 && name.trim().is_empty() =>
                {
                    "NMEA 2000 gateway".to_string()
                }
                _ => entry.label(),
            };
            object.insert("label".into(), json!(label));
            // The Signal K token is a secret, kept apart (tokens.rs): the screen only needs to
            // know there is one.
            let device = object.remove("client_id");
            let device = device.as_ref().and_then(Value::as_str);
            if device.is_some_and(|d| s.tokens.get(d).is_some()) {
                object.insert("approved".into(), json!(true));
            }
            // How the server lists it (its Identifier, Client ID), to tell connections apart.
            if let Some(d) = device {
                object.insert("device_code".into(), json!(crate::signalk::short_id(d)));
            }
            match entry {
                Entry::UsbGps => {
                    object.insert("on".into(), json!(usb_on));
                }
                Entry::DeviceGps => {
                    object.insert("on".into(), json!(device_on));
                }
                // gpsd only shows while it's running; the switch says whether it's read.
                Entry::Gpsd => {
                    object.insert("on".into(), json!(gpsd_on(s)));
                    object.insert("present".into(), json!(s.gpsd.running));
                }
                // A device's card only shows while it's plugged in; off, or left to gpsd, it
                // isn't read, so this says it's there (usb_gps.rs).
                Entry::UsbDevice { on, .. } => {
                    object.insert("on".into(), json!(on));
                    if let Some(why) = s.usb_present.get(&id) {
                        object.insert("present".into(), json!(true));
                        if *why == UsbPresent::Gpsd {
                            object.insert("used_by_gpsd".into(), json!(true));
                        }
                    }
                }
                Entry::Tcp { on, .. } | Entry::Udp { on, .. } | Entry::SignalK { on, .. } => {
                    object.insert("on".into(), json!(on));
                }
                Entry::Other => {}
            }
            Some(v)
        })
        .collect()
}

// ---- Changes from the connections page ----

/// What a shell can change.
pub enum Change {
    /// A new network connection: a gateway over TCP with `host`, or its UDP broadcast
    /// without; or a Signal K server (with `host`).
    Add {
        host: Option<String>,
        port: u16,
        name: String,
        kind: AddKind,
    },
    Set {
        id: String,
        on: Option<bool>,
        host: Option<String>,
        port: Option<u16>,
        name: Option<String>,
    },
    /// Up (-1) or down (+1) the list.
    Move {
        id: String,
        by: i32,
    },
    Remove {
        id: String,
    },
}

/// What a new connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddKind {
    Nmea0183,
    Nmea2000,
    SignalK,
}

impl AddKind {
    /// From the command's "kind": "signalk", "nmea2000", else NMEA 0183.
    pub fn from_name(name: Option<&str>) -> AddKind {
        match name {
            Some("signalk") => AddKind::SignalK,
            Some("nmea2000") => AddKind::Nmea2000,
            _ => AddKind::Nmea0183,
        }
    }
}

pub fn change(shared: &SharedState, change: Change) {
    let list = {
        let mut s = lock(shared);
        let mut list = list(&s);
        // The USB GPS and this device's GPS are switched by settings of this screen's own.
        let own = match &change {
            Change::Set {
                id, on: Some(on), ..
            } if id == USB_GPS => Some((keys::CONNECTIONS_USB_GPS, *on)),
            Change::Set {
                id, on: Some(on), ..
            } if id == DEVICE_GPS => Some((keys::CONNECTIONS_DEVICE_GPS, *on)),
            Change::Set {
                id, on: Some(on), ..
            } if id == GPSD => Some((keys::CONNECTIONS_GPSD, *on)),
            _ => None,
        };
        if let Some((key, on)) = own {
            // Off: no longer listed as receiving (its position goes stale as any would).
            if key == keys::CONNECTIONS_DEVICE_GPS && !on {
                s.connections.remove(DEVICE_GPS);
            }
            drop(s);
            user_settings::set(shared, key, json!(on));
            return;
        }
        if let Err(words) = edit(&mut list, change) {
            s.settings.view.last_error = Some(words);
            return;
        }
        // A connection removed takes its Signal K token with it.
        s.tokens.keep_only(&devices(&list));
        list
    };
    user_settings::set(shared, LIST, Value::Array(list));
}

/// The Signal K device ids (`client_id`) in `list`.
fn devices(list: &[Value]) -> Vec<String> {
    list.iter()
        .filter_map(|v| v.get("client_id")?.as_str().map(String::from))
        .collect()
}

/// Signal K tokens out of the settings, into their own file (tokens.rs; NFR-SEC-003): those
/// saved by earlier versions move, and tokens of connections no longer there are forgotten.
/// Run once the settings are open.
pub fn tidy_tokens(shared: &SharedState) {
    let mut list = list(&lock(shared));
    let mut moved = false;
    {
        let mut s = lock(shared);
        for o in list.iter_mut().filter_map(Value::as_object_mut) {
            let Some(token) = o.remove("token") else {
                continue;
            };
            moved = true;
            // Filed under its device id; without one (never saved so), it asks again.
            if let (Some(device), Some(token)) =
                (o.get("client_id").and_then(Value::as_str), token.as_str())
            {
                s.tokens.set(device, Some(token));
            }
        }
        s.tokens.keep_only(&devices(&list));
    }
    if moved {
        user_settings::set(shared, LIST, Value::Array(list));
    }
}

/// The Signal K token of connection `id`, if it has been let in.
pub fn token(s: &Shared, id: &str) -> Option<String> {
    let device = entry_text(s, id, "client_id")?;
    s.tokens.get(&device).map(String::from)
}

/// Keep (or, with `None`, forget) the Signal K token of connection `id`.
pub fn set_token(shared: &SharedState, id: &str, token: Option<&str>) {
    let mut s = lock(shared);
    if let Some(device) = entry_text(&s, id, "client_id") {
        s.tokens.set(&device, token);
    }
}

/// Make the Wi-Fi this device is on now the boat's (ADR-0008 §3: asked once, or from the
/// connections page).
pub fn trust_current_wifi(shared: &SharedState) {
    let ssid = lock(shared)
        .on_wifi
        .as_ref()
        .and_then(|w| w.ssids.first().cloned());
    if let Some(ssid) = ssid {
        trust_wifi(shared, ssid);
    }
}

fn trust_wifi(shared: &SharedState, ssid: String) {
    user_settings::set(shared, keys::CONNECTIONS_BOAT_WIFI, json!(ssid));
    user_settings::set(shared, keys::CONNECTIONS_BOAT_WIFI_ASKED, json!(true));
}

/// Apply `change` to `list`; a reason in plain words if it can't be done.
/// New entries are built as a [`Connection`]; a change to one already there is made to its JSON
/// as stored, so fields a newer version wrote into it are kept.
fn edit(list: &mut Vec<Value>, change: Change) -> Result<(), String> {
    let find = |list: &[Value], id: &str| {
        list.iter()
            .position(|v| Entry::from_value(v).id() == Some(id))
            .ok_or_else(|| "That connection isn't there any more.".to_string())
    };
    match change {
        Change::Add {
            host,
            port,
            name,
            kind,
        } => {
            let signalk = kind == AddKind::SignalK;
            let host = host.map(|h| h.trim().to_string());
            if host.as_deref() == Some("") || (signalk && host.is_none()) {
                return Err("Type the address of the device sending the data.".to_string());
            }
            if list.len() >= MAX_CONNECTIONS {
                return Err("That's as many connections as there can be.".to_string());
            }
            let id = new_id(list);
            let n2k = kind == AddKind::Nmea2000;
            let name = name.trim().to_string();
            let entry = match host {
                Some(host) if signalk => Connection::SignalK(Server {
                    id,
                    host,
                    port,
                    name,
                    on: true,
                    token: None,
                    client_id: None,
                }),
                Some(host) => {
                    let g = Gateway {
                        id,
                        host,
                        port,
                        name,
                        on: true,
                    };
                    if n2k {
                        Connection::Nmea2000Tcp(g)
                    } else {
                        Connection::Nmea0183Tcp(g)
                    }
                }
                None => {
                    let b = Broadcast {
                        id,
                        port,
                        name,
                        on: true,
                    };
                    if n2k {
                        Connection::Nmea2000Udp(b)
                    } else {
                        Connection::Nmea0183Udp(b)
                    }
                }
            }
            .to_value();
            // After the other network connections: above the GPS, as by default (FR-GPS-010),
            // unless the user has moved those.
            let at = list
                .iter()
                .rposition(|v| Entry::from_value(v).is_network())
                .map_or(0, |i| i + 1);
            list.insert(at, entry);
        }
        Change::Set {
            id,
            on,
            host,
            port,
            name,
        } => {
            let i = find(list, &id)?;
            let Some(o) = list.get_mut(i).and_then(Value::as_object_mut) else {
                return Err("That connection can't be changed.".to_string());
            };
            if let Some(host) = host {
                if host.trim().is_empty() {
                    return Err("Type the address of the device sending the data.".to_string());
                }
                o.insert("host".into(), json!(host.trim()));
            }
            if let Some(port) = port {
                o.insert("port".into(), json!(port));
            }
            if let Some(name) = name {
                o.insert("name".into(), json!(name.trim()));
            }
            if let Some(on) = on {
                o.insert("on".into(), json!(on));
            }
        }
        Change::Move { id, by } => {
            let i = find(list, &id)?;
            let to = i
                .checked_add_signed(isize::try_from(by).unwrap_or(0))
                .filter(|&t| t < list.len())
                .ok_or_else(|| "It's already at the end.".to_string())?;
            let v = list.remove(i);
            list.insert(to, v);
        }
        Change::Remove { id } => {
            let i = find(list, &id)?;
            let found_by_itself = list.get(i).is_some_and(|v| {
                matches!(
                    Entry::from_value(v),
                    Entry::UsbGps | Entry::Gpsd | Entry::UsbDevice { .. }
                )
            });
            if found_by_itself {
                return Err("A GPS found by itself can't be removed; turn it off instead.".into());
            }
            list.remove(i);
        }
    }
    Ok(())
}

/// A text field of entry `id` as saved (a Signal K connection's "client_id").
pub fn entry_text(s: &Shared, id: &str, key: &str) -> Option<String> {
    list(s)
        .into_iter()
        .find(|v| Entry::from_value(v).id() == Some(id))?
        .get(key)?
        .as_str()
        .map(str::to_string)
}

/// Save (or, with `None`, drop) a text field of entry `id`. Nothing restarts: what a
/// connection runs as doesn't include these.
pub fn set_entry_text(shared: &SharedState, id: &str, key: &str, value: Option<&str>) {
    let mut list = list(&lock(shared));
    let Some(o) = list
        .iter_mut()
        .find(|v| Entry::from_value(v).id() == Some(id))
        .and_then(Value::as_object_mut)
    else {
        return;
    };
    let changed = match value {
        Some(v) => o.insert(key.into(), json!(v)) != Some(json!(v)),
        None => o.remove(key).is_some(),
    };
    if changed {
        user_settings::set(shared, LIST, Value::Array(list));
    }
}

/// An id no entry has: "c1", "c2", ...
fn new_id(list: &[Value]) -> String {
    (1..)
        .map(|n| format!("c{n}"))
        .find(|id| !list.iter().any(|v| Entry::from_value(v).id() == Some(id)))
        .unwrap_or_default()
}

// ---- Keeping the running connections in step ----

/// What a network entry runs as; a change of address or port restarts it.
#[derive(Debug, Clone, PartialEq)]
enum Spec {
    Tcp { host: String, port: u16 },
    Udp { port: u16 },
    SignalK { host: String, port: u16 },
}

/// Every half second: start what the list and the Wi-Fi allow, stop what they don't, and
/// keep every connection's rank in step with the list.
pub async fn run(shared: SharedState) {
    let mut running = Running::new();
    let mut every = crate::clock::every(Duration::from_millis(500));
    loop {
        every.tick().await;
        crate::run::survive(|| step(&shared, &mut running));
    }
}

/// Each network entry's task, by id, with what it was started as.
type Running = BTreeMap<String, (Spec, tokio::task::JoinHandle<()>)>;

fn step(shared: &SharedState, running: &mut Running) {
    let plan = plan(&lock(shared));
    // Stop what isn't wanted any more, or has changed.
    running.retain(|id, (spec, task)| {
        let keep = plan.run.get(id).is_some_and(|r| r.spec == *spec);
        if !keep {
            task.abort();
            lock(shared).connections.remove(id);
        }
        keep
    });
    {
        let mut s = lock(shared);
        // Entries turned off or removed lose their status; waiting ones show it.
        let list_ids: Vec<String> = list(&s)
            .iter()
            .filter_map(|v| match Entry::from_value(v) {
                e @ (Entry::Tcp { .. } | Entry::Udp { .. } | Entry::SignalK { .. }) => {
                    e.id().map(String::from)
                }
                _ => None,
            })
            .collect();
        for id in &list_ids {
            if !plan.run.contains_key(id) && !plan.wait.contains_key(id) {
                s.connections.remove(id);
            }
        }
        for (
            id,
            Wait {
                kind,
                label,
                address,
                why,
            },
        ) in &plan.wait
        {
            if s.connections
                .get(id)
                .is_none_or(|c| c.status != Status::Waiting)
            {
                let source = source(&mut s, id);
                let mut c =
                    ConnectionStatus::new(id, *kind, label.clone(), Some(address.clone()), source);
                c.status = Status::Waiting;
                c.last_error = Some(why.clone());
                s.connections.insert(id.clone(), c);
            } else if let Some(c) = s.connections.get_mut(id) {
                c.last_error = Some(why.clone());
            }
        }
        // Ranks follow the list (it may have been reordered).
        let ids: Vec<String> = s.connections.keys().cloned().collect();
        for id in ids {
            let src = source(&mut s, &id);
            if let Some(c) = s.connections.get_mut(&id) {
                c.source = src;
            }
        }
    }
    for (id, Run { spec, kind, label }) in plan.run {
        if running.contains_key(&id) {
            continue;
        }
        // A waiting status gives way to the running one.
        lock(shared).connections.remove(&id);
        let task = match &spec {
            Spec::Tcp { host, port } => tokio::spawn(connection::tcp(
                id.clone(),
                kind,
                label,
                host.clone(),
                *port,
                Arc::clone(shared),
            )),
            Spec::Udp { port } => tokio::spawn(connection::udp(
                id.clone(),
                label,
                *port,
                Arc::clone(shared),
            )),
            Spec::SignalK { host, port } => tokio::spawn(crate::signalk::run(
                id.clone(),
                label,
                host.clone(),
                *port,
                Arc::clone(shared),
            )),
        };
        running.insert(id, (spec, task));
    }
}

/// What should run, and what should wait for the boat's Wi-Fi, by connection id.
#[derive(Default)]
struct Plan {
    run: BTreeMap<String, Run>,
    wait: BTreeMap<String, Wait>,
}

/// A connection to open, with what its status shows.
struct Run {
    spec: Spec,
    kind: Kind,
    label: String,
}

/// A connection waiting for the boat's Wi-Fi.
struct Wait {
    kind: Kind,
    label: String,
    /// Where it would connect, as its status shows it.
    address: String,
    /// Why it waits, in plain words.
    why: String,
}

fn plan(s: &Shared) -> Plan {
    let mut plan = Plan::default();
    if !s.settings.view.ready {
        return plan;
    }
    let boat_wifi = keys::text(&s.settings.view.values, keys::CONNECTIONS_BOAT_WIFI);
    // Not known yet (the first look takes a moment): wait, rather than open and close.
    let trusted = s
        .on_wifi
        .as_ref()
        .map(|on| boat_wifi::trusted(on, boat_wifi));
    let why = match (&s.on_wifi, boat_wifi) {
        (None, _) => "Checking which network this is…".to_string(),
        (Some(_), "") => "Waiting to connect to your boat network".to_string(),
        (Some(_), boat) => format!("Waiting to connect to “{boat}”"),
    };
    for v in list(s) {
        let entry = Entry::from_value(&v);
        let label = entry.label();
        let (id, spec, kind, address, open) = match entry {
            Entry::Tcp {
                id,
                host,
                port,
                on: true,
                ..
            } => {
                let open = boat_wifi::is_this_computer(&host) || trusted == Some(true);
                let address = format!("tcp://{host}:{port}");
                (id, Spec::Tcp { host, port }, Kind::Network, address, open)
            }
            Entry::SignalK {
                id,
                host,
                port,
                on: true,
                ..
            } => {
                let open = boat_wifi::is_this_computer(&host) || trusted == Some(true);
                let address = format!("{host}:{port}");
                (
                    id,
                    Spec::SignalK { host, port },
                    Kind::SignalK,
                    address,
                    open,
                )
            }
            Entry::Udp {
                id, port, on: true, ..
            } => (
                id,
                Spec::Udp { port },
                Kind::Udp,
                format!("udp port {port}"),
                trusted == Some(true),
            ),
            _ => continue,
        };
        if open {
            plan.run.insert(id, Run { spec, kind, label });
        } else {
            plan.wait.insert(
                id,
                Wait {
                    kind,
                    label,
                    address,
                    why: why.clone(),
                },
            );
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_list() -> Vec<Value> {
        vec![json!({"type": "usb_gps"}), json!({"type": "gpsd"})]
    }

    fn ids(list: &[Value]) -> Vec<String> {
        list.iter()
            .filter_map(|v| Entry::from_value(v).id().map(String::from))
            .collect()
    }

    #[test]
    fn network_connections_go_above_the_gps() {
        let mut list = default_list();
        edit(
            &mut list,
            Change::Add {
                host: Some(" 192.168.4.1 ".into()),
                port: 10110,
                name: String::new(),
                kind: AddKind::Nmea0183,
            },
        )
        .unwrap();
        edit(
            &mut list,
            Change::Add {
                host: Some("localhost".into()),
                port: 10113,
                name: "AIS receiver".into(),
                kind: AddKind::Nmea0183,
            },
        )
        .unwrap();
        assert_eq!(ids(&list), ["c1", "c2", USB_GPS, GPSD]);
        assert_eq!(list[0]["host"], "192.168.4.1");
        assert_eq!(list[1]["name"], "AIS receiver");
        assert_eq!(rank(&list, "c2"), 2);
        assert_eq!(rank(&list, USB_GPS), 3);
        // Each USB device takes the USB place; nothing else that starts the same way does.
        assert_eq!(rank(&list, "usb_gps/COM4"), 3);
        assert_eq!(rank(&list, "usb_gps/dev/ttyUSB0"), 3);
        assert_eq!(rank(&list, "usb_gpsx"), u8::MAX);
        assert_eq!(rank(&list, MANUAL), 0);
        // Each one checks out with the settings' own rule.
        assert!(
            list.iter()
                .all(|v| settings::invalid_connection(v).is_none())
        );
    }

    #[test]
    fn moving_and_removing() {
        let mut list = default_list();
        let add = |list: &mut Vec<Value>| {
            edit(
                list,
                Change::Add {
                    host: None,
                    port: 10110,
                    name: String::new(),
                    kind: AddKind::Nmea0183,
                },
            )
        };
        add(&mut list).unwrap();
        // The USB GPS above the broadcast (the user can move them).
        edit(
            &mut list,
            Change::Move {
                id: USB_GPS.into(),
                by: -1,
            },
        )
        .unwrap();
        assert_eq!(ids(&list), [USB_GPS, "c1", GPSD]);
        assert!(
            edit(
                &mut list,
                Change::Move {
                    id: USB_GPS.into(),
                    by: -1
                }
            )
            .is_err()
        );
        // A new network connection goes after the last network one, not above the GPS the
        // user put first.
        add(&mut list).unwrap();
        assert_eq!(ids(&list), [USB_GPS, "c1", "c2", GPSD]);
        edit(&mut list, Change::Remove { id: "c1".into() }).unwrap();
        assert_eq!(ids(&list), [USB_GPS, "c2", GPSD]);
        assert!(edit(&mut list, Change::Remove { id: GPSD.into() }).is_err());
        assert!(edit(&mut list, Change::Remove { id: "c9".into() }).is_err());
    }

    #[test]
    fn an_nmea_2000_gateway() {
        let mut list = default_list();
        for host in [Some("192.168.4.1"), None] {
            edit(
                &mut list,
                Change::Add {
                    host: host.map(String::from),
                    port: 1457,
                    name: String::new(),
                    kind: AddKind::Nmea2000,
                },
            )
            .unwrap();
        }
        assert_eq!(list[0]["type"], "nmea2000_tcp");
        assert_eq!(list[1]["type"], "nmea2000_udp");
        assert_eq!(Entry::from_value(&list[0]).label(), "NMEA 2000 gateway");
        assert!(matches!(
            Entry::from_value(&list[1]),
            Entry::Udp {
                port: 1457,
                n2k: true,
                ..
            }
        ));
        assert!(
            list.iter()
                .all(|v| settings::invalid_connection(v).is_none())
        );
    }

    #[test]
    fn changes_are_checked() {
        let mut list = default_list();
        assert!(
            edit(
                &mut list,
                Change::Add {
                    host: Some("  ".into()),
                    port: 10110,
                    name: String::new(),
                    kind: AddKind::Nmea0183,
                }
            )
            .is_err()
        );
        edit(
            &mut list,
            Change::Add {
                host: Some("mux".into()),
                port: 10110,
                name: String::new(),
                kind: AddKind::Nmea0183,
            },
        )
        .unwrap();
        edit(
            &mut list,
            Change::Set {
                id: "c1".into(),
                on: Some(false),
                host: Some("mux.local".into()),
                port: Some(2000),
                name: None,
            },
        )
        .unwrap();
        assert_eq!(
            Entry::from_value(&list[0]),
            Entry::Tcp {
                id: "c1".into(),
                name: String::new(),
                host: "mux.local".into(),
                port: 2000,
                on: false,
                n2k: false,
            }
        );
    }

    #[test]
    fn a_gateway_that_sends_nmea_2000_is_said_as_it_is_unless_the_user_named_it() {
        let mut s = Shared::default();
        s.settings.view.values.insert(
            LIST,
            json!([
                {"type": "nmea0183_tcp", "id": "plain", "host": "192.168.4.1", "port": 1457, "on": true},
                {"type": "nmea0183_tcp", "id": "named", "name": "Mast gateway", "host": "192.168.4.2", "port": 1457, "on": true},
            ]),
        );
        assert_eq!(n2k_label(&s, "plain").as_deref(), Some("NMEA 2000 gateway"));
        assert_eq!(n2k_label(&s, "named"), None);
        assert_eq!(n2k_label(&s, "gone"), None);
    }

    #[test]
    fn network_connections_wait_off_the_boats_wifi() {
        let mut s = Shared::default();
        s.settings.view.ready = true;
        s.settings.view.values.insert(
            LIST,
            json!([
                {"type": "nmea0183_tcp", "id": "mux", "host": "192.168.4.1", "port": 10110, "on": true},
                {"type": "nmea0183_tcp", "id": "ais", "host": "localhost", "port": 10113, "on": true},
                {"type": "nmea0183_udp", "id": "udp", "port": 10110, "on": true},
                {"type": "nmea0183_udp", "id": "off", "port": 2000, "on": false}
            ]),
        );
        s.settings
            .view
            .values
            .insert("connections.boat_wifi", json!("Seabird"));
        let on = |ssids: &[&str]| {
            Some(boat_wifi::OnWifi {
                ssids: ssids.iter().map(ToString::to_string).collect(),
                no_local: false,
            })
        };
        fn keys<V>(m: &BTreeMap<String, V>) -> Vec<String> {
            m.keys().cloned().collect()
        }

        // In a marina: only this computer's own connection opens.
        s.on_wifi = on(&["Marina Guest"]);
        let p = plan(&s);
        assert_eq!(keys(&p.run), ["ais"]);
        assert_eq!(keys(&p.wait), ["mux", "udp"]);
        assert_eq!(
            p.wait.get("mux").map(|w| w.why.as_str()),
            Some("Waiting to connect to “Seabird”")
        );
        // On the boat's Wi-Fi, or a cable: everything that's on.
        for ssids in [&["Seabird"][..], &[]] {
            s.on_wifi = on(ssids);
            let p = plan(&s);
            assert_eq!(keys(&p.run), ["ais", "mux", "udp"]);
            assert!(p.wait.is_empty());
        }
        // Not known yet: wait.
        s.on_wifi = None;
        assert_eq!(keys(&plan(&s).wait), ["mux", "udp"]);
    }

    #[test]
    fn newer_kinds_keep_their_place() {
        let list = vec![
            json!({"type": "signalk", "id": "sk"}),
            json!({"type": "gpsd"}),
            json!({"type": "usb_gps"}),
        ];
        assert_eq!(Entry::from_value(&list[0]), Entry::Other);
        assert_eq!(rank(&list, GPSD), 2);
        assert_eq!(rank(&list, USB_GPS), 3);
    }

    #[test]
    fn a_usb_device_is_remembered_once_above_the_usb_place_with_its_own_switch() {
        let dir = std::env::temp_dir().join(format!("chartcore-usb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shared = SharedState::default();
        user_settings::open(&shared, &dir.join("settings.db"));
        user_settings::set(
            &shared,
            LIST,
            json!([
                {"type": "signalk", "id": "c1", "host": "pi", "port": 3000, "on": true},
                {"type": "usb_gps"}, {"type": "gpsd"}
            ]),
        );

        let gps = remember_usb(&shared, "1546:01a7", "u-blox USB GPS").unwrap();
        let ais = remember_usb(&shared, "1a86:7523", "USB AIS receiver").unwrap();
        assert_eq!((gps.as_str(), ais.as_str()), ("usb1", "usb2"));
        // Seen again: the same entry, not a new one.
        assert_eq!(
            remember_usb(&shared, "1546:01a7", "u-blox USB GPS").unwrap(),
            "usb1"
        );
        {
            let s = lock(&shared);
            assert_eq!(ids(&list(&s)), ["c1", "usb1", "usb2", USB_GPS, GPSD]);
            assert_eq!(usb_entry(&s, "1546:01a7"), Some(("usb1".to_string(), true)));
            assert_eq!(rank(&list(&s), "usb2"), 3);
        }

        // Its own switch; the other stays on.
        change(
            &shared,
            Change::Set {
                id: gps.clone(),
                on: Some(false),
                host: None,
                port: None,
                name: None,
            },
        );
        {
            let s = lock(&shared);
            assert!(!entry_on(&s, "usb1"));
            assert!(entry_on(&s, "usb2"));
        }
        // Moved: its own place.
        change(
            &shared,
            Change::Move {
                id: ais.clone(),
                by: -2,
            },
        );
        assert_eq!(
            ids(&list(&lock(&shared))),
            ["usb2", "c1", "usb1", USB_GPS, GPSD]
        );
        // Found by itself: turned off, never removed.
        change(&shared, Change::Remove { id: gps });
        assert_eq!(ids(&list(&lock(&shared))).len(), 5);

        // Plugged in but off, or gpsd's: its card says it's there.
        lock(&shared)
            .usb_present
            .insert("usb1".into(), UsbPresent::Gpsd);
        let v = view(&lock(&shared));
        let card = v.iter().find(|e| e["id"] == "usb1").unwrap();
        assert_eq!(
            (
                card["present"].clone(),
                card["used_by_gpsd"].clone(),
                card["on"].clone()
            ),
            (json!(true), json!(true), json!(false))
        );

        // New devices turned off: one seen for the first time is remembered off.
        change(
            &shared,
            Change::Set {
                id: USB_GPS.into(),
                on: Some(false),
                host: None,
                port: None,
                name: None,
            },
        );
        remember_usb(&shared, "067b:2303", "Prolific USB GPS").unwrap();
        assert_eq!(
            usb_entry(&lock(&shared), "067b:2303"),
            Some(("usb3".to_string(), false))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gpsd_has_its_own_switch() {
        let dir = std::env::temp_dir().join(format!("chartcore-gpsd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shared = SharedState::default();
        user_settings::open(&shared, &dir.join("settings.db"));
        assert!(gpsd_on(&lock(&shared)));
        change(
            &shared,
            Change::Set {
                id: GPSD.into(),
                on: Some(false),
                host: None,
                port: None,
                name: None,
            },
        );
        let s = lock(&shared);
        assert!(!gpsd_on(&s));
        let v = view(&s);
        let card = v.iter().find(|e| e["id"] == GPSD).unwrap();
        assert_eq!(
            (card["on"].clone(), card["present"].clone()),
            (json!(false), json!(false))
        );
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_move_out_of_the_settings_and_go_with_their_connection() {
        let dir = std::env::temp_dir().join(format!("chartcore-tokens-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("settings.db");
        // As an earlier version saved it: the token in the list.
        let shared = SharedState::default();
        user_settings::open(&shared, &settings);
        let old = json!([{"type": "signalk", "id": "c1", "host": "pi", "port": 3000, "on": true,
            "client_id": "d-1", "token": "secret"}]);
        user_settings::set(&shared, LIST, old);
        drop(shared);

        let shared = SharedState::default();
        user_settings::open(&shared, &settings);
        {
            let s = lock(&shared);
            assert_eq!(token(&s, "c1").as_deref(), Some("secret"));
            assert!(list(&s)[0].get("token").is_none(), "still in the settings");
            assert_eq!(view(&s)[0]["approved"], true);
        }
        let file = std::fs::read_to_string(dir.join("signalk-tokens.json")).unwrap();
        assert!(file.contains("secret"));

        // Removed: its token goes too; a new connection with the same id ("c1") has none.
        change(&shared, Change::Remove { id: "c1".into() });
        assert!(
            !std::fs::read_to_string(dir.join("signalk-tokens.json"))
                .unwrap()
                .contains("secret")
        );
        change(
            &shared,
            Change::Add {
                host: Some("pi".into()),
                port: 3000,
                name: String::new(),
                kind: AddKind::SignalK,
            },
        );
        let s = lock(&shared);
        assert_eq!(ids(&list(&s))[0], "c1");
        assert_eq!(token(&s, "c1"), None);
        drop(s);
        drop(shared);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
