//! Compile one S-57 cell (with any update files next to it) into an MBTiles file of
//! vector tiles, plus its MapLibre style (<out>.style.json):
//!
//!   cargo run --release -p enc --example enc_to_mbtiles -- <cell.000> <out.mbtiles>
//!
//! The chart manager does the same when it installs a cell (enc::compile).

use std::path::PathBuf;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(cell_path), Some(out)) = (args.next(), args.next()) else {
        eprintln!("usage: enc_to_mbtiles <cell.000> <out.mbtiles>");
        std::process::exit(2);
    };
    let started = Instant::now();
    let cell = enc::read_file(&cell_path)?;
    let name = PathBuf::from(&cell_path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let done = enc::compile::compile(&cell, &name, &PathBuf::from(&out))?;
    println!(
        "{name} edition {} update {}: {} features -> {} tiles ({} KB) in {:.2?}; contours {:?}",
        cell.id.edition,
        cell.id.update,
        cell.features.len(),
        done.tiles,
        done.tile_bytes / 1024,
        started.elapsed(),
        done.contours
    );
    Ok(())
}
