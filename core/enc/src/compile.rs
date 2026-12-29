//! Compile a read cell into an MBTiles file of vector tiles plus its MapLibre style
//! (ADR-0003: "compile once at import"). Used by the chart manager's installer and by
//! `examples/enc_to_mbtiles`.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::mbtiles::{self, MbtilesError};
use crate::objects::{self, ObjectsError};
use crate::palette::Palette;
use crate::portrayal::Layer;
use crate::{Cell, Geometry, cities, coverage, portrayal, repeated_names, style, symbols, tile};

/// What compiled charts contain. Raise it whenever the tiles, the object index or the style
/// change in a way installed charts should get (a new object class, a new field): the chart
/// manager rebuilds an older chart set by itself when it opens one.
pub const FORMAT: u32 = 63;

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
    /// Bytes of tile data (the file itself is a little bigger).
    pub tile_bytes: usize,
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
/// Tiles merged per progress step.
const TILES_PER_STEP: usize = 100;

/// A cell's facts that compiling every other cell needs (its scale, zooms and coverage, and
/// when each layer really starts), worked out first, so the cells themselves needn't all be
/// in memory at once.
struct Summary {
    /// Which cell (for `load`).
    index: usize,
    scale: u32,
    /// S-57's intended use (INTU): 1 overview to 6 berthing; 3 coastal, 4 approach, 5 harbor.
    intended_use: u8,
    zooms: std::ops::RangeInclusive<u8>,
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
    starts: HashMap<&'static str, u8>,
    /// Its precautionary areas: a coarser chart's gives way only to the same area here.
    precautionary: Vec<coverage::Polygon>,
    bounds: [f64; 4],
    contours: Vec<f64>,
    symbols: Vec<symbols::MarkSymbol>,
    /// Its towns' and land's names, to compare with the other cells' (repeated_names.rs).
    names: Vec<repeated_names::Piece>,
    /// The names that wait, as another piece of the same place has it: by feature, the zoom.
    later: HashMap<usize, f64>,
}

fn summarize(index: usize, cell: &Cell) -> Summary {
    let b = bounds(cell);
    let zooms = cell_zooms(cell);
    let items = portrayal::items(cell, zooms.clone());
    let cover = coverage::of_cell(cell);
    let first = *zooms.start();
    // By the chart's own limits: a chart with one known city shown early mustn't take a coarser
    // chart's other towns away from that zoom.
    let starts = layer_starts(&items, first);
    let names = repeated_names::pieces(cell, &items, first);
    Summary {
        index,
        scale: cell.scale,
        intended_use: cell.id.intended_use,
        sooner: false,
        starts,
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
    let parts_path = out.with_extension("parts");
    // The pieces file goes when compiling ends, however it ends.
    struct Remove<'a>(&'a Path);
    impl Drop for Remove<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0);
        }
    }
    let _parts_file = Remove(&parts_path);
    let mut done = 0;
    let mut step = |steps: usize, total: usize| {
        done += steps;
        if progress(Progress { done, total }) {
            Ok(())
        } else {
            Err(CompileError::Cancelled)
        }
    };

    // 1. Each cell's summary; coarsest first, which is also the drawing order.
    let indices: Vec<usize> = (0..n).collect();
    let mut summaries = Vec::with_capacity(n);
    let mut skipped = Vec::new();
    for chunk in indices.chunks(threads()) {
        let read = in_parallel(chunk, &|i| Ok(load(i).map(|cell| summarize(i, &cell))))?;
        for (&i, r) in chunk.iter().zip(read) {
            match r {
                Ok(s) => summaries.push(s),
                Err(e) => skipped.push((i, e)),
            }
        }
        step(chunk.len(), 3 * n)?;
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
    summaries.sort_by_key(|s| std::cmp::Reverse(s.scale));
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
    mbtiles::create(
        out,
        &metadata(
            name,
            [west, south, east, north],
            min_zoom..=max_zoom,
            &contours,
            scale,
        ),
    )?;

    // 2. Each cell's items (hidden where a finer cell takes over) and its tile pieces.
    let parts = Parts::create(&parts_path)?;
    let mut index = objects::ObjectsWriter::open(out, max_zoom)?;
    cut_cells(&summaries, load, &mut |cell, items, pieces| {
        index.add(&cell, &items)?;
        for (tile, layer, bytes) in pieces {
            parts.add(tile, layer, &bytes)?;
        }
        step(1, 3 * n)
    })?;
    index.finish()?;

    // 3. The pieces, tile by tile, into `out`.
    // The last third of the bar, whatever the number of tiles.
    let (tiles, tile_bytes) = parts.merge(out, &mut |merged, total| {
        progress(Progress {
            done: 2 * n + merged * n / total.max(1),
            total: 3 * n,
        })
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
        bounds: [west, south, east, north],
        contours,
        skipped,
    })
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

/// One tile piece: which tile, which layer (its place in `portrayal::LAYERS`), and the
/// features (tile::part).
type Piece = (tile::TileId, u8, Vec<u8>);

/// Each tile's features per layer, in item order (as tile::tile_all orders them).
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
    // Finer cells (later in the order): their coverage and per-layer takeover zooms.
    let finer: Vec<&Summary> = summaries
        .iter()
        .skip(k + 1)
        .filter(|f| f.scale < me.scale && !f.coverage.is_empty())
        .collect();
    let middle = if me.sooner {
        middle_charts(summaries, me)
    } else {
        Vec::new()
    };
    // For each finer chart showing its details sooner, the coastal and approach charts over it:
    // where one is, its details aren't sooner, so this chart mustn't give way sooner there.
    let finer_middle: Vec<Option<Vec<Covering<'_>>>> = finer
        .iter()
        .map(|f| f.sooner.then(|| middle_charts(summaries, f)))
        .collect();
    let (mut items, safety_index) = own_items(&cell, me, &finer, &middle, &finer_middle);
    let fill = fill_below(&cell, me);
    let mut tiles = Tiles::new();
    let first = *me.zooms.start();
    let zooms = me.fill_from.unwrap_or(first).min(first)..=*me.zooms.end();
    // Item by item, each zoom in turn: a tile holds one zoom, so its features keep the items'
    // order (the drawing order) as when cut zoom by zoom.
    for item in fill.iter().chain(&items) {
        let Some((layer, properties)) = tile_layer(item) else {
            continue;
        };
        let layer = layer.number();
        for z in zooms
            .clone()
            .filter(|z| item.minzoom <= *z && *z <= item.maxzoom)
        {
            for (id, geometry) in tile::cut(&item.shape, z) {
                tiles
                    .entry((id, layer))
                    .or_default()
                    .push(tile::TileFeature {
                        properties: properties.to_vec(),
                        geometry,
                    });
            }
        }
    }
    fill_above(&mut tiles, summaries, me, &finer, &items);
    let pieces = tiles
        .into_iter()
        .map(|((id, layer), features)| (id, layer, tile::part::encode(&features)))
        .collect();
    // The index: the same items as the map's, but the safety ones as `safety_index` has them.
    items.retain(|i| !is_safety(i));
    items.extend(safety_index);
    Ok((cell, items, pieces))
}

/// The cell's items at its own zooms, each hidden where a finer cell takes its layer over;
/// and the object index's own copies of the safety items, hidden only where a finer cell
/// starts. `middle`: the coastal and approach charts over a harbor chart ([`shown_sooner`]).
fn own_items(
    cell: &Cell,
    me: &Summary,
    finer: &[&Summary],
    middle: &[Covering<'_>],
    finer_middle: &[Option<Vec<Covering<'_>>>],
) -> (Vec<tile::Item>, Vec<tile::Item>) {
    let first = *me.zooms.start();
    let mut items = Vec::new();
    let mut safety_index = Vec::new();
    for item in portrayal::items(cell, me.zooms.clone()) {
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
        if is_safety(&item) {
            // A tap lists what a boat could hit from the finest chart that covers the spot
            // from that chart's first zoom, whatever the chart's display limit says about when
            // to draw it: a bridge's piers mustn't be listed from one zoom and the bridge, with
            // its clearance, only from a later one.
            let mut whole = item.clone();
            whole.minzoom = first;
            let from_first: Vec<Finer> = finer
                .iter()
                .map(|f| Finer {
                    coverage: f.coverage.as_slice(),
                    bbox: f.cover_box,
                    start: *f.zooms.start(),
                })
                .collect();
            safety_index.extend(hide_where_finer_boxed(whole, &from_first));
        }
        let key = takeover_key(&item);
        let at = matches!(item.shape, tile::Shape::Points(_)).then(|| spot(&item.shape));
        let precautionary = cell.features.get(item.source).and_then(precautionary_area);
        let starts: Vec<Finer> = finer
            .iter()
            .zip(finer_middle)
            .filter_map(|(f, f_middle)| {
                // A precautionary area's limit and triangle give way only to a chart that has
                // the area too: its polygon stays, and would be left without either.
                if let Some(mine) = precautionary
                    && !f
                        .precautionary
                        .iter()
                        .any(|theirs| coverage::areas_overlap(mine, theirs))
                {
                    return None;
                }
                let start = match f.starts.get(key) {
                    Some(&z) => z,
                    // A name gives way only to a name of its kind: a harbor cell without
                    // the town's name mustn't take the town's name away.
                    None if key.contains(':') => return None,
                    None => *f.zooms.start(),
                };
                let start = give_way_from(start, *f.zooms.start(), f_middle.as_deref(), at);
                Some(Finer {
                    coverage: f.coverage.as_slice(),
                    bbox: f.cover_box,
                    start,
                })
            })
            .collect();
        items.extend(hide_where_finer_boxed(item, &starts));
    }
    (items, safety_index)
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
    summaries: &'a [Summary],
    me: &Summary,
) -> Vec<(&'a [coverage::Polygon], [f64; 4])> {
    summaries
        .iter()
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

/// Above its last zoom, where finer charts have tiles: only depth areas and land, in the
/// tiles [`gaps_above`] leaves.
fn fill_above(
    tiles: &mut Tiles,
    summaries: &[Summary],
    me: &Summary,
    finer: &[&Summary],
    items: &[tile::Item],
) {
    let end = *me.zooms.end();
    for z in end + 1..=(end + FILL_UP).min(MAX_ZOOM) {
        let only = gaps_above(summaries, me, finer, z);
        if only.is_empty() {
            continue;
        }
        let layer = Layer::Under.number();
        for item in items.iter().filter(|i| {
            matches!(i.layer, Layer::DepthAreas | Layer::Land)
                && matches!(i.shape, tile::Shape::Area(_))
        }) {
            for (id, geometry) in tile::cut_in(&item.shape, z, Some(&only)) {
                tiles
                    .entry((id, layer))
                    .or_default()
                    .push(tile::TileFeature {
                        properties: under_properties(item),
                        geometry,
                    });
            }
        }
    }
}

/// The tiles at zoom `z`, above `me`'s own, that it fills: where a finer chart has tiles, only
/// in `me`'s own area, not where one finer chart covers the whole tile, and not where a finer
/// chart that ended below `z` is to fill it (that one is nearer in scale).
fn gaps_above(
    summaries: &[Summary],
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
pub fn tile_layer(item: &tile::Item) -> Option<(Layer, Properties<'_>)> {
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
pub type Properties<'a> = std::borrow::Cow<'a, [(String, tile::Value)]>;

/// What a tap should always list from the best chart there ([`objects::is_safety`]).
fn is_safety(item: &tile::Item) -> bool {
    objects::is_safety(item.layer)
}

/// Cut every cell ([`cut_cell`]) on [`threads`] threads, each taking the next cell as soon as
/// it is free, and hand the results to `write` in drawing order (so each tile's pieces come
/// back in that order). Cells are cut at most twice the threads ahead of the one being
/// written, so a slow cell doesn't stall the others but memory stays bounded (roadmap 2b).
fn cut_cells(
    summaries: &[Summary],
    load: &(dyn Fn(usize) -> Result<Cell, crate::Error> + Sync),
    write: &mut dyn FnMut(Cell, Vec<tile::Item>, Vec<Piece>) -> Result<(), CompileError>,
) -> Result<(), CompileError> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex, mpsc};

    type Cut = Result<(Cell, Vec<tile::Item>, Vec<Piece>), CompileError>;
    let n = summaries.len();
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
                    let k = next.fetch_add(1, Ordering::SeqCst);
                    if k >= n {
                        return;
                    }
                    {
                        let mut w = written.lock().unwrap_or_else(|e| e.into_inner());
                        while k >= *w + window && !stop.load(Ordering::SeqCst) {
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
                    if send.send((k, cut)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(send);

        let mut waiting = std::collections::BTreeMap::new();
        let mut result = Ok(());
        'all: for k in 0..n {
            let cut = loop {
                if let Some(c) = waiting.remove(&k) {
                    break c;
                }
                match receive.recv() {
                    Ok((i, c)) => {
                        waiting.insert(i, c);
                    }
                    // Every worker ended without cell `k`: not meant to happen.
                    Err(_) => {
                        result = Err(CompileError::Io(std::io::Error::other(
                            "a chart failed to compile",
                        )));
                        break 'all;
                    }
                }
            };
            let one = cut.and_then(|(cell, items, pieces)| write(cell, items, pieces));
            if let Err(e) = one {
                result = Err(e);
                break;
            }
            *written.lock().unwrap_or_else(|e| e.into_inner()) = k + 1;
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
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    Err(CompileError::Io(std::io::Error::other(
                        "a chart failed to compile",
                    )))
                })
            })
            .collect()
    })
}

/// The tile pieces file: a SQLite table, rows in the order written (drawing order).
struct Parts {
    db: rusqlite::Connection,
}

impl Parts {
    fn create(path: &Path) -> Result<Parts, CompileError> {
        let _ = std::fs::remove_file(path);
        let db = rusqlite::Connection::open(path).map_err(MbtilesError::from)?;
        db.execute_batch(
            "PRAGMA journal_mode = OFF;
             PRAGMA synchronous = OFF;
             CREATE TABLE part (z INTEGER, x INTEGER, y INTEGER, layer INTEGER, data BLOB);
             BEGIN;",
        )
        .map_err(MbtilesError::from)?;
        Ok(Parts { db })
    }

    fn add(&self, id: tile::TileId, layer: u8, data: &[u8]) -> Result<(), CompileError> {
        self.db
            .prepare_cached("INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5)")
            .and_then(|mut s| s.execute(rusqlite::params![id.z, id.x, id.y, layer, data]))
            .map_err(MbtilesError::from)?;
        Ok(())
    }

    /// Every tile's pieces into one MVT tile each, written to `out`: (tiles, bytes of tile
    /// data). `progress(merged, total)` returns false to stop.
    fn merge(
        self,
        out: &Path,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<(usize, usize), CompileError> {
        let sql = |e: rusqlite::Error| CompileError::Mbtiles(MbtilesError::from(e));
        self.db
            .execute_batch("COMMIT; CREATE INDEX part_tile ON part (z, x, y);")
            .map_err(sql)?;
        let total: usize = self
            .db
            .query_row(
                "SELECT count(DISTINCT z || '/' || x || '/' || y) FROM part",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map_err(sql)?
            .try_into()
            .unwrap_or(0);
        let mut writer = mbtiles::TileWriter::open(out)?;
        let mut stmt = self
            .db
            .prepare("SELECT z, x, y, layer, data FROM part ORDER BY z, x, y, rowid")
            .map_err(sql)?;
        let mut rows = stmt.query([]).map_err(sql)?;
        let (mut tiles, mut bytes) = (0, 0);
        let mut current: Option<tile::TileId> = None;
        let mut layers: BTreeMap<u8, Vec<tile::TileFeature>> = BTreeMap::new();
        let flush = |id: tile::TileId,
                     layers: &mut BTreeMap<u8, Vec<tile::TileFeature>>,
                     writer: &mut mbtiles::TileWriter|
         -> Result<usize, CompileError> {
            let ordered: Vec<tile::Layer> = std::mem::take(layers)
                .into_iter()
                .filter_map(|(l, features)| {
                    Some(tile::Layer {
                        name: Layer::ALL.get(usize::from(l))?.name().to_string(),
                        features,
                    })
                })
                .collect();
            let data = tile::mvt::encode(&ordered);
            writer.add(id, &data)?;
            Ok(data.len())
        };
        while let Some(row) = rows.next().map_err(sql)? {
            let id = tile::TileId {
                z: row.get(0).map_err(sql)?,
                x: row.get(1).map_err(sql)?,
                y: row.get(2).map_err(sql)?,
            };
            let layer: u8 = row.get(3).map_err(sql)?;
            let data: Vec<u8> = row.get(4).map_err(sql)?;
            if current.is_some_and(|c| c != id) {
                if let Some(c) = current {
                    bytes += flush(c, &mut layers, &mut writer)?;
                }
                tiles += 1;
                if tiles % TILES_PER_STEP == 0 && !progress(tiles, total) {
                    return Err(CompileError::Cancelled);
                }
            }
            current = Some(id);
            let features = tile::part::decode(&data).ok_or_else(|| {
                CompileError::Io(std::io::Error::other("a compiled tile piece was damaged"))
            })?;
            layers.entry(layer).or_default().extend(features);
        }
        if let Some(c) = current {
            bytes += flush(c, &mut layers, &mut writer)?;
            tiles += 1;
        }
        writer.finish()?;
        Ok((tiles, bytes))
    }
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
pub fn takeover_key(item: &tile::Item) -> &'static str {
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
fn layer_starts(items: &[tile::Item], first: u8) -> std::collections::HashMap<&'static str, u8> {
    let mut starts: std::collections::HashMap<&'static str, f64> = std::collections::HashMap::new();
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
        .map(|(layer, z)| (layer, z.ceil().clamp(0.0, f64::from(MAX_ZOOM)) as u8))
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
    if own.is_empty() || own_box[0] > own_box[2] {
        return false;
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
    points.into_iter().any(|p| !under(coarser, p))
}

/// A finer cell's coverage, its bounding box, and the zoom from which it takes over.
pub struct Finer<'a> {
    pub coverage: &'a [coverage::Polygon],
    pub bbox: [f64; 4],
    pub start: u8,
}

/// [`hide_where_finer_boxed`] for coverage without boxes.
pub fn hide_where_finer(item: tile::Item, finer: &[(&[coverage::Polygon], u8)]) -> Vec<tile::Item> {
    let finer: Vec<Finer> = finer
        .iter()
        .map(|&(coverage, start)| Finer {
            coverage,
            bbox: coverage::bbox(coverage),
            start,
        })
        .collect();
    hide_where_finer_boxed(item, &finer)
}

/// Split or limit one item of a coarser cell against finer cells' coverage. Points (and
/// overhead areas, bridges, by their middle) inside
/// a finer cell stop one zoom before it starts; lines are cut at each coverage boundary and
/// the inside pieces limited the same way. Areas are left alone (see [`compile_with`]).
///
/// A set has hundreds of finer cells and almost none are near any one point or line, so each
/// is first ruled out by its bounding box: without that, this was nine tenths of the time
/// compiling a chart set.
pub fn hide_where_finer_boxed(item: tile::Item, finer: &[Finer]) -> Vec<tile::Item> {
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
    let scale = f64::from(scale.max(1));
    let natural = (559_082_264.0 * lat.to_radians().cos().max(0.01) / scale).log2();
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
        let out = hide_where_finer_boxed(bridge(Layer::Overhead), &finer(cover));
        assert_eq!(out.iter().map(|i| i.maxzoom).collect::<Vec<_>>(), [11]);
        // Not inside one, or another kind of area: left alone.
        let out = hide_where_finer_boxed(bridge(Layer::Overhead), &finer(away));
        assert_eq!(out.iter().map(|i| i.maxzoom).collect::<Vec<_>>(), [14]);
        let out = hide_where_finer_boxed(bridge(Layer::DepthAreas), &finer(cover));
        assert_eq!(out.iter().map(|i| i.maxzoom).collect::<Vec<_>>(), [14]);
        // A finer chart that starts before the bridge's first zoom hides it altogether.
        let early = [Finer {
            coverage: cover,
            bbox: coverage::bbox(cover),
            start: 9,
        }];
        assert!(hide_where_finer_boxed(bridge(Layer::Overhead), &early).is_empty());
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
            let (items, _) = own_items(&coarse, &me, &[&summarize(1, &harbor)], &[], &[None]);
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

    /// Settled summaries of made-up charts: each its scale, intended use, coverage and features.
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
