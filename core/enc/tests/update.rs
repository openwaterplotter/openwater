//! Updating a chart set (update.rs, #74) makes what compiling all of its charts would: the same
//! tiles, and the same index for taps. With made-up charts of four scales over each other, as
//! neighbors are what makes it difficult.

mod same;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use enc::compile::{self, CompileError};
use enc::geometry::Geometry;
use enc::update::Version;
use enc::{Cell, Feature, Pos};

/// West, south, east, north.
type Box4 = [f64; 4];

/// Charts by name, each with the version of its file.
type Charts = BTreeMap<String, (u32, Cell)>;

/// Numbers that look random and are the same in every run (splitmix64).
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// From `a` to `b`, in hundredths of the way.
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.below(101) as f64 / 100.0
    }

    fn part_of(&mut self, [w, s, e, n]: Box4) -> Box4 {
        let (w, s) = (
            self.between(w, (w + e) / 2.0),
            self.between(s, (s + n) / 2.0),
        );
        [
            w,
            s,
            self.between((w + e) / 2.0, e),
            self.between((s + n) / 2.0, n),
        ]
    }

    fn spot(&mut self, [w, s, e, n]: Box4) -> Pos {
        Pos {
            lon: self.between(w, e),
            lat: self.between(s, n),
        }
    }
}

fn square([w, s, e, n]: Box4) -> Geometry {
    let corners = [(w, s), (e, s), (e, n), (w, n), (w, s)];
    let ring = corners.map(|(lon, lat)| Pos { lon, lat });
    Geometry::Area(vec![ring.to_vec()])
}

fn feature(class: &'static str, geometry: Geometry, attrs: &[(&'static str, &str)]) -> Feature {
    Feature {
        code: 0,
        class: Some(class),
        attrs: attrs.iter().map(|(k, v)| (*k, v.to_string())).collect(),
        other: vec![],
        geometry,
    }
}

/// A chart of `scale` covering `cover`: water, some land, and a few of everything that depends on
/// the charts around it.
fn chart(scale: u32, cover: Box4, random: &mut Numbers) -> Cell {
    let mut features = vec![
        feature("M_COVR", square(cover), &[("CATCOV", "1")]),
        feature(
            "DEPARE",
            square(cover),
            &[("DRVAL1", "10"), ("DRVAL2", "20")],
        ),
    ];
    let land = random.part_of(cover);
    features.push(feature(
        "LNDARE",
        square(land),
        &[("OBJNAM", "Long Island")],
    ));
    let shoal = random.part_of(cover);
    features.push(feature(
        "DEPARE",
        square(shoal),
        &[("DRVAL1", "2"), ("DRVAL2", "5")],
    ));
    let [w, s, e, n] = shoal;
    features.push(feature(
        "DEPCNT",
        Geometry::Lines(vec![vec![Pos { lon: w, lat: s }, Pos { lon: e, lat: n }]]),
        &[("VALDCO", "5")],
    ));
    let towns = ["Seattle", "Port Ludlow", "Port Madison"];
    let bays = ["Elliott Bay", "Shilshole Bay"];
    let town = [("OBJNAM", towns[random.below(3)])];
    features.push(feature("BUAARE", square(random.part_of(land)), &town));
    let bay = [("OBJNAM", bays[random.below(2)])];
    features.push(feature("SEAARE", square(random.part_of(cover)), &bay));
    features.push(feature("PRCARE", square(random.part_of(cover)), &[]));
    for i in 0..2 + random.below(5) {
        let at = Geometry::Point(random.spot(cover));
        features.push(match i % 3 {
            0 => feature(
                "BOYLAT",
                at,
                &[("CATLAM", "1"), ("COLOUR", "3"), ("OBJNAM", "Buoy 2")],
            ),
            1 => feature("LIGHTS", at, &[("VALNMR", "17"), ("COLOUR", "1")]),
            _ => feature("WRECKS", at, &[("CATWRK", "2"), ("VALSOU", "3")]),
        });
    }
    let depths = (0..8).map(|i| (random.spot(cover), 3.0 + f64::from(i)));
    features.push(feature(
        "SOUNDG",
        Geometry::Soundings(depths.collect()),
        &[],
    ));
    let mut cell = Cell {
        id: Default::default(),
        scale,
        sounding_datum: 12,
        vertical_datum: 16,
        features,
    };
    cell.id.intended_use = match scale {
        700_000 => 2,
        180_000 => 3,
        45_000 => 4,
        _ => 5,
    };
    cell
}

/// Room for a chart of `scale` somewhere in the area: large ones for small scales.
fn somewhere(scale: u32, random: &mut Numbers) -> Box4 {
    let size = match scale {
        700_000 => 0.6,
        180_000 => 0.3,
        45_000 => 0.1,
        _ => 0.03,
    };
    let Pos { lon, lat } = random.spot([0.0, 0.0, 0.6 - size / 2.0, 0.6 - size / 2.0]);
    [lon, lat, lon + size, lat + size]
}

const SCALES: [u32; 4] = [700_000, 180_000, 45_000, 12_000];

fn some_charts(random: &mut Numbers) -> Charts {
    (0..14)
        .map(|i| {
            let scale = SCALES[(i % 7).min(3)];
            let cover = somewhere(scale, random);
            (format!("C{i:02}"), (1, chart(scale, cover, random)))
        })
        .collect()
}

fn cover(cell: &Cell) -> Box4 {
    match &cell.features[0].geometry {
        Geometry::Area(rings) => [
            rings[0][0].lon,
            rings[0][0].lat,
            rings[0][2].lon,
            rings[0][2].lat,
        ],
        _ => panic!("no coverage"),
    }
}

/// `charts` compiled from `old`, or all of them, into `dir`; and how many were made again.
fn compile(
    charts: &Charts,
    old: Option<&Path>,
    dir: &Path,
    name: &str,
) -> (PathBuf, Option<usize>) {
    let out = dir.join(format!("{name}.mbtiles"));
    let versions: Vec<Version> = charts
        .iter()
        .map(|(name, (version, _))| Version {
            name: name.clone(),
            version: version.to_string(),
        })
        .collect();
    let cells: Vec<&Cell> = charts.values().map(|(_, cell)| cell).collect();
    let load = |i: usize| Ok(cells[i].clone());
    let compiled = compile::update(&versions, &load, old, "set", &out, &|_| true).unwrap();
    (out, compiled.updated)
}

fn check(charts: &Charts, updated: &Path, dir: &Path, what: &str) {
    let (all, _) = compile(charts, None, dir, "all");
    if let Some(different) = same::difference(updated, &all, true) {
        panic!("{what}: {different}");
    }
    let style = |p: &Path| std::fs::read_to_string(p.with_extension("style.json")).unwrap();
    let all_style = style(&all).replace("all.mbtiles", "updated.mbtiles");
    let name = updated.file_name().unwrap().to_str().unwrap();
    assert_eq!(
        style(updated).replace(name, "updated.mbtiles"),
        all_style,
        "{what}"
    );
}

/// From one set of charts to another, by updating and by compiling all.
fn update_and_check(what: &str, change: impl Fn(&mut Charts, &mut Numbers)) {
    let dir = tempfile::tempdir().unwrap();
    let mut random = Numbers(11);
    let mut charts = some_charts(&mut random);
    let (old, _) = compile(&charts, None, dir.path(), "old");
    change(&mut charts, &mut random);
    let (new, updated) = compile(&charts, Some(&old), dir.path(), "new");
    let updated = updated.expect("an update, not all again");
    assert!(updated < charts.len(), "{what}: {updated}");
    check(&charts, &new, dir.path(), what);
}

#[test]
fn a_changed_chart() {
    update_and_check("changed", |charts, random| {
        let (version, cell) = charts.get_mut("C05").unwrap();
        *cell = chart(cell.scale, cover(cell), random);
        *version += 1;
    });
}

#[test]
fn an_added_chart() {
    update_and_check("added", |charts, random| {
        let cover = cover(&charts["C04"].1);
        charts.insert("C04A".into(), (1, chart(12_000, cover, random)));
    });
}

#[test]
fn a_removed_chart() {
    update_and_check("removed", |charts, _| {
        charts.remove("C02").unwrap();
    });
}

#[test]
fn a_chart_covering_more_than_before() {
    update_and_check("more coverage", |charts, random| {
        let (version, cell) = charts.get_mut("C02").unwrap();
        let [w, s, e, n] = cover(cell);
        *cell = chart(cell.scale, [w, s, e + 0.02, n - 0.04], random);
        *version += 1;
    });
}

#[test]
fn a_chart_at_another_scale() {
    update_and_check("other scale", |charts, random| {
        let (version, cell) = charts.get_mut("C03").unwrap();
        *cell = chart(45_000, cover(cell), random);
        *version += 1;
    });
}

/// One that goes and one that comes, which gets its number.
#[test]
fn a_chart_in_place_of_another() {
    update_and_check("replaced", |charts, random| {
        let (_, old) = charts.remove("C04").unwrap();
        charts.insert("C04B".into(), (1, chart(old.scale, cover(&old), random)));
    });
}

/// Two rounds; `UPDATE_ROUNDS=100` for more.
#[test]
fn many_updates_after_each_other() {
    let rounds = std::env::var("UPDATE_ROUNDS").map_or(2, |n| n.parse().unwrap());
    let next = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let round = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if round >= rounds {
                        return;
                    }
                    random_updates(round);
                }
            });
        }
    });
}

fn random_updates(round: u64) {
    let dir = tempfile::tempdir().unwrap();
    let mut random = Numbers(74 + round);
    let mut charts = some_charts(&mut random);
    let (mut now, _) = compile(&charts, None, dir.path(), "set0");
    let mut updates = 0;
    for i in 1..=6 {
        for _ in 0..1 + random.below(2) {
            let any = charts
                .keys()
                .nth(random.below(charts.len()))
                .unwrap()
                .clone();
            let scale = SCALES[random.below(4)];
            match random.below(4) {
                0 => {
                    let cover = somewhere(scale, &mut random);
                    let name = format!("N{i:02}{}", random.below(1000));
                    charts.insert(name, (1, chart(scale, cover, &mut random)));
                }
                1 => {
                    charts.remove(&any);
                }
                2 => {
                    let (version, cell) = charts.get_mut(&any).unwrap();
                    let cover = somewhere(cell.scale, &mut random);
                    *cell = chart(cell.scale, cover, &mut random);
                    *version += 1;
                }
                _ => {
                    let (version, cell) = charts.get_mut(&any).unwrap();
                    *cell = chart(cell.scale, cover(cell), &mut random);
                    *version += 1;
                }
            }
        }
        let (next, updated) = compile(&charts, Some(&now), dir.path(), &format!("set{i}"));
        updates += usize::from(updated.is_some());
        check(
            &charts,
            &next,
            dir.path(),
            &format!("round {round}, update {i}"),
        );
        now = next;
    }
    assert!(updates >= 1, "all compiled whole");
}

#[test]
fn a_set_that_cannot_be_updated_is_compiled_whole() {
    let dir = tempfile::tempdir().unwrap();
    let mut charts = some_charts(&mut Numbers(3));
    let (old, updated) = compile(&charts, None, dir.path(), "old");
    assert_eq!(updated, None);
    // Nothing changed: nothing made again.
    let (same, updated) = compile(&charts, Some(&old), dir.path(), "same");
    assert_eq!(updated, Some(0));
    check(&charts, &same, dir.path(), "nothing changed");

    // From before charts had facts; not a chart set; not there.
    let db = rusqlite::Connection::open(&same).unwrap();
    db.execute_batch("DROP TABLE chart_facts").unwrap();
    drop(db);
    std::fs::write(dir.path().join("text.mbtiles"), "not a database").unwrap();
    for old in [
        &same,
        &dir.path().join("text.mbtiles"),
        &dir.path().join("no"),
    ] {
        let (new, updated) = compile(&charts, Some(old), dir.path(), "whole");
        assert_eq!(updated, None);
        check(&charts, &new, dir.path(), "compiled whole");
    }
    // Most of them changed.
    for (version, _) in charts.values_mut().take(10) {
        *version += 1;
    }
    let (_, updated) = compile(&charts, Some(&old), dir.path(), "most");
    assert_eq!(updated, None);
}

#[test]
fn a_stopped_update_leaves_the_old_set_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let charts = some_charts(&mut Numbers(3));
    let (old, _) = compile(&charts, None, dir.path(), "old");
    let before = std::fs::read(&old).unwrap();
    let versions: Vec<Version> = charts
        .keys()
        .map(|name| Version {
            name: name.clone(),
            version: if name == "C05" { "2" } else { "1" }.into(),
        })
        .collect();
    let cells: Vec<&Cell> = charts.values().map(|(_, cell)| cell).collect();
    let load = |i: usize| Ok(cells[i].clone());
    let out = dir.path().join("new.mbtiles");
    // The third third is the tiles'.
    let stop = |p: compile::Progress| p.done * 3 < p.total * 2;
    let stopped = compile::update(&versions, &load, Some(&old), "set", &out, &stop);
    assert!(matches!(stopped, Err(CompileError::Cancelled)));
    assert_eq!(std::fs::read(&old).unwrap(), before);
    assert!(!out.with_extension("parts").exists());
    assert!(!out.with_extension("style.json").exists());

    // And a journal from a stop that wasn't asked for does nothing to the next one.
    std::fs::write(dir.path().join("new.mbtiles-journal"), &before).unwrap();
    let (new, updated) = compile(&charts, Some(&old), dir.path(), "new");
    assert_eq!(updated, Some(0));
    check(&charts, &new, dir.path(), "after a stop");
}
