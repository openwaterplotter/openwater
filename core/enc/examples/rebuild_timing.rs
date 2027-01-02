//! Time compiling every installed cell, or updating a chart set to them, and check the result
//! against another one:
//!
//! rebuild_timing <cells dir> <out.mbtiles> [--from <old.mbtiles>] [--same-as <other.mbtiles>]
//!                [--base <names>] [--without <names>]
//!
//! `--base`: these cells (names with commas between) without their updates, as they were before a
//! chart update; `--without`: leave these out; `--before-numbers 1`: the other set is from before
//! charts had numbers (FORMAT 74 and earlier).
// The allocator the app uses (chartcore-ffi): the numbers match what the app does.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[path = "../tests/same/mod.rs"]
mod same;

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use enc::update::Version;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut a = std::env::args().skip(1);
    let (dir, out) = (a.next().unwrap(), a.next().unwrap());
    let mut options = HashMap::new();
    while let Some(key) = a.next() {
        options.insert(key, a.next().unwrap());
    }
    let list = |key: &str| -> Vec<&str> {
        let names = options.get(key).map_or("", String::as_str);
        names.split(',').collect()
    };
    let (base, without) = (list("--base"), list("--without"));
    let mut names: Vec<String> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !without.contains(&name.as_str()))
        .collect();
    names.sort();
    let path = |name: &str| Path::new(&dir).join(name).join(format!("{name}.000"));
    names.retain(|name| path(name).exists());
    let is_base = |name: &str| base.contains(&name);
    let load = |i: usize| {
        if is_base(&names[i]) {
            enc::read_base_file(path(&names[i]))
        } else {
            enc::read_file(path(&names[i]))
        }
    };
    let versions: Vec<Version> = names
        .iter()
        .map(|name| {
            // The chart and its updates: another number of them is another version.
            let files = std::fs::read_dir(Path::new(&dir).join(name)).map_or(0, Iterator::count);
            Version {
                name: name.clone(),
                version: if is_base(name) { 1 } else { files }.to_string(),
            }
        })
        .collect();
    let t = Instant::now();
    let last = std::sync::Mutex::new(0usize);
    let progress = |p: enc::compile::Progress| {
        // Each of the three thirds' start and end.
        let third = p.done * 3 / p.total.max(1);
        let mut l = last.lock().unwrap();
        if third != *l {
            eprintln!("{}/{} at {:.1?}", p.done, p.total, t.elapsed());
            *l = third;
        }
        true
    };
    let out = Path::new(&out);
    let old = options.get("--from").map(Path::new);
    let c = enc::compile::update(&versions, &load, old, "t", out, &progress)?;
    eprintln!(
        "{} charts, {} tiles in {:.1?}; made again: {}; {:.1} MB",
        names.len(),
        c.tiles,
        t.elapsed(),
        c.updated.map_or("all".into(), |n| n.to_string()),
        std::fs::metadata(out)?.len() as f64 / 1e6
    );
    if let Some(other) = options.get("--same-as").map(Path::new) {
        let numbered = !options.contains_key("--before-numbers");
        match same::difference(out, other, numbered) {
            None => eprintln!("the same as {}", other.display()),
            Some(d) => panic!("not the same: {d}"),
        }
    }
    Ok(())
}
