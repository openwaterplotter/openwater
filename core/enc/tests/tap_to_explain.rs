//! The object index on a real cell (FR-CHT-009): compile US5SEAGK, then "tap" on what it
//! charts and check what comes back, in words.

use enc::explain::{Boat, DepthUnit, explain};
use enc::objects::{Shape, query};
use enc::portrayal::Layer;
use enc::{Geometry, Pos};

const CELL: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
);

const BOAT: Boat = Boat {
    unit: DepthUnit::Metres,
    safety_depth: 3.0,
    safety_contour: 5.0,
    mast_height: 0.0,
};

#[test]
fn a_tap_finds_marks_lights_and_the_water() {
    let cell = enc::read_base_file(CELL).unwrap();
    let dir = std::env::temp_dir().join(format!("tap-to-explain-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    enc::compile::compile(&cell, "set", &out).unwrap();

    // A lighted lateral buoy: a buoy with a light at its position.
    let lights: Vec<Pos> = cell
        .features
        .iter()
        .filter(|f| f.class == Some("LIGHTS"))
        .filter_map(|f| match f.geometry {
            Geometry::Point(p) => Some(p),
            _ => None,
        })
        .collect();
    let buoy = cell
        .features
        .iter()
        .filter(|f| f.class == Some("BOYLAT"))
        .find_map(|f| match f.geometry {
            Geometry::Point(p)
                if lights
                    .iter()
                    .any(|l| (l.lon - p.lon).abs() < 1e-7 && (l.lat - p.lat).abs() < 1e-7) =>
            {
                Some(p)
            }
            _ => None,
        })
        .expect("a lighted lateral buoy");

    let found = query(&out, buoy, 16.0, 20.0).unwrap();
    assert!(
        found
            .iter()
            .any(|f| f.class == "BOYLAT" && f.distance_m < 0.1),
        "{found:#?}"
    );
    assert!(found.iter().any(|f| f.class == "LIGHTS"));
    // Where it's from, and what its depths are measured from (this cell: MLLW).
    let b = found.iter().find(|f| f.class == "BOYLAT").unwrap();
    assert_eq!(b.chart.name, "US5SEAGK");
    assert_eq!(b.chart.scale, 12_000);
    assert_eq!(b.datum, 12);
    // Open water and land aren't in the index: only symbols are explained.
    assert!(!found.iter().any(|f| f.shape == Shape::Area));

    let entries = explain(&found, &BOAT);
    let first = &entries[0];
    assert!(first.title.ends_with("buoy"), "{entries:#?}");
    assert!(
        first.lines.iter().any(|l| l.starts_with("Light: ")),
        "{first:#?}"
    );
    assert!(
        first
            .icon
            .as_deref()
            .is_some_and(|i| i.starts_with("mk-buoy-lateral"))
    );

    // Zoomed far out, below the cell's zooms: nothing.
    assert!(query(&out, buoy, 5.0, 20.0).unwrap().is_empty());
    // An old chart set without the index is an error, not a panic.
    assert!(query(&dir.join("missing.mbtiles"), buoy, 16.0, 20.0).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The precautionary area off West Point, where the lanes to Seattle and Tacoma meet: NOAA's own
/// chart, so a wrong class code in the catalogue shows.
#[test]
fn a_tap_on_a_precautionary_area_explains_it() {
    let cell = enc::read_base_file(CELL).unwrap();
    let circles: Vec<_> = cell
        .features
        .iter()
        .filter(|f| f.class == Some("PRCARE"))
        .collect();
    let [circle] = circles.as_slice() else {
        panic!("{} precautionary areas", circles.len());
    };
    let Geometry::Area(rings) = &circle.geometry else {
        panic!("{:?}", circle.geometry);
    };
    let at = enc::coverage::label_point(rings).unwrap();
    assert!(
        (at.lat - 47.65).abs() < 0.03 && (at.lon + 122.47).abs() < 0.03,
        "{at:?}"
    );

    let dir = std::env::temp_dir().join(format!("precautionary-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    enc::compile::compile(&cell, "set", &out).unwrap();
    // From the chart's first zoom to its last.
    for zoom in [11.0, 16.0] {
        let entries = explain(&query(&out, at, zoom, 20.0).unwrap(), &BOAT);
        let entry = entries
            .iter()
            .find(|e| e.title == "Precautionary area")
            .unwrap_or_else(|| panic!("zoom {zoom}: {entries:#?}"));
        assert_eq!(entry.icon.as_deref(), Some("ar-precaution"));
    }
    // About 20 m outside its limit isn't in it, however wide the tap.
    let beside = Pos {
        lat: 47.651_218,
        lon: -122.460_26,
    };
    assert!(!enc::coverage::in_area(rings, beside));
    for (zoom, radius_m) in [(11.0, 600.0), (16.0, 25.0)] {
        let found = query(&out, beside, zoom, radius_m).unwrap();
        assert!(!found.iter().any(|f| f.class == "PRCARE"), "zoom {zoom}");
    }

    // The chart ends at 122.475°W, inside the circle: its limit is drawn without that cut.
    let edge = -122.475;
    assert!(rings.iter().flatten().any(|p| (p.lon - edge).abs() < 1e-6));
    let items = enc::portrayal::items(&cell, 11..=16);
    let limit: Vec<_> = items
        .iter()
        .filter(|i| cell.features[i.source].class == Some("PRCARE"))
        .filter_map(|i| match &i.shape {
            enc::tile::Shape::Lines(lines) => Some(lines),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(!limit.is_empty());
    let along = |w: &[Pos]| w.iter().all(|p| (p.lon - edge).abs() < 1e-6);
    assert!(!limit.iter().any(|line| line.windows(2).any(along)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lanes and separation zones off West Point: a tap lists the ones it's in and no others,
/// however close to an edge, and nothing it has no words for ("Area").
#[test]
fn a_tap_near_a_lanes_edge_lists_only_what_its_in() {
    let cell = enc::read_base_file(CELL).unwrap();
    let dir = std::env::temp_dir().join(format!("tap-lanes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    enc::compile::compile(&cell, "set", &out).unwrap();
    let areas: Vec<(&str, &Vec<Vec<Pos>>)> = cell
        .features
        .iter()
        .filter_map(|f| match (f.class, &f.geometry) {
            (Some("TSSLPT"), Geometry::Area(rings)) => Some(("Traffic lane", rings)),
            (Some("TSEZNE"), Geometry::Area(rings)) => Some(("Traffic separation zone", rings)),
            _ => None,
        })
        .collect();
    assert_eq!(areas.len(), 6);
    // Both sides of the middle of each long edge, 30 m from it.
    let mut tapped = [0, 0];
    for w in areas
        .iter()
        .flat_map(|(_, rings)| rings.iter().flat_map(|r| r.windows(2)))
    {
        let frame = enc::geo::Frame::new(w[0]);
        let (dx, dy) = frame.xy(w[1]);
        let long = dx.hypot(dy);
        if long < 300.0 {
            continue;
        }
        let (dlat, dlon) = frame.degrees(30.0);
        for side in [-1.0, 1.0] {
            let at = Pos {
                lat: (w[0].lat + w[1].lat) / 2.0 + side * dlat * dx / long,
                lon: (w[0].lon + w[1].lon) / 2.0 - side * dlon * dy / long,
            };
            let is_in = |title: &str| {
                areas
                    .iter()
                    .any(|(t, rings)| *t == title && enc::coverage::in_area(rings, at))
            };
            for (zoom, radius_m) in [(12.0, 300.0), (16.0, 40.0)] {
                let entries = explain(&query(&out, at, zoom, radius_m).unwrap(), &BOAT);
                let listed = |title: &str| entries.iter().any(|e| e.title == title);
                assert!(!listed("Area"), "{at:?} zoom {zoom}: {entries:#?}");
                for title in ["Traffic lane", "Traffic separation zone"] {
                    assert_eq!(listed(title), is_in(title), "{at:?} zoom {zoom}: {title}");
                }
            }
            tapped[usize::from(is_in("Traffic lane"))] += 1;
        }
    }
    assert!(tapped.iter().all(|&n| n > 0), "{tapped:?}");

    // The scheme's own edge is charted as a line: a tap on it still says so.
    let edge = cell
        .features
        .iter()
        .filter(|f| f.class == Some("TSSBND"))
        .find_map(|f| match &f.geometry {
            Geometry::Lines(lines) => lines.first()?.first().copied(),
            _ => None,
        })
        .expect("the scheme's edge");
    let entries = explain(&query(&out, edge, 14.0, 40.0).unwrap(), &BOAT);
    assert!(
        entries
            .iter()
            .any(|e| e.title == "Edge of a traffic separation scheme"),
        "{entries:#?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The look-ahead asks every chart, not only those drawn at the last zoom: where only an
/// approach chart (zooms 11-15) covers the water, its shallows and land must count too.
#[test]
fn look_ahead_sees_charts_that_stop_before_the_last_zoom() {
    let harbour = enc::read_base_file(CELL).unwrap();
    let mut approach = harbour.clone();
    approach.scale = 45_000; // zooms 11-15; the harbour chart takes the set to 16
    let dir = std::env::temp_dir().join(format!("look-ahead-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    enc::compile::compile_set(&[approach, harbour.clone()], "set", &out).unwrap();
    let all = enc::compile::bounds(&harbour);
    let areas = |objects: &[enc::objects::Object]| {
        objects
            .iter()
            .filter(|o| o.layer == Layer::DepthAreas)
            .count()
    };
    let at_16 = enc::objects::in_box(&out, all, Some(16.0)).unwrap();
    let every = enc::objects::in_box(&out, all, None).unwrap();
    // At zoom 16 only the harbour chart's depth areas; asking every chart, both charts'.
    assert!(
        areas(&every) >= 2 * areas(&at_16) && areas(&at_16) > 0,
        "{} {}",
        areas(&every),
        areas(&at_16)
    );
    assert!(every.iter().any(|o| o.layer == Layer::Land));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A bridge is an area narrower than a finger: a tap just beside it still finds it, as for a
/// line.
#[test]
fn a_tap_beside_a_thin_bridge_finds_it() {
    let cell = enc::read_base_file(CELL).unwrap();
    let dir = std::env::temp_dir().join(format!("tap-thin-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    enc::compile::compile(&cell, "set", &out).unwrap();

    // The westmost corner of a bridge's outline, and a spot about 4 m further west.
    let corner = cell
        .features
        .iter()
        .filter(|f| f.class == Some("BRIDGE"))
        .filter_map(|f| match &f.geometry {
            Geometry::Area(rings) => rings
                .first()
                .and_then(|r| r.iter().min_by(|a, b| a.lon.total_cmp(&b.lon)).copied()),
            _ => None,
        })
        .next()
        .expect("a bridge drawn as an area");
    let beside = Pos {
        lon: corner.lon - 0.00005,
        lat: corner.lat,
    };
    let found = query(&out, beside, 16.0, 20.0).unwrap();
    assert!(
        found
            .iter()
            .any(|f| f.class == "BRIDGE" && f.distance_m > 0.0 && f.distance_m <= 20.0),
        "{found:#?}"
    );
    // Not from further away than a finger.
    let far = Pos {
        lon: corner.lon - 0.001,
        lat: corner.lat,
    };
    assert!(
        !query(&out, far, 16.0, 20.0)
            .unwrap()
            .iter()
            .any(|f| f.class == "BRIDGE")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The harbour cell, and a copy of it as a coarser (approach-scale) chart of the same water.
fn compile_two(name: &str) -> (std::path::PathBuf, enc::Cell) {
    let harbour = enc::read_base_file(CELL).unwrap();
    let mut approach = harbour.clone();
    approach.scale = 45_000;
    let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    enc::compile::compile_set(&[approach, harbour.clone()], "set", &out).unwrap();
    (out, harbour)
}

/// A tap lists a bridge from the finest chart covering it from that chart's first zoom, not
/// from the zoom its chart says to draw it (SCAMIN), and not also from a coarser chart.
#[test]
fn a_tap_lists_a_bridge_from_the_finest_chart_at_once() {
    let (out, harbour) = compile_two("tap-bridge");
    let bridge = harbour
        .features
        .iter()
        .filter(|f| f.class == Some("BRIDGE"))
        .find_map(|f| match &f.geometry {
            Geometry::Area(rings) => enc::coverage::label_point(rings),
            _ => None,
        })
        .expect("a bridge drawn as an area");
    // The harbour chart's first zoom is 11; the bridge's SCAMIN (1:44,999) says about 12.2.
    // The charts the bridges found (there are three close together) come from, once each.
    let scales = |zoom: f64| -> Vec<u32> {
        let mut s: Vec<u32> = query(&out, bridge, zoom, 30.0)
            .unwrap()
            .iter()
            .filter(|f| f.class == "BRIDGE")
            .map(|f| f.chart.scale)
            .collect();
        s.dedup();
        s
    };
    for zoom in [11.0, 11.9, 12.5, 16.0] {
        assert_eq!(scales(zoom), [12_000], "zoom {zoom}");
    }
    // Before the harbour chart starts, the approach chart's is the one there is.
    assert_eq!(scales(10.0), [45_000]);
    let _ = std::fs::remove_dir_all(out.parent().unwrap());
}

/// Buoys, beacons and lights likewise: a boat can hit one the map hasn't drawn yet.
#[test]
fn a_tap_lists_buoys_and_lights_from_the_finest_chart_at_once() {
    let (out, harbour) = compile_two("tap-marks");
    let mut checked = 0;
    for f in &harbour.features {
        let (
            Some(class @ ("BOYLAT" | "BOYSPP" | "BCNLAT" | "BCNSPP" | "LIGHTS")),
            Geometry::Point(at),
        ) = (f.class, &f.geometry)
        else {
            continue;
        };
        // Drawn from about zoom 12.8 (SCAMIN 1:29,999); the harbour chart's first zoom is 11.
        let scales = |zoom: f64| -> Vec<u32> {
            let mut s: Vec<u32> = query(&out, *at, zoom, 1.0)
                .unwrap()
                .iter()
                .filter(|f| f.class == class)
                .map(|f| f.chart.scale)
                .collect();
            s.dedup();
            s
        };
        for zoom in [11.0, 11.9, 12.5, 16.0] {
            assert_eq!(scales(zoom), [12_000], "{class} zoom {zoom}");
        }
        assert_eq!(scales(10.0), [45_000], "{class}");
        checked += 1;
    }
    assert_eq!(checked, 32);

    // The map still draws them from their display limit.
    let marks = enc::portrayal::items(&harbour, 11..=16);
    assert!(
        marks
            .iter()
            .filter(|i| i.layer == Layer::Marks)
            .all(|i| i.minzoom >= 12)
    );
    let _ = std::fs::remove_dir_all(out.parent().unwrap());
}

/// A chart's own "most features are omitted here" caution is moot where a finer chart covers
/// the spot; where none does, it stays.
#[test]
fn a_coarse_charts_caution_gives_way_to_a_finer_chart() {
    let (out, harbour) = compile_two("tap-caution");
    // One of the plain caution areas over the channel.
    let caution = harbour
        .features
        .iter()
        .filter(|f| f.class == Some("CTNARE"))
        .filter(|f| {
            f.attr("INFORM")
                .is_some_and(|t| t.starts_with("The channel has"))
        })
        .find_map(|f| match &f.geometry {
            Geometry::Area(rings) if rings.len() == 1 => enc::coverage::label_point(rings),
            _ => None,
        })
        .expect("a caution area");
    let scales = |zoom: f64| -> Vec<u32> {
        query(&out, caution, zoom, 5.0)
            .unwrap()
            .iter()
            .filter(|f| f.class == "CTNARE")
            .map(|f| f.chart.scale)
            .collect()
    };
    // With the harbour chart there: only its own (the caution is drawn from zoom 13.03).
    let at_14 = scales(14.0);
    assert!(
        !at_14.is_empty() && at_14.iter().all(|&s| s == 12_000),
        "{at_14:?}"
    );
    // The approach chart alone: its caution stays.
    let mut approach = harbour.clone();
    approach.scale = 45_000;
    let alone = out.with_file_name("alone.mbtiles");
    enc::compile::compile(&approach, "alone", &alone).unwrap();
    let found: Vec<u32> = query(&alone, caution, 14.0, 5.0)
        .unwrap()
        .iter()
        .filter(|f| f.class == "CTNARE")
        .map(|f| f.chart.scale)
        .collect();
    assert!(
        !found.is_empty() && found.iter().all(|&s| s == 45_000),
        "{found:?}"
    );
    let _ = std::fs::remove_dir_all(out.parent().unwrap());
}

/// "Purple depths include the tide" (FR-ENV-004) only where the map shows tidal soundings:
/// none before their display limit, some once zoomed in, none away from the chart.
#[test]
fn tidal_soundings_are_found_where_the_map_shows_them() {
    let cell = enc::read_base_file(CELL).unwrap();
    let dir = std::env::temp_dir().join(format!("tidal-shown-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("set.mbtiles");
    enc::compile::compile(&cell, "set", &out).unwrap();
    let b = enc::compile::bounds(&cell);
    assert!(enc::objects::tidal_soundings_shown(&out, b, 16.0).unwrap());
    // Below the cell's first zoom (11) nothing of it is drawn.
    assert!(!enc::objects::tidal_soundings_shown(&out, b, 10.0).unwrap());
    // Far from the chart.
    let away = [b[0] + 10.0, b[1], b[2] + 10.0, b[3]];
    assert!(!enc::objects::tidal_soundings_shown(&out, away, 16.0).unwrap());
    // A view across the date line, its longitudes past 180 one way or the other (as the desktop
    // sends them): the chart's half is found, and a view with the chart in neither half isn't.
    let (s, n) = (b[1], b[3]);
    assert!(enc::objects::tidal_soundings_shown(&out, [170.0, s, b[2] + 360.0, n], 16.0).unwrap());
    assert!(enc::objects::tidal_soundings_shown(&out, [b[0] - 360.0, s, -170.0, n], 16.0).unwrap());
    assert!(!enc::objects::tidal_soundings_shown(&out, [170.0, s, 190.0, n], 16.0).unwrap());
    // Wider than the world: all of it.
    assert!(enc::objects::tidal_soundings_shown(&out, [-200.0, s, 200.0, n], 16.0).unwrap());
    std::fs::remove_dir_all(&dir).ok();
}
