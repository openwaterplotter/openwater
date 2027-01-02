//! Writing an MBTiles file (<https://github.com/mapbox/mbtiles-spec>, version 1.3): a SQLite
//! database with a `metadata` table and a `tiles` table. MapLibre reads it directly
//! (`mbtiles://` URLs).

use std::collections::BTreeMap;
use std::path::Path;

use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use rusqlite::{Connection, OptionalExtension, params};

use crate::tile::TileId;

#[derive(Debug, thiserror::Error)]
pub enum MbtilesError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Write tiles and metadata to a new file at `path` (replacing any old one).
/// `metadata` holds name/value pairs such as name, format, bounds, minzoom, maxzoom, json.
pub fn write(
    path: &Path,
    metadata: &[(&str, String)],
    tiles: &BTreeMap<TileId, Vec<u8>>,
) -> Result<(), MbtilesError> {
    create(path, metadata)?;
    let mut w = TileWriter::open(path)?;
    for (id, data) in tiles {
        w.add(*id, data)?;
    }
    w.finish()
}

/// A new, empty MBTiles file at `path` (replacing any old one) with its metadata: tiles are
/// added with a [`TileWriter`], one at a time, so they needn't all be in memory.
pub fn create(path: &Path, metadata: &[(&str, String)]) -> Result<(), MbtilesError> {
    remove(path)?;
    let mut db = Connection::open(path)?;
    db.execute_batch(
        "CREATE TABLE metadata (name TEXT, value TEXT);
         CREATE TABLE tiles (zoom_level INTEGER, tile_column INTEGER, tile_row INTEGER, tile_data BLOB);
         CREATE UNIQUE INDEX tile_index ON tiles (zoom_level, tile_column, tile_row);",
    )?;
    write_metadata(&mut db, metadata)
}

/// A copy of the file `from` at `path` (replacing any old one), with other metadata.
pub fn create_from(
    from: &Path,
    path: &Path,
    metadata: &[(&str, String)],
) -> Result<(), MbtilesError> {
    remove(path)?;
    std::fs::copy(from, path)?;
    write_metadata(&mut Connection::open(path)?, metadata)
}

/// Remove a file, and the journal it has if the app stopped while writing it: SQLite would put that
/// journal's pages into the next file of the same name.
fn remove(path: &Path) -> std::io::Result<()> {
    let mut journal = path.as_os_str().to_os_string();
    journal.push("-journal");
    for file in [path, Path::new(&journal)] {
        if file.exists() {
            std::fs::remove_file(file)?;
        }
    }
    Ok(())
}

fn write_metadata(db: &mut Connection, metadata: &[(&str, String)]) -> Result<(), MbtilesError> {
    // One transaction: the whole write is atomic, and much faster.
    let tx = db.transaction()?;
    tx.execute("DELETE FROM metadata", [])?;
    {
        let mut meta = tx.prepare("INSERT INTO metadata (name, value) VALUES (?1, ?2)")?;
        for (name, value) in metadata {
            meta.execute(params![name, value])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Adds tiles to a file made by [`create`], in one transaction: nothing is kept unless
/// [`TileWriter::finish`] is reached.
pub struct TileWriter {
    db: Connection,
}

impl TileWriter {
    pub fn open(path: &Path) -> Result<TileWriter, MbtilesError> {
        let db = Connection::open(path)?;
        db.execute_batch("BEGIN")?;
        Ok(TileWriter { db })
    }

    /// One tile's MVT bytes (gzipped here).
    pub fn add(&mut self, id: TileId, data: &[u8]) -> Result<(), MbtilesError> {
        self.put(id, Some(&gzip(data)?))
    }

    /// One tile's gzipped bytes, in place of any it has; None: no tile there.
    pub fn put(&mut self, id: TileId, packed: Option<&[u8]>) -> Result<(), MbtilesError> {
        match packed {
            Some(data) => self
                .db
                .prepare_cached("INSERT OR REPLACE INTO tiles VALUES (?1, ?2, ?3, ?4)")?
                .execute(params![id.z, id.x, tms_row(id), data])?,
            None => self
                .db
                .prepare_cached(
                    "DELETE FROM tiles WHERE zoom_level = ?1 AND tile_column = ?2 AND tile_row = ?3",
                )?
                .execute(params![id.z, id.x, tms_row(id)])?,
        };
        Ok(())
    }

    /// The gzipped bytes of a tile the file has.
    pub fn get(&self, id: TileId) -> Result<Option<Vec<u8>>, MbtilesError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT tile_data FROM tiles
                 WHERE zoom_level = ?1 AND tile_column = ?2 AND tile_row = ?3",
            )?
            .query_row(params![id.z, id.x, tms_row(id)], |r| r.get(0))
            .optional()?)
    }

    pub fn count(&self) -> Result<usize, MbtilesError> {
        let n: i64 = self
            .db
            .query_row("SELECT count(*) FROM tiles", [], |r| r.get(0))?;
        Ok(n as usize)
    }

    pub fn finish(self) -> Result<(), MbtilesError> {
        self.db.execute_batch("COMMIT")?;
        Ok(())
    }
}

/// MBTiles rows count from the south (TMS); XYZ tiles count from the north.
fn tms_row(id: TileId) -> u32 {
    (1u32 << id.z) - 1 - id.y
}

pub(crate) fn gunzip(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(4 * data.len());
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(data), &mut out)?;
    Ok(out)
}

/// As MBTiles vector tiles usually are; MapLibre unpacks it.
pub(crate) fn gzip(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut z = GzEncoder::new(Vec::with_capacity(data.len() / 3), Compression::default());
    z.write_all(data)?;
    z.finish()
}

/// The depth contours a chart set has (its metadata's `json.chartplotter.contours`, written
/// by compile.rs), sorted; empty if it has none or isn't readable.
pub fn contours(path: &Path) -> Vec<f64> {
    let json: Option<String> =
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .and_then(|db| {
                db.query_row("SELECT value FROM metadata WHERE name = 'json'", [], |r| {
                    r.get(0)
                })
            })
            .ok();
    json.and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
        .and_then(|v| {
            v.get("chartplotter")?
                .get("contours")?
                .as_array()
                .map(|a| a.iter().filter_map(serde_json::Value::as_f64).collect())
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    /// Tiles go in by XYZ and are stored as MBTiles has them: rows from the south, gzipped;
    /// the contours come back from the metadata, and a file without any gives none.
    #[test]
    fn tiles_and_metadata_as_the_spec_has_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("set.mbtiles");
        let mut tiles = BTreeMap::new();
        tiles.insert(TileId { z: 3, x: 1, y: 2 }, b"tile one".to_vec());
        tiles.insert(TileId { z: 0, x: 0, y: 0 }, b"world".to_vec());
        let json = r#"{"chartplotter":{"contours":[2,5,10]}}"#.to_string();
        write(&path, &[("name", "test".into()), ("json", json)], &tiles).unwrap();

        let db = Connection::open(&path).unwrap();
        let (row, data): (u32, Vec<u8>) = db
            .query_row(
                "SELECT tile_row, tile_data FROM tiles WHERE zoom_level = 3 AND tile_column = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        // 8 rows at zoom 3: XYZ row 2 from the north is row 5 from the south.
        assert_eq!(row, 5);
        let mut unpacked = Vec::new();
        flate2::read::GzDecoder::new(&data[..])
            .read_to_end(&mut unpacked)
            .unwrap();
        assert_eq!(unpacked, b"tile one");
        let count: u32 = db
            .query_row("SELECT count(*) FROM tiles", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2);
        drop(db);
        assert_eq!(contours(&path), vec![2.0, 5.0, 10.0]);

        // Written again: replaced, not added to.
        write(&path, &[("name", "again".into())], &BTreeMap::new()).unwrap();
        assert!(contours(&path).is_empty());
        assert!(contours(&dir.path().join("missing.mbtiles")).is_empty());
    }
}
