//! Reading MBTiles files (<https://github.com/mapbox/mbtiles-spec>, version 1.3), ours or from
//! elsewhere, vector or raster. Nothing here changes a file, and none is kept open: the app
//! couldn't delete an old chart set on Windows while this tool held it.

use std::io::Read;
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;

use crate::mvt;

/// The deepest zoom looked at: tile numbers still fit in 32 bits.
const DEEPEST: u8 = 30;
/// A tile unpacks to at most this much; real ones are a few MB at the very most.
const MOST_UNPACKED: u64 = 64 << 20;
/// The most tiles [`sizes`] lists in one go.
const MOST_LISTED: u32 = 20_000;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Tile(#[from] mvt::Error),
    #[error("the tile unpacks to more than {} MB", MOST_UNPACKED >> 20)]
    TooBig,
}

/// A whole file: what it says about itself, and what's in it.
#[derive(Debug, Serialize)]
pub struct Info {
    pub size: u64,
    pub metadata: Vec<(String, String)>,
    /// What its first tile holds; None for a file with no tiles.
    pub format: Option<Format>,
    pub zooms: Vec<Zoom>,
    /// [west, south, east, north] of the tiles at the deepest zoom, whose small tiles fit what's
    /// covered best. For files whose metadata has no `bounds`, which are optional.
    pub tiles_box: Option<[f64; 4]>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Zoom {
    pub z: u8,
    pub tiles: i64,
    /// As stored (packed).
    pub bytes: i64,
    pub largest: Address,
}

/// A tile that's in the file, with y counted from the north (XYZ; MBTiles counts from the south).
#[derive(Debug, PartialEq, Serialize)]
pub struct Address {
    pub x: u32,
    pub y: u32,
    pub bytes: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Vector,
    Png,
    Jpeg,
    Webp,
}

impl Format {
    /// From its first bytes, whatever the metadata says. Not a picture: taken as vector, and
    /// reading it says what's wrong if it isn't.
    fn of(tile: &[u8]) -> Format {
        match tile {
            [0x89, b'P', b'N', b'G', ..] => Format::Png,
            [0xff, 0xd8, 0xff, ..] => Format::Jpeg,
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => Format::Webp,
            _ => Format::Vector,
        }
    }

    /// None for vector tiles.
    fn picture_type(self) -> Option<&'static str> {
        match self {
            Format::Vector => None,
            Format::Png => Some("image/png"),
            Format::Jpeg => Some("image/jpeg"),
            Format::Webp => Some("image/webp"),
        }
    }
}

/// One tile's contents.
#[derive(Debug, Serialize)]
pub struct Tile {
    pub format: Format,
    /// As stored.
    pub bytes: usize,
    pub unpacked: usize,
    /// Empty for a picture.
    pub layers: Vec<mvt::Layer>,
}

fn open(path: &Path) -> Result<Connection, Error> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

/// Row `y` counted from the other end: MBTiles' from the south, XYZ's from the north. None when
/// the zoom has no such row.
fn flip(z: u8, y: u32) -> Option<u32> {
    1u32.checked_shl(z.into())?.checked_sub(1)?.checked_sub(y)
}

pub fn info(path: &Path) -> Result<Info, Error> {
    let db = open(path)?;
    let metadata = db
        .prepare("SELECT name, CAST(value AS TEXT) FROM metadata ORDER BY rowid")?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        })?
        .collect::<Result<_, _>>()?;
    // SQLite takes the plain columns from the row that has the max()
    // (https://sqlite.org/lang_select.html#bareagg): the largest tile's address.
    let zooms: Vec<Zoom> = db
        .prepare(
            "SELECT zoom_level, count(*), sum(length(tile_data)), tile_column, tile_row,
                    max(length(tile_data))
             FROM tiles WHERE zoom_level BETWEEN 0 AND ?1 GROUP BY zoom_level ORDER BY zoom_level",
        )?
        .query_map([DEEPEST], |r| {
            let z = r.get(0)?;
            Ok(Zoom {
                z,
                tiles: r.get(1)?,
                bytes: r.get(2)?,
                largest: Address {
                    x: r.get(3)?,
                    y: flip(z, r.get(4)?).unwrap_or(0),
                    bytes: r.get(5)?,
                },
            })
        })?
        .collect::<Result<_, _>>()?;
    let first: Option<Vec<u8>> = db
        .query_row("SELECT tile_data FROM tiles LIMIT 1", [], |r| r.get(0))
        .optional()?;
    let tiles_box = match zooms.last() {
        Some(&Zoom { z, .. }) => db.query_row(
            "SELECT min(tile_column), max(tile_column), min(tile_row), max(tile_row)
             FROM tiles WHERE zoom_level = ?1",
            [z],
            |r| {
                let (x0, x1, south, north) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
                Ok(flip(z, north).zip(flip(z, south)).map(|(top, bottom)| {
                    let [west, _, _, north] = enc::tile::box_of_tile(z, x0, top);
                    let [_, south, east, _] = enc::tile::box_of_tile(z, x1, bottom);
                    [west, south, east, north]
                }))
            },
        )?,
        None => None,
    };
    Ok(Info {
        size: std::fs::metadata(path)?.len(),
        metadata,
        format: first.map(|t| Format::of(&t)),
        zooms,
        tiles_box,
    })
}

/// The tiles in a block of zoom `z`, its edges included, with their sizes: at most
/// [`MOST_LISTED`].
pub fn sizes(
    path: &Path,
    z: u8,
    (x0, x1): (u32, u32),
    (y0, y1): (u32, u32),
) -> Result<Vec<Address>, Error> {
    // Past the last row (the page asks a little around the map): from the last one.
    let last = flip(z, 0).unwrap_or(0);
    let row = |y: u32| last.saturating_sub(y);
    let db = open(path)?;
    let mut query = db.prepare(
        "SELECT tile_column, tile_row, length(tile_data) FROM tiles
         WHERE zoom_level = ?1 AND tile_column BETWEEN ?2 AND ?3 AND tile_row BETWEEN ?4 AND ?5
         LIMIT ?6",
    )?;
    let tiles = query
        .query_map(params![z, x0, x1, row(y1), row(y0), MOST_LISTED], |r| {
            Ok(Address {
                x: r.get(0)?,
                y: row(r.get(1)?),
                bytes: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(tiles)
}

/// A tile as stored; None when the file doesn't have it.
fn stored(path: &Path, z: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>, Error> {
    let Some(row) = flip(z, y) else {
        return Ok(None);
    };
    Ok(open(path)?
        .query_row(
            "SELECT tile_data FROM tiles
             WHERE zoom_level = ?1 AND tile_column = ?2 AND tile_row = ?3",
            params![z, x, row],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn tile(path: &Path, z: u8, x: u32, y: u32) -> Result<Option<Tile>, Error> {
    stored(path, z, x, y)?.map(|t| read(&t)).transpose()
}

/// A raster tile's content type and bytes; None when there's no such tile or it isn't a picture.
pub fn picture(
    path: &Path,
    z: u8,
    x: u32,
    y: u32,
) -> Result<Option<(&'static str, Vec<u8>)>, Error> {
    Ok(stored(path, z, x, y)?.and_then(|t| Some((Format::of(&t).picture_type()?, t))))
}

/// A stored tile, unpacked and read.
fn read(stored: &[u8]) -> Result<Tile, Error> {
    let format = Format::of(stored);
    let (unpacked, layers) = if format == Format::Vector {
        let tile = unpack(stored)?;
        (tile.len(), mvt::decode(&tile)?)
    } else {
        (stored.len(), Vec::new())
    };
    Ok(Tile {
        format,
        bytes: stored.len(),
        unpacked,
        layers,
    })
}

/// The specification asks for gzip, but some tools leave tiles unpacked or use zlib.
fn unpack(stored: &[u8]) -> Result<Vec<u8>, Error> {
    let mut packed: Box<dyn Read + '_> = match stored {
        [0x1f, 0x8b, ..] => Box::new(flate2::read::MultiGzDecoder::new(stored)),
        [0x78, ..] => Box::new(flate2::read::ZlibDecoder::new(stored)),
        _ => return Ok(stored.to_vec()),
    };
    let mut out = Vec::new();
    packed
        .by_ref()
        .take(MOST_UNPACKED + 1)
        .read_to_end(&mut out)?;
    if out.len() as u64 > MOST_UNPACKED {
        return Err(Error::TooBig);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use enc::tile::TileId;

    use super::*;

    /// A real NOAA chart, compiled as the app does it: every tile reads, in layers the compiler
    /// knows, and the counts add up.
    #[test]
    fn a_compiled_chart() {
        let cell = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chart.mbtiles");
        let compiled =
            enc::compile::compile(&enc::read_file(cell).unwrap(), "US5SEAGK", &path).unwrap();

        let info = info(&path).unwrap();
        assert_eq!(info.format, Some(Format::Vector));
        assert!(info.metadata.contains(&("name".into(), "US5SEAGK".into())));
        let [w, s, e, n] = info.tiles_box.unwrap();
        let [cw, cs, ce, cn] = compiled.bounds;
        assert!(w <= cw && s <= cs && e >= ce && n >= cn);

        let mut read = 0;
        for zoom in &info.zooms {
            let all = sizes(&path, zoom.z, (0, u32::MAX), (0, u32::MAX)).unwrap();
            assert_eq!(all.len() as i64, zoom.tiles);
            assert_eq!(all.iter().map(|t| t.bytes).sum::<i64>(), zoom.bytes);
            assert!(all.contains(&zoom.largest));
            for t in all {
                let tile = tile(&path, zoom.z, t.x, t.y).unwrap().unwrap();
                assert!(!tile.layers.is_empty());
                for layer in &tile.layers {
                    assert!(enc::portrayal::Layer::from_name(&layer.name).is_some());
                }
                read += 1;
            }
        }
        assert_eq!(read, compiled.tiles);
    }

    /// Rows are counted from the north here and from the south in the file.
    #[test]
    fn rows_from_the_north() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows.mbtiles");
        let tiles = BTreeMap::from([(TileId { z: 3, x: 1, y: 2 }, Vec::new())]);
        enc::mbtiles::write(&path, &[], &tiles).unwrap();
        assert!(stored(&path, 3, 1, 2).unwrap().is_some());
        assert!(stored(&path, 3, 1, 5).unwrap().is_none());
        assert!(stored(&path, 3, 1, 9).unwrap().is_none(), "no such row");
        let found = |ys| sizes(&path, 3, (0, 7), ys).unwrap().len();
        assert_eq!((found((2, 2)), found((3, 7)), found((0, 99))), (1, 0, 1));
        assert_eq!(info(&path).unwrap().zooms[0].largest.y, 2);
    }

    /// Pictures aren't unpacked or read as vector tiles, whatever the metadata says.
    #[test]
    fn pictures() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("raster.mbtiles");
        enc::mbtiles::create(&path, &[("format", "pbf".into())]).unwrap();
        let png = b"\x89PNG\r\n\x1a\nrest";
        Connection::open(&path)
            .unwrap()
            .execute("INSERT INTO tiles VALUES (0, 0, 0, ?1)", [&png[..]])
            .unwrap();
        assert_eq!(info(&path).unwrap().format, Some(Format::Png));
        let tile = tile(&path, 0, 0, 0).unwrap().unwrap();
        assert_eq!((tile.format, tile.bytes), (Format::Png, png.len()));
        assert!(tile.layers.is_empty());
        assert_eq!(Format::of(b"\xff\xd8\xff\xe0"), Format::Jpeg);
        assert_eq!(Format::of(b"RIFF\x10\0\0\0WEBPVP8 "), Format::Webp);
    }

    /// Files that aren't MBTiles, or have nothing in them, say so.
    #[test]
    fn not_chart_files() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("notes.mbtiles");
        std::fs::write(&text, "hello, this is not a database".repeat(100)).unwrap();
        assert!(info(&text).is_err());
        assert!(info(&dir.path().join("missing.mbtiles")).is_err());
        assert!(!dir.path().join("missing.mbtiles").exists());
        let empty = dir.path().join("empty.mbtiles");
        enc::mbtiles::create(&empty, &[]).unwrap();
        let info = info(&empty).unwrap();
        assert!(info.zooms.is_empty() && info.tiles_box.is_none() && info.format.is_none());
    }
}
