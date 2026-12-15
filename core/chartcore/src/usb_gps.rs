//! A GPS or an AIS receiver plugged in by USB, found and used with no settings (FR-GPS-006,
//! FR-GPS-009; ADR-0008 §5: AIS receivers "found by themselves, like a USB GPS").
//!
//! Every few seconds: list the USB serial ports (Windows COM ports, Linux /dev/ttyACM* and
//! /dev/ttyUSB*), and listen on each one we haven't ruled out, at the common speeds, for valid
//! NMEA. Listening only: nothing is ever sent, so other serial devices aren't disturbed. A
//! port that sends something that isn't NMEA is left alone until it's unplugged. One that
//! sent nothing at all may be an AIS receiver with no ships in range (a GPS talks every
//! second; AIS can be quiet for minutes): it's listened to again later, less and less often.
//! When a device is found it's used until it's unplugged (or the setting is turned off), then
//! the search starts again. It's named by what it sends: "USB GPS", "USB AIS receiver".
//!
//! Each device found is remembered by what it is: an entry of its own in the connections list,
//! with its own switch and place, its card shown while it's plugged in (links::UsbDevice). One
//! seen for the first time goes where the USB place is, on unless new devices are turned off.
//! A device gpsd reads is left to it: two programs reading one port each get only part of what
//! it sends (FR-GPS-008).
//!
//! Serial ports block, so this runs on its own thread, not on the core's async runtime.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serialport::{SerialPortInfo, SerialPortType};

use crate::connection::{Kind, Lines, Status, device_path, handle_line, show, tick, with_status};
use crate::links::{self, USB_GPS, UsbPresent};
use crate::{SharedState, lock};
use settings::keys;

const LOOK_EVERY: Duration = Duration::from_secs(3);
/// How long to listen at one speed for a valid sentence. GPSes send at least once a second.
const LISTEN_FOR: Duration = Duration::from_millis(2500);
/// The speeds GPSes use, most common first (FR-GPS-006). Over USB-CDC (u-blox and most
/// modern pucks) the speed doesn't matter and the first one works.
const BAUDS: [u32; 4] = [9600, 4800, 38400, 115200];
/// AIS receivers' speed (ADR-0008 §5).
const AIS_BAUD: u32 = 38400;
/// How long to keep listening at one speed when what comes looks like NMEA but no whole
/// sentence has yet, or, at the AIS speed, when nothing has come: a receiver hears a ship
/// every few seconds in a harbor, less often out at sea.
const LISTEN_LONG: Duration = Duration::from_secs(30);
/// A port that sent nothing is listened to again after this, then twice as long each time,
/// up to `RETRY_MAX`.
const RETRY_FIRST: Duration = Duration::from_secs(30);
const RETRY_MAX: Duration = Duration::from_secs(300);

/// USB vendor ids of GPS chips and the USB-serial chips GPS pucks use, with a name for the
/// label. Ports from these are tried first; other USB serial ports are tried after.
const KNOWN: [(u16, &str); 3] = [
    (0x1546, "u-blox"),
    (0x067B, "Prolific"),
    (0x10C4, "Silicon Labs"),
];

/// Start looking; runs until `stop` is set.
pub fn spawn(shared: SharedState, stop: Arc<AtomicBool>) {
    let started = std::thread::Builder::new()
        .name("usb-gps".into())
        .spawn(move || run(&shared, &stop));
    if let Err(e) = started {
        log::error!("couldn't start looking for a USB GPS: {e}");
    }
}

/// A USB device's connection id when it has no entry of its own (the list is full, or it's
/// a second device just like one being read): the USB place's id and its port, e.g.
/// "usb_gps/COM4", taking the USB place in the order (`links::rank`).
pub fn device_id(port: &str) -> String {
    format!("{USB_GPS}/{port}")
}

/// The ports being read now, each by its own thread.
type InUse = Arc<Mutex<HashSet<String>>>;

fn in_use_lock(in_use: &InUse) -> MutexGuard<'_, HashSet<String>> {
    in_use.lock().unwrap_or_else(PoisonError::into_inner)
}

fn run(shared: &SharedState, stop: &Arc<AtomicBool>) {
    // Ports found to send something that isn't NMEA, so they're left alone until they go away.
    let mut not_nmea: HashSet<String> = HashSet::new();
    // Ports that sent nothing: when to listen again, and the wait after that.
    let mut quiet: HashMap<String, (Instant, Duration)> = HashMap::new();
    // Ports with a device found, being read: the search keeps going for the others (a GPS
    // and an AIS receiver are often two devices).
    let in_use: InUse = Arc::default();
    while !stop.load(Ordering::Relaxed) {
        let ports = usb_ports();
        let here = |name: &String| ports.iter().any(|p| &p.port_name == name);
        not_nmea.retain(|name| here(name));
        quiet.retain(|name, _| here(name));
        // Collected first: the loop changes `not_nmea` and `quiet`, which the filter reads.
        let now = Instant::now();
        let busy = in_use_lock(&in_use).clone();
        // Remembered devices plugged in but not read say so (their cards show); the others
        // are looked at if they're wanted.
        let mut present = BTreeMap::new();
        let mut candidates: Vec<&SerialPortInfo> = Vec::new();
        for p in &ports {
            let (remembered, held, new_on) = {
                let s = lock(shared);
                let remembered = identity(p).and_then(|d| links::usb_entry(&s, &d));
                let held = s.gpsd.devices.contains(&device_path(&p.port_name));
                (remembered, held, new_devices_on(&s))
            };
            if let Some((id, on)) = &remembered {
                if held {
                    present.insert(id.clone(), UsbPresent::Gpsd);
                } else if !on {
                    present.insert(id.clone(), UsbPresent::Off);
                }
            }
            let wanted = remembered.as_ref().map_or(new_on, |(_, on)| *on);
            if wanted
                && !held
                && !busy.contains(&p.port_name)
                && !not_nmea.contains(&p.port_name)
                && quiet.get(&p.port_name).is_none_or(|(at, _)| now >= *at)
            {
                candidates.push(p);
            }
        }
        lock(shared).usb_present = present;
        for port in candidates {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            match probe(&port.port_name) {
                Probe::Found { baud, ais } => {
                    quiet.remove(&port.port_name);
                    read_on_its_own(shared, stop, &in_use, port, baud, ais);
                }
                Probe::Quiet => {
                    let wait = quiet
                        .get(&port.port_name)
                        .map_or(RETRY_FIRST, |(_, w)| (*w * 2).min(RETRY_MAX));
                    quiet.insert(port.port_name.clone(), (Instant::now() + wait, wait));
                }
                Probe::NotNmea => {
                    not_nmea.insert(port.port_name.clone());
                }
            }
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// Read the device on `port` on a thread of its own until it goes, then free its port for the
/// search again.
fn read_on_its_own(
    shared: &SharedState,
    stop: &Arc<AtomicBool>,
    in_use: &InUse,
    port: &SerialPortInfo,
    baud: u32,
    ais: bool,
) {
    let name = port.port_name.clone();
    // Its own entry (made the first time it's seen), unless one just like it is being read.
    let label = label_for(maker(port), &[], ais);
    let id = identity(port)
        .and_then(|device| links::remember_usb(shared, &device, &label))
        .filter(|id| !lock(shared).connections.contains_key(id))
        .unwrap_or_else(|| device_id(&name));
    in_use_lock(in_use).insert(name.clone());
    let (t_shared, t_stop, t_in_use, t_port) = (
        Arc::clone(shared),
        Arc::clone(stop),
        Arc::clone(in_use),
        port.clone(),
    );
    let started = std::thread::Builder::new()
        .name(format!("usb {name}"))
        .spawn(move || {
            use_device(&t_shared, &t_stop, &t_port, &id, baud, ais);
            in_use_lock(&t_in_use).remove(&t_port.port_name);
        });
    if started.is_err() {
        // No thread: free the port so a later look tries again.
        in_use_lock(in_use).remove(&name);
    }
}

/// Devices seen for the first time are used: the USB place's switch, "connections.usb_gps"
/// (on unless turned off).
fn new_devices_on(s: &crate::Shared) -> bool {
    keys::yes(&s.settings.view.values, keys::CONNECTIONS_USB_GPS)
}

/// Device `id` on `path` is still to be read: its switch is on (its own entry's, or the USB
/// place's), and gpsd hasn't taken it.
fn still_wanted(shared: &SharedState, id: &str, path: &str) -> bool {
    let s = lock(shared);
    if s.gpsd.devices.contains(path) {
        return false;
    }
    if links::is_usb_device(id) {
        new_devices_on(&s)
    } else {
        links::entry_on(&s, id)
    }
}

/// What a USB device is, to know it again on any port: its USB vendor and product ids, and
/// its serial number if it has one (many GPS pucks and AIS receivers don't: then two alike
/// are one, and the second is read under the USB place). `None` for a port that isn't USB.
pub fn identity(port: &SerialPortInfo) -> Option<String> {
    let SerialPortType::UsbPort(usb) = &port.port_type else {
        return None;
    };
    let serial: String = usb
        .serial_number
        .as_deref()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(40)
        .collect();
    Some(if serial.is_empty() {
        format!("{:04x}:{:04x}", usb.vid, usb.pid)
    } else {
        format!("{:04x}:{:04x}:{serial}", usb.vid, usb.pid)
    })
}

/// USB serial ports, known GPS makers first.
fn usb_ports() -> Vec<SerialPortInfo> {
    let mut ports: Vec<SerialPortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| matches!(p.port_type, SerialPortType::UsbPort(_)))
        .collect();
    ports.sort_by_key(|p| maker(p).is_none());
    ports
}

fn maker(port: &SerialPortInfo) -> Option<&'static str> {
    match &port.port_type {
        SerialPortType::UsbPort(usb) => KNOWN
            .iter()
            .find(|(vid, _)| *vid == usb.vid)
            .map(|(_, n)| *n),
        _ => None,
    }
}

/// What listening on a port found.
#[derive(Debug, PartialEq)]
enum Probe {
    /// Valid NMEA at `baud`; `ais` when the first sentence was AIS.
    Found { baud: u32, ais: bool },
    /// Nothing at all at some speed: perhaps an AIS receiver with no ships in range.
    Quiet,
    /// Something at every speed, never NMEA (or the port is someone else's).
    NotNmea,
}

/// What came at one speed: how many bytes, whether they were all text (at the wrong speed
/// they're mostly not), and whether a sentence's start (`$` or `!`) was among them.
#[derive(Debug, Default)]
struct Heard {
    bytes: usize,
    not_text: bool,
    start: bool,
}

impl Heard {
    fn add(&mut self, bytes: &[u8]) {
        self.bytes += bytes.len();
        self.not_text |= bytes
            .iter()
            .any(|b| !matches!(b, b'\r' | b'\n' | 0x20..=0x7e));
        self.start |= bytes.iter().any(|b| matches!(b, b'$' | b'!'));
    }
    /// Worth listening on for longer at this speed.
    fn promising(&self, baud: u32) -> bool {
        (self.bytes > 0 && !self.not_text && self.start) || (self.bytes == 0 && baud == AIS_BAUD)
    }
}

/// A line as NMEA: `Some(true)` for AIS, `Some(false)` for any other valid sentence (one we
/// don't read too), `None` if it isn't one.
fn kind_of(line: &[u8]) -> Option<bool> {
    match nmea0183::parse(std::str::from_utf8(line).ok()?) {
        Ok(nmea0183::Sentence {
            message: nmea0183::Message::Vdm(_) | nmea0183::Message::Vdo(_),
            ..
        }) => Some(true),
        Ok(_) | Err(nmea0183::Error::Unsupported(_)) => Some(false),
        Err(_) => None,
    }
}

/// Listen on `name` at each common speed.
fn probe(name: &str) -> Probe {
    let mut silent = false;
    for baud in BAUDS {
        // Busy (another program has it) or not allowed: not ours to use.
        let Ok(mut port) = serialport::new(name, baud)
            .timeout(Duration::from_millis(200))
            .open()
        else {
            return Probe::NotNmea;
        };
        let start = Instant::now();
        let mut lines = Lines::default();
        let mut chunk = [0u8; 512];
        let mut heard = Heard::default();
        let mut found = None;
        while found.is_none() {
            let limit = if heard.promising(baud) {
                LISTEN_LONG
            } else {
                LISTEN_FOR
            };
            if start.elapsed() >= limit {
                break;
            }
            if let Ok(n) = port.read(&mut chunk) {
                let bytes = chunk.get(..n).unwrap_or_default();
                heard.add(bytes);
                lines.feed(bytes, |line| {
                    if found.is_none() {
                        found = line.and_then(kind_of);
                    }
                });
            }
        }
        if let Some(ais) = found {
            return Probe::Found { baud, ais };
        }
        silent |= heard.bytes == 0;
    }
    if silent { Probe::Quiet } else { Probe::NotNmea }
}

/// In plain words, by what it has been sending (`data`, the connection's kinds), or before
/// that by its first sentence (`ais`): "USB AIS receiver", "u-blox USB GPS", "USB GPS and
/// AIS receiver".
fn label_for(maker: Option<&str>, data: &[&str], ais: bool) -> String {
    let gps = match maker {
        Some(maker) => format!("{maker} USB GPS"),
        None => "USB GPS".to_string(),
    };
    let (has_ais, other) = if data.is_empty() {
        (ais, !ais)
    } else {
        (data.contains(&"AIS"), data.iter().any(|k| *k != "AIS"))
    };
    match (has_ais, other) {
        (true, false) => "USB AIS receiver".to_string(),
        (true, true) => format!("{gps} and AIS receiver"),
        _ => gps,
    }
}

/// Read the device on `port` until it's unplugged, the setting goes off, or the core stops.
fn use_device(
    shared: &SharedState,
    stop: &AtomicBool,
    port: &SerialPortInfo,
    id: &str,
    baud: u32,
    ais: bool,
) {
    let name = &port.port_name;
    let path = device_path(name);
    // In plain words; the port's name (COM3, /dev/ttyACM0) is in `address` (NFR-USE-005).
    let maker = maker(port);
    let label = label_for(maker, &[], ais);
    show(shared, id, Kind::UsbGps, label.clone(), Some(name.clone()));
    {
        let mut s = lock(shared);
        if let Some(c) = s.connections.get_mut(id) {
            c.status = Status::Silent;
        }
        // FR-GPS-009: say so, briefly.
        s.notice(if ais {
            "AIS receiver found".to_string()
        } else {
            format!("GPS found: {label}")
        });
    }
    let reason = match serialport::new(name, baud)
        .timeout(Duration::from_secs(1))
        .open()
    {
        Ok(mut serial) => {
            let mut lines = Lines::mid_stream();
            let mut chunk = [0u8; 1024];
            loop {
                if stop.load(Ordering::Relaxed) || !still_wanted(shared, id, &path) {
                    break None;
                }
                match serial.read(&mut chunk) {
                    Ok(n) => lines.feed(chunk.get(..n).unwrap_or_default(), |line| {
                        handle_line(line, shared, id);
                    }),
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(e) => break Some(e.to_string()),
                }
                tick(shared, id);
                // Named by what it sends (an AIS receiver with a GPS in it says so).
                with_status(shared, id, |c| {
                    let named = label_for(maker, &c.data, ais);
                    if c.label != named {
                        c.label = named;
                    }
                });
            }
        }
        Err(e) => Some(e.to_string()),
    };
    with_status(shared, id, |c| c.last_error = reason.clone());
    let mut s = lock(shared);
    let label = s.connections.remove(id).map_or(label, |c| c.label);
    if reason.is_some() {
        s.notice(format!("{label} disconnected"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nmea_text_at_the_right_speed_is_worth_waiting_for() {
        let mut heard = Heard::default();
        heard.add(b"!AIVDM,1,1,,A,15NU5:P0?wo");
        assert!(heard.promising(38400));
        // At the wrong speed the bytes aren't text.
        let mut wrong = Heard::default();
        wrong.add(&[b'P', b'T', 0xfe, 0x35, 0x93]);
        assert!(!wrong.promising(9600));
        // Nothing yet: only at AIS receivers' speed.
        assert!(Heard::default().promising(38400));
        assert!(!Heard::default().promising(9600));
    }

    #[test]
    fn a_device_is_named_by_what_it_sends() {
        assert_eq!(label_for(None, &[], true), "USB AIS receiver");
        assert_eq!(label_for(Some("u-blox"), &[], false), "u-blox USB GPS");
        assert_eq!(label_for(None, &["AIS"], false), "USB AIS receiver");
        assert_eq!(
            label_for(None, &["position", "AIS"], true),
            "USB GPS and AIS receiver"
        );
        assert_eq!(label_for(None, &["position"], true), "USB GPS");
    }

    #[test]
    fn ais_and_gps_sentences_are_told_apart() {
        assert_eq!(
            kind_of(b"!AIVDM,1,1,,A,15NU5:P0?wo?h10KAN8N4?vd00T2,0*6A"),
            Some(true)
        );
        assert_eq!(
            kind_of(b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47"),
            Some(false)
        );
        assert_eq!(kind_of(b"PT\xfe5\x93"), None);
    }
}
