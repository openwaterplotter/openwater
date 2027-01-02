//! What goes into the tiles for each charted object (ADR-0003).
//!
//! Following ADR-0003, anything that depends on the user's settings (safety depth,
//! shallow/deep contours, units) is *not* decided here: tiles carry the raw values
//! (DRVAL1/DRVAL2, VALDCO, sounding depths) and the style decides colours and emphasis,
//! so changing a setting is a restyle, not a recompile.
//!
//! Symbology follows the ideas of S-52 (the IHO's presentation standard) described in its
//! specification, with our own colours and symbols: no IHO or OpenCPN files are used (Q15).
//!
//! Here the layers, their fields and what is read from a feature; `items` turns a cell's
//! features into tile items.

mod items;

pub(crate) use items::position_key;
pub use items::{centre_lat, items, scamin_zoom};

use crate::symbols::MarkSymbol;
use crate::{Cell, Feature, Geometry};

/// A tile layer, one for each kind of thing drawn, in drawing order. Its
/// [`name`](Layer::name) is what the tiles, the style and the chart index call it; inside the
/// core it's always this enum, so a misspelt layer doesn't compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    /// Depth areas and land beyond their cell's own zooms, under everything else.
    Under,
    DepthAreas,
    Land,
    Contours,
    Coastline,
    /// Water too narrow to see as an area, as a line (water.rs).
    Streams,
    Soundings,
    /// Rocks, wrecks and obstructions.
    Dangers,
    /// Buoys, beacons and daymarks.
    Marks,
    Lights,
    /// Place names.
    Names,
    /// What a mast can hit: bridges, cables, pipes, conveyors.
    Overhead,
    /// Their clearances, at a point of their own.
    OverheadLabels,
    /// Harbour structures: piers, dolphins, pontoons.
    Structures,
    /// Restricted areas, anchorages, traffic separation.
    Areas,
    /// Their symbols.
    AreaLabels,
}

impl Layer {
    pub const ALL: [Layer; 16] = [
        Layer::Under,
        Layer::DepthAreas,
        Layer::Land,
        Layer::Contours,
        Layer::Coastline,
        Layer::Streams,
        Layer::Soundings,
        Layer::Dangers,
        Layer::Marks,
        Layer::Lights,
        Layer::Names,
        Layer::Overhead,
        Layer::OverheadLabels,
        Layer::Structures,
        Layer::Areas,
        Layer::AreaLabels,
    ];

    /// Its name in the tiles, the style and the chart index.
    pub const fn name(self) -> &'static str {
        match self {
            Layer::Under => "under",
            Layer::DepthAreas => "depare",
            Layer::Land => "lndare",
            Layer::Contours => "depcnt",
            Layer::Coastline => "coalne",
            Layer::Streams => "streams",
            Layer::Soundings => "soundg",
            Layer::Dangers => "dangers",
            Layer::Marks => "marks",
            Layer::Lights => "lights",
            Layer::Names => "names",
            Layer::Overhead => "overhead",
            Layer::OverheadLabels => "overhead-label",
            Layer::Structures => "structures",
            Layer::Areas => "areas",
            Layer::AreaLabels => "areas-label",
        }
    }

    /// The layer of a name read from the chart index; None for one this build doesn't know.
    pub fn from_name(name: &str) -> Option<Layer> {
        Layer::ALL.into_iter().find(|l| l.name() == name)
    }

    /// Its number in the tiles, its place in [`Layer::ALL`].
    pub const fn number(self) -> u8 {
        self as u8
    }

    /// Its fields and their TileJSON types, for the MBTiles metadata. Every layer may also
    /// have `minz` (Number): the zoom from SCAMIN below which it's hidden.
    pub const fn fields(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Layer::Under => &[
                ("drval1", "Number"),
                ("drval2", "Number"),
                ("tidal", "Number"),
                ("land", "Number"),
                ("from", "Number"),
            ],
            Layer::DepthAreas => &[
                ("drval1", "Number"),
                ("drval2", "Number"),
                ("tidal", "Number"),
                ("land", "Number"),
                ("from", "Number"),
            ],
            Layer::Streams => &[
                ("drval1", "Number"),
                ("drval2", "Number"),
                ("tidal", "Number"),
            ],
            Layer::Land | Layer::Coastline => &[],
            Layer::Contours => &[("valdco", "Number")],
            Layer::Soundings => &[("depth", "Number"), ("tidal", "Number")],
            Layer::Dangers => &[
                ("kind", "String"),
                ("depth", "Number"),
                ("watlev", "Number"),
                ("cat", "Number"),
                ("area", "Number"),
            ],
            Layer::Marks => MARK_FIELDS,
            Layer::Lights => &[("colour", "Number"), ("desc", "String")],
            Layer::Names => &[
                ("name", "String"),
                ("kind", "String"),
                ("conspicuous", "Boolean"),
                ("rank", "Number"),
            ],
            Layer::Overhead | Layer::OverheadLabels => OVERHEAD_FIELDS,
            Layer::Structures => &[("kind", "String"), ("watlev", "Number")],
            Layer::Areas | Layer::AreaLabels => AREA_FIELDS,
        }
    }
}

/// The fields of every buoy, beacon and daymark ("marks").
const MARK_FIELDS: &[(&str, &str)] = &[
    ("kind", "String"),
    ("cat", "String"),
    ("catlam", "Number"),
    ("catcam", "Number"),
    ("colour", "Number"),
    ("colour2", "Number"),
    ("shape", "Number"),
    ("icon", "String"),
    ("name", "String"),
];

/// A tile property the core reads back from the chart index: the tap's words, the
/// look-ahead and route planning. Its [`name`](Prop::name) is one of [`Layer::fields`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prop {
    /// What it is, in words ("wreck", "submarine cable", a mark's kind).
    Kind,
    /// A sounding's or a danger's depth.
    Depth,
    /// An overhead object's clearance.
    Clearance,
    /// Water level (S-57 WATLEV): always under, covers and uncovers, always dry.
    Watlev,
    /// A depth area's shoal and deep ends (S-57 DRVAL1, DRVAL2).
    Drval1,
    Drval2,
    /// An area's symbol in the sprite.
    Symbol,
    /// A mark's icon in the sprite.
    Icon,
    /// Category (S-57 CATxxx): text on a mark, a number on a danger.
    Cat,
    /// An area symbol's direction.
    Orient,
    /// A danger drawn as an area.
    Area,
}

impl Prop {
    pub const ALL: [Prop; 11] = [
        Prop::Kind,
        Prop::Depth,
        Prop::Clearance,
        Prop::Watlev,
        Prop::Drval1,
        Prop::Drval2,
        Prop::Symbol,
        Prop::Icon,
        Prop::Cat,
        Prop::Orient,
        Prop::Area,
    ];

    /// Its name in the tiles and the chart index.
    pub const fn name(self) -> &'static str {
        match self {
            Prop::Kind => "kind",
            Prop::Depth => "depth",
            Prop::Clearance => "clr",
            Prop::Watlev => "watlev",
            Prop::Drval1 => "drval1",
            Prop::Drval2 => "drval2",
            Prop::Symbol => "symbol",
            Prop::Icon => "icon",
            Prop::Cat => "cat",
            Prop::Orient => "orient",
            Prop::Area => "area",
        }
    }
}

/// The fields of areas (restricted, anchorage, traffic separation...) and their symbols.
const AREA_FIELDS: &[(&str, &str)] = &[
    ("kind", "String"),
    ("symbol", "String"),
    ("orient", "Number"),
];

/// The fields of what a mast can hit ("overhead"), and of their labels ("overhead-label").
const OVERHEAD_FIELDS: &[(&str, &str)] = &[
    ("kind", "String"),
    ("clr", "Number"),
    ("clr_open", "Number"),
    ("opening", "Boolean"),
    ("power", "Boolean"),
    ("radar", "Boolean"),
];

/// Depths of all depth contours in the cell, sorted. The app picks the safety contour
/// from these: the shallowest contour at or deeper than the user's safety depth.
pub fn contour_values(cell: &Cell) -> Vec<f64> {
    let mut v: Vec<f64> = cell
        .features
        .iter()
        .filter(|f| f.class == Some("DEPCNT"))
        .filter_map(|f| f.number("VALDCO"))
        .collect();
    v.sort_by(f64::total_cmp);
    v.dedup();
    v
}

/// An area class in a word ("restricted", "tss lane"), or None if it isn't one we draw.
pub fn area_kind(class: &str) -> Option<&'static str> {
    Some(match class {
        "RESARE" => "restricted",
        "ACHARE" | "ACHBRT" => "anchorage",
        "CBLARE" => "cable area",
        "PIPARE" => "pipeline area",
        "CTNARE" => "caution",
        "FAIRWY" => "fairway",
        "MARCUL" => "marine farm",
        "MIPARE" => "military",
        "DMPGRD" => "dumping ground",
        "PRCARE" => "precautionary",
        "TSSLPT" => "tss lane",
        "TSEZNE" => "separation zone",
        "TSSBND" => "tss boundary",
        "TSELNE" => "separation line",
        "TSSRON" => "roundabout",
        "ISTZNE" => "inshore traffic zone",
        "DWRTPT" => "deep-water route",
        "TWRTPT" => "two-way route",
        "FERYRT" => "ferry route",
        "CBLSUB" => "submarine cable",
        "PIPSOL" => "submarine pipeline",
        _ => return None,
    })
}

/// The restrictions of an area (RESTRN codes).
pub fn restrictions(f: &Feature) -> Vec<i64> {
    f.attr("RESTRN")
        .unwrap_or("")
        .split(',')
        .filter_map(|c| c.trim().parse().ok())
        .collect()
}

/// A harbour structure in a word, from its class and category (CATSLC, CATMOR, CATPLE).
pub fn structure_kind(f: &Feature) -> &'static str {
    match f.class.unwrap_or("") {
        "SLCONS" => match int(f, "CATSLC") {
            1 => "breakwater",
            2 => "groin",
            3 => "mole",
            4 | 5 => "pier",
            6 | 15 | 16 => "wharf",
            7 => "training wall",
            8 => "riprap",
            9 => "revetment",
            10 => "seawall",
            11 => "landing steps",
            12 | 17 => "ramp",
            13 => "slipway",
            14 => "fender",
            _ => "shoreline construction",
        },
        "PONTON" => "pontoon",
        "FLODOC" => "floating dock",
        "HULKES" => "hulk",
        "CAUSWY" => "causeway",
        "DRYDOC" => "dry dock",
        "DAMCON" => "dam",
        "GATCON" => "gate",
        "MORFAC" => match int(f, "CATMOR") {
            1 => "dolphin",
            2 => "deviation dolphin",
            3 => "bollard",
            4 => "tie-up wall",
            5 => "post",
            6 => "mooring chain",
            7 => "mooring buoy",
            _ => "mooring",
        },
        _ => match int(f, "CATPLE") {
            1 => "stake",
            3 => "post",
            4 => "tripod",
            _ => "pile",
        },
    }
}

/// The height a mast must stay under (metres): a closed opening bridge's clearance, a power
/// line's safe clearance (electricity can jump to a mast that comes close) if lower than the
/// wires' own, else the vertical clearance (VERCLR). None if the chart doesn't say.
pub fn clearance(f: &Feature) -> Option<f64> {
    mast_limit(
        f.class.unwrap_or(""),
        opening_bridge(f),
        f.number("VERCSA"),
        f.number("VERCLR"),
        f.number("VERCCL"),
    )
}

/// The one rule for [`clearance`], over the attributes, which the map, the look-ahead and the
/// tap panel all use: a closed opening bridge's VERCCL (else its VERCLR); none under a pylon
/// (VERCLR on one is the height of the thing it carries); else the lower of VERCSA and VERCLR.
pub fn mast_limit(
    class: &str,
    opening: bool,
    vercsa: Option<f64>,
    verclr: Option<f64>,
    verccl: Option<f64>,
) -> Option<f64> {
    match class {
        "BRIDGE" if opening => verccl.or(verclr),
        "PYLONS" => None,
        _ => match (vercsa, verclr) {
            (Some(s), Some(c)) => Some(s.min(c)),
            (s, c) => s.or(c),
        },
    }
}

/// An opening bridge (CATBRG: opening, swing, lifting, bascule, draw), or one charted with a
/// clearance closed.
pub fn opening_bridge(f: &Feature) -> bool {
    opening_bridge_attrs(f.attr("CATBRG"), f.attr("VERCCL"))
}

/// [`opening_bridge`] from the raw CATBRG and VERCCL (the tap explains from the index).
pub fn opening_bridge_attrs(catbrg: Option<&str>, verccl: Option<&str>) -> bool {
    verccl.is_some_and(|v| !v.trim().is_empty())
        || catbrg
            .unwrap_or("")
            .split(',')
            .any(|c| matches!(c.trim(), "2" | "3" | "4" | "5" | "7"))
}

fn int(f: &Feature, attr: &str) -> i64 {
    f.attr(attr)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

/// Each buoy, beacon and daymark class: its kind, category and shape attribute.
const MARKS: [(&str, &str, &str, &str); 12] = [
    ("BOYLAT", "buoy", "lateral", "BOYSHP"),
    ("BOYCAR", "buoy", "cardinal", "BOYSHP"),
    ("BOYISD", "buoy", "isolated_danger", "BOYSHP"),
    ("BOYSAW", "buoy", "safe_water", "BOYSHP"),
    ("BOYSPP", "buoy", "special", "BOYSHP"),
    ("BOYINB", "buoy", "installation", "BOYSHP"),
    ("BCNLAT", "beacon", "lateral", "BCNSHP"),
    ("BCNCAR", "beacon", "cardinal", "BCNSHP"),
    ("BCNISD", "beacon", "isolated_danger", "BCNSHP"),
    ("BCNSAW", "beacon", "safe_water", "BCNSHP"),
    ("BCNSPP", "beacon", "special", "BCNSHP"),
    ("DAYMAR", "daymark", "daymark", "TOPSHP"),
];

/// A buoy, beacon or daymark class: (kind, category, its shape attribute).
fn mark(class: &str) -> Option<(&'static str, &'static str, &'static str)> {
    MARKS
        .iter()
        .find(|m| m.0 == class)
        .map(|&(_, kind, cat, shape)| (kind, cat, shape))
}

impl crate::pack::Pack for MarkSymbol {
    fn put(&self, out: &mut Vec<u8>) {
        let MarkSymbol {
            kind,
            cat,
            shape,
            colours,
            pattern,
            catcam,
        } = self;
        kind.to_string().put(out);
        cat.to_string().put(out);
        shape.put(out);
        colours.put(out);
        pattern.put(out);
        catcam.put(out);
    }

    fn take(from: &mut &[u8]) -> Option<Self> {
        let (kind, cat) = <(String, String)>::take(from)?;
        let &(_, kind, cat, _) = MARKS.iter().find(|m| m.1 == kind && m.2 == cat)?;
        Some(MarkSymbol {
            kind,
            cat,
            shape: u8::take(from)?,
            colours: Vec::take(from)?,
            pattern: u8::take(from)?,
            catcam: u8::take(from)?,
        })
    }
}

/// The symbol of a buoy, beacon or daymark feature, if it is one.
pub fn mark_symbol(f: &Feature) -> Option<MarkSymbol> {
    let (kind, cat, shape_attr) = mark(f.class?)?;
    let small = |attr: &str| u8::try_from(int(f, attr)).unwrap_or(0);
    Some(MarkSymbol {
        kind,
        cat,
        shape: small(shape_attr),
        colours: f
            .attr("COLOUR")
            .unwrap_or("")
            .split(',')
            .filter_map(|c| c.trim().parse().ok())
            .collect(),
        pattern: f
            .attr("COLPAT")
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0),
        catcam: small("CATCAM"),
    })
}

/// Every distinct mark symbol in `cells`, for the chart set's sprite.
pub fn mark_symbols(cells: &[Cell]) -> Vec<MarkSymbol> {
    let mut all: Vec<MarkSymbol> = cells
        .iter()
        .flat_map(|c| &c.features)
        .filter(|f| matches!(f.geometry, Geometry::Point(_)))
        .filter_map(mark_symbol)
        .collect();
    all.sort();
    all.dedup();
    all
}

/// The n-th colour (0 = the main one) of COLOUR, a list such as "3" or "2,6"; 0 if none.
fn colour(f: &Feature, n: usize) -> i64 {
    f.attr("COLOUR")
        .and_then(|v| v.split(',').nth(n))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

/// The usual chart abbreviation of a light, e.g. "Fl(2) R 6s" (character, group,
/// colours, period), from LITCHR, SIGGRP, COLOUR and SIGPER.
pub fn light_description(f: &Feature) -> String {
    light_abbreviation(|acronym| f.attr(acronym))
}

/// [`light_description`] from any attribute lookup (the object index has the attributes
/// as JSON, not as a [`Feature`]: explain.rs).
pub fn light_abbreviation<'a>(attr: impl Fn(&str) -> Option<&'a str>) -> String {
    let number = |a: &str| attr(a).and_then(|v| v.trim().parse::<f64>().ok());
    let character = match number("LITCHR").map_or(0, |v| v as i64) {
        1 => "F",
        2 => "Fl",
        3 => "LFl",
        4 => "Q",
        5 => "VQ",
        6 => "UQ",
        7 => "Iso",
        8 => "Oc",
        9 => "IQ",
        10 => "IVQ",
        11 => "IUQ",
        12 => "Mo",
        _ => "",
    };
    // "(1)" is the default group: charts leave it out.
    let group = attr("SIGGRP")
        .filter(|g| !matches!(g.trim(), "" | "()" | "(1)"))
        .unwrap_or("");
    let colours: String = attr("COLOUR")
        .unwrap_or("")
        .split(',')
        .filter_map(|c| match c.trim() {
            "1" => Some("W"),
            "3" => Some("R"),
            "4" => Some("G"),
            "6" => Some("Y"),
            "5" => Some("Bu"),
            "11" => Some("Or"),
            _ => None,
        })
        .collect();
    let period = number("SIGPER")
        .map(|p| format!("{}s", trim_number(p)))
        .unwrap_or_default();
    [format!("{character}{group}"), colours, period]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn trim_number(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::items::{is_island_name, island_label_zoom};
    use super::*;
    use crate::Pos;
    use crate::tile::{Item, Shape, Value};
    fn feature(attrs: &[(&'static str, &str)]) -> Feature {
        Feature {
            code: 75,
            other: vec![],
            class: Some("LIGHTS"),
            attrs: attrs.iter().map(|(k, v)| (*k, (*v).to_string())).collect(),
            geometry: Geometry::None,
        }
    }
    fn item_of(
        class: &'static str,
        code: u16,
        attrs: &[(&'static str, &str)],
        geometry: Geometry,
    ) -> Item {
        let cell = Cell {
            sounding_datum: 12,
            vertical_datum: 12,
            features: vec![Feature {
                code,
                other: vec![],
                class: Some(class),
                attrs: attrs.iter().map(|(k, v)| (*k, (*v).to_string())).collect(),
                geometry,
            }],
            id: Default::default(),
            scale: 12_000,
        };
        let mut items = items(&cell, 10..=16);
        // The object itself, not its label's point (a_cable_is_labelled_at_its_middle).
        items.retain(|i| i.layer != Layer::OverheadLabels);
        assert_eq!(items.len(), 1, "{class}");
        items.remove(0)
    }
    fn prop<'a>(item: &'a Item, key: &str) -> Option<&'a Value> {
        item.properties
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }
    fn items_of(cell: &Cell) -> Vec<Item> {
        items(cell, 10..=16)
    }

    #[test]
    fn layers_and_props_read_back_by_name() {
        for (i, l) in Layer::ALL.into_iter().enumerate() {
            assert_eq!(usize::from(l.number()), i);
            assert_eq!(Layer::from_name(l.name()), Some(l));
        }
        assert_eq!(Layer::from_name("something new"), None);
        for p in Prop::ALL {
            assert!(
                Layer::ALL
                    .iter()
                    .any(|l| l.fields().iter().any(|(f, _)| *f == p.name())),
                "{p:?}"
            );
        }
    }

    #[test]
    fn light_descriptions() {
        let f = feature(&[
            ("LITCHR", "2"),
            ("SIGGRP", "(1)"),
            ("COLOUR", "4"),
            ("SIGPER", "4"),
        ]);
        assert_eq!(light_description(&f), "Fl G 4s");
        let f = feature(&[
            ("LITCHR", "2"),
            ("SIGGRP", "(2)"),
            ("COLOUR", "3"),
            ("SIGPER", "6"),
        ]);
        assert_eq!(light_description(&f), "Fl(2) R 6s");
        let f = feature(&[("LITCHR", "1"), ("COLOUR", "6")]);
        assert_eq!(light_description(&f), "F Y");
        let f = feature(&[("LITCHR", "8"), ("COLOUR", "1,3,4"), ("SIGPER", "2.5")]);
        assert_eq!(light_description(&f), "Oc WRG 2.5s");
    }

    #[test]
    fn a_depth_area_says_whether_the_tide_applies() {
        let cell = |datum| Cell {
            sounding_datum: datum,
            vertical_datum: 12,
            features: vec![Feature {
                code: 42,
                other: vec![],
                class: Some("DEPARE"),
                attrs: vec![("DRVAL1", "-2".to_string()), ("DRVAL2", "0".to_string())],
                geometry: Geometry::Area(vec![vec![
                    Pos { lon: 0.0, lat: 0.0 },
                    Pos { lon: 1.0, lat: 0.0 },
                    Pos { lon: 1.0, lat: 1.0 },
                    Pos { lon: 0.0, lat: 0.0 },
                ]]),
            }],
            id: Default::default(),
            scale: 12_000,
        };
        let tidal = |datum| {
            let cell = cell(datum);
            items(&cell, 14..=14)
                .iter()
                .any(|i| i.layer == Layer::DepthAreas && prop(i, "tidal").is_some())
        };
        assert!(tidal(12), "MLLW");
        assert!(!tidal(24), "a local datum");
    }

    #[test]
    fn a_depth_area_on_a_local_datum_is_judged_from_inside_it() {
        // A local datum area (a lake's), and a depth area in it whose first corner pokes just
        // past its edge, as a shoreline drawn twice does. Its first corner said "tidal".
        let square = |w: f64, s: f64, e: f64, n: f64| {
            vec![
                Pos { lon: w, lat: s },
                Pos { lon: e, lat: s },
                Pos { lon: e, lat: n },
                Pos { lon: w, lat: n },
                Pos { lon: w, lat: s },
            ]
        };
        let cell = Cell {
            sounding_datum: 12,
            vertical_datum: 16,
            features: vec![
                Feature {
                    code: 307,
                    other: vec![],
                    class: Some("M_SDAT"),
                    attrs: vec![("VERDAT", "24".to_string())],
                    geometry: Geometry::Area(vec![square(0.0, 0.0, 2.0, 2.0)]),
                },
                Feature {
                    code: 42,
                    other: vec![],
                    class: Some("DEPARE"),
                    attrs: vec![("DRVAL1", "0".to_string()), ("DRVAL2", "5".to_string())],
                    geometry: Geometry::Area(vec![vec![
                        Pos {
                            lon: 2.0001,
                            lat: 1.0,
                        },
                        Pos { lon: 1.0, lat: 1.5 },
                        Pos { lon: 1.0, lat: 0.5 },
                        Pos {
                            lon: 2.0001,
                            lat: 1.0,
                        },
                    ]]),
                },
            ],
            id: Default::default(),
            scale: 12_000,
        };
        let items = items(&cell, 14..=14);
        let depare = items.iter().find(|i| i.layer == Layer::DepthAreas).unwrap();
        assert!(prop(depare, "tidal").is_none());
    }

    #[test]
    fn a_sounding_says_whether_the_tide_applies() {
        let cell = |datum| Cell {
            sounding_datum: datum,
            vertical_datum: 12,
            features: vec![Feature {
                code: 129,
                other: vec![],
                class: Some("SOUNDG"),
                attrs: Default::default(),
                geometry: Geometry::Soundings(vec![(Pos { lon: 0.0, lat: 0.0 }, 5.0)]),
            }],
            id: Default::default(),
            scale: 12_000,
        };
        let tidal = |datum| {
            let cell = cell(datum);
            let items = items(&cell, 14..=14);
            items.iter().any(|i| prop(i, "tidal").is_some())
        };
        assert!(tidal(12), "MLLW");
        assert!(!tidal(24), "a local datum");
    }

    #[test]
    fn every_buoy_and_beacon_is_a_mark() {
        let p = Geometry::Point(Pos {
            lon: -122.4,
            lat: 47.6,
        });
        for (class, code, kind, cat) in [
            ("BOYCAR", 14, "buoy", "cardinal"),
            ("BOYSPP", 19, "buoy", "special"),
            ("BCNSPP", 9, "beacon", "special"),
            ("BCNISD", 6, "beacon", "isolated_danger"),
            ("DAYMAR", 39, "daymark", "daymark"),
        ] {
            let item = item_of(
                class,
                code,
                &[("COLOUR", "2,6"), ("CATCAM", "1")],
                p.clone(),
            );
            assert_eq!(item.layer, Layer::Marks);
            assert_eq!(prop(&item, "kind"), Some(&Value::Text(kind.into())));
            assert_eq!(prop(&item, "cat"), Some(&Value::Text(cat.into())));
            assert_eq!(prop(&item, "colour"), Some(&Value::Int(2)));
            assert_eq!(prop(&item, "colour2"), Some(&Value::Int(6)));
        }
    }

    #[test]
    fn dangers_keep_their_depth_and_water_level() {
        let p = Geometry::Point(Pos {
            lon: -122.4,
            lat: 47.6,
        });
        let rock = item_of(
            "UWTROC",
            153,
            &[("VALSOU", "1.5"), ("WATLEV", "3")],
            p.clone(),
        );
        assert_eq!(rock.layer, Layer::Dangers);
        assert_eq!(prop(&rock, "kind"), Some(&Value::Text("rock".into())));
        assert_eq!(prop(&rock, "depth"), Some(&Value::Number(1.5)));
        assert_eq!(prop(&rock, "watlev"), Some(&Value::Int(3)));
        // Not inside any depth area in this cell: no area field.
        assert_eq!(prop(&rock, "area"), None);
        // No depth known: no depth field (the style treats it as dangerous).
        let wreck = item_of("WRECKS", 159, &[("CATWRK", "2")], p);
        assert_eq!(prop(&wreck, "depth"), None);
        assert_eq!(prop(&wreck, "cat"), Some(&Value::Int(2)));
        // An obstruction area (e.g. foul ground) stays an area.
        let ring = vec![
            Pos { lon: 0.0, lat: 0.0 },
            Pos {
                lon: 0.001,
                lat: 0.0,
            },
            Pos {
                lon: 0.001,
                lat: 0.001,
            },
            Pos { lon: 0.0, lat: 0.0 },
        ];
        let area = item_of("OBSTRN", 86, &[], Geometry::Area(vec![ring]));
        assert!(matches!(area.shape, Shape::Area(_)));
    }

    #[test]
    fn dangers_know_the_depth_around_them() {
        let square = |x: f64, drval1: &str| Feature {
            code: 42,
            other: vec![],
            class: Some("DEPARE"),
            attrs: vec![("DRVAL1", drval1.to_string())],
            geometry: Geometry::Area(vec![vec![
                Pos { lon: x, lat: 0.0 },
                Pos {
                    lon: x + 1.0,
                    lat: 0.0,
                },
                Pos {
                    lon: x + 1.0,
                    lat: 1.0,
                },
                Pos { lon: x, lat: 1.0 },
                Pos { lon: x, lat: 0.0 },
            ]]),
        };
        let rock = |lon: f64| Feature {
            code: 153,
            other: vec![],
            class: Some("UWTROC"),
            attrs: vec![("VALSOU", "1.0".to_string())],
            geometry: Geometry::Point(Pos { lon, lat: 0.5 }),
        };
        let cell = Cell {
            sounding_datum: 12,
            vertical_datum: 12,
            features: vec![
                square(0.0, "20"),
                square(2.0, "2"),
                rock(0.5),
                rock(2.5),
                rock(5.0),
            ],
            id: Default::default(),
            scale: 12_000,
        };
        let all = items(&cell, 10..=16);
        let areas: Vec<Option<&Value>> = all
            .iter()
            .filter(|i| i.layer == Layer::Dangers)
            .map(|i| prop(i, "area"))
            .collect();
        // In 20 m water, in 2 m water, outside any depth area.
        assert_eq!(
            areas,
            [Some(&Value::Number(20.0)), Some(&Value::Number(2.0)), None]
        );
    }

    #[test]
    fn lights_at_one_spot_share_one_description() {
        let light = |attrs: &[(&'static str, &str)]| Feature {
            code: 75,
            other: vec![],
            class: Some("LIGHTS"),
            attrs: attrs.iter().map(|(k, v)| (*k, (*v).to_string())).collect(),
            geometry: Geometry::Point(Pos {
                lon: -122.3,
                lat: 47.6,
            }),
        };
        let cell = Cell {
            sounding_datum: 12,
            vertical_datum: 12,
            features: vec![
                light(&[("LITCHR", "2"), ("COLOUR", "1"), ("SIGPER", "4")]),
                light(&[("LITCHR", "4"), ("COLOUR", "6"), ("SIGPER", "1")]),
            ],
            id: Default::default(),
            scale: 12_000,
        };
        let all = items(&cell, 10..=16);
        let descs: Vec<Option<&Value>> = all.iter().map(|i| prop(i, "desc")).collect();
        assert_eq!(
            descs,
            [
                Some(&Value::Text("Fl W 4s\nQ Y 1s".into())),
                Some(&Value::Text(String::new()))
            ]
        );
    }

    #[test]
    fn named_areas_and_landmarks_become_names() {
        let ring = vec![
            Pos { lon: 0.0, lat: 0.0 },
            Pos {
                lon: 0.01,
                lat: 0.0,
            },
            Pos {
                lon: 0.01,
                lat: 0.01,
            },
            Pos {
                lon: 0.0,
                lat: 0.01,
            },
            Pos { lon: 0.0, lat: 0.0 },
        ];
        let sea = item_of(
            "SEAARE",
            119,
            &[("OBJNAM", "Gulf of America"), ("SCAMIN", "89999")],
            Geometry::Area(vec![ring.clone()]),
        );
        assert_eq!(sea.layer, Layer::Names);
        assert!(matches!(&sea.shape, Shape::Points(p) if p.len() == 1));
        // As the app shows it (names.rs).
        assert_eq!(
            prop(&sea, "name"),
            Some(&Value::Text("Gulf of Mexico".into()))
        );
        assert_eq!(prop(&sea, "kind"), Some(&Value::Text("sea".into())));
        let tower = item_of(
            "LNDMRK",
            74,
            &[("OBJNAM", "Space Needle"), ("CONVIS", "1")],
            Geometry::Point(Pos {
                lon: -122.35,
                lat: 47.62,
            }),
        );
        assert_eq!(prop(&tower, "kind"), Some(&Value::Text("landmark".into())));
        assert_eq!(prop(&tower, "conspicuous"), Some(&Value::Bool(true)));
        // A town on the list of cities says how well known it is; another has nothing to say.
        let town = |name| {
            let at = Pos {
                lon: -122.33,
                lat: 47.6,
            };
            item_of("BUAARE", 11, &[("OBJNAM", name)], Geometry::Point(at))
        };
        assert_eq!(prop(&town("Seattle"), "rank"), Some(&Value::Int(2)));
        assert_eq!(prop(&town("Friday Harbor"), "rank"), None);
        // An island's name is on its land area: drawn, and named as land.
        let land = |attrs: &[(&'static str, &str)]| Cell {
            sounding_datum: 12,
            vertical_datum: 12,
            features: vec![Feature {
                code: 71,
                other: vec![],
                class: Some("LNDARE"),
                attrs: attrs.iter().map(|(k, v)| (*k, (*v).to_string())).collect(),
                geometry: Geometry::Area(vec![ring.clone()]),
            }],
            id: Default::default(),
            scale: 12_000,
        };
        let island = items(&land(&[("OBJNAM", "Whidbey Island")]), 10..=16);
        assert!(island.iter().any(|i| i.layer == Layer::Land));
        let name = island.iter().find(|i| i.layer == Layer::Names).unwrap();
        assert_eq!(
            prop(name, "name"),
            Some(&Value::Text("Whidbey Island".into()))
        );
        assert_eq!(prop(name, "kind"), Some(&Value::Text("land".into())));
        // Without a name, or the mainland's or a rock's, only the land.
        for attrs in [
            &[][..],
            &[("OBJNAM", "Washington")],
            &[("OBJNAM", "Gull Rock")],
        ] {
            assert!(
                items(&land(attrs), 10..=16)
                    .iter()
                    .all(|i| i.layer != Layer::Names)
            );
        }
        for name in [
            "San Juan Islands",
            "Isle Royale",
            "Key Largo",
            "Black Betsy Keys",
            "Whale Cay",
            "Cayo Coco",
            "Isla Guadalupe",
            "Martha's Vineyard",
        ] {
            assert!(is_island_name(name), "{name}");
        }
        // A 0.01 degree island (about 0.6 nm) at the equator: 80 px across from zoom 12.5.
        assert!(matches!(prop(name, "minz"), Some(Value::Number(z)) if (z - 12.46).abs() < 0.01));
        assert!((island_label_zoom(std::slice::from_ref(&ring), 0.0) - 12.46).abs() < 0.01);
        for name in [
            "Islandview",
            "Point Wells",
            "Keystone",
            "New York City",
            "Rhode Island",
        ] {
            assert!(!is_island_name(name), "{name}");
        }
    }

    #[test]
    fn what_a_mast_can_hit_keeps_its_clearance() {
        let line = || {
            Geometry::Lines(vec![vec![
                Pos { lon: 0.0, lat: 0.0 },
                Pos {
                    lon: 0.01,
                    lat: 0.0,
                },
            ]])
        };
        let bridge = item_of("BRIDGE", 11, &[("CATBRG", "1"), ("VERCLR", "12.2")], line());
        assert_eq!(bridge.layer, Layer::Overhead);
        assert_eq!(prop(&bridge, "clr"), Some(&Value::Number(12.2)));
        assert_eq!(prop(&bridge, "opening"), None);
        // An opening bridge: the mast must clear it closed.
        let bascule = item_of(
            "BRIDGE",
            11,
            &[("CATBRG", "5"), ("VERCCL", "7.6"), ("VERCOP", "40")],
            line(),
        );
        assert_eq!(prop(&bascule, "clr"), Some(&Value::Number(7.6)));
        assert_eq!(prop(&bascule, "clr_open"), Some(&Value::Number(40.0)));
        assert_eq!(prop(&bascule, "opening"), Some(&Value::Bool(true)));
        // A power line: its safe clearance, lower than the wires.
        let power = item_of(
            "CBLOHD",
            21,
            &[("CATCBL", "1"), ("VERCLR", "30"), ("VERCSA", "25")],
            line(),
        );
        assert_eq!(prop(&power, "clr"), Some(&Value::Number(25.0)));
        assert_eq!(prop(&power, "power"), Some(&Value::Bool(true)));
    }

    #[test]
    fn areas_get_their_symbol() {
        let square = || {
            Geometry::Area(vec![vec![
                Pos { lon: 0.0, lat: 0.0 },
                Pos {
                    lon: 0.01,
                    lat: 0.0,
                },
                Pos {
                    lon: 0.01,
                    lat: 0.01,
                },
                Pos {
                    lon: 0.0,
                    lat: 0.01,
                },
                Pos { lon: 0.0, lat: 0.0 },
            ]])
        };
        let all = |class: &'static str, code, attrs: &[(&'static str, &str)]| {
            let cell = Cell {
                sounding_datum: 12,
                vertical_datum: 16,
                features: vec![Feature {
                    code,
                    other: vec![],
                    class: Some(class),
                    attrs: attrs.iter().map(|(k, v)| (*k, (*v).to_string())).collect(),
                    geometry: square(),
                }],
                id: Default::default(),
                scale: 12_000,
            };
            items(&cell, 10..=16)
        };
        let symbol = |items: &[Item]| {
            items
                .iter()
                .find(|i| i.layer == Layer::AreaLabels)
                .and_then(|i| prop(i, "symbol").cloned())
        };
        // A cable area: the outline and its symbol.
        let cable = all("CBLARE", 20, &[("RESTRN", "2,6,24")]);
        assert!(cable.iter().any(|i| i.layer == Layer::Areas));
        assert_eq!(symbol(&cable), Some(Value::Text("ar-cable".into())));
        // Entry prohibited wins over anchoring prohibited.
        let no_entry = all("RESARE", 112, &[("RESTRN", "1,7")]);
        assert_eq!(symbol(&no_entry), Some(Value::Text("ar-entry-no".into())));
        let no_anchor = all("RESARE", 112, &[("RESTRN", "1")]);
        assert_eq!(symbol(&no_anchor), Some(Value::Text("ar-anchor-no".into())));
        assert_eq!(
            symbol(&all("RESARE", 112, &[])),
            Some(Value::Text("ar-info".into()))
        );
        // A lane: an arrow along its traffic, carrying the direction.
        let lane = all("TSSLPT", 148, &[("ORIENT", "135")]);
        let arrow = lane.iter().find(|i| i.layer == Layer::AreaLabels).unwrap();
        assert_eq!(prop(arrow, "orient"), Some(&Value::Number(135.0)));
        // About 1.1 km long, the arrows 2 km apart: at most one, maybe none.
        assert!(matches!(&arrow.shape, Shape::Points(p) if p.len() <= 1));
        // A separation zone: shaded, no symbol.
        let zone = all("TSEZNE", 150, &[]);
        assert_eq!(symbol(&zone), None);
        // Its area, and no edge: the test square is all meridians and parallels.
        assert_eq!(zone.len(), 1);
        // A precautionary area is part of a scheme only where it touches one.
        let feature = |class: &'static str, code| Feature {
            code,
            other: vec![],
            class: Some(class),
            attrs: vec![],
            geometry: square(),
        };
        let scheme = |features| {
            let cell = Cell {
                sounding_datum: 12,
                vertical_datum: 16,
                features,
                id: Default::default(),
                scale: 12_000,
            };
            items(&cell, 10..=16)
                .iter()
                .find(|i| {
                    i.layer == Layer::Areas
                        && prop(i, "kind") == Some(&Value::Text("precautionary".into()))
                })
                .map(|i| prop(i, "scheme").is_some())
        };
        assert_eq!(
            scheme(vec![feature("PRCARE", 96), feature("TSSLPT", 148)]),
            Some(true)
        );
        assert_eq!(scheme(vec![feature("PRCARE", 96)]), Some(false));
        // It shows at every zoom its chart covers, whatever its SCAMIN.
        let circle = all("PRCARE", 96, &[("SCAMIN", "499999")]);
        assert!(!circle.is_empty() && circle.iter().all(|i| prop(i, "minz").is_none()));
    }

    #[test]
    fn harbour_structures_say_what_they_are() {
        let p = Geometry::Point(Pos {
            lon: -122.4,
            lat: 47.6,
        });
        let dolphin = item_of("MORFAC", 84, &[("CATMOR", "1")], p.clone());
        assert_eq!(dolphin.layer, Layer::Structures);
        assert_eq!(prop(&dolphin, "kind"), Some(&Value::Text("dolphin".into())));
        let line = Geometry::Lines(vec![vec![
            Pos { lon: 0.0, lat: 0.0 },
            Pos {
                lon: 0.01,
                lat: 0.0,
            },
        ]]);
        let breakwater = item_of(
            "SLCONS",
            122,
            &[("CATSLC", "1"), ("WATLEV", "3")],
            line.clone(),
        );
        assert_eq!(
            prop(&breakwater, "kind"),
            Some(&Value::Text("breakwater".into()))
        );
        assert_eq!(prop(&breakwater, "watlev"), Some(&Value::Int(3)));
        let pile = item_of("PILPNT", 90, &[("CATPLE", "3")], p);
        assert_eq!(prop(&pile, "kind"), Some(&Value::Text("post".into())));
        let pontoon = item_of("PONTON", 95, &[], line);
        assert_eq!(prop(&pontoon, "kind"), Some(&Value::Text("pontoon".into())));
    }

    #[test]
    fn a_dredged_area_is_a_depth_area() {
        let square = || {
            Geometry::Area(vec![vec![
                Pos { lon: 0.0, lat: 0.0 },
                Pos {
                    lon: 0.01,
                    lat: 0.0,
                },
                Pos {
                    lon: 0.01,
                    lat: 0.01,
                },
                Pos { lon: 0.0, lat: 0.0 },
            ]])
        };
        let channel = item_of("DRGARE", 46, &[("DRVAL1", "7.7")], square());
        assert_eq!(channel.layer, Layer::DepthAreas);
        assert_eq!(prop(&channel, "drval1"), Some(&Value::Number(7.7)));
        assert_eq!(prop(&channel, "drval2"), Some(&Value::Number(7.7)));
        // Depth not charted: as shallow as can be.
        let unknown = item_of("DRGARE", 46, &[], square());
        assert_eq!(prop(&unknown, "drval1"), Some(&Value::Number(0.0)));
    }

    #[test]
    fn a_cable_is_labelled_at_its_middle() {
        let cell = Cell {
            sounding_datum: 12,
            vertical_datum: 16,
            features: vec![Feature {
                code: 21,
                other: vec![],
                class: Some("CBLOHD"),
                attrs: vec![("VERCLR", "14".to_string())],
                geometry: Geometry::Lines(vec![vec![
                    Pos { lon: 0.0, lat: 0.0 },
                    Pos {
                        lon: 0.01,
                        lat: 0.0,
                    },
                    Pos {
                        lon: 0.03,
                        lat: 0.0,
                    },
                ]]),
            }],
            id: Default::default(),
            scale: 12_000,
        };
        let items = items(&cell, 10..=16);
        let label = items
            .iter()
            .find(|i| i.layer == Layer::OverheadLabels)
            .unwrap();
        let Shape::Points(p) = &label.shape else {
            panic!("{:?}", label.shape)
        };
        assert!((p[0].lon - 0.015).abs() < 1e-9, "{p:?}");
        assert_eq!(prop(label, "clr"), Some(&Value::Number(14.0)));
        // Without a clearance, no label.
        let mut bare = cell.clone();
        bare.features[0].attrs.clear();
        assert!(
            items_of(&bare)
                .iter()
                .all(|i| i.layer != Layer::OverheadLabels)
        );
    }

    #[test]
    fn a_town_in_pieces_gets_one_name() {
        let square = |w: f64, size: f64| {
            let p = |lon, lat| Pos { lon, lat };
            vec![
                p(w, 0.0),
                p(w + size, 0.0),
                p(w + size, size),
                p(w, size),
                p(w, 0.0),
            ]
        };
        let town = |ring| Feature {
            code: 13,
            other: vec![],
            class: Some("BUAARE"),
            attrs: vec![("OBJNAM", "Seattle".to_string())],
            geometry: Geometry::Area(vec![ring]),
        };
        let cell = Cell {
            sounding_datum: 12,
            vertical_datum: 12,
            features: vec![town(square(0.0, 0.01)), town(square(0.1, 0.03))],
            id: Default::default(),
            scale: 12_000,
        };
        let names: Vec<Item> = items(&cell, 10..=16);
        // The small piece (a ninth of the other) has no label.
        assert_eq!(names.len(), 1);
        // On the larger piece.
        assert!(matches!(&names[0].shape, Shape::Points(p) if p[0].lon > 0.1));
    }

    #[test]
    fn scamin_to_zoom() {
        // 1:29,999 at Seattle's latitude is a little over zoom 13.
        let f = feature(&[("SCAMIN", "29999")]);
        let z = scamin_zoom(&f, 47.68).unwrap();
        assert!((13.0..14.0).contains(&z), "{z}");
    }

    #[test]
    fn one_rule_for_the_height_a_mast_must_stay_under() {
        // A power line: the safe clearance, or the wires if charted lower (bad data, but the
        // lower is the one to trust).
        assert_eq!(
            mast_limit("CBLOHD", false, Some(20.0), Some(25.0), None),
            Some(20.0)
        );
        assert_eq!(
            mast_limit("CBLOHD", false, Some(20.0), Some(15.0), None),
            Some(15.0)
        );
        assert_eq!(
            mast_limit("CBLOHD", false, None, Some(15.0), None),
            Some(15.0)
        );
        // An opening bridge, closed; a fixed one.
        assert_eq!(
            mast_limit("BRIDGE", true, None, Some(30.0), Some(9.0)),
            Some(9.0)
        );
        assert_eq!(
            mast_limit("BRIDGE", false, None, Some(30.0), Some(9.0)),
            Some(30.0)
        );
        assert_eq!(mast_limit("PYLONS", false, None, Some(50.0), None), None);
        assert_eq!(mast_limit("PIPOHD", false, None, None, None), None);
    }
}
