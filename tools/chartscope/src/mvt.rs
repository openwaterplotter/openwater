//! Reading Mapbox Vector Tiles (MVT 2.1, <https://github.com/mapbox/vector-tile-spec>), from our
//! compiler or anyone else's. Written from the specification, apart from the core's encoder, so
//! the two check each other. Tiles are untrusted input: a damaged one gives an [`Error`], never a
//! panic (hard rule 5, checked by the lints in main.rs).

use serde::Serialize;
use serde_json::Value as Json;

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("the tile ends too early")]
    Truncated,
    #[error("not a vector tile: {0}")]
    Malformed(&'static str),
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Layer {
    pub name: String,
    pub version: u64,
    /// The tile's width and height in its own coordinates.
    pub extent: u64,
    pub features: Vec<Feature>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Feature {
    /// As text: ids use all 64 bits, more than a number in JavaScript holds.
    pub id: Option<String>,
    pub kind: Kind,
    /// In the tile's order.
    pub properties: Vec<(String, Json)>,
    /// `[x, y, x, y, ...]`, y pointing down. One part for all of a feature's points, one for each
    /// line, one for each ring (closed: its first point repeated at the end).
    pub parts: Vec<Vec<i32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Unknown,
    Point,
    Line,
    Polygon,
}

/// The layers of an unpacked tile.
pub fn decode(tile: &[u8]) -> Result<Vec<Layer>, Error> {
    let mut layers = Vec::new();
    let mut fields = Fields(tile);
    while let Some(field) = fields.next()? {
        if let (3, Field::Bytes(b)) = field {
            layers.push(layer(b)?);
        }
    }
    Ok(layers)
}

fn layer(bytes: &[u8]) -> Result<Layer, Error> {
    let (mut name, mut version, mut extent) = (None, 1, 4096);
    let (mut keys, mut values, mut raw) = (Vec::new(), Vec::new(), Vec::new());
    let mut fields = Fields(bytes);
    while let Some(field) = fields.next()? {
        match field {
            (1, Field::Bytes(b)) => name = Some(text(b)),
            // Kept for later: a feature's keys and values may come after it.
            (2, Field::Bytes(b)) => raw.push(b),
            (3, Field::Bytes(b)) => keys.push(text(b)),
            (4, Field::Bytes(b)) => values.push(value(b)?),
            (5, Field::Varint(v)) => extent = v,
            (15, Field::Varint(v)) => version = v,
            _ => {}
        }
    }
    if extent == 0 {
        return Err(Error::Malformed("a layer with no extent"));
    }
    Ok(Layer {
        name: name.ok_or(Error::Malformed("a layer with no name"))?,
        version,
        extent,
        features: raw
            .into_iter()
            .map(|b| feature(b, &keys, &values))
            .collect::<Result<_, _>>()?,
    })
}

fn feature(bytes: &[u8], keys: &[String], values: &[Json]) -> Result<Feature, Error> {
    let (mut id, mut kind, mut tags, mut commands) = (None, Kind::Unknown, Vec::new(), Vec::new());
    let mut fields = Fields(bytes);
    while let Some(field) = fields.next()? {
        match field {
            (1, Field::Varint(v)) => id = Some(v.to_string()),
            (2, Field::Bytes(b)) => tags = packed(b)?,
            (3, Field::Varint(v)) => {
                kind = match v {
                    1 => Kind::Point,
                    2 => Kind::Line,
                    3 => Kind::Polygon,
                    _ => Kind::Unknown,
                }
            }
            (4, Field::Bytes(b)) => commands = packed(b)?,
            _ => {}
        }
    }
    let (pairs, []) = tags.as_chunks::<2>() else {
        return Err(Error::Malformed("a property key with no value"));
    };
    let properties = pairs
        .iter()
        .map(|&[k, v]| Some((at(keys, k)?.clone(), at(values, v)?.clone())))
        .collect::<Option<_>>()
        .ok_or(Error::Malformed("a property that isn't in its layer"))?;
    Ok(Feature {
        id,
        kind,
        properties,
        parts: geometry(kind, &commands)?,
    })
}

fn at<T>(list: &[T], index: u32) -> Option<&T> {
    list.get(usize::try_from(index).ok()?)
}

/// The command stream (specification section 4.3): MoveTo and LineTo with zigzag deltas from the
/// point before, and ClosePath.
fn geometry(kind: Kind, commands: &[u32]) -> Result<Vec<Vec<i32>>, Error> {
    let mut parts: Vec<Vec<i32>> = Vec::new();
    let (mut x, mut y) = (0i32, 0i32);
    let mut stream = commands.iter().copied();
    while let Some(command) = stream.next() {
        let (id, count) = (command & 7, command >> 3);
        match id {
            1 | 2 => {
                for _ in 0..count {
                    let mut delta = || stream.next().map(zigzag).ok_or(Error::Truncated);
                    let (dx, dy) = (delta()?, delta()?);
                    let far = Error::Malformed("a point too far away");
                    (x, y) = match (x.checked_add(dx), y.checked_add(dy)) {
                        (Some(x), Some(y)) => (x, y),
                        _ => return Err(far),
                    };
                    if parts.is_empty() || (id == 1 && kind != Kind::Point) {
                        parts.push(Vec::new());
                    }
                    if let Some(part) = parts.last_mut() {
                        part.extend([x, y]);
                    }
                }
            }
            7 => {
                if let Some(part) = parts.last_mut()
                    && let Some(&[x, y]) = part.first_chunk::<2>()
                {
                    part.extend([x, y]);
                }
            }
            _ => return Err(Error::Malformed("an unknown drawing command")),
        }
    }
    Ok(parts)
}

fn value(bytes: &[u8]) -> Result<Json, Error> {
    let mut value = Json::Null;
    let mut fields = Fields(bytes);
    while let Some(field) = fields.next()? {
        value = match field {
            (1, Field::Bytes(b)) => text(b).into(),
            // Through text, so 0.1 stays 0.1 instead of 0.10000000149011612.
            (2, Field::Fixed32(b)) => f32::from_le_bytes(b)
                .to_string()
                .parse::<f64>()
                .map_or(Json::Null, number),
            (3, Field::Fixed64(b)) => number(f64::from_le_bytes(b)),
            (4, Field::Varint(v)) => whole(v.cast_signed()),
            (5, Field::Varint(v)) => i64::try_from(v).map_or_else(|_| v.to_string().into(), whole),
            (6, Field::Varint(v)) => {
                whole((v >> 1).cast_signed() ^ (v & 1).cast_signed().wrapping_neg())
            }
            (7, Field::Varint(v)) => (v != 0).into(),
            _ => continue,
        };
    }
    Ok(value)
}

/// JSON has no NaN or infinity: those as text.
fn number(v: f64) -> Json {
    serde_json::Number::from_f64(v).map_or_else(|| v.to_string().into(), Json::Number)
}

/// Whole numbers JavaScript can't hold (past 2^53) as text.
fn whole(v: i64) -> Json {
    if v.unsigned_abs() <= 1 << 53 {
        v.into()
    } else {
        v.to_string().into()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn zigzag(v: u32) -> i32 {
    (v >> 1).cast_signed() ^ (v & 1).cast_signed().wrapping_neg()
}

fn packed(bytes: &[u8]) -> Result<Vec<u32>, Error> {
    let mut reader = Fields(bytes);
    let mut out = Vec::new();
    while !reader.0.is_empty() {
        let v = reader.varint()?;
        out.push(u32::try_from(v).map_err(|_| Error::Malformed("a number over 32 bits"))?);
    }
    Ok(out)
}

/// A protobuf message, read field by field.
struct Fields<'a>(&'a [u8]);

enum Field<'a> {
    Varint(u64),
    Fixed64([u8; 8]),
    Bytes(&'a [u8]),
    Fixed32([u8; 4]),
}

impl<'a> Fields<'a> {
    /// The next field's number and value; None at the end.
    fn next(&mut self) -> Result<Option<(u64, Field<'a>)>, Error> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let key = self.varint()?;
        let field = match key & 7 {
            0 => Field::Varint(self.varint()?),
            1 => Field::Fixed64(self.array()?),
            2 => {
                let len = usize::try_from(self.varint()?).map_err(|_| Error::Truncated)?;
                let (bytes, rest) = self.0.split_at_checked(len).ok_or(Error::Truncated)?;
                self.0 = rest;
                Field::Bytes(bytes)
            }
            5 => Field::Fixed32(self.array()?),
            _ => return Err(Error::Malformed("an unknown field type")),
        };
        Ok(Some((key >> 3, field)))
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (bytes, rest) = self.0.split_first_chunk::<N>().ok_or(Error::Truncated)?;
        self.0 = rest;
        Ok(*bytes)
    }

    fn varint(&mut self) -> Result<u64, Error> {
        let mut v = 0u64;
        // Seven bits a byte: ten bytes for 64 bits.
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.0.split_first().ok_or(Error::Truncated)?;
            self.0 = rest;
            v |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(Error::Malformed("a number over 64 bits"))
    }
}

#[cfg(test)]
mod tests {
    use enc::tile::mvt::{self, TileFeature, TileGeometry, Value};

    use super::*;

    /// What the core's encoder writes comes back the same.
    #[test]
    fn reads_what_the_compiler_writes() {
        let feature = |properties: Vec<(&str, Value)>, geometry| TileFeature {
            chart: 7,
            properties: properties
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            geometry,
        };
        let tile = mvt::encode(&[mvt::Layer {
            name: "marks".into(),
            features: vec![
                feature(
                    vec![
                        ("name", Value::Text("Bell 2".into())),
                        ("minz", Value::Number(12.5)),
                        ("catlam", Value::Int(-3)),
                        ("lit", Value::Bool(true)),
                    ],
                    TileGeometry::Points(vec![(25, 17), (-5, 4100)]),
                ),
                feature(
                    vec![("minz", Value::Number(12.5))],
                    TileGeometry::Lines(vec![vec![(2, 2), (2, 10)], vec![(1, 1), (3, 5)]]),
                ),
                feature(
                    vec![],
                    TileGeometry::Polygons(vec![vec![(3, 6), (8, 12), (20, 34), (3, 6)]]),
                ),
            ],
        }]);
        let layers = decode(&tile).unwrap();
        let [marks] = layers.as_slice() else {
            panic!("one layer: {layers:?}")
        };
        assert_eq!(
            (marks.name.as_str(), marks.version, marks.extent),
            ("marks", 2, 4096)
        );
        let [points, lines, polygon] = marks.features.as_slice() else {
            panic!("three features")
        };
        assert_eq!(points.kind, Kind::Point);
        assert_eq!(points.parts, [vec![25, 17, -5, 4100]]);
        assert_eq!(
            points.properties,
            [
                ("name".to_string(), "Bell 2".into()),
                ("minz".to_string(), 12.5.into()),
                ("catlam".to_string(), (-3).into()),
                ("lit".to_string(), true.into()),
            ]
        );
        assert_eq!(lines.kind, Kind::Line);
        assert_eq!(lines.parts, [vec![2, 2, 2, 10], vec![1, 1, 3, 5]]);
        assert_eq!(polygon.kind, Kind::Polygon);
        assert_eq!(polygon.parts, [vec![3, 6, 8, 12, 20, 34, 3, 6]]);
        assert_eq!(polygon.id.as_deref(), Some("7"));
    }

    /// The specification's worked example of a polygon with a hole in its second part (4.3.5.6).
    #[test]
    fn spec_multipolygon() {
        let commands = [
            9, 0, 0, 26, 20, 0, 0, 20, 19, 0, 15, 9, 22, 2, 26, 18, 0, 0, 18, 17, 0, 15, 9, 4, 13,
            26, 0, 8, 8, 0, 0, 7, 15,
        ];
        assert_eq!(
            geometry(Kind::Polygon, &commands).unwrap(),
            [
                vec![0, 0, 10, 0, 10, 10, 0, 10, 0, 0],
                vec![11, 11, 20, 11, 20, 20, 11, 20, 11, 11],
                vec![13, 13, 13, 17, 17, 17, 17, 13, 13, 13],
            ]
        );
    }

    /// Value types our compiler doesn't write: float, int64, uint64.
    #[test]
    fn other_tools_values() {
        assert_eq!(value(&[0x15, 0xcd, 0xcc, 0xcc, 0x3d]).unwrap(), 0.1);
        assert_eq!(value(&[0x20, 0x96, 0x01]).unwrap(), 150);
        let mut max = vec![0x28];
        max.extend([0xff; 9]);
        max.push(0x01);
        assert_eq!(value(&max).unwrap(), "18446744073709551615");
    }

    /// Cut short or changed anywhere, a tile gives an answer or an error, never a panic.
    #[test]
    fn damaged_tiles() {
        let tile = mvt::encode(&[mvt::Layer {
            name: "soundg".into(),
            features: vec![TileFeature {
                chart: 1,
                properties: vec![("depth".into(), Value::Number(5.5))],
                geometry: TileGeometry::Lines(vec![vec![(1, 1), (300, 40), (7, 9)]]),
            }],
        }]);
        for i in 0..tile.len() {
            let _ = decode(&tile[..i]);
            for changed in [0x00, 0x7f, 0x80, 0xff] {
                let mut t = tile.clone();
                t[i] = changed;
                let _ = decode(&t);
            }
        }
        assert_eq!(decode(&tile[..tile.len() - 1]), Err(Error::Truncated));
        assert_eq!(
            decode(&[0x80; 11]),
            Err(Error::Malformed("a number over 64 bits"))
        );
    }
}
