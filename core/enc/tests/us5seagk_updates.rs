//! US5SEAGK with its update file applied (edition 1, update 1).
//!
//! Expected values from GDAL 3.10.3 with `OGR_S57_OPTIONS=UPDATES=APPLY`, compared per
//! feature: all matched. The same check on US4WA1GJ (three updates) matched too; that cell is
//! too big to keep in the repository.

use enc::{Feature, Geometry};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/enc/US5SEAGK");

fn base() -> Vec<u8> {
    std::fs::read(format!("{DIR}/US5SEAGK.000")).unwrap()
}

fn update1() -> Vec<u8> {
    std::fs::read(format!("{DIR}/US5SEAGK.001")).unwrap()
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
fn same_as_gdal_with_updates() {
    // read_file finds US5SEAGK.001 next to the base and applies it.
    let cell = enc::read_file(format!("{DIR}/US5SEAGK.000")).unwrap();
    assert_eq!((cell.id.edition, cell.id.update), (1, 1));
    for (class, features, verts) in [
        ("DEPARE", 61, 13306),
        ("DEPCNT", 89, 5601),
        ("LNDARE", 11, 1493),
        ("COALNE", 39, 540),
        ("SOUNDG", 15, 844),
        ("BOYLAT", 8, 8),
        ("BCNLAT", 4, 4),
        ("LIGHTS", 14, 14),
    ] {
        let fs: Vec<&Feature> = cell
            .features
            .iter()
            .filter(|f| f.class == Some(class))
            .collect();
        assert_eq!(fs.len(), features, "{class} features");
        assert_eq!(
            fs.iter().map(|f| vertices(f)).sum::<usize>(),
            verts,
            "{class} vertices"
        );
    }

    // The update moved a light and changed its character (Fl 28 -> Al.Fl 19).
    let light = cell
        .features
        .iter()
        .find(|f| f.class == Some("LIGHTS") && f.attr("SIGPER") == Some("10"))
        .unwrap();
    assert_eq!(light.attr("LITCHR"), Some("19"));
    assert_eq!(
        light.geometry,
        Geometry::Point(enc::Pos {
            lon: -122.435_720_3,
            lat: 47.661_971_1
        })
    );
}

#[test]
fn updates_must_come_in_order() {
    // Applying update 1 twice: the second time it isn't the next update.
    let (base, u1) = (base(), update1());
    match enc::read_with_updates(&base, &[&u1, &u1]) {
        Err(enc::Error::UpdateOrder { have: 1, got: 1 }) => {}
        other => panic!("expected an order error, got {other:?}"),
    }
}

/// Corrupted update files: an error or a result, never a panic (hard rule 5).
#[test]
fn corrupted_updates_never_panic() {
    let (base, original) = (base(), update1());
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..200 {
        let mut bytes = original.clone();
        for _ in 0..1 + next() % 10 {
            let i = (next() % bytes.len() as u64) as usize;
            bytes[i] = next() as u8;
        }
        let _ = enc::read_with_updates(&base, &[&bytes]);
    }
}

/// `bytes` with the DSID's edition and update number (EDTN, UPDN) set: one digit each, as in
/// both test files, so no length in the file changes.
fn with_id(bytes: &[u8], name: &str, edition: u8, update: u8) -> Vec<u8> {
    let mut at = name.as_bytes().to_vec();
    at.push(0x1f);
    let i = bytes
        .windows(at.len())
        .position(|w| w == at)
        .expect("DSNM in the file")
        + at.len();
    let mut out = bytes.to_vec();
    out[i] = b'0' + edition;
    out[i + 2] = b'0' + update;
    out
}

/// A folder holding the cell's files as `name.000`, `name.001`, ...: (extension, bytes).
fn folder(test: &str, files: &[(&str, &[u8])]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("enc-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (ext, bytes) in files {
        std::fs::write(dir.join(format!("US5SEAGK.{ext}")), bytes).unwrap();
    }
    dir.join("US5SEAGK.000")
}

fn light_character(cell: &enc::Cell) -> Option<&str> {
    cell.features
        .iter()
        .find(|f| f.class == Some("LIGHTS") && f.attr("SIGPER") == Some("10"))
        .and_then(|f| f.attr("LITCHR"))
}

#[test]
fn updates_must_be_for_the_charts_edition() {
    // Update 1 made for edition 2, applied to edition 1.
    let (base, u1) = (base(), update1());
    let other = with_id(&u1, "US5SEAGK.001", 2, 1);
    match enc::read_with_updates(&base, &[&other]) {
        Err(enc::Error::UpdateEdition { have: 1, got: 2 }) => {}
        other => panic!("expected an edition error, got {other:?}"),
    }
    // Next to the base, it's left over from another edition: the chart is the base alone.
    let path = folder("edition", &[("000", &base), ("001", &other)]);
    let cell = enc::read_file(&path).unwrap();
    assert_eq!((cell.id.edition, cell.id.update), (1, 0));
    assert_eq!(light_character(&cell), Some("28"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_cancelled_chart_is_refused() {
    let cancel = with_id(&update1(), "US5SEAGK.001", 0, 1);
    let path = folder("cancelled", &[("000", &base()), ("001", &cancel)]);
    assert!(matches!(enc::read_file(&path), Err(enc::Error::Cancelled)));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn a_reissued_chart_reads_on_from_the_update_it_includes() {
    // A re-issue that includes update 1 (UPDN 1 in the base), an old `.001` still in the
    // folder, and update 2 next to it. Only update 2 is applied. (The test's update 2 is update 1
    // renumbered: the re-issue's content is the base's, so it applies.)
    let (base, u1) = (base(), update1());
    let reissue = with_id(&base, "US5SEAGK.000", 1, 1);
    let u2 = with_id(&u1, "US5SEAGK.001", 1, 2);
    let path = folder("reissue", &[("000", &reissue), ("001", &u1), ("002", &u2)]);
    let cell = enc::read_file(&path).unwrap();
    assert_eq!((cell.id.edition, cell.id.update), (1, 2));
    assert_eq!(light_character(&cell), Some("19"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    // The re-issue alone: no update after it, so it is as issued.
    let path = folder("reissue-alone", &[("000", &reissue), ("001", &u1)]);
    let cell = enc::read_file(&path).unwrap();
    assert_eq!((cell.id.edition, cell.id.update), (1, 1));
    assert_eq!(light_character(&cell), Some("28"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// The update files beside a cell are read in order until the next is missing: one after a
/// gap in the numbering is never applied, so the chart is as of the last before the gap.
#[test]
fn update_files_are_read_until_a_gap() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("US5SEAGK.000");
    std::fs::write(&base, self::base()).unwrap();
    assert_eq!(enc::read_file(&base).unwrap().id.update, 0);
    std::fs::write(dir.path().join("US5SEAGK.001"), update1()).unwrap();
    // .002 missing; .003 (here a copy of .001, which would be refused) is never read.
    std::fs::write(dir.path().join("US5SEAGK.003"), update1()).unwrap();
    assert_eq!(enc::read_file(&base).unwrap().id.update, 1);
}
