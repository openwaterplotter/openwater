//! The tour's files, so it always has the same thing to show, with no charts installed: the world's
//! outline, and a NOAA harbor chart, both as the cell NOAA publishes and as tiles. Made from what the repository has, by the app's own
//! tiler and chart compiler, the first time they're asked for, and kept in the temporary folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use enc::Pos;
use enc::tile::{self, Layer, Shape, TileFeature, TileId, Value};
use serde::Deserialize;
use serde_json::Value as Json;

/// Zoom levels of the world: its outline has little to show past these (style/basemap/README.md).
const WORLD_DEEPEST: u8 = 5;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Mbtiles(#[from] enc::mbtiles::MbtilesError),
    #[error(transparent)]
    Compile(#[from] enc::compile::CompileError),
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sample {
    World,
    Chart,
    Cell,
}

/// The sample's file, made if it isn't there yet.
pub fn file(sample: Sample) -> Result<PathBuf, Error> {
    // A folder for each version of the compiler, whose changes the chart should show.
    let folder = format!("samples-{}", enc::compile::FORMAT);
    file_in(
        &std::env::temp_dir().join("chartscope").join(folder),
        sample,
    )
}

fn file_in(folder: &Path, sample: Sample) -> Result<PathBuf, Error> {
    let name = match sample {
        Sample::World => "World.mbtiles",
        Sample::Chart => "US5SEAGK.mbtiles",
        Sample::Cell => "US5SEAGK.000",
    };
    let file = folder.join(name);
    if file.exists() {
        return Ok(file);
    }
    // Made aside and moved once whole, so one cut short is never taken for a sample. A folder for
    // each making: the page asks for several at once, and each deletes its folder when done.
    static MADE: AtomicU32 = AtomicU32::new(0);
    let n = MADE.fetch_add(1, Ordering::Relaxed);
    let work = folder.join(format!("making-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let made = match sample {
        Sample::World => world(&work.join(name)),
        Sample::Chart => chart(&work.join(name)),
        // Its update first, so the base file is never there without it.
        Sample::Cell => std::fs::write(folder.join("US5SEAGK.001"), UPDATE)
            .and_then(|()| std::fs::write(work.join(name), BASE))
            .map_err(Error::from),
    }
    .and_then(|()| match std::fs::rename(work.join(name), &file) {
        // Another making of the same sample got there first, and its file may be open.
        Err(_) if file.exists() => Ok(()),
        moved => Ok(moved?),
    });
    let _ = std::fs::remove_dir_all(&work);
    made.map(|()| file)
}

const BASE: &[u8] = include_bytes!("../../../testdata/enc/US5SEAGK/US5SEAGK.000");
const UPDATE: &[u8] = include_bytes!("../../../testdata/enc/US5SEAGK/US5SEAGK.001");

fn chart(out: &Path) -> Result<(), Error> {
    let cell = enc::read_with_updates(BASE, &[UPDATE]).map_err(enc::compile::CompileError::from)?;
    enc::compile::compile(&cell, "US5SEAGK", out)?;
    Ok(())
}

fn world(out: &Path) -> Result<(), Error> {
    let sources = [
        (
            "land",
            include_str!("../../../style/basemap/world-land.geojson"),
        ),
        (
            "lakes",
            include_str!("../../../style/basemap/world-lakes.geojson"),
        ),
        (
            "cities",
            include_str!("../../../style/basemap/world-places.geojson"),
        ),
    ];
    let mut tiles: BTreeMap<TileId, Vec<Layer>> = BTreeMap::new();
    for (layer, geojson) in sources {
        let data: Json = serde_json::from_str(geojson)?;
        for feature in data
            .get("features")
            .and_then(Json::as_array)
            .iter()
            .copied()
            .flatten()
        {
            let properties: Vec<(String, Value)> = feature
                .pointer("/properties/name")
                .and_then(Json::as_str)
                .map(|n| ("name".to_string(), Value::Text(n.to_string())))
                .into_iter()
                .collect();
            for shape in shapes(feature) {
                for z in 0..=WORLD_DEEPEST {
                    for (id, geometry) in tile::cut(&shape, z) {
                        let layers = tiles.entry(id).or_default();
                        if layers.last().is_none_or(|l| l.name != layer) {
                            layers.push(Layer {
                                name: layer.to_string(),
                                features: Vec::new(),
                            });
                        }
                        if let Some(l) = layers.last_mut() {
                            l.features.push(TileFeature {
                                chart: 1,
                                properties: properties.clone(),
                                geometry,
                            });
                        }
                    }
                }
            }
        }
    }
    let tiles = tiles
        .into_iter()
        .map(|(id, layers)| (id, tile::mvt::encode(&layers)))
        .collect();
    let layers = sources.map(|(l, _)| serde_json::json!({ "id": l, "fields": {"name": "String"} }));
    let metadata = [
        ("name", "World".to_string()),
        ("format", "pbf".to_string()),
        ("minzoom", "0".to_string()),
        ("maxzoom", WORLD_DEEPEST.to_string()),
        ("bounds", "-180,-85.05113,180,85.05113".to_string()),
        ("attribution", "Made with Natural Earth".to_string()),
        (
            "json",
            serde_json::json!({ "vector_layers": layers }).to_string(),
        ),
    ];
    enc::mbtiles::write(out, &metadata, &tiles)?;
    Ok(())
}

/// A GeoJSON feature's points, or its areas one by one.
fn shapes(feature: &Json) -> Vec<Shape> {
    let kind = feature.pointer("/geometry/type").and_then(Json::as_str);
    let Some(at) = feature.pointer("/geometry/coordinates") else {
        return Vec::new();
    };
    let position = |p: &Json| {
        Some(Pos {
            lon: p.get(0)?.as_f64()?,
            lat: p.get(1)?.as_f64()?,
        })
    };
    let list = |v: &Json| v.as_array().cloned().unwrap_or_default();
    let area = |rings: &Json| {
        let ring = |r: &Json| list(r).iter().filter_map(position).collect();
        Shape::Area(list(rings).iter().map(ring).collect())
    };
    match kind {
        Some("Point") => position(at)
            .map(|p| Shape::Points(vec![p]))
            .into_iter()
            .collect(),
        Some("Polygon") => vec![area(at)],
        Some("MultiPolygon") => list(at).iter().map(area).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cell, mbtiles};

    /// What the tour says about them: one tile at zoom 0, four at zoom 1, and land, lakes and
    /// cities in the first; the chart, and its cell with the update applied.
    #[test]
    fn all_samples() {
        let dir = tempfile::tempdir().unwrap();
        let world = file_in(dir.path(), Sample::World).unwrap();
        let zooms = mbtiles::info(&world).unwrap().zooms;
        assert_eq!((zooms[0].tiles, zooms[1].tiles, zooms.len()), (1, 4, 6));
        let top = mbtiles::tile(&world, 0, 0, 0).unwrap().unwrap();
        let names: Vec<&str> = top.layers.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["land", "lakes", "cities"]);

        let chart = file_in(dir.path(), Sample::Chart).unwrap();
        assert!(mbtiles::info(&chart).unwrap().zooms.len() > 5);
        let base = file_in(dir.path(), Sample::Cell).unwrap();
        assert_eq!(cell::read(&base, true).unwrap().update, 1);
        // Nothing else is left (the cell is two files), and asking again gives the same one.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 4);
        assert_eq!(file_in(dir.path(), Sample::Chart).unwrap(), chart);
    }

    /// The page asks for several at once, the same one too.
    #[test]
    fn samples_made_together() {
        let dir = tempfile::tempdir().unwrap();
        let samples = [Sample::World, Sample::Cell, Sample::Chart, Sample::World];
        let folder = dir.path();
        std::thread::scope(|s| {
            let made: Vec<_> = samples
                .map(|sample| s.spawn(move || file_in(folder, sample)))
                .into_iter()
                .map(|t| t.join().unwrap())
                .collect();
            for (sample, made) in samples.iter().zip(made) {
                assert!(made.is_ok_and(|f| f.exists()), "{sample:?}");
            }
        });
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 4);
    }
}
