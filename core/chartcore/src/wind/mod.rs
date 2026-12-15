//! Wind forecasts on the chart (FR-ENV-003, ADR-0010): kept beside the settings as pieces
//! (weather::mosaic), barbs for the box in view at the time shown, and the wind at a spot tapped.
//!
//! Downloading: while the wind is on the chart, the core fills in by itself what the view lacks
//! from the newest GFS run that's out, and only that: whole-degree squares no piece of that run
//! covers, from the hour now on. A new run every 6 hours means the view again, from now on.
//! Tried at most every 20 seconds, and with no answer (no internet) not again for 10 minutes;
//! the forecast kept works the same without it (hard rule 3). Update now does it at once and
//! says what went wrong. A piece is deleted only once its forecast is over or newer runs cover
//! all of it.
//!
//! Kept in `weather/`: a GRIB file per piece and `pieces.json`, which lists them.

mod fetch;
mod picture;
mod query;
mod store;

pub use fetch::{cancel, download, metered_over, stop_metered};
pub use picture::{barbs, barbs_clear};
pub(crate) use query::wind_along;
pub use query::{wind_at, wind_clear};
pub use store::open;

use fetch::still;
use store::Note;

use serde::Serialize;
use settings::keys;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use weather::mosaic::{Choice, Kind, Piece};

/// What the shells see.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WeatherView {
    /// The forecast kept, if any.
    pub forecast: Option<About>,
    /// While downloading: steps done and how many, of the model downloading now.
    pub downloading: Option<[usize; 2]>,
    /// Which model that is ("HRRR", "GFS"), and its place among the models this update gets
    /// (1-based, and how many): one update can be HRRR then GFS, each counted on its own, so
    /// the shells show the whole as one, not two counts to 40.
    pub downloading_model: Option<&'static str>,
    pub downloading_part: Option<[usize; 2]>,
    /// Why Update now didn't work, in plain words, and what was said.
    pub error: Option<String>,
    pub detail: Option<String>,
    /// For the barbs shown: the oldest run among them, and whether a newer one is likely out
    /// by now (from the clock alone, so it's known without the internet).
    pub shown_made_unix: Option<f64>,
    pub newer_likely: bool,
    /// The last try to reach NOAA got no answer: no internet, probably.
    pub offline: bool,
    /// A view's wind is to be downloaded, or a newer one looked for, and that waits, as the
    /// connection is metered (metered.rs).
    pub needs_wifi: bool,
    /// The view is too wide to fill in by itself: zoom in, or Update now.
    pub zoom_in: bool,
    /// NOAA asked the app to slow down (too many requests from here): it waits an hour.
    pub busy: bool,
    /// The models of the wind shown on the map: "HRRR", "GFS".
    pub shown_models: Vec<String>,
}

/// The forecast kept, all pieces together.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct About {
    pub source: String,
    /// The newest run kept, unix seconds.
    pub made_unix: f64,
    /// From the first time to the last that any piece has, still ahead or just past.
    pub first_unix: f64,
    pub last_unix: f64,
    /// Those times (every 3 hours for GFS): between them the wind is interpolated, so these
    /// are where it really changes, for marks on the timeline.
    pub times: Vec<f64>,
    pub pieces: usize,
}

/// The barbs on the map are ready, for this time: fetch them with `Core::weather_barbs_json`.
#[derive(Debug, Clone, Serialize)]
pub struct BarbsView {
    pub seq: u64,
    pub at: f64,
    pub count: usize,
    /// The speeds for the color shading (fetch with `Core::weather_speeds`), if any wind is in
    /// the box.
    pub speeds: Option<SpeedsView>,
    /// The barbs themselves, and the speeds `speeds` describes: fetched apart.
    #[serde(skip)]
    pub json: String,
    #[serde(skip)]
    pub speed_bytes: Vec<u8>,
}

/// The wind's speed over a box, for the color shading (FR-ENV-003): `cols` by `rows` samples,
/// row by row from the north, two bytes each (little-endian): hundredths of a knot (fine, so a
/// shell can blend between samples and band the colors with smooth edges), [`NO_SPEED`] where
/// there's no forecast. Columns are evenly spaced in longitude and rows in the map's own (Web
/// Mercator) y, so a shell can stretch the picture between the box's corners as it is, and
/// MapLibre puts each sample where it belongs.
#[derive(Debug, Clone, Serialize)]
pub struct SpeedsView {
    pub cols: usize,
    pub rows: usize,
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// The wind along the way is ready (FR-ENV-003, FR-UI-013): fetch it with
/// `Core::wind_along_json`.
#[derive(Debug, Clone, Serialize)]
pub struct AlongView {
    pub seq: u64,
    pub count: usize,
}

/// A place and time to know the wind at, for the wind along the way: which way the boat
/// heads then, if it's going anywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub at: f64,
    pub lat: f64,
    pub lon: f64,
    pub heading: Option<f64>,
}

/// The wind at a spot asked about.
#[derive(Debug, Clone, Serialize)]
pub struct WindView {
    pub seq: u64,
    pub lat: f64,
    pub lon: f64,
    /// The time it's for.
    pub at: f64,
    pub kn: f64,
    /// Where it blows from, degrees true.
    pub from_deg: f64,
    pub gust_kn: Option<f64>,
    /// The run it's from.
    pub made_unix: f64,
    /// The model it's from: "HRRR", "GFS".
    pub model: String,
    /// How far apart that model's points are here: "3 km", "25 km", "100 km".
    pub resolution: String,
}

/// What the core keeps.
#[derive(Debug, Default)]
pub struct WeatherState {
    pub view: WeatherView,
    /// The pieces and their notes, in the same order. Shared with the work in the background.
    pieces: Arc<Vec<Piece>>,
    notes: Vec<Note>,
    dir: Option<PathBuf>,
    cancel: Option<Arc<AtomicBool>>,
    /// Each chart's barbs (docs/10 §10.12).
    pub barbs: crate::views::PerView<BarbsView>,
    /// Until when forecasts may use a metered connection: the user said yes, this time.
    once_until: f64,
    /// The chart whose barbs `view.shown_made_unix` and the rest are about.
    shown_in: String,
    pub wind: Option<WindView>,
    wind_asked: u64,
    pub along: Option<AlongView>,
    pub along_json: String,
    along_asked: u64,
    /// The newest run known to be out, for each download (GFS's detail, its overview, HRRR):
    /// HRRR's are out hours before GFS's.
    latest_run: [Option<i64>; 3],
    /// What was downloaded already ("res run area"): a piece NOAA sends a little short of the
    /// box asked for (HRRR's slanted edges) isn't asked for again and again.
    tried: std::collections::HashSet<String>,
    /// The last try to fill in by itself, and until when not to try again (after no answer, or
    /// NOAA asking to slow down).
    last_try: f64,
    wait_until: f64,
    /// The view last shown, and its number, for filling in once it has stayed put.
    pending_view: Option<[f64; 4]>,
    /// The view its wait started with, and whether one is waiting or filling in.
    pending_from: [f64; 4],
    filling: bool,
    pending: crate::latest::Latest,
}

impl WeatherState {
    /// Another view is to be filled in. Its wait's number if one starts; none if the one under way
    /// goes on, the view having moved only a little: with the map following a moving boat, each
    /// move would start the wait again, and the forecast never come.
    fn wait_for(&mut self, view: [f64; 4]) -> Option<u64> {
        self.pending_view = Some(view);
        if self.filling && still(self.pending_from, view) {
            return None;
        }
        self.pending_from = view;
        self.filling = true;
        Some(self.pending.ask())
    }

    /// The chart showing `view` is gone.
    pub fn close(&mut self, view: &str) {
        self.barbs.close(view);
        self.forget_shown(view);
    }

    /// `view` shows no barbs: what's said about the forecast shown goes, if it was about them.
    /// Another chart's stays (the Chart page, its wind hidden, would otherwise clear a
    /// dashboard's).
    fn forget_shown(&mut self, view: &str) {
        if self.shown_in != view {
            return;
        }
        self.shown_in.clear();
        self.view.shown_made_unix = None;
        self.view.newer_likely = false;
        self.view.shown_models.clear();
    }
}

/// Which models the sailor wants drawn ("map.wind_model"): HRRR (the recommended one; GFS fills
/// in beyond its two days and outside the US, so the map is never left empty while HRRR loads
/// or where it doesn't reach), or GFS alone.
pub fn choice(s: &crate::Shared) -> Choice {
    match s
        .settings
        .view
        .values
        .get(keys::MAP_WIND_MODEL)
        .and_then(serde_json::Value::as_str)
    {
        Some("gfs") => Choice::Gfs,
        _ => Choice::Best,
    }
}

/// The models' names, each once, finest first: "HRRR, GFS".
fn models(kinds: &[Kind]) -> Vec<String> {
    let mut finest_first = kinds.to_vec();
    finest_first.sort_by(|a, b| b.cmp(a));
    let mut out: Vec<String> = Vec::new();
    for k in &finest_first {
        let m = k.model().to_string();
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn following_the_boat_doesnt_start_the_wait_again() {
        let mut w = WeatherState::default();
        let at = |east: f64| [-122.5 + east, 47.6, -122.4 + east, 47.8];
        let first = w.wait_for(at(0.0));
        assert!(first.is_some());
        // A little further each time, as the boat goes: the same wait, for the newest view.
        assert_eq!(w.wait_for(at(0.001)), None);
        assert_eq!(w.wait_for(at(0.02)), None);
        assert_eq!(w.pending_view, Some(at(0.02)));
        // A quarter of the view from where the wait started (not from the last move): afresh.
        let moved = w.wait_for(at(0.03));
        assert!(moved.is_some() && moved != first);
        // Done waiting: any other view is looked at, however near.
        w.filling = false;
        assert!(w.wait_for(at(0.031)).is_some());
    }

    #[test]
    fn panning_and_zooming_do() {
        let mut w = WeatherState::default();
        let view = [-123.0, 47.0, -122.0, 48.0];
        assert!(w.wait_for(view).is_some());
        // Zoomed out, in, and panned up.
        assert!(w.wait_for([-123.5, 46.5, -121.5, 48.5]).is_some());
        assert!(w.wait_for([-122.8, 47.2, -122.2, 47.8]).is_some());
        assert!(w.wait_for([-122.8, 47.6, -122.2, 48.2]).is_some());
        assert_eq!(w.pending.number(), 4);
    }

    #[test]
    fn only_the_chart_shown_clears_whats_said_about_it() {
        let mut w = WeatherState {
            shown_in: "dash_a_t1".to_string(),
            ..Default::default()
        };
        w.view.shown_made_unix = Some(1.0);
        w.view.newer_likely = true;
        w.forget_shown(crate::views::HOME);
        assert_eq!(w.view.shown_made_unix, Some(1.0));
        assert!(w.view.newer_likely);
        w.close("dash_a_t1");
        assert_eq!(w.view.shown_made_unix, None);
        assert!(!w.view.newer_likely);
    }
}
