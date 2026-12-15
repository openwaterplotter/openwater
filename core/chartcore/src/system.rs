//! Diagnostics for bug reports: what the device is and how hard it's working, for Settings →
//! About. Sampled every few seconds, and only while a shell asks (`diagnostics`), so it costs
//! nothing the rest of the time.

use std::time::{Duration, Instant};

use serde::Serialize;
use sysinfo::{Components, Disks, Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use vessel::Source;
use vessel::signalk::{Context, Delta, Path, PathValue, Update, Value};

use crate::{SharedState, chart_manager, lock};

/// The source of this computer's own values: none other sends `environment.plotter.`, so
/// its id only has to differ from the connections' (numbered from 1).
const THIS_DEVICE: Source = Source { id: 0, rank: 0 };

/// How often a sample is taken while diagnostics are on.
const EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, Serialize)]
pub struct SystemView {
    /// "Raspberry Pi 4 Model B Rev 1.4", or the host's name where there's no model.
    pub device: Option<String>,
    /// "Linux (Debian GNU/Linux 13) 6.12.47+rpt-rpi-v8, aarch64", "Windows 11 Home ...".
    pub os: String,
    pub cpus: usize,
    /// This app's share of the CPU, percent of one core (two busy cores: 200).
    pub cpu_app: Option<f64>,
    /// The whole device's, percent of all cores.
    pub cpu_all: Option<f64>,
    /// The hottest sensor, degrees Celsius; none where the system doesn't say (Windows).
    pub temperature_c: Option<f64>,
    /// The Pi's power and heat flags (vcgencmd get_throttled) in words: "OK", or what's
    /// wrong now and what has been since it started, e.g. "Under-voltage has occurred".
    pub throttled: Option<String>,
    /// Megabytes: this app's memory, the device's in use and in all.
    pub memory_app_mb: Option<f64>,
    pub memory_used_mb: f64,
    pub memory_total_mb: f64,
    /// Free space where the charts are, megabytes.
    pub disk_free_mb: Option<f64>,
    /// Seconds since the core started.
    pub running_s: u64,
    /// What compiled charts must be (enc::compile::FORMAT), to compare with the chart set's.
    pub chart_format: u32,
    /// The date the tide stations built into the app were downloaded from NOAA, for About.
    pub tide_data: Option<String>,
}

/// The sampler's own state: CPU use is measured between two samples.
struct Sampler {
    system: System,
    pid: Option<Pid>,
    started: Instant,
    /// The temperature sensors, found once and refreshed (finding them is the slow part).
    components: Option<Components>,
    /// The slower readings (the disk, the Pi's power flags), taken every [`SLOW_EVERY`].
    slow: Option<(Instant, Option<f64>, Option<String>)>,
}

/// How often this computer's own values go to the dashboard (memory used, CPU temperature and
/// load, cores).
const DEVICE_EVERY: Duration = Duration::from_secs(5);
/// The disk's use and the Pi's power flags: a list of disks and a process to run each time.
const SLOW_EVERY: Duration = Duration::from_secs(30);

impl Sampler {
    fn new() -> Sampler {
        Sampler {
            system: System::new(),
            pid: sysinfo::get_current_pid().ok(),
            started: Instant::now(),
            components: None,
            slow: None,
        }
    }

    /// The hottest sensor, °C.
    fn temperature(&mut self) -> Option<f64> {
        let c = self
            .components
            .get_or_insert_with(Components::new_with_refreshed_list);
        c.refresh(false);
        c.iter()
            .filter_map(|c| c.temperature())
            .filter(|t| t.is_finite() && *t > -50.0)
            .map(f64::from)
            .max_by(f64::total_cmp)
    }

    /// This computer's values for the dashboard, as Signal K paths and SI units, under
    /// `environment.plotter.` (Signal K has none for the plotter itself; a Raspberry Pi
    /// monitor plugin uses `environment.rpi.cpu.utilisation` and the like, so the same words).
    fn device_values(&mut self, charts_dir: Option<&std::path::Path>) -> Vec<(String, Value)> {
        let s = &mut self.system;
        s.refresh_cpu_usage();
        s.refresh_memory();
        let mut out: Vec<(String, Value)> = Vec::new();
        let mut num = |path: &str, v: f64| {
            if v.is_finite() {
                out.push((format!("environment.plotter.{path}"), Value::Number(v)));
            }
        };
        num("cpu.utilisation", f64::from(s.global_cpu_usage()) / 100.0);
        for (i, cpu) in s.cpus().iter().enumerate() {
            num(
                &format!("cpu.core.{}.utilisation", i + 1),
                f64::from(cpu.cpu_usage()) / 100.0,
            );
        }
        if s.total_memory() > 0 {
            num(
                "memory.utilisation",
                s.used_memory() as f64 / s.total_memory() as f64,
            );
        }
        let temperature = self.temperature();
        if let Some(t) = temperature {
            num("cpu.temperature", t + 273.15);
        }
        // A disk not found (the charts' folder not known yet, at start) is tried again next time.
        if self
            .slow
            .as_ref()
            .is_none_or(|(at, disk, _)| disk.is_none() || at.elapsed() >= SLOW_EVERY)
        {
            self.slow = Some((Instant::now(), disk_used(charts_dir), throttled()));
        }
        if let Some((_, disk, power)) = &self.slow {
            if let Some(d) = disk {
                num("disk.utilisation", *d);
            }
            if let Some(p) = power {
                out.push((
                    "environment.plotter.power".to_string(),
                    Value::Text(p.clone()),
                ));
            }
        }
        out
    }

    fn sample(&mut self, charts_dir: Option<&std::path::Path>) -> SystemView {
        let s = &mut self.system;
        s.refresh_cpu_usage();
        s.refresh_memory();
        // This process's CPU and memory, copied out: `s` is read again below.
        let app = self.pid.and_then(|pid| {
            s.refresh_processes_specifics(
                ProcessesToUpdate::Some(&[pid]),
                false,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
            s.process(pid).map(|p| (p.cpu_usage(), p.memory()))
        });
        let mb = |bytes: u64| bytes as f64 / 1_048_576.0;
        let temperature_c = self.temperature();
        let s = &mut self.system;
        let disk_free_mb = chart_disk(charts_dir).map(|(free, _)| mb(free));
        SystemView {
            device: device_model().or_else(System::host_name),
            os: format!(
                "{} {}, {}",
                System::long_os_version().unwrap_or_default(),
                System::kernel_version().unwrap_or_default(),
                System::cpu_arch()
            ),
            cpus: std::thread::available_parallelism().map_or(1, usize::from),
            cpu_app: app.map(|(cpu, _)| f64::from(cpu)),
            cpu_all: Some(f64::from(s.global_cpu_usage())),
            temperature_c,
            throttled: throttled(),
            memory_app_mb: app.map(|(_, bytes)| mb(bytes)),
            memory_used_mb: mb(s.used_memory()),
            memory_total_mb: mb(s.total_memory()),
            disk_free_mb,
            running_s: self.started.elapsed().as_secs(),
            chart_format: enc::compile::FORMAT,
            tide_data: tides::bundle::builtin_generated().map(str::to_string),
        }
    }
}

/// Sample while a shell has diagnostics on; drop the view when it turns them off. Looks every
/// quarter second whether they're on (a lock and a flag), so the first sample comes at once
/// when About opens, not up to [`EVERY`] later.
pub async fn watch(shared: SharedState) {
    let mut sampler = Sampler::new();
    let mut tick = crate::clock::every(Duration::from_millis(250));
    let mut last: Option<Instant> = None;
    let mut device_last: Option<Instant> = None;
    loop {
        tick.tick().await;
        let (on, dir) = {
            let s = lock(&shared);
            (s.diagnostics, chart_manager::charts_dir(&s.charts))
        };
        // This computer's values, for the dashboard, all the time (a few /proc files).
        if device_last.is_none_or(|t| t.elapsed() >= DEVICE_EVERY) {
            device_last = Some(Instant::now());
            let dir = dir.clone();
            let (back, values) = tokio::task::spawn_blocking(move || {
                let values = sampler.device_values(dir.as_deref());
                (sampler, values)
            })
            .await
            .unwrap_or_else(|_| (Sampler::new(), Vec::new()));
            sampler = back;
            apply(&shared, values);
        }
        if !on {
            if last.take().is_some() {
                lock(&shared).system = None;
            }
            continue;
        }
        if last.is_some_and(|t| t.elapsed() < EVERY) {
            continue;
        }
        last = Some(Instant::now());
        // Reading /proc, the sensors and vcgencmd blocks: off the core's thread.
        let (back, view) = tokio::task::spawn_blocking(move || {
            let view = sampler.sample(dir.as_deref());
            (sampler, view)
        })
        .await
        .unwrap_or_else(|_| (Sampler::new(), SystemView::default()));
        sampler = back;
        let mut s = lock(&shared);
        if s.diagnostics {
            s.system = Some(view);
        }
    }
}

/// This plotter's values into the store, as our boat's.
fn apply(shared: &SharedState, values: Vec<(String, Value)>) {
    let delta = Delta {
        context: Context::OwnShip,
        updates: vec![Update {
            source: THIS_DEVICE,
            label: "plotter".to_string(),
            timestamp: Some(crate::connection::unix_ms()),
            values: values
                .into_iter()
                .map(|(path, value)| PathValue {
                    path: Path::from(path),
                    value,
                })
                .collect(),
        }],
    };
    lock(shared).vessel.apply(&delta, Instant::now());
}

/// Write a bug report beside the settings file, in "reports", named by the time (UTC); say
/// where in a notice. Off the core's thread.
pub fn save_report(shared: &SharedState, text: String) {
    let shared = std::sync::Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let folder = {
            let s = lock(&shared);
            s.settings
                .path
                .as_ref()
                .and_then(|p| p.parent())
                .map(|p| p.join("reports"))
        };
        let message = match folder {
            None => "Couldn't save the report: no settings folder.".to_string(),
            Some(folder) => {
                let path = folder.join(format!("report-{}.txt", utc_stamp()));
                // The core's log goes last, for what went wrong in the background.
                let text = format!("{text}\n\nCore log (UTC):\n{}", crate::logging::recent());
                match std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, text)) {
                    Ok(()) => format!("Report saved: {}", path.display()),
                    Err(e) => format!("Couldn't save the report: {e}"),
                }
            }
        };
        lock(&shared).notice(message);
    });
}

/// The time now as "20261021-153012" (UTC).
pub(crate) fn utc_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    stamp(secs)
}

/// Seconds since 1970 as "YYYYMMDD-HHMMSS" (UTC).
fn stamp(secs: u64) -> String {
    let t = units::calendar::Utc::from_unix(i64::try_from(secs).unwrap_or(i64::MAX));
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    )
}

/// The disk holding the charts: its free and total bytes.
fn chart_disk(charts_dir: Option<&std::path::Path>) -> Option<(u64, u64)> {
    // Absolute: a relative folder matches no disk (and unlike canonicalize, this adds no
    // Windows "\\?\" prefix, which would match no mount point either).
    let dir = std::path::absolute(charts_dir?).ok()?;
    // The one whose mount point is the longest prefix.
    Disks::new_with_refreshed_list()
        .iter()
        .filter(|d| dir.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| (d.available_space(), d.total_space()))
}

/// How full the charts' disk is, 0 to 1.
fn disk_used(charts_dir: Option<&std::path::Path>) -> Option<f64> {
    let (free, total) = chart_disk(charts_dir)?;
    (total > 0).then(|| 1.0 - free as f64 / total as f64)
}

/// The board's model, where the device tree has one (a Raspberry Pi).
fn device_model() -> Option<String> {
    let raw = std::fs::read("/proc/device-tree/model").ok()?;
    let model = String::from_utf8_lossy(&raw)
        .trim_end_matches('\0')
        .trim()
        .to_string();
    (!model.is_empty()).then_some(model)
}

/// The Pi's throttling flags in words, from `vcgencmd get_throttled` ("throttled=0x50000").
/// None where there's no vcgencmd (not a Pi).
fn throttled() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let out = std::process::Command::new("vcgencmd")
        .arg("get_throttled")
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let hex = text.trim().strip_prefix("throttled=0x")?;
    Some(throttle_words(u32::from_str_radix(hex, 16).ok()?))
}

/// The flags in words: bits 0-3 now, 16-19 at some time since it started.
fn throttle_words(flags: u32) -> String {
    const WHAT: [&str; 4] = [
        "Under-voltage",
        "CPU speed capped",
        "Throttled",
        "Temperature limit",
    ];
    let mut words = Vec::new();
    for (bit, what) in WHAT.iter().enumerate() {
        if flags & (1 << bit) != 0 {
            words.push(format!("{what} now"));
        } else if flags & (1 << (bit + 16)) != 0 {
            words.push(format!("{what} has occurred"));
        }
    }
    if words.is_empty() {
        "OK".to_string()
    } else {
        words.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_flags_in_words() {
        assert_eq!(throttle_words(0), "OK");
        assert_eq!(
            throttle_words(0x50000),
            "Under-voltage has occurred, Throttled has occurred"
        );
        assert_eq!(throttle_words(0x50005), "Under-voltage now, Throttled now");
    }

    #[test]
    fn report_names_carry_the_time() {
        assert_eq!(stamp(0), "19700101-000000");
        // 2026-10-21 15:30:12 UTC.
        assert_eq!(stamp(1_792_596_612), "20261021-153012");
    }

    #[test]
    fn this_computers_values_for_the_dashboard() {
        let mut s = Sampler::new();
        let v = s.device_values(None);
        let has = |p: &str| v.iter().any(|(path, _)| path == p);
        assert!(has("environment.plotter.cpu.utilisation"), "{v:?}");
        assert!(has("environment.plotter.cpu.core.1.utilisation"), "{v:?}");
        assert!(has("environment.plotter.memory.utilisation"), "{v:?}");
        for (path, value) in &v {
            if path.ends_with("utilisation")
                && let Value::Number(n) = value
            {
                assert!((0.0..=1.0).contains(n), "{path}: {n}");
            }
        }
    }

    #[test]
    fn a_sample_has_the_basics() {
        let mut s = Sampler::new();
        let v = s.sample(None);
        assert!(v.cpus >= 1 && v.memory_total_mb > 0.0, "{v:?}");
        assert!(v.memory_app_mb.is_some_and(|m| m > 0.0), "{v:?}");
        assert_eq!(v.chart_format, enc::compile::FORMAT);
    }
}
