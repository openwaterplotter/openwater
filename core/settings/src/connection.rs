//! One entry of the connections list ("connections.list", ADR-0008 §2): its shape, written
//! once and used both to check a list before it's saved ([`crate::invalid_connection`]) and by
//! the core to read it (chartcore's `links.rs`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Connection {
    /// A gateway taking connections (FR-DAT-001, FR-DAT-002), NMEA 0183 or NMEA 2000 as the
    /// user said it is.
    #[serde(rename = "nmea0183_tcp")]
    Nmea0183Tcp(Gateway),
    #[serde(rename = "nmea2000_tcp")]
    Nmea2000Tcp(Gateway),
    /// A gateway's broadcast.
    #[serde(rename = "nmea0183_udp")]
    Nmea0183Udp(Broadcast),
    #[serde(rename = "nmea2000_udp")]
    Nmea2000Udp(Broadcast),
    /// A Signal K server (FR-DAT-003).
    #[serde(rename = "signalk")]
    SignalK(Server),
    /// The USB place: where a USB device seen for the first time goes.
    #[serde(rename = "usb_gps")]
    UsbGps,
    /// A USB GPS or AIS receiver seen before, known by its USB ids.
    #[serde(rename = "usb_device")]
    UsbDevice(UsbDevice),
    #[serde(rename = "gpsd")]
    Gpsd,
    /// The device's own GPS (Android's).
    #[serde(rename = "device_gps")]
    DeviceGps,
    /// A kind from a newer version: kept in its place in the list, not run, so going back to
    /// an older version never throws the list away. Never written.
    #[serde(other, skip_serializing)]
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gateway {
    pub id: String,
    pub host: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default = "on")]
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Broadcast {
    pub id: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default = "on")]
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub host: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default = "on")]
    pub on: bool,
    /// The token the server's admin approved, and the id we asked as.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsbDevice {
    pub id: String,
    /// USB vendor, product and serial number.
    pub device: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default = "on")]
    pub on: bool,
}

/// An entry without "on" is on.
fn on() -> bool {
    true
}

/// The longest a name, a host and a USB device's ids may be.
const NAME_MAX: usize = 40;
const HOST_MAX: usize = 253;
const DEVICE_MAX: usize = 64;

impl Connection {
    /// The entry in `v`; `None` if it isn't one (no "type", or a known kind with a field
    /// missing or of the wrong type). A kind this version doesn't know is [`Connection::Other`].
    pub fn read(v: &Value) -> Option<Connection> {
        Connection::deserialize(v).ok()
    }

    /// The entry as stored in the list.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Within the limits a field's type doesn't say: ids of 1 to 16 of a-z, 0-9 and _, a host
    /// written, ports from 1, names of 40 characters at most.
    pub fn complete(&self) -> bool {
        let id = |id: &str| {
            (1..=16).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        };
        let written = |s: &str, max: usize| !s.trim().is_empty() && s.len() <= max;
        let name = |s: &str| s.len() <= NAME_MAX;
        match self {
            Connection::Nmea0183Tcp(g) | Connection::Nmea2000Tcp(g) => {
                id(&g.id) && written(&g.host, HOST_MAX) && g.port != 0 && name(&g.name)
            }
            Connection::Nmea0183Udp(b) | Connection::Nmea2000Udp(b) => {
                id(&b.id) && b.port != 0 && name(&b.name)
            }
            Connection::SignalK(s) => {
                id(&s.id)
                    && written(&s.host, HOST_MAX)
                    && s.port != 0
                    && name(&s.name)
                    && s.token.as_ref().is_none_or(|t| t.len() <= 4096)
                    && s.client_id.as_ref().is_none_or(|c| c.len() <= 64)
            }
            Connection::UsbDevice(u) => {
                id(&u.id) && written(&u.device, DEVICE_MAX) && name(&u.name)
            }
            Connection::UsbGps | Connection::Gpsd | Connection::DeviceGps | Connection::Other => {
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_each_kind() {
        let tcp = json!({"type": "nmea2000_tcp", "id": "c1", "host": "10.0.0.5", "port": 10110});
        assert_eq!(
            Connection::read(&tcp),
            Some(Connection::Nmea2000Tcp(Gateway {
                id: "c1".into(),
                host: "10.0.0.5".into(),
                port: 10110,
                name: String::new(),
                on: true,
            }))
        );
        assert_eq!(
            Connection::read(&json!({"type": "gpsd", "on": false})),
            Some(Connection::Gpsd)
        );
        // A newer version's kind: kept, whatever it holds.
        assert_eq!(
            Connection::read(&json!({"type": "seatalk", "wire": 3})),
            Some(Connection::Other)
        );
        // No type, or a known kind with a field missing.
        assert_eq!(Connection::read(&json!({"id": "c1"})), None);
        assert_eq!(
            Connection::read(&json!({"type": "signalk", "id": "c1", "port": 3000})),
            None
        );
    }

    #[test]
    fn written_as_read() {
        let c = Connection::SignalK(Server {
            id: "c2".into(),
            host: "openplotter.local".into(),
            port: 3000,
            name: "Pi".into(),
            on: true,
            token: None,
            client_id: Some("abc".into()),
        });
        let v = c.to_value();
        assert_eq!(v["type"], "signalk");
        assert!(v.get("token").is_none());
        assert_eq!(Connection::read(&v), Some(c));
    }

    #[test]
    fn limits() {
        let gateway = |id: &str, host: &str, port: u16| {
            Connection::Nmea0183Tcp(Gateway {
                id: id.into(),
                host: host.into(),
                port,
                name: String::new(),
                on: true,
            })
        };
        assert!(gateway("c1", "10.0.0.5", 10110).complete());
        assert!(!gateway("C1", "10.0.0.5", 10110).complete());
        assert!(!gateway("c1", "  ", 10110).complete());
        assert!(!gateway("c1", "10.0.0.5", 0).complete());
    }
}
