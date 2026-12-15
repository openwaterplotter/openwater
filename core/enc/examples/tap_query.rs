//! What a tap finds in a compiled chart set: tap_query <set.mbtiles> <lat> <lon> <zoom> <radius_m>
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [path, lat, lon, zoom, radius] = a.as_slice() else {
        eprintln!("usage: tap_query <set.mbtiles> <lat> <lon> <zoom> <radius_m>");
        std::process::exit(2);
    };
    let at = enc::Pos {
        lat: lat.parse().unwrap_or(0.0),
        lon: lon.parse().unwrap_or(0.0),
    };
    let found = enc::objects::query(
        std::path::Path::new(path),
        at,
        zoom.parse().unwrap_or(14.0),
        radius.parse().unwrap_or(20.0),
    );
    match found {
        Ok(found) => {
            for f in found {
                println!(
                    "{:<8} {:<6} {:>6.1} m  1:{:<7} {:?}",
                    f.class,
                    f.layer.name(),
                    f.distance_m,
                    f.chart.scale,
                    f.shape
                );
            }
        }
        Err(e) => eprintln!("{e}"),
    }
}
