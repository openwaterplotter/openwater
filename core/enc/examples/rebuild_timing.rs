//! Time compiling every installed cell: rebuild_timing <cells dir> <out.mbtiles>
// The allocator the app uses (chartcore-ffi): the numbers match what the app does.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::time::Instant;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut a = std::env::args().skip(1);
    let (dir, out) = (a.next().unwrap(), a.next().unwrap());
    let mut paths: Vec<_> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .map(|e| {
            e.path()
                .join(format!("{}.000", e.file_name().to_string_lossy()))
        })
        .filter(|p| p.exists())
        .collect();
    paths.sort();
    let load = |i: usize| enc::read_file(&paths[i]);
    let t = Instant::now();
    let last = std::sync::Mutex::new((0usize, Instant::now()));
    let progress = |p: enc::compile::Progress| {
        let mut l = last.lock().unwrap();
        if p.done != l.0 && (p.done.is_multiple_of(20) || p.done == p.total) {
            eprintln!(
                "{:>3}/{} at {:.1?} (+{:.1?})",
                p.done,
                p.total,
                t.elapsed(),
                l.1.elapsed()
            );
            *l = (p.done, Instant::now());
        }
        true
    };
    let c = enc::compile::compile_with(
        paths.len(),
        &load,
        "t",
        std::path::Path::new(&out),
        &progress,
    )?;
    eprintln!("{} tiles in {:.1?}", c.tiles, t.elapsed());
    Ok(())
}
