//! A cell's features as tile items (`items`): one function per family of charted objects,
//! saying what of it is drawn, in which layer, with which raw values for the style.

use super::{
    Layer, area_kind, clearance, colour, int, light_description, mark, mark_symbol, opening_bridge,
    restrictions, structure_kind,
};
use crate::tile::{Item, Shape, Value};
use crate::{Cell, Feature, Geometry, Pos};

/// A town or sea area is often split into several areas with one name ("Seattle" three
/// times at zoom 11, pieces of it along chart borders): only the large pieces get a label,
/// those at least a quarter the size of the largest. The largest alone is not enough: in
/// US4WA1GK that is the part by Lake Washington, and downtown would have no name. The
/// features' indexes.
fn largest_named_areas(cell: &Cell) -> std::collections::HashSet<usize> {
    let mut pieces: Vec<((&str, &str), f64, usize)> = Vec::new();
    for (i, f) in cell.features.iter().enumerate() {
        let (Some(class @ ("SEAARE" | "LNDRGN" | "BUAARE" | "LNDARE")), Geometry::Area(rings)) =
            (f.class, &f.geometry)
        else {
            continue;
        };
        let Some(name) = f.attr("OBJNAM").map(str::trim).filter(|n| !n.is_empty()) else {
            continue;
        };
        let size = rings.first().map_or(0.0, |r| ring_area(r).abs());
        pieces.push(((class, name), size, i));
    }
    let mut largest: std::collections::HashMap<(&str, &str), f64> = Default::default();
    for (key, size, _) in &pieces {
        let entry = largest.entry(*key).or_insert(0.0);
        *entry = entry.max(*size);
    }
    pieces
        .into_iter()
        .filter(|(key, size, _)| *size * 4.0 >= largest.get(key).copied().unwrap_or(0.0))
        .map(|(_, _, i)| i)
        .collect()
}

/// The zoom from which an island is about [`ISLAND_LABEL_PX`] across on the screen: its outer
/// ring's widest way, east-west shrunk by the latitude (MapLibre's world is 512 px at zoom 0).
pub(super) fn island_label_zoom(rings: &[Vec<Pos>], lat: f64) -> f64 {
    let Some(ring) = rings.first().filter(|r| !r.is_empty()) else {
        return 0.0;
    };
    let (mut w, mut e, mut s, mut n) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in ring {
        (w, e, s, n) = (w.min(p.lon), e.max(p.lon), s.min(p.lat), n.max(p.lat));
    }
    // Rows are stretched by 1 / cos(latitude) in the map, so north-south counts more.
    let across = ((e - w) * lat.to_radians().cos()).max(n - s) / lat.to_radians().cos().max(0.05);
    if across <= 0.0 {
        return 30.0;
    }
    (ISLAND_LABEL_PX * 360.0 / (512.0 * across)).log2().max(0.0)
}

/// An island's name waits until the island is this many pixels across.
const ISLAND_LABEL_PX: f64 = 80.0;

/// A land area's name that is an island's: "Whidbey Island", "San Juan Islands", "Isle Royale",
/// "Strongtide Islet", "Key Largo", "Whale Cay", "Cayo Coco", "Isla Guadalupe". Not the mainland's
/// ("Washington") or a rock's ("Gull Rock"), or the state's: the charts write the island there as
/// "Rhode Island (Aquidneck Island)".
pub(super) fn is_island_name(name: &str) -> bool {
    if name == "Rhode Island" {
        return false;
    }
    // The two islands of NOAA's charts with a name of their own that are miles long.
    matches!(name, "Martha's Vineyard" | "Nomans Land")
        || name.split(|c: char| !c.is_alphabetic()).any(|w| {
            let w = w.to_ascii_lowercase();
            matches!(
                w.as_str(),
                "island"
                    | "islands"
                    | "isle"
                    | "isles"
                    | "islet"
                    | "islets"
                    | "key"
                    | "keys"
                    | "cay"
                    | "cays"
                    | "cayo"
                    | "cayos"
                    | "isla"
                    | "islas"
            )
        })
}

/// Shoelace area, in square degrees (only compared with each other).
fn ring_area(ring: &[Pos]) -> f64 {
    ring.windows(2)
        .filter_map(|w| match w {
            [a, b] => Some(a.lon * b.lat - b.lon * a.lat),
            _ => None,
        })
        .sum::<f64>()
        / 2.0
}

/// What every feature of a cell is read against while its items are made.
struct CellWide<'c> {
    cell: &'c Cell,
    /// The cell's middle latitude, for SCAMIN's zoom.
    lat: f64,
    /// The zooms asked for.
    minzoom: u8,
    maxzoom: u8,
    datums: Vec<crate::objects::DatumArea<'c>>,
    depth_areas: Vec<DepthArea<'c>>,
    /// Each light position's description.
    light_texts: std::collections::HashMap<(i64, i64), String>,
    /// The features whose name is shown (largest_named_areas).
    named: std::collections::HashSet<usize>,
    /// [west, south, east, north] of each traffic scheme part: its lanes, zones, lines,
    /// boundaries and roundabouts.
    scheme_boxes: Vec<[f64; 4]>,
}

/// Where one feature's items go.
struct Out<'o> {
    items: &'o mut Vec<Item>,
    /// Its SCAMIN as a fractional zoom, carried as "minz" so the style can fade it in.
    minz: Option<f64>,
    /// The first tile zoom it's in: its SCAMIN's, or the first one asked for.
    minzoom: u8,
    maxzoom: u8,
    /// Its index in the cell's features.
    source: usize,
}

impl Out<'_> {
    fn push(&mut self, layer: Layer, props: Vec<(&str, Value)>, shape: Shape) {
        let minz = self.minz;
        self.items.push(Item {
            layer,
            properties: props
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .chain(minz.map(|z| ("minz".to_string(), Value::Number(z))))
                .collect(),
            shape,
            minzoom: self.minzoom,
            maxzoom: self.maxzoom,
            source: self.source,
        });
    }
}

/// A point, line or area as it's drawn; None for the other geometries.
fn plain_shape(geometry: &Geometry) -> Option<Shape> {
    match geometry {
        Geometry::Point(p) => Some(Shape::Points(vec![*p])),
        Geometry::Lines(lines) => Some(Shape::Lines(lines.clone())),
        Geometry::Area(rings) => Some(Shape::Area(rings.clone())),
        _ => None,
    }
}

/// Turn a cell's features into tile items, for the zoom levels in `zooms`. One function per
/// family of objects below; what each draws is said there.
pub fn items(cell: &Cell, zooms: std::ops::RangeInclusive<u8>) -> Vec<Item> {
    let wide = CellWide {
        cell,
        lat: centre_lat(cell),
        minzoom: *zooms.start(),
        maxzoom: *zooms.end(),
        datums: crate::objects::datum_areas(cell),
        depth_areas: depth_areas(cell),
        light_texts: light_descriptions(cell),
        named: largest_named_areas(cell),
        scheme_boxes: scheme_boxes(cell),
    };
    let mut described = std::collections::HashSet::new();
    let mut items = Vec::new();
    for (source, f) in cell.features.iter().enumerate() {
        let Some(class) = f.class else { continue };
        // Precautionary areas and roundabouts at every zoom their chart covers, whatever their
        // SCAMIN (NOAA gives its precautionary areas none): they say where traffic lanes meet.
        // The style shows the whole scheme from its own zoom (style.rs).
        let minz = if is_scheme_circle(f) {
            None
        } else {
            scamin_zoom(f, wide.lat)
        };
        let mut out = Out {
            items: &mut items,
            minz,
            minzoom: minz.map_or(wide.minzoom, |z| (z.floor() as u8).max(wide.minzoom)),
            maxzoom: wide.maxzoom,
            source,
        };
        match (class, &f.geometry) {
            ("DEPARE", Geometry::Area(rings)) => depth_area(&mut out, &wide, f, rings),
            ("DRGARE", Geometry::Area(rings)) => dredged_area(&mut out, f, rings),
            ("LNDARE", Geometry::Area(rings)) => land(&mut out, &wide, f, rings),
            ("LNDARE", Geometry::Point(p)) => {
                out.push(Layer::Land, vec![], Shape::Points(vec![*p]))
            }
            ("DEPCNT", Geometry::Lines(lines)) => contour(&mut out, f, lines),
            ("COALNE", Geometry::Lines(lines)) => {
                out.push(Layer::Coastline, vec![], Shape::Lines(lines.clone()))
            }
            ("SOUNDG", Geometry::Soundings(soundings)) => sounding(&mut out, &wide, soundings),
            (_, Geometry::Point(p)) if mark(class).is_some() => buoy_or_beacon(&mut out, f, *p),
            ("UWTROC" | "WRECKS" | "OBSTRN", geometry) => danger(&mut out, &wide, f, geometry),
            ("SEAARE" | "LNDRGN" | "BUAARE" | "LNDMRK", geometry) => {
                place_name(&mut out, &wide, f, geometry)
            }
            ("BRIDGE" | "CBLOHD" | "PIPOHD" | "CONVYR" | "PYLONS", geometry) => {
                overhead(&mut out, f, geometry)
            }
            (
                "SLCONS" | "PONTON" | "FLODOC" | "HULKES" | "CAUSWY" | "DRYDOC" | "DAMCON"
                | "GATCON" | "MORFAC" | "PILPNT",
                geometry,
            ) => structure(&mut out, f, geometry),
            (_, geometry) if area_kind(class).is_some() => area(&mut out, &wide, f, geometry),
            ("LIGHTS", Geometry::Point(p)) => light(&mut out, &wide, &mut described, f, *p),
            _ => {}
        }
    }
    items
}

fn depth_area(out: &mut Out, wide: &CellWide, f: &Feature, rings: &[Vec<Pos>]) {
    let mut props = vec![
        ("drval1", Value::Number(f.number("DRVAL1").unwrap_or(0.0))),
        ("drval2", Value::Number(f.number("DRVAL2").unwrap_or(0.0))),
    ];
    // So the map can show it drying and covering with the tide (FR-ENV-004). Judged
    // from a point inside it: a corner lies on its edge, often a shoreline the datum
    // area's edge follows too, and can come out either side of it.
    let on_tidal_datum = crate::coverage::label_point(rings).is_some_and(|p| {
        crate::explain::tidal(crate::objects::datum_at(wide.cell, &wide.datums, p))
    });
    if on_tidal_datum {
        props.push(("tidal", Value::Int(1)));
    }
    out.push(Layer::DepthAreas, props, Shape::Area(rings.to_vec()));
}

/// A dredged area is a depth area too, at its dredged depth (S-57 puts it in the
/// seabed's skin like DEPARE: where it is, there's no DEPARE). Left out, the map would have
/// a hole there and the look-ahead take a coarser chart's shallower depth area under it for
/// real. Its depth unknown: 0, to be safe.
fn dredged_area(out: &mut Out, f: &Feature, rings: &[Vec<Pos>]) {
    let d1 = f.number("DRVAL1").unwrap_or(0.0);
    out.push(
        Layer::DepthAreas,
        vec![
            ("drval1", Value::Number(d1)),
            ("drval2", Value::Number(f.number("DRVAL2").unwrap_or(d1))),
        ],
        Shape::Area(rings.to_vec()),
    )
}

fn land(out: &mut Out, wide: &CellWide, f: &Feature, rings: &[Vec<Pos>]) {
    out.push(Layer::Land, vec![], Shape::Area(rings.to_vec()));
    // An island's name is on its land area, not a land region: a land name, as LNDRGN's,
    // inside it, on its large pieces only. Islands only: charts name the mainland's land too
    // ("Washington", in every cell) and rocks ("Gull Rock"), which are no help.
    let name = f
        .attr("OBJNAM")
        .map(str::trim)
        .filter(|n| is_island_name(n));
    let Some(name) = name.filter(|_| wide.named.contains(&out.source)) else {
        return;
    };
    let Some(at) = crate::coverage::label_point(rings) else {
        return;
    };
    // Named once the island is big enough on the screen to hold its name (or every islet of
    // an archipelago is named at once), or from its SCAMIN, whichever comes later.
    let z = island_label_zoom(rings, wide.lat).max(out.minz.unwrap_or(0.0));
    let tile_z = (z.floor().max(0.0) as u8).max(wide.minzoom);
    if tile_z <= wide.maxzoom {
        out.items.push(Item {
            layer: Layer::Names,
            properties: vec![
                ("name".to_string(), Value::Text(crate::names::display(name))),
                ("kind".to_string(), Value::Text("land".to_string())),
                ("conspicuous".to_string(), Value::Bool(false)),
                ("minz".to_string(), Value::Number(z)),
            ],
            shape: Shape::Points(vec![at]),
            minzoom: tile_z,
            maxzoom: wide.maxzoom,
            source: out.source,
        });
    }
}

fn contour(out: &mut Out, f: &Feature, lines: &[Vec<Pos>]) {
    let mut props = vec![];
    if let Some(v) = f.number("VALDCO") {
        props.push(("valdco", Value::Number(v)));
    }
    out.push(Layer::Contours, props, Shape::Lines(lines.to_vec()));
}

/// One point per sounding, each with its own depth, and whether a predicted tide
/// can be added to it (FR-ENV-004): not on a lake or canal's own datum.
fn sounding(out: &mut Out, wide: &CellWide, soundings: &[(Pos, f64)]) {
    for &(p, depth) in soundings {
        let mut props = vec![("depth", Value::Number(depth))];
        if crate::explain::tidal(crate::objects::datum_at(wide.cell, &wide.datums, p)) {
            props.push(("tidal", Value::Int(1)));
        }
        // The shallowest its depth area says, to choose among the numbers (rooms.rs).
        if let Some(around) = area_depth(&wide.depth_areas, p) {
            props.push(("area", Value::Number(around)));
        }
        out.push(Layer::Soundings, props, Shape::Points(vec![p]));
    }
}

/// Every buoy, beacon and daymark in one layer (FR-CHT-001), drawn with its ECDIS
/// simplified symbol (`icon`, a name in the chart set's sprite: symbols.rs).
fn buoy_or_beacon(out: &mut Out, f: &Feature, p: Pos) {
    let (Some((kind, cat, shape_attr)), Some(symbol)) = (f.class.and_then(mark), mark_symbol(f))
    else {
        return;
    };
    let mut props = vec![
        ("kind", Value::Text(kind.to_string())),
        ("cat", Value::Text(cat.to_string())),
        ("catlam", Value::Int(int(f, "CATLAM"))),
        ("catcam", Value::Int(int(f, "CATCAM"))),
        ("colour", Value::Int(colour(f, 0))),
        ("colour2", Value::Int(colour(f, 1))),
        ("shape", Value::Int(int(f, shape_attr))),
        ("icon", Value::Text(symbol.key())),
    ];
    if let Some(name) = f.attr("OBJNAM") {
        props.push(("name", Value::Text(crate::names::display(name))));
    }
    out.push(Layer::Marks, props, Shape::Points(vec![p]));
}

/// Dangers to navigation: rocks, wrecks, obstructions. Their depth (VALSOU) and
/// water level stay raw, so the style can mark the ones shallower than the user's
/// safety depth and follow it when it changes (ADR-0003).
fn danger(out: &mut Out, wide: &CellWide, f: &Feature, geometry: &Geometry) {
    let Some(shape) = plain_shape(geometry) else {
        return;
    };
    let (kind, cat) = match f.class {
        Some("UWTROC") => ("rock", "CATOBS"),
        Some("WRECKS") => ("wreck", "CATWRK"),
        _ => ("obstruction", "CATOBS"),
    };
    let mut props = vec![
        ("kind", Value::Text(kind.to_string())),
        ("watlev", Value::Int(int(f, "WATLEV"))),
        ("cat", Value::Int(int(f, cat))),
    ];
    if let Some(depth) = f.number("VALSOU") {
        props.push(("depth", Value::Number(depth)));
    }
    // The depth of the water it's in (S-52: only a danger in water deeper than the
    // safety contour is an "isolated danger"; along a shallow shore it's drawn
    // quietly). None: not inside any depth area (e.g. on land).
    if let Geometry::Point(p) = geometry
        && let Some(around) = area_depth(&wide.depth_areas, *p)
    {
        props.push(("area", Value::Number(around)));
    }
    out.push(Layer::Dangers, props, shape);
}

/// Names on the chart: sea areas, land regions, built-up areas (one label each, inside
/// the area) and landmarks. From SCAMIN like everything else; place names as the app shows
/// them (names.rs).
fn place_name(out: &mut Out, wide: &CellWide, f: &Feature, geometry: &Geometry) {
    let Some(name) = f.attr("OBJNAM").map(str::trim).filter(|n| !n.is_empty()) else {
        return;
    };
    let class = f.class.unwrap_or_default();
    let at = match geometry {
        Geometry::Point(p) => Some(*p),
        Geometry::Area(rings) if class != "LNDMRK" && wide.named.contains(&out.source) => {
            crate::coverage::label_point(rings)
        }
        _ => None,
    };
    let Some(at) = at else { return };
    let kind = match class {
        "SEAARE" => "sea",
        "LNDRGN" => "land",
        "BUAARE" => "town",
        _ => "landmark",
    };
    let mut props = vec![
        ("name", Value::Text(crate::names::display(name))),
        ("kind", Value::Text(kind.to_string())),
        // A landmark seen from afar (CONVIS 1): drawn bolder.
        ("conspicuous", Value::Bool(int(f, "CONVIS") == 1)),
    ];
    if kind == "town"
        && let Some(rank) = crate::cities::rank(name, at)
    {
        props.push(("rank", Value::Int(rank.into())));
    }
    out.push(Layer::Names, props, Shape::Points(vec![at]));
}

/// What a mast can hit: bridges, overhead cables, pipes and conveyors, and the pylons and
/// piers that carry them. The clearance that limits a mast ("clr": a closed opening bridge's,
/// a power line's safe one) stays raw in metres above the chart's height datum: the app writes
/// it in the user's unit and the look-ahead compares it with the mast height (FR-NAV-012).
fn overhead(out: &mut Out, f: &Feature, geometry: &Geometry) {
    let Some(shape) = plain_shape(geometry) else {
        return;
    };
    let class = f.class.unwrap_or_default();
    let kind = match class {
        "BRIDGE" => "bridge",
        "CBLOHD" => "cable",
        "PIPOHD" => "pipe",
        "CONVYR" => "conveyor",
        _ => "pylon",
    };
    let mut props = vec![("kind", Value::Text(kind.to_string()))];
    if let Some(c) = clearance(f) {
        props.push(("clr", Value::Number(c)));
    }
    if class == "BRIDGE" && opening_bridge(f) {
        props.push(("opening", Value::Bool(true)));
        if let Some(open) = f.number("VERCOP") {
            props.push(("clr_open", Value::Number(open)));
        }
    }
    if class == "CBLOHD" && power_line(f) {
        props.push(("power", Value::Bool(true)));
    }
    // Shows well on radar (CONRAD 1): ECDIS marks it with a starburst.
    if int(f, "CONRAD") == 1 {
        props.push(("radar", Value::Bool(true)));
    }
    // Its label (clearance, bull's-eye, starburst) at one point we choose: inside a
    // bridge, at the middle of a cable. MapLibre's own placement leaves most out: a label
    // along a line only shows where the whole text fits on it, never on a cable across a
    // river, and an area's label comes and goes with the zoom.
    let labelled = props
        .iter()
        .any(|(k, _)| matches!(*k, "clr" | "opening" | "radar"));
    if labelled && let Some(at) = label_anchor(&shape) {
        out.push(
            Layer::OverheadLabels,
            props.clone(),
            Shape::Points(vec![at]),
        );
    }
    out.push(Layer::Overhead, props, shape);
}

/// Harbour structures (Chart No. 1 section F, ECDIS): piers, breakwaters, seawalls and the
/// like, pontoons, floating docks, hulks, causeways, dams, gates, dry docks, dolphins, piles,
/// mooring buoys. `kind` says what it is in a word ("breakwater", "dolphin"); `watlev` whether
/// the tide covers it.
fn structure(out: &mut Out, f: &Feature, geometry: &Geometry) {
    let Some(shape) = plain_shape(geometry) else {
        return;
    };
    let props = vec![
        ("kind", Value::Text(structure_kind(f).to_string())),
        ("watlev", Value::Int(int(f, "WATLEV"))),
    ];
    out.push(Layer::Structures, props, shape);
}

/// Areas (Chart No. 1 sections M, N, L, ECDIS): restricted, anchorage, cable and pipeline
/// areas, caution areas, fairways, marine farms, military and dumping areas, and the traffic
/// separation scheme. The outline in the "areas" layer; the symbol that says what it is (an
/// anchor, a crossed anchor, "!", a lane's arrow along its traffic direction) at one point
/// inside, in "areas-label". What exactly applies is in the tap's words (explain.rs).
fn area(out: &mut Out, wide: &CellWide, f: &Feature, geometry: &Geometry) {
    let class = f.class.unwrap_or_default();
    let Some(kind) = area_kind(class) else {
        return;
    };
    let shape = match geometry {
        // Cables and pipelines only where an anchor could reach them: the deep parts aren't
        // drawn (a tap still finds them).
        Geometry::Lines(lines) if matches!(class, "CBLSUB" | "PIPSOL") => {
            let shallow = within_anchor_depth(lines, &wide.depth_areas);
            if shallow.is_empty() {
                return;
            }
            Shape::Lines(shallow)
        }
        geometry => {
            let Some(shape) = plain_shape(geometry) else {
                return;
            };
            shape
        }
    };
    let mut props = vec![("kind", Value::Text(kind.to_string()))];
    // A precautionary area touching a scheme's lane, zone or boundary is part of that scheme,
    // and the style shows it with the scheme (style.rs); one on its own, at a harbor entrance
    // say, at every zoom.
    if class == "PRCARE" {
        let b = feature_box(geometry);
        if wide
            .scheme_boxes
            .iter()
            .any(|s| crate::coverage::boxes_meet(&b, s))
        {
            props.push(("scheme", Value::Bool(true)));
        }
    }
    if let Some(o) = f.number("ORIENT") {
        props.push(("orient", Value::Number(o)));
    }
    if let Some(symbol) = area_symbol(f, kind) {
        props.push(("symbol", Value::Text(symbol.to_string())));
        // A lane's arrow repeated along it, so one shows however far out the map is;
        // MapLibre thins them where they'd crowd.
        let points = match (&shape, f.number("ORIENT")) {
            (Shape::Area(rings), Some(orient)) if kind == "tss lane" => {
                along_lane(rings, orient, lane_arrow_spacing(wide.cell.scale))
            }
            _ => label_anchor(&shape).into_iter().collect(),
        };
        if !points.is_empty() {
            out.push(Layer::AreaLabels, props.clone(), Shape::Points(points));
        }
    }
    // A lane's or zone's edge as lines, without the cuts along a chart's own edges
    // (NOAA splits the scheme where its charts meet: straight lines across the lanes).
    if let (Shape::Area(rings), "tss lane" | "separation zone" | "roundabout") = (&shape, kind) {
        let edges = lane_edges(rings);
        if !edges.is_empty() {
            out.push(
                Layer::Areas,
                vec![("kind", Value::Text("lane edge".to_string()))],
                Shape::Lines(edges),
            );
        }
    }
    // A precautionary area's limit as lines too, without the cuts at the chart's edge: NOAA
    // splits the circles where its charts meet.
    let limit = match (&shape, class) {
        (Shape::Area(rings), "PRCARE") => {
            let coverage = crate::coverage::of_cell(wide.cell);
            edges_without(rings, |a, b| crate::coverage::along_edge(&coverage, a, b))
        }
        _ => Vec::new(),
    };
    if !limit.is_empty() {
        out.push(Layer::Areas, props.clone(), Shape::Lines(limit));
    }
    if !matches!(shape, Shape::Points(_)) {
        out.push(Layer::Areas, props, shape);
    }
}

/// Several lights at one spot (e.g. a buoy with a white and a yellow light) share one
/// description, a line each, carried by the first: drawn on top of each other they'd be
/// unreadable. `described`: the spots already given theirs.
fn light(
    out: &mut Out,
    wide: &CellWide,
    described: &mut std::collections::HashSet<(i64, i64)>,
    f: &Feature,
    p: Pos,
) {
    let key = position_key(p);
    let desc = if described.insert(key) {
        wide.light_texts.get(&key).cloned().unwrap_or_default()
    } else {
        String::new()
    };
    let props = vec![
        ("colour", Value::Int(colour(f, 0))),
        ("desc", Value::Text(desc)),
    ];
    out.push(Layer::Lights, props, Shape::Points(vec![p]));
}

/// Where a lane's arrows go: centred in the lane, evenly spaced, not too many. Along the lane's
/// traffic direction at whole multiples of `spacing_m`, counted in Web Mercator from a fixed
/// origin, so a lane charted in pieces, and the same lane on two charts, agree on the places
/// (spacings are powers of two apart: a coarser chart's arrows fall on a finer chart's); across
/// it, the middle of the lane there.
fn along_lane(rings: &[Vec<Pos>], orient: f64, spacing_m: f64) -> Vec<Pos> {
    const R: f64 = 6_378_137.0;
    let Some(start) = crate::coverage::label_point(rings) else {
        return Vec::new();
    };
    let merc = |p: Pos| {
        let lat = p.lat.to_radians().clamp(-1.48, 1.48);
        (
            R * p.lon.to_radians(),
            R * (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln(),
        )
    };
    let unmerc = |(x, y): (f64, f64)| Pos {
        lon: (x / R).to_degrees(),
        lat: (2.0 * (y / R).exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees(),
    };
    // Mercator stretches distances by 1 / cos(latitude); taken at the whole degree, so every
    // piece of a lane (whose middles differ) agrees on the step.
    let step = spacing_m / start.lat.round().to_radians().cos().max(0.01);
    // The grid's direction rounded to 10 degrees: the same lane on two charts is given as 354
    // and 355, and the grids would drift apart (two arrows side by side). The arrows themselves
    // still point the charted way.
    let (s, c) = ((orient / 10.0).round() * 10.0).to_radians().sin_cos();
    let (x0, y0) = merc(start);
    let along0 = x0 * s + y0 * c;
    // The lane's edges in Mercator, to find its middle across.
    let edges: Vec<((f64, f64), (f64, f64))> = rings
        .iter()
        .flat_map(|r| r.windows(2))
        .filter_map(|w| match w {
            [a, b] => Some((merc(*a), merc(*b))),
            _ => None,
        })
        .collect();
    // The middle of the stretch of the lane across `q` (perpendicular to the traffic).
    let middle = |q: (f64, f64)| -> Option<(f64, f64)> {
        let (px, py) = (c, -s);
        let mut cross: Vec<f64> = edges
            .iter()
            .filter_map(|&((ax, ay), (bx, by))| {
                // Where the edge meets the line q + u * (px, py), as u.
                let (ex, ey) = (bx - ax, by - ay);
                let den = px * ey - py * ex;
                if den.abs() < 1e-12 {
                    return None;
                }
                let (dx, dy) = (ax - q.0, ay - q.1);
                let u = (dx * ey - dy * ex) / den;
                let v = (dx * py - dy * px) / den;
                (0.0..=1.0).contains(&v).then_some(u)
            })
            .collect();
        cross.sort_by(f64::total_cmp);
        let (lo, hi) = cross
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[a, b]| (*a, *b))
            .find(|(a, b)| *a <= 0.0 && 0.0 <= *b)?;
        let u = (lo + hi) / 2.0;
        Some((q.0 + u * px, q.1 + u * py))
    };
    let first = (along0 / step).floor();
    let mut out = Vec::new();
    for (k0, dk) in [(first + 1.0, 1.0), (first, -1.0)] {
        for i in 0..200 {
            let t = (k0 + dk * f64::from(i)) * step - along0;
            let on_axis = (x0 + t * s, y0 + t * c);
            let Some(m) = middle(on_axis) else { break };
            let p = unmerc(m);
            if !crate::coverage::in_area(rings, p) {
                break;
            }
            out.push(p);
        }
    }
    out
}

/// Metres between a lane's arrows: wider on a coarser chart, shown zoomed further out, so about
/// as far apart on the screen at every zoom; 2 km times a power of two, so a coarser chart's
/// arrows fall on a finer chart's (1:45,000 8 km, 1:180,000 32 km).
fn lane_arrow_spacing(scale: u32) -> f64 {
    let wanted = (f64::from(scale) * 0.16).max(2_000.0);
    2_000.0 * (wanted / 2_000.0).log2().round().exp2()
}

/// Deeper than this (metres, about 590 ft) a cable or pipeline isn't drawn: longer than most
/// anchor rodes.
pub const ANCHOR_DEPTH_M: f64 = 180.0;

/// The pieces of `lines` in water shallower than [`ANCHOR_DEPTH_M`] (each segment by the depth
/// area at its middle; where the cell has none, kept).
fn within_anchor_depth(lines: &[Vec<Pos>], areas: &[DepthArea<'_>]) -> Vec<Vec<Pos>> {
    let mut out = Vec::new();
    for line in lines {
        let mut piece: Vec<Pos> = Vec::new();
        for w in line.windows(2) {
            let [a, b] = w else { continue };
            let mid = Pos {
                lon: (a.lon + b.lon) / 2.0,
                lat: (a.lat + b.lat) / 2.0,
            };
            if area_depth(areas, mid).is_none_or(|d| d < ANCHOR_DEPTH_M) {
                if piece.is_empty() {
                    piece.push(*a);
                }
                piece.push(*b);
            } else if piece.len() >= 2 {
                out.push(std::mem::take(&mut piece));
            } else {
                piece.clear();
            }
        }
        if piece.len() >= 2 {
            out.push(piece);
        }
    }
    out
}

/// [`CellWide::scheme_boxes`].
fn scheme_boxes(cell: &Cell) -> Vec<[f64; 4]> {
    cell.features
        .iter()
        .filter(|f| {
            matches!(
                f.class,
                Some("TSSLPT" | "TSEZNE" | "TSELNE" | "TSSBND" | "TSSRON")
            )
        })
        .map(|f| feature_box(&f.geometry))
        .collect()
}

/// [west, south, east, north] of a feature's points; one that meets nothing without any.
fn feature_box(geometry: &Geometry) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |p: &Pos| {
        b = [
            b[0].min(p.lon),
            b[1].min(p.lat),
            b[2].max(p.lon),
            b[3].max(p.lat),
        ];
    };
    match geometry {
        Geometry::Point(p) => add(p),
        Geometry::Soundings(s) => s.iter().for_each(|(p, _)| add(p)),
        Geometry::Lines(parts) | Geometry::Area(parts) => parts.iter().flatten().for_each(&mut add),
        Geometry::None => {}
    }
    b
}

/// A traffic scheme's precautionary area or roundabout (PRCARE, TSSRON), charted as an area.
/// The caution areas NOAA notes "... Traffic Separation Scheme" are the whole scheme cut along
/// its chart grid, not circles: they stay caution areas.
fn is_scheme_circle(f: &Feature) -> bool {
    matches!(f.class, Some("PRCARE" | "TSSRON")) && matches!(f.geometry, Geometry::Area(_))
}

/// The rings' segments as lines, leaving out those along a meridian or a parallel: where NOAA
/// cut the area at a chart's edge (its charts are bounded by meridians and parallels). A lane's
/// real edges are never exactly north-south or east-west.
fn lane_edges(rings: &[Vec<Pos>]) -> Vec<Vec<Pos>> {
    edges_without(rings, |a, b| {
        (a.lat - b.lat).abs() < 1e-7 || (a.lon - b.lon).abs() < 1e-7
    })
}

/// The rings as lines, without the segments that are a `cut`.
fn edges_without(rings: &[Vec<Pos>], cut: impl Fn(Pos, Pos) -> bool) -> Vec<Vec<Pos>> {
    let mut out = Vec::new();
    for ring in rings {
        let mut line: Vec<Pos> = Vec::new();
        for w in ring.windows(2) {
            let [a, b] = w else { continue };
            if cut(*a, *b) {
                if line.len() >= 2 {
                    out.push(std::mem::take(&mut line));
                } else {
                    line.clear();
                }
            } else {
                if line.is_empty() {
                    line.push(*a);
                }
                line.push(*b);
            }
        }
        if line.len() >= 2 {
            out.push(line);
        }
    }
    out
}

/// The symbol inside an area that says what it is (symbols::AREAS; Chart No. 1 M, N, ECDIS):
/// no entry, no anchoring, an anchor, "!" for a caution, "i" for information only.
fn area_symbol(f: &Feature, kind: &str) -> Option<&'static str> {
    let r = restrictions(f);
    let has = |codes: &[i64]| r.iter().any(|c| codes.contains(c));
    Some(match kind {
        "anchorage" => "ar-anchor",
        "cable area" | "pipeline area" => "ar-cable",
        "submarine cable" | "submarine pipeline" => return None,
        "marine farm" => "ar-fish",
        "precautionary" | "roundabout" => "ar-precaution",
        "tss lane" if f.number("ORIENT").is_some() => "ar-arrow",
        "restricted" | "caution" | "military" | "dumping ground" | "inshore traffic zone" => {
            if has(&[7, 8]) {
                "ar-entry-no"
            } else if has(&[1, 2]) {
                "ar-anchor-no"
            } else if kind == "restricted" && r.is_empty() {
                "ar-info"
            } else {
                "ar-caution"
            }
        }
        _ => return None,
    })
}

/// Where an overhead object's label goes: inside an area (coverage::label_point), halfway
/// along a line's longest part, on a point.
fn label_anchor(shape: &Shape) -> Option<Pos> {
    match shape {
        Shape::Points(p) => p.first().copied(),
        Shape::Area(rings) => crate::coverage::label_point(rings),
        Shape::Lines(lines) => {
            // Lengths in degrees, longitude shrunk to latitude's scale: only compared.
            let len = |a: &Pos, b: &Pos| {
                let cos = a.lat.to_radians().cos();
                ((b.lon - a.lon) * cos).hypot(b.lat - a.lat)
            };
            let part_len = |l: &Vec<Pos>| -> f64 {
                l.windows(2)
                    .map(|w| match w {
                        [a, b] => len(a, b),
                        _ => 0.0,
                    })
                    .sum()
            };
            let line = lines
                .iter()
                .max_by(|a, b| part_len(a).total_cmp(&part_len(b)))?;
            let mut left = part_len(line) / 2.0;
            for w in line.windows(2) {
                let [a, b] = w else { continue };
                let d = len(a, b);
                if d >= left && d > 0.0 {
                    let t = left / d;
                    return Some(Pos {
                        lon: a.lon + t * (b.lon - a.lon),
                        lat: a.lat + t * (b.lat - a.lat),
                    });
                }
                left -= d;
            }
            line.first().copied()
        }
    }
}

/// An overhead cable carrying power (CATCBL 1 power line, 3 transmission line).
fn power_line(f: &Feature) -> bool {
    matches!(int(f, "CATCBL"), 1 | 3)
}

/// A cell's depth areas: outline, DRVAL1 (shallowest depth) and bounding box.
type DepthArea<'a> = (&'a [Vec<Pos>], f64, [f64; 4]);

fn depth_areas(cell: &Cell) -> Vec<DepthArea<'_>> {
    cell.features
        .iter()
        .filter(|f| matches!(f.class, Some("DEPARE" | "DRGARE")))
        .filter_map(|f| match &f.geometry {
            Geometry::Area(rings) => {
                let outer = rings.first()?;
                let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                for p in outer {
                    b = [
                        b[0].min(p.lon),
                        b[1].min(p.lat),
                        b[2].max(p.lon),
                        b[3].max(p.lat),
                    ];
                }
                Some((rings.as_slice(), f.number("DRVAL1").unwrap_or(0.0), b))
            }
            _ => None,
        })
        .collect()
}

/// The shallowest depth (DRVAL1) of the depth area `p` is in, if any.
fn area_depth(areas: &[DepthArea<'_>], p: Pos) -> Option<f64> {
    areas
        .iter()
        .filter(|(_, _, b)| p.lon >= b[0] && p.lat >= b[1] && p.lon <= b[2] && p.lat <= b[3])
        .filter(|(rings, _, _)| crate::coverage::in_area(rings, p))
        .map(|(_, d, _)| *d)
        .reduce(f64::min)
}

/// A position rounded to about 1 cm, to find features at the same spot.
pub(crate) fn position_key(p: Pos) -> (i64, i64) {
    ((p.lon * 1e7).round() as i64, (p.lat * 1e7).round() as i64)
}

/// Each light position's description: every light there, a line each, without repeats,
/// sorted so every such buoy reads the same way whatever order the chart lists them in.
fn light_descriptions(cell: &Cell) -> std::collections::HashMap<(i64, i64), String> {
    let mut texts: std::collections::HashMap<(i64, i64), Vec<String>> = Default::default();
    for f in &cell.features {
        if let (Some("LIGHTS"), Geometry::Point(p)) = (f.class, &f.geometry) {
            let lines = texts.entry(position_key(*p)).or_default();
            let line = light_description(f);
            if !line.is_empty() && !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    texts
        .into_iter()
        .map(|(k, mut v)| {
            v.sort();
            (k, v.join("\n"))
        })
        .collect()
}

/// SCAMIN ("show only at scales larger than 1:SCAMIN") as a fractional zoom level.
/// Map scale at zoom z is about 1 : 559,082,264 * cos(latitude) / 2^z (256-pixel tiles at
/// the standard 0.28 mm pixel), so z = log2(559,082,264 * cos(lat) / SCAMIN).
pub fn scamin_zoom(f: &Feature, lat: f64) -> Option<f64> {
    let scamin = f.number("SCAMIN").filter(|s| *s > 0.0)?;
    Some((559_082_264.0 * lat.to_radians().cos() / scamin).log2())
}

/// The latitude [`scamin_zoom`] is worked out at, one for the whole cell.
pub fn centre_lat(cell: &Cell) -> f64 {
    let lats: Vec<f64> = cell
        .features
        .iter()
        .filter_map(|f| match &f.geometry {
            Geometry::Point(Pos { lat, .. }) => Some(*lat),
            _ => None,
        })
        .collect();
    if lats.is_empty() {
        0.0
    } else {
        lats.iter().sum::<f64>() / lats.len() as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_cables_are_left_out() {
        let p = |lon| Pos { lon, lat: 0.0 };
        let square = |w: f64, e: f64| {
            vec![vec![
                Pos { lon: w, lat: -1.0 },
                Pos { lon: e, lat: -1.0 },
                Pos { lon: e, lat: 1.0 },
                Pos { lon: w, lat: 1.0 },
                Pos { lon: w, lat: -1.0 },
            ]]
        };
        // 20 m from lon 0 to 2, 300 m from 2 to 4, nothing charted beyond.
        let shallow = square(0.0, 2.0);
        let deep = square(2.0, 4.0);
        let areas: Vec<DepthArea<'_>> = vec![
            (shallow.as_slice(), 20.0, [0.0, -1.0, 2.0, 1.0]),
            (deep.as_slice(), 300.0, [2.0, -1.0, 4.0, 1.0]),
        ];
        // Segment middles at 1.0 and 1.9 (shallow), 2.65 and 3.8 (deep), 5.05 (not charted).
        let cable = vec![vec![p(0.5), p(1.5), p(2.3), p(3.0), p(4.6), p(5.5)]];
        let kept = within_anchor_depth(&cable, &areas);
        assert_eq!(
            kept,
            vec![vec![p(0.5), p(1.5), p(2.3)], vec![p(4.6), p(5.5)]]
        );
    }

    #[test]
    fn lane_arrows_go_down_the_middle_evenly() {
        // A lane 1 km wide and 40 km long, heading north, its middle at lon 0.
        let half = 500.0 / 111_320.0;
        let lane = vec![vec![
            Pos {
                lon: -half,
                lat: 47.0,
            },
            Pos {
                lon: half,
                lat: 47.0,
            },
            Pos {
                lon: half,
                lat: 47.36,
            },
            Pos {
                lon: -half,
                lat: 47.36,
            },
            Pos {
                lon: -half,
                lat: 47.0,
            },
        ]];
        let mut points = along_lane(&lane, 0.0, 8_000.0);
        assert!(points.len() >= 4, "{points:?}");
        points.sort_by(|a, b| a.lat.total_cmp(&b.lat));
        // In the middle across...
        assert!(points.iter().all(|p| p.lon.abs() < 1e-6), "{points:?}");
        // ...and evenly spaced along (8 km, within 2 %: the step is set at the whole degree).
        for w in points.windows(2) {
            let d = (w[1].lat - w[0].lat) * 111_320.0;
            assert!((d - 8_000.0).abs() < 160.0, "{d}");
        }
        // The same places from a different piece of the same lane.
        let upper = vec![vec![
            Pos {
                lon: -half,
                lat: 47.2,
            },
            Pos {
                lon: half,
                lat: 47.2,
            },
            Pos {
                lon: half,
                lat: 47.36,
            },
            Pos {
                lon: -half,
                lat: 47.36,
            },
            Pos {
                lon: -half,
                lat: 47.2,
            },
        ]];
        for q in along_lane(&upper, 0.0, 8_000.0) {
            assert!(points.iter().any(|p| (p.lat - q.lat).abs() < 1e-6), "{q:?}");
        }
    }
}
