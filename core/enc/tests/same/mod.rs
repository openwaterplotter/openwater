//! Whether two chart sets are the same: the tests' and the examples' way to check that an updated
//! one (update.rs) is what compiling all of its charts makes.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use enc::tile::mvt;
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};

/// Ids have their chart's number above these bits (objects.rs).
const ID_BITS: u32 = 24;

/// The first difference between two chart sets, apart from the charts' numbers and where things are
/// in the file. With `numbered` false, one made before charts had numbers: whose shapes are whose
/// isn't compared, nor the charts' facts.
pub fn difference(a: &Path, b: &Path, numbered: bool) -> Option<String> {
    let open = |p| Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let (a_db, b_db) = (open(a), open(b));
    let names = |db: &Connection| -> HashMap<i64, String> {
        db.prepare("SELECT id, name FROM chart_facts")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let charts = if numbered {
        (names(&a_db), names(&b_db))
    } else {
        Default::default()
    };
    let mut tables = vec![
        ("metadata", "SELECT name, value FROM metadata ORDER BY name"),
        (
            "chart_outlines",
            "SELECT own_zoom, first, cover FROM chart_outlines ORDER BY rowid",
        ),
        (
            "objects",
            "SELECT o.id, o.feature, o.layer, o.props, o.shape, o.minzoom, o.maxzoom, o.geom,
                    o.datum, b.west, b.east, b.south, b.north
             FROM objects o JOIN objects_box b ON b.id = o.id ORDER BY o.id",
        ),
        (
            "object_features",
            "SELECT id, chart << 24, class, attrs FROM object_features ORDER BY id",
        ),
        (
            "object_charts",
            "SELECT id << 24, name, edition, update_no, update_date, issue_date, scale,
                    vertical_datum, sounding_datum
             FROM object_charts ORDER BY id",
        ),
    ];
    if numbered {
        tables.push((
            "chart_facts",
            "SELECT id << 24, name, version, inputs, items, tiles, summary
             FROM chart_facts ORDER BY id",
        ));
    }
    let ids: &[(&str, usize)] = &[
        ("objects", 2),
        ("object_features", 2),
        ("object_charts", 1),
        ("chart_facts", 1),
    ];
    for (table, sql) in tables {
        let ids = ids.iter().find(|i| i.0 == table).map_or(0, |i| i.1);
        let (mut a_all, mut b_all) = (a_db.prepare(sql).unwrap(), b_db.prepare(sql).unwrap());
        let columns = a_all.column_count();
        let (mut a_rows, mut b_rows) = (a_all.query([]).unwrap(), b_all.query([]).unwrap());
        for n in 0.. {
            let row = |r: Option<&rusqlite::Row<'_>>, names: &HashMap<i64, String>| {
                let r = r?;
                let value = |i| match r.get::<_, Value>(i).unwrap() {
                    // Whose and its how manieth, for an id.
                    Value::Integer(id) if i < ids && id != 0 => {
                        let name = names.get(&(id >> ID_BITS));
                        let name = match name {
                            Some(name) => format!("{name} {}", id % (1 << ID_BITS)),
                            None if numbered => panic!("{table} row {n}: of no chart"),
                            None => String::new(),
                        };
                        Value::Text(name)
                    }
                    v => v,
                };
                Some((0..columns).map(value).collect::<Vec<_>>())
            };
            let a_row = row(a_rows.next().unwrap(), &charts.0);
            let b_row = row(b_rows.next().unwrap(), &charts.1);
            if a_row != b_row {
                let (Some(a), Some(b)) = (&a_row, &b_row) else {
                    return Some(format!("{table}: only one has a row {n}"));
                };
                let (i, _) = a
                    .iter()
                    .zip(b)
                    .enumerate()
                    .find(|(_, (a, b))| a != b)
                    .unwrap();
                let text = |v: &Value| format!("{v:?}").chars().take(300).collect::<String>();
                return Some(format!(
                    "{table} row {n} ({:?}) column {i}:\n{}\n{}",
                    a[0],
                    text(&a[i]),
                    text(&b[i])
                ));
            }
            if a_row.is_none() {
                break;
            }
        }
    }

    let sql = "SELECT zoom_level, tile_column, tile_row, tile_data FROM tiles
               ORDER BY zoom_level, tile_column, tile_row";
    let (mut a_all, mut b_all) = (a_db.prepare(sql).unwrap(), b_db.prepare(sql).unwrap());
    let (mut a_rows, mut b_rows) = (a_all.query([]).unwrap(), b_all.query([]).unwrap());
    let row = |r: Option<&rusqlite::Row<'_>>| -> Option<Row> {
        let r = r?;
        let at = |i| r.get(i).unwrap();
        Some(([at(0), at(1), at(2)], r.get(3).unwrap()))
    };
    // Taken apart on all cores: a full set has 600,000.
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    loop {
        let pairs: Vec<(Option<Row>, Option<Row>)> = (0..4096)
            .map(|_| (row(a_rows.next().unwrap()), row(b_rows.next().unwrap())))
            .take_while(|(a, b)| a.is_some() || b.is_some())
            .collect();
        if pairs.is_empty() {
            return None;
        }
        let different = std::thread::scope(|scope| {
            let parts = pairs.chunks(pairs.len().div_ceil(threads));
            let parts: Vec<_> = parts
                .map(|part| {
                    let charts = &charts;
                    scope.spawn(move || part.iter().find_map(|p| tile_difference(p, charts)))
                })
                .collect();
            parts.into_iter().find_map(|p| p.join().unwrap())
        });
        if different.is_some() {
            return different;
        }
    }
}

type Names = HashMap<i64, String>;

/// A tile: zoom, column and row, and its packed bytes.
type Row = ([u32; 3], Vec<u8>);

fn tile_difference((a, b): &(Option<Row>, Option<Row>), names: &(Names, Names)) -> Option<String> {
    let (Some((a_at, a)), Some((b_at, b))) = (a, b) else {
        let at = |t: &Option<Row>| t.as_ref().map(|t| t.0);
        return Some(format!("only one has a tile: {:?}, {:?}", at(a), at(b)));
    };
    if a_at != b_at {
        return Some(format!("only one has a tile: {a_at:?}, {b_at:?}"));
    }
    if a == b && names.0 == names.1 {
        return None;
    }
    let (a, b) = (layers(a, &names.0), layers(b, &names.1));
    for layer in a.keys().chain(b.keys()) {
        let (a, b) = (a.get(layer), b.get(layer));
        if a != b {
            let n = |l: Option<&Vec<Drawn>>| l.map_or(0, Vec::len);
            let first = a
                .into_iter()
                .flatten()
                .zip(b.into_iter().flatten())
                .find(|(a, b)| a != b);
            return Some(format!(
                "tile {a_at:?} (z, x, TMS y) layer {layer}: {} and {} shapes, first other one \
                 {first:#?}",
                n(a),
                n(b)
            ));
        }
    }
    None
}

/// A shape, and the name of its chart.
type Drawn = (String, mvt::TileFeature);

fn layers(gz: &[u8], names: &Names) -> BTreeMap<String, Vec<Drawn>> {
    let mut tile = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(gz), &mut tile).unwrap();
    let layers = mvt::decode(&tile).expect("a tile the compiler made");
    layers
        .into_iter()
        .map(|l| {
            let drawn = l.features.into_iter().map(|mut f| {
                let name = names.get(&i64::from(f.chart)).cloned().unwrap_or_default();
                f.chart = 0;
                (name, f)
            });
            (l.name, drawn.collect())
        })
        .collect()
}
