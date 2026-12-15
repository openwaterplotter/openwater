//! Where to import from and export to without a Save or Open dialog (ADR-0009 §4): on the Pi,
//! the F10R and Linux, the Storage page lists places in the app. A plugged-in **USB drive** or
//! **SD card** is the easy way on and off a boat computer; **This device** is the user's home,
//! opened at the folder for files (setting "files.folder", `Documents/OpenWater` to start).
//! Each place's folders can be gone into and out of, never above its top. Windows uses the
//! system's dialogs instead, and Android will use its file picker.
//!
//! Drives are found with `lsblk` and mounted with `udisksctl` (udisks2), as a desktop's file
//! manager would; a kiosk has no desktop to do it, and its user needs permission
//! (tools/pi/deb/50-openwater-drives.rules). A drive the app mounted is unmounted when the
//! place list closes, so it can be taken out straight after an export. One a desktop mounted
//! is left as it was. The disk the system runs from (the Pi's own SD card, a USB SSD it boots
//! from) and built-in storage (the F10R's eMMC) are never offered.
//!
//! Drives are only looked for while a shell asks (`places_watch`: the list is open).

use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::{SharedState, lock, transfer};

/// While the list is open, drives are looked for this often.
const REFRESH: Duration = Duration::from_secs(2);
/// At most this many folders, and files, are listed.
const MOST: usize = 500;
/// The id of this device's place.
pub const DEVICE: &str = "device";

/// What the shells see while the list is open.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PlacesView {
    /// This device first, then each drive.
    pub places: Vec<Place>,
    /// The place showing, by id.
    pub open: String,
    /// The folder showing, from the place's top ("Documents/OpenWater"; "" at the top).
    pub folder: String,
    /// The same in full, to remember (setting "files.folder").
    pub path: String,
    /// Its folders, A to Z.
    pub folders: Vec<String>,
    /// Its GPX files, newest first.
    pub files: Vec<FileItem>,
    /// A drive is being opened.
    pub busy: bool,
    /// The drive showing could only be opened to read: a Windows drive taken out without
    /// ejecting it, which Linux won't write to. Nothing can be exported to it.
    pub read_only: bool,
    /// Why the last thing didn't work, in plain words, and what the system said.
    pub error: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Place {
    /// "device", or the drive's device ("/dev/sda1").
    pub id: String,
    /// "device", "usb" or "sd" (an SD card in the device's own slot).
    pub kind: &'static str,
    /// The drive's own name, if it has one ("SANDISK").
    pub label: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileItem {
    pub name: String,
    /// For `import_read`.
    pub path: String,
    pub size_bytes: u64,
    pub modified_unix: f64,
}

/// What the core keeps.
#[derive(Debug, Default)]
pub struct PlacesState {
    /// Some while the list is open.
    pub view: Option<PlacesView>,
    /// The top of this device's place, and the folder it opens at.
    home: Option<PathBuf>,
    start: Option<PathBuf>,
    drives: Vec<Drive>,
    /// The open place's top, and the folder showing.
    root: PathBuf,
    dir: PathBuf,
    /// Drives the app mounted, to unmount when the list closes; those only to read.
    mounted: Vec<String>,
    read_only: Vec<String>,
    /// Look for drives at the next tick.
    stale: bool,
    /// What an export to a drive said, to say again with "take it out" once it's unmounted.
    exported: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Drive {
    device: String,
    label: String,
    size: u64,
    mount: Option<PathBuf>,
    /// In an SD card slot (not a USB card reader, which is "usb").
    sd: bool,
    /// "vfat", "exfat", "ntfs"...
    fstype: String,
}

/// Look for drives while the list is open. Only on Linux.
pub async fn watch(shared: SharedState) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut tick = crate::clock::every(Duration::from_millis(250));
    let mut last: Option<std::time::Instant> = None;
    loop {
        tick.tick().await;
        {
            let s = lock(&shared);
            if s.places.view.is_none()
                || (!s.places.stale && last.is_some_and(|t| t.elapsed() < REFRESH))
            {
                continue;
            }
        }
        last = Some(std::time::Instant::now());
        let mut found = tokio::task::spawn_blocking(drives)
            .await
            .unwrap_or_default();
        let gone_open = {
            let mut s = lock(&shared);
            s.places.stale = false;
            let p = &mut s.places;
            // lsblk may have looked just before the app mounted a drive: keep where it went.
            for f in found.iter_mut().filter(|f| f.mount.is_none()) {
                if p.mounted.contains(&f.device) {
                    f.mount = p
                        .drives
                        .iter()
                        .find(|d| d.device == f.device)
                        .and_then(|d| d.mount.clone());
                }
            }
            p.mounted.retain(|d| found.iter().any(|f| f.device == *d));
            let mounted = p.mounted.clone();
            p.read_only.retain(|d| mounted.contains(d));
            p.drives = found;
            let Some(view) = p.view.as_mut() else {
                continue;
            };
            view.places = places_of(&p.drives);
            // The drive showing was taken out: back to this device.
            view.open != DEVICE && !view.places.iter().any(|x| x.id == view.open)
        };
        if gone_open {
            open(&shared, DEVICE.to_string());
        }
    }
}

fn places_of(drives: &[Drive]) -> Vec<Place> {
    std::iter::once(Place {
        id: DEVICE.to_string(),
        kind: "device",
        label: String::new(),
        size_bytes: 0,
    })
    .chain(drives.iter().map(|d| Place {
        id: d.device.clone(),
        kind: if d.sd { "sd" } else { "usb" },
        label: d.label.clone(),
        size_bytes: d.size,
    }))
    .collect()
}

/// The list opened (`home`: the top of this device's place; `folder`: where it opens) or
/// closed. Closed: drives the app mounted are unmounted.
pub fn set_watching(shared: &SharedState, on: bool, home: Option<String>, folder: Option<String>) {
    if on {
        {
            let mut s = lock(shared);
            let p = &mut s.places;
            if let Some(home) = home.filter(|h| !h.is_empty()) {
                p.home = Some(PathBuf::from(home));
            }
            p.start = folder.filter(|f| !f.is_empty()).map(PathBuf::from);
            p.stale = true;
            p.view = Some(PlacesView {
                places: places_of(&p.drives),
                open: DEVICE.to_string(),
                ..PlacesView::default()
            });
        }
        open(shared, DEVICE.to_string());
        return;
    }
    let (mounted, exported) = {
        let mut s = lock(shared);
        s.places.view = None;
        s.places.read_only.clear();
        (
            std::mem::take(&mut s.places.mounted),
            s.places.exported.take(),
        )
    };
    if mounted.is_empty() {
        return;
    }
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let unmounted = tokio::task::spawn_blocking(move || {
            mounted
                .iter()
                .map(|d| udisksctl(&["unmount", "-b", d]))
                .all(|r| r.is_ok())
        })
        .await
        .unwrap_or(false);
        let mut s = lock(&shared);
        if let Some(text) = exported {
            s.notice(if unmounted {
                format!("{text}. You can take out the drive now.")
            } else {
                format!("{text}. Wait a moment before taking out the drive.")
            });
        }
    });
}

/// Show a place: this device at the folder for files, or a drive at its top, mounted first if
/// need be.
pub fn open(shared: &SharedState, id: String) {
    let (drive, home, start) = {
        let mut s = lock(shared);
        let p = &mut s.places;
        let drive = p.drives.iter().find(|d| d.device == id).cloned();
        let Some(view) = p.view.as_mut() else {
            return;
        };
        // Only this device or a drive found: never a device a command made up.
        if id != DEVICE && drive.is_none() {
            return;
        }
        view.open = id.clone();
        view.folder.clear();
        view.path.clear();
        view.folders.clear();
        view.files.clear();
        view.error = None;
        view.detail = None;
        view.read_only = p.read_only.contains(&id);
        view.busy = drive.as_ref().is_some_and(|d| d.mount.is_none());
        (drive, p.home.clone(), p.start.clone())
    };
    /// Where a place opened.
    struct Opened {
        root: PathBuf,
        dir: PathBuf,
        /// The app mounted it just now; only to read.
        mounted_now: bool,
        read_only: bool,
    }
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let outcome = tokio::task::spawn_blocking(move || -> Result<Opened, Failure> {
            match drive {
                None => {
                    let home = home.ok_or_else(|| {
                        Failure::plain("There's no folder for files on this device.")
                    })?;
                    let at = start
                        .filter(|f| f.starts_with(&home) && f.is_dir())
                        .unwrap_or_else(|| home.clone());
                    Ok(Opened {
                        root: home,
                        dir: at,
                        mounted_now: false,
                        read_only: false,
                    })
                }
                Some(Drive { mount: Some(m), .. }) => Ok(Opened {
                    root: m.clone(),
                    dir: m,
                    mounted_now: false,
                    read_only: false,
                }),
                Some(d) => mount(&d.device, &d.fstype).map(|(m, read_only)| Opened {
                    root: m.clone(),
                    dir: m,
                    mounted_now: true,
                    read_only,
                }),
            }
        })
        .await
        .unwrap_or_else(|_| Err(Failure::plain("Couldn't open it.")));
        match outcome {
            Ok(o) => {
                {
                    let mut s = lock(&shared);
                    let p = &mut s.places;
                    if o.mounted_now {
                        p.mounted.push(id.clone());
                        if o.read_only {
                            p.read_only.push(id.clone());
                        }
                        if let Some(d) = p.drives.iter_mut().find(|d| d.device == id) {
                            d.mount = Some(o.root.clone());
                        }
                    }
                    if !p.view.as_ref().is_some_and(|v| v.open == id) {
                        return;
                    }
                    p.root = o.root;
                    if let Some(view) = p.view.as_mut() {
                        view.busy = false;
                        view.read_only = o.read_only;
                    }
                }
                show(&shared, o.dir);
            }
            Err(f) => {
                let mut s = lock(&shared);
                if let Some(view) = s.places.view.as_mut().filter(|v| v.open == id) {
                    view.busy = false;
                    view.error = Some(f.words);
                    view.detail = f.detail;
                }
            }
        }
    });
}

/// Into a folder of the one showing (its name), or up one (".."), not above the place's top.
pub fn folder(shared: &SharedState, into: &str) {
    let next = {
        let s = lock(shared);
        let p = &s.places;
        if p.view.as_ref().is_none_or(|v| v.busy) {
            return;
        }
        step(&p.root, &p.dir, into)
    };
    if let Some(next) = next {
        show(shared, next);
    }
}

/// Where going `into` from `dir` leads, inside `root`; None if nowhere.
fn step(root: &Path, dir: &Path, into: &str) -> Option<PathBuf> {
    if into == ".." {
        return (dir != root)
            .then(|| dir.parent())
            .flatten()
            .filter(|up| up.starts_with(root))
            .map(Path::to_path_buf);
    }
    // One folder's name, nothing that climbs or jumps elsewhere.
    let mut parts = Path::new(into).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(_)), None) if !into.contains(['/', '\\']) => {}
        _ => return None,
    }
    let next = dir.join(into);
    next.is_dir().then_some(next)
}

/// Show `dir`'s folders and files (listed off the core's thread).
fn show(shared: &SharedState, dir: PathBuf) {
    {
        let mut s = lock(shared);
        let p = &mut s.places;
        p.dir = dir.clone();
        let folder = relative(&p.root, &dir);
        let Some(view) = p.view.as_mut() else {
            return;
        };
        view.folder = folder;
        view.path = dir.to_string_lossy().into_owned();
        view.folders.clear();
        view.files.clear();
        view.error = None;
        view.detail = None;
    }
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let list_dir = dir.clone();
        let (folders, files) = tokio::task::spawn_blocking(move || listing(&list_dir))
            .await
            .unwrap_or_default();
        let mut s = lock(&shared);
        if s.places.dir != dir {
            return;
        }
        if let Some(view) = s.places.view.as_mut() {
            view.folders = folders;
            view.files = files;
        }
    });
}

/// `dir` from `root`, with "/" between folders.
fn relative(root: &Path, dir: &Path) -> String {
    dir.strip_prefix(root)
        .map(|r| {
            r.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

/// Export into the folder showing, as `name` (".gpx" added, or ".owdash" for dashboards;
/// " (2)" if there's one already).
pub fn export(
    shared: &SharedState,
    name: &str,
    routes: &[String],
    tracks: &[String],
    markers: &[usize],
    dashboards: &[serde_json::Value],
    now_unix: f64,
) {
    let extension = if dashboards.is_empty() {
        "gpx"
    } else {
        settings::dashfile::EXTENSION
    };
    let (id, dir) = {
        let s = lock(shared);
        let Some(view) = s
            .places
            .view
            .as_ref()
            .filter(|v| !v.busy && !v.read_only && !v.path.is_empty())
        else {
            return;
        };
        (view.open.clone(), s.places.dir.clone())
    };
    let stem = name.trim().trim_end_matches(&format!(".{extension}"));
    let stem = crate::saved::clean_for_file(stem);
    let stem = if stem.is_empty() {
        "OpenWater".to_string()
    } else {
        stem
    };
    let stem = crate::saved::unique_stem(&dir, &stem);
    let before = lock(shared).notice.as_ref().map(|n| n.seq);
    transfer::export(
        shared,
        &dir.join(format!("{stem}.{extension}")),
        routes,
        tracks,
        markers,
        dashboards,
        now_unix,
    );
    let mut s = lock(shared);
    // Exported to a drive: say so again, with "take it out", once it's unmounted.
    let said = s
        .notice
        .as_ref()
        .filter(|n| Some(n.seq) != before)
        .map(|n| n.text.clone());
    if id != DEVICE && s.places.mounted.contains(&id) {
        s.places.exported = said;
    }
    drop(s);
    show(shared, dir);
}

// ---- The system (blocking: called off the core's thread) ----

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

fn udisksctl(args: &[&str]) -> Result<String, Failure> {
    let out = Command::new("udisksctl")
        .args(args)
        .arg("--no-user-interaction")
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| Failure {
            words: "Drives can't be opened on this device.".to_string(),
            detail: Some(e.to_string()),
        })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let message = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let words = if message.contains("NotAuthorized") {
            "This device doesn't let the app open drives."
        } else {
            "Couldn't open the drive."
        };
        Err(Failure {
            words: words.to_string(),
            detail: Some(message),
        })
    }
}

/// Mount a drive; where it went, and whether only to read. A Windows (NTFS) drive taken out
/// without ejecting it is marked "dirty", and Linux won't write to it: it's opened to read then,
/// so its files can still be imported.
fn mount(device: &str, fstype: &str) -> Result<(PathBuf, bool), Failure> {
    let read_only = match udisksctl(&["mount", "-b", device]) {
        Ok(_) => false,
        Err(e) if fstype.starts_with("ntfs") => {
            udisksctl(&["mount", "-b", device, "-o", "ro"]).map_err(|_| e)?;
            true
        }
        Err(e) => return Err(e),
    };
    drives()
        .into_iter()
        .find(|d| d.device == device)
        .and_then(|d| d.mount)
        .map(|m| (m, read_only))
        .ok_or_else(|| Failure::plain("Couldn't open the drive."))
}

/// The drives plugged in that hold files (a partition, or a whole drive without any).
fn drives() -> Vec<Drive> {
    Command::new("lsblk")
        .args([
            "-J",
            "-b",
            "-o",
            "PATH,PKNAME,LABEL,SIZE,FSTYPE,MOUNTPOINT,TRAN,TYPE",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| drives_from(&String::from_utf8_lossy(&o.stdout), is_sd_card))
        .unwrap_or_default()
}

/// An SD card in a slot ("mmcblk1"), not built-in eMMC, which is on the same bus.
fn is_sd_card(disk: &str) -> bool {
    std::fs::read_to_string(format!("/sys/block/{disk}/device/type"))
        .is_ok_and(|t| t.trim() == "SD")
}

#[derive(Debug, Deserialize)]
struct Lsblk {
    #[serde(default)]
    blockdevices: Vec<Block>,
}

#[derive(Debug, Deserialize)]
struct Block {
    path: Option<String>,
    pkname: Option<String>,
    label: Option<String>,
    size: Option<serde_json::Value>,
    fstype: Option<String>,
    mountpoint: Option<String>,
    tran: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    children: Vec<Block>,
}

/// Mounted where only the system mounts (the root, /boot, swap), not where drives go.
fn system_mount(m: &str) -> bool {
    m == "[SWAP]"
        || (m.starts_with('/')
            && m != "/mnt"
            && !["/media/", "/run/media/", "/mnt/"]
                .iter()
                .any(|p| m.starts_with(p)))
}

/// From `lsblk -J`'s output, flat or as a tree: the partitions (or whole drives) with files on
/// a USB drive, or on an SD card (`is_sd`, by disk name), but none on a disk the system runs
/// from.
fn drives_from(json: &str, is_sd: impl Fn(&str) -> bool) -> Vec<Drive> {
    let Ok(l) = serde_json::from_str::<Lsblk>(json) else {
        return Vec::new();
    };
    fn base(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }
    // Each block with the name of the disk it's on.
    fn walk<'a>(blocks: &'a [Block], top: Option<&str>, out: &mut Vec<(&'a Block, String)>) {
        for b in blocks {
            let own = b.path.as_deref().map(base).unwrap_or_default();
            let disk = top
                .map(str::to_string)
                .or_else(|| b.pkname.clone())
                .unwrap_or_else(|| own.to_string());
            out.push((b, disk.clone()));
            walk(&b.children, Some(&disk), out);
        }
    }
    let mut flat = Vec::new();
    walk(&l.blockdevices, None, &mut flat);
    // The blocks on one disk.
    fn on<'a>(
        flat: &'a [(&'a Block, String)],
        disk: &'a str,
    ) -> impl Iterator<Item = &'a Block> + 'a {
        flat.iter().filter(move |(_, d)| d == disk).map(|(b, _)| *b)
    }
    let tran_of = |disk: &str| {
        on(&flat, disk)
            .find(|b| b.path.as_deref().map(base) == Some(disk))
            .and_then(|b| b.tran.clone())
            .or_else(|| on(&flat, disk).find_map(|b| b.tran.clone()))
    };
    let system =
        |disk: &str| on(&flat, disk).any(|b| b.mountpoint.as_deref().is_some_and(system_mount));
    flat.iter()
        .filter(|(b, _)| {
            matches!(b.kind.as_deref(), Some("part" | "disk"))
                && b.fstype
                    .as_deref()
                    .is_some_and(|f| !f.is_empty() && f != "swap" && !f.starts_with("crypto"))
        })
        .filter_map(|(b, disk)| {
            let sd = match tran_of(disk).as_deref() {
                Some("usb") => false,
                Some("mmc") if is_sd(disk) => true,
                _ => return None,
            };
            if system(disk) {
                return None;
            }
            Some(Drive {
                device: b.path.clone()?,
                label: b.label.clone().unwrap_or_default(),
                size: match &b.size {
                    Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
                    Some(serde_json::Value::String(s)) => s.parse().unwrap_or(0),
                    _ => 0,
                },
                mount: b
                    .mountpoint
                    .as_deref()
                    .filter(|m| m.starts_with('/'))
                    .map(PathBuf::from),
                sd,
                fstype: b.fstype.clone().unwrap_or_default(),
            })
        })
        .collect()
}

/// `dir`'s folders (A to Z) and GPX files (newest first). Hidden and system folders are
/// skipped.
fn listing(dir: &Path) -> (Vec<String>, Vec<FileItem>) {
    let mut folders = Vec::new();
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (folders, files);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.')
            || name.starts_with('$')
            || name == "System Volume Information"
            || name == "lost+found"
        {
            continue;
        }
        let path = entry.path();
        // Through a link to a folder too (metadata follows it).
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            if folders.len() < MOST {
                folders.push(name);
            }
        } else if files.len() < MOST
            && path.extension().is_some_and(|e| {
                e.eq_ignore_ascii_case("gpx")
                    || e.eq_ignore_ascii_case(settings::dashfile::EXTENSION)
                    || crate::pictures::is_picture_extension(e)
            })
        {
            files.push(FileItem {
                name,
                path: path.to_string_lossy().into_owned(),
                size_bytes: meta.len(),
                modified_unix: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0.0, |d| d.as_secs_f64()),
            });
        }
    }
    folders.sort_by_key(|f| f.to_lowercase());
    files.sort_by(|a, b| {
        b.modified_unix
            .total_cmp(&a.modified_unix)
            .then_with(|| a.name.cmp(&b.name))
    });
    (folders, files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_drives_are_found_and_the_systems_sd_card_isnt() {
        // The Pi 4's SD card (the system's: "/" is on it) and a USB stick with one partition,
        // flat as lsblk 2.41 gives it.
        let json = r#"{"blockdevices":[
            {"path":"/dev/mmcblk0","pkname":null,"label":null,"size":15931539456,
             "fstype":null,"mountpoint":null,"tran":"mmc","type":"disk"},
            {"path":"/dev/mmcblk0p1","pkname":"mmcblk0","label":"bootfs","size":536870912,
             "fstype":"vfat","mountpoint":"/boot/firmware","tran":"mmc","type":"part"},
            {"path":"/dev/mmcblk0p2","pkname":"mmcblk0","label":"rootfs","size":15386279936,
             "fstype":"ext4","mountpoint":"/","tran":"mmc","type":"part"},
            {"path":"/dev/sda","pkname":null,"label":null,"size":31042043904,"fstype":null,
             "mountpoint":null,"tran":"usb","type":"disk"},
            {"path":"/dev/sda1","pkname":"sda","label":"SANDISK","size":31040995328,
             "fstype":"vfat","mountpoint":null,"tran":null,"type":"part"},
            {"path":"/dev/zram0","label":"zram0","size":1933574144,"fstype":"swap",
             "mountpoint":"[SWAP]","tran":null,"type":"disk"}]}"#;
        let d = drives_from(json, |_| true);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].device, "/dev/sda1");
        assert_eq!(d[0].label, "SANDISK");
        assert_eq!(d[0].size, 31040995328);
        assert_eq!(d[0].mount, None);
        assert!(!d[0].sd);
    }

    #[test]
    fn an_sd_card_in_a_slot_is_found_but_not_built_in_storage() {
        // A laptop's SD slot (mmcblk1, mounted by its desktop) and an F10R's eMMC (mmcblk2,
        // with Android's partitions); the system on an SSD.
        let json = r#"{"blockdevices":[
            {"path":"/dev/nvme0n1p2","pkname":"nvme0n1","size":500000000000,"fstype":"ext4",
             "mountpoint":"/","tran":"nvme","type":"part"},
            {"path":"/dev/mmcblk1p1","pkname":"mmcblk1","label":"CAMERA","size":64000000000,
             "fstype":"exfat","mountpoint":"/media/me/CAMERA","tran":"mmc","type":"part"},
            {"path":"/dev/mmcblk2p9","pkname":"mmcblk2","label":"userdata","size":20000000000,
             "fstype":"ext4","mountpoint":null,"tran":"mmc","type":"part"}]}"#;
        let d = drives_from(json, |disk| disk == "mmcblk1");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].device, "/dev/mmcblk1p1");
        assert!(d[0].sd);
        assert_eq!(d[0].mount.as_deref(), Some(Path::new("/media/me/CAMERA")));
    }

    #[test]
    fn a_usb_disk_the_system_runs_from_isnt_offered() {
        // A Pi 5 started from a USB SSD.
        let json = r#"{"blockdevices":[{"path":"/dev/sda","size":"256000000000","tran":"usb",
            "type":"disk","children":[
              {"path":"/dev/sda1","size":"536870912","fstype":"vfat","mountpoint":"/boot/firmware","type":"part"},
              {"path":"/dev/sda2","size":"255000000000","fstype":"ext4","mountpoint":"/","type":"part"}]}]}"#;
        assert!(drives_from(json, |_| false).is_empty());
    }

    #[test]
    fn a_tree_and_older_lsblk_are_read_too() {
        // Children under their disk, sizes as strings (older lsblk), mounted by a desktop.
        let json = r#"{"blockdevices":[{"path":"/dev/sdb","size":"8000000000","tran":"usb",
            "type":"disk","children":[{"path":"/dev/sdb1","label":"BOAT","size":"7999000000",
            "fstype":"exfat","mountpoint":"/media/pi/BOAT","type":"part"}]}]}"#;
        let d = drives_from(json, |_| false);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].size, 7999000000);
        assert_eq!(d[0].mount.as_deref(), Some(Path::new("/media/pi/BOAT")));
    }

    #[test]
    fn nonsense_finds_nothing() {
        for bad in [
            "",
            "{",
            "[]",
            r#"{"blockdevices":7}"#,
            r#"{"blockdevices":[{"path":3}]}"#,
        ] {
            assert!(drives_from(bad, |_| true).is_empty(), "{bad}");
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("chartcore-places-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_folder_lists_its_folders_and_gpx_files() {
        let dir = scratch("list");
        std::fs::create_dir_all(dir.join("Garmin/GPX")).unwrap();
        std::fs::create_dir_all(dir.join("apps")).unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        std::fs::write(dir.join("old.gpx"), "x").unwrap();
        std::fs::write(dir.join("new.GPX"), "x").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::write(dir.join("Garmin/GPX/Current.gpx"), "x").unwrap();
        let old = std::fs::File::options()
            .write(true)
            .open(dir.join("old.gpx"))
            .unwrap();
        old.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000))
            .unwrap();
        let (folders, files) = listing(&dir);
        assert_eq!(folders, ["apps", "Garmin"]);
        let names: Vec<String> = files.into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["new.GPX", "old.gpx"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn folders_are_gone_into_and_out_of_but_never_above_the_top() {
        let root = scratch("step");
        std::fs::create_dir_all(root.join("Documents/OpenWater")).unwrap();
        std::fs::write(root.join("file.gpx"), "x").unwrap();
        let docs = step(&root, &root, "Documents").unwrap();
        assert_eq!(docs, root.join("Documents"));
        assert_eq!(step(&root, &docs, ".."), Some(root.clone()));
        assert_eq!(step(&root, &root, ".."), None);
        for bad in [
            "",
            ".",
            "..x/..",
            "../..",
            "Documents/OpenWater",
            "/etc",
            "file.gpx",
            "nope",
        ] {
            assert_eq!(step(&root, &root, bad), None, "{bad}");
        }
        assert_eq!(
            relative(&root, &docs.join("OpenWater")),
            "Documents/OpenWater"
        );
        assert_eq!(relative(&root, &root), "");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
