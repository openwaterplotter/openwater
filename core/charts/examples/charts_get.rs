//! Get the charts for an area, end to end, the way the app's chart manager will:
//!
//!   cargo run --release -p charts --example charts_get -- <charts dir> [lat lon] [size nm]
//!
//! Downloads NOAA's catalogue, lists the charts for the area with their status, then
//! downloads and installs the missing and out-of-date ones.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use charts::{Area, Pos, Status, Store, band_name, catalogue, chartset, download, install};

const CATALOGUE_URL: &str = "https://charts.noaa.gov/ENCs/ENCProdCat.xml";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(args.first().map(String::as_str).unwrap_or("charts"));
    let lat: f64 = args
        .get(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(47.684_25);
    let lon: f64 = args
        .get(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(-122.410_02);
    let size: f64 = args
        .get(3)
        .and_then(|s| s.parse().ok())
        .unwrap_or(charts::area::DEFAULT_SIZE_NM);
    std::fs::create_dir_all(dir.join("downloads"))?;

    let agent = download::agent();
    let cancel = AtomicBool::new(false);
    let t = Instant::now();
    let cat_path = dir.join("ENCProdCat.xml");
    download::download(
        &agent,
        CATALOGUE_URL,
        &cat_path,
        None,
        &cancel,
        &mut |_, _| {},
    )?;
    let catalogue = catalogue::parse_noaa(&download::read_to_string(&cat_path)?)?;
    println!(
        "catalogue: {} cells in {:.1?}",
        catalogue.len(),
        t.elapsed()
    );

    let store = Store::open(&dir.join("charts.db"))?;
    let area = Area::around(Pos { lon, lat }, size);
    let list = charts::charts_for_area(&catalogue, &store.all()?, &area);
    let mut band = 0;
    for c in &list {
        if c.cell.band != band {
            band = c.cell.band;
            println!("  {}", band_name(band));
        }
        println!(
            "    {:<9} {:<45} {:>6} KB  {:?}",
            c.cell.name,
            c.cell.title,
            c.cell.zip_size / 1024,
            c.status
        );
    }

    let wanted: Vec<_> = list
        .iter()
        .filter(|c| matches!(c.status, Status::NotInstalled | Status::UpdateAvailable))
        .collect();
    let total: u64 = wanted.iter().map(|c| c.cell.zip_size).sum();
    println!("getting {} charts, {} KB ...", wanted.len(), total / 1024);
    let (mut dl_time, mut install_time) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
    for c in wanted {
        let zip = dir.join("downloads").join(format!("{}.zip", c.cell.name));
        let t = Instant::now();
        download::download(
            &agent,
            &c.cell.zip_url,
            &zip,
            Some(c.cell.zip_size),
            &cancel,
            &mut |_, _| {},
        )?;
        dl_time += t.elapsed();
        let t = Instant::now();
        let installed = install::install_zip(&zip, c.cell.source, &c.cell.name, &dir)?;
        install_time += t.elapsed();
        store.put(&installed)?;
        std::fs::remove_file(&zip)?;
    }
    println!("downloads {dl_time:.1?}, installs (unzip, check with updates) {install_time:.1?}");
    let t = Instant::now();
    let set = chartset::rebuild(&dir, &store.all()?, &|_| true)?;
    println!(
        "chart set: {} cells -> {} tiles, {} MB, built in {:.1?}",
        set.cells,
        set.tiles,
        set.size / 1_000_000,
        t.elapsed()
    );
    let after = charts::charts_for_area(&catalogue, &store.all()?, &area);
    let up_to_date = after
        .iter()
        .filter(|c| c.status == Status::UpToDate)
        .count();
    let size: u64 = store.all()?.iter().map(|c| c.size).sum();
    println!(
        "{up_to_date} of {} charts up to date; charts use {} MB",
        after.len(),
        size / 1_000_000
    );
    Ok(())
}
