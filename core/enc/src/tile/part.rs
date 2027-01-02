//! Tile pieces on disk while a chart set is compiled (compile.rs): one cell's features in
//! one tile and layer, written as soon as the cell is cut, and read back when every cell is
//! done, so a tile's features from all cells come together without holding all tiles in
//! memory (roadmap 2b: 398 cells needed more memory than the Pi has).
//!
//! The format is ours and short-lived (it never leaves the compiling machine): a count of
//! features, then per feature its properties and geometry, every number a varint (signed
//! ones zigzagged), text as length + UTF-8, f64 as 8 little-endian bytes.

use super::mvt::{TileFeature, TileGeometry, Value};

/// Features as bytes (see the module notes).
pub fn encode(features: &[TileFeature]) -> Vec<u8> {
    let mut out = Vec::new();
    uint(&mut out, features.len() as u64);
    for f in features {
        uint(&mut out, f.properties.len() as u64);
        for (key, value) in &f.properties {
            text(&mut out, key);
            match value {
                Value::Text(s) => {
                    out.push(0);
                    text(&mut out, s);
                }
                Value::Number(n) => {
                    out.push(1);
                    out.extend_from_slice(&n.to_le_bytes());
                }
                Value::Int(i) => {
                    out.push(2);
                    sint(&mut out, *i);
                }
                Value::Bool(b) => out.push(if *b { 4 } else { 3 }),
            }
        }
        let (kind, parts): (u8, Vec<&[(i32, i32)]>) = match &f.geometry {
            TileGeometry::Points(p) => (0, vec![p.as_slice()]),
            TileGeometry::Lines(l) => (1, l.iter().map(Vec::as_slice).collect()),
            TileGeometry::Polygons(r) => (2, r.iter().map(Vec::as_slice).collect()),
        };
        out.push(kind);
        uint(&mut out, parts.len() as u64);
        for part in parts {
            uint(&mut out, part.len() as u64);
            let mut last = (0i64, 0i64);
            for &(x, y) in part {
                sint(&mut out, i64::from(x) - last.0);
                sint(&mut out, i64::from(y) - last.1);
                last = (i64::from(x), i64::from(y));
            }
        }
    }
    out
}

/// The features of `chart` that [`encode`] wrote; None if the bytes are damaged.
pub fn decode(chart: u32, mut bytes: &[u8]) -> Option<Vec<TileFeature>> {
    let b = &mut bytes;
    let n = read_uint(b)?;
    let mut features = Vec::with_capacity(n.min(1 << 16) as usize);
    for _ in 0..n {
        let props = read_uint(b)?;
        let mut properties = Vec::with_capacity(props.min(64) as usize);
        for _ in 0..props {
            let key = read_text(b)?;
            let value = match read_byte(b)? {
                0 => Value::Text(read_text(b)?),
                1 => {
                    let (head, rest) = b.split_first_chunk::<8>()?;
                    *b = rest;
                    Value::Number(f64::from_le_bytes(*head))
                }
                2 => Value::Int(read_sint(b)?),
                3 => Value::Bool(false),
                4 => Value::Bool(true),
                _ => return None,
            };
            properties.push((key, value));
        }
        let kind = read_byte(b)?;
        let count = read_uint(b)?;
        let mut parts = Vec::with_capacity(count.min(1 << 16) as usize);
        for _ in 0..count {
            let len = read_uint(b)?;
            let mut part = Vec::with_capacity(len.min(1 << 20) as usize);
            let mut last = (0i64, 0i64);
            for _ in 0..len {
                last = (last.0 + read_sint(b)?, last.1 + read_sint(b)?);
                part.push((i32::try_from(last.0).ok()?, i32::try_from(last.1).ok()?));
            }
            parts.push(part);
        }
        let geometry = match kind {
            0 => TileGeometry::Points(parts.into_iter().next().unwrap_or_default()),
            1 => TileGeometry::Lines(parts),
            2 => TileGeometry::Polygons(parts),
            _ => return None,
        };
        features.push(TileFeature {
            chart,
            properties,
            geometry,
        });
    }
    Some(features)
}

fn uint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn sint(out: &mut Vec<u8>, v: i64) {
    uint(out, ((v << 1) ^ (v >> 63)) as u64);
}

fn text(out: &mut Vec<u8>, s: &str) {
    uint(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn read_byte(b: &mut &[u8]) -> Option<u8> {
    let (&first, rest) = b.split_first()?;
    *b = rest;
    Some(first)
}

fn read_uint(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = read_byte(b)?;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn read_sint(b: &mut &[u8]) -> Option<i64> {
    let v = read_uint(b)?;
    Some((v >> 1) as i64 ^ -((v & 1) as i64))
}

fn read_text(b: &mut &[u8]) -> Option<String> {
    let len = usize::try_from(read_uint(b)?).ok()?;
    let (head, rest) = b.split_at_checked(len)?;
    *b = rest;
    String::from_utf8(head.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_survive_the_round_trip() {
        let features = vec![
            TileFeature {
                chart: 7,
                properties: vec![
                    ("name".into(), Value::Text("Lake Ontario".into())),
                    ("depth".into(), Value::Number(-2.5)),
                    ("cat".into(), Value::Int(-3)),
                    ("lit".into(), Value::Bool(true)),
                ],
                geometry: TileGeometry::Polygons(vec![vec![
                    (-64, -64),
                    (4160, 0),
                    (10, 4000),
                    (-64, -64),
                ]]),
            },
            TileFeature {
                chart: 7,
                properties: vec![],
                geometry: TileGeometry::Points(vec![(1, 2)]),
            },
            TileFeature {
                chart: 7,
                properties: vec![("x".into(), Value::Bool(false))],
                geometry: TileGeometry::Lines(vec![vec![(0, 0), (5, 5)], vec![(9, 9), (1, 1)]]),
            },
        ];
        assert_eq!(decode(7, &encode(&features)).unwrap(), features);
        // Damaged bytes: None, never a panic.
        let bytes = encode(&features);
        for cut in [1, 5, bytes.len() / 2, bytes.len() - 1] {
            assert!(decode(7, bytes.get(..cut).unwrap()).is_none());
        }
        assert!(decode(7, &[0xff; 12]).is_none());
    }
}
