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
    for layer in layers.iter().filter(|l| !l.features.is_empty()) {
        message(&mut tile, 3, &encode_layer(layer));
    }
    tile
}

fn encode_layer(layer: &Layer) -> Vec<u8> {
    let mut keys: Vec<&str> = Vec::new();
    let mut key_index: HashMap<&str, u32> = HashMap::new();
    let mut values: Vec<Vec<u8>> = Vec::new();
    let mut value_index: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut features = Vec::new();

    for (id, f) in layer.features.iter().enumerate() {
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
        let (kind, geometry) = encode_geometry(&f.geometry);
        if geometry.is_empty() {
            continue;
        }
        let mut feature = Vec::new();
        varint_field(&mut feature, 1, id as u64 + 1);
        packed(&mut feature, 2, &tags);
        varint_field(&mut feature, 3, kind);
        packed(&mut feature, 4, &geometry);
        features.push(feature);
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
    out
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
}
