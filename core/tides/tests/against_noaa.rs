//! Our predictions against NOAA's own for 2026: hourly heights for the first three days of each
//! month and the highs and lows of days 2-3, at a mixed-tide station (Seattle), a semidiurnal one
//! (Boston) and a diurnal one (Pensacola). The data (tests/data) is NOAA CO-OPS's, public domain.
//! `cargo run -p tides --release --example compare` checks a whole year the same way.

use std::fs;

use tides::noaa;

/// "2026-03-02 14:30" (GMT) to unix seconds.
fn when(t: &str) -> f64 {
    let n: Vec<i64> = t
        .split(['-', ' ', ':'])
        .map(|x| x.parse().expect("a number"))
        .collect();
    (units::calendar::days_from_civil(n[0], n[1] as u32, n[2] as u32) * 86_400
        + n[3] * 3600
        + n[4] * 60) as f64
}

fn load(id: &str) -> (tides::Station, serde_json::Value) {
    let read = |kind: &str| {
        fs::read_to_string(format!("tests/data/{id}.{kind}.json")).expect("a fixture file")
    };
    let station =
        noaa::station(&read("station"), &read("harcon"), &read("datums")).expect("a station");
    (station, serde_json::from_str(&read("noaa")).expect("json"))
}

/// (id, largest hourly error m, largest high/low time error minutes)
const STATIONS: [(&str, f64, f64); 3] = [
    ("9447130", 0.03, 8.0),
    ("8443970", 0.01, 2.0),
    ("8729840", 0.01, 16.0),
];

#[test]
fn hourly_heights_agree_with_noaa() {
    for (id, tolerance, _) in STATIONS {
        let (station, noaa) = load(id);
        let mut worst = 0.0f64;
        for p in noaa["hourly"].as_array().expect("hourly") {
            let (t, v) = (p[0].as_str().expect("time"), p[1].as_f64().expect("height"));
            worst = worst.max((station.height(when(t)) - v).abs());
        }
        assert!(worst < tolerance, "{id}: worst hourly error {worst:.3} m");
    }
}

#[test]
fn highs_and_lows_agree_with_noaa() {
    for (id, _, minutes) in STATIONS {
        let (station, noaa) = load(id);
        let entries = noaa["hilo"].as_array().expect("hilo");
        // Each month's days 1-4, where NOAA's list covers days 2-3.
        let mut months: Vec<String> = entries
            .iter()
            .map(|p| p[0].as_str().expect("time")[..7].to_string())
            .collect();
        months.dedup();
        let mut checked = 0;
        for month in months {
            let start = when(&format!("{month}-01 00:00"));
            let ours = station.extremes(start, start + 4.0 * 86_400.0);
            for p in entries
                .iter()
                .filter(|p| p[0].as_str().expect("time").starts_with(&month))
            {
                let (t, v, high) = (
                    when(p[0].as_str().expect("time")),
                    p[1].as_f64().expect("height"),
                    p[2].as_str() == Some("H"),
                );
                let near = ours
                    .iter()
                    .find(|o| o.high == high && (o.unix - t).abs() < 90.0 * 60.0)
                    .unwrap_or_else(|| {
                        panic!(
                            "{id}: no {} near {}",
                            if high { "high" } else { "low" },
                            p[0]
                        )
                    });
                assert!(
                    (near.unix - t).abs() / 60.0 <= minutes,
                    "{id}: {} is {:.1} min off",
                    p[0],
                    (near.unix - t) / 60.0
                );
                assert!(
                    (near.height_m - v).abs() < 0.03,
                    "{id}: {} is {:.3} m off",
                    p[0],
                    near.height_m - v
                );
                checked += 1;
            }
        }
        assert!(checked > 40, "{id}: only {checked} highs and lows compared");
    }
}

#[test]
fn the_nodal_convention_is_noaas_and_close_to_the_instantaneous_one() {
    let (station, _) = load("9447130");
    let t = when("2026-01-23 20:00");
    // Fixed for mid-year, as NOAA's tables; the instantaneous values differ by a few cm.
    assert!((station.height(t) - station.height_instant(t)).abs() < 0.08);
    // Mid-year of 2026 is July 2, 12:00 UTC (a 365-day year).
    assert_eq!(tides::astro::mid_year(t), when("2026-07-02 12:00"));
    // A leap year has 366 days: its middle is July 2, 00:00.
    assert_eq!(
        tides::astro::mid_year(when("2024-12-31 23:59")),
        when("2024-07-02 00:00")
    );
    // Any time at all comes back at once.
    for t in [f64::NAN, f64::INFINITY, -1e300, 1e300] {
        assert!(tides::astro::mid_year(t).is_finite());
    }
}

#[test]
fn a_flat_file_or_junk_is_an_error_not_a_panic() {
    let ok = |kind: &str| {
        fs::read_to_string(format!("tests/data/9447130.{kind}.json")).expect("a fixture")
    };
    let (s, h, d) = (ok("station"), ok("harcon"), ok("datums"));
    assert!(noaa::station("", &h, &d).is_err());
    assert!(noaa::station(&s, "{}", &d).is_err());
    assert!(noaa::station(&s, &h, "[]").is_err());
    assert!(noaa::station(r#"{"stations":[]}"#, &h, &d).is_err());
    // No MLLW datum.
    assert!(noaa::station(&s, &h, r#"{"units":"meters","datums":[]}"#).is_err());
    // Units we don't know.
    assert!(noaa::station(&s, r#"{"units":"furlongs","HarmonicConstituents":[]}"#, &d).is_err());
    // A constituent we don't know is skipped and named, not fatal.
    let extra = r#"{"units":"meters","HarmonicConstituents":[{"name":"ZZ9","amplitude":1.0,"phase_GMT":0.0},{"name":"M2","amplitude":1.0,"phase_GMT":0.0}]}"#;
    let st = noaa::station(&s, extra, &d).expect("a station");
    assert_eq!(
        (st.tide.constituents.len(), st.skipped.as_slice()),
        (1, ["ZZ9".to_string()].as_slice())
    );
    // Feet are converted.
    let feet = r#"{"units":"feet","HarmonicConstituents":[{"name":"M2","amplitude":10.0,"phase_GMT":0.0}]}"#;
    let st = noaa::station(&s, feet, &d).expect("a station");
    assert!((st.tide.constituents[0].amplitude - 3.048).abs() < 1e-3);
}

// ---- Subordinate stations: Poulsbo (WA, heights by ratio, from Seattle) and Castleton (NY,
// heights by a fixed amount in feet, from Albany), against NOAA's highs and lows of days 2-3.

fn read(id: &str, kind: &str) -> String {
    fs::read_to_string(format!("tests/data/{id}.{kind}.json")).expect("a fixture file")
}

fn reference(id: &str) -> tides::Station {
    noaa::station(
        &read(id, "station"),
        &read(id, "harcon"),
        &read(id, "datums"),
    )
    .expect("a station")
}

fn subordinate(id: &str) -> tides::subordinate::Subordinate {
    noaa::subordinate(&read(id, "station"), &read(id, "offsets")).expect("a subordinate station")
}

#[test]
fn subordinate_highs_and_lows_agree_with_noaa() {
    for (sub_id, ref_id) in [("9445719", "9447130"), ("8518989", "8518995")] {
        let (sub, reference) = (subordinate(sub_id), reference(ref_id));
        assert_eq!(sub.reference_id, ref_id);
        let noaa: serde_json::Value = serde_json::from_str(&read(sub_id, "noaa")).expect("json");
        let mut checked = 0;
        for p in noaa["hilo"].as_array().expect("hilo") {
            let (t, v, high) = (
                when(p[0].as_str().expect("time")),
                p[1].as_f64().expect("height"),
                p[2].as_str() == Some("H"),
            );
            let ours = sub.extremes(&reference, t - 3.0 * 3600.0, t + 3.0 * 3600.0);
            let near = ours
                .iter()
                .find(|o| o.high == high)
                .unwrap_or_else(|| panic!("{sub_id}: no turning point near {}", p[0]));
            assert!(
                (near.unix - t).abs() <= 3.0 * 60.0,
                "{sub_id}: {} is {:.1} min off",
                p[0],
                (near.unix - t) / 60.0
            );
            assert!(
                (near.height_m - v).abs() < 0.03,
                "{sub_id}: {} is {:.3} m off",
                p[0],
                near.height_m - v
            );
            checked += 1;
        }
        assert!(checked > 80, "{sub_id}: only {checked} compared");
    }
}

#[test]
fn between_a_subordinate_high_and_low_the_height_follows_a_half_cosine() {
    let (sub, reference) = (subordinate("9445719"), reference("9447130"));
    let day = when("2026-03-02 00:00");
    let turns = sub.extremes(&reference, day, day + 86_400.0);
    let (a, b) = (turns[0], turns[1]);
    let at = |t: f64| sub.height(&reference, t).expect("a height");
    assert!((at(a.unix) - a.height_m).abs() < 1e-3);
    assert!((at((a.unix + b.unix) / 2.0) - (a.height_m + b.height_m) / 2.0).abs() < 1e-3);
    // Never outside the two turning points.
    let (lo, hi) = (a.height_m.min(b.height_m), a.height_m.max(b.height_m));
    for i in 0..=20 {
        let h = at(a.unix + (b.unix - a.unix) * f64::from(i) / 20.0);
        assert!(h >= lo - 1e-3 && h <= hi + 1e-3);
    }
}

#[test]
fn a_reference_station_or_junk_is_not_a_subordinate() {
    let st = read("9445719", "station");
    let ok = read("9445719", "offsets");
    assert!(noaa::subordinate(&st, &ok).is_ok());
    assert!(noaa::subordinate(&st, "").is_err());
    assert!(noaa::subordinate("{}", &ok).is_err());
    // A reference station's offsets file says type R with nothing else.
    let reference_file = r#"{"refStationId":"","type":"R","heightOffsetHighTide":null,"heightOffsetLowTide":null,"timeOffsetHighTide":null,"timeOffsetLowTide":null,"heightAdjustedType":""}"#;
    assert!(noaa::subordinate(&st, reference_file).is_err());
    // A missing offset, or a height rule we don't know.
    let missing = ok.replace("\"timeOffsetLowTide\": 12", "\"timeOffsetLowTide\": null");
    assert!(noaa::subordinate(&st, &missing).is_err());
    let odd = ok.replace("\"R\"", "\"Z\"");
    assert!(noaa::subordinate(&st, &odd).is_err());
}
