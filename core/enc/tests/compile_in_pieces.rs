//! Compiling chart by chart, several at a time (compile.rs, roadmap 2b): the same tiles every
//! time, whatever order the charts are read in; and what fills the zooms no chart is made for.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use enc::Cell;
use enc::compile::{self, Progress};

const CELL: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
);

/// The harbour cell, and copies of it as if they were coarser (approach and overview scale)
/// charts of the same water, so best-scale selection hides things. The overview covers the
/// others, so none of them is filled below its first zoom (see `a_chart_with_nothing_coarser`).
fn cells() -> Vec<Cell> {
    let harbour = enc::read_base_file(CELL).unwrap();
    // 1:17,000 draws up to zoom 16 like the harbour chart, so nothing is filled above its last
    // zoom (see `a_coarser_chart_fills_the_finer_charts_partly_covered_tiles`).
    let mut approach = harbour.clone();
    approach.scale = 17_000;
    // An approach chart over all of the harbour chart: its details stay where the chart puts them.
    approach.id.intended_use = 4;
    // 1:7,000,000 ends at zoom 7, three levels below the others' first (11): no fill.
    let mut overview = harbour.clone();
    overview.scale = 7_000_000;
    overview.id.intended_use = 1;
    vec![overview, approach, harbour]
}

/// A chart set's tiles, unzipped.
fn tiles(set: &Path) -> BTreeMap<(u8, u32, u32), Vec<u8>> {
    let db = rusqlite::Connection::open(set).unwrap();
    let mut stmt = db
        .prepare("SELECT zoom_level, tile_column, tile_row, tile_data FROM tiles")
        .unwrap();
    stmt.query_map([], |r| {
        Ok(((r.get(0)?, r.get(1)?, r.get(2)?), r.get::<_, Vec<u8>>(3)?))
    })
    .unwrap()
    .map(|row| {
        let (id, gz) = row.unwrap();
        let mut data = Vec::new();
        flate2::read::GzDecoder::new(gz.as_slice())
            .read_to_end(&mut data)
            .unwrap();
        (id, data)
    })
    .collect()
}

#[test]
fn the_same_tiles_in_whatever_order_the_charts_come() {
    let cells = cells();
    let dir = std::env::temp_dir().join(format!("compile-in-pieces-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    let compiled = compile::compile_set(&cells, "set", &out).unwrap();

    let got = tiles(&out);
    assert_eq!(compiled.tiles, got.len());
    let mut turned = cells.clone();
    turned.reverse();
    let other = dir.join("turned.mbtiles");
    compile::compile_set(&turned, "set", &other).unwrap();
    let expected = tiles(&other);
    assert_eq!(got.len(), expected.len());
    for (id, data) in &expected {
        assert!(got.get(id) == Some(data), "tile {id:?} differs");
    }
    // The pieces file is gone.
    assert!(!out.with_extension("parts").exists());

    // Stopping: an error, and no pieces left behind.
    let stop = |p: Progress| p.done < 2;
    let load = |i: usize| Ok(cells[i].clone());
    let stopped = compile::compile_with(3, &load, "set", &dir.join("stopped.mbtiles"), &stop);
    assert!(matches!(stopped, Err(compile::CompileError::Cancelled)));
    assert!(!dir.join("stopped.parts").exists());

    // A cell that can't be read is left out and named; the others are still drawn.
    let load = |i: usize| {
        if i == 1 {
            Err(enc::Error::Malformed("a damaged cell"))
        } else {
            Ok(cells[i].clone())
        }
    };
    let some =
        compile::compile_with(3, &load, "set", &dir.join("some.mbtiles"), &|_| true).unwrap();
    assert_eq!(some.skipped.len(), 1);
    assert_eq!(some.skipped[0].0, 1);
    assert!(some.tiles > 0);
    // None readable: the error.
    let none = |_: usize| Err(enc::Error::Malformed("a damaged cell"));
    let failed = compile::compile_with(3, &none, "set", &dir.join("none.mbtiles"), &|_| true);
    assert!(matches!(failed, Err(compile::CompileError::Enc(_))));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where no coarser chart covers a cell, its depth areas and land fill the zooms below its
/// first, so there is no gray at any zoom; with a coarser chart over it, nothing is added.
#[test]
fn a_chart_with_nothing_coarser_fills_the_zooms_below() {
    let all = cells();
    let dir = std::env::temp_dir().join(format!("compile-fill-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lowest = |cells: &[Cell], name: &str| -> u8 {
        let out = dir.join(format!("{name}.mbtiles"));
        compile::compile_set(cells, name, &out).unwrap();
        rusqlite::Connection::open(out)
            .unwrap()
            .query_row("SELECT min(zoom_level) FROM tiles", [], |r| r.get(0))
            .unwrap()
    };
    // The approach chart (first zoom 10) and the harbour chart (11) alone: tiles far below
    // them (a small cell's tiles at zoom 3 and 4 are too small to keep).
    assert!(lowest(&all[1..], "alone") <= 6);
    // With an overview over them (first zoom 2), they add nothing below their own.
    let with_overview = lowest(&all, "covered");
    assert_eq!(with_overview, 2);
    let count_below = |name: &str| -> i64 {
        rusqlite::Connection::open(dir.join(format!("{name}.mbtiles")))
            .unwrap()
            .query_row("SELECT count(*) FROM tiles WHERE zoom_level < 9", [], |r| {
                r.get(0)
            })
            .unwrap()
    };
    let (alone, covered) = (count_below("alone"), count_below("covered"));
    assert!(alone > 0 && covered > 0);
    let filled = |name: &str| {
        tiles(&dir.join(format!("{name}.mbtiles")))
            .iter()
            // The overview ends at 7, and fills from there up.
            .any(|((z, ..), t)| *z <= 7 && features_per_layer(t).contains_key("under"))
    };
    assert!(filled("alone") && !filled("covered"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// How many features each layer of a tile has, from its bytes (Mapbox Vector Tile: layers are
/// field 3 of the tile, a layer's name field 1 and its features field 2).
fn features_per_layer(tile: &[u8]) -> BTreeMap<String, usize> {
    fn fields(mut b: &[u8]) -> Vec<(u64, &[u8])> {
        let varint = |b: &mut &[u8]| {
            let (mut v, mut shift) = (0u64, 0);
            loop {
                let (first, rest) = b.split_first().unwrap();
                *b = rest;
                v |= u64::from(first & 0x7f) << shift;
                shift += 7;
                if first & 0x80 == 0 {
                    return v;
                }
            }
        };
        let mut out = Vec::new();
        while !b.is_empty() {
            let key = varint(&mut b);
            match key & 7 {
                0 => {
                    varint(&mut b);
                }
                2 => {
                    let len = varint(&mut b) as usize;
                    let (value, rest) = b.split_at(len);
                    out.push((key >> 3, value));
                    b = rest;
                }
                1 => b = &b[8..],
                5 => b = &b[4..],
                wire => panic!("wire type {wire}"),
            }
        }
        out
    }
    fields(tile)
        .into_iter()
        .filter(|(field, _)| *field == 3)
        .map(|(_, layer)| {
            let parts = fields(layer);
            let name = parts.iter().find(|(f, _)| *f == 1).unwrap().1;
            (
                String::from_utf8(name.to_vec()).unwrap(),
                parts.iter().filter(|(f, _)| *f == 2).count(),
            )
        })
        .collect()
}

/// A chart's depth areas and land beyond its own zooms go in a layer under all the others, never
/// with the finer chart's: land is drawn over all depth areas, so a coarse chart's rough land
/// would cover a finer chart's water.
#[test]
fn what_fills_a_gap_never_covers_a_finer_chart() {
    let harbour = enc::read_base_file(CELL).unwrap();
    let mut approach = harbour.clone();
    approach.scale = 45_000; // zoom 10 to 15
    let dir = std::env::temp_dir().join(format!("compile-under-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tiles_at =
        |cells: &[Cell], name: &str, z: u8| -> BTreeMap<(u32, u32), BTreeMap<String, usize>> {
            let out = dir.join(format!("{name}.mbtiles"));
            compile::compile_set(cells, name, &out).unwrap();
            let db = rusqlite::Connection::open(out).unwrap();
            let mut stmt = db
                .prepare("SELECT tile_column, tile_row, tile_data FROM tiles WHERE zoom_level = ?1")
                .unwrap();
            stmt.query_map([z], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, u32>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                ))
            })
            .unwrap()
            .map(|row| {
                let (x, y, gz) = row.unwrap();
                let mut data = Vec::new();
                flate2::read::GzDecoder::new(gz.as_slice())
                    .read_to_end(&mut data)
                    .unwrap();
                ((x, y), features_per_layer(&data))
            })
            .collect()
        };
    let count =
        |layers: &BTreeMap<String, usize>, name: &str| layers.get(name).copied().unwrap_or(0);

    // Above its last zoom: at 16 the approach chart has ended. Its areas and land are in the
    // bottom layer, and the harbour chart's own layers have what they have without it.
    let alone = tiles_at(std::slice::from_ref(&harbour), "alone", 16);
    let both = tiles_at(&[approach.clone(), harbour.clone()], "both", 16);
    let mut filled = 0;
    for (id, layers) in &both {
        filled += count(layers, "under");
        for layer in ["depare", "lndare"] {
            assert_eq!(
                count(layers, layer),
                count(&alone[id], layer),
                "{layer} in {id:?}"
            );
        }
    }
    assert!(filled > 0, "no tile got the approach chart's areas");

    // Below its first zoom: a chart alone starts at 8. At 7 it has only the bottom layer.
    let below = tiles_at(std::slice::from_ref(&harbour), "below", 7);
    assert!(!below.is_empty());
    for (id, layers) in &below {
        assert!(count(layers, "under") > 0, "{id:?}");
        assert_eq!(
            count(layers, "depare") + count(layers, "lndare"),
            0,
            "{id:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A finer chart's tile covers only its own chart's part of the square, and MapLibre doesn't
/// draw the coarser chart's overzoomed tile under it, so the rest would be gray. A coarser
/// chart's depth areas and land go into those tiles too, up to three levels above its last
/// zoom.
#[test]
fn a_coarser_chart_fills_the_finer_charts_partly_covered_tiles() {
    let harbour = enc::read_base_file(CELL).unwrap();
    let mut approach = harbour.clone();
    approach.scale = 45_000; // zoom 10 to 15
    let dir = std::env::temp_dir().join(format!("compile-fill-up-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // The tiles' decompressed bytes by id, at one zoom.
    let tiles_at = |cells: &[Cell], name: &str, z: u8| -> BTreeMap<(u32, u32), usize> {
        let out = dir.join(format!("{name}.mbtiles"));
        compile::compile_set(cells, name, &out).unwrap();
        let db = rusqlite::Connection::open(out).unwrap();
        let mut stmt = db
            .prepare("SELECT tile_column, tile_row, tile_data FROM tiles WHERE zoom_level = ?1")
            .unwrap();
        stmt.query_map([z], |r| {
            Ok((
                r.get::<_, u32>(0)?,
                r.get::<_, u32>(1)?,
                r.get::<_, Vec<u8>>(2)?,
            ))
        })
        .unwrap()
        .map(|row| {
            let (x, y, gz) = row.unwrap();
            let mut data = Vec::new();
            flate2::read::GzDecoder::new(gz.as_slice())
                .read_to_end(&mut data)
                .unwrap();
            ((x, y), data.len())
        })
        .collect()
    };
    // At zoom 16 the approach chart has ended (15): with the harbour chart's tiles there, its
    // depth areas and land are in them too, so they are bigger than the harbour chart's alone.
    let alone = tiles_at(std::slice::from_ref(&harbour), "alone", 16);
    let both = tiles_at(&[approach, harbour], "both", 16);
    assert_eq!(
        alone.keys().collect::<Vec<_>>(),
        both.keys().collect::<Vec<_>>()
    );
    assert!(
        alone.iter().any(|(id, bytes)| both[id] > *bytes),
        "no tile got the approach chart's areas"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
