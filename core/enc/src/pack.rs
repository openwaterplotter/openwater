//! Values as bytes, exactly: what a chart set keeps of each chart for its next update (update.rs),
//! and what its fingerprints are made of. Serde's formats don't fit both: JSON may change a number's
//! last digit, and a map comes out in another order each time.
//!
//! Whole numbers are varints (signed ones zigzagged), floats their 8 or 4 little-endian bytes, lists
//! a count and their items, maps sorted by key. The bytes come from a file that may be damaged, so
//! reading gives None, never a panic.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::RangeInclusive;

use crate::Pos;
use crate::tile::{Shape, Value};

pub trait Pack: Sized {
    fn put(&self, out: &mut Vec<u8>);
    fn take(from: &mut &[u8]) -> Option<Self>;
}

/// All of `bytes` as one value.
pub fn unpack<T: Pack>(mut bytes: &[u8]) -> Option<T> {
    let value = T::take(&mut bytes)?;
    bytes.is_empty().then_some(value)
}

/// A fingerprint of bytes. Another Rust version may make other ones: then charts are compiled again
/// that needn't be.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    use std::hash::Hasher;
    let mut h = std::hash::DefaultHasher::new();
    h.write(bytes);
    h.finish()
}

/// [`Pack`] for a struct, by its fields: one left out doesn't compile.
macro_rules! packed {
    ($t:ident { $($f:ident),* $(,)? }) => {
        impl crate::pack::Pack for $t {
            fn put(&self, out: &mut Vec<u8>) {
                let $t { $($f),* } = self;
                $(crate::pack::Pack::put($f, out);)*
            }

            fn take(from: &mut &[u8]) -> Option<Self> {
                $(let $f = crate::pack::Pack::take(from)?;)*
                Some($t { $($f),* })
            }
        }
    };
}
pub(crate) use packed;

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn take_varint(from: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = from.split_first()?;
        *from = rest;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

macro_rules! whole {
    ($($t:ty),*) => {$(
        impl Pack for $t {
            fn put(&self, out: &mut Vec<u8>) {
                put_varint(out, *self as u64);
            }

            fn take(from: &mut &[u8]) -> Option<Self> {
                take_varint(from)?.try_into().ok()
            }
        }
    )*};
}
whole!(u8, u32, u64, usize);

impl Pack for i64 {
    fn put(&self, out: &mut Vec<u8>) {
        put_varint(out, ((self << 1) ^ (self >> 63)) as u64);
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        let v = take_varint(from)?;
        Some((v >> 1) as i64 ^ -((v & 1) as i64))
    }
}

impl Pack for f64 {
    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        let (head, rest) = from.split_first_chunk::<8>()?;
        *from = rest;
        Some(f64::from_le_bytes(*head))
    }
}

impl Pack for f32 {
    fn put(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        let (head, rest) = from.split_first_chunk::<4>()?;
        *from = rest;
        Some(f32::from_le_bytes(*head))
    }
}

impl Pack for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        match u8::take(from)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Pack for String {
    fn put(&self, out: &mut Vec<u8>) {
        self.len().put(out);
        out.extend_from_slice(self.as_bytes());
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        let len = usize::take(from)?;
        let (head, rest) = from.split_at_checked(len)?;
        *from = rest;
        String::from_utf8(head.to_vec()).ok()
    }
}

impl<T: Pack> Pack for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.is_some().put(out);
        if let Some(v) = self {
            v.put(out);
        }
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        if bool::take(from)? {
            Some(Some(T::take(from)?))
        } else {
            Some(None)
        }
    }
}

impl<T: Pack> Pack for Vec<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.len().put(out);
        for v in self {
            v.put(out);
        }
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        let len = usize::take(from)?;
        // Each item has a byte at least: a damaged count can't ask for more memory than that.
        let mut out = Vec::with_capacity(len.min(from.len()));
        for _ in 0..len {
            out.push(T::take(from)?);
        }
        Some(out)
    }
}

impl<A: Pack, B: Pack> Pack for (A, B) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some((A::take(from)?, B::take(from)?))
    }
}

impl<K: Pack + Ord + Hash, V: Pack> Pack for HashMap<K, V> {
    fn put(&self, out: &mut Vec<u8>) {
        let mut sorted: Vec<(&K, &V)> = self.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        sorted.len().put(out);
        for (k, v) in sorted {
            k.put(out);
            v.put(out);
        }
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some(Vec::<(K, V)>::take(from)?.into_iter().collect())
    }
}

impl Pack for [f64; 4] {
    fn put(&self, out: &mut Vec<u8>) {
        for v in self {
            v.put(out);
        }
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some([
            f64::take(from)?,
            f64::take(from)?,
            f64::take(from)?,
            f64::take(from)?,
        ])
    }
}

impl Pack for RangeInclusive<u8> {
    fn put(&self, out: &mut Vec<u8>) {
        self.start().put(out);
        self.end().put(out);
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some(u8::take(from)?..=u8::take(from)?)
    }
}

impl Pack for Pos {
    fn put(&self, out: &mut Vec<u8>) {
        self.lon.put(out);
        self.lat.put(out);
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some(Pos {
            lon: f64::take(from)?,
            lat: f64::take(from)?,
        })
    }
}

impl Pack for Value {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Value::Text(s) => {
                out.push(0);
                s.put(out);
            }
            Value::Number(n) => {
                out.push(1);
                n.put(out);
            }
            Value::Int(i) => {
                out.push(2);
                i.put(out);
            }
            Value::Bool(b) => out.push(if *b { 4 } else { 3 }),
        }
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some(match u8::take(from)? {
            0 => Value::Text(String::take(from)?),
            1 => Value::Number(f64::take(from)?),
            2 => Value::Int(i64::take(from)?),
            3 => Value::Bool(false),
            4 => Value::Bool(true),
            _ => return None,
        })
    }
}

impl Pack for Shape {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Shape::Points(p) => {
                out.push(0);
                p.put(out);
            }
            Shape::Lines(l) => {
                out.push(1);
                l.put(out);
            }
            Shape::Area(r) => {
                out.push(2);
                r.put(out);
            }
        }
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        Some(match u8::take(from)? {
            0 => Shape::Points(Vec::take(from)?),
            1 => Shape::Lines(Vec::take(from)?),
            2 => Shape::Area(Vec::take(from)?),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Everything {
        small: u8,
        large: u64,
        signed: Vec<i64>,
        exact: Vec<f64>,
        name: Option<String>,
        map: HashMap<String, (f32, bool)>,
        zooms: RangeInclusive<u8>,
        values: Vec<(String, Value)>,
    }
    packed!(Everything {
        small,
        large,
        signed,
        exact,
        name,
        map,
        zooms,
        values,
    });

    fn everything() -> Everything {
        Everything {
            small: 255,
            large: u64::MAX,
            signed: vec![0, -1, i64::MIN, i64::MAX],
            exact: vec![0.1 + 0.2, f64::MIN_POSITIVE, f64::INFINITY, -0.0],
            name: Some("Île d'Orléans".to_string()),
            map: (0..50)
                .map(|i| (format!("k{i}"), (i as f32 / 3.0, i % 2 == 0)))
                .collect(),
            zooms: 3..=16,
            values: vec![
                ("a".to_string(), Value::Number(1.0 / 3.0)),
                ("b".to_string(), Value::Text(String::new())),
                ("c".to_string(), Value::Int(-7)),
                ("d".to_string(), Value::Bool(true)),
            ],
        }
    }

    #[test]
    fn comes_back_the_same_and_always_as_the_same_bytes() {
        let bytes = |e: &Everything| {
            let mut out = Vec::new();
            e.put(&mut out);
            out
        };
        let first = bytes(&everything());
        assert_eq!(unpack::<Everything>(&first), Some(everything()));
        // A new map each time, with its own order inside.
        assert!((0..20).all(|_| bytes(&everything()) == first));
    }

    #[test]
    fn damaged_bytes_give_nothing() {
        let mut bytes = Vec::new();
        everything().put(&mut bytes);
        for end in 0..bytes.len() {
            assert_eq!(unpack::<Everything>(&bytes[..end]), None, "cut at {end}");
        }
        // A list said to have 2^60 items.
        let mut many = Vec::new();
        (1u64 << 60).put(&mut many);
        assert_eq!(unpack::<Vec<f64>>(&many), None);
        for at in 0..bytes.len() {
            let mut wrong = bytes.clone();
            wrong[at] ^= 0xff;
            let _ = unpack::<Everything>(&wrong);
        }
    }
}
