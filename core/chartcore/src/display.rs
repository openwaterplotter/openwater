//! The screen's own brightness (FR-CHT-005; docs/09: "brightness down to nearly off"). A
//! dimmer backlight saves power and night vision in a way a darker picture can't.
//!
//! Two kinds of screen can be dimmed for real (Linux):
//! - a **panel** with a backlight the kernel controls, such as the official Raspberry Pi
//!   touchscreen: `/sys/class/backlight/<name>/brightness`. Raspberry Pi OS lets the `video`
//!   group write it (its 60-backlight.rules);
//! - a **monitor** on HDMI or DisplayPort that takes commands over the cable (DDC/CI, VESA's
//!   "Monitor Control Command Set", VCP code 0x10 = luminance), through the connector's I2C
//!   bus, which the `i2c` group may use.
//!
//! Anywhere else (Windows for now, a monitor that doesn't answer) the state says so, and the
//! shell dims its picture instead.
//!
//! The app sets the screen to the Brightness setting when it starts and whenever it changes,
//! so a dedicated plotter is at full brightness for sunlight unless the user chose otherwise.
//! I2C is slow and blocking, so this runs on a thread of its own.

use std::sync::mpsc;
use std::time::Duration;

use serde::Serialize;

use crate::{SharedState, lock};
use settings::keys;

/// What the shells see.
#[derive(Debug, Default, Clone, Serialize)]
pub struct DisplayView {
    /// "panel" or "monitor" when the screen itself is dimmed; None: the shell dims its
    /// picture instead.
    pub hardware: Option<&'static str>,
}

/// Sends the wanted brightness (percent) to the display thread.
pub struct Display {
    sender: mpsc::Sender<f64>,
    sent: Option<f64>,
}

impl Display {
    /// Start the display thread; it looks for a screen it can dim at once.
    pub fn spawn(shared: SharedState) -> Display {
        let (sender, receiver) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("display".into())
            .spawn(move || run(&shared, &receiver));
        if let Err(e) = started {
            log::error!("couldn't start the display's brightness control: {e}");
        }
        Display { sender, sent: None }
    }

    /// No display thread: the brightness wanted goes nowhere ([`crate::Platform::Isolated`]).
    pub fn none() -> Display {
        let (sender, _) = mpsc::channel();
        Display { sender, sent: None }
    }

    /// Keep the screen in step with the setting "display.brightness".
    pub fn follow_settings(&mut self, shared: &SharedState) {
        let wanted = lock(shared)
            .settings
            .view
            .values
            .get(keys::DISPLAY_BRIGHTNESS)
            .and_then(serde_json::Value::as_f64);
        if let Some(percent) = wanted
            && self.sent != Some(percent)
        {
            self.sent = Some(percent);
            let _ = self.sender.send(percent);
        }
    }
}

fn run(shared: &SharedState, wanted: &mpsc::Receiver<f64>) {
    let mut screen = find();
    lock(shared).display.hardware = screen.as_ref().map(Screen::kind);
    // `recv` fails once the `Display` (the sender) is dropped with the core: that ends the
    // thread.
    while let Ok(mut percent) = wanted.recv() {
        // Several quick taps on −/+: only the last one matters.
        while let Ok(newer) = wanted.try_recv() {
            percent = newer;
        }
        if screen.is_none() {
            screen = find();
        }
        if let Some(s) = &screen
            && let Err(e) = s.set(percent)
        {
            log::warn!("couldn't set the {} brightness: {e}", s.kind());
            screen = None;
        }
        lock(shared).display.hardware = screen.as_ref().map(Screen::kind);
    }
}

enum Screen {
    Panel { file: std::path::PathBuf, max: u32 },
    Monitor { bus: std::path::PathBuf, max: u16 },
}

impl Screen {
    fn kind(&self) -> &'static str {
        match self {
            Screen::Panel { .. } => "panel",
            Screen::Monitor { .. } => "monitor",
        }
    }

    fn set(&self, percent: f64) -> std::io::Result<()> {
        match self {
            Screen::Panel { file, max } => std::fs::write(file, scale(percent, *max).to_string()),
            Screen::Monitor { bus, max } => {
                let value = u16::try_from(scale(percent, u32::from(*max))).unwrap_or(*max);
                ddc::set_vcp(bus, ddc::LUMINANCE, value)
            }
        }
    }
}

/// `percent` (10–100) of `max`, never 0: some panels switch off entirely at 0.
fn scale(percent: f64, max: u32) -> u32 {
    let p = percent.clamp(0.0, 100.0) / 100.0;
    ((f64::from(max) * p).round() as u32).clamp(1, max.max(1))
}

/// A panel backlight we may write, else a monitor that answers DDC/CI.
fn find() -> Option<Screen> {
    find_panel().or_else(find_monitor)
}

fn find_panel() -> Option<Screen> {
    let entries = std::fs::read_dir("/sys/class/backlight").ok()?;
    entries.flatten().find_map(|e| {
        let dir = e.path();
        let max = std::fs::read_to_string(dir.join("max_brightness"))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        let file = dir.join("brightness");
        // Only if we may write it (Raspberry Pi OS: the video group).
        std::fs::OpenOptions::new().write(true).open(&file).ok()?;
        Some(Screen::Panel { file, max })
    })
}

/// Connected display outputs whose DDC bus is known (`/sys/class/drm/card1-HDMI-A-1/ddc`
/// links to e.g. `i2c-20`), asked for their brightness.
fn find_monitor() -> Option<Screen> {
    let entries = std::fs::read_dir("/sys/class/drm").ok()?;
    let mut outputs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    outputs.sort();
    outputs.into_iter().find_map(|out| {
        let status = std::fs::read_to_string(out.join("status")).ok()?;
        if status.trim() != "connected" {
            return None;
        }
        let link = std::fs::read_link(out.join("ddc")).ok()?;
        let bus = std::path::Path::new("/dev").join(link.file_name()?);
        let (max, _now) = ddc::get_vcp(&bus, ddc::LUMINANCE).ok()?;
        (max > 0).then_some(Screen::Monitor { bus, max })
    })
}

/// DDC/CI messages (VESA MCCS over I2C, address 0x37). The checksum is every byte XORed,
/// starting from the address the message goes to (0x6E for the monitor, 0x50 for replies).
mod ddc {
    // Only Linux talks to monitors yet; elsewhere the messages are only tested.
    #![cfg_attr(not(target_os = "linux"), allow(dead_code))]

    use super::Duration;

    pub const LUMINANCE: u8 = 0x10;
    const ADDRESS: u16 = 0x37;
    /// Monitors need time between messages (the standard says 40–50 ms).
    const PAUSE: Duration = Duration::from_millis(50);

    fn checksum(start: u8, bytes: &[u8]) -> u8 {
        bytes.iter().fold(start, |c, b| c ^ b)
    }

    /// "Get VCP feature" for `code`.
    pub fn get_request(code: u8) -> [u8; 5] {
        let m = [0x51, 0x82, 0x01, code];
        [m[0], m[1], m[2], m[3], checksum(0x6E, &m)]
    }

    /// "Set VCP feature" `code` to `value`.
    pub fn set_request(code: u8, value: u16) -> [u8; 7] {
        let [hi, lo] = value.to_be_bytes();
        let m = [0x51, 0x84, 0x03, code, hi, lo];
        [m[0], m[1], m[2], m[3], m[4], m[5], checksum(0x6E, &m)]
    }

    /// The (maximum, current) in a "Get VCP feature" reply, if it's a good one for `code`.
    pub fn parse_reply(code: u8, reply: &[u8]) -> Option<(u16, u16)> {
        // source, length, opcode 0x02, result (0 = ok), code, type, max hi/lo, now hi/lo, checksum
        let [_, len, 0x02, 0x00, c, _, mh, ml, nh, nl, sum, ..] = *reply else {
            return None;
        };
        let body = reply.get(..10)?;
        (len == 0x88 && c == code && checksum(0x50, body) == sum)
            .then(|| (u16::from_be_bytes([mh, ml]), u16::from_be_bytes([nh, nl])))
    }

    #[cfg(target_os = "linux")]
    fn device(bus: &std::path::Path) -> std::io::Result<i2cdev::linux::LinuxI2CDevice> {
        i2cdev::linux::LinuxI2CDevice::new(bus, ADDRESS).map_err(std::io::Error::other)
    }

    #[cfg(target_os = "linux")]
    pub fn get_vcp(bus: &std::path::Path, code: u8) -> std::io::Result<(u16, u16)> {
        use i2cdev::core::I2CDevice;
        let mut dev = device(bus)?;
        dev.write(&get_request(code))
            .map_err(std::io::Error::other)?;
        std::thread::sleep(PAUSE);
        let mut reply = [0u8; 11];
        dev.read(&mut reply).map_err(std::io::Error::other)?;
        std::thread::sleep(PAUSE);
        parse_reply(code, &reply).ok_or_else(|| std::io::Error::other("no DDC/CI answer"))
    }

    #[cfg(target_os = "linux")]
    pub fn set_vcp(bus: &std::path::Path, code: u8, value: u16) -> std::io::Result<()> {
        use i2cdev::core::I2CDevice;
        let mut dev = device(bus)?;
        dev.write(&set_request(code, value))
            .map_err(std::io::Error::other)?;
        std::thread::sleep(PAUSE);
        Ok(())
    }

    #[cfg(not(target_os = "linux"))]
    pub fn get_vcp(_bus: &std::path::Path, _code: u8) -> std::io::Result<(u16, u16)> {
        let _ = (ADDRESS, PAUSE);
        Err(std::io::ErrorKind::Unsupported.into())
    }

    #[cfg(not(target_os = "linux"))]
    pub fn set_vcp(_bus: &std::path::Path, _code: u8, _value: u16) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ddc_messages() {
        // As sent to a monitor, which answered.
        assert_eq!(ddc::get_request(0x10), [0x51, 0x82, 0x01, 0x10, 0xAC]);
        assert_eq!(
            ddc::set_request(0x10, 75),
            [
                0x51,
                0x84,
                0x03,
                0x10,
                0x00,
                0x4B,
                0x6E ^ 0x51 ^ 0x84 ^ 0x03 ^ 0x10 ^ 0x4B
            ]
        );
    }

    #[test]
    fn ddc_reply() {
        // A monitor's answer: brightness 75 of 100.
        let reply = [
            0x6e, 0x88, 0x02, 0x00, 0x10, 0x00, 0x00, 0x64, 0x00, 0x4b, 0x8b,
        ];
        assert_eq!(ddc::parse_reply(0x10, &reply), Some((100, 75)));
        // Wrong code, an error result, a bad checksum, too short: no answer.
        assert_eq!(ddc::parse_reply(0x12, &reply), None);
        let mut err = reply;
        err[3] = 0x01;
        assert_eq!(ddc::parse_reply(0x10, &err), None);
        let mut bad = reply;
        bad[10] ^= 1;
        assert_eq!(ddc::parse_reply(0x10, &bad), None);
        assert_eq!(ddc::parse_reply(0x10, &reply[..6]), None);
        assert_eq!(ddc::parse_reply(0x10, &[]), None);
    }

    #[test]
    fn percent_to_hardware() {
        assert_eq!(scale(100.0, 255), 255);
        assert_eq!(scale(10.0, 255), 26);
        assert_eq!(scale(50.0, 100), 50);
        // Never 0 (some panels go black), never past the maximum.
        assert_eq!(scale(0.0, 255), 1);
        assert_eq!(scale(250.0, 31), 31);
        assert_eq!(scale(50.0, 0), 1);
    }
}
