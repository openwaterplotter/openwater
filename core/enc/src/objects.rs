//! The chart set's object index: what is charted where, so a tap on the chart can be
//! explained (FR-CHT-009). The compiler writes it into the chart set's MBTiles file next to
//! the tiles, and [`query`] reads it back.
//!
//! It holds every tile item (after best-scale selection, so the same objects the map has),
//! each with the zooms it shows at and the S-57 attributes of the object it came from. It
//! doesn't depend on what MapLibre managed to place, so a tap also finds the symbols that
//! gave way to others where they crowd: a tap lists everything under the finger. What could
//! hurt the boat (bridges and other overhead lines, wrecks, rocks, obstructions, buoys,
//! beacons) and the lights are indexed from the finest chart covering them, at every zoom from
//! that chart's first, whatever its display limit (SCAMIN) says about drawing it: a tap warns
//! of a safety issue even where the map hasn't drawn it yet.
//!
//! Tables (SQLite; MapLibre ignores them):
//! - `object_charts(id, name, edition, update_no, update_date, issue_date, scale,
//!   vertical_datum, sounding_datum)`: the cells, so every object can say which chart it's
//!   from.
//! - `object_features(id, chart, class, attrs)`: one row per charted object; `attrs` is a
//!   JSON object of all its attributes as stored: by acronym (`{"COLOUR":"4","OBJNAM":"5"}`),
//!   and those the reader has no acronym for by code (`"#116"`).
//! - `objects(id, feature, layer, props, shape, minzoom, maxzoom, geom, datum)`: one row per
//!   tile item; `props` is its tile properties as JSON, `shape` 0 point, 1 line, 2 area,
//!   `geom` its position or outline (see `encode`), `datum` what its depths are measured
//!   from there (a VERDAT code: the cell's sounding datum, or an M_SDAT area's). Row order
//!   is drawing order: coarser cells first.
//! - `objects_box`: an R-tree of each row's [west, east, south, north].
//!
//! A chart's id is its number in the chart set (update.rs), and its features' and objects' ids have
//! that number in front ([`first_id`]), so an update can replace one chart's rows.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags, params};

use crate::geo::Frame;
use crate::portrayal::{Layer, Prop};
use crate::tile::{self, Item, Value};
use crate::{Cell, Geometry, Pos};

#[derive(Debug, thiserror::Error)]
pub enum ObjectsError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

/// Layers that aren't in the index: coastlines and depth contours (the depth areas either
/// side have the depth). Depth areas and land are, for the look-ahead (FR-NAV-012), but a tap
/// doesn't find them ([`query`] leaves them out: a tap explains symbols; tapping open water or
/// land shows nothing).
const NOT_INDEXED: [Layer; 5] = [
    Layer::Coastline,
    Layer::Streams,
    Layer::Contours,
    Layer::OverheadLabels,
    Layer::AreaLabels,
];

/// What a boat could hit, which a tap always lists from the finest chart that covers the
/// spot, from that chart's first zoom: bridges and other overhead lines (`overhead`), wrecks,
/// rocks and obstructions (`dangers`), buoys, beacons and daymarks (`marks`). And `lights`: a
/// lighted buoy's light is an object of its own, and its words go with the buoy's. By tile layer.
pub fn is_safety(layer: Layer) -> bool {
    matches!(
        layer,
        Layer::Overhead | Layer::Dangers | Layer::Marks | Layer::Lights
    )
}

/// A cell's sounding datum areas (M_SDAT): outline, bounding box, VERDAT code.
pub(crate) type DatumArea<'a> = (&'a [Vec<Pos>], [f64; 4], u8);

pub(crate) fn datum_areas(cell: &Cell) -> Vec<DatumArea<'_>> {
    cell.features
        .iter()
        .filter(|f| f.class == Some("M_SDAT"))
        .filter_map(|f| match &f.geometry {
            Geometry::Area(rings) => Some((
                rings.as_slice(),
                bounds(rings)?,
                u8::try_from(f.number("VERDAT")? as i64).ok()?,
            )),
            _ => None,
        })
        .collect()
}

/// The middle of a line: halfway along its middle segment.
fn line_middle(lines: &[Vec<Pos>]) -> Option<Pos> {
    let line = lines.iter().max_by_key(|l| l.len())?;
    let i = line.len() / 2;
    let (a, b) = (line.get(i.saturating_sub(1))?, line.get(i)?);
    Some(Pos {
        lon: (a.lon + b.lon) / 2.0,
        lat: (a.lat + b.lat) / 2.0,
    })
}

/// What depths at `p` are measured from: the M_SDAT area it's in, else the cell's own.
pub(crate) fn datum_at(cell: &Cell, areas: &[DatumArea<'_>], p: Pos) -> u8 {
    areas
        .iter()
        .filter(|(_, b, _)| p.lon >= b[0] && p.lat >= b[1] && p.lon <= b[2] && p.lat <= b[3])
        .find(|(rings, _, _)| crate::coverage::in_area(rings, p))
        .map_or(cell.sounding_datum, |a| a.2)
}

/// The [`Item::source`] of a depth number that another chart lent ([`crate::compile`]): the index
/// has it only for [`tidal_soundings_shown`].
pub const LENT: usize = usize::MAX - 1;

/// The bits of a feature's or an object's id after its chart's number: 16 million for a chart.
const ID_BITS: u32 = 24;

/// Before the ids of the features and objects of the chart with this number.
fn first_id(chart: u32) -> i64 {
    i64::from(chart) << ID_BITS
}

/// Writes the object index into an MBTiles file (made by `mbtiles::create`), one cell at a
/// time as the compiler gets to it, in one transaction: nothing is kept unless
/// [`ObjectsWriter::finish`] is reached.
pub struct ObjectsWriter {
    db: Connection,
    /// Items whose `maxzoom` is this show at every zoom above it too (MapLibre overzooms).
    last_zoom: u8,
    /// The last ids given.
    feature: i64,
    object: i64,
}

impl ObjectsWriter {
    /// A new index in the file.
    pub fn create(path: &Path, last_zoom: u8) -> Result<ObjectsWriter, ObjectsError> {
        Connection::open(path)?.execute_batch(
            "CREATE TABLE object_charts (id INTEGER PRIMARY KEY, name TEXT, edition INTEGER,
                                         update_no INTEGER, update_date TEXT, issue_date TEXT,
                                         scale INTEGER, vertical_datum INTEGER,
                                         sounding_datum INTEGER);
             CREATE TABLE object_features (id INTEGER PRIMARY KEY, chart INTEGER, class TEXT,
                                           attrs TEXT);
             CREATE TABLE objects (id INTEGER PRIMARY KEY, feature INTEGER, layer TEXT,
                                   props TEXT, shape INTEGER, minzoom REAL, maxzoom REAL,
                                   geom BLOB, datum INTEGER);
             CREATE VIRTUAL TABLE objects_box USING rtree(id, west, east, south, north);",
        )?;
        ObjectsWriter::open(path, last_zoom)
    }

    /// The index the file has.
    pub fn open(path: &Path, last_zoom: u8) -> Result<ObjectsWriter, ObjectsError> {
        let db = Connection::open(path)?;
        db.execute_batch("BEGIN")?;
        Ok(ObjectsWriter {
            db,
            last_zoom,
            feature: 0,
            object: 0,
        })
    }

    /// Take out the chart with this number.
    pub fn remove(&mut self, chart: u32) -> Result<(), ObjectsError> {
        let (first, end) = (first_id(chart), first_id(chart) + (1 << ID_BITS));
        // One by one from the R-tree, which would look through all of it for a range.
        self.db.execute(
            "DELETE FROM objects_box
             WHERE id IN (SELECT id FROM objects WHERE id >= ?1 AND id < ?2)",
            [first, end],
        )?;
        for table in ["objects", "object_features"] {
            self.db.execute(
                &format!("DELETE FROM {table} WHERE id >= ?1 AND id < ?2"),
                [first, end],
            )?;
        }
        self.db
            .execute("DELETE FROM object_charts WHERE id = ?1", [chart])?;
        Ok(())
    }

    /// One cell's tile items (after best-scale selection), in drawing order, as the chart with this
    /// number.
    pub fn add(&mut self, chart: u32, cell: &Cell, items: &[Item]) -> Result<(), ObjectsError> {
        (self.feature, self.object) = (first_id(chart), first_id(chart));
        let areas = datum_areas(cell);
        let mut has_chart = false;
        // Feature rows by feature index, written the first time an item uses one.
        let mut written: HashMap<usize, i64> = HashMap::new();
        for item in items {
            if NOT_INDEXED.contains(&item.layer) {
                continue;
            }
            if item.source == LENT {
                self.lent(item)?;
                continue;
            }
            let Some(f) = cell.features.get(item.source) else {
                continue;
            };
            // The edges of a traffic lane, a separation zone or a precautionary area, drawn as
            // lines of their own (items.rs): the area is in the index itself, and a tap beside its
            // edge isn't in it.
            if item.layer == Layer::Areas
                && matches!(f.geometry, Geometry::Area(_))
                && matches!(item.shape, tile::Shape::Lines(_))
            {
                continue;
            }
            if !has_chart {
                self.db
                    .prepare_cached(
                        "INSERT INTO object_charts VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    )?
                    .execute(params![
                        chart,
                        cell.id.name.trim_end_matches(".000"),
                        cell.id.edition,
                        cell.id.update,
                        cell.id.update_date,
                        cell.id.issue_date,
                        cell.scale,
                        cell.vertical_datum,
                        cell.sounding_datum
                    ])?;
                has_chart = true;
            }
            let feature_id = match written.get(&item.source) {
                Some(&fid) => fid,
                None => {
                    self.feature += 1;
                    let fid = self.feature;
                    let attrs: serde_json::Map<String, serde_json::Value> = f
                        .attrs
                        .iter()
                        .map(|(k, v)| ((*k).to_string(), serde_json::Value::from(v.as_str())))
                        .chain(f.other.iter().map(|(code, v)| {
                            (format!("#{code}"), serde_json::Value::from(v.as_str()))
                        }))
                        .collect();
                    let attrs = serde_json::Value::Object(attrs).to_string();
                    self.db
                        .prepare_cached("INSERT INTO object_features VALUES (?1, ?2, ?3, ?4)")?
                        .execute(params![fid, chart, f.class.unwrap_or(""), attrs])?;
                    written.insert(item.source, fid);
                    fid
                }
            };
            let props: serde_json::Map<String, serde_json::Value> = item
                .properties
                .iter()
                .map(|(k, v)| (k.clone(), json_value(v)))
                .collect();
            let props = serde_json::Value::Object(props).to_string();
            // The chart's display limit (SCAMIN) says when to draw an object, not when it is
            // there: safety items are found from their chart's first zoom ([`is_safety`]).
            let scamin = if is_safety(item.layer) {
                0.0
            } else {
                item.properties
                    .iter()
                    .find_map(|(k, v)| match (k.as_str(), v) {
                        ("minz", Value::Number(z)) => Some(*z),
                        _ => None,
                    })
                    .or_else(|| crate::detail::shown_from(item))
                    .unwrap_or(0.0)
            };
            let minz = scamin.max(f64::from(item.minzoom));
            let maxz = if item.maxzoom >= self.last_zoom {
                f64::from(u8::MAX)
            } else {
                f64::from(item.maxzoom)
            };
            let row = Row {
                feature: feature_id,
                layer: item.layer,
                props: &props,
                zooms: (minz, maxz),
            };
            let (shape, parts): (i64, &[Vec<Pos>]) = match &item.shape {
                tile::Shape::Points(points) => {
                    // One row per point, so each is found by its own position.
                    for p in points {
                        let datum = datum_at(cell, &areas, *p);
                        self.row(
                            &row,
                            0,
                            &encode(&[vec![*p]]),
                            datum,
                            [p.lon, p.lat, p.lon, p.lat],
                        )?;
                    }
                    continue;
                }
                tile::Shape::Lines(lines) => (1, lines),
                tile::Shape::Area(rings) => (2, rings),
            };
            let parts = simplified(parts, shape == 2);
            let Some(b) = bounds(&parts) else {
                continue;
            };
            // What its depths or heights are measured from, at a point of it: inside an area,
            // the middle of a line (a power line's, over the water, not at a tower on shore).
            // The middle of its box can miss an L-shaped area, and a corner lies on an edge the
            // datum area's edge can follow too.
            let middle = Pos {
                lon: (b[0] + b[2]) / 2.0,
                lat: (b[1] + b[3]) / 2.0,
            };
            let at = if shape == 2 {
                crate::coverage::label_point(&parts).unwrap_or(middle)
            } else {
                line_middle(&parts).unwrap_or(middle)
            };
            let mut datum = datum_at(cell, &areas, at);
            // A bridge's deck is often a hole in the datum area it spans: then the water at its
            // edges says what's under it.
            if item.layer == Layer::Overhead && datum == cell.sounding_datum {
                datum = parts
                    .iter()
                    .flatten()
                    .map(|p| datum_at(cell, &areas, *p))
                    .find(|d| *d != cell.sounding_datum)
                    .unwrap_or(datum);
            }
            self.row(&row, shape, &encode(&parts), datum, b)?;
        }
        Ok(())
    }

    /// A lent depth ([`LENT`]). Its row names no feature (none has number 0), so no tap or list,
    /// which all ask for the feature and its chart, finds it.
    fn lent(&mut self, item: &Item) -> Result<(), ObjectsError> {
        let tile::Shape::Points(points) = &item.shape else {
            return Ok(());
        };
        let from = crate::detail::shown_from(item).unwrap_or(0.0);
        let row = Row {
            feature: 0,
            layer: item.layer,
            props: r#"{"tidal":1}"#,
            zooms: (from.max(f64::from(item.minzoom)), f64::from(item.maxzoom)),
        };
        for p in points {
            let datum = 0; // Not known here, and no VERDAT code.
            self.row(
                &row,
                0,
                &encode(&[vec![*p]]),
                datum,
                [p.lon, p.lat, p.lon, p.lat],
            )?;
        }
        Ok(())
    }

    /// One `objects` row and its box ([west, south, east, north]).
    fn row(
        &mut self,
        row: &Row<'_>,
        shape: i64,
        geom: &[u8],
        datum: u8,
        [west, south, east, north]: [f64; 4],
    ) -> Result<(), ObjectsError> {
        self.object += 1;
        let id = self.object;
        self.db
            .prepare_cached("INSERT INTO objects VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?
            .execute(params![
                id,
                row.feature,
                row.layer.name(),
                row.props,
                shape,
                row.zooms.0,
                row.zooms.1,
                geom,
                datum
            ])?;
        self.db
            .prepare_cached("INSERT INTO objects_box VALUES (?1, ?2, ?3, ?4, ?5)")?
            .execute(params![id, west, east, south, north])?;
        Ok(())
    }

    pub fn finish(self) -> Result<(), ObjectsError> {
        self.db.execute_batch("COMMIT")?;
        Ok(())
    }
}

/// What an item's rows share.
struct Row<'a> {
    feature: i64,
    layer: Layer,
    props: &'a str,
    zooms: (f64, f64),
}

fn json_value(v: &Value) -> serde_json::Value {
    match v {
        Value::Text(s) => s.as_str().into(),
        Value::Number(n) => (*n).into(),
        Value::Int(i) => (*i).into(),
        Value::Bool(b) => (*b).into(),
    }
}

fn bounds(parts: &[Vec<Pos>]) -> Option<[f64; 4]> {
    let mut points = parts.iter().flatten();
    let first = points.next()?;
    Some(
        points.fold([first.lon, first.lat, first.lon, first.lat], |b, p| {
            [
                b[0].min(p.lon),
                b[1].min(p.lat),
                b[2].max(p.lon),
                b[3].max(p.lat),
            ]
        }),
    )
}

/// Lines or rings as bytes: per part a count of points, then each point's longitude and
/// latitude (in 1e-7 degrees, about 1 cm) as the change from the point before, each number a
/// zigzag varint (as in protocol buffers): neighbouring points are close, so most take 2-3
/// bytes instead of 4.
fn encode(parts: &[Vec<Pos>]) -> Vec<u8> {
    fn varint(out: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            out.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }
    let zigzag = |v: i64| ((v << 1) ^ (v >> 63)) as u64;
    let mut out = Vec::new();
    let mut last = (0i64, 0i64);
    for part in parts {
        varint(&mut out, part.len() as u64);
        for p in part {
            let here = ((p.lon * 1e7).round() as i64, (p.lat * 1e7).round() as i64);
            varint(&mut out, zigzag(here.0 - last.0));
            varint(&mut out, zigzag(here.1 - last.1));
            last = here;
        }
    }
    out
}

/// The parts [`encode`] wrote. Stops at the first thing that doesn't fit (a damaged file).
fn decode(mut bytes: &[u8]) -> Vec<Vec<Pos>> {
    fn varint(bytes: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (&b, rest) = bytes.split_first()?;
            *bytes = rest;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    let unzigzag = |v: u64| (v >> 1) as i64 ^ -((v & 1) as i64);
    let mut parts = Vec::new();
    let mut last = (0i64, 0i64);
    while let Some(n) = varint(&mut bytes) {
        let mut part = Vec::with_capacity((n as usize).min(bytes.len() / 2));
        for _ in 0..n {
            let (Some(dx), Some(dy)) = (varint(&mut bytes), varint(&mut bytes)) else {
                return parts;
            };
            last = (
                last.0.wrapping_add(unzigzag(dx)),
                last.1.wrapping_add(unzigzag(dy)),
            );
            part.push(Pos {
                lon: last.0 as f64 / 1e7,
                lat: last.1 as f64 / 1e7,
            });
        }
        parts.push(part);
    }
    parts
}

/// How far (metres) a stored outline may stray from the chart's: a fingertip covers about
/// 18 m even at zoom 16, and the full detail made the index bigger than the tiles.
pub(crate) const SIMPLIFY_M: f64 = 2.0;

/// Lines or rings without the detail a tap can't tell apart (Douglas-Peucker, in metres
/// around the first point).
fn simplified(parts: &[Vec<Pos>], rings: bool) -> Vec<Vec<Pos>> {
    let Some(origin) = parts.iter().flatten().next().copied() else {
        return Vec::new();
    };
    let frame = Frame::new(origin);
    let to_m = |p: &Pos| frame.xy(*p);
    let back = |xy: (f64, f64)| frame.pos(xy);
    parts
        .iter()
        .map(|part| {
            let m: Vec<(f64, f64)> = part.iter().map(to_m).collect();
            let kept = if rings {
                tile::simplify_ring(&m, SIMPLIFY_M)
            } else {
                tile::simplify(&m, SIMPLIFY_M)
            };
            // Too few points left to be a ring: keep it as it was.
            if rings && kept.len() < 4 {
                part.clone()
            } else {
                kept.into_iter().map(back).collect()
            }
        })
        .collect()
}

/// An object found by [`query`].
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// S-57 object class, e.g. "BOYLAT".
    pub class: String,
    /// All its attributes as stored: by acronym, or by code (`"#116"`) for those the
    /// reader has no acronym for.
    pub attrs: serde_json::Map<String, serde_json::Value>,
    /// The tile layer it's drawn in, e.g. "marks".
    pub layer: Layer,
    /// Its tile properties (e.g. a sounding's "depth", a mark's "icon").
    pub props: serde_json::Map<String, serde_json::Value>,
    /// Where it is: a point's own position; for lines and areas, the tapped position.
    pub at: Pos,
    /// Metres from the tapped position (0 for an area it's in).
    pub distance_m: f64,
    /// A point, a line near the tap, or an area the tap is in.
    pub shape: Shape,
    /// What its depths are measured from there: a VERDAT code (catalogue::vertical_datum).
    pub datum: u8,
    /// The chart it comes from.
    pub chart: Chart,
}

/// A chart (cell) as the index has it, for the details a sailor may want.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chart {
    /// e.g. "US5SEAGK".
    pub name: String,
    pub edition: u32,
    pub update: u32,
    /// YYYYMMDD.
    pub issue_date: String,
    pub update_date: String,
    /// Compilation scale, e.g. 12000 for 1:12,000.
    pub scale: u32,
    pub vertical_datum: u8,
    pub sounding_datum: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Point,
    Line,
    Area,
}

impl Found {
    pub fn attr(&self, acronym: &str) -> Option<&str> {
        self.attrs.get(acronym)?.as_str()
    }

    pub fn number(&self, acronym: &str) -> Option<f64> {
        self.attr(acronym)?.trim().parse().ok()
    }

    pub fn prop_number(&self, prop: Prop) -> Option<f64> {
        self.props.get(prop.name())?.as_f64()
    }

    pub fn prop_text(&self, prop: Prop) -> Option<&str> {
        self.props.get(prop.name())?.as_str()
    }
}

/// Layers whose areas are often narrower than a finger: a tap within the radius of their
/// outline finds them, not only a tap inside.
const THIN: [Layer; 3] = [Layer::Overhead, Layer::Structures, Layer::Dangers];

/// Everything the map has within `radius_m` of `at` at `zoom` (MapLibre's zoom), nearest
/// first, and the areas (e.g. foul ground) `at` is in.
///
/// A chart set compiled before the index existed has no `objects` table: that's an error,
/// and the app compiles such sets again by itself (FORMAT).
pub fn query(path: &Path, at: Pos, zoom: f64, radius_m: f64) -> Result<Vec<Found>, ObjectsError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let frame = Frame::new(at);
    let (dlat, dlon) = frame.degrees(radius_m);
    let mut stmt = db.prepare_cached(
        "SELECT o.layer, o.props, o.shape, o.geom, f.class, f.attrs, o.datum,
                c.name, c.edition, c.update_no, c.issue_date, c.update_date, c.scale,
                c.vertical_datum, c.sounding_datum
         FROM objects_box b JOIN objects o ON o.id = b.id
              JOIN object_features f ON f.id = o.feature JOIN object_charts c ON c.id = f.chart
         WHERE b.west <= ?1 AND b.east >= ?2 AND b.south <= ?3 AND b.north >= ?4
           AND o.minzoom <= ?5 AND o.maxzoom >= ?6 AND o.layer NOT IN ('depare', 'lndare')
         ORDER BY o.id",
    )?;
    let rows = stmt.query_map(
        params![
            at.lon + dlon,
            at.lon - dlon,
            at.lat + dlat,
            at.lat - dlat,
            zoom,
            zoom.floor()
        ],
        |r| {
            let chart = Chart {
                name: r.get(7)?,
                edition: r.get(8)?,
                update: r.get(9)?,
                issue_date: r.get(10)?,
                update_date: r.get(11)?,
                scale: r.get(12)?,
                vertical_datum: r.get(13)?,
                sounding_datum: r.get(14)?,
            };
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Vec<u8>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, u8>(6)?,
                chart,
            ))
        },
    )?;
    let object = |text: &str| match serde_json::from_str(text) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    let metres = |p: Pos| frame.xy(p);
    let mut found = Vec::new();
    for row in rows {
        let (layer, props, shape, geom, class, attrs, datum, chart) = row?;
        let Some(layer) = Layer::from_name(&layer) else {
            continue;
        };
        let parts = decode(&geom);
        let (distance_m, shape, pos) = match shape {
            0 => {
                let Some(&p) = parts.first().and_then(|part| part.first()) else {
                    continue;
                };
                let (dx, dy) = metres(p);
                (dx.hypot(dy), Shape::Point, p)
            }
            1 => {
                let d = parts
                    .iter()
                    .flat_map(|l| l.windows(2))
                    .filter_map(|w| match w {
                        [a, b] => Some(segment_distance(metres(*a), metres(*b))),
                        _ => None,
                    })
                    .fold(f64::MAX, f64::min);
                (d, Shape::Line, at)
            }
            _ => {
                if crate::coverage::contains(std::slice::from_ref(&parts), at) {
                    (0.0, Shape::Area, at)
                } else if THIN.contains(&layer) {
                    // A bridge, a pier, a rock's area: narrower than a finger, so a tap beside
                    // it counts, as for a line.
                    let d = parts
                        .iter()
                        .flat_map(|ring| ring.windows(2))
                        .filter_map(|w| match w {
                            [a, b] => Some(segment_distance(metres(*a), metres(*b))),
                            _ => None,
                        })
                        .fold(f64::MAX, f64::min);
                    (d, Shape::Area, at)
                } else {
                    continue;
                }
            }
        };
        if distance_m > radius_m {
            continue;
        }
        let f = Found {
            class,
            attrs: object(&attrs),
            layer,
            props: object(&props),
            at: pos,
            distance_m,
            shape,
            datum,
            chart,
        };
        found.push(f);
    }
    found.sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m));
    // A chart's own caution that it leaves detail out (CTNARE: "Most features are omitted in
    // this area, including bathymetry...") is meant for those who use that chart: moot where a
    // more detailed chart covers the spot.
    let mut kept = Vec::with_capacity(found.len());
    for f in found {
        if f.class == "CTNARE" && finer_chart_covers(&db, at, zoom, f.chart.scale)? {
            continue;
        }
        kept.push(f);
    }
    Ok(kept)
}

/// Whether the map shows any sounding with the tide in it (FR-ENV-004: "tidal") inside
/// [west, south, east, north] at `zoom` (MapLibre's): the soundings' display limits and the
/// finer charts' takeover, as the tiles have them. Says when "Purple depths include the tide"
/// has purple depths to explain. Across the date line `west` may be below -180 or `east` above
/// 180 (the view's own longitudes); the box is then looked at as its two halves.
pub fn tidal_soundings_shown(path: &Path, area: [f64; 4], zoom: f64) -> Result<bool, ObjectsError> {
    let [west, south, east, north] = area;
    if east - west >= 360.0 {
        return tidal_soundings_in(path, [-180.0, south, 180.0, north], zoom);
    }
    if west < -180.0 {
        return Ok(
            tidal_soundings_in(path, [west + 360.0, south, 180.0, north], zoom)?
                || tidal_soundings_in(path, [-180.0, south, east, north], zoom)?,
        );
    }
    if east > 180.0 {
        return Ok(tidal_soundings_in(path, [west, south, 180.0, north], zoom)?
            || tidal_soundings_in(path, [-180.0, south, east - 360.0, north], zoom)?);
    }
    tidal_soundings_in(path, area, zoom)
}

fn tidal_soundings_in(path: &Path, area: [f64; 4], zoom: f64) -> Result<bool, ObjectsError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = db.prepare_cached(
        "SELECT 1
         FROM objects_box b JOIN objects o ON o.id = b.id
         WHERE b.west <= ?3 AND b.east >= ?1 AND b.south <= ?4 AND b.north >= ?2
           AND o.layer = 'soundg' AND o.minzoom <= ?5 AND o.maxzoom >= ?6
           AND json_extract(o.props, '$.tidal') = 1
         LIMIT 1",
    )?;
    let [west, south, east, north] = area;
    Ok(stmt.exists(params![west, south, east, north, zoom, zoom.floor()])?)
}

/// Whether a chart of a larger scale than 1:`scale` has depth areas or land at `at` at `zoom`:
/// that chart covers the spot.
fn finer_chart_covers(
    db: &Connection,
    at: Pos,
    zoom: f64,
    scale: u32,
) -> Result<bool, ObjectsError> {
    let mut stmt = db.prepare_cached(
        "SELECT o.geom
         FROM objects_box b JOIN objects o ON o.id = b.id
              JOIN object_features f ON f.id = o.feature JOIN object_charts c ON c.id = f.chart
         WHERE b.west <= ?1 AND b.east >= ?1 AND b.south <= ?2 AND b.north >= ?2
           AND o.layer IN ('depare', 'lndare') AND c.scale < ?3
           AND o.minzoom <= ?4 AND o.maxzoom >= ?5",
    )?;
    let rows = stmt.query_map(params![at.lon, at.lat, scale, zoom, zoom.floor()], |r| {
        r.get::<_, Vec<u8>>(0)
    })?;
    for geom in rows {
        if crate::coverage::contains(&[decode(&geom?)], at) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The depth area at a spot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterAt {
    /// Its shallow and deep limits, metres; negative is above the chart's low-water level.
    pub shoal: f64,
    pub deep: Option<f64>,
    /// What they're measured from: a VERDAT code (catalogue::vertical_datum).
    pub datum: u8,
}

/// The depth area at `at` from the most detailed chart covering it (the one drawn on top, of
/// every chart whatever the zoom, as the look-ahead asks). None: land, or no chart there.
pub fn water_at(path: &Path, at: Pos) -> Result<Option<WaterAt>, ObjectsError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt = db.prepare_cached(
        "SELECT o.layer, o.props, o.geom, o.datum
         FROM objects_box b JOIN objects o ON o.id = b.id
         WHERE b.west <= ?1 AND b.east >= ?1 AND b.south <= ?2 AND b.north >= ?2
           AND o.layer IN ('depare', 'lndare')
         ORDER BY o.id DESC",
    )?;
    let rows = stmt.query_map(params![at.lon, at.lat], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Vec<u8>>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    for row in rows {
        let (layer, props, geom, datum) = row?;
        if !crate::coverage::contains(&[decode(&geom)], at) {
            continue;
        }
        if layer != Layer::DepthAreas.name() {
            return Ok(None);
        }
        let props: serde_json::Value = serde_json::from_str(&props).unwrap_or_default();
        return Ok(Some(WaterAt {
            shoal: props.get("drval1").and_then(|v| v.as_f64()).unwrap_or(0.0),
            deep: props.get("drval2").and_then(|v| v.as_f64()),
            datum: u8::try_from(datum).unwrap_or(0),
        }));
    }
    Ok(None)
}

/// An object with its whole outline, from [`in_box`].
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    /// Its row: higher means drawn later (a finer cell's area covers a coarser one's).
    pub id: i64,
    /// The chart it's from: its row in `object_charts`, higher drawn later, so finer where
    /// charts overlap.
    pub chart: i64,
    pub class: String,
    pub attrs: serde_json::Map<String, serde_json::Value>,
    pub layer: Layer,
    pub props: serde_json::Map<String, serde_json::Value>,
    pub shape: Shape,
    /// The point (one part, one position), the lines, or the area's rings (outer first).
    pub parts: Vec<Vec<Pos>>,
}

impl Object {
    pub fn number(&self, acronym: &str) -> Option<f64> {
        self.attrs.get(acronym)?.as_str()?.trim().parse().ok()
    }

    pub fn prop_number(&self, prop: Prop) -> Option<f64> {
        self.props.get(prop.name())?.as_f64()
    }

    pub fn prop_text(&self, prop: Prop) -> Option<&str> {
        self.props.get(prop.name())?.as_str()
    }
}

/// Everything whose box overlaps [west, south, east, north], with its whole outline, in
/// drawing order: at `zoom` as the map has it, or with `None` from every chart, whatever its
/// zooms. The look-ahead (FR-NAV-012) wants every chart: asked at the last zoom only, where
/// only a coastal or approach chart covers the water (they stop at zoom 13 or 15), nothing
/// would be found. Where charts overlap, the later (more detailed) one's area is on top.
pub fn in_box(
    path: &Path,
    bounds: [f64; 4],
    zoom: Option<f64>,
) -> Result<Vec<Object>, ObjectsError> {
    select(path, bounds, zoom, &[])
}

/// As [`in_box`] from every chart, only the objects in these tile layers (a suggested route,
/// FR-NAV-015, reads a large box and needs only what could stop the boat).
pub fn in_box_layers(
    path: &Path,
    bounds: [f64; 4],
    layers: &[Layer],
) -> Result<Vec<Object>, ObjectsError> {
    select(path, bounds, None, layers)
}

fn select(
    path: &Path,
    [west, south, east, north]: [f64; 4],
    zoom: Option<f64>,
    layers: &[Layer],
) -> Result<Vec<Object>, ObjectsError> {
    let (min, max) = zoom.map_or((f64::from(u8::MAX), 0.0), |z| (z, z.floor()));
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // Layer names are the compiler's own (lower case, "-"), safe inside the query.
    let named: Vec<String> = layers.iter().map(|l| format!("'{}'", l.name())).collect();
    let only = if layers.is_empty() {
        String::new()
    } else {
        format!("AND o.layer IN ({})", named.join(","))
    };
    let mut stmt = db.prepare_cached(&format!(
        "SELECT o.id, o.layer, o.props, o.shape, o.geom, f.class, f.attrs, f.chart
         FROM objects_box b JOIN objects o ON o.id = b.id
              JOIN object_features f ON f.id = o.feature
         WHERE b.west <= ?1 AND b.east >= ?2 AND b.south <= ?3 AND b.north >= ?4
           AND o.minzoom <= ?5 AND o.maxzoom >= ?6 {only}
         ORDER BY o.id"
    ))?;
    let object = |text: &str| match serde_json::from_str(text) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    let rows = stmt.query_map(params![east, west, north, south, min, max], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, Vec<u8>>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, Option<i64>>(7)?.unwrap_or(0),
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, layer, props, shape, geom, class, attrs, chart) = row?;
        let Some(layer) = Layer::from_name(&layer) else {
            continue;
        };
        out.push(Object {
            id,
            chart,
            class,
            attrs: object(&attrs),
            layer,
            props: object(&props),
            shape: match shape {
                0 => Shape::Point,
                1 => Shape::Line,
                _ => Shape::Area,
            },
            parts: decode(&geom),
        });
    }
    Ok(out)
}

/// What the depths and the clearances in a box are measured from: VERDAT codes
/// (catalogue::vertical_datum), each once, most used first.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Datums {
    /// The depth areas' sounding datums (the cell's, or an M_SDAT area's).
    pub depths: Vec<u8>,
    /// The height datums of the charts with bridges and overhead lines there.
    pub heights: Vec<u8>,
}

pub fn datums_in_box(
    path: &Path,
    [west, south, east, north]: [f64; 4],
) -> Result<Datums, ObjectsError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let codes = |sql: &str| -> Result<Vec<u8>, ObjectsError> {
        let mut stmt = db.prepare_cached(sql)?;
        let rows = stmt.query_map(params![east, west, north, south], |r| {
            r.get::<_, Option<i64>>(0)
        })?;
        let mut out = Vec::new();
        for row in rows {
            if let Some(code) = row?.and_then(|c| u8::try_from(c).ok()) {
                out.push(code);
            }
        }
        Ok(out)
    };
    let box_where = "b.west <= ?1 AND b.east >= ?2 AND b.south <= ?3 AND b.north >= ?4";
    Ok(Datums {
        depths: codes(&format!(
            "SELECT o.datum FROM objects_box b JOIN objects o ON o.id = b.id
             WHERE {box_where} AND o.layer = 'depare' AND o.datum IS NOT NULL
             GROUP BY o.datum ORDER BY COUNT(*) DESC"
        ))?,
        heights: codes(&format!(
            "SELECT c.vertical_datum FROM objects_box b JOIN objects o ON o.id = b.id
                  JOIN object_features f ON f.id = o.feature
                  JOIN object_charts c ON c.id = f.chart
             WHERE {box_where} AND o.layer = 'overhead' AND c.vertical_datum IS NOT NULL
             GROUP BY c.vertical_datum ORDER BY COUNT(*) DESC"
        ))?,
    })
}

/// Distance from the origin to the segment a-b (metres, flat).
fn segment_distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    crate::geo::segment_distance((0.0, 0.0), a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_survive_encoding() {
        let parts = vec![
            vec![
                Pos {
                    lon: -122.4100001,
                    lat: 47.6800002,
                },
                Pos {
                    lon: -122.4,
                    lat: 47.69,
                },
            ],
            vec![Pos {
                lon: 179.9999999,
                lat: -89.9,
            }],
        ];
        let back = decode(&encode(&parts));
        assert_eq!(back.len(), 2);
        for (a, b) in parts.iter().flatten().zip(back.iter().flatten()) {
            assert!(
                (a.lon - b.lon).abs() < 1e-7 && (a.lat - b.lat).abs() < 1e-7,
                "{a:?} {b:?}"
            );
        }
        // Damaged bytes: whatever reads, no panic.
        let mut bytes = encode(&parts);
        bytes.truncate(5);
        assert!(decode(&bytes).len() <= 1);
        assert!(decode(&[0xff; 20]).is_empty());
    }

    #[test]
    fn simplifying_drops_only_tiny_detail() {
        // A square of 100 m sides with a 0.5 m bump halfway along one side.
        let m = 1.0 / units::METRES_PER_DEGREE;
        let ring = vec![
            Pos { lon: 0.0, lat: 0.0 },
            Pos {
                lon: 50.0 * m,
                lat: 0.5 * m,
            },
            Pos {
                lon: 100.0 * m,
                lat: 0.0,
            },
            Pos {
                lon: 100.0 * m,
                lat: 100.0 * m,
            },
            Pos {
                lon: 0.0,
                lat: 100.0 * m,
            },
            Pos { lon: 0.0, lat: 0.0 },
        ];
        let s = simplified(&[ring], true);
        assert_eq!(s[0].len(), 5, "{s:?}");
    }
}
