//! Compares our predictions with NOAA's own (a year of hourly values, GMT, MLLW, metric).
//!   cargo run -p tides --release --example compare -- <dir> <station id>...
//! <dir> holds station-<id>.json, harcon-<id>.json, datums-<id>.json and pred-<id>.json.
use std::fs;

fn parse_time(t: &str) -> f64 {
    let n: Vec<i64> = t
        .split(['-', ' ', ':'])
        .map(|x| x.parse().unwrap())
        .collect();
    (units::calendar::days_from_civil(n[0], n[1] as u32, n[2] as u32) * 86_400
        + n[3] * 3600
        + n[4] * 60) as f64
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = &args[1];
    for id in &args[2..] {
        let read = |kind: &str| fs::read_to_string(format!("{dir}/{kind}-{id}.json")).unwrap();
        let st = tides::noaa::station(&read("station"), &read("harcon"), &read("datums")).unwrap();
        let pred: serde_json::Value = serde_json::from_str(&read("pred")).unwrap();
        let mut worst = (0.0f64, String::new());
        let (mut sum, mut sumsq, mut n) = (0.0, 0.0, 0.0);
        for p in pred["predictions"].as_array().unwrap() {
            let t = p["t"].as_str().unwrap();
            let v: f64 = p["v"].as_str().unwrap().parse().unwrap();
            let e = (if std::env::var("INSTANT").is_ok() {
                st.height_instant(parse_time(t))
            } else {
                st.height(parse_time(t))
            }) - v;
            if e.abs() > worst.0 {
                worst = (e.abs(), t.to_string());
            }
            sum += e;
            sumsq += e * e;
            n += 1.0;
        }
        println!(
            "{} {}: n={} bias={:+.3} m rms={:.3} m worst={:.3} m at {} ({} constituents, {} skipped)",
            id,
            st.name,
            n,
            sum / n,
            (sumsq / n).sqrt(),
            worst.0,
            worst.1,
            st.tide.constituents.len(),
            st.skipped.len()
        );
        if let Ok(text) = fs::read_to_string(format!("{dir}/hilo-{id}.json")) {
            let hilo: serde_json::Value = serde_json::from_str(&text).unwrap();
            let theirs: Vec<(f64, f64, bool)> = hilo["predictions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (
                        parse_time(p["t"].as_str().unwrap()),
                        p["v"].as_str().unwrap().parse().unwrap(),
                        p["type"].as_str().unwrap() == "H",
                    )
                })
                .collect();
            let from = theirs.first().unwrap().0 - 3600.0;
            let to = theirs.last().unwrap().0 + 3600.0;
            let ours = st.extremes(from, to);
            let (mut matched, mut missed, mut worst_min, mut worst_h) = (0, 0, 0.0f64, 0.0f64);
            let mut sum_min = 0.0;
            for &(t, v, high) in &theirs {
                match ours
                    .iter()
                    .find(|o| o.high == high && (o.unix - t).abs() < 5400.0)
                {
                    Some(o) => {
                        matched += 1;
                        let dm = (o.unix - t) / 60.0;
                        sum_min += dm.abs();
                        worst_min = worst_min.max(dm.abs());
                        worst_h = worst_h.max((o.height_m - v).abs());
                    }
                    None => missed += 1,
                }
            }
            let extra = ours.len() as i64 - matched;
            println!(
                "   highs/lows: NOAA {} ours {} matched {} missed {} extra {}; time: mean {:.1} min, worst {:.1} min; height worst {:.3} m",
                theirs.len(),
                ours.len(),
                matched,
                missed,
                extra,
                sum_min / matched.max(1) as f64,
                worst_min,
                worst_h
            );
        }
    }
}
