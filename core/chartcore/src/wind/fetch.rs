//! Downloading forecasts: what the view lacks, from the newest run that's out (when, in
//! wind/mod.rs), asked of NOAA politely and never too often, with what went wrong said in plain words.

use super::store::{Note, piece_file, prune, set_pieces};
use super::{WeatherState, choice};
use crate::{SharedState, clock, lock};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use weather::gfs::{self, Area, Res};
use weather::mosaic::{self, Choice, Kind, Piece};

/// A forecast step bigger than this isn't from the filter (an error page, a whole-world file).
const MOST_STEP_BYTES: u64 = 8 * 1024 * 1024;

/// Filling in by itself: at most this often, and after no answer, not again for this long.
const AUTO_GAP_S: f64 = 20.0;

/// While a download is under way, a view waiting to be filled looks again this often.
const AUTO_BUSY_RETRY_S: f64 = 2.0;

const AUTO_WAIT_S: f64 = 600.0;

/// After NOAA says too many requests have come from here.
const BUSY_WAIT_S: f64 = 3600.0;

/// Filling in by itself waits for the map to stay put this long, and only for a view (as the
/// map asks, a little beyond the screen) up to this many degrees across.
const AUTO_STILL_S: f64 = 3.0;

const AUTO_MOST_DEG: f64 = 15.0;

/// A download's slot in `latest_run`, and the kind of piece it makes.
fn slot(res: Res) -> (usize, Kind) {
    match res {
        Res::Quarter => (0, Kind::Gfs),
        Res::Whole => (1, Kind::GfsOverview),
        Res::Hrrr => (2, Kind::Hrrr),
    }
}

/// The newest run that's most likely all out, from the clock: HRRR's 48 hours are out about
/// 3 hours after the run, GFS's 5 days about 5.
fn likely_out(res: Res, now: f64) -> i64 {
    match res {
        Res::Hrrr => gfs::likely_out(now + 2.0 * 3600.0),
        _ => gfs::likely_out(now),
    }
}

/// What a view lacks of a run, for a download, leaving out what was downloaded already.
fn lacking(w: &WeatherState, res: Res, run: i64, view: [f64; 4], area: &Area) -> Option<Area> {
    let need = missing(&w.pieces, res, run, view, area)?;
    (!w.tried.contains(&tried_key(res, run, &need))).then_some(need)
}

/// What a run lacks for a view (`area`: what's asked for it, from [`area_for`]), or None. GFS's
/// pieces cover whole-degree squares. HRRR's grid slants, so the box inside a piece is always a
/// little smaller than the whole degrees asked for, and its edge squares never count as had:
/// counted by squares, the same area would be downloaded again after every restart or move of
/// the map. HRRR's view counts as had when a piece's box holds the view itself (the request's
/// padding is there for that); else the whole area is asked for again.
fn missing(pieces: &[Piece], res: Res, run: i64, view: [f64; 4], area: &Area) -> Option<Area> {
    if res != Res::Hrrr {
        return mosaic::missing_of(pieces, run, area, slot(res).1);
    }
    const EPS: f64 = 1e-6;
    // Only the part of the view HRRR can have (its domain's box).
    let d = gfs::HRRR_DOMAIN;
    let [w, s, e, n] = [
        view[0].max(d.west),
        view[1].max(d.south),
        view[2].min(d.east),
        view[3].min(d.north),
    ];
    let had = pieces
        .iter()
        .filter(|p| p.run_unix == run && p.kind == Kind::Hrrr)
        .map(Piece::area)
        .any(|a| {
            a.west <= w + EPS && a.south <= s + EPS && a.east >= e - EPS && a.north >= n - EPS
        });
    (!had).then_some(*area)
}

fn tried_key(res: Res, run: i64, a: &Area) -> String {
    format!(
        "{res:?} {run} {} {} {} {}",
        a.west, a.south, a.east, a.north
    )
}

/// Update now: the newest run, checked with NOAA at once, for what the view lacks. Says what
/// went wrong.
/// A view wider than the detail fills by itself gets the overview, as filling in does.
/// `once`: also over a metered connection, and for [`ONCE_S`] what the view still lacks.
pub fn download(shared: &SharedState, west: f64, south: f64, east: f64, north: f64, once: bool) {
    {
        let mut s = lock(shared);
        if once {
            s.weather.once_until = clock::real_unix() + ONCE_S;
            s.weather.view.needs_wifi = false;
        }
        if !may_download(&s) {
            s.weather.view.error = Some(crate::metered::WAITING.to_string());
            s.weather.view.detail = None;
            return;
        }
    }
    let wide = east - west > AUTO_MOST_DEG || north - south > AUTO_MOST_DEG;
    let res = if wide { Res::Whole } else { Res::Quarter };
    start(shared, [west, south, east, north], true, res, [1, 1]);
}

/// How long a yes to a metered connection lasts: an update is two or three models, each its own
/// download.
const ONCE_S: f64 = 180.0;

/// Forecasts may use the connection there is.
fn may_download(s: &crate::Shared) -> bool {
    crate::metered::allowed(s) || clock::real_unix() < s.weather.once_until
}

/// The connection became metered: stop, unless the user said yes. What the view lacks waits.
pub fn stop_metered(shared: &SharedState) {
    let s = lock(shared);
    if !may_download(&s)
        && let Some(c) = &s.weather.cancel
    {
        c.store(true, Ordering::Relaxed);
    }
}

/// Downloads may go on: nothing waits for Wi-Fi now (the view shown asks again by itself).
pub fn metered_over(shared: &SharedState) {
    lock(shared).weather.view.needs_wifi = false;
}

/// The map shows this box: fill it in by itself once it has stayed put for a moment, so a
/// zoom out and back (or a wheel turned by mistake) doesn't start a download, and only for a
/// view up to [`AUTO_MOST_DEG`] across, so a large area doesn't start downloading by itself.
/// Wider, the overview instead, so a wide view isn't left mostly empty: the 1 degree grid for
/// the view and half again, up to the whole world, a few megabytes where the detail would be a
/// hundred; the shells still say to zoom in for the detail.
pub(super) fn fill_in_later(shared: &SharedState, view: [f64; 4]) {
    let seq = {
        let now = clock::real_unix();
        let mut s = lock(shared);
        s.weather.view.zoom_in = is_wide(view);
        if s.weather.pending_view.is_some_and(|p| same_view(p, view)) {
            return;
        }
        let seq = s.weather.wait_for(view);
        // Said at once, as the app asks about it.
        let sources = sources(choice(&s), view, is_wide(view));
        s.weather.view.needs_wifi =
            !may_download(&s) && sources.iter().any(|&r| !complete(&s.weather, view, r, now));
        seq
    };
    let Some(seq) = seq else {
        return;
    };
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        // Tried again while a download is under way or it's too soon after the last try, for
        // as long as this view is the one shown (a view moved during a download would stay half
        // empty until the map moved again); each download in turn.
        let mut wait = AUTO_STILL_S;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs_f64(wait)).await;
            // The view as it is now: it may have moved a little since.
            let (view, choice) = {
                let s = lock(&shared);
                match s.weather.pending_view {
                    Some(view) if s.weather.pending.is(seq) => (view, choice(&s)),
                    _ => return,
                }
            };
            let sources = sources(choice, view, is_wide(view));
            let mut again = None;
            for (i, &res) in sources.iter().enumerate() {
                match fill_in(&shared, view, res, [i + 1, sources.len()]) {
                    Fill::Wait(s) => {
                        again = Some(s);
                        break;
                    }
                    Fill::Started => {
                        again = Some(AUTO_BUSY_RETRY_S);
                        break;
                    }
                    Fill::Metered => {
                        again = Some(AUTO_GAP_S);
                        lock(&shared).weather.view.needs_wifi = true;
                        break;
                    }
                    Fill::Done => {}
                }
            }
            match again {
                Some(s) => wait = s,
                None => {
                    let mut s = lock(&shared);
                    if s.weather.pending.is(seq) {
                        s.weather.filling = false;
                    }
                    return;
                }
            }
        }
    });
}

fn is_wide(view: [f64; 4]) -> bool {
    view[2] - view[0] > AUTO_MOST_DEG || view[3] - view[1] > AUTO_MOST_DEG
}

fn same_view(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
}

/// `view` is about where `from` was: no edge is further than a quarter of its size from there, as
/// when the map follows the boat. Not panned or zoomed.
pub(super) fn still(from: [f64; 4], view: [f64; 4]) -> bool {
    let (across, up) = ((from[2] - from[0]) / 4.0, (from[3] - from[1]) / 4.0);
    from.iter()
        .zip(view)
        .zip([across, up, across, up])
        .all(|((a, b), most)| (a - b).abs() <= most)
}

/// The downloads a view wants, in order: wide, GFS's overview; else HRRR where it covers (and
/// the view is small enough), then GFS's detail, as the choice allows.
fn sources(choice: Choice, view: [f64; 4], wide: bool) -> Vec<Res> {
    let mut out = Vec::new();
    if wide {
        if choice.allows(Kind::GfsOverview) {
            out.push(Res::Whole);
        }
        return out;
    }
    if choice.allows(Kind::Hrrr) && area_for(view, Res::Hrrr).is_some() {
        out.push(Res::Hrrr);
    }
    if choice.allows(Kind::Gfs) {
        out.push(Res::Quarter);
    }
    out
}

/// The area to fill for a view, on a grid: GFS's detail (padded, 4 to 40 degrees), its overview
/// (the view and half again, up to the world), or HRRR's (the view padded, up to 6 degrees).
fn area_for(view: [f64; 4], res: Res) -> Option<Area> {
    match res {
        Res::Quarter => mosaic::view_area(view[0], view[1], view[2], view[3]),
        Res::Whole => mosaic::overview_area(view[0], view[1], view[2], view[3]),
        Res::Hrrr => gfs::hrrr_area(view[0], view[1], view[2], view[3]),
    }
}

/// What filling in did: nothing to do (or waiting out no internet), started a download, or
/// not yet (seconds until it may), or not over this connection.
enum Fill {
    Done,
    Started,
    Wait(f64),
    Metered,
}

/// Nothing to ask NOAA: the run that's likely out is known, and the view has it all.
fn complete(w: &WeatherState, view: [f64; 4], res: Res, now: f64) -> bool {
    match (
        w.latest_run.get(slot(res).0).copied().flatten(),
        area_for(view, res),
    ) {
        (Some(run), Some(area)) => {
            run >= likely_out(res, now) && lacking(w, res, run, view, &area).is_none()
        }
        _ => false,
    }
}

/// Fill in what the view lacks of one download, if it's time to try.
fn fill_in(shared: &SharedState, view: [f64; 4], res: Res, part: [usize; 2]) -> Fill {
    let now = clock::real_unix();
    {
        let s = lock(shared);
        let w = &s.weather;
        if now < w.wait_until {
            return Fill::Done;
        }
        if complete(w, view, res, now) {
            return Fill::Done;
        }
        if !may_download(&s) {
            return Fill::Metered;
        }
        if w.view.downloading.is_some() {
            return Fill::Wait(AUTO_BUSY_RETRY_S);
        }
        if now - w.last_try < AUTO_GAP_S {
            return Fill::Wait(AUTO_GAP_S - (now - w.last_try) + 0.1);
        }
    }
    start(shared, view, false, res, part);
    Fill::Started
}

/// Fill in a view in the background: find the newest run (asking NOAA when a newer one may be
/// out, or when `asked`), and download what the view lacks of it, on a grid. `part`: which of
/// the update's models this is, and how many it gets.
fn start(shared: &SharedState, view: [f64; 4], asked: bool, res: Res, part: [usize; 2]) {
    let Some(area) = area_for(view, res) else {
        return;
    };
    let now = clock::real_unix();
    let (dir, cancel, pieces, known, tried) = {
        let mut s = lock(shared);
        let w = &mut s.weather;
        let Some(dir) = w.dir.clone() else {
            return;
        };
        if w.view.downloading.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        w.cancel = Some(Arc::clone(&cancel));
        w.last_try = now;
        w.view.downloading = Some([0, 0]);
        w.view.downloading_model = Some(slot(res).1.model());
        w.view.downloading_part = Some(part);
        if asked {
            w.view.error = None;
            w.view.detail = None;
        }
        let tried: Vec<String> = w.tried.iter().cloned().collect();
        (
            dir,
            cancel,
            Arc::clone(&w.pieces),
            w.latest_run.get(slot(res).0).copied().flatten(),
            tried,
        )
    };
    let shared = Arc::clone(shared);
    tokio::task::spawn_blocking(move || {
        let known = known.filter(|&r| !asked && r >= likely_out(res, now));
        let outcome = fetch(
            &shared, &dir, view, &area, &pieces, known, &cancel, res, &tried,
        );
        let mut s = lock(&shared);
        let w = &mut s.weather;
        w.view.downloading = None;
        w.view.downloading_model = None;
        w.view.downloading_part = None;
        w.cancel = None;
        match outcome {
            Ok((run, got, key)) => {
                if let Some(r) = w.latest_run.get_mut(slot(res).0) {
                    *r = Some(run);
                }
                if let Some(k) = key {
                    w.tried.insert(k);
                }
                w.wait_until = 0.0;
                w.view.offline = false;
                w.view.busy = false;
                if let Some((piece, note)) = got {
                    let mut pieces: Vec<Piece> = w.pieces.as_ref().clone();
                    let mut notes = w.notes.clone();
                    // The same file again (the same area of the same run) replaces it in the
                    // list rather than being listed twice.
                    while let Some(i) = notes.iter().position(|n| n.file == note.file) {
                        notes.remove(i);
                        if i < pieces.len() {
                            pieces.remove(i);
                        }
                    }
                    pieces.push(piece);
                    notes.push(note);
                    prune(&dir, &mut pieces, &mut notes, clock::real_unix());
                    set_pieces(w, pieces, notes);
                }
            }
            Err(Failure::Cancelled) => {}
            Err(Failure::Busy) => {
                w.wait_until = clock::real_unix() + BUSY_WAIT_S;
                w.view.busy = true;
                w.view.offline = false;
                if asked {
                    w.view.error = Some(BUSY.to_string());
                    w.view.detail = None;
                }
            }
            Err(Failure::Plain(words, detail, offline)) => {
                w.wait_until = clock::real_unix() + AUTO_WAIT_S;
                w.view.offline = offline;
                if asked {
                    w.view.error = Some(words);
                    w.view.detail = detail;
                }
            }
        }
    });
}

/// Stop a download; what's kept stays.
pub fn cancel(shared: &SharedState) {
    if let Some(c) = &lock(shared).weather.cancel {
        c.store(true, Ordering::Relaxed);
    }
}

enum Failure {
    Cancelled,
    /// NOAA says too many requests have come from here: wait (its rate limit).
    Busy,
    /// In plain words, what was said, and whether NOAA couldn't be reached at all.
    Plain(String, Option<String>, bool),
}

const OFFLINE: &str =
    "Couldn't download the forecast. Check the internet connection and try again.";
const BUSY: &str = "NOAA asked the app to slow down. It will try again in an hour.";

/// Asking NOAA's GRIB filter for files, politely: one request at a time and at most one every
/// [`NOAA_GAP_S`], well under its limit (a block for a while after too many a minute). Redirects
/// aren't followed: NOAA answers a file that isn't there, and too many requests, with a page
/// behind a redirect that says nowhere to go, so the page is read instead.
struct Noaa {
    agent: ureq::Agent,
    last: Option<std::time::Instant>,
}

/// At least this long between requests: 100 a minute at most.
const NOAA_GAP_S: f64 = 0.6;

impl Noaa {
    fn new() -> Noaa {
        use ureq::tls::TlsConfig;
        let config = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .root_certs(charts::download::root_certs())
                    .build(),
            )
            .timeout_connect(Some(std::time::Duration::from_secs(20)))
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent(concat!("ChartPlotter/", env!("CARGO_PKG_VERSION")))
            .build();
        Noaa {
            agent: ureq::Agent::new_with_config(config),
            last: None,
        }
    }

    fn get(&mut self, url: &str, cancel: &AtomicBool) -> Result<Vec<u8>, Failure> {
        if let Some(last) = self.last {
            let wait = NOAA_GAP_S - last.elapsed().as_secs_f64();
            if wait > 0.0 {
                std::thread::sleep(std::time::Duration::from_secs_f64(wait));
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Cancelled);
        }
        self.last = Some(std::time::Instant::now());
        let mut response = self.agent.get(url).call().map_err(|e| {
            // Only not getting through is no internet; any other trouble came from NOAA.
            let unreached = matches!(
                e,
                ureq::Error::Io(_)
                    | ureq::Error::Timeout(_)
                    | ureq::Error::HostNotFound
                    | ureq::Error::ConnectionFailed
            );
            Failure::Plain(OFFLINE.to_string(), Some(e.to_string()), unreached)
        })?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(MOST_STEP_BYTES)
            .read_to_vec()
            .map_err(|e| Failure::Plain(OFFLINE.to_string(), Some(e.to_string()), false))?;
        if status == 200 && body.starts_with(b"GRIB") {
            return Ok(body);
        }
        let page = String::from_utf8_lossy(body.get(..body.len().min(4096)).unwrap_or_default());
        if status == 429 || page.contains("Over Rate Limit") {
            return Err(Failure::Busy);
        }
        Err(Failure::Plain(
            "The forecast isn't ready yet. Try again later.".to_string(),
            Some(format!("HTTP {status}: {url}")),
            false,
        ))
    }
}

/// The newest run that's out (`known`, or asked of NOAA), and a new piece of it for what
/// `area` lacks on the grid `res`, from the hour now on; no piece when nothing's missing.
/// What a download got: the run, the new piece if any, and what to remember it by.
type Fetched = (i64, Option<(Piece, Note)>, Option<String>);

#[allow(clippy::too_many_arguments)]
fn fetch(
    shared: &SharedState,
    dir: &Path,
    view: [f64; 4],
    area: &Area,
    pieces: &[Piece],
    known: Option<i64>,
    cancel: &AtomicBool,
    res: Res,
    tried: &[String],
) -> Result<Fetched, Failure> {
    std::fs::create_dir_all(dir).map_err(|e| {
        Failure::Plain(
            "Couldn't make the folder for forecasts.".to_string(),
            Some(e.to_string()),
            false,
        )
    })?;
    let mut noaa = Noaa::new();
    let mut get = |url: &str| noaa.get(url, cancel);
    let now = clock::real_unix();
    // The newest run whose last step is out, asked about a small square in the view.
    let run = match known {
        Some(r) => r,
        None => {
            let mid = Area {
                west: area.west,
                south: area.south,
                east: (area.west + 1.0 + 180.0).rem_euclid(360.0) - 180.0,
                north: area.south + 1.0,
            };
            let mut found = None;
            let mut last_failure = None;
            for r in gfs::runs(now) {
                match get(&gfs::url(r, res.last_hour(), &mid, res)) {
                    Ok(_) => {
                        found = Some(r);
                        break;
                    }
                    // No internet, or NOAA asking us to slow down: the older runs won't answer
                    // either.
                    Err(f @ (Failure::Cancelled | Failure::Busy | Failure::Plain(_, _, true))) => {
                        return Err(f);
                    }
                    Err(f) => last_failure = Some(f),
                }
            }
            found.ok_or_else(|| {
                last_failure.unwrap_or(Failure::Plain(OFFLINE.to_string(), None, true))
            })?
        }
    };
    let Some(need) = missing(pieces, res, run, view, area) else {
        return Ok((run, None, None));
    };
    let key = tried_key(res, run, &need);
    if tried.contains(&key) {
        return Ok((run, None, None));
    }
    // From the step just before now (the wind now is interpolated from it), on.
    let every = f64::from(res.every_hours());
    let since = ((now - run as f64) / 3600.0 - every).max(0.0);
    let first = (((since / every).floor() * every) as u32).min(res.last_hour());
    let hours: Vec<u32> = res.hours().into_iter().filter(|&h| h >= first).collect();
    let mut all = Vec::new();
    for (k, &hour) in hours.iter().enumerate() {
        if let Some(d) = lock(shared).weather.view.downloading.as_mut() {
            *d = [k, hours.len()];
        }
        all.extend(get(&gfs::url(run, hour, &need, res))?);
    }
    let forecast = weather::read(&all)
        .map_err(|e| Failure::Plain(e.to_string(), Some("downloaded".to_string()), false))?;
    let piece = Piece {
        run_unix: run,
        kind: Kind::from(res),
        forecast,
    };
    let file = piece_file(run, &piece.area(), piece.kind);
    std::fs::write(dir.join(&file), &all).map_err(|e| {
        Failure::Plain(
            "Couldn't keep the forecast on this device.".to_string(),
            Some(e.to_string()),
            false,
        )
    })?;
    let note = Note {
        file,
        run_unix: run,
        got_unix: now.round(),
    };
    Ok((run, Some((piece, note)), Some(key)))
}

#[cfg(test)]
mod tests {
    use super::super::models;
    use super::*;

    #[test]
    fn an_hrrr_piece_holding_the_view_is_not_asked_for_again() {
        let mut h =
            include_bytes!("../../../weather/testdata/hrrr-2026111012-f01-puget.grb2").to_vec();
        h.extend_from_slice(include_bytes!(
            "../../../weather/testdata/hrrr-2026111012-f02-puget.grb2"
        ));
        let forecast = weather::read(&h).unwrap();
        let run = forecast.ref_unix as i64;
        let (w, s, e, n) = forecast.grid.inner_box();
        let pieces = [Piece {
            run_unix: run,
            kind: Kind::Hrrr,
            forecast,
        }];
        // A view inside the piece's box: nothing lacking, though the whole degrees asked for
        // around it are more than the slanted grid holds (they were downloaded again and again).
        let view = [w + 0.1, s + 0.1, e - 0.1, n - 0.1];
        let area = area_for(view, Res::Hrrr).unwrap();
        assert!(mosaic::missing_of(&pieces, run, &area, Kind::Hrrr).is_some());
        assert_eq!(missing(&pieces, Res::Hrrr, run, view, &area), None);
        // Beyond it, or of another run: the whole area.
        let beyond = [w - 0.2, s, e, n];
        let wider = area_for(beyond, Res::Hrrr).unwrap();
        assert_eq!(
            missing(&pieces, Res::Hrrr, run, beyond, &wider),
            Some(wider)
        );
        assert_eq!(
            missing(&pieces, Res::Hrrr, run + 21_600, view, &area),
            Some(area)
        );
    }

    #[test]
    fn which_downloads_a_view_wants() {
        let harbour = [-122.6, 47.5, -122.2, 47.8];
        assert_eq!(
            sources(Choice::Best, harbour, false),
            [Res::Hrrr, Res::Quarter]
        );
        assert_eq!(sources(Choice::Gfs, harbour, false), [Res::Quarter]);
        assert_eq!(sources(Choice::Hrrr, harbour, false), [Res::Hrrr]);
        // Too wide for HRRR, or outside it.
        assert_eq!(
            sources(Choice::Best, [-130.0, 40.0, -120.0, 50.0], false),
            [Res::Quarter]
        );
        assert_eq!(
            sources(Choice::Best, [10.0, 50.0, 12.0, 52.0], false),
            [Res::Quarter]
        );
        // Zoomed far out: the overview, unless only HRRR is wanted.
        assert_eq!(
            sources(Choice::Best, [-170.0, 0.0, -60.0, 60.0], true),
            [Res::Whole]
        );
        assert!(sources(Choice::Hrrr, [-170.0, 0.0, -60.0, 60.0], true).is_empty());
        assert_eq!(
            models(&[Kind::Gfs, Kind::Hrrr, Kind::GfsOverview]),
            ["HRRR", "GFS"]
        );
    }
}
