//! A suggested route (FR-NAV-015) through an installed chart set, timed: what the app does,
//! for trying places and settings by hand.
//!
//! cargo run --release -p enc --example route_plan -- <chartset.mbtiles> <lat,lon> <lat,lon>
//!     [safety depth m] [mast height m] [margin m]

use std::time::Instant;

use enc::Pos;
use enc::plan::{self, Settings};

fn place(arg: Option<&String>) -> Option<Pos> {
    let (lat, lon) = arg?.split_once(',')?;
    Some(Pos {
        lat: lat.trim().parse().ok()?,
        lon: lon.trim().parse().ok()?,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(path), Some(from), Some(to)) = (args.get(1), place(args.get(2)), place(args.get(3)))
    else {
        eprintln!(
            "usage: route_plan <chartset.mbtiles> <lat,lon> <lat,lon> [depth] [mast] [margin]"
        );
        return;
    };
    let number =
        |i: usize, default: f64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
    let settings = Settings {
        safety_depth: number(4, 3.0),
        mast_height: number(5, 15.0),
        margin_m: number(6, 30.0),
        avoid_lanes: true,
    };
    let t = Instant::now();
    let result = plan::suggest(
        |b| enc::objects::in_box_layers(path.as_ref(), b, &plan::LAYERS),
        from,
        to,
        settings,
    );
    println!("read and planned in {:.2?}", t.elapsed());
    match result {
        Ok((mut p, objects)) => {
            let plain = objects;
            let t = Instant::now();
            plan::check(&plain, &p.points, settings, &mut p.notes);
            println!("checked in {:.2?}; cells of {:.0} m", t.elapsed(), p.cell_m);
            for (i, q) in p.points.iter().enumerate() {
                println!("{:2}  {:.5},{:.5}", i + 1, q.lat, q.lon);
            }
            for n in &p.notes {
                println!(
                    "leg {} to {}: {} at {:.0} m ({:.5},{:.5})",
                    n.leg + 1,
                    n.leg + 2,
                    n.kind,
                    n.distance_m,
                    n.lat,
                    n.lon
                );
            }
        }
        Err(e) => println!("no route: {e:?}"),
    }
    if let Some(bounds) = plan::bounds(from, to)
        && let Ok(d) = enc::objects::datums_in_box(path.as_ref(), bounds)
    {
        let words = |codes: &[u8], f: fn(u8) -> String| -> Vec<String> {
            codes.iter().map(|&c| f(c)).collect()
        };
        println!(
            "depths at {:?}; clearances at {:?}",
            words(&d.depths, enc::datum::named),
            words(&d.heights, enc::datum::named)
        );
    }
}
