//! The chart manager inside the running core (FR-ACQ-013, FR-CUR): commands in, state out,
//! like everything else (hard rule 4). Slow work (the catalogue, downloads, installs and
//! building the chart set) runs on Tokio's blocking threads, so the map never waits for it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use charts::{Area, AreaChart, CatalogueCell, Pos, Status, Store, band_name, catalogue, chartset};
use charts::{InstalledCell, download, install};
use serde::Serialize;

use crate::{SharedState, lock, metered};

const NOAA_CATALOGUE: &str = "https://charts.noaa.gov/ENCs/ENCProdCat.xml";
/// FR-CUR-001: look for new editions when the last check is older than this.
const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);
const DAY: u64 = 24 * 3600;

/// The chart manager's part of the shared state.
#[derive(Debug, Default)]
pub struct ChartsState {
    dir: Option<PathBuf>,
    /// Shared, so a job can take the ~2,000-cell catalogue without copying it or holding the
    /// lock.
    catalogue: Arc<Vec<CatalogueCell>>,
    checked: Option<SystemTime>,
    area: Option<Area>,
    /// The area's charts, worked out again whenever the area, catalogue or installed set
    /// changes (not on every state read).
    list: Vec<AreaChart>,
    installed_count: usize,
    installed_size: u64,
    /// Every installed chart with its status against the catalogue, wherever it is: the
    /// FR-CUR-003 indicator is about all of them, not just the chart manager's area.
    installed_status: Vec<AreaChart>,
    /// The installed charts by title, for Storage (see [`ChartsView::on_device`]).
    on_device: Vec<OnDevice>,
    job: Option<Job>,
    cancel: Arc<AtomicBool>,
    /// The running job may use a metered connection: the user said yes to it.
    once: bool,
    /// It was stopped because the connection became metered.
    stopped_metered: bool,
    /// The daily check is due, and waits for a connection that isn't metered.
    check_waiting: bool,
    last_error: Option<String>,
    /// The chart set to show, e.g. "chartset-3"; a new name means "reload the chart".
    chartset: Option<String>,
    /// Bumped when the coverage outlines change (area, catalogue or installed charts).
    coverage_version: u64,
    /// The world minus where the user has charts, as GeoJSON (see `charts::footprint`), and
    /// what it was worked out from, so it's only redone when that changes.
    veil_json: Arc<String>,
    veil_of: (usize, Vec<(String, u32, u32)>),
    veil_version: u64,
    offer: OfferState,
}

/// A running job, for the progress line.
#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub kind: JobKind,
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// The chart being worked on, by title.
    pub current: String,
}

/// The charts folder, once one is open.
pub fn charts_dir(s: &ChartsState) -> Option<PathBuf> {
    s.dir.clone()
}

pub fn chartset_path(s: &ChartsState) -> Option<PathBuf> {
    Some(chartset::path(s.dir.as_deref()?, s.chartset.as_deref()?))
}

/// For other modules' tests: the chart set `name` in `dir` is in use.
#[cfg(test)]
pub fn set_chartset(s: &mut ChartsState, dir: &std::path::Path, name: &str) {
    s.dir = Some(dir.to_path_buf());
    s.chartset = Some(name.to_string());
}

/// Use `dir` as the charts folder: load the saved catalogue and installed charts, and
/// check for new editions if the last check is more than a day old (FR-CUR-001).
pub fn open(shared: &SharedState, dir: PathBuf) {
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        if let Err(e) = std::fs::create_dir_all(dir.join("downloads")) {
            log::warn!("couldn't make the charts' downloads folder: {e}");
        }
        chartset::remove_old(&dir);
        // The chart set first, so the map shows it at once; then the catalogue (~10 MB).
        {
            let mut s = lock(&shared);
            s.charts.dir = Some(dir.clone());
            s.charts.chartset = chartset::current(&dir);
        }
        refresh_list(&shared);
        // Charts compiled by an older version of the app: compile them again, so they show
        // what this one draws. Also a set that isn't made from the charts installed now: the
        // app stopped while compiling after a download. The old set stays on screen meanwhile.
        let installed = Store::open(&db_path(&dir))
            .and_then(|s| s.all())
            .unwrap_or_default();
        let current = lock(&shared).charts.chartset.clone();
        let outdated = match current.as_deref() {
            Some(name) => {
                chartset::is_outdated(&dir, name) || chartset::is_stale(&dir, name, &installed)
            }
            None => !installed.is_empty(),
        };
        if outdated {
            run_job(&shared, JobKind::Upgrade, false, |sh, dir| {
                let store = Store::open(&db_path(dir))?;
                rebuild(sh, dir, &store)
            });
        }
        let saved = catalogue_path(&dir);
        if let Ok(cells) = download::read_to_string(&saved).and_then(|t| catalogue::parse_noaa(&t))
        {
            let mut s = lock(&shared);
            s.charts.catalogue = Arc::new(cells);
            s.charts.checked = std::fs::metadata(&saved).and_then(|m| m.modified()).ok();
        }
        refresh_list(&shared);
        let stale = lock(&shared)
            .charts
            .checked
            .is_none_or(|t| t.elapsed().unwrap_or_default() > CHECK_EVERY);
        if stale {
            lock(&shared).charts.check_waiting = true;
            check_if_waiting(&shared);
        }
    });
}

/// The check of the catalogue (about 10 MB), if it's due and may be downloaded now.
pub fn check_if_waiting(shared: &SharedState) {
    {
        let mut s = lock(shared);
        if !s.charts.check_waiting || !metered::allowed(&s) || s.charts.job.is_some() {
            return;
        }
        s.charts.check_waiting = false;
    }
    spawn_job(shared, JobKind::Catalogue, false, fetch_catalogue);
}

/// The connection became metered: stop a download, unless the user said yes to it. The charts it
/// has got are kept, and a part of one; a check goes on when it may.
pub fn stop_metered(shared: &SharedState) {
    let mut s = lock(shared);
    let c = &mut s.charts;
    let Some(job) = c.job.as_ref().filter(|j| j.kind.downloads()) else {
        return;
    };
    if c.once || job.phase == Phase::Building {
        return;
    }
    if job.kind == JobKind::Catalogue {
        c.check_waiting = true;
    }
    c.stopped_metered = true;
    c.cancel.store(true, Ordering::Relaxed);
}

pub fn set_area(shared: &SharedState, area: Area) {
    lock(shared).charts.area = Some(area);
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || refresh_list(&shared));
}

pub fn refresh_catalogue(shared: &SharedState, once: bool) {
    spawn_job(shared, JobKind::Catalogue, once, fetch_catalogue);
}

/// Get everything the area needs (missing or out of date), then rebuild the chart set.
///
/// The list is worked out here from the area as it is now, not taken from the shown list:
/// the app sends a new area and "get" right after each other, and the shown list may not
/// have caught up yet.
pub fn get_area(shared: &SharedState, once: bool) {
    spawn_job(shared, JobKind::Get, once, |sh, dir| {
        let (catalogue, area) = {
            let s = lock(sh);
            (Arc::clone(&s.charts.catalogue), s.charts.area)
        };
        let Some(area) = area else { return Ok(()) };
        let installed = Store::open(&db_path(dir))?.all()?;
        let wanted: Vec<CatalogueCell> = charts::charts_for_area(&catalogue, &installed, &area)
            .into_iter()
            .filter(wanted)
            .map(|c| c.cell)
            .collect();
        install_cells(sh, dir, &wanted)
    });
}

/// Update every installed chart that has an update, inside the area or not (FR-CUR-004).
pub fn update_all(shared: &SharedState, once: bool) {
    spawn_job(shared, JobKind::Update, once, |sh, dir| {
        let catalogue = Arc::clone(&lock(sh).charts.catalogue);
        let installed = Store::open(&db_path(dir))?.all()?;
        let world = Area {
            west: -180.0,
            south: -90.0,
            east: 180.0,
            north: 90.0,
        };
        let wanted: Vec<CatalogueCell> = charts::charts_for_area(&catalogue, &installed, &world)
            .into_iter()
            .filter(|c| c.status == Status::UpdateAvailable)
            .map(|c| c.cell)
            .collect();
        install_cells(sh, dir, &wanted)
    });
}

/// Remove one installed chart (FR-CHM-004) and rebuild the chart set without it.
pub fn remove(shared: &SharedState, name: String) {
    spawn_job(shared, JobKind::Remove, false, move |sh, dir| {
        let store = Store::open(&db_path(dir))?;
        let Some(cell) = store.all()?.into_iter().find(|c| c.name == name) else {
            return Ok(());
        };
        install::uninstall(dir, &cell.name)?;
        store.remove(&cell.source, &cell.name)?;
        rebuild(sh, dir, &store)
    });
}

/// Remove the charts that are mostly in the area (the middle of their coverage in it), to
/// free space: one button for everything shown. Not the overview charts the area merely sits
/// in: they reach far beyond it.
pub fn remove_area(shared: &SharedState) {
    spawn_job(shared, JobKind::Remove, false, |sh, dir| {
        let names: Vec<String> = removable(&lock(sh).charts)
            .map(|c| c.cell.name.clone())
            .collect();
        let store = Store::open(&db_path(dir))?;
        for cell in store.all()?.into_iter().filter(|c| names.contains(&c.name)) {
            install::uninstall(dir, &cell.name)?;
            store.remove(&cell.source, &cell.name)?;
        }
        rebuild(sh, dir, &store)
    });
}

/// Remove the installed charts with this title (a row of Storage → Charts), and rebuild the
/// chart set without them.
pub fn remove_titled(shared: &SharedState, title: String) {
    spawn_job(shared, JobKind::Remove, false, move |sh, dir| {
        let names: Vec<String> = lock(sh)
            .charts
            .on_device
            .iter()
            .find(|d| d.title == title)
            .map(|d| d.names.clone())
            .unwrap_or_default();
        if names.is_empty() {
            return Ok(());
        }
        let store = Store::open(&db_path(dir))?;
        for cell in store.all()?.into_iter().filter(|c| names.contains(&c.name)) {
            install::uninstall(dir, &cell.name)?;
            store.remove(&cell.source, &cell.name)?;
        }
        rebuild(sh, dir, &store)
    });
}

/// The area's installed charts whose middle is in it (see [`remove_area`]).
fn removable(s: &ChartsState) -> impl Iterator<Item = &AreaChart> {
    let area = s.area;
    s.list.iter().filter(move |c| {
        c.installed.is_some()
            && area.is_some_and(|a| {
                middle(&c.cell.coverage).is_some_and(|[lat, lon]| {
                    (a.south..=a.north).contains(&lat) && (a.west..=a.east).contains(&lon)
                })
            })
    })
}

/// Stop the running job after the piece it's on. Charts already installed are kept.
pub fn cancel(shared: &SharedState) {
    lock(shared).charts.cancel.store(true, Ordering::Relaxed);
}

/// What a job does; the state gives it as "catalogue", "get", ...
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    Catalogue,
    Get,
    Update,
    Remove,
    /// Charts compiled again by a newer app, to show what's new.
    Upgrade,
}

impl JobKind {
    /// Whether it uses the internet.
    fn downloads(self) -> bool {
        matches!(self, JobKind::Catalogue | JobKind::Get | JobKind::Update)
    }

    fn first_phase(self) -> Phase {
        match self {
            JobKind::Catalogue => Phase::Checking,
            JobKind::Upgrade => Phase::Building,
            JobKind::Get | JobKind::Update | JobKind::Remove => Phase::Downloading,
        }
    }
}

/// Where a job has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Checking,
    Downloading,
    Installing,
    Building,
}

/// A running job has been told to stop.
#[cfg(test)]
pub(crate) fn cancelling(c: &ChartsState) -> bool {
    c.cancel.load(Ordering::Relaxed)
}

fn spawn_job(
    shared: &SharedState,
    kind: JobKind,
    once: bool,
    f: impl FnOnce(&SharedState, &Path) -> Result<(), charts::Error> + Send + 'static,
) {
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || run_job(&shared, kind, once, f));
}

/// Run a job: one at a time (a second request while one runs is ignored), and no download over
/// a metered connection unless the setting allows it or the user did (`once`); its error, in
/// plain words, goes to `last_error`; the list is worked out again afterwards.
fn run_job(
    shared: &SharedState,
    kind: JobKind,
    once: bool,
    f: impl FnOnce(&SharedState, &Path) -> Result<(), charts::Error>,
) {
    let dir = {
        let mut s = lock(shared);
        let Some(dir) = s.charts.dir.clone() else {
            return; // no charts folder yet
        };
        if s.charts.job.is_some() {
            return;
        }
        if kind.downloads() && !once && !metered::allowed(&s) {
            s.charts.last_error = Some(metered::WAITING.to_string());
            return;
        }
        s.charts.once = once;
        s.charts.stopped_metered = false;
        s.charts.cancel.store(false, Ordering::Relaxed);
        s.charts.last_error = None;
        s.charts.job = Some(Job {
            kind,
            phase: kind.first_phase(),
            done: 0,
            total: 0,
            bytes_done: 0,
            bytes_total: 0,
            current: String::new(),
        });
        dir
    };
    let result = f(shared, &dir);
    {
        let mut s = lock(shared);
        s.charts.job = None;
        let lost_wifi = s.charts.stopped_metered;
        s.charts.last_error = result.err().map(|e| match e {
            charts::Error::Cancelled if lost_wifi && kind == JobKind::Catalogue => {
                metered::WAITING.to_string()
            }
            charts::Error::Cancelled if lost_wifi => {
                "Stopped: Wi-Fi was lost. Charts already downloaded are kept.".to_string()
            }
            charts::Error::Cancelled => "Stopped. Charts already downloaded are kept.".to_string(),
            charts::Error::Download(ref m) if untrusted(m).is_some() => {
                untrusted(m).unwrap_or_default().to_string()
            }
            charts::Error::Download(_) if kind == JobKind::Catalogue => {
                "Couldn't reach NOAA to check for new charts. Is the internet connected?"
                    .to_string()
            }
            charts::Error::Download(_) => "A download failed. Is the internet connected? \
                                           Try again to continue where it stopped."
                .to_string(),
            other => other.to_string(),
        });
    }
    refresh_list(shared);
    // Stopped for Wi-Fi, which may be back already.
    check_if_waiting(shared);
}

/// A download refused because the secure connection wasn't trusted, in plain words: the
/// internet is there, so "is it connected?" would mislead (a device whose clock is months
/// behind fails every download so). None for other failures.
fn untrusted(message: &str) -> Option<&'static str> {
    let m = message.to_lowercase();
    if m.contains("notvalidyet") || m.contains("not valid yet") || m.contains("expired") {
        Some(
            "NOAA's secure connection was refused because this device's date and time look \
             wrong. Leave it connected to the internet for a minute so it can set its clock, \
             then try again.",
        )
    } else if m.contains("invalid peer certificate") || m.contains("unknownissuer") {
        Some(
            "The connection to NOAA wasn't trusted. A marina or café Wi-Fi that asks you to \
             sign in on a web page does this, and the plotter can't show that page: use another \
             network, such as your phone's hotspot, to download charts.",
        )
    } else {
        None
    }
}

fn fetch_catalogue(shared: &SharedState, dir: &Path) -> Result<(), charts::Error> {
    let cancel = Arc::clone(&lock(shared).charts.cancel);
    let path = catalogue_path(dir);
    // The catalogue changes daily: never resume an old partial copy of it.
    let _ = std::fs::remove_file(path.with_extension("xml.part"));
    let agent = download::agent();
    download::download(
        &agent,
        NOAA_CATALOGUE,
        &path,
        None,
        &cancel,
        &mut |done, total| {
            if let Some(job) = lock(shared).charts.job.as_mut() {
                (job.bytes_done, job.bytes_total) = (done, total);
            }
        },
    )?;
    let cells = catalogue::parse_noaa(&download::read_to_string(&path)?)?;
    let mut s = lock(shared);
    s.charts.catalogue = Arc::new(cells);
    s.charts.checked = Some(SystemTime::now());
    Ok(())
}

fn install_cells(
    shared: &SharedState,
    dir: &Path,
    cells: &[CatalogueCell],
) -> Result<(), charts::Error> {
    if cells.is_empty() {
        return Ok(());
    }
    let cancel = Arc::clone(&lock(shared).charts.cancel);
    let store = Store::open(&db_path(dir))?;
    let agent = download::agent();
    let bytes_total: u64 = cells.iter().map(|c| c.zip_size).sum();
    let set_job = |phase: Phase, done: usize, bytes_done: u64, current: &str| {
        if let Some(job) = lock(shared).charts.job.as_mut() {
            *job = Job {
                kind: job.kind,
                phase,
                done,
                total: cells.len(),
                bytes_done,
                bytes_total,
                current: current.to_string(),
            };
        }
    };
    // Overview charts first, so something useful is there early (FR-ACQ-005).
    let mut ordered: Vec<&CatalogueCell> = cells.iter().collect();
    ordered.sort_by_key(|c| (c.band, c.name.as_str()));
    let mut bytes_before = 0u64;
    let mut installed_any = false;
    let mut result = Ok(());
    for (i, c) in ordered.iter().enumerate() {
        set_job(Phase::Downloading, i, bytes_before, &c.title);
        let zip = dir.join("downloads").join(format!("{}.zip", c.name));
        let step = download::download(
            &agent,
            &c.zip_url,
            &zip,
            Some(c.zip_size),
            &cancel,
            &mut |done, _| {
                if let Some(job) = lock(shared).charts.job.as_mut() {
                    job.bytes_done = bytes_before + done;
                }
            },
        )
        .and_then(|()| {
            set_job(Phase::Installing, i, bytes_before + c.zip_size, &c.title);
            install::install_zip(&zip, c.source, &c.name, dir)
        })
        .and_then(|installed| store.put(&installed));
        if let Err(e) = step {
            result = Err(e);
            break;
        }
        let _ = std::fs::remove_file(&zip);
        bytes_before += c.zip_size;
        installed_any = true;
        // Rows turn "on this device" as charts arrive, not all at the end.
        refresh_list(shared);
    }
    // Even when stopped part way, show what did arrive.
    if installed_any {
        set_job(Phase::Building, cells.len(), bytes_before, "");
        rebuild(shared, dir, &store)?;
    }
    result
}

fn rebuild(shared: &SharedState, dir: &Path, store: &Store) -> Result<(), charts::Error> {
    let installed = store.all()?;
    let cancel = Arc::clone(&lock(shared).charts.cancel);
    // How far it's got, on the job's bar; Stop works between cells (roadmap 2b).
    let progress = |p: enc::compile::Progress| {
        if let Some(job) = lock(shared).charts.job.as_mut() {
            job.phase = Phase::Building;
            job.bytes_done = p.done as u64;
            job.bytes_total = p.total as u64;
        }
        !cancel.load(Ordering::Relaxed)
    };
    let name = if installed.is_empty() {
        None
    } else {
        let start = std::time::Instant::now();
        let set = chartset::rebuild(dir, &installed, &progress)?;
        log::info!(
            "{}: {} of {} charts converted in {:.1} s",
            set.name,
            set.updated.unwrap_or(set.cells),
            set.cells,
            start.elapsed().as_secs_f64()
        );
        for (cell, why) in &set.skipped {
            log::warn!("chart {cell} left out of the chart set: couldn't read it: {why}");
        }
        Some(set.name)
    };
    // The app shows the previous generation until it reloads; that one is removed at the
    // next start (`open`).
    let mut s = lock(shared);
    s.charts.chartset = name;
    crate::ahead::charts_changed(&mut s);
    Ok(())
}

/// Work out the area's list and the installed totals after anything changed.
fn refresh_list(shared: &SharedState) {
    let (dir, catalogue, area) = {
        let s = lock(shared);
        (
            s.charts.dir.clone(),
            Arc::clone(&s.charts.catalogue),
            s.charts.area,
        )
    };
    let Some(dir) = dir else { return };
    let installed = Store::open(&db_path(&dir))
        .and_then(|s| s.all())
        .unwrap_or_default();
    let list = area
        .map(|a| charts::charts_for_area(&catalogue, &installed, &a))
        .unwrap_or_default();
    // The veil only changes with the installed charts or the catalogue (its coverage).
    let veil_of = (
        catalogue.len(),
        installed
            .iter()
            .map(|c| (c.name.clone(), c.edition, c.update))
            .collect::<Vec<_>>(),
    );
    let new_veil = (veil_of != lock(shared).charts.veil_of).then(|| {
        let footprint = charts::footprint::installed(&catalogue, &installed);
        multipolygon_geojson(&charts::footprint::veil(&footprint))
    });
    let world = Area {
        west: -180.0,
        south: -90.0,
        east: 180.0,
        north: 90.0,
    };
    let installed_status: Vec<AreaChart> = charts::charts_for_area(&catalogue, &installed, &world)
        .into_iter()
        .filter(|c| c.installed.is_some())
        .collect();
    let on_device = on_device(&installed, &installed_status);
    let mut s = lock(shared);
    s.charts.installed_status = installed_status;
    s.charts.on_device = on_device;
    if let Some(veil) = new_veil {
        s.charts.veil_json = Arc::new(veil);
        s.charts.veil_of = veil_of;
        s.charts.veil_version += 1;
    }
    s.charts.installed_count = installed.len();
    s.charts.installed_size = installed.iter().map(|c| c.size).sum();
    s.charts.list = list;
    s.charts.coverage_version += 1;
}

/// The installed charts grouped by title, largest first. A chart the catalogue doesn't know
/// (it couldn't be read) goes by its name.
fn on_device(installed: &[InstalledCell], known: &[AreaChart]) -> Vec<OnDevice> {
    let mut by_title: BTreeMap<String, OnDevice> = BTreeMap::new();
    for c in installed {
        let title = known
            .iter()
            .find(|k| k.cell.name == c.name)
            .map_or_else(|| c.name.clone(), |k| k.cell.title.clone());
        let d = by_title.entry(title.clone()).or_insert_with(|| OnDevice {
            title,
            charts: 0,
            size: 0,
            names: Vec::new(),
        });
        d.charts += 1;
        d.size += c.size;
        d.names.push(c.name.clone());
    }
    let mut list: Vec<OnDevice> = by_title.into_values().collect();
    // Stable, so equal sizes keep the titles' alphabetical order; largest first.
    list.sort_by_key(|d| std::cmp::Reverse(d.size));
    list
}

fn multipolygon_geojson(shape: &geo::MultiPolygon<f64>) -> String {
    let ring = |r: &geo::LineString<f64>| r.0.iter().map(|c| [c.x, c.y]).collect::<Vec<_>>();
    let polygons: Vec<Vec<Vec<[f64; 2]>>> = shape
        .0
        .iter()
        .map(|p| {
            std::iter::once(ring(p.exterior()))
                .chain(p.interiors().iter().map(ring))
                .collect()
        })
        .collect();
    serde_json::json!({
        "type": "Feature",
        "properties": {},
        "geometry": { "type": "MultiPolygon", "coordinates": polygons }
    })
    .to_string()
}

fn catalogue_path(dir: &Path) -> PathBuf {
    dir.join("noaa-catalogue.xml")
}

fn db_path(dir: &Path) -> PathBuf {
    dir.join("charts.db")
}

fn wanted(c: &AreaChart) -> bool {
    matches!(c.status, Status::NotInstalled | Status::UpdateAvailable)
}

// ---- What the shells see ----

/// The chart manager's state, as the shells get it.
#[derive(Debug, Serialize)]
pub struct ChartsView {
    /// FR-CUR-003, with the reason in plain words.
    pub indicator: Light,
    pub indicator_text: String,
    /// What the user should do about it, for the app's banner; none when all is well.
    pub action: Option<Action>,
    /// The area box, [west, south, east, north].
    pub area: Option<[f64; 4]>,
    /// The area's charts by purpose, overview first, grouped by title (NOAA's grid of
    /// harbour cells repeats titles: "Seattle and Vicinity" is 11 charts).
    pub groups: Vec<Group>,
    /// NOAA's list of charts is on this device (it has been checked at least once). Without
    /// it an empty `groups` means not known yet, not that there are no charts here.
    pub listed: bool,
    /// What "Get charts" would download for the area.
    pub get_count: usize,
    pub get_size: u64,
    /// Installed charts in the area with a newer edition or update.
    pub updates: usize,
    /// What "Remove these charts" would remove (see `remove_area`), and the space it frees.
    pub remove_count: usize,
    pub remove_size: u64,
    pub installed_count: usize,
    pub installed_size: u64,
    pub job: Option<Job>,
    pub last_error: Option<String>,
    /// The chart set to show (see `chartset`), or none when nothing is installed.
    pub chartset: Option<String>,
    pub coverage_version: u64,
    /// Bumped when the veil (the world minus where the user has charts) changes.
    pub veil_version: u64,
    /// [lat, lon] where the app opens when it knows nothing better (no saved view, no
    /// position yet): the middle of the most detailed installed chart near where most of them
    /// are, so it's always the same place and always has charts.
    pub home: Option<[f64; 2]>,
    /// "Download charts?": where there are no detailed charts but some to get (see
    /// `check_offer`); none when there's nothing to ask.
    pub offer: Option<Offer>,
    /// Every installed chart, wherever it is, grouped by title, largest first: Storage →
    /// Charts, to see what takes the space and remove it.
    pub on_device: Vec<OnDevice>,
}

/// The charts' traffic light (FR-CUR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    Green,
    Yellow,
    Red,
}

/// What the banner asks the user to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// No charts yet.
    Get,
    Update,
    /// Not checked lately.
    Check,
    /// Withdrawn charts.
    Review,
}

#[derive(Debug, Clone, Serialize)]
pub struct OnDevice {
    pub title: String,
    pub charts: usize,
    /// Bytes on disk.
    pub size: u64,
    /// The cells, for removing them.
    #[serde(skip)]
    pub names: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub purpose: &'static str,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub title: String,
    pub charts: usize,
    /// The worst status among them.
    pub status: EntryStatus,
    /// Bytes to download for the missing or out-of-date ones.
    pub get_size: u64,
}

/// A row's status, best to worst: "worst" compares by this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryStatus {
    Current,
    Missing,
    Update,
    Withdrawn,
}

impl From<Status> for EntryStatus {
    fn from(status: Status) -> Self {
        match status {
            Status::UpToDate => EntryStatus::Current,
            Status::NotInstalled => EntryStatus::Missing,
            Status::UpdateAvailable => EntryStatus::Update,
            Status::Withdrawn => EntryStatus::Withdrawn,
        }
    }
}

pub fn view(s: &ChartsState) -> ChartsView {
    let age = s
        .checked
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map(|d| d.as_secs());
    let (indicator, indicator_text, action) = indicator(s, age);

    // Sorted by key: purposes overview first (band 1..6), titles alphabetically.
    let mut by_band: BTreeMap<u8, BTreeMap<&str, Entry>> = BTreeMap::new();
    for c in &s.list {
        let e = by_band
            .entry(c.cell.band)
            .or_default()
            .entry(c.cell.title.as_str())
            .or_insert_with(|| Entry {
                title: c.cell.title.clone(),
                charts: 0,
                status: EntryStatus::Current,
                get_size: 0,
            });
        e.charts += 1;
        e.status = e.status.max(c.status.into());
        if wanted(c) {
            e.get_size += c.cell.zip_size;
        }
    }
    let groups = by_band
        .into_iter()
        .map(|(band, entries)| Group {
            purpose: band_name(band),
            entries: entries.into_values().collect(),
        })
        .collect();

    ChartsView {
        indicator,
        indicator_text,
        action,
        area: s.area.map(|a| [a.west, a.south, a.east, a.north]),
        groups,
        listed: s.checked.is_some(),
        get_count: s.list.iter().filter(|c| wanted(c)).count(),
        get_size: s
            .list
            .iter()
            .filter(|c| wanted(c))
            .map(|c| c.cell.zip_size)
            .sum(),
        updates: s
            .list
            .iter()
            .filter(|c| c.status == Status::UpdateAvailable)
            .count(),
        remove_count: removable(s).count(),
        remove_size: removable(s)
            .filter_map(|c| c.installed.as_ref().map(|i| i.size))
            .sum(),
        installed_count: s.installed_count,
        installed_size: s.installed_size,
        job: s.job.clone(),
        last_error: s.last_error.clone(),
        chartset: s.chartset.clone(),
        coverage_version: s.coverage_version,
        veil_version: s.veil_version,
        home: home(&s.installed_status),
        offer: s.offer.current.clone(),
        on_device: s.on_device.clone(),
    }
}

/// See [`ChartsView::home`]: where most of the charts are (the median of their middles, which
/// one chart far away can't pull off), then the most detailed chart nearest there.
fn home(installed: &[AreaChart]) -> Option<[f64; 2]> {
    let middles: Vec<(u8, &str, [f64; 2])> = installed
        .iter()
        .filter_map(|c| Some((c.cell.band, c.cell.name.as_str(), middle(&c.cell.coverage)?)))
        .collect();
    let median = |of: fn(&[f64; 2]) -> f64| {
        let mut v: Vec<f64> = middles.iter().map(|m| of(&m.2)).collect();
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied()
    };
    let centre = [median(|p| p[0])?, median(|p| p[1])?];
    let far = |p: [f64; 2]| {
        let dx = (p[1] - centre[1]) * centre[0].to_radians().cos();
        dx * dx + (p[0] - centre[0]).powi(2)
    };
    let best = middles.iter().max_by_key(|m| m.0).map(|m| m.0)?;
    middles
        .iter()
        .filter(|m| m.0 == best)
        .min_by(|a, b| far(a.2).total_cmp(&far(b.2)).then_with(|| a.1.cmp(b.1)))
        .map(|m| m.2)
}

/// [lat, lon] of the middle of a coverage's bounding box.
fn middle(coverage: &[Vec<charts::Pos>]) -> Option<[f64; 2]> {
    let mut points = coverage.iter().flatten();
    let first = points.next()?;
    let (mut w, mut s, mut e, mut n) = (first.lon, first.lat, first.lon, first.lat);
    for p in points {
        (w, s, e, n) = (w.min(p.lon), s.min(p.lat), e.max(p.lon), n.max(p.lat));
    }
    Some([(s + n) / 2.0, (w + e) / 2.0])
}

/// FR-CUR-003. Green: checked within 7 days, nothing newer known. Yellow: updates
/// available, or not checked for 30+ days. Red: superseded (a newer edition exists) or
/// withdrawn charts in use, or not checked for 90+ days. From 7 to 30 days with nothing
/// known it stays green, with the age in the text.
///
/// Every installed chart is looked at (`installed_status`), wherever it is, not only the chart
/// manager's area.
fn indicator(s: &ChartsState, age: Option<u64>) -> (Light, String, Option<Action>) {
    if s.installed_count == 0 {
        return (
            Light::Yellow,
            "No charts installed".to_string(),
            Some(Action::Get),
        );
    }
    let installed = || {
        s.installed_status
            .iter()
            .filter_map(|c| c.installed.as_ref().map(|i| (c, i)))
    };
    let withdrawn = installed()
        .filter(|(c, _)| c.status == Status::Withdrawn)
        .count();
    let superseded = installed()
        .filter(|(c, i)| c.status == Status::UpdateAvailable && i.edition < c.cell.edition)
        .count();
    let updates = installed()
        .filter(|(c, _)| c.status == Status::UpdateAvailable)
        .count();
    let (review, update, check) = (
        Some(Action::Review),
        Some(Action::Update),
        Some(Action::Check),
    );
    match age.map(|a| a / DAY) {
        _ if withdrawn > 0 => (
            Light::Red,
            charts_text(withdrawn, "withdrawn by NOAA"),
            review,
        ),
        _ if superseded > 0 => (
            Light::Red,
            charts_text(superseded, "replaced by a new edition"),
            update,
        ),
        Some(d) if d >= 90 => (Light::Red, format!("Not checked for {d} days"), check),
        None => (
            Light::Yellow,
            "Not checked for new charts yet".to_string(),
            check,
        ),
        _ if updates > 0 => (Light::Yellow, charts_text(updates, "with updates"), update),
        Some(d) if d >= 30 => (Light::Yellow, format!("Not checked for {d} days"), check),
        Some(0) => (Light::Green, "Up to date, checked today".to_string(), None),
        Some(1) => (
            Light::Green,
            "Up to date, checked yesterday".to_string(),
            None,
        ),
        Some(d) => (
            Light::Green,
            format!("Up to date, checked {d} days ago"),
            None,
        ),
    }
}

fn charts_text(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 chart {what}")
    } else {
        format!("{n} charts {what}")
    }
}

/// The world minus where the user has charts (coastal and finer), as GeoJSON: the app
/// draws it as a light veil, so downloaded areas stand out at any zoom.
pub fn veil_geojson(s: &ChartsState) -> String {
    if s.veil_json.is_empty() {
        r#"{"type":"FeatureCollection","features":[]}"#.to_string()
    } else {
        s.veil_json.to_string()
    }
}

/// Coverage outlines of the area's charts as GeoJSON, for the chart manager's map:
/// `installed` true/false picks the colour (FR-ACQ-013), `band` lets the map show only the
/// overview outlines when zoomed out.
pub fn coverage_geojson(s: &ChartsState) -> String {
    let features: Vec<serde_json::Value> = s
        .list
        .iter()
        .flat_map(|c| {
            c.cell.coverage.iter().map(move |ring| {
                let coords: Vec<[f64; 2]> = ring.iter().map(|p| [p.lon, p.lat]).collect();
                serde_json::json!({
                    "type": "Feature",
                    "properties": {
                        "name": c.cell.name,
                        "title": c.cell.title,
                        "band": c.cell.band,
                        "installed": c.installed.is_some(),
                        "status": EntryStatus::from(c.status),
                    },
                    "geometry": { "type": "Polygon", "coordinates": [coords] }
                })
            })
        })
        .collect();
    serde_json::json!({ "type": "FeatureCollection", "features": features }).to_string()
}

// ---- "Download charts?" ----
//
// Where the map or the boat is somewhere without detailed charts on this device, but the
// catalogue has some, the shell asks whether to download them. "Not now" keeps it quiet
// within OFFER_QUIET_NM of that spot while the map or the boat stays there: sailing on in the
// area doesn't ask again, but looking elsewhere and coming back does (#62). Not asked while
// there are no charts at all (the banner says so), during a chart job, or zoomed far out.

/// Only when zoomed in to about 60 nm across or closer: further out, the middle of the map
/// says little about where the user is looking. No closer than that, as detailed charts fill in
/// the map from far out (enc::water): without them a whole bay can be empty at zoom 8.
const OFFER_MIN_ZOOM: f64 = 8.0;
/// "Not now" holds within this distance of where it was said, until the map and the boat are
/// both further away.
const OFFER_QUIET_NM: f64 = 25.0;

#[derive(Debug, Default)]
pub struct OfferState {
    /// The middle of the map and its zoom, as the shell last reported them.
    view: Option<(Pos, f64)>,
    /// Where "Not now" (or "Yes") was said, while the map or the boat is still near it.
    dismissed: Vec<Pos>,
    current: Option<Offer>,
    seq: u64,
    /// Where the last area offered began, and its number (`Offer::area`), until the map and the
    /// boat have both left it.
    area: Option<(Pos, u64)>,
    /// The map's middle when it was last zoomed in to OFFER_MIN_ZOOM or closer.
    looked: Option<Pos>,
}

/// An offer to download charts, for the shell to show until it's answered or no longer
/// applies (the map moved back over charts).
#[derive(Debug, Clone, Serialize)]
pub struct Offer {
    /// A new seq means a new offer.
    pub seq: u64,
    /// The same while the offers stay within OFFER_QUIET_NM of where the first was made: a new
    /// one means another area, to ask about again.
    pub area: u64,
    pub lat: f64,
    pub lon: f64,
    /// "map": where the map is; "boat": where the boat is.
    pub at: &'static str,
    /// Some chart is installed there already, only less detailed ones.
    pub some_installed: bool,
}

/// The shell's map has settled at `lat`, `lon`, `zoom`.
pub fn map_view(shared: &SharedState, lat: f64, lon: f64, zoom: f64) {
    let mut s = lock(shared);
    s.charts.offer.view = Some((Pos { lon, lat }, zoom));
    check_offer(&mut s);
}

/// The user answered (either way): don't ask again near there.
pub fn dismiss_offer(shared: &SharedState) {
    let mut s = lock(shared);
    if let Some(o) = s.charts.offer.current.take() {
        s.charts.offer.dismissed.push(Pos {
            lon: o.lon,
            lat: o.lat,
        });
    }
}

/// Nautical miles between two spots, near enough for "the same area".
fn nm_apart(a: Pos, b: Pos) -> f64 {
    let dlat = (a.lat - b.lat) * 60.0;
    let dlon = (a.lon - b.lon) * 60.0 * a.lat.to_radians().cos();
    dlat.hypot(dlon)
}

/// Whether "Not now" said at `spot` (or an area begun there) still holds: the map's middle (`view`) or the boat is within
/// OFFER_QUIET_NM of it. Once both have left, coming back asks again. With neither known yet,
/// it holds.
fn still_quiet(spot: Pos, view: Option<Pos>, boat: Option<Pos>) -> bool {
    let near = |at: Option<Pos>| at.is_some_and(|a| nm_apart(spot, a) < OFFER_QUIET_NM);
    (view.is_none() && boat.is_none()) || near(view) || near(boat)
}

/// The first of these positions where the catalogue has a more detailed chart than this device.
/// Whatever was answered to the offer: "Not now" is about being asked (FR-NAV-012, #48).
pub fn less_detailed_at<const N: usize>(s: &ChartsState, at: [Pos; N]) -> Option<Pos> {
    let here = charts::charts_at(&s.catalogue, &installed_cells(s), at);
    at.into_iter()
        .zip(here)
        .find(|(_, h)| h.more_available())
        .map(|(p, _)| p)
}

/// The installed charts the catalogue knows.
fn installed_cells(s: &ChartsState) -> Vec<InstalledCell> {
    s.installed_status
        .iter()
        .filter_map(|a| a.installed.clone())
        .collect()
}

/// Work out the offer again (from the map view and the boat's position).
pub fn check_offer(s: &mut crate::Shared) {
    let snap = s.vessel.snapshot(std::time::Instant::now());
    let boat = snap.fresh_position().map(|[lat, lon]| Pos { lon, lat });
    // Where the sailor was last looking and the boat last was, for "Not now" and the area: the
    // map's middle as it was last zoomed in (zoomed out, it says little, and zooming out for a
    // moment hasn't left the area), the boat's last position even if old (a fix that drops out
    // hasn't left it either).
    if let Some((p, zoom)) = s.charts.offer.view
        && zoom >= OFFER_MIN_ZOOM
    {
        s.charts.offer.looked = Some(p);
    }
    let view = s.charts.offer.looked;
    let last_boat = snap.position.as_ref().map(|p| Pos {
        lon: p.value.lon,
        lat: p.value.lat,
    });
    let o = &mut s.charts.offer;
    o.dismissed.retain(|d| still_quiet(*d, view, last_boat));
    // An area left (as "Not now" is): coming back to it is a new one, asked about again.
    if o.area
        .is_some_and(|(start, _)| !still_quiet(start, view, last_boat))
    {
        o.area = None;
    }
    let c = &s.charts;
    let quiet =
        c.dir.is_none() || c.catalogue.is_empty() || c.installed_count == 0 || c.job.is_some();
    let installed = if quiet {
        Vec::new()
    } else {
        installed_cells(c)
    };
    let near = nm_apart;
    // Where there's more detail to get, and whether there's any chart at all (the words).
    let wanted = |p: Pos| {
        let here = charts::charts_here(&c.catalogue, &installed, p);
        here.more_available()
            && !c
                .offer
                .dismissed
                .iter()
                .any(|d| near(*d, p) < OFFER_QUIET_NM)
    };
    let map = c
        .offer
        .view
        .filter(|(_, zoom)| *zoom >= OFFER_MIN_ZOOM)
        .map(|(p, _)| (p, "map"));
    let found = if quiet {
        None
    } else {
        map.into_iter()
            .chain(boat.map(|p| (p, "boat")))
            .find(|(p, _)| wanted(*p))
    };
    let o = &mut s.charts.offer;
    o.current = match (found, o.current.take()) {
        // The same offer, a little further on: keep it (no new seq, no flicker).
        (Some((p, at)), Some(cur))
            if cur.at == at
                && near(
                    p,
                    Pos {
                        lon: cur.lon,
                        lat: cur.lat,
                    },
                ) < 1.0 =>
        {
            Some(cur)
        }
        (Some((p, at)), _) => {
            o.seq += 1;
            // The same area while within OFFER_QUIET_NM of where it began: a boat sailing on
            // through it gets a new offer each mile, but not a new question (#62).
            match o.area {
                Some((start, _)) if near(start, p) < OFFER_QUIET_NM => {}
                _ => o.area = Some((p, o.seq)),
            }
            let some_installed =
                charts::charts_here(&s.charts.catalogue, &installed, p).installed_band > 0;
            Some(Offer {
                seq: o.seq,
                area: o.area.map_or(o.seq, |(_, a)| a),
                lat: p.lat,
                lon: p.lon,
                at,
                some_installed,
            })
        }
        (None, _) => None,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../testdata/noaa/ENCProdCat-puget-sound.xml");

    fn state(installed: &[(&str, u32, u32)], checked_days_ago: Option<u64>) -> ChartsState {
        let catalogue = catalogue::parse_noaa(SAMPLE).unwrap();
        let installed: Vec<InstalledCell> = installed
            .iter()
            .map(|&(name, edition, update)| InstalledCell {
                source: "noaa".into(),
                name: name.into(),
                edition,
                update,
                issue_date: String::new(),
                size: 1000,
                installed_at: String::new(),
            })
            .collect();
        let area = Area::around(
            charts::Pos {
                lon: -122.41,
                lat: 47.684,
            },
            25.0,
        );
        let world = Area {
            west: -180.0,
            south: -90.0,
            east: 180.0,
            north: 90.0,
        };
        ChartsState {
            installed_status: charts::charts_for_area(&catalogue, &installed, &world)
                .into_iter()
                .filter(|c| c.installed.is_some())
                .collect(),
            list: charts::charts_for_area(&catalogue, &installed, &area),
            installed_count: installed.len(),
            area: Some(area),
            checked: checked_days_ago
                .map(|d| SystemTime::now() - Duration::from_secs(d * DAY + 60)),
            ..ChartsState::default()
        }
    }

    fn edition_of(name: &str) -> (u32, u32) {
        let cells = catalogue::parse_noaa(SAMPLE).unwrap();
        let c = cells.iter().find(|c| c.name == name).unwrap();
        (c.edition, c.update)
    }

    #[test]
    fn removes_the_charts_mostly_in_the_area() {
        // A harbour chart in the 25 nm box at Shilshole, and the coastal chart the box sits in.
        let s = state(&[("US5SEAGK", 1, 0), ("US3WA1DF", 1, 1)], Some(1));
        let names: Vec<&str> = removable(&s).map(|c| c.cell.name.as_str()).collect();
        assert_eq!(names, ["US5SEAGK"]);
        let v = view(&s);
        assert_eq!((v.remove_count, v.remove_size), (1, 1000));
    }

    #[test]
    fn offers_charts_where_there_are_none() {
        let (ed, up) = edition_of("US5SEAGK");
        let mut shared = crate::Shared {
            charts: state(&[("US5SEAGK", ed, up)], Some(0)),
            ..Default::default()
        };
        shared.charts.catalogue = Arc::new(catalogue::parse_noaa(SAMPLE).unwrap());
        shared.charts.dir = Some(PathBuf::from("charts"));
        let look = |s: &mut crate::Shared, lat: f64, lon: f64, zoom: f64| {
            s.charts.offer.view = Some((Pos { lon, lat }, zoom));
            check_offer(s);
            s.charts.offer.current.clone()
        };
        // Shilshole: the harbour chart is installed.
        assert!(look(&mut shared, 47.684, -122.41, 12.0).is_none());
        // Tacoma: no detailed chart installed, but NOAA has some.
        let o = look(&mut shared, 47.27, -122.44, 12.0).unwrap();
        assert_eq!((o.at, o.seq), ("map", 1));
        // Panning a little keeps the same offer.
        assert_eq!(look(&mut shared, 47.271, -122.441, 12.0).unwrap().seq, 1);
        // A few miles on: a new offer, the same area.
        let o = look(&mut shared, 47.33, -122.44, 12.0).unwrap();
        assert_eq!((o.seq, o.area), (2, 1));
        // Asked from zoom 8, about 60 nm across; further out, no question.
        assert!(look(&mut shared, 47.27, -122.44, 8.0).is_some());
        assert!(look(&mut shared, 47.27, -122.44, 7.9).is_none());
        // "Not now": quiet within 25 nm of there.
        look(&mut shared, 47.27, -122.44, 12.0).unwrap();
        let shared_state = SharedState::new(std::sync::Mutex::new(std::mem::take(&mut shared)));
        dismiss_offer(&shared_state);
        let mut shared = std::mem::take(&mut *lock(&shared_state));
        assert!(look(&mut shared, 47.30, -122.45, 12.0).is_none());
        // Kansas: nothing to get, nothing to ask.
        assert!(look(&mut shared, 38.5, -98.0, 12.0).is_none());
        // Back at Tacoma after looking elsewhere: asked again, as a new area.
        let back = look(&mut shared, 47.27, -122.44, 12.0).unwrap();
        assert_ne!(back.area, o.area);
        // Zoomed out a moment and in again: the same area.
        look(&mut shared, 47.27, -122.44, 6.0);
        assert_eq!(
            look(&mut shared, 47.27, -122.44, 12.0).unwrap().area,
            back.area
        );
    }

    #[test]
    fn a_more_detailed_chart_along_the_way_whatever_was_answered() {
        let (ed, up) = edition_of("US5SEAGK");
        let mut s = state(&[("US5SEAGK", ed, up)], Some(0));
        s.catalogue = Arc::new(catalogue::parse_noaa(SAMPLE).unwrap());
        let shilshole = Pos {
            lon: -122.41,
            lat: 47.684,
        };
        let tacoma = Pos {
            lon: -122.44,
            lat: 47.27,
        };
        // On the harbor chart all the way, then off its edge.
        assert_eq!(less_detailed_at(&s, [shilshole, shilshole]), None);
        assert_eq!(less_detailed_at(&s, [shilshole, tacoma]), Some(tacoma));
        // "Not now" there: still so.
        s.offer.dismissed.push(tacoma);
        assert_eq!(less_detailed_at(&s, [shilshole, tacoma]), Some(tacoma));
    }

    #[test]
    fn a_new_chart_set_drops_what_the_last_one_lacked() {
        let less = crate::ahead::ChartsAhead {
            detail: crate::ahead::Detail::Less,
            download: Some([47.6, -122.4]),
        };
        let shared = SharedState::default();
        {
            let mut s = lock(&shared);
            s.ahead.charts = Some(less);
            s.ahead_charts = Some((less, std::time::Instant::now()));
        }
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&db_path(dir.path())).unwrap();
        rebuild(&shared, dir.path(), &store).unwrap();
        let s = lock(&shared);
        assert!(s.ahead.charts.is_none() && s.ahead_charts.is_none());
    }

    #[test]
    fn not_now_holds_while_the_map_or_the_boat_stays_in_the_area() {
        let tacoma = Pos {
            lon: -122.44,
            lat: 47.27,
        };
        let near = Pos {
            lon: -122.45,
            lat: 47.40,
        };
        let kansas = Pos {
            lon: -98.0,
            lat: 38.5,
        };
        assert!(still_quiet(tacoma, Some(near), None));
        // The map looks far away, the boat sails on in the area: still quiet.
        assert!(still_quiet(tacoma, Some(kansas), Some(near)));
        // Both away: forgotten.
        assert!(!still_quiet(tacoma, Some(kansas), Some(kansas)));
        assert!(!still_quiet(tacoma, Some(kansas), None));
        assert!(still_quiet(tacoma, None, None));
    }

    #[test]
    fn home_is_the_most_detailed_chart() {
        let (ed, up) = edition_of("US5SEAGK");
        let (ed3, up3) = edition_of("US3WA1DF");
        let home = view(&state(
            &[("US3WA1DF", ed3, up3), ("US5SEAGK", ed, up)],
            Some(0),
        ))
        .home
        .unwrap();
        // US5SEAGK (harbour, band 5) wins over the coastal chart: Seattle's waterfront.
        assert!(
            (47.5..47.8).contains(&home[0]) && (-122.5..-122.2).contains(&home[1]),
            "{home:?}"
        );
        assert_eq!(view(&state(&[], Some(0))).home, None);
    }

    #[test]
    fn listed_only_once_checked() {
        assert!(!view(&state(&[], None)).listed);
        assert!(view(&state(&[], Some(3))).listed);
    }

    #[test]
    fn indicator_follows_fr_cur_003() {
        let (ed, up) = edition_of("US5SEAGK");
        let current = [("US5SEAGK", ed, up)];
        assert_eq!(
            view(&state(&[], Some(0))).indicator_text,
            "No charts installed"
        );
        let today = view(&state(&current, Some(0)));
        assert_eq!(
            (today.indicator, today.indicator_text.as_str()),
            (Light::Green, "Up to date, checked today")
        );
        assert_eq!(view(&state(&current, Some(10))).indicator, Light::Green);
        assert_eq!(view(&state(&current, Some(30))).indicator, Light::Yellow);
        assert_eq!(view(&state(&current, Some(95))).indicator, Light::Red);
        assert_eq!(view(&state(&current, None)).indicator, Light::Yellow);

        let older_update = view(&state(&[("US5SEAGK", ed, up.saturating_sub(1))], Some(0)));
        if up > 0 {
            assert_eq!(
                (older_update.indicator, older_update.indicator_text.as_str()),
                (Light::Yellow, "1 chart with updates")
            );
        }
        let older_edition = view(&state(&[("US5SEAGK", ed - 1, 0)], Some(0)));
        assert_eq!(
            (
                older_edition.indicator,
                older_edition.indicator_text.as_str()
            ),
            (Light::Red, "1 chart replaced by a new edition")
        );

        // What the banner offers for each.
        assert_eq!(view(&state(&[], Some(0))).action, Some(Action::Get));
        assert_eq!(view(&state(&current, Some(0))).action, None);
        assert_eq!(view(&state(&current, Some(30))).action, Some(Action::Check));
        assert_eq!(older_edition.action, Some(Action::Update));
    }

    #[test]
    fn indicator_covers_charts_outside_the_area() {
        // An installed chart, with a newer edition out, nowhere near the manager's area:
        // it still turns the indicator red (FR-CUR-003 is about all installed charts).
        let catalogue = catalogue::parse_noaa(SAMPLE).unwrap();
        let area = state(&[], Some(0)).area.unwrap();
        let far = catalogue
            .iter()
            .find(|c| c.edition > 1 && !c.coverage.iter().any(|r| area.overlaps(r)))
            .expect("the sample has a chart outside the area");
        let s = state(&[(far.name.as_str(), far.edition - 1, 0)], Some(0));
        assert!(
            s.list.iter().all(|c| c.cell.name != far.name),
            "not in the area's list"
        );
        let v = view(&s);
        assert_eq!((v.indicator, v.action), (Light::Red, Some(Action::Update)));
    }

    #[test]
    fn charts_on_the_device_are_grouped_by_title_largest_first() {
        let s = state(
            &[
                ("US5SEALH", 1, 0),
                ("US5SEALI", 1, 0),
                ("US5SEAHI", 1, 0),
                ("US9GONE", 1, 0),
            ],
            Some(0),
        );
        let installed: Vec<InstalledCell> = ["US5SEALH", "US5SEALI", "US5SEAHI", "US9GONE"]
            .iter()
            .map(|n| InstalledCell {
                source: "noaa".into(),
                name: (*n).into(),
                edition: 1,
                update: 0,
                issue_date: String::new(),
                size: 1000,
                installed_at: String::new(),
            })
            .collect();
        let list = on_device(&installed, &s.installed_status);
        let rows: Vec<(&str, usize, u64)> = list
            .iter()
            .map(|d| (d.title.as_str(), d.charts, d.size))
            .collect();
        // A chart the catalogue doesn't know goes by its name.
        assert_eq!(
            rows,
            [
                ("Admiralty Inlet - Puget Sound", 2, 2000),
                ("Agate Passage, WA", 1, 1000),
                ("US9GONE", 1, 1000)
            ]
        );
        assert_eq!(list[0].names, ["US5SEALH", "US5SEALI"]);
    }

    #[test]
    fn list_is_grouped_by_purpose_and_title() {
        let v = view(&state(&[], Some(0)));
        let purposes: Vec<&str> = v.groups.iter().map(|g| g.purpose).collect();
        let mut unique = purposes.clone();
        unique.dedup();
        assert_eq!(purposes, unique, "each purpose once");
        assert_eq!(purposes.first(), Some(&"Ocean passage"));
        // Nothing installed: every chart is to get, and the counts add up.
        let entries = || v.groups.iter().flat_map(|g| &g.entries);
        assert_eq!(entries().map(|e| e.charts).sum::<usize>(), v.get_count);
        assert!(entries().all(|e| e.status == EntryStatus::Missing));
        assert_eq!(entries().map(|e| e.get_size).sum::<u64>(), v.get_size);
        // NOAA repeats harbour titles across its grid: grouping gives fewer rows.
        assert!(entries().count() < v.get_count);
    }

    #[test]
    fn coverage_is_geojson() {
        let (ed, up) = edition_of("US5SEAGK");
        let s = state(&[("US5SEAGK", ed, up)], Some(0));
        let g: serde_json::Value = serde_json::from_str(&coverage_geojson(&s)).unwrap();
        let features = g["features"].as_array().unwrap();
        let installed: Vec<&serde_json::Value> = features
            .iter()
            .filter(|f| f["properties"]["installed"] == true)
            .collect();
        assert!(features.len() > installed.len());
        assert!(!installed.is_empty());
        assert!(
            installed
                .iter()
                .all(|f| f["properties"]["name"] == "US5SEAGK")
        );
    }

    #[test]
    fn untrusted_connections_in_plain_words() {
        // As ureq/rustls word them.
        let clock =
            untrusted("https://charts.noaa.gov/x: io: invalid peer certificate: NotValidYet");
        assert!(clock.unwrap().contains("date and time"));
        assert!(
            untrusted("invalid peer certificate: Expired")
                .unwrap()
                .contains("date and time")
        );
        let portal = untrusted("invalid peer certificate: UnknownIssuer");
        assert!(portal.unwrap().contains("sign in"));
        assert_eq!(untrusted("Connection refused (os error 111)"), None);
    }
}
