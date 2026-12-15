//! The station bundle made by tools/tides/build-bundle.py: every NOAA station, and the same
//! predictions through it as from the stations' own files (tests/against_noaa.rs).

use std::fs;

use tides::bundle::{Bundle, Kind};

fn bundle() -> Bundle {
    let text = fs::read_to_string("data/stations.json").expect("the bundle");
    Bundle::parse(&text).expect("a bundle")
}

fn when(t: &str) -> f64 {
    let n: Vec<i64> = t
        .split(['-', ' ', ':'])
        .map(|x| x.parse().expect("a number"))
        .collect();
    (units::calendar::days_from_civil(n[0], n[1] as u32, n[2] as u32) * 86_400
        + n[3] * 3600
        + n[4] * 60) as f64
}

fn noaa(id: &str) -> serde_json::Value {
    let text = fs::read_to_string(format!("tests/data/{id}.noaa.json")).expect("a fixture");
    serde_json::from_str(&text).expect("json")
}

#[test]
fn the_bundle_has_the_noaa_stations() {
    let b = bundle();
    let (mut reference, mut subordinate) = (0, 0);
    for e in b.iter() {
        match e.kind {
            Kind::Reference(_) => reference += 1,
            Kind::Subordinate(_) => subordinate += 1,
        }
    }
    // NOAA lists 1,260 and 2,242 (2026-11); a few may lack data.
    assert!(reference > 1200, "{reference} reference stations");
    assert!(subordinate > 2100, "{subordinate} subordinate stations");
    assert_eq!(b.dropped, 0);
    // No constituent was left out as unknown.
    for e in b.iter() {
        if let Kind::Reference(s) = &e.kind {
            assert!(s.skipped.is_empty(), "{}: {:?}", s.id, s.skipped);
        }
    }
}

#[test]
fn the_nearest_stations_to_a_place() {
    let b = bundle();
    // Elliott Bay, off Seattle's waterfront.
    let near = b.nearest(47.605, -122.34, 50_000.0, 5);
    assert_eq!(near.len(), 5);
    assert_eq!(near[0].entry.id(), "9447130");
    assert!(near[0].distance_m < 2_000.0, "{} m", near[0].distance_m);
    assert!(near.windows(2).all(|w| w[0].distance_m <= w[1].distance_m));
    // Next to Poulsbo's station, that one comes first, and it is a subordinate station.
    let p = b.get("9445719").expect("Poulsbo");
    let near = b.nearest(p.lat(), p.lon(), 20_000.0, 3);
    assert_eq!(near[0].entry.id(), "9445719");
    assert!(matches!(near[0].entry.kind, Kind::Subordinate(_)));
    // Mid-ocean, nothing is near.
    assert!(b.nearest(0.0, -30.0, 100_000.0, 5).is_empty());
}

#[test]
fn predictions_through_the_bundle_agree_with_noaa() {
    let b = bundle();
    // A reference station's hourly heights.
    let seattle = noaa("9447130");
    let mut worst = 0.0f64;
    for p in seattle["hourly"].as_array().expect("hourly") {
        let h = b
            .height("9447130", when(p[0].as_str().expect("time")))
            .expect("a height");
        worst = worst.max((h - p[1].as_f64().expect("height")).abs());
    }
    assert!(worst < 0.03, "worst hourly error {worst:.3} m");
    // A subordinate station's highs and lows.
    let poulsbo = noaa("9445719");
    for p in poulsbo["hilo"].as_array().expect("hilo") {
        let t = when(p[0].as_str().expect("time"));
        let high = p[2].as_str() == Some("H");
        let turns = b
            .extremes("9445719", t - 3.0 * 3600.0, t + 3.0 * 3600.0)
            .expect("extremes");
        let near = turns
            .iter()
            .find(|e| e.high == high)
            .expect("a turning point");
        assert!((near.unix - t).abs() <= 3.0 * 60.0);
        assert!((near.height_m - p[1].as_f64().expect("height")).abs() < 0.03);
    }
    assert!(b.height("nope", 0.0).is_none());
}

/// The nodal corrections change at the New Year (see `Station::height`). That small step in the
/// height must not read as a high or low: such a false turn lands exactly on the step, where a real
/// one has about one chance in a million of being, over all these station-years.
#[test]
fn the_new_year_makes_no_false_highs_or_lows() {
    let b = bundle();
    for year in 2026..=2031 {
        let jan1 = when(&format!("{year}-01-01 00:00"));
        for e in b.iter() {
            let turns = b
                .extremes(e.id(), jan1 - 6.0 * 3600.0, jan1 + 6.0 * 3600.0)
                .expect("extremes");
            if let Kind::Reference(_) = e.kind {
                for t in &turns {
                    assert!(
                        (t.unix - jan1).abs() > 0.01,
                        "{} {year}: a false turn at the step",
                        e.id()
                    );
                }
            }
            // Highs and lows take turns.
            assert!(
                turns.windows(2).all(|w| w[0].high != w[1].high) || e.is_subordinate(),
                "{} {year}: {turns:?}",
                e.id()
            );
        }
    }
}

#[test]
fn many_heights_are_the_same_as_one_at_a_time() {
    let b = bundle();
    let start = when("2026-06-01 00:00");
    let times: Vec<f64> = (0..96).map(|i| start + f64::from(i) * 900.0).collect();
    for id in ["9447130", "9445719"] {
        let many = b.heights(id, &times).expect("a known station");
        assert_eq!(many.len(), times.len());
        for (t, h) in times.iter().zip(&many) {
            let one = b.height(id, *t).expect("a height");
            assert!((h.expect("a height") - one).abs() < 1e-3, "{id} at {t}");
        }
    }
    assert!(b.heights("nope", &times).is_none());
}

#[test]
fn absurd_offsets_are_an_error_not_a_long_wait() {
    let far = r#"{"version":1,"constituents":["M2"],"harmonic":[{"id":"1","name":"x","state":"","lat":1,"lon":1,"msl":0.5,"c":[[0,1.0,0.0]]}],"subordinate":[{"id":"2","name":"y","state":"","lat":1,"lon":1,"ref":"1","rule":"R","hh":1,"hl":1,"th":1e12,"tl":0}]}"#;
    assert!(Bundle::parse(far).is_err());
}

#[test]
fn junk_is_an_error_not_a_panic() {
    assert!(Bundle::parse("").is_err());
    assert!(Bundle::parse("{}").is_err());
    let wrong_version = r#"{"version":2,"constituents":[],"harmonic":[],"subordinate":[]}"#;
    assert!(Bundle::parse(wrong_version).is_err());
    // A constituent index that isn't in the list.
    let bad_index = r#"{"version":1,"constituents":["M2"],"harmonic":[{"id":"1","name":"x","state":"","lat":1,"lon":1,"msl":0.5,"c":[[3,1.0,0.0]]}],"subordinate":[]}"#;
    assert!(Bundle::parse(bad_index).is_err());
    // A subordinate station whose reference isn't there is left out, and counted.
    let orphan = r#"{"version":1,"constituents":[],"harmonic":[],"subordinate":[{"id":"2","name":"y","state":"","lat":1,"lon":1,"ref":"9","rule":"R","hh":1,"hl":1,"th":0,"tl":0}]}"#;
    let b = Bundle::parse(orphan).expect("a bundle");
    assert_eq!((b.len(), b.dropped), (0, 1));
    // A second station with an id already used is left out too: the first keeps its place.
    let twice = r#"{"version":1,"constituents":["M2"],"harmonic":[{"id":"1","name":"first","state":"","lat":1,"lon":1,"msl":0.5,"c":[[0,1.0,0.0]]},{"id":"1","name":"again","state":"","lat":2,"lon":2,"msl":0.5,"c":[]}],"subordinate":[{"id":"1","name":"sub","state":"","lat":1,"lon":1,"ref":"1","rule":"R","hh":1,"hl":1,"th":0,"tl":0}]}"#;
    let b = Bundle::parse(twice).expect("a bundle");
    assert_eq!((b.len(), b.dropped), (1, 2));
    assert_eq!(b.get("1").map(|e| e.name()), Some("first"));
}

#[test]
fn the_built_in_bundle_says_when_it_was_downloaded() {
    let date = tides::bundle::builtin_generated().expect("a date");
    // "2026-11-01"
    assert!(date.len() == 10 && date.starts_with("20"), "{date}");
    let b = Bundle::builtin().expect("the built-in bundle");
    assert!(b.len() > 3400);
}

#[test]
fn levels_of_both_kinds_of_station() {
    let bundle = tides::bundle::Bundle::builtin().unwrap();
    // NOAA's datums for Seattle: MHW 5.618, MHHW 5.882, MSL 4.443, MLLW 2.419 m.
    let seattle = bundle.levels("9447130").unwrap();
    assert!((seattle.mhw.unwrap() - 3.199).abs() < 1e-3);
    assert!((seattle.mhhw.unwrap() - 3.463).abs() < 1e-3);
    assert!((seattle.msl - 2.024).abs() < 1e-3);
    // A subordinate station: its reference's level, moved as its highs are.
    let (id, ratio) = bundle
        .iter()
        .find_map(|e| match &e.kind {
            tides::bundle::Kind::Subordinate(s)
                if s.reference_id == "9447130"
                    && s.rule == tides::subordinate::HeightRule::Ratio =>
            {
                Some((s.id.clone(), s.high.height))
            }
            _ => None,
        })
        .unwrap();
    let there = bundle.levels(&id).unwrap();
    assert!((there.mhw.unwrap() - 3.199 * ratio).abs() < 1e-3);
    assert!(bundle.levels("no such station").is_none());
}
