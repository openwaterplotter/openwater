//! Compile a read cell into an MBTiles file of vector tiles plus its MapLibre style
//! (ADR-0003: "compile once at import"). Used by the chart manager's installer and by
//! `examples/enc_to_mbtiles`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use crate::depth_numbers::{self, DepthNumber, Room};
use crate::detail::{self, Kind};
use crate::mbtiles::{self, MbtilesError};
use crate::objects::{self, ObjectsError};
use crate::pack::{self, Pack, packed};
use crate::palette::Palette;
use crate::portrayal::Layer;
use crate::rooms::{self, Near, Place, Side, Spot};
use crate::update::{self, Fact, Made, Old, Parts, Piece, Version};
use crate::{
    Cell, Geometry, cities, coverage, enlarged, portrayal, repeated_names, style, symbols, tile,
    water,
};

/// What compiled charts contain. Raise it whenever the tiles, the object index or the style
/// change in a way installed charts should get (a new object class, a new field): the chart
/// manager rebuilds an older chart set by itself when it opens one. And whenever what's kept of each
/// chart changes ([`Summary`], [`inputs`]): an update goes by what an older one kept.
pub const FORMAT: u32 = 75;

/// Highest zoom any cell is compiled for; MapLibre overzooms beyond a source's last level.
pub const MAX_ZOOM: u8 = 16;
/// How many zoom levels below its natural zoom a cell still makes tiles for. The bands must
/// overlap even where one is missing (NOAA's offshore charts end at 48 N, so in places nothing
/// lies between the ocean chart's last zoom and the coastal chart's first). And the natural
/// zoom ([`zoom_range`]) assumes 256-pixel tiles while MapLibre's are 512, so each cell starts
/// a level later than its scale suggests: one level fewer, and zoomed in to just under a band's
/// first level the map shows the coarser band's chart blown up, land over water.
const LEVELS_BELOW: u8 = 5;
/// Where no coarser chart covers a cell, its depth areas and land are also drawn at the zoom
/// levels below its first, down to this one: where NOAA's coarsest chart is a harbor-scale one
/// (Lake Ontario's is 1:90,000), the map would otherwise be blank further out. Areas only,
/// drawn coarsest cell first as everywhere, so no gray shows and nothing is drawn twice. Few
/// tiles: a level has four times fewer than the one below.
const FILL_ZOOM: u8 = 3;
/// How many zoom levels above its last a cell's depth areas and land are also cut, into the
/// tiles where a finer chart has tiles. A finer chart's tile covers only its own chart's part
/// of the square; MapLibre doesn't draw the coarser chart's overzoomed tile under it, so the
/// rest of the square would be gray.
const FILL_UP: u8 = 3;
/// Metres. The app lets the user change it; this is only the style's starting value.
pub const DEFAULT_SAFETY_DEPTH: f64 = 5.0;

/// What compiling produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Compiled {
    pub tiles: usize,
    /// Bytes of tile data written (the file itself is a little bigger); by an update, only those of
    /// the tiles it changed.
    pub tile_bytes: usize,
    /// How many cells an update cut again; None: every one was compiled.
    pub updated: Option<usize>,
    /// [west, south, east, north].
    pub bounds: [f64; 4],
    pub contours: Vec<f64>,
    /// Cells that couldn't be read, left out (index for `load`, what was wrong): one damaged
    /// cell doesn't stop the others being drawn.
    pub skipped: Vec<(usize, String)>,
}

#[derive(Debug, thiserror::Error)]
pub enum CompileError {
    #[error(transparent)]
    Mbtiles(#[from] MbtilesError),
    #[error(transparent)]
    Objects(#[from] ObjectsError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Enc(#[from] crate::Error),
    /// Stopped by the progress callback.
    #[error("stopped")]
    Cancelled,
}

/// Write `out` (an .mbtiles file) and `out.style.json` next to it, for one cell. The style
/// refers to the tiles as `mbtiles://{TILES_DIR}/<file name>` and to glyphs under
/// `{DATA_DIR}/fonts`.
pub fn compile(cell: &Cell, name: &str, out: &Path) -> Result<Compiled, CompileError> {
    compile_set(std::slice::from_ref(cell), name, out)
}

/// Compile cells already read. For a few cells (tests, examples); the chart manager uses
/// [`compile_with`], which reads each cell when it needs it.
pub fn compile_set(cells: &[Cell], name: &str, out: &Path) -> Result<Compiled, CompileError> {
    let load = |i: usize| {
        cells
            .get(i)
            .cloned()
            .ok_or(crate::Error::Malformed("no such cell"))
    };
    compile_with(cells.len(), &load, name, out, &|_| true)
}

/// How far compiling has got, for a progress bar: `done` of `total` steps (reading the
/// cells, cutting them, merging the tiles: a third each). Return false to stop: compiling ends with
/// [`CompileError::Cancelled`] and leaves nothing behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// The most cells worked on at once (each on its own thread). Memory, not cores, is the limit
/// (roadmap 2b: the Pi 4 has four cores and 2 GB).
#[cfg(not(target_os = "android"))]
const MOST_THREADS: usize = 8;

/// On Android, at most this many: phones and tablets have many slow cores and little memory
/// beside the other apps, and the system kills an app that keeps it too busy (eight at once
/// can freeze a tablet, and Android ends the app while it builds the chart set).
#[cfg(target_os = "android")]
const MOST_THREADS: usize = 2;

/// How many cells are worked on at once: one per core (fewer on Android).
fn threads() -> usize {
    std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(1, MOST_THREADS)
}

/// A cell's facts that compiling every other cell needs (its scale, zooms and coverage, and
/// when each layer really starts), worked out first, so the cells themselves needn't all be
/// in memory at once. A chart set keeps them as [`summarize`] makes them (update.rs).
struct Summary {
    /// Which cell (for `load`).
    index: usize,
    scale: u32,
    /// S-57's intended use (INTU): 1 overview to 6 berthing; 3 coastal, 4 approach, 5 harbor.
    intended_use: u8,
    /// The zoom its scale is made for ([`zoom_range`]).
    natural: f64,
    zooms: std::ops::RangeInclusive<u8>,
    /// The first zoom its scale suits. Before it ([`start_where_coarser_end`]) it's drawn simply
    /// (water.rs).
    own_from: u8,
    coverage: Vec<coverage::Polygon>,
    /// Around the coverage (coverage::bbox), to rule most finer cells out quickly.
    cover_box: [f64; 4],
    /// The lowest zoom its depth areas and land are drawn from, when part of it has no
    /// coarser chart over it ([`FILL_ZOOM`]); None: not filled.
    fill_from: Option<u8>,
    /// A harbor or berthing chart with part of it under no coastal or approach chart, whose
    /// details are shown sooner there ([`shown_sooner`]).
    sooner: bool,
    /// Per layer (or kind of name) the zoom at which the cell really starts drawing it: its first zoom, or
    /// later if SCAMIN hides that layer's features until then. A coarser cell gives way only
    /// from there, so a layer is never missing at any zoom.
    starts: HashMap<String, u8>,
    /// Its precautionary areas: a coarser chart's gives way only to the same area here.
    precautionary: Vec<coverage::Polygon>,
    bounds: [f64; 4],
    contours: Vec<f64>,
    symbols: Vec<symbols::MarkSymbol>,
    /// Its towns' and land's names, to compare with the other cells' (repeated_names.rs).
    names: Vec<repeated_names::Piece>,
    /// The names that wait, as another piece of the same place has it: by feature, the zoom.
    later: HashMap<usize, f64>,
    /// Its buoys, beacons and lights, and its dangers charted as points; those no finer chart
    /// covers, once [`settle_rooms`] has run.
    aids: Vec<Place>,
    dangers: Vec<Place>,
    /// From which zoom each of those has room (rooms.rs), by position.
    aid_rooms: HashMap<rooms::Key, AidRoom>,
    danger_rooms: HashMap<rooms::Key, f32>,
    /// The depths a coarser chart without its own there shows until this one starts
    /// ([`fill_depths`]).
    depths: Vec<Depth>,
    /// The water a coarser chart leaves out, for it to show until this one starts
    /// ([`borrow_water`]); only where no finer chart is, once [`settle_water`] has run.
    water: water::Water,
}

packed!(Summary {
    index,
    scale,
    intended_use,
    natural,
    zooms,
    own_from,
    coverage,
    cover_box,
    fill_from,
    sooner,
    starts,
    precautionary,
    bounds,
    contours,
    symbols,
    names,
    later,
    aids,
    dangers,
    aid_rooms,
    danger_rooms,
    depths,
    water,
});

/// From which zoom a buoy, beacon or light has room, whether it has a light and one seen from far
/// ([`Place::lit`], [`Place::far`]), and its side if it's one of two facing each other across a
/// channel ([`rooms::facing`]). `words`: from which zoom a light's description has room, never
/// before the light.
#[derive(Clone, Copy)]
struct AidRoom {
    room: f32,
    /// [`Place::mark`].
    mark: f32,
    words: Option<f32>,
    lit: bool,
    far: bool,
    pair: Option<Side>,
}

packed!(AidRoom {
    room,
    mark,
    words,
    lit,
    far,
    pair,
});

/// A depth number: its position, its depth in metres, whether a predicted tide can be added.
#[derive(Clone, Copy)]
struct Depth {
    at: crate::Pos,
    depth: f64,
    /// The least its depth area says (metres).
    around: Option<f64>,
    tidal: bool,
}

packed!(Depth {
    at,
    depth,
    around,
    tidal,
});

/// The depth number an item is; None for any other.
fn depth_of(item: &tile::Item) -> Option<Depth> {
    let (Layer::Soundings, tile::Shape::Points(points)) = (item.layer, &item.shape) else {
        return None;
    };
    Some(Depth {
        at: *points.first()?,
        depth: item.properties.iter().find_map(|(k, v)| match v {
            tile::Value::Number(d) if k == "depth" => Some(*d),
            _ => None,
        })?,
        around: item.properties.iter().find_map(|(k, v)| match v {
            tile::Value::Number(d) if k == "area" => Some(*d),
            _ => None,
        }),
        tidal: item.properties.iter().any(|(k, _)| k == "tidal"),
    })
}

/// Marks a depth number that gives way where two would touch ([`Room::shore`]).
fn shore_number() -> (String, tile::Value) {
    ("shore".to_string(), tile::Value::Bool(true))
}

/// From which zoom each of a chart's `depths` has room (depth_numbers.rs).
fn depth_rooms(depths: &[Depth], coverage: &[coverage::Polygon]) -> Vec<Room> {
    let numbers: Vec<DepthNumber> = depths
        .iter()
        .map(|d| DepthNumber::new(d.at, d.depth, d.around))
        .collect();
    let show = Kind::DepthNumbers.show();
    let zooms = show.from - 1.0..=f64::from(MAX_ZOOM);
    depth_numbers::rooms(&numbers, show.apart, zooms, coverage)
}

fn summarize(index: usize, cell: &Cell) -> Summary {
    let b = bounds(cell);
    let zooms = cell_zooms(cell);
    // From zoom 0, as its first isn't settled yet ([`start_where_coarser_end`]).
    let items = portrayal::items(cell, 0..=*zooms.end());
    let cover = coverage::of_cell(cell);
    // By the chart's own limits: a chart with one known city shown early mustn't take a coarser
    // chart's other towns away from that zoom.
    let starts = layer_starts(&items, 0);
    let names = repeated_names::pieces(cell, &items, 0);
    let depths: Vec<Depth> = items.iter().filter_map(depth_of).collect();
    let depths = depths
        .iter()
        .zip(depth_rooms(&depths, &cover))
        .filter(|(_, room)| room.zoom <= f32::from(*zooms.start()))
        .map(|(d, _)| *d)
        .collect();
    Summary {
        index,
        scale: cell.scale,
        intended_use: cell.id.intended_use,
        sooner: false,
        starts,
        natural: natural_zoom(cell.scale, (b[1] + b[3]) / 2.0),
        aids: rooms::aids(cell, &items),
        dangers: rooms::dangers(&items),
        aid_rooms: HashMap::new(),
        danger_rooms: HashMap::new(),
        depths,
        water: water::Water::of(&items, &cover, *zooms.start()),
        own_from: *zooms.start(),
        zooms,
        cover_box: coverage::bbox(&cover),
        fill_from: None,
        coverage: cover,
        precautionary: cell
            .features
            .iter()
            .filter_map(precautionary_area)
            .cloned()
            .collect(),
        bounds: b,
        names,
        later: HashMap::new(),
        contours: portrayal::contour_values(cell),
        symbols: portrayal::mark_symbols(std::slice::from_ref(cell)),
    }
}

impl Summary {
    /// Where and from when it takes over from a coarser chart.
    fn takes_over(&self) -> Finer<'_> {
        Finer {
            coverage: &self.coverage,
            bbox: self.cover_box,
            start: *self.zooms.start(),
        }
    }

    /// The box around everything in the chart.
    fn extent(&self) -> [f64; 4] {
        let (a, b) = (&self.bounds, &self.cover_box);
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    }

    /// What [`cut_cell`] uses of it to cut itself, in bytes. Of its own file it has the version.
    fn own(&self, out: &mut Vec<u8>) {
        let Summary {
            index: _,
            scale,
            intended_use,
            natural,
            zooms,
            own_from,
            coverage,
            cover_box,
            fill_from,
            sooner,
            starts,
            precautionary,
            bounds,
            contours: _,
            symbols: _,
            names,
            later,
            aids: _,
            dangers: _,
            aid_rooms,
            danger_rooms,
            // For coarser charts.
            depths: _,
            water: _,
        } = self;
        scale.put(out);
        intended_use.put(out);
        natural.put(out);
        zooms.put(out);
        own_from.put(out);
        coverage.put(out);
        cover_box.put(out);
        fill_from.put(out);
        sooner.put(out);
        starts.put(out);
        precautionary.put(out);
        bounds.put(out);
        names.put(out);
        later.put(out);
        aid_rooms.put(out);
        danger_rooms.put(out);
    }

    /// What [`cut_cell`] uses of it for the charts it only gives its outline ([`Use::Outline`]).
    fn outline(&self, out: &mut Vec<u8>) {
        self.scale.put(out);
        self.intended_use.put(out);
        self.zooms.put(out);
        self.coverage.put(out);
        self.cover_box.put(out);
        self.bounds.put(out);
    }

    /// What it uses of it besides for a coarser chart, but for the names ([`Summary::names_of`]).
    fn lent(&self, out: &mut Vec<u8>) {
        let Summary {
            index: _,
            scale: _,
            intended_use: _,
            natural: _,
            zooms: _,
            own_from: _,
            coverage: _,
            cover_box: _,
            fill_from: _,
            sooner,
            starts,
            precautionary,
            bounds: _,
            contours: _,
            symbols: _,
            names: _,
            later: _,
            aids: _,
            dangers: _,
            aid_rooms: _,
            danger_rooms: _,
            depths,
            water,
        } = self;
        sooner.put(out);
        starts.put(out);
        precautionary.put(out);
        depths.put(out);
        water.put(out);
    }

    /// For each of a coarser chart's names, the zoom from which this one shows it, if it has it.
    fn names_of<'a>(&'a self, coarser: &'a Summary) -> impl Iterator<Item = Option<u8>> + 'a {
        coarser
            .names
            .iter()
            .map(|name| repeated_names::finer_from(name, &self.names, &self.later))
    }

    fn has_name_of(&self, coarser: &Summary) -> bool {
        self.names_of(coarser).any(|from| from.is_some())
    }
}

/// How a chart changes what another one draws.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Itself,
    /// A more detailed one over part of it, that it gives way to or borrows from.
    Finer,
    /// A more detailed one beside it, with a name it has too (repeated_names.rs).
    Name,
    /// One that only its outline is used of: drawn over it at the same scale (enlarged.rs), or a
    /// coastal or approach chart ([`middle_charts`]).
    Outline,
}

/// The charts that [`cut_cell`] uses for cell `k`, in drawing order, and how.
fn near(summaries: &[Summary], k: usize) -> Vec<(usize, &Summary, Use)> {
    let Some(me) = summaries.get(k) else {
        return Vec::new();
    };
    let extent = me.extent();
    let named = repeated_names::reach(&extent);
    let meets = |s: &Summary| coverage::boxes_meet(&extent, &s.extent());
    let finer = |s: &Summary| {
        if s.scale >= me.scale {
            None
        } else if meets(s) {
            Some(Use::Finer)
        } else {
            (coverage::boxes_meet(&named, &s.extent()) && s.has_name_of(me)).then_some(Use::Name)
        }
    };
    let sooner = me.sooner
        || summaries
            .iter()
            .any(|s| s.sooner && finer(s) == Some(Use::Finer));
    summaries
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let used = if i == k {
                Use::Itself
            } else if s.scale < me.scale {
                finer(s)?
            } else if meets(s)
                && (s.scale == me.scale && i > k || sooner && is_middle(s.intended_use))
            {
                Use::Outline
            } else {
                return None;
            };
            Some((i, s, used))
        })
        .collect()
}

/// A fingerprint of all that each chart's tiles and index rows are made from ([`cut_cell`]): while
/// it stays the same, they do. `versions` are of the charts' files, in the same order.
fn inputs(summaries: &[Summary], versions: &[&str]) -> Vec<u64> {
    let print = |put: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = Vec::new();
        put(&mut bytes);
        pack::fingerprint(&bytes)
    };
    let prints: Vec<[u64; 2]> = summaries
        .iter()
        .map(|s| [print(&|out| s.outline(out)), print(&|out| s.lent(out))])
        .collect();
    summaries
        .iter()
        .zip(versions)
        .enumerate()
        .map(|(k, (me, version))| {
            print(&|out| {
                version.to_string().put(out);
                me.own(out);
                for (i, s, used) in near(summaries, k) {
                    let [outline, lent] = prints.get(i).copied().unwrap_or_default();
                    // Its place in the drawing order.
                    out.push(i.cmp(&k) as u8);
                    out.push(used as u8);
                    if matches!(used, Use::Finer | Use::Outline) {
                        outline.put(out);
                    }
                    if used == Use::Finer {
                        lent.put(out);
                    }
                    if matches!(used, Use::Finer | Use::Name) {
                        s.names_of(me).for_each(|from| from.put(out));
                    }
                }
            })
        })
        .collect()
}

/// The outline of a precautionary area; None for anything else.
fn precautionary_area(f: &crate::Feature) -> Option<&coverage::Polygon> {
    match &f.geometry {
        Geometry::Area(rings) if f.class == Some("PRCARE") => Some(rings),
        _ => None,
    }
}

/// Compile `n` cells into one chart set (FR-CHT-002: best scale, no gaps, no duplicates),
/// reading cell `i` with `load(i)` (twice: once for its summary, once to draw it).
///
/// Each cell contributes at the zooms its scale suits. Where a more detailed cell has data
/// (its M_COVR coverage), a coarser cell's points are hidden, and its lines are cut at the
/// coverage boundary with the inside pieces hidden, from the zoom at which the detailed
/// cell appears; at lower zooms the coarser cell still shows them. Areas (depth areas,
/// land) are kept and drawn coarsest first, so detailed fills cover coarse ones: in S-57 a
/// cell's areas cover its whole coverage, so nothing shows through.
///
/// In pieces, so memory stays about the same whatever the number of cells (roadmap 2b: 398
/// cells at once needed more than the Pi's 2 GB): each cell, a few at a time on their own
/// threads, is cut into tile pieces written to a file beside `out`; then the pieces are
/// merged tile by tile, coarsest cell first (the drawing order), into `out`. The result is
/// the same as cutting all cells at once.
pub fn compile_with(
    n: usize,
    load: &(dyn Fn(usize) -> Result<Cell, crate::Error> + Sync),
    name: &str,
    out: &Path,
    progress: &(dyn Fn(Progress) -> bool + Sync),
) -> Result<Compiled, CompileError> {
    let versions: Vec<Version> = (0..n)
        .map(|i| Version {
            name: i.to_string(),
            version: String::new(),
        })
        .collect();
    update(&versions, load, None, name, out, progress)
}

/// Compile the cells of `versions` into one chart set like [`compile_with`], starting from `old`, a
/// chart set made here before: only what differs is made again (update.rs), in a copy of it. The
/// result has the same charts, tiles, and index as compiling all of them. All are compiled if `old`
/// can't be used, or so much differs that it's as quick.
pub fn update(
    versions: &[Version],
    load: &(dyn Fn(usize) -> Result<Cell, crate::Error> + Sync),
    old: Option<&Path>,
    name: &str,
    out: &Path,
    progress: &(dyn Fn(Progress) -> bool + Sync),
) -> Result<Compiled, CompileError> {
    let n = versions.len();
    let old = old.and_then(Old::open);
    let parts_path = out.with_extension("parts");
    // The pieces file goes when compiling ends, however it ends.
    struct Remove<'a>(&'a Path);
    impl Drop for Remove<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0);
        }
    }
    let _parts_file = Remove(&parts_path);
    let parts = Parts::create(&parts_path)?;
    // `done` of `of` in one of the three thirds.
    let step = |third: usize, done: usize, of: usize| {
        let done = third * n + done * n / of.max(1);
        if progress(Progress { done, total: 3 * n }) {
            Ok(())
        } else {
            Err(CompileError::Cancelled)
        }
    };

    // 1. Each cell's summary; coarsest first, which is also the drawing order.
    let mut summaries = Vec::with_capacity(n);
    let mut unread = Vec::new();
    for (i, version) in versions.iter().enumerate() {
        let known = old.as_ref().and_then(|old| {
            let bytes = old.summary(old.same(version)?.number)?;
            pack::unpack::<Summary>(&bytes)
        });
        match known {
            Some(s) => summaries.push(Summary { index: i, ..s }),
            None => unread.push(i),
        }
    }
    let mut skipped = Vec::new();
    let mut read = 0;
    for chunk in unread.chunks(threads()) {
        let summarized = in_parallel(chunk, &|i| {
            Ok(load(i).map(|cell| {
                // Packed without its place in `versions`, which the next ones can have another of.
                let summary = summarize(0, &cell);
                let mut bytes = Vec::new();
                summary.put(&mut bytes);
                (
                    Summary {
                        index: i,
                        ..summary
                    },
                    bytes,
                )
            }))
        })?;
        for (&i, r) in chunk.iter().zip(summarized) {
            match r {
                Ok((s, bytes)) => {
                    summaries.push(s);
                    parts.add_summary(i, &bytes)?;
                }
                Err(e) => skipped.push((i, e)),
            }
        }
        read += chunk.len();
        step(0, read, unread.len())?;
    }
    // None readable: that's the error, not an empty chart set.
    if summaries.is_empty()
        && let Some((_, e)) = skipped.pop()
    {
        return Err(CompileError::Enc(e));
    }
    let skipped: Vec<(usize, String)> = skipped
        .into_iter()
        .map(|(i, e)| (i, e.to_string()))
        .collect();
    summaries.sort_by_key(|s| (std::cmp::Reverse(s.scale), s.index));
    start_where_coarser_end(&mut summaries);
    settle_rooms(&mut summaries)?;
    settle_water(&mut summaries)?;
    let fills: Vec<Option<u8>> = summaries
        .iter()
        .map(|s| {
            let first = *s.zooms.start();
            let coarser: Vec<Covering<'_>> = summaries
                .iter()
                .filter(|c| c.scale > s.scale)
                .map(|c| (c.coverage.as_slice(), c.cover_box))
                .collect();
            (first > FILL_ZOOM && has_uncovered_part(&s.coverage, &s.cover_box, &coarser))
                .then_some(FILL_ZOOM)
        })
        .collect();
    for (s, fill) in summaries.iter_mut().zip(fills) {
        s.fill_from = fill;
    }
    let sooner: Vec<bool> = summaries
        .iter()
        .map(|s| {
            s.intended_use >= HARBOR
                && has_uncovered_part(&s.coverage, &s.cover_box, &middle_charts(&summaries, s))
        })
        .collect();
    for (s, sooner) in summaries.iter_mut().zip(sooner) {
        s.sooner = sooner;
    }
    settle_names(&mut summaries);

    let min_zoom = summaries
        .iter()
        .map(|s| s.fill_from.unwrap_or(*s.zooms.start()))
        .min()
        .unwrap_or(0);
    let max_zoom = summaries
        .iter()
        .map(|s| *s.zooms.end())
        .max()
        .unwrap_or(MAX_ZOOM);
    let [west, south, east, north] = summaries.iter().map(|s| s.bounds).fold(
        [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
        |a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        },
    );
    let mut contours: Vec<f64> = summaries.iter().flat_map(|s| s.contours.clone()).collect();
    contours.sort_by(f64::total_cmp);
    contours.dedup();
    let mut marks: Vec<symbols::MarkSymbol> =
        summaries.iter().flat_map(|s| s.symbols.clone()).collect();
    marks.sort();
    marks.dedup();
    let scale = summaries.iter().map(|s| s.scale).min().unwrap_or(0);
    let about = metadata(
        name,
        [west, south, east, north],
        min_zoom..=max_zoom,
        &contours,
        scale,
    );

    // What has to be cut: the cells made from something else than in the old set.
    let of: Vec<&Version> = summaries
        .iter()
        .filter_map(|s| versions.get(s.index))
        .collect();
    let inputs = inputs(
        &summaries,
        &of.iter().map(|v| v.version.as_str()).collect::<Vec<_>>(),
    );
    let known = old;
    let plan = known
        .as_ref()
        .and_then(|old| Plan::update(old, &of, &inputs, max_zoom));
    // None when all are compiled, also if some summaries came from it.
    let old = known.as_ref().filter(|_| plan.is_some());
    let mut index = match old {
        Some(old) => {
            mbtiles::create_from(old.path(), out, &about)?;
            objects::ObjectsWriter::open(out, max_zoom)?
        }
        None => {
            mbtiles::create(out, &about)?;
            objects::ObjectsWriter::create(out, max_zoom)?
        }
    };
    let updated = plan.as_ref().map(|p| p.cut.len());
    let Plan { numbers, cut, gone } = plan
        .or_else(|| Plan::all(summaries.len()))
        .ok_or_else(crashed)?;

    // 2. Each of those cells' items (hidden where a finer cell takes over) and its tile pieces; of
    // an update's, the pieces that aren't as they were.
    let mut facts = Vec::with_capacity(cut.len());
    let mut changed = update::Changed::new();
    let in_old = |number: u32| -> Result<HashMap<tile::TileId, u64>, CompileError> {
        match old {
            // Without them its old shapes would stay on the map.
            Some(old) => Ok(old.tiles(number).ok_or_else(crashed)?.into_iter().collect()),
            None => Ok(HashMap::new()),
        }
    };
    for &number in &gone {
        for tile in in_old(number)?.into_keys() {
            changed.entry(tile).or_default().insert(number);
        }
        index.remove(number)?;
    }
    cut_cells(&summaries, &cut, load, &mut |k, cell, items, pieces| {
        let (Some(&number), Some(&chart), Some(&inputs)) =
            (numbers.get(k), of.get(k), inputs.get(k))
        else {
            return Err(crashed());
        };
        let before = old
            .and_then(|o| o.chart(&chart.name))
            .filter(|m| m.number == number);
        let mut was_in = match before {
            Some(_) => in_old(number)?,
            None => HashMap::new(),
        };
        let tiles = update::in_tiles(&pieces);
        let mut same = BTreeSet::new();
        for (tile, print) in &tiles {
            if was_in.remove(tile) == Some(*print) {
                same.insert(*tile);
            } else {
                changed.entry(*tile).or_default().insert(number);
            }
        }
        for tile in was_in.into_keys() {
            changed.entry(tile).or_default().insert(number);
        }
        for piece in pieces.iter().filter(|p| !same.contains(&p.0)) {
            parts.add(piece, number)?;
        }
        let made = Made {
            number,
            version: chart.version.clone(),
            inputs,
            items: items_print(&items),
        };
        let same_version = before.is_some_and(|b| b.version == made.version);
        if !(same_version && before.is_some_and(|b| b.items == made.items)) {
            if before.is_some() {
                index.remove(number)?;
            }
            index.add(number, &cell, &items)?;
        }
        let i = summaries.get(k).map_or(0, |s| s.index);
        let summary = match parts.summary(i)? {
            Some(s) => Some(s),
            // From the old set; a copy of it has that already.
            None if same_version => None,
            None => known
                .as_ref()
                .and_then(|o| o.summary(o.same(chart)?.number)),
        };
        facts.push(Fact {
            chart: chart.clone(),
            made,
            tiles,
            summary,
        });
        step(1, facts.len(), cut.len())
    })?;
    index.finish()?;
    enlarged::Outlines::write(
        out,
        summaries.iter().map(|s| {
            let own = enlarged::own_zoom(s.natural);
            (own, *s.zooms.start(), s.coverage.as_slice())
        }),
    )?;
    update::write_facts(out, facts, &gone)?;

    // 3. The pieces, tile by tile, into `out`.
    let changed = old.map(|_| changed);
    let (tiles, tile_bytes) = parts.merge(out, changed, threads(), &mut |merged, total| {
        step(2, merged, total).is_ok()
    })?;

    let file_name = out
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    write_sprites(&marks, name, out)?;
    let chart_style = style::style(
        [west, south, east, north],
        &format!("mbtiles://{{TILES_DIR}}/{file_name}"),
        "file://{DATA_DIR}/fonts/{fontstack}/{range}.pbf",
        &format!("file://{{CHARTS_DIR}}/{}", sprite_name(name, Palette::Day)),
        &contours,
        DEFAULT_SAFETY_DEPTH,
    );
    std::fs::write(
        out.with_extension("style.json"),
        serde_json::to_string_pretty(&chart_style)?,
    )?;

    Ok(Compiled {
        tiles,
        tile_bytes,
        updated,
        bounds: [west, south, east, north],
        contours,
        skipped,
    })
}

/// What [`update`] does.
struct Plan {
    /// The cells' numbers in the chart set (update.rs), and which to cut; both in drawing order.
    numbers: Vec<u32>,
    cut: Vec<usize>,
    /// The numbers of the old set's charts that go.
    gone: Vec<u32>,
}

impl Plan {
    fn all(n: usize) -> Option<Plan> {
        Some(Plan {
            numbers: update::numbers(&vec![None; n])?,
            cut: (0..n).collect(),
            gone: Vec::new(),
        })
    }

    /// From `old` to `charts`; None when all are to be compiled.
    fn update(old: &Old, charts: &[&Version], inputs: &[u64], max_zoom: u8) -> Option<Plan> {
        // The index says of each object whether it shows at every zoom from there up.
        if old.max_zoom != max_zoom {
            return None;
        }
        // A new edition keeps its number, unless another scale moves it in the drawing order.
        let keep = |new_editions: bool| {
            let number = |c: &&Version| {
                old.chart(&c.name)
                    .filter(|m| new_editions || m.version == c.version)
                    .map(|m| m.number)
            };
            update::numbers(&charts.iter().map(number).collect::<Vec<_>>())
        };
        let numbers = keep(true).or_else(|| keep(false))?;
        let cut: Vec<usize> = charts
            .iter()
            .zip(&numbers)
            .zip(inputs)
            .enumerate()
            .filter(|(_, ((c, number), inputs))| {
                old.chart(&c.name)
                    .is_none_or(|m| m.number != **number || m.inputs != **inputs)
            })
            .map(|(k, _)| k)
            .collect();
        // Cutting is less than half of the work of compiling all, and copying and taking tiles apart
        // comes on top.
        if 2 * cut.len() > charts.len() {
            return None;
        }
        // By name too: a new chart can get the number of one that goes.
        let stay: BTreeSet<u32> = charts
            .iter()
            .zip(&numbers)
            .filter(|(c, number)| old.chart(&c.name).is_some_and(|m| m.number == **number))
            .map(|(_, number)| *number)
            .collect();
        Some(Plan {
            gone: old
                .charts()
                .map(|m| m.number)
                .filter(|n| !stay.contains(n))
                .collect(),
            numbers,
            cut,
        })
    }
}

/// A fingerprint of what the object index has of a cell, apart from its own file.
fn items_print(items: &[tile::Item]) -> u64 {
    let mut out = Vec::new();
    for i in items {
        i.layer.number().put(&mut out);
        i.properties.put(&mut out);
        i.shape.put(&mut out);
        i.minzoom.put(&mut out);
        i.maxzoom.put(&mut out);
        i.source.put(&mut out);
    }
    pack::fingerprint(&out)
}

/// The MBTiles metadata of a chart set.
fn metadata(
    name: &str,
    [west, south, east, north]: [f64; 4],
    zooms: std::ops::RangeInclusive<u8>,
    contours: &[f64],
    scale: u32,
) -> Vec<(&'static str, String)> {
    let layers: Vec<serde_json::Value> = Layer::ALL
        .iter()
        .map(|l| {
            let fields: serde_json::Map<String, serde_json::Value> = l
                .fields()
                .iter()
                .chain(&[("minz", "Number")])
                .map(|(k, t)| ((*k).to_string(), (*t).into()))
                .collect();
            serde_json::json!({ "id": l.name(), "fields": fields })
        })
        .collect();
    // Built as JSON, not pieced together as text.
    let json = serde_json::json!({
        "vector_layers": layers,
        "chartplotter": { "contours": contours, "scale": scale },
    })
    .to_string();
    vec![
        ("name", name.to_string()),
        ("format", "pbf".to_string()),
        ("type", "overlay".to_string()),
        ("minzoom", zooms.start().to_string()),
        ("maxzoom", zooms.end().to_string()),
        ("bounds", format!("{west},{south},{east},{north}")),
        (
            "center",
            format!("{},{},14", (west + east) / 2.0, (south + north) / 2.0),
        ),
        ("attribution", "NOAA ENC (not for navigation)".to_string()),
        ("json", json),
    ]
}

/// Each tile's features per layer, in item order.
type Tiles = BTreeMap<(tile::TileId, u8), Vec<tile::TileFeature>>;

/// Cell `k` (in drawing order) cut into its tile pieces, with its items for the object
/// index: read again, its items hidden where a finer cell takes over. Three zoom ranges: its
/// own, below them to fill gaps ([`fill_below`]), above them under finer charts ([`fill_above`]).
fn cut_cell(
    summaries: &[Summary],
    k: usize,
    load: &(dyn Fn(usize) -> Result<Cell, crate::Error> + Sync),
) -> Result<(Cell, Vec<tile::Item>, Vec<Piece>), CompileError> {
    let Some(me) = summaries.get(k) else {
        return Err(CompileError::Enc(crate::Error::Malformed("no such cell")));
    };
    let cell = load(me.index)?;
    // From here on only those: all that's used of them is in this cell's fingerprint ([`inputs`]).
    let (before, after): (Vec<_>, Vec<_>) =
        near(summaries, k).into_iter().partition(|(i, ..)| *i <= k);
    let after: Vec<&Summary> = after.into_iter().map(|(_, s, _)| s).collect();
    let summaries: Vec<&Summary> = before
        .into_iter()
        .map(|(_, s, _)| s)
        .chain(after.iter().copied())
        .collect();
    let summaries = summaries.as_slice();
    // Finer cells (later in the order): their coverage and per-layer takeover zooms.
    let finer: Vec<&Summary> = after
        .iter()
        .copied()
        .filter(|f| f.scale < me.scale && !f.coverage.is_empty())
        .collect();
    let middle = if me.sooner {
        middle_charts(summaries.iter().copied(), me)
    } else {
        Vec::new()
    };
    // For each finer chart showing its details sooner, the coastal and approach charts over it:
    // where one is, its details aren't sooner, so this chart mustn't give way sooner there.
    let finer_middle: Vec<Option<Vec<Covering<'_>>>> = finer
        .iter()
        .map(|f| {
            f.sooner
                .then(|| middle_charts(summaries.iter().copied(), f))
        })
        .collect();
    let (mut items, safety_index, shore) = own_items(&cell, me, &finer, &middle, &finer_middle);
    let mut fill = fill_below(&cell, me);
    fill.extend(fill_depths(me, &finer, &items));
    let lenders = lenders(me, &finer, &items);
    let kept = shore_kept(me, &items, &shore, &lenders.taken);
    let started: Vec<Finer> = finer.iter().map(|f| f.takes_over()).collect();
    let stripes = Stripes::new(&after, me);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut encode = |tiles: Tiles| {
        pieces.extend(
            tiles
                .into_iter()
                .map(|((id, layer), features)| (id, layer, tile::part::encode(&features))),
        );
    };
    let first = *me.zooms.start();
    let lowest = items.iter().map(|i| i.minzoom).min().unwrap_or(first);
    // The cell's land first, and the water it says next to nothing of; then what it takes from
    // finer charts; then its own water over that.
    let below = |i: &tile::Item| {
        i.layer == Layer::Land || (i.layer == Layer::DepthAreas && water::is_vague(&i.properties))
    };
    // One zoom at a time, as what's drawn simply and what's borrowed is made for each: a chart of a
    // whole coast takes in the water of hundreds.
    for z in me.fill_from.unwrap_or(first).min(first).min(lowest)..=*me.zooms.end() {
        let mut simple = own_simply(me, z, &started, &shore);
        simple.sort_by_key(|i| !below(i));
        let split = simple.partition_point(below);
        let (simple_below, simple_above) = simple.split_at(split);
        let borrowed = borrow_water(me, z, &lenders, &shore);
        let off_shore = if (first.max(water::FROM)..me.own_from).contains(&z) {
            structures_off_shore(&kept, z, &shore)
        } else {
            Vec::new()
        };
        // Its areas as `simple` has them; its shore too until its own zooms, then as `kept` has it.
        let own = |i: &&tile::Item| {
            i.minzoom <= z
                && z <= i.maxzoom
                && match (i.layer, &i.shape) {
                    (Layer::DepthAreas | Layer::Land, tile::Shape::Area(_)) => z < first,
                    (Layer::Coastline | Layer::Structures, tile::Shape::Lines(_)) => {
                        z < water::FROM || z >= me.own_from && i.source == KEPT
                    }
                    _ => true,
                }
        };
        let order = items
            .iter()
            .filter(|i| below(i))
            .chain(&fill)
            .filter(own)
            .map(|i| (i, false))
            .chain(
                simple_below
                    .iter()
                    .chain(&borrowed)
                    .chain(simple_above)
                    .map(|i| (i, true)),
            )
            .chain(
                items
                    .iter()
                    .filter(|i| !below(i))
                    .chain(&kept)
                    .filter(own)
                    .chain(&off_shore)
                    .map(|i| (i, false)),
            );
        let mut tiles = Tiles::new();
        for (item, simplified) in order {
            let Some((layer, properties)) = tile_layer(item) else {
                continue;
            };
            let cut = if simplified {
                tile::cut_as_is(&item.shape, z)
            } else {
                tile::cut(&item.shape, z)
            };
            for (id, geometry) in cut {
                let feature = tile::TileFeature {
                    chart: 0,
                    properties: properties.to_vec(),
                    geometry,
                };
                let to = tiles.entry((id, layer.number())).or_default();
                if item.layer == Layer::DepthAreas {
                    stripes.add(to, id, feature);
                } else {
                    to.push(feature);
                }
            }
        }
        encode(tiles);
    }
    let mut tiles = Tiles::new();
    fill_above(&mut tiles, summaries, me, &finer, &items, &stripes);
    encode(tiles);
    // The index: the same items as the map's, but the safety ones as `safety_index` has them.
    items.retain(|i| !is_safety(i));
    items.extend(safety_index);
    // Its borrowed depths only for the message on purple ones (FR-ENV-004).
    items.extend(
        fill.into_iter()
            .filter(|i| depth_of(i).is_some_and(|d| d.tidal)),
    );
    Ok((cell, items, pieces))
}

/// Marks a chart's water from the zoom it's drawn at twice the chart's scale (enlarged.rs).
struct Stripes {
    from: u8,
    /// The charts over it, and those of the same scale drawn after it: where two overlap, only one
    /// has the stripes.
    over: enlarged::Finer,
}

impl Stripes {
    /// `after`: the charts drawn after this one.
    fn new(after: &[&Summary], me: &Summary) -> Stripes {
        let over = after
            .iter()
            .filter(|f| coverage::boxes_meet(&f.cover_box, &me.cover_box))
            .map(|f| (*f.zooms.start(), f.coverage.as_slice()));
        Stripes {
            from: enlarged::from(enlarged::own_zoom(me.natural)),
            over: enlarged::Finer::new(over),
        }
    }

    /// Add a depth area to its tile. Where a more detailed chart takes part of it, that part
    /// stays as it is, under that chart, and the rest is drawn once more, marked.
    fn add(&self, to: &mut Vec<tile::TileFeature>, id: tile::TileId, mut area: tile::TileFeature) {
        if id.z < self.from {
            to.push(area);
            return;
        }
        let mark = ("from".to_string(), tile::Value::Int(i64::from(self.from)));
        let Some(left) = self.over.left_of(id, &area.geometry) else {
            area.properties.push(mark);
            to.push(area);
            return;
        };
        let mut properties = area.properties.clone();
        properties.push(mark);
        to.push(area);
        to.extend(left.into_iter().map(|geometry| tile::TileFeature {
            chart: 0,
            properties: properties.clone(),
            geometry,
        }));
    }
}

/// The cell's items at its own zooms, each hidden where a finer cell takes its layer over;
/// and the object index's own copies of the safety items, hidden only where a finer cell
/// starts; and its shore. `middle`: the coastal and approach charts over a harbor chart
/// ([`shown_sooner`]).
fn own_items(
    cell: &Cell,
    me: &Summary,
    finer: &[&Summary],
    middle: &[Covering<'_>],
    finer_middle: &[Option<Vec<Covering<'_>>>],
) -> (Vec<tile::Item>, Vec<tile::Item>, water::Shore) {
    let first = *me.zooms.start();
    let mut items = Vec::new();
    let mut safety_index = Vec::new();
    let from_first: Vec<Finer> = finer.iter().map(|f| f.takes_over()).collect();
    let mine = portrayal::items(cell, me.zooms.clone());
    let depths: Vec<Depth> = mine.iter().filter_map(depth_of).collect();
    let mut depth_rooms = depth_rooms(&depths, &me.coverage).into_iter();
    let contours: Vec<&Vec<Vec<crate::Pos>>> = mine
        .iter()
        .filter_map(|i| match &i.shape {
            tile::Shape::Lines(lines) if i.layer == Layer::Contours => Some(lines),
            _ => None,
        })
        .collect();
    let shore = water::Shore::of(&mine, &me.coverage);
    let mut line_rooms =
        water::line_rooms(&contours, &shore, Kind::DepthLines.show().apart).into_iter();
    for mut item in mine {
        if item.layer != Layer::Names {
            let feature = cell.features.get(item.source);
            let depth_room = match (item.layer, &item.shape) {
                (Layer::Contours, tile::Shape::Lines(_)) => line_rooms.next(),
                _ => depth_of(&item)
                    .and_then(|_| depth_rooms.next())
                    .map(|room| {
                        if room.shore {
                            item.properties.push(shore_number());
                        }
                        room.zoom
                    }),
            };
            let Some((item, from_finest)) = by_table(item, me, feature, depth_room) else {
                continue;
            };
            if is_safety(&item) {
                // A tap lists what a boat could hit from the finest chart that covers the spot,
                // from that chart's first zoom: a bridge's piers mustn't be listed from one zoom
                // and the bridge, with its clearance, only from a later one.
                let mut whole = item.clone();
                whole.minzoom = whole.minzoom.min(first);
                if from_finest && let Some(kind) = detail::kind_of(&item) {
                    // Also one the map has no room for yet.
                    whole.minzoom = whole.minzoom.min(kind.show().from as u8);
                }
                if from_finest {
                    safety_index.push(whole);
                } else {
                    safety_index.extend(hide_where_finer(whole, &from_first));
                }
            }
            if from_finest {
                if !under_its_beacon(&item, me) {
                    items.push(item);
                }
                continue;
            }
            let precautionary = cell.features.get(item.source).and_then(precautionary_area);
            match precautionary {
                None => items.extend(hide_where_finer(item, &from_first)),
                // A precautionary area's limit and triangle give way only to a chart that has
                // the area too: its polygon stays, and would be left without either.
                Some(mine) => {
                    let same: Vec<Finer> = finer
                        .iter()
                        .filter(|f| {
                            f.precautionary
                                .iter()
                                .any(|theirs| coverage::areas_overlap(mine, theirs))
                        })
                        .map(|f| f.takes_over())
                        .collect();
                    items.extend(hide_where_finer(item, &same));
                }
            }
            continue;
        }
        let item = if me.sooner {
            shown_sooner(item, first, middle)
        } else {
            item
        };
        let item = cities::shown_sooner(item, first);
        let Some(mut item) = repeated_names::wait(item, &me.later) else {
            continue;
        };
        if let Some(from) = same_name_from(&item, me, finer) {
            item.maxzoom = item.maxzoom.min(from.saturating_sub(1));
            if item.minzoom <= item.maxzoom {
                items.push(item);
            }
            continue;
        }
        let key = takeover_key(&item);
        let at = matches!(item.shape, tile::Shape::Points(_)).then(|| spot(&item.shape));
        let starts: Vec<Finer> = finer
            .iter()
            .zip(finer_middle)
            .filter_map(|(f, f_middle)| {
                // A name gives way only to a name of its kind: a harbor cell without the town's
                // name mustn't take the town's name away.
                let start = *f.starts.get(key)?;
                let start = give_way_from(start, *f.zooms.start(), f_middle.as_deref(), at);
                Some(Finer {
                    coverage: f.coverage.as_slice(),
                    bbox: f.cover_box,
                    start,
                })
            })
            .collect();
        items.extend(hide_where_finer(item, &starts));
    }
    (items, safety_index, shore)
}

/// The zoom from which a feature is `px` pixels across, to the half level.
fn size_room(geometry: &Geometry, px: f64) -> f32 {
    let (Geometry::Lines(parts) | Geometry::Area(parts)) = geometry else {
        return 0.0;
    };
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in parts.iter().flatten() {
        let s = Spot::new(*p, 0.0);
        b = [b[0].min(s.x), b[1].min(s.y), b[2].max(s.x), b[3].max(s.y)];
    }
    let across = (b[2] - b[0]).max(b[3] - b[1]).max(1e-9);
    let zoom = (px / (512.0 * across)).log2();
    ((zoom * 2.0).ceil() / 2.0).clamp(0.0, f64::from(MAX_ZOOM)) as f32
}

/// Whether a mark has a more important one at its spot, which it would cover on the map: a
/// beacon's daymark. A tap lists both.
fn under_its_beacon(item: &tile::Item, me: &Summary) -> bool {
    let tile::Shape::Points(points) = &item.shape else {
        return false;
    };
    let aid = points
        .first()
        .and_then(|p| me.aid_rooms.get(&portrayal::position_key(*p)));
    item.layer == Layer::Marks && aid.is_some_and(|a| rooms::mark_rank(item) > a.mark)
}

/// An item other than a name, by the table of what shows when (detail.rs) instead of its
/// chart's display limit (SCAMIN); and whether it comes from the finest chart that covers it at
/// every zoom. Buoys, lights and point dangers do (None: a finer chart covers this one), so each
/// is one object with one zoom to show from, wherever it is. The sea, the land and what's drawn
/// with them come from the chart made for the zoom, `depth_room` for its depth
/// numbers and contours.
fn by_table(
    mut item: tile::Item,
    me: &Summary,
    feature: Option<&crate::Feature>,
    depth_room: Option<f32>,
) -> Option<(tile::Item, bool)> {
    let first = *me.zooms.start();
    let end = *me.zooms.end();
    item.properties
        .retain(|(k, _)| k != "minz" && !(k == "area" && item.layer == Layer::Soundings));
    let at = match &item.shape {
        tile::Shape::Points(points) => points.first().map(|p| portrayal::position_key(*p)),
        _ => None,
    };
    let mut from_finest = false;
    let mut room = depth_room;
    match (item.layer, at) {
        (Layer::Marks | Layer::Lights, Some(at)) => {
            let aid = me.aid_rooms.get(&at)?;
            room = Some(aid.room);
            from_finest = true;
            if let Some(side) = aid.pair {
                // Which of the two is drawn on top, its light too (style.rs).
                let order = match side {
                    Side::Port => 1,
                    Side::Starboard => 2,
                };
                item.properties
                    .push(("pair".to_string(), tile::Value::Int(order)));
            }
            let lit = aid.lit && item.layer == Layer::Marks;
            if let Some(words) = aid.words.filter(|_| item.layer == Layer::Lights) {
                item.properties
                    .push(("words".to_string(), tile::Value::Number(f64::from(words))));
            }
            for (key, is) in [("lit", lit), ("far", aid.far)] {
                if is {
                    item.properties
                        .push((key.to_string(), tile::Value::Bool(true)));
                }
            }
        }
        (Layer::Dangers, Some(at)) => {
            room = Some(*me.danger_rooms.get(&at)?);
            from_finest = true;
        }
        _ => {}
    }
    let lowest = if from_finest { 0 } else { first };
    let kind = detail::kind_of(&item);
    let show = kind.map(Kind::show);
    if kind == Some(Kind::Limits) {
        // An area by its size. Not a ferry route or a cable: each chart has its own piece of one,
        // and it would come and go along its way.
        let area = feature.filter(|f| matches!(f.geometry, Geometry::Area(_)));
        room = area.map(|f| size_room(&f.geometry, detail::LIMIT_SIZE));
    }
    item.minzoom = show.map_or(first, |s| {
        s.in_tiles(f64::from(room.unwrap_or(0.0)))
            .max(lowest)
            .min(end)
    });
    item.maxzoom = end;
    if let Some(room) = room {
        item.properties
            .push(("room".to_string(), tile::Value::Number(f64::from(room))));
    }
    Some((item, from_finest))
}

/// The zoom from which a finer chart shows the same town's or land's name; None if none does, or
/// for any other item. Any finer chart, also one beside the name's spot: a town can cross a
/// chart's edge, and is named in the chart that has the most of it.
fn same_name_from(item: &tile::Item, me: &Summary, finer: &[&Summary]) -> Option<u8> {
    if item.layer != Layer::Names {
        return None;
    }
    let mine = repeated_names::of(&me.names, item.source)?;
    finer
        .iter()
        .filter_map(|f| repeated_names::finer_from(mine, &f.names, &f.later))
        .min()
}

/// The first zoom of a chart that has nothing coarser under it.
const ALONE_FROM: u8 = 8;
/// No chart starts sooner than this for want of a coarser one: a harbor chart over a 1:3,500,000
/// one would otherwise put its thousands of areas in a few tiles.
const START_FLOOR: u8 = 6;
/// A chart starts sooner once this share of it would otherwise show a coarser chart enlarged.
const GAP_SHARE: f64 = 0.1;

/// Each chart's first zoom, where the charts over it leave a gap (#97): a chart is drawn from
/// where the next coarser one over the same water reaches its own scale, or the map would show
/// that one enlarged several times until the finer chart starts (the Delaware below Philadelphia:
/// a 1:1,200,000 chart, then nothing until the harbor charts at zoom 11). `summaries` coarsest
/// first; their names' and layers' first zooms follow.
fn start_where_coarser_end(summaries: &mut [Summary]) {
    let starts: Vec<u8> = summaries
        .iter()
        .map(|s| {
            let first = *s.zooms.start();
            let coarser: Vec<&Summary> = summaries
                .iter()
                .filter(|c| c.scale > s.scale && coverage::boxes_meet(&c.cover_box, &s.cover_box))
                .collect();
            let points = samples(&s.coverage, &s.cover_box);
            let mut gaps: Vec<u8> = points
                .iter()
                .filter_map(|&p| {
                    // Coarsest first: the last that covers the point is the next coarser.
                    let next = coarser
                        .iter()
                        .rev()
                        .find(|c| under(&[(c.coverage.as_slice(), c.cover_box)], p));
                    let reached = next.map_or(f64::from(ALONE_FROM), |c| c.natural.floor());
                    (f64::from(first) - reached > 1.0).then_some(reached.max(0.0) as u8)
                })
                .collect();
            gaps.sort_unstable();
            if (gaps.len() as f64) < GAP_SHARE * points.len() as f64 {
                return first;
            }
            gaps.get(gaps.len() / 2)
                .map_or(first, |z| (*z).max(START_FLOOR).min(first))
        })
        .collect();
    for (s, first) in summaries.iter_mut().zip(starts) {
        s.zooms = first..=*s.zooms.end();
        for z in s.starts.values_mut() {
            *z = (*z).max(first);
        }
        for name in &mut s.names {
            name.drawn_from(first);
        }
    }
}

/// A chart's buoys, beacons and lights, and its point dangers.
type Places = (Vec<Place>, Vec<Place>);

/// From which zoom each buoy, light and point danger has room (rooms.rs), over all charts
/// together, each from the finest chart that covers it.
fn settle_rooms(summaries: &mut [Summary]) -> Result<(), CompileError> {
    let all: Vec<usize> = (0..summaries.len()).collect();
    let mut kept: Vec<Places> = Vec::with_capacity(all.len());
    for chunk in all.chunks(threads()) {
        kept.extend(in_parallel(chunk, &|k| {
            let Some(me) = summaries.get(k) else {
                return Ok((Vec::new(), Vec::new()));
            };
            let finer: Vec<Covering<'_>> = summaries
                .iter()
                .skip(k + 1)
                .filter(|f| f.scale < me.scale && coverage::boxes_meet(&f.cover_box, &me.bounds))
                .map(|f| (f.coverage.as_slice(), f.cover_box))
                .collect();
            let keep = |places: &[Place]| {
                places
                    .iter()
                    .filter(|p| !under(&finer, p.at))
                    .copied()
                    .collect()
            };
            Ok((keep(&me.aids), keep(&me.dangers)))
        })?);
    }
    let room = |pick: &(dyn Fn(&Places) -> &Vec<Place> + Sync), aids: bool| {
        let kind = if aids { Kind::FarLights } else { Kind::Dangers };
        let apart = |zoom: f64| {
            if aids {
                detail::aids_apart(zoom)
            } else {
                detail::DANGERS_APART
            }
        };
        let spots: Vec<Spot> = kept
            .iter()
            .flat_map(pick)
            .map(|p| {
                let mut s = Spot::new(p.at, p.rank);
                if aids && !p.far {
                    // Not in a far light's way before it's shown itself.
                    s.from = (Kind::Marks.show().from - 1.0) as f32;
                }
                s
            })
            .collect();
        let paired = if aids {
            let places: Vec<Place> = kept.iter().flat_map(pick).copied().collect();
            rooms::facing(&places)
        } else {
            Vec::new()
        };
        let from = kind.show().from - 1.0;
        rooms::rooms(&spots, &paired, apart, from..=f64::from(MAX_ZOOM))
            .into_iter()
            .enumerate()
            .map(|(i, room)| (room, paired.get(i).is_some_and(Option::is_some)))
            .collect::<Vec<_>>()
    };
    // The lights' descriptions, among each other.
    let words = || {
        let lit = kept.iter().flat_map(|k| &k.0).filter(|p| p.lit);
        let spots: Vec<Spot> = lit.map(|p| Spot::new(p.at, p.rank)).collect();
        let from = Kind::Marks.show().from;
        let apart = |_| detail::WORDS_APART;
        rooms::rooms(&spots, &[], apart, from..=f64::from(MAX_ZOOM))
    };
    let (aids, words, dangers) = std::thread::scope(|scope| {
        let aids = scope.spawn(|| room(&|k| &k.0, true));
        let words = scope.spawn(words);
        let dangers = room(&|k| &k.1, false);
        (aids.join(), words.join(), dangers)
    });
    // Without its room no buoy or light is on the map: rather no chart set than one without them.
    let aids = aids.map_err(|_| crashed())?;
    let mut words = words.map_err(|_| crashed())?.into_iter();
    let (mut aids, mut dangers) = (aids.into_iter(), dangers.into_iter());
    for (s, (mine, risks)) in summaries.iter_mut().zip(&kept) {
        s.aid_rooms = mine
            .iter()
            .zip(aids.by_ref())
            .map(|(p, (room, pair))| {
                let (lit, far) = (p.lit, p.far);
                let words = if lit { words.next() } else { None };
                (
                    p.key,
                    AidRoom {
                        room,
                        mark: p.mark,
                        words: words.map(|w| w.max(room)),
                        lit,
                        far,
                        pair: p.side.filter(|_| pair),
                    },
                )
            })
            .collect();
        s.danger_rooms = risks
            .iter()
            .zip(dangers.by_ref())
            .map(|(p, (room, _))| (p.key, room))
            .collect();
        s.aids = Vec::new();
        s.dangers = Vec::new();
    }
    Ok(())
}

/// Which of the names of places in several pieces wait for another (repeated_names.rs), once
/// `sooner` is known for every cell.
fn settle_names(summaries: &mut [Summary]) {
    let sooner_names: Vec<Vec<repeated_names::Piece>> = summaries
        .iter()
        .map(|s| names_shown_sooner(s, summaries))
        .collect();
    for (s, names) in summaries.iter_mut().zip(sooner_names) {
        s.names = names;
    }
    let names: Vec<&[repeated_names::Piece]> =
        summaries.iter().map(|s| s.names.as_slice()).collect();
    let later = repeated_names::later(&names, &|cell, piece| {
        name_lost_from(summaries, cell, piece)
    });
    for (s, later) in summaries.iter_mut().zip(later) {
        s.later = later;
    }
}

/// The cell's names, with the zooms they really show from: a harbor chart's sooner where
/// [`shown_sooner`] shows them sooner, then a listed city's. In the order of [`own_items`]: the
/// other way around, a city would seem to show up to two zooms before it does.
fn names_shown_sooner(s: &Summary, summaries: &[Summary]) -> Vec<repeated_names::Piece> {
    let mut names = s.names.clone();
    let first = f64::from(*s.zooms.start());
    if s.sooner {
        let middle = middle_charts(summaries, s);
        for name in &mut names {
            if !under(&middle, name.at) {
                name.from = (name.from - f64::from(HARBOR_SOONER)).max(first);
            }
        }
    }
    for name in &mut names {
        if let Some(city) = name.city_from {
            name.from = name.from.min(f64::from(city).max(first));
        }
    }
    names
}

/// The zoom from which cell `k`'s name `piece` is hidden by a finer chart that doesn't have it
/// ([`own_items`]: from where that chart shows its first name of the kind); None if it isn't, or
/// if a finer chart does have it, as it stays until that one shows.
fn name_lost_from(summaries: &[Summary], k: usize, piece: &repeated_names::Piece) -> Option<u8> {
    let me = summaries.get(k)?;
    let finer = || summaries.iter().filter(|f| f.scale < me.scale);
    let named =
        |f: &Summary| repeated_names::finer_from(piece, &f.names, &HashMap::new()).is_some();
    if finer().any(named) {
        return None;
    }
    let key = if piece.kind == "town" {
        "names:town"
    } else {
        "names:land"
    };
    finer()
        .filter(|f| under(&[(f.coverage.as_slice(), f.cover_box)], piece.at))
        .filter_map(|f| {
            let start = *f.starts.get(key)?;
            let middle = f.sooner.then(|| middle_charts(summaries, f));
            Some(give_way_from(
                start,
                *f.zooms.start(),
                middle.as_deref(),
                Some(piece.at),
            ))
        })
        .min()
}

/// Intended use from which a chart is a harbor chart (S-57 INTU 5; 6 is berthing).
const HARBOR: u8 = 5;

/// How many zoom levels sooner a harbor chart's details are shown where no coastal or approach
/// chart is over it (FR-CHT-002, #61).
const HARBOR_SOONER: u8 = 2;

fn is_middle(intended_use: u8) -> bool {
    matches!(intended_use, 3 | 4)
}

/// The coastal and approach charts coarser than `me`: their coverage and its box.
fn middle_charts<'a>(
    summaries: impl IntoIterator<Item = &'a Summary>,
    me: &Summary,
) -> Vec<Covering<'a>> {
    summaries
        .into_iter()
        .filter(|c| c.scale > me.scale && is_middle(c.intended_use))
        .map(|c| (c.coverage.as_slice(), c.cover_box))
        .collect()
}

/// A harbor chart's item where no coastal or approach chart is over it (judged at the middle of
/// its box): its display limit (SCAMIN, "minz") [`HARBOR_SOONER`] levels sooner, never before
/// the chart's `first` zoom. A harbor chart's limits are set for a coarser chart to take over
/// further out; on a narrow river or a small harbor NOAA makes none between the harbor chart
/// and a 1:700,000 one (the Delaware above Philadelphia: NOAA's limits there put buoys at zoom
/// 13.8 and depths at 14.5, with the chart drawn from 11), so nothing would take over.
fn shown_sooner(mut item: tile::Item, first: u8, middle: &[Covering<'_>]) -> tile::Item {
    let Some(minz) = item.properties.iter_mut().find_map(|(k, v)| match v {
        tile::Value::Number(z) if k == "minz" => Some(z),
        _ => None,
    }) else {
        return item;
    };
    if under(middle, spot(&item.shape)) {
        return item;
    }
    let sooner = (*minz - f64::from(HARBOR_SOONER)).max(f64::from(first));
    *minz = sooner;
    item.minzoom = item.minzoom.min(sooner.floor() as u8).max(first);
    item
}

/// The zoom from which a coarser chart's item at `at` gives way to a finer chart that starts the
/// layer at `start` (its first zoom `first`): where the finer chart shows its details sooner
/// ([`shown_sooner`]: `middle` is the coastal and approach charts over it; None, it doesn't), as
/// much sooner, judged at the same spot as the finer chart judges its own. Only for points
/// (`at` None for lines and areas): a buoy's or a sounding's spot is where the finer chart has
/// its own, but the middle of a long line or a large area can fall on the other side of a
/// coastal chart's edge from the finer chart's, and a layer missing for two zooms is worse than
/// one drawn twice.
fn give_way_from(
    start: u8,
    first: u8,
    middle: Option<&[Covering<'_>]>,
    at: Option<crate::Pos>,
) -> u8 {
    match (middle, at) {
        (Some(m), Some(at)) if !under(m, at) => start.saturating_sub(HARBOR_SOONER).max(first),
        _ => start,
    }
}

/// Where an item is judged to be, for [`shown_sooner`] and the takeover: the middle of its box.
fn spot(shape: &tile::Shape) -> crate::Pos {
    let b = match shape {
        tile::Shape::Points(points) => line_box(points),
        tile::Shape::Lines(lines) | tile::Shape::Area(lines) => lines
            .iter()
            .map(|l| line_box(l))
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            }),
    };
    crate::Pos {
        lon: (b[0] + b[2]) / 2.0,
        lat: (b[1] + b[3]) / 2.0,
    }
}

/// A chart's coverage and the box around it.
type Covering<'a> = (&'a [coverage::Polygon], [f64; 4]);

/// Whether one of `charts` covers `at`.
fn under(charts: &[Covering<'_>], at: crate::Pos) -> bool {
    charts
        .iter()
        .any(|(cov, bx)| coverage::box_has(bx, at) && coverage::contains(cov, at))
}

/// Below its first zoom, where no coarser chart reaches: only its depth areas and land (not
/// in the object index), so the map has no gaps at any zoom ([`FILL_ZOOM`]).
fn fill_below(cell: &Cell, me: &Summary) -> Vec<tile::Item> {
    let first = *me.zooms.start();
    let Some(from) = me.fill_from.filter(|&from| from < first) else {
        return Vec::new();
    };
    portrayal::items(cell, from..=first - 1)
        .into_iter()
        .filter(|i| {
            matches!(i.layer, Layer::DepthAreas | Layer::Land)
                && matches!(i.shape, tile::Shape::Area(_))
        })
        .map(|mut i| {
            // Whatever SCAMIN says: these zooms are the cell's to fill.
            i.minzoom = from;
            i.properties.retain(|(k, _)| k != "minz");
            i.properties = under_properties(&i);
            i.layer = Layer::Under;
            i
        })
        .collect()
}

/// How much farther than two depth numbers from each other one from a finer chart stays from this
/// chart's own.
const FILL_DEPTHS_APART: f64 = 1.3;

/// Depth numbers from the finer charts, where this chart is the one drawn and has none of its
/// own: a coarse chart often leaves a whole bay without. Never one that says more water than
/// this chart does there (deeper than its depth area, or on its land), and always the shallowest
/// around. `items` are this chart's own.
fn fill_depths(me: &Summary, finer: &[&Summary], items: &[tile::Item]) -> Vec<tile::Item> {
    let show = Kind::DepthNumbers.show();
    let first = *me.zooms.start();
    let low = f64::from(first).max(show.from - 1.0);
    let charts: Vec<&&Summary> = finer
        .iter()
        .filter(|f| coverage::boxes_meet(&f.cover_box, &me.cover_box))
        .collect();
    let lending = || charts.iter().filter(|f| *f.zooms.start() > first);
    if lending().all(|f| f.depths.is_empty()) {
        return Vec::new();
    }
    let reach = rooms::world(show.apart * FILL_DEPTHS_APART, low);
    let own: Vec<Spot> = items
        .iter()
        .filter_map(depth_of)
        .map(|d| Spot::new(d.at, d.depth as f32))
        .collect();
    let mut near = Near::new(reach);
    for (i, s) in (0..).zip(&own) {
        near.add(s, i);
    }
    // The depth areas and the land (None), with the box around each.
    type Deepest<'a> = (&'a [Vec<crate::Pos>], [f64; 4], Option<f64>);
    let areas: Vec<Deepest> = items
        .iter()
        .filter_map(|i| {
            let tile::Shape::Area(rings) = &i.shape else {
                return None;
            };
            let deepest = match i.layer {
                Layer::Land => None,
                Layer::DepthAreas => i.properties.iter().find_map(|(k, v)| match v {
                    tile::Value::Number(d) if k == "drval2" => Some(*d),
                    _ => None,
                }),
                _ => return None,
            };
            Some((rings.as_slice(), line_box(rings.first()?), deepest))
        })
        .collect();
    let agrees = |d: &Depth| {
        let mut wet = false;
        for (rings, bx, deepest) in &areas {
            if coverage::box_has(bx, d.at) && coverage::in_area(rings, d.at) {
                match deepest {
                    Some(deepest) if *deepest >= d.depth => wet = true,
                    _ => return false,
                }
            }
        }
        wet
    };
    let mut found: Vec<(Depth, u8)> = Vec::new();
    let mut numbers = Vec::new();
    for d in lending().flat_map(|f| &f.depths) {
        let mut number = DepthNumber::new(d.at, d.depth, d.around);
        let spot = &number.spot;
        let closest = near
            .around(spot)
            .filter_map(|i| own.get(i as usize))
            .map(|o| o.off2(spot))
            .fold(reach * reach, f64::min)
            .sqrt();
        let from = low + (reach / closest.max(1e-12)).log2();
        // Until a finer chart is the one drawn here: any of them, also one that starts no later than
        // this one and so lends nothing.
        let Some(start) = charts
            .iter()
            .filter(|f| under(&[(f.coverage.as_slice(), f.cover_box)], d.at))
            .map(|f| *f.zooms.start())
            .min()
        else {
            continue;
        };
        let until = start.saturating_sub(1).min(*me.zooms.end());
        if from.ceil() > f64::from(until)
            || !under(&[(me.coverage.as_slice(), me.cover_box)], d.at)
            || !agrees(d)
        {
            continue;
        }
        number.spot.from = from as f32;
        numbers.push(number);
        found.push((*d, until));
    }
    let zooms = low..=f64::from(MAX_ZOOM);
    let rooms = depth_numbers::rooms(&numbers, show.apart, zooms, &me.coverage);
    found
        .into_iter()
        .zip(rooms)
        .filter(|((_, until), room)| room.zoom <= f32::from(*until))
        .map(|((d, until), room)| {
            let shore = room.shore;
            let room = f64::from(room.zoom);
            let mut properties = vec![
                ("depth".to_string(), tile::Value::Number(d.depth)),
                ("room".to_string(), tile::Value::Number(room)),
            ];
            if d.tidal {
                properties.push(("tidal".to_string(), tile::Value::Int(1)));
            }
            if shore {
                properties.push(shore_number());
            }
            tile::Item {
                layer: Layer::Soundings,
                properties,
                shape: tile::Shape::Points(vec![d.at]),
                minzoom: show.in_tiles(room).max(first).min(until),
                maxzoom: until,
                source: objects::LENT,
            }
        })
        .collect()
}

/// Each chart's water only where no finer chart is, which has it better.
fn settle_water(summaries: &mut [Summary]) -> Result<(), CompileError> {
    let all: Vec<usize> = (0..summaries.len()).collect();
    let mut settled = Vec::with_capacity(all.len());
    for chunk in all.chunks(threads()) {
        settled.extend(in_parallel(chunk, &|k| {
            let Some(me) = summaries.get(k) else {
                return Ok(water::Water::default());
            };
            let over: Vec<Covering<'_>> = summaries
                .iter()
                .skip(k + 1)
                .filter(|f| f.scale < me.scale && coverage::boxes_meet(&f.cover_box, &me.bounds))
                .map(|f| (f.coverage.as_slice(), f.cover_box))
                .collect();
            Ok(me.water.changed(|z, mut drawn| {
                let clear = |lines: &[water::Line]| -> Vec<water::Line> {
                    lines
                        .iter()
                        .flat_map(|s| water::line_parts(s, z, |p| !under(&over, p)))
                        .collect()
                };
                drawn
                    .areas
                    .retain(|a| a.rings.iter().flatten().any(|&p| !under(&over, p)));
                water::Drawn {
                    streams: clear(&drawn.streams),
                    banks: clear(&drawn.banks),
                    areas: drawn.areas,
                }
            }))
        })?);
    }
    for (s, water) in summaries.iter_mut().zip(settled) {
        s.water = water;
    }
    Ok(())
}

/// A bank from a finer chart stays this many pixels from a chart's own shore.
const SHORES_APART: f64 = 1.5;

/// The finer charts a chart takes water from ([`borrow_water`]), and what it takes it for.
struct Lenders<'a> {
    from: Vec<Lender<'a>>,
    /// Those that take over its water that [`water::is_vague`].
    taken: Vec<Finer<'a>>,
    /// Where it has water of its own that says more.
    wet: water::Wet,
}

struct Lender<'a> {
    water: &'a water::Water,
    /// Up to this zoom: from the next it's drawn itself.
    until: u8,
    /// Its land too, where this chart says next to nothing, as that chart's shore isn't quite where
    /// this one's is.
    instead: bool,
    /// Charts between the two, which are drawn over this one once they start.
    between: Vec<Finer<'a>>,
}

fn lenders<'a>(me: &Summary, finer: &[&'a Summary], items: &[tile::Item]) -> Lenders<'a> {
    let first = (*me.zooms.start()).max(water::FROM);
    let vague = water::Wet::of(items, &me.cover_box, water::is_vague);
    let mut from = Vec::new();
    let mut taken = Vec::new();
    for f in finer {
        let mut until = f.zooms.start().saturating_sub(1).min(*me.zooms.end());
        if until < first || !coverage::boxes_meet(&f.cover_box, &me.cover_box) {
            continue;
        }
        let between: Vec<Finer> = finer
            .iter()
            .filter(|c| c.scale > f.scale && coverage::boxes_meet(&c.cover_box, &f.cover_box))
            .map(|c| c.takes_over())
            .collect();
        for c in &between {
            if covers_all(c.coverage, &c.bbox, f.cover_box) {
                until = until.min(c.start.saturating_sub(1));
            }
        }
        if until < first {
            continue;
        }
        let water = f.water.at(until);
        let mut points = water.areas.iter().flat_map(|a| a.rings.iter().flatten());
        let instead = points.any(|&p| vague.has(p));
        if instead {
            taken.push(Finer {
                start: first,
                ..f.takes_over()
            });
        }
        from.push(Lender {
            water: &f.water,
            until,
            instead,
            between,
        });
    }
    let wet = water::Wet::of(items, &me.cover_box, |p| !water::is_vague(p));
    Lenders { from, taken, wet }
}

/// At zoom `z`, the water finer charts have where this one has land, or water that
/// [`water::is_vague`], until they start: under this chart's own water, so its shape and depths stay
/// as this chart has them where it has any.
fn borrow_water(me: &Summary, z: u8, lenders: &Lenders, shore: &water::Shore) -> Vec<tile::Item> {
    let mut out = Vec::new();
    if z < *me.zooms.start() || lenders.from.iter().all(|f| f.until < z) {
        return out;
    }
    let mine = [(me.coverage.as_slice(), me.cover_box)];
    let left_out = |p: crate::Pos| !lenders.wet.has(p) && under(&mine, p);
    // Beside this chart's own shore a bank would be a second one.
    let beside = shore.near(z, SHORES_APART, false);
    for f in lenders.from.iter().filter(|f| z <= f.until) {
        let theirs = f.water.at(z);
        for a in theirs.areas {
            let wanted = if a.land {
                f.instead
            } else {
                a.rings.iter().flatten().any(|&p| left_out(p))
            };
            if wanted {
                out.push(area(a, z));
            }
        }
        let lines = [
            (theirs.streams, Layer::Streams),
            (theirs.banks, Layer::Coastline),
        ];
        for (lines, layer) in lines {
            for l in &lines {
                let wanted = |p| left_out(p) && (layer == Layer::Streams || !beside(p));
                for l in water::line_parts(l, z, wanted) {
                    out.extend(hide_where_finer(line(l, z, layer), &f.between));
                }
            }
        }
    }
    out
}

/// What marks an item [`shore_kept`] made.
const KEPT: usize = usize::MAX;

/// Lines along the shore: the coastline, and the piers and seawalls charted as lines.
fn is_shore(item: &tile::Item) -> bool {
    matches!(item.layer, Layer::Coastline | Layer::Structures)
        && matches!(item.shape, tile::Shape::Lines(_))
}

/// This chart's shore lines without what lies along water a finer chart has better (`taken`),
/// which would be a second shore beside that chart's.
fn shore_kept(
    me: &Summary,
    items: &[tile::Item],
    shore: &water::Shore,
    taken: &[Finer],
) -> Vec<tile::Item> {
    let lines = items.iter().filter(|i| is_shore(i));
    let kept = |i: tile::Item| tile::Item { source: KEPT, ..i };
    if taken.is_empty() {
        return lines.cloned().map(kept).collect();
    }
    let own = shore.near(*me.zooms.end(), 2.0, false);
    let covers: Vec<Covering<'_>> = taken.iter().map(|t| (t.coverage, t.bbox)).collect();
    lines
        .flat_map(|i| {
            let tile::Shape::Lines(lines) = &i.shape else {
                return None;
            };
            let lines: Vec<Vec<crate::Pos>> = lines
                .iter()
                .flat_map(|l| water::parts(l, |p| own(p) || !under(&covers, p)))
                .collect();
            (!lines.is_empty()).then(|| {
                kept(tile::Item {
                    shape: tile::Shape::Lines(lines),
                    ..i.clone()
                })
            })
        })
        .collect()
}

/// The piers and breakwaters charted as lines that reach out from the shore, for the zooms at which
/// the shore is drawn simply: a seawall along it would be a second shore beside that one.
fn structures_off_shore(kept: &[tile::Item], z: u8, shore: &water::Shore) -> Vec<tile::Item> {
    // Also of vague water: the simple shore is drawn along that too.
    let beside = shore.near(z, SHORES_APART, true);
    kept.iter()
        .filter(|i| i.layer == Layer::Structures && i.minzoom <= z && z <= i.maxzoom)
        .filter_map(|i| {
            let tile::Shape::Lines(lines) = &i.shape else {
                return None;
            };
            let lines: Vec<Vec<crate::Pos>> = lines
                .iter()
                .flat_map(|l| water::pieces(l, |p| !beside(p)))
                .collect();
            (!lines.is_empty()).then(|| tile::Item {
                shape: tile::Shape::Lines(lines),
                ..i.clone()
            })
        })
        .collect()
}

/// This chart's land and water at zoom `z`, each area simplified with its neighbours: one by one,
/// gaps open between them and edges cross. Also its narrow water, from the first zoom it draws any
/// water at, and until its own zooms its shore, until a finer chart starts (`started`).
fn own_simply(me: &Summary, z: u8, started: &[Finer], shore: &water::Shore) -> Vec<tile::Item> {
    let first = *me.zooms.start();
    let mut out: Vec<tile::Item> = Vec::new();
    if z >= first {
        out.extend(shore.areas(z).into_iter().map(|a| area(a, z)));
    }
    if z >= me.fill_from.unwrap_or(first).min(first) && (water::FROM..=water::TO).contains(&z) {
        let (streams, mut banks) = shore.lines(z);
        if !(first..me.own_from).contains(&z) {
            banks.clear();
        }
        let lines = streams
            .into_iter()
            .map(|s| line(s, z, Layer::Streams))
            .chain(banks.into_iter().map(|b| line(b, z, Layer::Coastline)));
        out.extend(lines.flat_map(|l| hide_where_finer(l, started)));
    }
    out
}

fn area(a: water::Area, z: u8) -> tile::Item {
    tile::Item {
        layer: if a.land {
            Layer::Land
        } else {
            Layer::DepthAreas
        },
        properties: a.properties,
        shape: tile::Shape::Area(a.rings),
        minzoom: z,
        maxzoom: z,
        source: 0,
    }
}

fn line(l: water::Line, z: u8, layer: Layer) -> tile::Item {
    tile::Item {
        layer,
        properties: l.properties,
        shape: tile::Shape::Lines(vec![l.line]),
        minzoom: z,
        maxzoom: z,
        source: 0,
    }
}

/// Above its last zoom, where finer charts have tiles: all it draws at its last, in the tiles
/// [`gaps_above`] leaves; its depth areas and land under the finer charts'.
fn fill_above(
    tiles: &mut Tiles,
    summaries: &[&Summary],
    me: &Summary,
    finer: &[&Summary],
    items: &[tile::Item],
    stripes: &Stripes,
) {
    let end = *me.zooms.end();
    for z in end + 1..=(end + FILL_UP).min(MAX_ZOOM) {
        let only = gaps_above(summaries, me, finer, z);
        if only.is_empty() {
            continue;
        }
        for item in items.iter().filter(|i| i.maxzoom >= end) {
            let (layer, properties) = match (item.layer, &item.shape) {
                (Layer::DepthAreas | Layer::Land, tile::Shape::Area(_)) => {
                    (Layer::Under, under_properties(item))
                }
                (Layer::Land, _) => continue,
                _ => (item.layer, item.properties.clone()),
            };
            for (id, geometry) in tile::cut_in(&item.shape, z, Some(&only)) {
                let feature = tile::TileFeature {
                    chart: 0,
                    properties: properties.clone(),
                    geometry,
                };
                let to = tiles.entry((id, layer.number())).or_default();
                if item.layer == Layer::DepthAreas {
                    stripes.add(to, id, feature);
                } else {
                    to.push(feature);
                }
            }
        }
    }
}

/// The tiles at zoom `z`, above `me`'s own, that it fills: where a finer chart has tiles, only
/// in `me`'s own area, not where one finer chart covers the whole tile, and not where a finer
/// chart that ended below `z` is to fill it (that one is nearer in scale).
fn gaps_above(
    summaries: &[&Summary],
    me: &Summary,
    finer: &[&Summary],
    z: u8,
) -> std::collections::BTreeSet<(u32, u32)> {
    let own = tile::tiles_of_box(me.bounds, z);
    let at_z: Vec<&&Summary> = finer
        .iter()
        .filter(|f| f.zooms.contains(&z) && coverage::boxes_meet(&f.bounds, &me.bounds))
        .collect();
    let mut only = std::collections::BTreeSet::new();
    for f in &at_z {
        only.extend(tile::tiles_of_box(f.bounds, z).intersection(&own));
    }
    for f in &at_z {
        for (ty, tx) in tile::tiles_of_box(f.bounds, z) {
            if only.contains(&(ty, tx))
                && covers_all(&f.coverage, &f.cover_box, tile::box_of_tile(z, tx, ty))
            {
                only.remove(&(ty, tx));
            }
        }
    }
    for d in summaries.iter().filter(|d| {
        d.scale < me.scale && *d.zooms.end() < z && coverage::boxes_meet(&d.bounds, &me.bounds)
    }) {
        for t in tile::tiles_of_box(d.bounds, z) {
            only.remove(&t);
        }
    }
    only
}

/// A depth area's or land's properties in [`Layer::Under`], which has both. That layer holds a
/// cell's depth areas and land beyond its own zooms, drawn under all the others and coarsest
/// cell first: it fills what finer charts leave empty and never covers what they say.
fn under_properties(item: &tile::Item) -> Vec<(String, tile::Value)> {
    let mut properties = item.properties.clone();
    if item.layer == Layer::Land {
        properties.push(("land".to_string(), tile::Value::Int(1)));
    }
    properties
}

/// The tile layer an item is drawn in, and its properties there; None for land charted as a
/// point or a line, which isn't drawn. Land areas go in the depth areas' layer, flagged "land"
/// ([`under_properties`]), so the map draws each chart's land and water together, coarsest
/// chart first, and a finer chart's water covers a coarser chart's land (FR-CHT-002): on
/// NOAA's ocean chart Lake Washington is land.
fn tile_layer(item: &tile::Item) -> Option<(Layer, Properties<'_>)> {
    use std::borrow::Cow;
    match (item.layer, &item.shape) {
        (Layer::Land, tile::Shape::Area(_)) => {
            Some((Layer::DepthAreas, Cow::Owned(under_properties(item))))
        }
        (Layer::Land, _) => None,
        _ => Some((item.layer, Cow::Borrowed(&item.properties))),
    }
}

/// An item's properties as a tile layer has them: its own, or a copy with more.
type Properties<'a> = std::borrow::Cow<'a, [(String, tile::Value)]>;

/// What a tap should always list from the best chart there ([`objects::is_safety`]).
fn is_safety(item: &tile::Item) -> bool {
    objects::is_safety(item.layer)
}

/// Cut the cells `which` ([`cut_cell`]) on [`threads`] threads, each taking the next cell as soon as
/// it is free, and hand the results to `write` in drawing order (so each tile's pieces come
/// back in that order). Cells are cut at most twice the threads ahead of the one being
/// written, so a slow cell doesn't stall the others but memory stays bounded (roadmap 2b).
fn cut_cells(
    summaries: &[Summary],
    which: &[usize],
    load: &(dyn Fn(usize) -> Result<Cell, crate::Error> + Sync),
    write: &mut dyn FnMut(usize, Cell, Vec<tile::Item>, Vec<Piece>) -> Result<(), CompileError>,
) -> Result<(), CompileError> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex, mpsc};

    type Cut = Result<(Cell, Vec<tile::Item>, Vec<Piece>), CompileError>;
    let n = which.len();
    let workers = threads();
    let window = 2 * workers;
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    // How many cells are written; a worker waits while its cell is a `window` ahead of that.
    let written = Mutex::new(0usize);
    let moved = Condvar::new();
    let (send, receive) = mpsc::channel::<(usize, Cut)>();

    std::thread::scope(|scope| {
        for _ in 0..workers.min(n) {
            let send = send.clone();
            let (next, stop, written, moved) = (&next, &stop, &written, &moved);
            scope.spawn(move || {
                loop {
                    let turn = next.fetch_add(1, Ordering::SeqCst);
                    let Some(&k) = which.get(turn) else {
                        return;
                    };
                    {
                        let mut w = written.lock().unwrap_or_else(|e| e.into_inner());
                        while turn >= *w + window && !stop.load(Ordering::SeqCst) {
                            w = moved.wait(w).unwrap_or_else(|e| e.into_inner());
                        }
                    }
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let cut = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        cut_cell(summaries, k, load)
                    }))
                    .unwrap_or_else(|_| {
                        Err(CompileError::Io(std::io::Error::other(
                            "a chart failed to compile",
                        )))
                    });
                    if send.send((turn, cut)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(send);

        let mut waiting = std::collections::BTreeMap::new();
        let mut result = Ok(());
        'all: for (turn, &k) in which.iter().enumerate() {
            let cut = loop {
                if let Some(c) = waiting.remove(&turn) {
                    break c;
                }
                match receive.recv() {
                    Ok((i, c)) => {
                        waiting.insert(i, c);
                    }
                    // Every worker ended without this cell: not meant to happen.
                    Err(_) => {
                        result = Err(CompileError::Io(std::io::Error::other(
                            "a chart failed to compile",
                        )));
                        break 'all;
                    }
                }
            };
            let one = cut.and_then(|(cell, items, pieces)| write(k, cell, items, pieces));
            if let Err(e) = one {
                result = Err(e);
                break;
            }
            *written.lock().unwrap_or_else(|e| e.into_inner()) = turn + 1;
            moved.notify_all();
        }
        // Done or failed: let any worker still waiting go.
        stop.store(true, Ordering::SeqCst);
        moved.notify_all();
        result
    })
}

/// `f` for each index, a thread each, the results in the indices' order.
fn in_parallel<T: Send>(
    indices: &[usize],
    f: &(dyn Fn(usize) -> Result<T, CompileError> + Sync),
) -> Result<Vec<T>, CompileError> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = indices.iter().map(|&i| scope.spawn(move || f(i))).collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err(crashed())))
            .collect()
    })
}

/// A thread of the compiler panicked.
fn crashed() -> CompileError {
    CompileError::Io(std::io::Error::other("a chart failed to compile"))
}

/// The sprite of chart set `name` in `palette`, without extension: MapLibre adds ".json" and
/// ".png", or "@2x.json" and "@2x.png" on sharper screens. The app swaps "-day" for the
/// palette in use.
pub fn sprite_name(name: &str, palette: Palette) -> String {
    let p = match palette {
        // (In dark mode the chart stays in its day colours.)
        Palette::Day | Palette::Dark => "day",
        Palette::Dusk => "dusk",
        Palette::Night => "night",
    };
    format!("{name}-sprite-{p}")
}

/// Draw every mark symbol the cells use (`symbols`) into sprite sheets next to `out`: day, dusk and
/// night, each at 1x and 2x (symbols.rs).
fn write_sprites(
    symbols: &[symbols::MarkSymbol],
    name: &str,
    out: &Path,
) -> Result<(), CompileError> {
    let dir = out.parent().unwrap_or(Path::new("."));
    for palette in [Palette::Day, Palette::Dusk, Palette::Night] {
        for (ratio, suffix) in [(1, ""), (2, "@2x")] {
            let (png, json) = symbols::sprite(symbols, palette, ratio).ok_or_else(|| {
                CompileError::Io(std::io::Error::other("couldn't draw the chart symbols"))
            })?;
            let base = dir.join(format!("{}{suffix}", sprite_name(name, palette)));
            std::fs::write(base.with_extension("png"), png)?;
            std::fs::write(base.with_extension("json"), json)?;
        }
    }
    Ok(())
}

/// What a finer cell takes over from a coarser one: a layer, or for names each kind on its
/// own. A town's name in a harbor cell shows only from zoom 15 (its SCAMIN), its landmarks'
/// names from 12; taken over per layer, the coarser cell's town name would give way at 12 and
/// the town have no name at 12-14.
fn takeover_key(item: &tile::Item) -> &'static str {
    let kind = item.properties.iter().find(|(k, _)| k == "kind");
    // Submarine cables and pipelines likewise: an approach chart takes over at zoom 11 but
    // shows its own cables only from 12-14 (SCAMIN), and the coarser chart's would vanish at 11.
    if item.layer == Layer::Areas {
        return match kind.map(|(_, v)| v) {
            Some(tile::Value::Text(k)) if k == "submarine cable" => "areas:cable",
            Some(tile::Value::Text(k)) if k == "submarine pipeline" => "areas:pipeline",
            Some(tile::Value::Text(k)) if k == "precautionary" => "areas:precautionary",
            _ => "areas",
        };
    }
    if item.layer != Layer::Names {
        return item.layer.name();
    }
    match kind.map(|(_, v)| v) {
        Some(tile::Value::Text(k)) if k == "town" => "names:town",
        Some(tile::Value::Text(k)) if k == "sea" => "names:sea",
        Some(tile::Value::Text(k)) if k == "land" => "names:land",
        _ => "names:landmark",
    }
}

/// Per layer (or kind of name, [`takeover_key`]): the first zoom at which a cell draws any of that layer's features (its first
/// zoom, or the rounded-up SCAMIN zoom if every feature of the layer has a later one).
fn layer_starts(items: &[tile::Item], first: u8) -> HashMap<String, u8> {
    let mut starts: HashMap<&'static str, f64> = HashMap::new();
    for item in items {
        let minz = item
            .properties
            .iter()
            .find(|(k, _)| k == "minz")
            .and_then(|(_, v)| match v {
                tile::Value::Number(z) => Some(*z),
                _ => None,
            })
            .unwrap_or(f64::from(first))
            .max(f64::from(first));
        let entry = starts.entry(takeover_key(item)).or_insert(f64::MAX);
        *entry = entry.min(minz);
    }
    starts
        .into_iter()
        .map(|(layer, z)| {
            let z = z.ceil().clamp(0.0, f64::from(MAX_ZOOM)) as u8;
            (layer.to_string(), z)
        })
        .collect()
}

/// Whether `coverage` covers the box [west, south, east, north] all over: a 3 x 3 grid of points
/// inside it, all in the coverage. (A notch narrower than that is missed.)
fn covers_all(coverage: &[coverage::Polygon], cover_box: &[f64; 4], b: [f64; 4]) -> bool {
    if !(cover_box[0] <= b[0]
        && b[2] <= cover_box[2]
        && cover_box[1] <= b[1]
        && b[3] <= cover_box[3])
    {
        return false;
    }
    [0.02, 0.5, 0.98].iter().all(|fx| {
        [0.02, 0.5, 0.98].iter().all(|fy| {
            let p = crate::Pos {
                lon: b[0] + (b[2] - b[0]) * fx,
                lat: b[1] + (b[3] - b[1]) * fy,
            };
            coverage::contains(coverage, p)
        })
    })
}

/// Samples along each side of a cell's box when looking for where no coarser chart reaches.
const FILL_SAMPLES: usize = 12;

/// How much finer the grid is when few of [`FILL_SAMPLES`]' samples fall inside the coverage.
const FINER_SAMPLES: usize = 4;

/// Whether some part of `own` coverage has no coarser chart over it: a grid of points across
/// its box, those inside `own`, each looked for in the coarser cells' coverage. A cell with no
/// coverage outline isn't judged (false).
fn has_uncovered_part(
    own: &[coverage::Polygon],
    own_box: &[f64; 4],
    coarser: &[Covering<'_>],
) -> bool {
    samples(own, own_box)
        .into_iter()
        .any(|p| !under(coarser, p))
}

/// Points spread over a chart's coverage; none without an outline.
fn samples(own: &[coverage::Polygon], own_box: &[f64; 4]) -> Vec<crate::Pos> {
    if own.is_empty() || own_box[0] > own_box[2] {
        return Vec::new();
    }
    let inside = |n: usize| -> Vec<crate::Pos> {
        let step = |lo: f64, hi: f64, i: usize| lo + (hi - lo) * (i as f64 + 0.5) / n as f64;
        (0..n)
            .flat_map(|i| (0..n).map(move |j| (i, j)))
            .map(|(i, j)| crate::Pos {
                lon: step(own_box[0], own_box[2], i),
                lat: step(own_box[1], own_box[3], j),
            })
            .filter(|&p| coverage::contains(own, p))
            .collect()
    };
    // A narrow river's chart running across its box diagonally has few samples inside its
    // coverage: then a finer grid, so it isn't judged on a handful.
    let mut points = inside(FILL_SAMPLES);
    if points.len() < FILL_SAMPLES * 2 {
        points = inside(FILL_SAMPLES * FINER_SAMPLES);
    }
    points
}

/// A finer cell's coverage, its bounding box, and the zoom from which it takes over.
struct Finer<'a> {
    pub coverage: &'a [coverage::Polygon],
    pub bbox: [f64; 4],
    pub start: u8,
}

/// Split or limit one item of a coarser cell against finer cells' coverage. Points (and
/// overhead areas, bridges, by their middle) inside
/// a finer cell stop one zoom before it starts; lines are cut at each coverage boundary and
/// the inside pieces limited the same way. Areas are left alone (see [`compile_with`]).
///
/// A set has hundreds of finer cells and almost none are near any one point or line, so each
/// is first ruled out by its bounding box: without that, this was nine tenths of the time
/// compiling a chart set.
fn hide_where_finer(item: tile::Item, finer: &[Finer]) -> Vec<tile::Item> {
    use tile::Shape;
    match &item.shape {
        // A bridge is an area, and in two charts of different scales it would be drawn twice,
        // and listed twice when tapped, the coarser one often without its clearance. Taken over
        // like a point, by where its middle is.
        Shape::Area(rings) if item.layer == Layer::Overhead => {
            let start = coverage::label_point(rings).and_then(|p| {
                finer
                    .iter()
                    .filter(|f| coverage::box_has(&f.bbox, p) && coverage::contains(f.coverage, p))
                    .map(|f| f.start)
                    .min()
            });
            let mut it = item;
            if let Some(start) = start {
                it.maxzoom = it.maxzoom.min(start.saturating_sub(1));
            }
            if it.minzoom <= it.maxzoom {
                vec![it]
            } else {
                vec![]
            }
        }
        Shape::Area(_) => vec![item],
        Shape::Points(points) => {
            // Each point independently: the first finer cell containing it limits it.
            let mut out = Vec::new();
            for &p in points {
                let start = finer
                    .iter()
                    .filter(|f| coverage::box_has(&f.bbox, p) && coverage::contains(f.coverage, p))
                    .map(|f| f.start)
                    .min();
                let mut it = item.clone();
                it.shape = Shape::Points(vec![p]);
                if let Some(start) = start {
                    it.maxzoom = it.maxzoom.min(start.saturating_sub(1));
                }
                if it.minzoom <= it.maxzoom {
                    out.push(it);
                }
            }
            out
        }
        Shape::Lines(lines) => {
            // (piece, maxzoom), cut against each finer cell in turn.
            let mut pieces: Vec<(Vec<crate::Pos>, u8)> =
                lines.iter().map(|l| (l.clone(), item.maxzoom)).collect();
            for f in finer {
                let mut next = Vec::with_capacity(pieces.len());
                for (line, maxz) in pieces {
                    // A piece away from this cell is all outside it: it stays whole.
                    if line.len() >= 2 && !coverage::boxes_meet(&line_box(&line), &f.bbox) {
                        next.push((line, maxz));
                        continue;
                    }
                    let (inside, outside) = coverage::split_line(&line, f.coverage);
                    next.extend(
                        inside
                            .into_iter()
                            .map(|l| (l, maxz.min(f.start.saturating_sub(1)))),
                    );
                    next.extend(outside.into_iter().map(|l| (l, maxz)));
                }
                pieces = next;
            }
            pieces
                .into_iter()
                .filter(|(_, maxz)| item.minzoom <= *maxz)
                .map(|(line, maxz)| tile::Item {
                    layer: item.layer,
                    properties: item.properties.clone(),
                    shape: Shape::Lines(vec![line]),
                    minzoom: item.minzoom,
                    maxzoom: maxz,
                    source: item.source,
                })
                .collect()
        }
    }
}

fn line_box(line: &[crate::Pos]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in line {
        b = [
            b[0].min(p.lon),
            b[1].min(p.lat),
            b[2].max(p.lon),
            b[3].max(p.lat),
        ];
    }
    b
}

/// The zoom at which a screen pixel shows about the detail a chart at 1:`scale` holds.
fn natural_zoom(scale: u32, lat: f64) -> f64 {
    let scale = f64::from(scale.max(1));
    (559_082_264.0 * lat.to_radians().cos().max(0.01) / scale).log2()
}

/// The zoom levels to make tiles for, from the cell's compilation scale (ADR-0003: each
/// zoom band from the cell that suits it). The cell's *natural* zoom is where a screen
/// pixel shows about the detail its scale holds: map scale at zoom z is roughly
/// 1 : 559,082,264 * cos(latitude) / 2^z (256-pixel tiles, 0.28 mm pixels). Tiles go from
/// `LEVELS_BELOW` levels below that to one above (ocean 3-8, offshore 6-11, approach 10-15,
/// harbour 11-16; coastal 8-13, drawn from 6: [`cell_zooms`]), so each band overlaps the
/// next and also covers for a missing one; MapLibre overzooms past the last level itself.
///
/// e.g. an ocean overview at 1:3,500,000 gets zoom 3-8, a harbour cell at 1:12,000 zoom
/// 11-16. Without this, a small-scale cell compiled at harbour zooms means millions of tiles.
pub fn zoom_range(scale: u32, lat: f64) -> std::ops::RangeInclusive<u8> {
    let natural = natural_zoom(scale, lat);
    let max = (natural.ceil() + 1.0).clamp(0.0, f64::from(MAX_ZOOM)) as u8;
    max.saturating_sub(LEVELS_BELOW)..=max
}

/// The zoom levels a cell is drawn at: [`zoom_range`], with a coastal cell (intended use 3)
/// starting [`COASTAL_EARLIER`] levels sooner (FR-CHT-002). The coarser charts left to draw
/// those zooms leave inland waters out: on NOAA's 1:700,000 chart all of Puget Sound is one
/// 0-18 m depth area (shallow blue, however deep) and Lake Washington is land, while the
/// coastal chart has the depth bands and the lakes.
pub fn cell_zooms(cell: &Cell) -> std::ops::RangeInclusive<u8> {
    let b = bounds(cell);
    let zooms = zoom_range(cell.scale, (b[1] + b[3]) / 2.0);
    if cell.id.intended_use == 3 {
        zooms.start().saturating_sub(COASTAL_EARLIER)..=*zooms.end()
    } else {
        zooms
    }
}

const COASTAL_EARLIER: u8 = 2;

/// [west, south, east, north] of everything in the cell.
pub fn bounds(cell: &Cell) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |p: &crate::Pos| {
        b = [
            b[0].min(p.lon),
            b[1].min(p.lat),
            b[2].max(p.lon),
            b[3].max(p.lat),
        ];
    };
    for f in &cell.features {
        match &f.geometry {
            Geometry::Point(p) => add(p),
            Geometry::Soundings(s) => s.iter().for_each(|(p, _)| add(p)),
            Geometry::Lines(parts) | Geometry::Area(parts) => {
                parts.iter().flatten().for_each(&mut add)
            }
            Geometry::None => {}
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(w: f64, s: f64, e: f64, n: f64) -> Vec<coverage::Polygon> {
        let p = |lon, lat| crate::Pos { lon, lat };
        vec![vec![vec![p(w, s), p(e, s), p(e, n), p(w, n), p(w, s)]]]
    }

    #[test]
    fn a_coarse_charts_water_gets_stripes_beside_a_finer_chart_not_under_it() {
        // A tile's water, its west half under a chart drawn from zoom 13 on.
        let id = tile::TileId {
            z: 13,
            x: 0,
            y: 4096,
        };
        let side = 360.0 / f64::from(1 << id.z);
        let p = |lon, lat| crate::Pos { lon, lat };
        let (w, middle) = (-180.0, -180.0 + side / 2.0);
        let finer = vec![vec![vec![
            p(w, -1.0),
            p(w, 1.0),
            p(middle, 1.0),
            p(middle, -1.0),
            p(w, -1.0),
        ]]];
        let e = tile::EXTENT as i32;
        let water = || tile::TileFeature {
            chart: 0,
            properties: vec![("drval1".to_string(), tile::Value::Int(2))],
            geometry: tile::TileGeometry::Polygons(vec![vec![
                (0, 0),
                (e, 0),
                (e, e),
                (0, e),
                (0, 0),
            ]]),
        };
        let with = |over: &[(u8, &[coverage::Polygon])], from, id| {
            let stripes = Stripes {
                from,
                over: enlarged::Finer::new(over.iter().copied()),
            };
            let mut to = Vec::new();
            stripes.add(&mut to, id, water());
            to
        };
        let marked = |f: &tile::TileFeature| f.properties.iter().any(|(k, _)| k == "from");
        // Not enlarged yet; enlarged with nothing finer there.
        assert!(!with(&[(13, &finer)], 14, id).iter().any(marked));
        assert!(with(&[], 13, id).iter().all(marked));
        // Under the finer chart whole and unmarked, and marked only in the half beside it.
        let both = with(&[(13, &finer)], 13, id);
        assert_eq!(both.iter().map(marked).collect::<Vec<_>>(), [false, true]);
        let tile::TileGeometry::Polygons(rings) = &both[1].geometry else {
            panic!("an area stays an area");
        };
        assert!(rings[0].iter().all(|&(x, _)| x >= e / 2 - 1));
        // A chart that isn't drawn yet takes nothing.
        assert!(with(&[(14, &finer)], 13, id).iter().all(marked));
    }

    #[test]
    fn a_coarser_bridge_gives_way_to_the_finer_charts_bridge() {
        let p = |lon, lat| crate::Pos { lon, lat };
        let deck = vec![vec![
            p(1.0, 1.0),
            p(2.0, 1.0),
            p(2.0, 1.1),
            p(1.0, 1.1),
            p(1.0, 1.0),
        ]];
        let bridge = |layer| tile::Item {
            layer,
            properties: vec![],
            shape: tile::Shape::Area(deck.clone()),
            minzoom: 10,
            maxzoom: 14,
            source: 0,
        };
        let finer_cover = square(0.0, 0.0, 10.0, 10.0);
        let elsewhere = square(20.0, 20.0, 30.0, 30.0);
        let finer = |cov: &'static [coverage::Polygon]| {
            [Finer {
                coverage: cov,
                bbox: coverage::bbox(cov),
                start: 12,
            }]
        };
        let cover: &'static [coverage::Polygon] = Box::leak(finer_cover.into_boxed_slice());
        let away: &'static [coverage::Polygon] = Box::leak(elsewhere.into_boxed_slice());
        // Inside a finer chart: shown until the zoom before it starts.
        let out = hide_where_finer(bridge(Layer::Overhead), &finer(cover));
        assert_eq!(out.iter().map(|i| i.maxzoom).collect::<Vec<_>>(), [11]);
        // Not inside one, or another kind of area: left alone.
        let out = hide_where_finer(bridge(Layer::Overhead), &finer(away));
        assert_eq!(out.iter().map(|i| i.maxzoom).collect::<Vec<_>>(), [14]);
        let out = hide_where_finer(bridge(Layer::DepthAreas), &finer(cover));
        assert_eq!(out.iter().map(|i| i.maxzoom).collect::<Vec<_>>(), [14]);
        // A finer chart that starts before the bridge's first zoom hides it altogether.
        let early = [Finer {
            coverage: cover,
            bbox: coverage::bbox(cover),
            start: 9,
        }];
        assert!(hide_where_finer(bridge(Layer::Overhead), &early).is_empty());
    }

    #[test]
    fn a_precautionary_area_gives_way_only_to_the_same_area() {
        // A chart covering `cover` with precautionary areas, each a square.
        let chart = |scale, cover: [f64; 4], areas: &[[f64; 4]]| {
            let feature = |code, class, attrs, [w, s, e, n]: [f64; 4]| crate::Feature {
                code,
                other: vec![],
                class: Some(class),
                attrs,
                geometry: Geometry::Area(square(w, s, e, n).remove(0)),
            };
            let mut features = vec![feature(
                302,
                "M_COVR",
                vec![("CATCOV", "1".to_string())],
                cover,
            )];
            features.extend(areas.iter().map(|a| feature(96, "PRCARE", vec![], *a)));
            Cell {
                sounding_datum: 12,
                vertical_datum: 16,
                features,
                id: Default::default(),
                scale,
            }
        };
        let coarse = chart(45_000, [0.0, 0.0, 1.0, 1.0], &[[0.4, 0.4, 0.6, 0.6]]);
        // Of the coarser chart's area, how high the limit's pieces and the triangle show, under
        // a harbor chart over its east half that has `areas`.
        let shown = |areas: &[[f64; 4]]| {
            let harbor = chart(12_000, [0.45, 0.0, 1.0, 1.0], areas);
            let me = summarize(0, &coarse);
            let (items, ..) = own_items(&coarse, &me, &[&summarize(1, &harbor)], &[], &[None]);
            let tops = |layer, lines: bool| -> Vec<u8> {
                let mut z: Vec<u8> = items
                    .iter()
                    .filter(|i| i.layer == layer)
                    .filter(|i| matches!(i.shape, tile::Shape::Lines(_)) == lines)
                    .map(|i| i.maxzoom)
                    .collect();
                z.sort_unstable();
                z.dedup();
                z
            };
            (
                tops(Layer::Areas, true),
                tops(Layer::AreaLabels, false),
                *me.zooms.end(),
                *summarize(1, &harbor).zooms.start(),
            )
        };
        // The harbor chart has its part of the area: the coarser one's gives way there.
        let (limit, triangle, last, start) = shown(&[[0.45, 0.4, 0.6, 0.6]]);
        assert_eq!(limit, [start - 1, last]);
        assert_eq!(triangle, [start - 1]);
        // It has another area only, or none: the coarser one's stays whole.
        for areas in [&[[0.8, 0.8, 0.9, 0.9]][..], &[]] {
            let (limit, triangle, last, _) = shown(areas);
            assert_eq!(limit, [last], "{areas:?}");
            assert_eq!(triangle, [last], "{areas:?}");
        }
    }

    #[test]
    fn a_chart_with_nothing_coarser_over_it_is_filled() {
        let own = square(0.0, 0.0, 10.0, 10.0);
        let own_box = coverage::bbox(&own);
        // Nothing coarser at all: Lake Ontario's case.
        assert!(has_uncovered_part(&own, &own_box, &[]));
        // An overview over all of it: nothing to fill.
        let whole = square(-5.0, -5.0, 15.0, 15.0);
        let whole_box = coverage::bbox(&whole);
        assert!(!has_uncovered_part(&own, &own_box, &[(&whole, whole_box)]));
        // An overview over half of it: the other half has a gap.
        let half = square(-5.0, -5.0, 5.0, 15.0);
        let half_box = coverage::bbox(&half);
        assert!(has_uncovered_part(&own, &own_box, &[(&half, half_box)]));
        // Two overviews that together cover it.
        let right = square(5.0, -5.0, 15.0, 15.0);
        let right_box = coverage::bbox(&right);
        assert!(!has_uncovered_part(
            &own,
            &own_box,
            &[(&half, half_box), (&right, right_box)]
        ));
        // No coverage outline: not judged.
        assert!(!has_uncovered_part(
            &[],
            &[f64::MAX, f64::MAX, f64::MIN, f64::MIN],
            &[]
        ));
    }

    #[test]
    fn a_coarser_chart_gives_way_sooner_exactly_where_the_finer_charts_details_come_sooner() {
        let p = |lon: f64| crate::Pos { lon, lat: 5.0 };
        // A coastal chart over the west half of a berthing chart that shows its details sooner.
        let coastal = square(0.0, 0.0, 5.0, 10.0);
        let middle = [(coastal.as_slice(), coverage::bbox(&coastal))];
        let buoy = |lon: f64, minz: f64| tile::Item {
            layer: Layer::Marks,
            properties: vec![("minz".to_string(), tile::Value::Number(minz))],
            shape: tile::Shape::Points(vec![p(lon)]),
            minzoom: minz.floor() as u8,
            maxzoom: 16,
            source: 0,
        };
        for lon in [2.0, 8.0] {
            // The finer chart's buoy here, and when a coarser one gives way to it.
            let finer = shown_sooner(buoy(lon, 14.0), 11, &middle);
            let gives_way = give_way_from(14, 11, Some(&middle), Some(p(lon)));
            assert_eq!(finer.minzoom, gives_way, "at {lon}: no gap, nothing twice");
        }
        // Under the coastal chart both keep their zooms (the gap a coarser harbor chart left).
        assert_eq!(give_way_from(14, 11, Some(&middle), Some(p(2.0))), 14);
        assert_eq!(give_way_from(14, 11, Some(&middle), Some(p(8.0))), 12);
        // A finer chart not showing anything sooner, or a line or area: as before.
        assert_eq!(give_way_from(14, 11, None, Some(p(8.0))), 14);
        assert_eq!(give_way_from(14, 11, Some(&middle), None), 14);
    }

    #[test]
    fn a_narrow_diagonal_chart_is_sampled_finely_enough() {
        let p = |lon, lat| crate::Pos { lon, lat };
        // A river 0.1 wide running corner to corner, between the 12 x 12 grid's diagonals (no
        // sample of that grid falls in it), and two specks setting the box at 0..10.
        let river = vec![vec![
            p(1.0, 1.35),
            p(9.0, 9.35),
            p(9.0, 9.45),
            p(1.0, 1.45),
            p(1.0, 1.35),
        ]];
        let speck = |x: f64| {
            vec![vec![
                p(x, x),
                p(x + 0.05, x),
                p(x + 0.05, x + 0.05),
                p(x, x + 0.05),
                p(x, x),
            ]]
        };
        let own = vec![river, speck(0.0), speck(9.95)];
        let own_box = coverage::bbox(&own);
        assert_eq!(own_box, [0.0, 0.0, 10.0, 10.0]);
        // Nothing coarser over it: found.
        assert!(has_uncovered_part(&own, &own_box, &[]));
        // A coastal chart over all of it: nothing uncovered.
        let coastal = square(-1.0, -1.0, 11.0, 11.0);
        assert!(!has_uncovered_part(
            &own,
            &own_box,
            &[(&coastal, coverage::bbox(&coastal))]
        ));
    }

    #[test]
    fn a_harbor_charts_details_come_sooner_only_where_no_middle_chart_is_over_it() {
        let buoy = |lon: f64, minz: f64| tile::Item {
            layer: Layer::Marks,
            properties: vec![("minz".to_string(), tile::Value::Number(minz))],
            shape: tile::Shape::Points(vec![crate::Pos { lon, lat: 5.0 }]),
            minzoom: minz.floor() as u8,
            maxzoom: 16,
            source: 0,
        };
        let minz = |i: &tile::Item| match i.properties.first() {
            Some((_, tile::Value::Number(z))) => *z,
            _ => f64::NAN,
        };
        // An approach chart over the west half.
        let approach = square(0.0, 0.0, 5.0, 10.0);
        let middle = [(approach.as_slice(), coverage::bbox(&approach))];
        // Under it: as charted.
        let west = shown_sooner(buoy(2.0, 13.8), 11, &middle);
        assert_eq!((minz(&west), west.minzoom), (13.8, 13));
        // Not under it: two levels sooner.
        let east = shown_sooner(buoy(8.0, 13.8), 11, &middle);
        assert!((minz(&east) - 11.8).abs() < 1e-9);
        assert_eq!(east.minzoom, 11);
        // Never before the chart starts.
        let early = shown_sooner(buoy(8.0, 12.0), 11, &middle);
        assert_eq!((minz(&early), early.minzoom), (11.0, 11));
    }

    #[test]
    fn zoom_ranges_follow_scale() {
        assert_eq!(zoom_range(3_500_000, 47.7), 3..=8); // ocean overview
        assert_eq!(zoom_range(700_000, 47.7), 6..=11); // offshore
        assert_eq!(zoom_range(180_000, 47.7), 8..=13); // coastal (drawn from 6: cell_zooms)
        assert_eq!(zoom_range(45_000, 47.7), 10..=15); // approach
        assert_eq!(zoom_range(12_000, 47.7), 11..=16); // harbour
        assert_eq!(zoom_range(2_000, 47.7), 11..=16); // berthing: capped at MAX_ZOOM
        assert_eq!(zoom_range(0, 0.0), 11..=16); // nonsense scale: no panic
        // US3WA1EF (the San Juans, centre 48.54 N): ocean to 8, no offshore chart there, so
        // the coastal chart must start by 9.
        assert!(*zoom_range(180_000, 48.54).start() <= 9);
    }

    #[test]
    fn a_coastal_cell_starts_two_levels_sooner() {
        let at = crate::Pos {
            lon: -122.4,
            lat: 47.7,
        };
        let cell = |intended_use| Cell {
            id: crate::s57::DatasetId {
                intended_use,
                ..Default::default()
            },
            scale: 180_000,
            sounding_datum: 12,
            vertical_datum: 12,
            features: vec![crate::Feature {
                code: 75,
                class: Some("LIGHTS"),
                attrs: vec![],
                other: vec![],
                geometry: crate::Geometry::Point(at),
            }],
        };
        assert_eq!(cell_zooms(&cell(3)), 6..=13);
        // The same scale meant for something else keeps its scale's zooms.
        assert_eq!(cell_zooms(&cell(2)), 8..=13);
        assert_eq!(cell_zooms(&cell(0)), 8..=13);
    }

    #[test]
    fn a_town_keeps_its_name_until_the_finer_cell_names_it() {
        let p = |lon, lat| crate::Pos { lon, lat };
        let square = || {
            vec![vec![
                p(0.0, 47.0),
                p(0.1, 47.0),
                p(0.1, 47.1),
                p(0.0, 47.1),
                p(0.0, 47.0),
            ]]
        };
        let feature = |code, class, attrs: &[(&'static str, &str)], geometry| crate::Feature {
            code,
            other: vec![],
            class: Some(class),
            attrs: attrs.iter().map(|(k, v)| (*k, (*v).to_string())).collect(),
            geometry,
        };
        let cell = |scale, scamin: &str, extra: Vec<crate::Feature>| Cell {
            sounding_datum: 12,
            vertical_datum: 12,
            features: [
                feature(
                    302,
                    "M_COVR",
                    &[("CATCOV", "1")],
                    crate::Geometry::Area(square()),
                ),
                feature(
                    13,
                    "BUAARE",
                    &[("OBJNAM", "Seattle"), ("SCAMIN", scamin)],
                    crate::Geometry::Area(square()),
                ),
            ]
            .into_iter()
            .chain(extra)
            .collect(),
            id: Default::default(),
            scale,
        };
        // Approach: the town named from 1:59,999. Harbor: a landmark from 1:89,999 (zoom
        // 12-13), the town only from 1:17,999 (zoom 15).
        let cells = [
            cell(45_000, "59999", vec![]),
            cell(
                12_000,
                "17999",
                vec![feature(
                    74,
                    "LNDMRK",
                    &[("OBJNAM", "Space Needle"), ("SCAMIN", "89999")],
                    crate::Geometry::Point(p(0.05, 47.05)),
                )],
            ),
        ];
        let summaries: Vec<Summary> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| summarize(i, c))
            .collect();
        let load = |i: usize| Ok(cells[i].clone());
        let (_, items, _) = cut_cell(&summaries, 0, &load).unwrap();
        let town = items.iter().find(|i| i.layer == Layer::Names).unwrap();
        assert_eq!(town.maxzoom, 14, "until the harbor cell's own 'Seattle'");
    }

    /// Settled summaries of made-up charts, coarsest first: each its scale, intended use, coverage and features.
    type Chart = (u32, u8, [f64; 4], Vec<crate::Feature>);
    fn settled(charts: Vec<Chart>, sooner: &[usize]) -> (Vec<Cell>, Vec<Summary>) {
        let cells: Vec<Cell> = charts
            .into_iter()
            .map(|(scale, intended_use, cover, mut features)| {
                let coverage = [("CATCOV", "1")];
                features.push(named(302, "M_COVR", &coverage, cover));
                let mut cell = Cell {
                    sounding_datum: 12,
                    vertical_datum: 16,
                    features,
                    id: Default::default(),
                    scale,
                };
                cell.id.intended_use = intended_use;
                cell
            })
            .collect();
        let mut summaries: Vec<Summary> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| summarize(i, c))
            .collect();
        start_where_coarser_end(&mut summaries);
        for &i in sooner {
            summaries[i].sooner = true;
        }
        settle_names(&mut summaries);
        (cells, summaries)
    }

    fn named(
        code: u16,
        class: &'static str,
        attrs: &[(&'static str, &str)],
        [w, s, e, n]: [f64; 4],
    ) -> crate::Feature {
        crate::Feature {
            code,
            other: vec![],
            class: Some(class),
            attrs: attrs.iter().map(|(k, v)| (*k, v.to_string())).collect(),
            geometry: Geometry::Area(square(w, s, e, n).remove(0)),
        }
    }

    #[test]
    fn a_chart_starts_where_the_next_coarser_one_reaches_its_scale() {
        // As on the Delaware: a harbor chart with only a 1:700,000 one over it, which reaches its
        // own scale at zoom 9.6. By its own scale the harbor chart would start at 11.
        let cover = [0.0, 0.0, 0.2, 0.2];
        let ocean = || (700_000, 2, cover, vec![]);
        let harbor = || (12_000, 5, cover, vec![]);
        let start = |charts, i: usize| *settled(charts, &[]).1[i].zooms.start();
        assert_eq!(start(vec![ocean(), harbor()], 1), 9);
        // With an approach chart in between, or over nearly all of it, there's no gap.
        let approach = |east| (45_000, 4, [0.0, 0.0, east, 0.2], vec![]);
        assert_eq!(start(vec![ocean(), approach(0.2), harbor()], 2), 11);
        assert_eq!(start(vec![ocean(), approach(0.195), harbor()], 2), 11);
        // Over half of it, there is.
        assert_eq!(start(vec![ocean(), approach(0.1), harbor()], 2), 9);
    }

    /// What chart `k` has in layer `layer` of the tiles at zoom `z`.
    fn drawn(
        (cells, summaries): &(Vec<Cell>, Vec<Summary>),
        k: usize,
        layer: Layer,
        z: u8,
    ) -> Vec<tile::TileFeature> {
        let (_, _, pieces) = cut_cell(summaries, k, &|i| Ok(cells[i].clone())).unwrap();
        pieces
            .iter()
            .filter(|(id, l, _)| id.z == z && *l == layer.number())
            .flat_map(|(_, _, bytes)| tile::part::decode(0, bytes).unwrap())
            .collect()
    }

    fn water(drval2: &str, at: [f64; 4]) -> crate::Feature {
        named(42, "DEPARE", &[("DRVAL1", "5"), ("DRVAL2", drval2)], at)
    }

    fn with(class: &'static str, geometry: Geometry) -> crate::Feature {
        crate::Feature {
            geometry,
            ..named(1, class, &[], [0.0; 4])
        }
    }

    const BAY: [f64; 4] = [0.01, 0.01, 0.39, 0.39];

    /// A bay with one depth, on a harbor chart only, under a 1:700,000 chart that starts at zoom 6.
    fn bay_with_a_depth(between: Option<Chart>) -> (Vec<Cell>, Vec<Summary>) {
        let depth = vec![(crate::Pos { lon: 0.2, lat: 0.2 }, 8.0)];
        let depth = with("SOUNDG", Geometry::Soundings(depth));
        let mut charts = vec![(700_000, 2, BAY, vec![water("20", BAY)])];
        charts.extend(between);
        charts.push((12_000, 5, BAY, vec![water("10", BAY), depth]));
        settled(charts, &[])
    }

    #[test]
    fn a_borrowed_depth_shows_only_where_its_borrower_is_the_chart_drawn() {
        let numbers = |charts, z| drawn(&charts, 0, Layer::Soundings, z).len();
        assert_eq!(numbers(bay_with_a_depth(None), 8), 1);
        // A coastal chart over the bay starts at 6 too: it's the one drawn there.
        let coastal = (180_000, 3, BAY, vec![water("20", BAY)]);
        let charts = bay_with_a_depth(Some(coastal));
        assert_eq!(charts.1[1].zooms.start(), charts.1[0].zooms.start());
        assert_eq!(drawn(&charts, 1, Layer::Soundings, 8).len(), 1);
        assert_eq!(numbers(charts, 8), 0);
    }

    #[test]
    fn the_tide_message_knows_borrowed_depths_and_a_tap_does_not() {
        let (cells, summaries) = bay_with_a_depth(None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lent.mbtiles");
        let mut index = objects::ObjectsWriter::create(&path, MAX_ZOOM).unwrap();
        let (cell, items, _) = cut_cell(&summaries, 0, &|i| Ok(cells[i].clone())).unwrap();
        index.add(1, &cell, &items).unwrap();
        index.finish().unwrap();
        let shown = |zoom| objects::tidal_soundings_shown(&path, [0.1, 0.1, 0.3, 0.3], zoom);
        assert!(
            !shown(7.5).unwrap(),
            "in the tiles, but the map shows none yet"
        );
        assert!(shown(8.5).unwrap());
        // From the harbor chart's first zoom the depth is that chart's.
        assert!(!shown(f64::from(*summaries[1].zooms.start())).unwrap());
        let at = crate::Pos { lon: 0.2, lat: 0.2 };
        assert!(objects::query(&path, at, 8.5, 500.0).unwrap().is_empty());
    }

    #[test]
    fn narrow_water_starts_with_its_chart() {
        // A creek 100 m wide, on a chart that starts at 9.
        let creek = [0.05, 0.1, 0.15, 0.101];
        let harbor = (12_000, 5, [0.0, 0.0, 0.2, 0.2], vec![water("10", creek)]);
        let ocean = (700_000, 2, [0.0, 0.0, 0.2, 0.2], vec![]);
        let (cells, mut summaries) = settled(vec![ocean, harbor], &[]);
        assert_eq!(*summaries[1].zooms.start(), 9);
        let items = portrayal::items(&cells[1], summaries[1].zooms.clone());
        let shore = water::Shore::of(&items, &summaries[1].coverage);
        let streams = |me: &Summary, z| {
            let simple = own_simply(me, z, &[], &shore);
            simple.iter().filter(|i| i.layer == Layer::Streams).count()
        };
        assert_eq!(streams(&summaries[1], 8), 0, "the coarser chart borrows it");
        assert_eq!(streams(&summaries[1], 9), 1);
        // With nothing coarser over it, the chart fills the zooms below its own too.
        summaries[1].fill_from = Some(7);
        assert_eq!(streams(&summaries[1], 8), 1);
    }

    #[test]
    fn piers_show_while_the_shore_is_drawn_simply() {
        // A harbor chart drawn from 9, with its shore simply until its own zoom 11: the bay's
        // west shore with a seawall along it, a pier of two points out from it, a dock.
        let p = |lon, lat| crate::Pos { lon, lat };
        let lines = |class, l| with(class, Geometry::Lines(vec![l]));
        let cover = [0.0, 0.0, 0.2, 0.2];
        let features = vec![
            water("10", [0.05, 0.0, 0.2, 0.2]),
            named(71, "LNDARE", &[], [0.0, 0.0, 0.05, 0.2]),
            lines("COALNE", vec![p(0.05, 0.0), p(0.05, 0.05)]),
            lines("SLCONS", vec![p(0.05, 0.05), p(0.05, 0.1), p(0.05, 0.2)]),
            lines("SLCONS", vec![p(0.05, 0.15), p(0.08, 0.15)]),
            named(95, "PONTON", &[], [0.1, 0.1, 0.12, 0.12]),
        ];
        let charts = vec![(700_000, 2, cover, vec![]), (12_000, 5, cover, features)];
        let charts = settled(charts, &[]);
        assert_eq!((*charts.1[1].zooms.start(), charts.1[1].own_from), (9, 11));
        let at = |z| {
            let drawn = drawn(&charts, 1, Layer::Structures, z);
            let areas = drawn
                .iter()
                .filter(|f| matches!(f.geometry, tile::TileGeometry::Polygons(_)))
                .count();
            (areas > 0, drawn.len() - areas)
        };
        assert_eq!(at(10), (true, 1), "the dock and the pier, not the seawall");
        assert!(at(11).1 > 1, "the seawall too");
    }

    #[test]
    fn a_place_keeps_a_name_where_a_finer_chart_hides_its_main_one() {
        // An island over two approach charts, 0.18 degrees long: it fills the screen at zoom
        // 11.9. A harbor chart covers the larger piece, with a name from its first zoom (11), but
        // not the island's.
        let island = |at| named(71, "LNDARE", &[("OBJNAM", "Long Island")], at);
        let point = named(
            73,
            "LNDRGN",
            &[("OBJNAM", "Other Point")],
            [0.1, 0.01, 0.101, 0.011],
        );
        let west = island([0.08, 0.05, 0.2, 0.08]);
        let east = island([0.2, 0.05, 0.26, 0.08]);
        let (cells, summaries) = settled(
            vec![
                (45_000, 4, [0.0, 0.0, 0.2, 0.2], vec![west]),
                (45_000, 4, [0.2, 0.0, 0.4, 0.2], vec![east]),
                (12_000, 5, [0.05, 0.0, 0.2, 0.2], vec![point]),
            ],
            &[],
        );
        let load = |i: usize| Ok(cells[i].clone());
        let name = |k| {
            let (_, items, _) = cut_cell(&summaries, k, &load).unwrap();
            items.into_iter().find(|i| i.layer == Layer::Names).unwrap()
        };
        let (main, other) = (name(0), name(1));
        assert_eq!(main.maxzoom, 10, "until the harbor chart starts");
        let from = other.properties.iter().find(|(k, _)| k == "minz").unwrap();
        assert_eq!(from.1, tile::Value::Number(11.0));
    }

    #[test]
    fn the_piece_that_really_shows_first_has_the_name() {
        // Two harbor charts with a town, both hidden until the same zoom by the chart; the one
        // with nothing coarser over it shows it two zooms sooner, and is the smaller.
        let town = |at| {
            let attrs = [("OBJNAM", "Smallville"), ("SCAMIN", "45000")];
            named(11, "BUAARE", &attrs, at)
        };
        let (_, summaries) = settled(
            vec![
                (
                    22_000,
                    5,
                    [0.0, 0.0, 0.05, 0.1],
                    vec![town([0.04, 0.05, 0.05, 0.06])],
                ),
                (
                    22_000,
                    5,
                    [0.05, 0.0, 0.1, 0.1],
                    vec![town([0.05, 0.05, 0.08, 0.08])],
                ),
            ],
            &[0],
        );
        assert!(summaries[0].later.is_empty());
        assert_eq!(summaries[1].later.len(), 1);
    }

    #[test]
    fn a_citys_name_shows_from_the_same_zoom_in_the_summary_and_on_the_map() {
        // Everett is worth showing from zoom 6. Its harbor chart (of a scale that starts at zoom
        // 5) hides it for longer, also with its details two zooms sooner.
        let attrs = [("OBJNAM", "Everett"), ("SCAMIN", "45000")];
        let town = named(11, "BUAARE", &attrs, [-122.3, 47.9, -122.2, 48.0]);
        let cover = [-122.5, 47.8, -122.0, 48.1];
        for sooner in [&[][..], &[0]] {
            let (cells, summaries) =
                settled(vec![(1_000_000, 5, cover, vec![town.clone()])], sooner);
            assert_eq!(*summaries[0].zooms.start(), 5);
            let (_, items, _) = cut_cell(&summaries, 0, &|i| Ok(cells[i].clone())).unwrap();
            let name = items.iter().find(|i| i.layer == Layer::Names).unwrap();
            let minz = name.properties.iter().find(|(k, _)| k == "minz").unwrap();
            assert_eq!(minz.1, tile::Value::Number(6.0));
            assert_eq!(summaries[0].names[0].from, 6.0);
        }
    }
}
