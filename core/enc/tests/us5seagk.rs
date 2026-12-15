//! Reading a real NOAA cell, US5SEAGK (Seattle and Vicinity, 1:12,000, base edition).
//!
//! The expected numbers come from GDAL 3.10.3, the independent oracle ADR-0003 calls for:
//! `OGR_S57_OPTIONS=UPDATES=NO,SPLIT_MULTIPOINT=OFF ogr2ogr ...` (GDAL applies updates only
//! with UPDATES=APPLY, so this reads the base edition), compared per feature
//! (class, geometry, vertex count, coordinates, attributes): all matched.
//! Here we keep the per-class totals and some exact values, so the check runs anywhere.

use enc::{Feature, Geometry};

const CELL: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
);

fn cell() -> enc::Cell {
    enc::read_base_file(CELL).unwrap()
}

fn of_class<'a>(cell: &'a enc::Cell, class: &str) -> Vec<&'a Feature> {
    cell.features
        .iter()
        .filter(|f| f.class == Some(class))
        .collect()
}

fn vertices(f: &Feature) -> usize {
    match &f.geometry {
        Geometry::None => 0,
        Geometry::Point(_) => 1,
        Geometry::Soundings(s) => s.len(),
        Geometry::Lines(l) => l.iter().map(Vec::len).sum(),
        Geometry::Area(r) => r.iter().map(Vec::len).sum(),
    }
}

#[test]
fn same_features_and_vertices_as_gdal() {
    let cell = cell();
    assert_eq!(cell.scale, 12000);
    for (class, features, verts) in [
        ("DEPARE", 60, 13281),
        ("DEPCNT", 88, 5588),
        ("LNDARE", 11, 1493),
        ("COALNE", 39, 540),
        ("SOUNDG", 14, 844),
        ("BOYLAT", 8, 8),
        ("BCNLAT", 4, 4),
        ("LIGHTS", 14, 14),
    ] {
        let fs = of_class(&cell, class);
        assert_eq!(fs.len(), features, "{class} features");
        assert_eq!(
            fs.iter().map(|f| vertices(f)).sum::<usize>(),
            verts,
            "{class} vertices"
        );
    }
}

#[test]
fn exact_values() {
    let cell = cell();

    // A coastline edge between two nodes 3e-7° apart; GDAL's raw output is identical.
    let coast = of_class(&cell, "COALNE");
    let edge = coast.iter().find_map(|f| match &f.geometry {
        Geometry::Lines(l) => l
            .iter()
            .find(|line| line.len() == 2 && line[0].lat == 47.632_768_9),
        _ => None,
    });
    let edge = edge.expect("the coastline edge at 122.4°W");
    assert_eq!((edge[0].lon, edge[1].lon), (-122.400_000_3, -122.4));

    let buoy = of_class(&cell, "BOYLAT")
        .into_iter()
        .find(|f| f.attr("OBJNAM") == Some("Shilshole Bay Buoy 10"))
        .expect("buoy 10");
    assert_eq!(buoy.attr("CATLAM"), Some("2")); // starboard hand
    assert_eq!(buoy.attr("COLOUR"), Some("3")); // red: IALA-B, red right returning
    assert_eq!(
        buoy.geometry,
        Geometry::Point(enc::Pos {
            lon: -122.406_012,
            lat: 47.668_178
        })
    );

    let depth = of_class(&cell, "DEPARE")
        .into_iter()
        .find(|f| f.number("DRVAL1") == Some(18.2))
        .expect("the 18.2-91.4 m depth area");
    assert_eq!(depth.number("DRVAL2"), Some(91.4));
    match &depth.geometry {
        Geometry::Area(rings) => assert!(rings.iter().all(|r| r.first() == r.last())),
        other => panic!("not an area: {other:?}"),
    }

    let soundings: f64 = of_class(&cell, "SOUNDG")
        .iter()
        .filter_map(|f| match &f.geometry {
            Geometry::Soundings(s) => {
                Some(s.iter().map(|(_, d)| d).fold(f64::MIN, |a, &b| a.max(b)))
            }
            _ => None,
        })
        .fold(f64::MIN, f64::max);
    assert!(
        soundings > 50.0 && soundings < 300.0,
        "deepest sounding {soundings} m"
    );
}

/// Corrupted copies of a real cell: an error or a result, never a panic (hard rule 5).
#[test]
fn corrupted_cells_never_panic() {
    let original = std::fs::read(CELL).unwrap();
    // A small deterministic generator (xorshift), so failures can be reproduced.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..300 {
        let mut bytes = original.clone();
        if round % 3 == 0 {
            bytes.truncate((next() % original.len() as u64) as usize);
        } else {
            for _ in 0..1 + next() % 20 {
                let i = (next() % bytes.len() as u64) as usize;
                bytes[i] = next() as u8;
            }
        }
        let _ = enc::read(&bytes);
    }
}
