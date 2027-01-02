//! Mapbox Vector Tile encoding (MVT 2.1, <https://github.com/mapbox/vector-tile-spec>).
//!
//! A tile is a protobuf message: layers of features, each with tags (key/value indexes
//! into the layer's tables) and a geometry made of commands (MoveTo, LineTo, ClosePath)
//! with zig-zag-encoded deltas. The format is small, so it's written by hand here rather
//! than through a protobuf code generator.

use std::collections::HashMap;

/// Tile coordinate space: 0..EXTENT on each axis (the MVT default).
pub const EXTENT: u32 = 4096;

/// A property value. MVT has more types; these are the ones charts need.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Int(i64),
    Bool(bool),
}

/// Geometry in tile coordinates (integers, y pointing down).
#[derive(Debug, Clone, PartialEq)]
pub enum TileGeometry {
    Points(Vec<(i32, i32)>),
    Lines(Vec<Vec<(i32, i32)>>),
    /// Rings, already oriented: exterior rings clockwise on screen (positive area by the
    /// spec's formula), interior rings the other way, each exterior followed by its holes.
    Polygons(Vec<Vec<(i32, i32)>>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TileFeature {
    /// The chart it's from: its number in the chart set (update.rs). It's the feature's id in the
    /// tile, where the specification would have each feature's its own; the app doesn't use them.
    pub chart: u32,
    pub properties: Vec<(String, Value)>,
    pub geometry: TileGeometry,
}

#[derive(Debug, Default)]
pub struct Layer {
    pub name: String,
    pub features: Vec<TileFeature>,
}

/// Encode the layers of one tile.
pub fn encode(layers: &[Layer]) -> Vec<u8> {
    let mut tile = Vec::new();
    for layer in layers {
        if let Some(layer) = encode_layer(layer) {
            message(&mut tile, 3, &layer);
        }
    }
    tile
}

/// None for a layer with nothing to draw.
fn encode_layer(layer: &Layer) -> Option<Vec<u8>> {
    let mut keys: Vec<&str> = Vec::new();
    let mut key_index: HashMap<&str, u32> = HashMap::new();
    let mut values: Vec<Vec<u8>> = Vec::new();
    let mut value_index: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut features = Vec::new();

    for f in &layer.features {
        let (kind, geometry) = encode_geometry(&f.geometry);
        if geometry.is_empty() {
            continue;
        }
        let mut tags = Vec::new();
        for (k, v) in &f.properties {
            let ki = *key_index.entry(k).or_insert_with(|| {
                keys.push(k);
                (keys.len() - 1) as u32
            });
            let encoded = encode_value(v);
            let vi = match value_index.get(&encoded) {
                Some(&i) => i,
                None => {
                    values.push(encoded.clone());
                    value_index.insert(encoded, (values.len() - 1) as u32);
                    (values.len() - 1) as u32
                }
            };
            tags.extend([ki, vi]);
        }
        let mut feature = Vec::new();
        varint_field(&mut feature, 1, u64::from(f.chart));
        packed(&mut feature, 2, &tags);
        varint_field(&mut feature, 3, kind);
        packed(&mut feature, 4, &geometry);
        features.push(feature);
    }
    if features.is_empty() {
        return None;
    }

    let mut out = Vec::new();
    varint_field(&mut out, 15, 2); // version
    bytes_field(&mut out, 1, layer.name.as_bytes());
    for f in &features {
        message(&mut out, 2, f);
    }
    for k in &keys {
        bytes_field(&mut out, 3, k.as_bytes());
    }
    for v in &values {
        message(&mut out, 4, v);
    }
    varint_field(&mut out, 5, u64::from(EXTENT));
    Some(out)
}

/// The layers of a tile that [`encode`] made, so a chart's part of it can be replaced (update.rs):
/// encoded again they're the same bytes. None for a damaged tile, or one that isn't ours.
pub fn decode(tile: &[u8]) -> Option<Vec<Layer>> {
    let mut layers = Vec::new();
    let mut fields = Fields(tile);
    while let Some(field) = fields.next()? {
        if let (3, Field::Bytes(b)) = field {
            layers.push(decode_layer(b)?);
        }
    }
    Some(layers)
}

fn decode_layer(bytes: &[u8]) -> Option<Layer> {
    let mut name = None;
    let (mut keys, mut values, mut features) = (Vec::new(), Vec::new(), Vec::new());
    let mut fields = Fields(bytes);
    while let Some(field) = fields.next()? {
        match field {
            (1, Field::Bytes(b)) => name = Some(String::from_utf8(b.to_vec()).ok()?),
            (2, Field::Bytes(b)) => features.push(b),
            (3, Field::Bytes(b)) => keys.push(String::from_utf8(b.to_vec()).ok()?),
            (4, Field::Bytes(b)) => values.push(decode_value(b)?),
            _ => {}
        }
    }
    Some(Layer {
        name: name?,
        features: features
            .into_iter()
            .map(|b| decode_feature(b, &keys, &values))
            .collect::<Option<_>>()?,
    })
}

fn decode_value(bytes: &[u8]) -> Option<Value> {
    Some(match Fields(bytes).next()?? {
        (1, Field::Bytes(b)) => Value::Text(String::from_utf8(b.to_vec()).ok()?),
        (3, Field::Fixed64(b)) => Value::Number(f64::from_le_bytes(b)),
        (6, Field::Varint(v)) => Value::Int((v >> 1) as i64 ^ -((v & 1) as i64)),
        (7, Field::Varint(v)) => Value::Bool(v != 0),
        _ => return None,
    })
}

fn decode_feature(bytes: &[u8], keys: &[String], values: &[Value]) -> Option<TileFeature> {
    let (mut chart, mut kind) = (0, 0);
    let (mut properties, mut commands) = (Vec::new(), Vec::new());
    let mut fields = Fields(bytes);
    while let Some(field) = fields.next()? {
        match field {
            (1, Field::Varint(v)) => chart = u32::try_from(v).ok()?,
            (2, Field::Bytes(b)) => {
                let tags = decode_packed(b)?;
                let (pairs, []) = tags.as_chunks::<2>() else {
                    return None;
                };
                for &[k, v] in pairs {
                    let at = |i: u32| usize::try_from(i).ok();
                    properties.push((keys.get(at(k)?)?.clone(), values.get(at(v)?)?.clone()));
                }
            }
            (3, Field::Varint(v)) => kind = v,
            (4, Field::Bytes(b)) => commands = decode_packed(b)?,
            _ => {}
        }
    }
    Some(TileFeature {
        chart,
        properties,
        geometry: decode_geometry(kind, &commands)?,
    })
}

fn decode_geometry(kind: u64, commands: &[u32]) -> Option<TileGeometry> {
    let mut parts: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut at = (0i32, 0i32);
    let mut stream = commands.iter().copied();
    while let Some(command) = stream.next() {
        let (id, count) = (command & 7, command >> 3);
        match id {
            1 | 2 => {
                for _ in 0..count {
                    let mut delta = || stream.next().map(|n| (n >> 1) as i32 ^ -((n & 1) as i32));
                    at = (at.0.checked_add(delta()?)?, at.1.checked_add(delta()?)?);
                    if parts.is_empty() || (id == 1 && kind != 1) {
                        parts.push(Vec::new());
                    }
                    parts.last_mut()?.push(at);
                }
            }
            7 => {
                let ring = parts.last_mut()?;
                ring.push(*ring.first()?);
            }
            _ => return None,
        }
    }
    Some(match kind {
        1 => TileGeometry::Points(parts.pop()?),
        2 => TileGeometry::Lines(parts),
        3 => TileGeometry::Polygons(parts),
        _ => return None,
    })
}

fn decode_packed(bytes: &[u8]) -> Option<Vec<u32>> {
    let mut fields = Fields(bytes);
    let mut out = Vec::new();
    while !fields.0.is_empty() {
        out.push(u32::try_from(fields.varint()?).ok()?);
    }
    Some(out)
}

/// A protobuf message, read field by field.
struct Fields<'a>(&'a [u8]);

enum Field<'a> {
    Varint(u64),
    Fixed64([u8; 8]),
    Bytes(&'a [u8]),
}

impl<'a> Fields<'a> {
    /// The next field's number and value, Some(None) at the end; None if it's damaged, or of a type
    /// [`encode`] doesn't write.
    fn next(&mut self) -> Option<Option<(u64, Field<'a>)>> {
        if self.0.is_empty() {
            return Some(None);
        }
        let key = self.varint()?;
        let field = match key & 7 {
            0 => Field::Varint(self.varint()?),
            1 => {
                let (bytes, rest) = self.0.split_first_chunk::<8>()?;
                self.0 = rest;
                Field::Fixed64(*bytes)
            }
            2 => {
                let len = usize::try_from(self.varint()?).ok()?;
                let (bytes, rest) = self.0.split_at_checked(len)?;
                self.0 = rest;
                Field::Bytes(bytes)
            }
            _ => return None,
        };
        Some(Some((key >> 3, field)))
    }

    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.0.split_first()?;
            self.0 = rest;
            v |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
}

fn encode_value(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    match v {
        Value::Text(s) => bytes_field(&mut out, 1, s.as_bytes()),
        Value::Number(n) => {
            key(&mut out, 3, 1); // double, wire type 64-bit
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::Int(i) => varint_field(&mut out, 6, zigzag64(*i)),
        Value::Bool(b) => varint_field(&mut out, 7, u64::from(*b)),
    }
    out
}

/// Geometry type (1 point, 2 line, 3 polygon) and command stream.
fn encode_geometry(g: &TileGeometry) -> (u64, Vec<u32>) {
    let mut cmds = Vec::new();
    let mut cursor = (0i32, 0i32);
    let mut delta = |cmds: &mut Vec<u32>, (x, y): (i32, i32)| {
        cmds.push(zigzag32(x - cursor.0));
        cmds.push(zigzag32(y - cursor.1));
        cursor = (x, y);
    };
    match g {
        TileGeometry::Points(points) => {
            if !points.is_empty() {
                cmds.push(command(1, points.len()));
                for &p in points {
                    delta(&mut cmds, p);
                }
            }
            (1, cmds)
        }
        TileGeometry::Lines(lines) => {
            for line in lines.iter().filter(|l| l.len() >= 2) {
                let Some((&first, rest)) = line.split_first() else {
                    continue;
                };
                cmds.push(command(1, 1));
                delta(&mut cmds, first);
                cmds.push(command(2, rest.len()));
                for &p in rest {
                    delta(&mut cmds, p);
                }
            }
            (2, cmds)
        }
        TileGeometry::Polygons(rings) => {
            for ring in rings {
                // MVT rings are implicitly closed: leave out the repeated last point.
                let open = match ring.split_last() {
                    Some((last, rest)) if Some(last) == ring.first() => rest,
                    _ => ring.as_slice(),
                };
                let Some((&first, rest)) = open.split_first() else {
                    continue;
                };
                if rest.len() < 2 {
                    continue;
                }
                cmds.push(command(1, 1));
                delta(&mut cmds, first);
                cmds.push(command(2, rest.len()));
                for &p in rest {
                    delta(&mut cmds, p);
                }
                cmds.push(command(7, 1));
            }
            (3, cmds)
        }
    }
}

fn command(id: u32, count: usize) -> u32 {
    (id & 0x7) | ((count as u32) << 3)
}

fn zigzag32(n: i32) -> u32 {
    ((n << 1) ^ (n >> 31)) as u32
}

fn zigzag64(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

// ---- protobuf wire format ----

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn key(out: &mut Vec<u8>, field: u32, wire_type: u8) {
    varint(out, (u64::from(field) << 3) | u64::from(wire_type));
}

fn varint_field(out: &mut Vec<u8>, field: u32, v: u64) {
    key(out, field, 0);
    varint(out, v);
}

fn bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    key(out, field, 2);
    varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn message(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    bytes_field(out, field, bytes);
}

fn packed(out: &mut Vec<u8>, field: u32, values: &[u32]) {
    let mut body = Vec::new();
    for &v in values {
        varint(&mut body, u64::from(v));
    }
    bytes_field(out, field, &body);
}

#[cfg(test)]
mod tests {
    use super::*;

    // Worked examples from the MVT 2.1 specification, section 4.3.5.
    #[test]
    fn spec_point() {
        let (kind, cmds) = encode_geometry(&TileGeometry::Points(vec![(25, 17)]));
        assert_eq!((kind, cmds), (1, vec![9, 50, 34]));
    }

    #[test]
    fn spec_linestring() {
        let (kind, cmds) =
            encode_geometry(&TileGeometry::Lines(vec![vec![(2, 2), (2, 10), (10, 10)]]));
        assert_eq!((kind, cmds), (2, vec![9, 4, 4, 18, 0, 16, 16, 0]));
    }

    #[test]
    fn spec_polygon() {
        let ring = vec![(3, 6), (8, 12), (20, 34), (3, 6)];
        let (kind, cmds) = encode_geometry(&TileGeometry::Polygons(vec![ring]));
        assert_eq!((kind, cmds), (3, vec![9, 6, 12, 18, 10, 12, 24, 44, 15]));
    }

    #[test]
    fn zigzag() {
        assert_eq!(
            (zigzag32(0), zigzag32(-1), zigzag32(1), zigzag32(-2)),
            (0, 1, 2, 3)
        );
    }

    #[test]
    fn layer_shares_keys_and_values() {
        let f = |depth: f64| TileFeature {
            chart: 1,
            properties: vec![("depth".into(), Value::Number(depth))],
            geometry: TileGeometry::Points(vec![(1, 1)]),
        };
        let layer = Layer {
            name: "soundg".into(),
            features: vec![f(5.0), f(5.0), f(7.0)],
        };
        let bytes = encode(&[layer]);
        // One "depth" key, two distinct values.
        assert_eq!(bytes.windows(5).filter(|w| w == b"depth").count(), 1);
    }

    #[test]
    fn a_tile_comes_back_as_it_was() {
        let f = |chart, geometry| TileFeature {
            chart,
            properties: vec![
                ("text".into(), Value::Text("Fl R 4s".into())),
                ("room".into(), Value::Number(0.1 + 0.2)),
                ("from".into(), Value::Int(-13)),
                ("lit".into(), Value::Bool(chart == 1)),
            ],
            geometry,
        };
        let ring = |x: i32| vec![(x, 0), (x + 9, 0), (x + 9, 9), (x, 0)];
        let layers = vec![
            Layer {
                name: "marks".into(),
                features: vec![
                    f(1, TileGeometry::Points(vec![(5, -64), (4096, 7)])),
                    f(3_000_000, TileGeometry::Points(vec![(1, 1)])),
                ],
            },
            Layer {
                name: "depare".into(),
                features: vec![
                    f(1, TileGeometry::Polygons(vec![ring(0), ring(100)])),
                    f(
                        2,
                        TileGeometry::Lines(vec![vec![(0, 0), (8, 8)], vec![(3, 3), (1, 2)]]),
                    ),
                ],
            },
        ];
        let bytes = encode(&layers);
        let back = decode(&bytes).unwrap();
        assert_eq!(encode(&back), bytes);
        for (a, b) in layers.iter().zip(&back) {
            assert_eq!((&a.name, &a.features), (&b.name, &b.features));
        }
        // Damaged: nothing, or something else, but no panic.
        for end in 0..bytes.len() {
            let _ = decode(&bytes[..end]);
        }
        for at in 0..bytes.len() {
            let mut wrong = bytes.clone();
            wrong[at] ^= 0x55;
            let _ = decode(&wrong);
        }
        // A layer whose shapes are all too small to draw isn't there.
        let dot = f(1, TileGeometry::Lines(vec![vec![(2, 2)]]));
        let layer = Layer {
            name: "lines".into(),
            features: vec![dot],
        };
        assert!(encode(&[layer]).is_empty());
    }
}
