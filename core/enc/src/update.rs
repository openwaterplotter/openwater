//! What a chart set keeps of each chart, so that an update makes only what changed again (#74).
//!
//! What a chart puts on the map depends on more than itself: on the charts over and under it (their
//! outlines, water, depths, names), and on all marks together (rooms.rs). Rather than rules for which
//! charts an update can affect, each chart has a fingerprint of all that it's made from
//! (compile.rs's `inputs`), and is made again when that's another one. The result is the same as
//! compiling all charts.
//!
//! - Table `chart_facts`: per chart its number, name and version, that fingerprint, one of what the
//!   object index has of it, the tiles it's in with a fingerprint of its part of each, and its
//!   summary (compile.rs), so it needn't be read again.
//! - Its number is the id of its shapes in the tiles and the high part of its rows' ids in the object
//!   index (objects.rs). The numbers are in drawing order, with room between them for new charts.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::compile::CompileError;
use crate::mbtiles::{self, MbtilesError, TileWriter};
use crate::pack::{Pack, fingerprint, unpack};
use crate::portrayal::Layer;
use crate::tile::mvt::TileFeature;
use crate::tile::{self, TileId};

/// A chart to compile, for an update to know it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub name: String,
    /// Another one whenever its file is: edition, update, when it was installed.
    pub version: String,
}

/// Room between two charts' numbers, for those an update adds.
const APART: u32 = 1024;

/// The charts' numbers, in drawing order, given those they have already; None when they can't keep
/// them: their order changed, or there's no room left between two.
pub fn numbers(now: &[Option<u32>]) -> Option<Vec<u32>> {
    let mut out: Vec<u32> = Vec::with_capacity(now.len());
    let mut new = 0;
    for &number in now {
        let Some(number) = number else {
            new += 1;
            continue;
        };
        let low = out.last().copied().unwrap_or(0);
        if number <= low {
            return None;
        }
        let step = (number - low) / (new + 1);
        if step == 0 {
            return None;
        }
        out.extend((1..=new).map(|i| low + i * step));
        out.push(number);
        new = 0;
    }
    for _ in 0..new {
        out.push(out.last().copied().unwrap_or(0).checked_add(APART)?);
    }
    Some(out)
}

/// A chart as a chart set has it.
#[derive(Debug, Clone)]
pub struct Made {
    pub number: u32,
    pub version: String,
    /// Fingerprints of all it's made from, and of what the object index has of it.
    pub inputs: u64,
    pub items: u64,
}

/// A chart in a tile: a fingerprint of its part.
pub type InTile = (TileId, u64);

/// A chart set to update.
pub struct Old {
    path: PathBuf,
    db: Connection,
    pub max_zoom: u8,
    charts: HashMap<String, Made>,
}

impl Old {
    /// None for one that can't be updated: made before charts had facts, or damaged.
    pub fn open(path: &Path) -> Option<Old> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
        let max_zoom: String = db
            .query_row(
                "SELECT value FROM metadata WHERE name = 'maxzoom'",
                [],
                |r| r.get(0),
            )
            .ok()?;
        let charts = db
            .prepare("SELECT name, id, version, inputs, items FROM chart_facts")
            .ok()?
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    Made {
                        number: r.get(1)?,
                        version: r.get(2)?,
                        inputs: r.get::<_, i64>(3)? as u64,
                        items: r.get::<_, i64>(4)? as u64,
                    },
                ))
            })
            .ok()?
            .collect::<Result<_, _>>()
            .ok()?;
        Some(Old {
            path: path.to_path_buf(),
            max_zoom: max_zoom.parse().ok()?,
            charts,
            db,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn charts(&self) -> impl Iterator<Item = &Made> {
        self.charts.values()
    }

    pub fn chart(&self, name: &str) -> Option<&Made> {
        self.charts.get(name)
    }

    /// The chart, if the set has this version of it.
    pub fn same(&self, chart: &Version) -> Option<&Made> {
        self.chart(&chart.name)
            .filter(|m| m.version == chart.version)
    }

    /// Its summary's bytes.
    pub fn summary(&self, number: u32) -> Option<Vec<u8>> {
        self.blob("SELECT summary FROM chart_facts WHERE id = ?1", number)
    }

    /// The tiles it's in.
    pub fn tiles(&self, number: u32) -> Option<Vec<InTile>> {
        let bytes = self.blob("SELECT tiles FROM chart_facts WHERE id = ?1", number)?;
        unpack::<TileList>(&bytes).map(|l| l.0)
    }

    fn blob(&self, sql: &str, number: u32) -> Option<Vec<u8>> {
        self.db
            .prepare_cached(sql)
            .and_then(|mut s| s.query_row([number], |r| r.get(0)))
            .ok()
    }
}

/// Tiles in order, each as the difference from the one before: a few bytes.
struct TileList(Vec<InTile>);

/// Room for zoom 28's columns and rows, above any the compiler makes.
const ROW_BITS: u32 = 28;

impl Pack for TileList {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.len().put(out);
        let mut last = 0;
        for (id, print) in &self.0 {
            let at = (u64::from(id.z) << (2 * ROW_BITS))
                | (u64::from(id.x) << ROW_BITS)
                | u64::from(id.y);
            at.wrapping_sub(last).put(out);
            out.extend_from_slice(&print.to_le_bytes());
            last = at;
        }
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        let n = usize::take(from)?;
        let mut out = Vec::with_capacity(n.min(from.len()));
        let mut at = 0u64;
        let row = (1u64 << ROW_BITS) - 1;
        for _ in 0..n {
            at = at.wrapping_add(u64::take(from)?);
            let (print, rest) = from.split_first_chunk::<8>()?;
            *from = rest;
            let id = TileId {
                z: u8::try_from(at >> (2 * ROW_BITS)).ok()?,
                x: u32::try_from((at >> ROW_BITS) & row).ok()?,
                y: u32::try_from(at & row).ok()?,
            };
            out.push((id, u64::from_le_bytes(*print)));
        }
        Some(TileList(out))
    }
}

/// One tile piece: which tile, which layer (its place in [`Layer::ALL`]), and the features
/// (tile::part).
pub type Piece = (TileId, u8, Vec<u8>);

/// The tiles a chart's pieces are in, each with a fingerprint of those there.
pub fn in_tiles(pieces: &[Piece]) -> Vec<InTile> {
    let mut out: Vec<InTile> = pieces
        .chunk_by(|a, b| a.0 == b.0)
        .filter_map(|of_tile| {
            let mut bytes = Vec::new();
            for (_, layer, data) in of_tile {
                bytes.push(*layer);
                data.len().put(&mut bytes);
                bytes.extend_from_slice(data);
            }
            Some((of_tile.first()?.0, fingerprint(&bytes)))
        })
        .collect();
    out.sort_unstable();
    out
}

/// A chart's row in `chart_facts`.
pub struct Fact {
    pub chart: Version,
    pub made: Made,
    pub tiles: Vec<InTile>,
    /// None: as the row has it already.
    pub summary: Option<Vec<u8>>,
}

/// Write charts' facts into a chart set, and take out those of `gone`.
pub fn write_facts(out: &Path, facts: Vec<Fact>, gone: &[u32]) -> Result<(), MbtilesError> {
    let mut db = Connection::open(out)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS chart_facts (id INTEGER PRIMARY KEY, name TEXT, version TEXT,
                                                 inputs INTEGER, items INTEGER, tiles BLOB,
                                                 summary BLOB);",
    )?;
    let all = db.transaction()?;
    for number in gone {
        all.prepare_cached("DELETE FROM chart_facts WHERE id = ?1")?
            .execute([number])?;
    }
    for Fact {
        chart,
        made,
        tiles,
        summary,
    } in facts
    {
        let mut packed = Vec::new();
        TileList(tiles).put(&mut packed);
        all.prepare_cached(
            "INSERT INTO chart_facts VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (id) DO UPDATE SET name = ?2, version = ?3, inputs = ?4, items = ?5,
                                            tiles = ?6, summary = ifnull(?7, summary)",
        )?
        .execute(params![
            made.number,
            chart.name,
            chart.version,
            made.inputs as i64,
            made.items as i64,
            packed,
            summary
        ])?;
    }
    all.commit()?;
    Ok(())
}

/// The tiles an update changes: in each, the charts whose part is no longer as the old tile has it.
pub type Changed = BTreeMap<TileId, BTreeSet<u32>>;

/// A tile to put together: the old one without the charts in `without`, and the new pieces
/// (layer, chart, features).
struct Job {
    id: TileId,
    old: Option<Vec<u8>>,
    without: BTreeSet<u32>,
    pieces: Vec<(u8, u32, Vec<u8>)>,
}

impl Job {
    fn new(id: TileId) -> Job {
        Job {
            id,
            old: None,
            without: BTreeSet::new(),
            pieces: Vec::new(),
        }
    }

    /// The tile, packed as the file has it; None: nothing is left in it.
    fn tile(self) -> Result<Option<Vec<u8>>, CompileError> {
        let damaged = || CompileError::Io(std::io::Error::other("a compiled tile was damaged"));
        let mut layers: BTreeMap<u8, Vec<TileFeature>> = BTreeMap::new();
        if let Some(old) = self.old {
            let tile = mbtiles::gunzip(&old)?;
            for layer in tile::mvt::decode(&tile).ok_or_else(damaged)? {
                let number = Layer::ALL
                    .iter()
                    .position(|l| l.name() == layer.name)
                    .and_then(|i| u8::try_from(i).ok())
                    .ok_or_else(damaged)?;
                let kept = layer.features.into_iter();
                layers.insert(
                    number,
                    kept.filter(|f| !self.without.contains(&f.chart)).collect(),
                );
            }
        }
        for (layer, chart, data) in self.pieces {
            let features = tile::part::decode(chart, &data).ok_or_else(damaged)?;
            layers.entry(layer).or_default().extend(features);
        }
        let layers: Vec<tile::Layer> = layers
            .into_iter()
            .filter_map(|(layer, mut features)| {
                // Drawing order; each chart's own stays as it is.
                features.sort_by_key(|f| f.chart);
                Some(tile::Layer {
                    name: Layer::ALL.get(usize::from(layer))?.name().to_string(),
                    features,
                })
            })
            .collect();
        let data = tile::mvt::encode(&layers);
        Ok(if data.is_empty() {
            None
        } else {
            Some(mbtiles::gzip(&data)?)
        })
    }
}

/// Tiles put together at once, on as many threads as there are to do it.
const TILES_AT_ONCE: usize = 1024;

/// What a compile has to remember until its end, in a file of its own: the tile pieces, rows in the
/// order written, and the summaries of the charts it read.
pub struct Parts {
    db: Connection,
}

impl Parts {
    pub fn create(path: &Path) -> Result<Parts, MbtilesError> {
        let _ = std::fs::remove_file(path);
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode = OFF;
             PRAGMA synchronous = OFF;
             CREATE TABLE part (z INTEGER, x INTEGER, y INTEGER, layer INTEGER, chart INTEGER,
                                data BLOB);
             CREATE TABLE summary (i INTEGER PRIMARY KEY, data BLOB);
             BEGIN;",
        )?;
        Ok(Parts { db })
    }

    pub fn add(&self, (id, layer, data): &Piece, chart: u32) -> Result<(), MbtilesError> {
        self.db
            .prepare_cached("INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?
            .execute(params![id.z, id.x, id.y, layer, chart, data])?;
        Ok(())
    }

    pub fn add_summary(&self, i: usize, data: &[u8]) -> Result<(), MbtilesError> {
        self.db
            .prepare_cached("INSERT INTO summary VALUES (?1, ?2)")?
            .execute(params![i as i64, data])?;
        Ok(())
    }

    pub fn summary(&self, i: usize) -> Result<Option<Vec<u8>>, MbtilesError> {
        Ok(self
            .db
            .prepare_cached("SELECT data FROM summary WHERE i = ?1")?
            .query_row([i as i64], |r| r.get(0))
            .optional()?)
    }

    /// Every tile's pieces into one tile each, written to `out`; for an update only the `changed`
    /// ones, from what `out` has there. `progress(made, total)` returns false to stop. How many
    /// tiles `out` then has, and the bytes written.
    pub fn merge(
        self,
        out: &Path,
        changed: Option<Changed>,
        threads: usize,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<(usize, usize), CompileError> {
        let sql = |e: rusqlite::Error| CompileError::Mbtiles(MbtilesError::from(e));
        self.db
            .execute_batch("COMMIT; CREATE INDEX part_tile ON part (z, x, y);")
            .map_err(sql)?;
        let mut writer = Writer {
            to: TileWriter::open(out)?,
            threads,
            jobs: Vec::new(),
            bytes: 0,
        };
        let mut made = 0;
        let mut next = |job: Job, writer: &mut Writer, total: usize| {
            writer.jobs.push(job);
            if writer.jobs.len() < TILES_AT_ONCE {
                return Ok(());
            }
            made += writer.jobs.len();
            writer.write()?;
            if progress(made, total) {
                Ok(())
            } else {
                Err(CompileError::Cancelled)
            }
        };
        const PIECE: &str = "SELECT z, x, y, layer, chart, data FROM part";
        let piece = |r: &rusqlite::Row<'_>| {
            let id = TileId {
                z: r.get(0)?,
                x: r.get(1)?,
                y: r.get(2)?,
            };
            Ok((id, (r.get(3)?, r.get(4)?, r.get(5)?)))
        };
        if let Some(changed) = changed {
            let total = changed.len();
            let mut pieces = self
                .db
                .prepare(&format!(
                    "{PIECE} WHERE z = ?1 AND x = ?2 AND y = ?3 ORDER BY rowid"
                ))
                .map_err(sql)?;
            for (id, without) in changed {
                let pieces = pieces
                    .query_map([u32::from(id.z), id.x, id.y], piece)
                    .and_then(|rows| rows.map(|r| r.map(|(_, p)| p)).collect())
                    .map_err(sql)?;
                let job = Job {
                    old: writer.to.get(id)?,
                    without,
                    pieces,
                    ..Job::new(id)
                };
                next(job, &mut writer, total)?;
            }
        } else {
            let total = self
                .db
                .query_row(
                    "SELECT count(*) FROM (SELECT DISTINCT z, x, y FROM part)",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(sql)? as usize;
            let mut all = self
                .db
                .prepare(&format!("{PIECE} ORDER BY z, x, y, rowid"))
                .map_err(sql)?;
            let mut job: Option<Job> = None;
            for row in all.query_map([], piece).map_err(sql)? {
                let (id, piece) = row.map_err(sql)?;
                if let Some(done) = job.take_if(|j| j.id != id) {
                    next(done, &mut writer, total)?;
                }
                job.get_or_insert_with(|| Job::new(id)).pieces.push(piece);
            }
            if let Some(last) = job {
                next(last, &mut writer, total)?;
            }
        }
        writer.write()?;
        let tiles = writer.to.count()?;
        writer.to.finish()?;
        Ok((tiles, writer.bytes))
    }
}

struct Writer {
    to: TileWriter,
    threads: usize,
    jobs: Vec<Job>,
    bytes: usize,
}

impl Writer {
    /// Put the waiting tiles together, which is most of the work, side by side, and write them in
    /// their order.
    fn write(&mut self) -> Result<(), CompileError> {
        let threads = self.threads.max(1);
        let mut shares: Vec<Vec<Job>> = (0..threads).map(|_| Vec::new()).collect();
        // Dealt out in turn: the large ones are next to each other.
        for (i, job) in std::mem::take(&mut self.jobs).into_iter().enumerate() {
            if let Some(share) = shares.get_mut(i % threads) {
                share.push(job);
            }
        }
        type Tiles = Result<Vec<(TileId, Option<Vec<u8>>)>, CompileError>;
        let made: Vec<Tiles> = std::thread::scope(|scope| {
            let handles: Vec<_> = shares
                .into_iter()
                .map(|share| {
                    scope.spawn(|| share.into_iter().map(|j| Ok((j.id, j.tile()?))).collect())
                })
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join().unwrap_or_else(|_| {
                        Err(CompileError::Io(std::io::Error::other(
                            "a tile failed to compile",
                        )))
                    })
                })
                .collect()
        });
        let mut tiles = Vec::new();
        for share in made {
            tiles.extend(share?);
        }
        tiles.sort_unstable_by_key(|t| t.0);
        for (id, data) in tiles {
            self.bytes += data.as_ref().map_or(0, Vec::len);
            self.to.put(id, data.as_deref())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charts_keep_their_numbers_and_new_ones_go_between() {
        assert_eq!(numbers(&[None, None]), Some(vec![1024, 2048]));
        let now = [None, Some(1024), None, None, Some(2048), None];
        assert_eq!(numbers(&now), Some(vec![512, 1024, 1365, 1706, 2048, 3072]));
        // Another order, and no room.
        assert_eq!(numbers(&[Some(2048), Some(1024)]), None);
        assert_eq!(numbers(&[Some(5), None, Some(6)]), None);
        assert_eq!(numbers(&[]), Some(vec![]));
    }

    #[test]
    fn a_list_of_tiles_comes_back_the_same() {
        let t = |z, x, y| TileId { z, x, y };
        let list = vec![
            (t(0, 0, 0), 1),
            (t(7, 127, 3), u64::MAX),
            (t(16, 65_535, 65_535), 0),
        ];
        let mut bytes = Vec::new();
        TileList(list.clone()).put(&mut bytes);
        assert_eq!(unpack::<TileList>(&bytes).unwrap().0, list);
        for end in 0..bytes.len() {
            assert!(unpack::<TileList>(&bytes[..end]).is_none());
        }
    }
}
