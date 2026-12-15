//! Print one line per feature of the S2 classes, for comparing our reader with GDAL:
//!
//!   cargo run -p enc --example enc_summary -- testdata/enc/US5SEAGK/US5SEAGK.000
//!
//! Format (tab-separated): class, geometry kind, part sizes, first coordinate (7 decimals),
//! attributes as KEY=value.

use enc::{Geometry, Pos};

fn main() -> Result<(), enc::Error> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "testdata/enc/US5SEAGK/US5SEAGK.000".into());
    // --base: ignore update files (to compare with GDAL's UPDATES=NO).
    let base_only = std::env::args().any(|a| a == "--base");
    let cell = if base_only {
        enc::read_base_file(&path)?
    } else {
        enc::read_file(&path)?
    };
    eprintln!(
        "{} edition {} update {}",
        cell.id.name, cell.id.edition, cell.id.update
    );
    let fmt = |p: &Pos| format!("{:.7},{:.7}", p.lon, p.lat);
    for f in &cell.features {
        let Some(class) = f.class else { continue };
        let (kind, parts, first) = match &f.geometry {
            Geometry::None => ("none", String::new(), String::new()),
            Geometry::Point(p) => ("point", "1".into(), fmt(p)),
            Geometry::Soundings(s) => (
                "soundings",
                s.len().to_string(),
                s.first().map(|(p, _)| fmt(p)).unwrap_or_default(),
            ),
            Geometry::Lines(l) => (
                "lines",
                l.iter()
                    .map(|x| x.len().to_string())
                    .collect::<Vec<_>>()
                    .join("+"),
                l.first()
                    .and_then(|x| x.first())
                    .map(fmt)
                    .unwrap_or_default(),
            ),
            Geometry::Area(r) => (
                "area",
                r.iter()
                    .map(|x| x.len().to_string())
                    .collect::<Vec<_>>()
                    .join("+"),
                r.first()
                    .and_then(|x| x.first())
                    .map(fmt)
                    .unwrap_or_default(),
            ),
        };
        let attrs: Vec<String> = f.attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!("{class}\t{kind}\t{parts}\t{first}\t{}", attrs.join(";"));
    }
    Ok(())
}
