//! Charted objects in plain words (FR-CHT-009): what a tap on the chart shows. Each object
//! [`objects::query`](crate::objects::query) found becomes an [`Entry`]: a title anyone can
//! read ("Green port-side buoy"), its name, and a few lines on what it means for the boat,
//! with the chart's abbreviation kept in brackets so it can be learnt ("Fl G 4s").
//!
//! The words are worked out at each tap from the raw attributes, so improving them needs
//! no recompiling of charts.

use crate::objects::{Found, Shape};
use crate::portrayal::{Layer, Prop};
use crate::style::{LineLook, colour, look};

// How depths and heights are written, one copy for the core and both apps.
pub use units::text::{DepthUnit, height, length};

/// The boat's settings that change what an object means for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boat {
    pub unit: DepthUnit,
    /// Metres (setting "boat.safety_depth").
    pub safety_depth: f64,
    /// The safety contour the chart draws for that depth (style::pick_contour), metres.
    pub safety_contour: f64,
    /// Metres from the water to the top of the mast (setting "boat.mast_height"); 0: not set.
    pub mast_height: f64,
}

/// A bridge or power line must leave at least this much room over the mast (metres, about
/// 3 ft), for waves, a higher tide than the chart's and the chart's own accuracy.
pub const MAST_MARGIN_M: f64 = 1.0;

/// A charted figure the tide changes (FR-ENV-001), for the core to add it to.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// What it's of, where it's not simply the water at the spot: "Rock", "Bascule bridge".
    pub what: Option<String>,
    pub measure: Measure,
    /// What it's measured from: a VERDAT code (catalogue::vertical_datum).
    pub datum: u8,
}

/// In metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measure {
    /// Below MLLW; negative dries.
    Depth(f64),
    /// A depth area's limits, below MLLW.
    Range(f64, Option<f64>),
    Clearance(f64),
}

/// A depth measured from MLLW, the level tide predictions are heights above. Not others: the
/// Ship Canal and Seattle's lakes have a local datum, and no tide.
pub(crate) fn tidal(datum: u8) -> bool {
    matches!(datum, 12 | 15)
}

/// The height a mast must stay under, by the map's and the look-ahead's rule
/// ([`crate::portrayal::mast_limit`]).
fn clearance_limit(f: &Found) -> Option<f64> {
    let opening = crate::portrayal::opening_bridge_attrs(f.attr("CATBRG"), f.attr("VERCCL"));
    crate::portrayal::mast_limit(
        &f.class,
        opening,
        f.number("VERCSA"),
        f.number("VERCLR"),
        f.number("VERCCL"),
    )
}

/// The charted figures at a spot that the tide changes: the depth over a danger and a clearance
/// over the water there, and the water's own depth, a sounding or else the depth area `water`
/// it's in. No clearance or depth area over land, and none at all where the water's own datum isn't a tidal one: a bridge across a
/// lake keeps its clearance whatever the tide.
pub fn readings(
    found: &[Found],
    boat: &Boat,
    water: Option<&crate::objects::WaterAt>,
) -> Vec<Reading> {
    if water.is_some_and(|w| !tidal(w.datum)) {
        return Vec::new();
    }
    let of = |layer: Layer| found.iter().filter(move |f| f.layer == layer);
    let mut out = Vec::new();
    for d in of(Layer::Dangers) {
        if let Some(depth) = d.number("VALSOU").filter(|_| tidal(d.datum)) {
            out.push(Reading {
                what: Some(danger(d, boat).title),
                measure: Measure::Depth(depth),
                datum: d.datum,
            });
        }
    }
    if let Some(s) = of(Layer::Soundings).next().filter(|s| tidal(s.datum))
        && let Some(depth) = s.prop_number(Prop::Depth)
    {
        out.push(Reading {
            what: None,
            measure: Measure::Depth(depth),
            datum: s.datum,
        });
    }
    // A danger's depth is of the danger, not of the water around it.
    let has_depth = of(Layer::Soundings).next().is_some() && out.iter().any(|r| r.what.is_none());
    if let Some(w) = water {
        let overheads: Vec<&Found> = of(Layer::Overhead).collect();
        for o in &overheads {
            if let Some(clear) = clearance_limit(o) {
                out.push(Reading {
                    what: Some(overhead(o, &overheads, boat).title),
                    measure: Measure::Clearance(clear),
                    datum: o.chart.vertical_datum,
                });
            }
        }
        if !has_depth {
            out.push(Reading {
                what: None,
                measure: Measure::Range(w.shoal, w.deep),
                datum: w.datum,
            });
        }
    }
    out
}

/// One object, explained.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Entry {
    pub title: String,
    /// The object's name on the chart (OBJNAM), e.g. "5" or "Meadow Point".
    pub name: Option<String>,
    pub lines: Vec<String>,
    /// Shown boxed above the name, for what a sailor looks for first: a bridge's clearance and
    /// whether this boat's mast fits under it. Empty for most objects.
    pub callout: Vec<String>,
    /// How the object is drawn on the map (its boundary's colour and style, a bridge's grey), for
    /// a small sample in the space beside the words where there is no symbol.
    pub swatch: Option<Swatch>,
    /// Its symbol in the chart set's sprite (symbols.rs), to show beside the words.
    pub icon: Option<String>,
    /// A danger to this boat: shallower than its safety depth, or of unknown depth.
    pub warning: bool,
}

/// A sample of how an area or a line is drawn, in day colours (the app turns them for dusk and
/// night). Built from the map style's own looks (`style::look`), so the two agree.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Swatch {
    /// "area" (a small rectangle) or "line" (a stroke across).
    pub shape: &'static str,
    /// The area's fill, with its opacity.
    pub fill: Option<String>,
    pub fill_opacity: f64,
    /// The line or outline: colour, width, dash pattern (in line widths; empty: solid), opacity.
    pub line: Option<String>,
    pub width: f64,
    pub dash: Vec<f64>,
    pub opacity: f64,
    /// A wavy line (a submarine cable).
    pub wave: bool,
}

impl Swatch {
    /// A rectangle: its fill and/or its outline.
    fn area(fill: Option<(&str, f64)>, line: Option<LineLook>) -> Swatch {
        Swatch {
            shape: "area",
            fill: fill.map(|(c, _)| c.to_string()),
            fill_opacity: fill.map_or(1.0, |(_, o)| o),
            line: line.map(|l| l.colour.to_string()),
            width: line.map_or(1.0, |l| l.width),
            dash: line.map_or_else(Vec::new, |l| l.dash.to_vec()),
            opacity: line.map_or(1.0, |l| l.opacity),
            wave: false,
        }
    }

    /// A stroke across.
    fn line(look: LineLook) -> Swatch {
        Swatch {
            shape: "line",
            ..Swatch::area(None, Some(look))
        }
    }

    /// A wavy stroke.
    fn wave(look: LineLook) -> Swatch {
        Swatch {
            wave: true,
            ..Swatch::line(look)
        }
    }

    /// An outline for something drawn as an area, or a stroke for something drawn as a line.
    fn outline(look: LineLook, shape: Shape) -> Swatch {
        if shape == Shape::Line {
            Swatch::line(look)
        } else {
            Swatch::area(None, Some(look))
        }
    }
}

/// Lights this close to a mark (metres) are the mark's own.
const SAME_SPOT_M: f64 = 2.0;

/// Explain what a tap found, most useful first: marks (with their lights), dangers, other
/// lights, then the nearest sounding. Open water and land aren't listed: a tap explains the
/// chart's symbols and numbers, so a tap on nothing finds nothing. And it mentions the safety
/// issues in the tapped area, not only what the map shows there: bridges, overhead lines,
/// wrecks, rocks, obstructions, buoys, beacons and lights come from the finest chart covering
/// the spot (objects.rs), even before the map draws them.
pub fn explain(found: &[Found], boat: &Boat) -> Vec<Entry> {
    let of = |layer: Layer| found.iter().filter(move |f| f.layer == layer);
    let marks: Vec<&Found> = of(Layer::Marks).collect();
    let mut out: Vec<Entry> = Vec::new();
    for m in &marks {
        let mut entry = mark(m);
        for light in of(Layer::Lights).filter(|l| near(l, m)) {
            // Its own state and note in the same line ("... Light extinguished.").
            let more: String = status_and_note(light)
                .iter()
                .map(|s| format!(" {s}"))
                .collect();
            entry
                .lines
                .push(format!("Light: {}{more}", light_words(light, boat)));
        }
        out.push(entry);
    }
    out.extend(of(Layer::Dangers).map(|d| danger(d, boat)));
    let overheads: Vec<&Found> = of(Layer::Overhead).collect();
    // A bridge is charted as an object per span, and only the opening span has the clearance;
    // the fixed spans beside it, over the shore, have none ("Bridge, clearance not charted").
    // Where a chart gives a bridge's clearance, its other spans are one bridge: say so once
    // instead of listing them.
    let has_clearance = |o: &Found| o.number("VERCLR").is_some() || o.number("VERCCL").is_some();
    let spans_beside = |o: &Found| {
        o.class == "BRIDGE"
            && overheads
                .iter()
                .any(|b| b.class == "BRIDGE" && b.chart.name == o.chart.name && has_clearance(b))
    };
    for o in &overheads {
        if o.class == "BRIDGE" && !has_clearance(o) && spans_beside(o) {
            continue;
        }
        let mut entry = overhead(o, &overheads, boat);
        if o.class == "BRIDGE"
            && has_clearance(o)
            && overheads
                .iter()
                .any(|b| b.class == "BRIDGE" && b.chart.name == o.chart.name && !has_clearance(b))
        {
            entry
                .lines
                .push("Its fixed spans beside it have no clearance charted.".to_string());
        }
        out.push(entry);
    }
    out.extend(of(Layer::Structures).map(structure));
    // The areas the tap is in (or a route line near it), after the symbols: a tap in a
    // traffic lane says it's a lane and what that means.
    let areas_from = out.len();
    // A precautionary area that charts of several scales have at the tapped spot is one area:
    // the most detailed chart's, as a coarser one's note ("SG", its buoy's letters) would list
    // it again. So is a traffic lane (a coarser chart gives its direction a degree apart), and a
    // lane, a separation zone and a roundabout lie side by side: near an edge, which charts draw
    // some metres apart, the most detailed chart says which one the tap is in. One the tap isn't
    // in is another area, and hides none.
    let same = |f: &Found| match f.class.as_str() {
        _ if f.shape != Shape::Area => None,
        "PRCARE" => Some("precautionary"),
        "TSSLPT" | "TSEZNE" | "TSSRON" => Some("scheme"),
        _ => None,
    };
    // A chart that doesn't say its scale (0) counts as the coarsest.
    let scale = |f: &Found| match f.chart.scale {
        0 => u32::MAX,
        scale => scale,
    };
    out.extend(
        of(Layer::Areas)
            .filter(|f| {
                same(f).is_none_or(|kind| {
                    !of(Layer::Areas).any(|o| same(o) == Some(kind) && scale(o) < scale(f))
                })
            })
            .map(area),
    );
    let areas_to = out.len();
    out.extend(
        of(Layer::Lights)
            .filter(|l| !marks.iter().any(|m| near(l, m)))
            .map(|l| standalone_light(l, boat)),
    );
    out.extend(of(Layer::Soundings).next().map(|s| sounding(s, boat)));
    // Lights at one spot that sit on no mark (e.g. on a pile) are one light structure, and an
    // area charted on two overlapping charts is one area: every repeat goes, not only
    // neighbours.
    let mut kept: Vec<(Entry, bool)> = Vec::with_capacity(out.len());
    for (i, e) in out.into_iter().enumerate() {
        if !kept
            .iter()
            .any(|(k, _)| k.title == e.title && k.name == e.name && k.lines == e.lines)
        {
            kept.push((e, (areas_from..areas_to).contains(&i)));
        }
    }
    // Everything in the ring (FR-CHT-009): the card scrolls. Zoomed far out, the ring is tens
    // of kilometres across and can hold thousands of rocks and marks, too many to read or to
    // build at once: then the first MOST, every area the tap is in, and how many more.
    let others = kept.iter().filter(|(_, area)| !area).count();
    if others <= MOST {
        return kept.into_iter().map(|(e, _)| e).collect();
    }
    let mut listed = 0;
    let mut out: Vec<Entry> = kept
        .into_iter()
        .filter(|(_, area)| {
            listed += usize::from(!area);
            *area || listed <= MOST
        })
        .map(|(e, _)| e)
        .collect();
    out.push(Entry {
        title: format!("{} more here", others - MOST),
        name: None,
        lines: vec!["Zoom in to list them.".to_string()],
        callout: Vec::new(),
        swatch: None,
        icon: None,
        warning: false,
    });
    out
}

/// How many things a tap lists, besides the areas it's in, before saying how many more.
const MOST: usize = 50;

fn near(a: &Found, b: &Found) -> bool {
    let (dx, dy) = crate::geo::Frame::new(a.at).xy(b.at);
    dx.hypot(dy) <= SAME_SPOT_M
}

fn name(f: &Found) -> Option<String> {
    f.attr("OBJNAM")
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(crate::names::display)
}

fn int(f: &Found, acronym: &str) -> i64 {
    f.number(acronym).map_or(0, |v| v as i64)
}

/// The codes of a list attribute such as COLOUR "2,6,2".
fn list(f: &Found, acronym: &str) -> Vec<i64> {
    f.attr(acronym)
        .unwrap_or("")
        .split(',')
        .filter_map(|c| c.trim().parse().ok())
        .collect()
}

fn colour_name(code: i64) -> Option<&'static str> {
    Some(match code {
        1 => "white",
        2 => "black",
        3 => "red",
        4 => "green",
        5 => "blue",
        6 => "yellow",
        7 => "gray",
        8 => "brown",
        9 => "amber",
        10 => "violet",
        11 => "orange",
        12 => "magenta",
        13 => "pink",
        _ => return None,
    })
}

/// "red", "red and green", "black, yellow and red": each colour once, in the chart's order.
fn colours(codes: &[i64]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for name in codes.iter().filter_map(|&c| colour_name(c)) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|first| first.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

// ---- Buoys, beacons and daymarks ----

fn mark(f: &Found) -> Entry {
    let kind = match f.prop_text(Prop::Kind) {
        Some("beacon") => "beacon",
        Some("daymark") => "daymark",
        _ => "buoy",
    };
    let codes = list(f, "COLOUR");
    let colour = colours(&codes);
    let pattern = match list(f, "COLPAT").first() {
        Some(1) => " in horizontal bands",
        Some(2) => " in vertical stripes",
        Some(3) => " in diagonal stripes",
        Some(4) => " in squares",
        Some(5) => " in stripes",
        Some(6) => " with a border",
        _ => "",
    };
    let (what, meaning): (String, &str) = match f.prop_text(Prop::Cat).unwrap_or("") {
        "lateral" => match int(f, "CATLAM") {
            1 => (
                format!("port-side {kind}"),
                "Heading in from sea, keep it on your left (port side).",
            ),
            2 => (
                format!("starboard-side {kind}"),
                "Heading in from sea, keep it on your right (starboard side).",
            ),
            3 => (
                format!("channel-junction {kind}"),
                "Two channels meet. For the main one, keep it on your left (port side) heading in from sea.",
            ),
            4 => (
                format!("channel-junction {kind}"),
                "Two channels meet. For the main one, keep it on your right (starboard side) heading in from sea.",
            ),
            _ => (format!("channel {kind}"), "Marks the side of a channel."),
        },
        "cardinal" => match int(f, "CATCAM") {
            1 => (
                format!("north cardinal {kind}"),
                "The safe water is to the north of it.",
            ),
            2 => (
                format!("east cardinal {kind}"),
                "The safe water is to the east of it.",
            ),
            3 => (
                format!("south cardinal {kind}"),
                "The safe water is to the south of it.",
            ),
            4 => (
                format!("west cardinal {kind}"),
                "The safe water is to the west of it.",
            ),
            _ => (
                format!("cardinal {kind}"),
                "Shows which side of a danger the safe water is.",
            ),
        },
        "isolated_danger" => (
            format!("isolated-danger {kind}"),
            "It stands on a small danger with safe water all around. Keep well clear.",
        ),
        "safe_water" => (
            format!("safe-water {kind}"),
            "Safe water all around it: it often marks a channel entrance or the middle of a fairway.",
        ),
        // What it's for, from the chart (CATSPM), e.g. "data buoy (special mark)".
        "special" => match special_purpose(list(f, "CATSPM").first().copied().unwrap_or(0)) {
            Some((purpose, meaning)) => (format!("{purpose} {kind} (special mark)"), meaning),
            None => (
                format!("special {kind}"),
                "Not a navigation mark: it marks a special area or feature.",
            ),
        },
        "installation" => (
            "mooring or installation buoy".to_string(),
            "A buoy to moor to, or part of an offshore installation.",
        ),
        _ => (
            "daymark".to_string(),
            "A sign on a post or structure, to see by day.",
        ),
    };
    // A single colour belongs in the title ("Green port-side buoy"); several are a line.
    let single = colour_name_count(&codes) == 1;
    let title = if single {
        capitalised(&format!("{colour} {what}"))
    } else {
        capitalised(&what)
    };
    let mut lines = vec![meaning.to_string()];
    if !single && !colour.is_empty() {
        lines.push(format!("Colors: {colour}{pattern}."));
    }
    let shape = if kind == "buoy" {
        match int(f, "BOYSHP") {
            1 => Some("a cone (nun)"),
            2 => Some("a can (flat top)"),
            3 => Some("a sphere"),
            4 => Some("a pillar"),
            5 => Some("a spar (a pole)"),
            6 => Some("a barrel"),
            7 => Some("a super-buoy (very large)"),
            8 => Some("an ice buoy"),
            _ => None,
        }
    } else if kind == "beacon" {
        match int(f, "BCNSHP") {
            1 => Some("a stake or pole"),
            2 => Some("a withy"),
            3 => Some("a tower"),
            4 => Some("a lattice tower"),
            5 => Some("a pile"),
            6 => Some("a cairn"),
            7 => Some("a buoyant beacon"),
            _ => None,
        }
    } else {
        None
    };
    if let Some(shape) = shape {
        lines.push(format!("Shape: {shape}."));
    }
    lines.extend(status_and_note(f));
    Entry {
        callout: Vec::new(),
        swatch: None,
        title,
        name: name(f),
        lines,
        icon: f.prop_text(Prop::Icon).map(str::to_string),
        warning: false,
    }
}

/// A special mark's purpose (CATSPM) in plain words: a word for the title ("data buoy") and
/// what it means for the boat. The chart's own term where a plain one would lose something.
fn special_purpose(code: i64) -> Option<(&'static str, &'static str)> {
    Some(match code {
        1 => (
            "firing-range",
            "Marks a firing danger area. Check before going in.",
        ),
        2 => ("target", "Marks a target for firing practice. Keep clear."),
        3 => ("marker-ship", "Marks a marker ship's position."),
        4 => (
            "degaussing-range",
            "Marks a degaussing range, where ships' magnetism is measured.",
        ),
        5 => ("barge", "Marks barges."),
        6 => (
            "cable",
            "Marks an underwater cable. Don't anchor or trawl here.",
        ),
        7 => (
            "spoil-ground",
            "Marks a dumping ground for dredged material.",
        ),
        8 => ("outfall", "Marks an outfall pipe."),
        9 => ("data", "Collects ocean or weather data (ODAS). Keep clear."),
        10 => ("recording", "Marks recording equipment."),
        11 => ("seaplane-anchorage", "Marks a seaplane anchorage."),
        12 => (
            "recreation-zone",
            "Marks a recreation zone, for example for swimming.",
        ),
        13 => ("private", "A private mark."),
        14 => ("mooring", "Marks a mooring."),
        15 => ("LANBY", "A large automatic navigation buoy (LANBY)."),
        16 => (
            "leading",
            "Line it up with its partner to follow a channel.",
        ),
        17 => (
            "measured-distance",
            "Marks a measured distance, for checking speed.",
        ),
        18 => ("notice", "Carries a notice. Read it as you pass."),
        19 => (
            "traffic-separation",
            "Marks a traffic separation scheme: ships keep to its lanes.",
        ),
        20 => ("no-anchoring", "No anchoring here."),
        21 => ("no-berthing", "No berthing here."),
        22 => ("no-overtaking", "No overtaking here."),
        23 => ("one-way", "No two-way traffic here."),
        24 => ("no-wake", "Slow down: no wake."),
        25 => ("speed-limit", "A speed limit applies here."),
        26 => ("stop", "Stop here."),
        27 => ("warning", "A general warning: take care."),
        28 => ("sound-signal", "Sound your horn here."),
        29 => (
            "low-clearance",
            "Limited height ahead, for example a bridge or cable.",
        ),
        30 => ("draft-limit", "A maximum draft applies here."),
        31 => ("narrow-passage", "Limited width ahead."),
        32 => ("strong-current", "Strong current here."),
        33 => ("berthing", "Berthing allowed here."),
        34 => ("power-cable", "Overhead power cable. Mind your mast."),
        35 => ("channel-edge", "Marks the slope at a channel's edge."),
        36 => ("telephone", "Marks a telephone."),
        37 => ("ferry-crossing", "Ferries cross here. Keep a lookout."),
        39 => (
            "pipeline",
            "Marks an underwater pipeline. Don't anchor or trawl here.",
        ),
        40 => ("anchorage", "Marks an anchorage."),
        41 => (
            "clearing",
            "A clearing mark: lined up, it keeps you clear of a danger.",
        ),
        42 => ("control", "Marks a control point."),
        43 => ("diving", "Divers may be down. Keep clear and go slow."),
        44 => ("refuge", "A refuge for people in danger."),
        45 => (
            "foul-ground",
            "Marks foul ground: an anchor or net may snag.",
        ),
        46 => ("yachting", "A yachting mark, for example for racing."),
        47 => ("heliport", "Marks a heliport."),
        48 => ("GPS", "Marks a GPS reference point."),
        49 => ("seaplane-landing", "Seaplanes land here. Keep a lookout."),
        50 => ("no-entry", "No entry."),
        51 => ("works", "Work in progress. Keep clear."),
        54 => ("channel-separation", "Separates two channels."),
        55 => ("marine-farm", "Marks a fish or shellfish farm. Keep clear."),
        _ => return None,
    })
}

/// What the chart says of an object's state (STATUS), when it says more than "permanent".
fn status_words(f: &Found) -> Vec<&'static str> {
    list(f, "STATUS")
        .into_iter()
        .filter_map(|s| {
            Some(match s {
                2 => "Occasional.",
                3 => "Recommended.",
                4 => "Disused.",
                5 => "Works only at times.",
                6 => "Reserved.",
                7 => "Temporary.",
                8 => "Privately maintained.",
                9 => "Mandatory.",
                11 => "Light extinguished.",
                13 => "Historic.",
                15 => "Synchronized.",
                16 => "Watched.",
                17 => "Unwatched.",
                18 => "Existence doubtful.",
                _ => return None,
            })
        })
        .collect()
}

/// The chart's written note on an object (INFORM), as a line.
fn note(f: &Found) -> Option<String> {
    let text = f.attr("INFORM")?.trim();
    (!text.is_empty()).then(|| format!("Note: {}", crate::names::display(text)))
}

/// Status and note lines, the same for every kind of object.
fn status_and_note(f: &Found) -> Vec<String> {
    status_words(f)
        .into_iter()
        .map(str::to_string)
        .chain(note(f))
        .collect()
}

fn colour_name_count(codes: &[i64]) -> usize {
    let mut names: Vec<&str> = codes.iter().filter_map(|&c| colour_name(c)).collect();
    names.sort_unstable();
    names.dedup();
    names.len()
}

// ---- Lights ----

/// A light in words, e.g. "flashes green every 4 seconds (Fl G 4s)", then its sector,
/// range and height if the chart has them.
fn light_words(f: &Found, boat: &Boat) -> String {
    let colour = colours(&list(f, "COLOUR"));
    let colour = if colour.is_empty() {
        String::new()
    } else {
        format!(" {colour}")
    };
    let group = f
        .attr("SIGGRP")
        .map(|g| {
            g.trim()
                .trim_start_matches('(')
                .trim_end_matches(')')
                .trim()
        })
        .filter(|g| !g.is_empty() && *g != "1")
        .map(str::to_string);
    let every = f
        .number("SIGPER")
        .filter(|p| *p > 0.0)
        .map(|p| format!(" every {}", seconds(p)))
        .unwrap_or_default();
    let times = |g: &Option<String>| match g.as_deref() {
        None => String::new(),
        Some(g) if g.chars().all(|c| c.is_ascii_digit()) => format!(" {g} times"),
        Some(g) => format!(" in groups of {g}"),
    };
    let what = match int(f, "LITCHR") {
        1 => format!("steady{colour}"),
        2 => format!("flashes{colour}{}{every}", times(&group)),
        3 => format!("long flashes{colour}{}{every}", times(&group)),
        4 => format!("quick flashes{colour}{}{every}", times(&group)),
        5 => format!("very quick flashes{colour}{}{every}", times(&group)),
        6 => format!("ultra-quick flashes{colour}{every}"),
        7 => format!("{}, on and off for equal times{every}", colour.trim_start()),
        8 => format!(
            "{}, going dark{}{every}",
            colour.trim_start(),
            match group.as_deref() {
                None => " briefly".to_string(),
                g => times(&g.map(str::to_string)),
            }
        ),
        9..=11 => format!("quick flashes{colour} with pauses{every}"),
        12 => format!(
            "flashes{colour} the Morse letter {}{every}",
            group.as_deref().unwrap_or("?")
        ),
        _ => format!("light{colour}"),
    };
    let abbreviation = crate::portrayal::light_abbreviation(|a| f.attr(a));
    let mut text = what;
    if !abbreviation.is_empty() {
        text.push_str(&format!(" ({abbreviation})"));
    }
    if let (Some(a), Some(b)) = (f.number("SECTR1"), f.number("SECTR2")) {
        text.push_str(&format!(
            ". Seen only from between {} and {} (bearings towards the light)",
            degrees(a),
            degrees(b)
        ));
    }
    if let Some(range) = f.number("VALNMR").filter(|r| *r > 0.0) {
        text.push_str(&format!(". Visible about {} nautical miles", trim(range)));
    }
    if let Some(height) = f.number("HEIGHT").filter(|h| *h > 0.0) {
        text.push_str(&format!(". {} above the water", length(height, boat.unit)));
    }
    if list(f, "CATLIT").iter().any(|c| matches!(c, 4 | 12 | 13)) {
        text.push_str(". A leading light: line it up with its partner to stay in the channel");
    }
    text.push('.');
    text
}

fn standalone_light(f: &Found, boat: &Boat) -> Entry {
    Entry {
        callout: Vec::new(),
        swatch: None,
        title: "Light".to_string(),
        name: name(f),
        lines: std::iter::once(capitalised(&light_words(f, boat)))
            .chain(status_and_note(f))
            .collect(),
        icon: Some(light_icon(f)),
        warning: false,
    }
}

/// The light's flare in the sprite; mirrors the "lights" layer in style.rs.
fn light_icon(f: &Found) -> String {
    match list(f, "COLOUR").first() {
        Some(3) => "lt-red",
        Some(4) => "lt-green",
        Some(1 | 6 | 11) => "lt-yellow",
        _ => "lt-magenta",
    }
    .to_string()
}

fn seconds(s: f64) -> String {
    if s == 1.0 {
        "second".to_string()
    } else {
        format!("{} seconds", trim(s))
    }
}

fn degrees(d: f64) -> String {
    format!("{}°", trim(d))
}

fn trim(v: f64) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

// ---- Dangers ----

fn danger(f: &Found, boat: &Boat) -> Entry {
    let watlev = int(f, "WATLEV");
    let dries = matches!(watlev, 1 | 2 | 4 | 5);
    let depth = f.number("VALSOU");
    let (title, about): (&str, Option<&str>) = match f.class.as_str() {
        "UWTROC" => match watlev {
            1 => ("Rock, partly above water at high tide", None),
            2 => ("Rock above water", None),
            4 => (
                "Rock that dries",
                Some("Covered at high tide, uncovered at low tide."),
            ),
            5 => ("Rock awash", Some("At the surface at low tide.")),
            _ => ("Underwater rock", None),
        },
        "WRECKS" => match int(f, "CATWRK") {
            1 => ("Wreck, not dangerous", None),
            2 => ("Dangerous wreck", None),
            3 => ("Wreck remains", None),
            4 => ("Wreck with its mast showing", None),
            5 => ("Wreck with its hull showing", None),
            _ => ("Wreck", None),
        },
        _ => match int(f, "CATOBS") {
            1 => ("Snag or stump", None),
            2 => ("Wellhead", None),
            3 => ("Outfall diffuser", None),
            4 => ("Crib", None),
            5 => ("Fish haven", None),
            6 => (
                "Foul area",
                Some("Obstructions on the bottom: don't anchor or fish here."),
            ),
            7 => (
                "Foul ground",
                Some("Not dangerous to pass over, but an anchor or a net may snag."),
            ),
            8 => ("Ice boom", None),
            9 => ("Ground tackle", None),
            10 => ("Boom", None),
            _ => ("Obstruction", None),
        },
    };
    let mut lines: Vec<String> = about.map(str::to_string).into_iter().collect();
    // Foul ground is safe to pass over: no "keep clear" for it.
    let harmless = int(f, "CATOBS") == 7;
    // Below the safety depth, drying ones (a negative depth) included, whatever WATLEV says: as
    // the look-ahead decides (ahead::dangerous).
    let shallow = depth.is_some_and(|d| d < boat.safety_depth);
    let above_water = depth.is_some_and(|d| d < 0.0);
    match depth {
        // A negative depth is a height above the chart's low-water level.
        Some(d) if d < 0.0 => lines.push(format!(
            "Dries {}: that high above the water{}",
            length(-d, boat.unit),
            datum_clause(f.datum)
        )),
        Some(d) => lines.push(format!(
            "Depth over it: {}{}",
            length(d, boat.unit),
            datum_clause(f.datum)
        )),
        // Not knowing the depth is reason enough, whatever the boat.
        None if !dries && !harmless => lines.push("Depth unknown, keep clear.".to_string()),
        None => {}
    }
    if (dries || above_water) && !harmless {
        lines.push("Keep clear.".to_string());
    } else if shallow {
        lines.push(format!(
            "Shallower than your safety depth ({}): keep clear.",
            length(boat.safety_depth, boat.unit)
        ));
    }
    lines.extend(status_and_note(f));
    let warning = (dries || depth.is_none() || shallow) && !harmless;
    Entry {
        callout: Vec::new(),
        swatch: None,
        title: title.to_string(),
        name: name(f),
        lines,
        icon: (f.shape == Shape::Point).then(|| danger_icon(f, boat)),
        warning,
    }
}

/// The danger's symbol: the map's choice (style::danger_icon) in Rust, which the test
/// `the_tap_shows_the_maps_danger_symbol` holds to it.
fn danger_icon(f: &Found, boat: &Boat) -> String {
    let dries = matches!(
        f.prop_number(Prop::Watlev).map(|w| w as i64),
        Some(1 | 2 | 4 | 5)
    );
    let depth = f.prop_number(Prop::Depth);
    let isolated = depth.is_some_and(|d| d <= boat.safety_contour)
        && f.prop_number(Prop::Area)
            .is_some_and(|a| a >= boat.safety_contour);
    let kind = f.prop_text(Prop::Kind).unwrap_or("");
    let cat = f.prop_number(Prop::Cat).map(|c| c as i64);
    if isolated {
        "dg-isolated"
    } else if kind == "rock" && dries {
        "dg-rock-awash"
    } else if let Some(d) = depth {
        if d <= 20.0 {
            "dg-hazard"
        } else {
            "dg-hazard-deep"
        }
    } else if kind == "rock" {
        "dg-rock-unknown"
    } else if kind == "wreck" {
        if cat == Some(2) {
            "dg-wreck-dangerous"
        } else {
            "dg-wreck"
        }
    } else if dries {
        "dg-obstn-dries"
    } else {
        "dg-obstn"
    }
    .to_string()
}

// ---- Areas: restricted, anchorages, cable areas, traffic separation... ----

/// A restriction (RESTRN code) in plain words.
fn restriction_words(code: i64) -> Option<&'static str> {
    Some(match code {
        1 => "No anchoring",
        2 => "Anchoring restricted",
        3 => "No fishing",
        4 => "Fishing restricted",
        5 => "No trawling",
        6 => "Trawling restricted",
        7 => "No entry",
        8 => "Entry restricted",
        9 => "No dredging",
        10 => "Dredging restricted",
        11 => "No diving",
        12 => "Diving restricted",
        13 => "No wake",
        14 => "Area to be avoided",
        15 => "No construction",
        16 => "No discharging",
        17 => "Discharging restricted",
        18 => "No exploration or development",
        19 => "Exploration and development restricted",
        20 => "No drilling",
        21 => "Drilling restricted",
        22 => "Don't remove historical artefacts",
        23 => "No cargo transfers",
        24 => "No dragging (anchors, nets)",
        25 => "No stopping",
        26 => "No landing",
        27 => "Speed restricted",
        _ => return None,
    })
}

/// A direction in degrees true as "135° (southeast)".
fn heading_words(deg: f64) -> String {
    const POINTS: [&str; 8] = [
        "north",
        "northeast",
        "east",
        "southeast",
        "south",
        "southwest",
        "west",
        "northwest",
    ];
    let d = deg.rem_euclid(360.0);
    let i = ((d + 22.5) / 45.0) as usize % 8;
    format!(
        "{}° ({})",
        d.round() as i64,
        POINTS.get(i).unwrap_or(&"north")
    )
}

/// An area in plain words: what it is, what applies there, the chart's note.
fn area(f: &Found) -> Entry {
    let kind = f.prop_text(Prop::Kind).unwrap_or("");
    let first = |acronym| list(f, acronym).first().copied().unwrap_or(0);
    let restrictions: Vec<i64> = list(f, "RESTRN");
    let mut lines: Vec<String> = Vec::new();
    let title: String = match kind {
        "restricted" => match first("CATREA") {
            1 => "Safety zone around an installation",
            4 => "Nature reserve",
            5 => "Bird sanctuary",
            7 => "Seal sanctuary",
            8 => "Degaussing range",
            9 => "Military area",
            14 => "Minefield",
            18 => "Swimming area",
            22 => "Fish sanctuary",
            24 => "No-wake area",
            26 => "Water-skiing area",
            23 | 27 | 28 => "Protected area",
            _ => "Restricted area",
        }
        .to_string(),
        "anchorage" => match first("CATACH") {
            2 => "Deep-water anchorage",
            3 => "Tanker anchorage",
            4 => "Explosives anchorage",
            5 => "Quarantine anchorage",
            6 => "Seaplane anchorage",
            7 => "Small-craft anchorage",
            8 => "Small-craft mooring area",
            9 => "Anchorage for up to 24 hours",
            _ if f.class == "ACHBRT" => "Anchor berth",
            _ => "Anchorage",
        }
        .to_string(),
        "cable area" => {
            lines.push("Submarine cables.".to_string());
            "Cable area".to_string()
        }
        "pipeline area" => {
            lines.push("Submarine pipelines.".to_string());
            "Pipeline area".to_string()
        }
        "caution" => "Caution area".to_string(),
        "fairway" => {
            lines.push(match first("TRAFIC") {
                1 => "Traffic inbound.".to_string(),
                2 => "Traffic outbound.".to_string(),
                3 => "One-way traffic.".to_string(),
                4 => "Two-way traffic.".to_string(),
                _ => "A channel for ships.".to_string(),
            });
            "Fairway".to_string()
        }
        "marine farm" => {
            lines.push("Nets, cages or lines in the water: keep clear.".to_string());
            match first("CATMFA") {
                1 => "Marine farm (crustaceans)",
                2 => "Marine farm (oysters, mussels)",
                3 => "Fish farm",
                4 => "Seaweed farm",
                _ => "Marine farm",
            }
            .to_string()
        }
        "military" => "Military practice area".to_string(),
        "dumping ground" => match first("CATDPG") {
            4 => {
                lines.push("Don't anchor, fish or dredge here.".to_string());
                "Explosives dumping ground".to_string()
            }
            5 => "Spoil ground (dredged material)".to_string(),
            _ => "Dumping ground".to_string(),
        },
        "precautionary" => {
            lines.push("Ships' routes meet here: navigate with particular caution.".to_string());
            "Precautionary area".to_string()
        }
        "roundabout" => {
            lines.push("Ships go round it counterclockwise.".to_string());
            "Traffic roundabout".to_string()
        }
        // Rule 10 of the Collision Regulations, briefly.
        "tss lane" => {
            if let Some(o) = f.number("ORIENT") {
                lines.push(format!("Ships here head {}.", heading_words(o)));
            }
            lines.push(
                "Cross it at right angles, as quickly as you can. Under 20 m or under sail, \
                 don't impede ships following the lane (Rule 10)."
                    .to_string(),
            );
            "Traffic lane".to_string()
        }
        "separation zone" | "separation line" => {
            lines.push("Keeps opposing traffic apart: don't enter it except to cross.".to_string());
            if kind == "separation zone" {
                "Traffic separation zone".to_string()
            } else {
                "Traffic separation line".to_string()
            }
        }
        "tss boundary" => "Edge of a traffic separation scheme".to_string(),
        "inshore traffic zone" => {
            lines.push(
                "Between a traffic scheme and the shore, for local and small craft.".to_string(),
            );
            "Inshore traffic zone".to_string()
        }
        "deep-water route" => {
            lines.push("For deep-draft ships.".to_string());
            "Deep-water route".to_string()
        }
        "two-way route" => "Two-way route".to_string(),
        "ferry route" => "Ferry route".to_string(),
        "submarine cable" => {
            lines.push("Don't anchor or trawl near it.".to_string());
            "Submarine cable".to_string()
        }
        "submarine pipeline" => {
            lines.push("Don't anchor or trawl near it.".to_string());
            "Submarine pipeline".to_string()
        }
        _ => "Area".to_string(),
    };
    let words: Vec<&str> = restrictions
        .iter()
        .filter_map(|&c| restriction_words(c))
        .collect();
    if !words.is_empty() {
        lines.push(format!("{}.", words.join(". ")));
    }
    lines.extend(status_and_note(f));
    Entry {
        callout: Vec::new(),
        swatch: Some(area_swatch(kind, f)),
        title,
        name: name(f),
        lines,
        // The symbol the map draws inside it ("!", an anchor...), over the outline sample: the
        // card shows the area as the map does.
        icon: f.prop_text(Prop::Symbol).map(str::to_string),
        warning: restrictions.iter().any(|c| matches!(c, 7 | 14)),
    }
}

/// How an area, a route or a limit is drawn on the map (style.rs): the sample beside its words.
fn area_swatch(kind: &str, f: &Found) -> Swatch {
    use look::*;
    let shape = f.shape;
    match kind {
        "separation zone" | "roundabout" => Swatch::area(Some(ZONE_FILL), None),
        "separation line" => Swatch::line(SEPARATION_LINE),
        "tss boundary" => Swatch::outline(TSS_BOUNDARY, shape),
        "tss lane" => Swatch::outline(LANE_EDGE, shape),
        "ferry route" => Swatch::outline(FERRY, shape),
        "anchorage" => Swatch::outline(ANCHORAGE_LIMIT, shape),
        "submarine pipeline" => Swatch::outline(PIPELINE, shape),
        "submarine cable" => Swatch::wave(CABLE_WAVE),
        // Shown only when zoomed in: information, not a limit.
        "caution" | "cable area" | "pipeline area" => Swatch::outline(LIMIT_QUIET, shape),
        _ if f.prop_text(Prop::Symbol) == Some("ar-info") => Swatch::outline(LIMIT_QUIET, shape),
        _ => Swatch::outline(LIMIT, shape),
    }
}

// ---- Harbour structures ----

/// A pier, breakwater, pontoon, dolphin, pile... in plain words, with what the tide does to
/// it: one the tide covers is a danger you can't see.
fn structure(f: &Found) -> Entry {
    let kind = f.prop_text(Prop::Kind).unwrap_or("structure");
    let title = match kind {
        "shoreline construction" => "Shoreline construction".to_string(),
        "tie-up wall" => "Tie-up wall".to_string(),
        k => capitalised(k),
    };
    let mut lines: Vec<String> = Vec::new();
    match kind {
        "deviation dolphin" => {
            lines.push("A post ships swing around to check their compass.".to_string())
        }
        "riprap" => lines.push("Loose boulders along the shore.".to_string()),
        "fender" => lines.push("Protects a pier or bridge from ships.".to_string()),
        _ => {}
    }
    let watlev = int(f, "WATLEV");
    let hidden = matches!(watlev, 3..=5);
    match watlev {
        3 => lines.push("Always under water: keep clear.".to_string()),
        4 => lines.push("Covered at high tide, uncovered at low tide: keep clear.".to_string()),
        5 => lines.push("Awash: at the surface at low tide. Keep clear.".to_string()),
        7 => lines.push("Floating.".to_string()),
        _ => {}
    }
    let ruined = int(f, "CONDTN") == 2;
    if ruined {
        lines.push("Ruined: parts may be under water. Keep clear.".to_string());
    } else if int(f, "CONDTN") == 1 {
        lines.push("Under construction.".to_string());
    }
    lines.extend(status_and_note(f));
    let icon = match kind {
        "dolphin" => Some("st-dolphin"),
        "deviation dolphin" => Some("st-deviation"),
        "mooring buoy" => Some("st-mooring-buoy"),
        _ => None,
    };
    // As the map draws it: land-coloured (drying green when the tide covers it) with a dark
    // edge, dashed when the tide covers it or it is always under water.
    let edge = if hidden {
        look::STRUCTURE_TIDAL
    } else if f.shape == Shape::Line {
        look::STRUCTURE_LINE
    } else {
        look::STRUCTURE_AREA_EDGE
    };
    let swatch = match f.shape {
        Shape::Point => None,
        Shape::Line => Some(Swatch::line(edge)),
        _ => {
            let fill = match watlev {
                3 => None,
                4 | 5 => Some((colour::DRYING, 1.0)),
                _ => Some((colour::LAND, 1.0)),
            };
            Some(Swatch::area(fill, Some(edge)))
        }
    };
    Entry {
        callout: Vec::new(),
        swatch,
        title,
        name: name(f),
        lines,
        icon: icon.filter(|_| f.shape == Shape::Point).map(str::to_string),
        warning: hidden || ruined,
    }
}

// ---- Bridges, overhead cables and pipes, pylons ----

/// What a mast can hit, and whether this boat's fits under it. `found`: everything overhead
/// the same tap found.
fn overhead(f: &Found, found: &[&Found], boat: &Boat) -> Entry {
    let first = |acronym| list(f, acronym).first().copied().unwrap_or(0);
    let opening = crate::portrayal::opening_bridge_attrs(f.attr("CATBRG"), f.attr("VERCCL"));
    let title = match f.class.as_str() {
        "BRIDGE" => match first("CATBRG") {
            3 => "Swing bridge",
            4 => "Lift bridge",
            5 => "Bascule bridge",
            6 => "Pontoon bridge",
            7 => "Drawbridge",
            8 => "Transporter bridge",
            9 => "Footbridge",
            10 => "Viaduct",
            11 => "Aerial cableway",
            12 => "Suspension bridge",
            _ if opening => "Opening bridge",
            _ => "Bridge",
        },
        "CBLOHD" => match first("CATCBL") {
            1 | 3 => "Overhead power line",
            4 => "Overhead telephone line",
            5 => "Overhead telegraph line",
            _ => "Overhead cable",
        },
        "PIPOHD" => "Overhead pipe",
        "CONVYR" => "Overhead conveyor",
        _ => match first("CATPYL") {
            1 => "Power line tower",
            2 => "Telephone pole",
            3 => "Cable car tower",
            4 => "Bridge tower",
            5 => "Bridge pier",
            _ => "Pylon",
        },
    };
    // Over a lake or canal on its own datum, the chart's height datum is still a tide's
    // (NOAA's: average high tide), but there's no tide here to leave more or less room.
    let clause = if matches!(f.datum, 24 | 25) {
        ", as charted. There's no tide here.".to_string()
    } else {
        height_clause(f.chart.vertical_datum)
    };
    let h = |m: f64| height(m, boat.unit);
    let mut lines = Vec::new();
    // The height the mast must stay under, as the look-ahead compares it; the lines below say
    // where it comes from.
    let mut limit = clearance_limit(f);
    match f.class.as_str() {
        "BRIDGE" if opening => {
            if let Some(closed) = f.number("VERCCL").or(f.number("VERCLR")) {
                lines.push(format!("Clearance when closed: {}{clause}", h(closed)));
            }
            if let Some(open) = f.number("VERCOP") {
                lines.push(format!("When open: {}.", h(open)));
            }
        }
        "CBLOHD" if f.number("VERCSA").is_some() => {
            let safe = f.number("VERCSA").unwrap_or(0.0);
            lines.push(format!("Safe clearance under it: {}{clause}", h(safe)));
            match f.number("VERCLR") {
                Some(wires) if wires > safe => lines.push(format!(
                    "The wires are {} up; stay below the safe clearance, as electricity can jump to a mast that comes close.",
                    h(wires)
                )),
                _ => lines.push(
                    "Electricity can jump to a mast that comes close: stay below this."
                        .to_string(),
                ),
            }
        }
        "PYLONS" => {}
        _ => {
            if let Some(clear) = f.number("VERCLR") {
                lines.push(format!("Clearance under it: {}{clause}", h(clear)));
            } else if f.class == "CBLOHD"
                && let Some(beside) = found
                    .iter()
                    .filter(|o| o.class == "CBLOHD" && !std::ptr::eq(**o, f))
                    .filter_map(|o| o.prop_number(Prop::Clearance))
                    .min_by(f64::total_cmp)
            {
                // Charted in a pair, the clearance on the other one (enc::ahead::alongside).
                lines.push(format!(
                    "Clearance not charted on this one; the line beside it: {}{clause}",
                    h(beside)
                ));
                limit = Some(beside);
            }
        }
    }
    let width_at = lines.len();
    if let Some(width) = f.number("HORCLR") {
        lines.push(format!("Width of the opening: {}.", h(width)));
    }
    let mast_at = lines.len();
    let mast = boat.mast_height;
    let mut warning = false;
    match limit {
        Some(limit) if mast > 0.0 => {
            if limit < mast + MAST_MARGIN_M {
                warning = true;
                lines.push(if opening {
                    format!("Too low for your mast ({}) unless it opens.", h(mast))
                } else if limit < mast {
                    format!("Too low for your mast ({}).", h(mast))
                } else {
                    format!(
                        "Only {} above your mast ({}): too close.",
                        h(limit - mast),
                        h(mast)
                    )
                });
            } else {
                lines.push(format!(
                    "Your mast ({}) fits, with {} to spare.",
                    h(mast),
                    h(limit - mast)
                ));
            }
        }
        // Wires of unknown height: as a danger of unknown depth.
        None if f.class != "BRIDGE" && f.class != "PYLONS" => {
            lines.push("Clearance unknown, keep clear.".to_string());
            warning = mast > 0.0;
        }
        _ => {}
    }
    // A bridge's clearance and the mast check go in the callout at the top, where they are
    // found at a glance; its width and status stay below.
    let mut callout = Vec::new();
    if f.class == "BRIDGE" {
        let mast_lines = lines.split_off(mast_at);
        let width_lines = lines.split_off(width_at);
        callout = std::mem::take(&mut lines);
        callout.extend(mast_lines);
        lines = width_lines;
        if limit.is_none() {
            callout.push("Clearance not charted for this bridge.".to_string());
        } else if mast <= 0.0 {
            callout.push("Enter your mast height in Settings to check it fits.".to_string());
        }
    }
    lines.extend(status_and_note(f));
    // As the map draws it: a bridge grey with a dark outline (or a dark bar), cables dashed,
    // pipes solid, conveyors in heavy dashes.
    let swatch = match (f.prop_text(Prop::Kind), f.shape) {
        (_, Shape::Point) => None,
        (Some("bridge"), Shape::Line) => Some(Swatch::line(look::BRIDGE_LINE)),
        (Some("pipe"), Shape::Line) => Some(Swatch::line(look::PIPE)),
        (Some("cable"), Shape::Line) => Some(Swatch::line(look::CABLE)),
        (Some("conveyor"), Shape::Line) => Some(Swatch::line(look::CONVEYOR)),
        (_, Shape::Area) => Some(Swatch::area(
            Some((colour::BRIDGE, 1.0)),
            Some(look::BRIDGE_OUTLINE),
        )),
        _ => None,
    };
    Entry {
        title: title.to_string(),
        name: name(f),
        lines,
        callout,
        swatch,
        icon: None,
        warning,
    }
}

/// What a charted height (a clearance) is measured from, worded to follow it: "85 ft" + this.
/// From the chart's height datum (its VDAT): NOAA's is average high tide, so a higher tide
/// leaves less room.
pub fn height_clause(code: u8) -> String {
    match (code, crate::datum::datum(code)) {
        (_, Some(d)) => {
            let at = if d.short == "MSL" { "above" } else { "at" };
            let after = if d.extreme {
                "The tide rarely goes higher."
            } else if d.short == "MHHW" {
                "Extra-high tides leave less room."
            } else {
                "Higher tides leave less room."
            };
            format!(" {at} {}. {after}", level(&d))
        }
        (crate::datum::LOCAL, None) => ", measured from the chart's local water level.".into(),
        (crate::datum::LAKE, None) => {
            " above the lake's chart level (IGLD 1985). Lake levels change through the year.".into()
        }
        _ => match crate::catalogue::vertical_datum(code) {
            Some(name) => format!(" above {name}."),
            None => ".".to_string(),
        },
    }
}

/// "about average daily low tide (MLLW)": the level, the chart's term in brackets.
fn level(d: &crate::datum::Datum) -> String {
    format!(
        "{}{} ({})",
        if d.about { "about " } else { "" },
        d.words,
        d.short
    )
}

// ---- Depths ----

/// What a charted depth is measured from, worded to follow the depth: "7 ft" + this. From
/// the chart itself (its sounding datum, or an M_SDAT area's), so a tide is only mentioned
/// where there is one: the Ship Canal and Seattle's lakes are on a local datum.
pub fn datum_clause(code: u8) -> String {
    // Plain words, the chart's term in brackets for those who know it, not explained.
    // "Daily": MLLW is the average of each day's lowest tide; the average of all low tides
    // would be MLW, a different level.
    match (code, crate::datum::datum(code)) {
        (_, Some(d)) => {
            let after = if d.extreme {
                "The tide rarely goes lower."
            } else if d.short == "MLLW" {
                "Extra-low tides can result in water levels lower than indicated here."
            } else {
                "Lower tides leave less water."
            };
            format!(" at {}. {after}", level(&d))
        }
        (crate::datum::LOCAL, None) => {
            ", measured from the chart's local water level, not from a tide.".into()
        }
        (crate::datum::LAKE, None) => {
            " at the lake's chart level (IGLD 1985). Lake levels change through the year.".into()
        }
        _ => match crate::catalogue::vertical_datum(code) {
            Some(name) => format!(" at chart datum: {name}."),
            None => " at the chart's datum.".to_string(),
        },
    }
}

fn sounding(f: &Found, boat: &Boat) -> Entry {
    let d = f.prop_number(Prop::Depth).unwrap_or(0.0);
    let clause = datum_clause(f.datum);
    let (title, mut lines) = if d < 0.0 {
        let h = length(-d, boat.unit);
        (
            format!("Dries {h}"),
            vec![format!("{h} above the water{clause}")],
        )
    } else {
        let h = length(d, boat.unit);
        (format!("Depth {h}"), vec![format!("{h}{clause}")])
    };
    let warning = d < boat.safety_depth;
    if warning {
        lines.push(format!(
            "Shallower than your safety depth ({}).",
            length(boat.safety_depth, boat.unit)
        ));
    }
    Entry {
        callout: Vec::new(),
        swatch: None,
        title,
        name: None,
        lines,
        icon: None,
        warning,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pos;
    use serde_json::json;

    fn found(class: &str, layer: Layer, attrs: &[(&str, &str)], props: serde_json::Value) -> Found {
        Found {
            class: class.to_string(),
            attrs: attrs
                .iter()
                .map(|(k, v)| ((*k).to_string(), serde_json::Value::from(*v)))
                .collect(),
            layer,
            props: props.as_object().cloned().unwrap_or_default(),
            at: Pos {
                lon: -122.4,
                lat: 47.68,
            },
            distance_m: 3.0,
            shape: Shape::Point,
            datum: 12,
            chart: Default::default(),
        }
    }

    const BOAT: Boat = Boat {
        unit: DepthUnit::Metres,
        safety_depth: 3.0,
        safety_contour: 5.0,
        mast_height: 0.0,
    };

    /// A MapLibre expression of the kinds `style::danger_icon` uses, on a feature's properties.
    fn eval(e: &serde_json::Value, props: &serde_json::Value) -> serde_json::Value {
        use serde_json::Value as V;
        let Some(list) = e.as_array() else {
            return e.clone();
        };
        let op = list[0].as_str().unwrap();
        let arg = |i: usize| eval(&list[i], props);
        let num = |i: usize| arg(i).as_f64();
        match op {
            "get" => props
                .get(list[1].as_str().unwrap())
                .cloned()
                .unwrap_or(V::Null),
            "has" => V::Bool(props.get(list[1].as_str().unwrap()).is_some()),
            "all" => V::Bool((1..list.len()).all(|i| arg(i) == V::Bool(true))),
            "==" => V::Bool(arg(1) == arg(2) || num(1).is_some() && num(1) == num(2)),
            "<=" => V::Bool(matches!((num(1), num(2)), (Some(a), Some(b)) if a <= b)),
            ">=" => V::Bool(matches!((num(1), num(2)), (Some(a), Some(b)) if a >= b)),
            "match" => {
                let v = arg(1);
                let hit = list[2]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c.as_f64().is_some() && c.as_f64() == v.as_f64());
                if hit { arg(3) } else { arg(4) }
            }
            "case" => {
                let mut i = 1;
                while i + 1 < list.len() {
                    if arg(i) == V::Bool(true) {
                        return arg(i + 1);
                    }
                    i += 2;
                }
                arg(list.len() - 1)
            }
            _ => panic!("no {op} here"),
        }
    }

    #[test]
    fn a_precautionary_area_on_two_charts_is_listed_once() {
        let on = |scale, attrs: &[(&str, &str)]| {
            let mut f = found(
                "PRCARE",
                Layer::Areas,
                attrs,
                json!({ "kind": "precautionary" }),
            );
            f.chart.scale = scale;
            f.shape = Shape::Area;
            f
        };
        let coarse = on(180_000, &[("INFORM", "SG")]);
        let entries = explain(&[coarse.clone(), on(12_000, &[])], &BOAT);
        assert_eq!(entries.len(), 1, "{entries:#?}");
        assert_eq!(entries[0].title, "Precautionary area");
        assert!(!entries[0].lines.iter().any(|l| l.contains("SG")));
        // Where only the coarser chart has it, it's listed.
        assert_eq!(explain(std::slice::from_ref(&coarse), &BOAT).len(), 1);
        // A detailed chart's area beside the tap is another one: it doesn't hide the one the tap
        // is in.
        let mut beside = on(12_000, &[]);
        beside.shape = Shape::Line;
        let entries = explain(&[beside, coarse.clone()], &BOAT);
        let has_note = |e: &Entry| e.lines.iter().any(|l| l.contains("SG"));
        assert!(entries.iter().any(has_note), "{entries:#?}");
        // Nor does a chart without a scale hide the others'.
        let entries = explain(&[on(0, &[]), coarse], &BOAT);
        assert_eq!(entries.len(), 1, "{entries:#?}");
        assert!(has_note(&entries[0]));
    }

    #[test]
    fn a_traffic_lane_on_two_charts_is_listed_once() {
        let on = |scale, class: &str, kind: &str, attrs: &[(&str, &str)]| {
            let mut f = found(class, Layer::Areas, attrs, json!({ "kind": kind }));
            f.chart.scale = scale;
            f.shape = Shape::Area;
            f
        };
        let titles = |found: &[Found]| -> Vec<String> {
            explain(found, &BOAT).into_iter().map(|e| e.title).collect()
        };
        let coarse = on(180_000, "TSSLPT", "tss lane", &[("ORIENT", "354")]);
        let fine = on(12_000, "TSSLPT", "tss lane", &[("ORIENT", "355")]);
        let entries = explain(&[coarse.clone(), fine.clone()], &BOAT);
        assert_eq!(entries.len(), 1, "{entries:#?}");
        assert!(entries[0].lines.iter().any(|l| l.contains("355°")));
        // The coarser chart's edge a little off: the tap is in the detailed chart's lane only.
        let zone = on(180_000, "TSEZNE", "separation zone", &[]);
        assert_eq!(titles(&[zone.clone(), fine.clone()]), ["Traffic lane"]);
        // Alone, the coarser chart's is listed; and a precautionary area is something else.
        assert_eq!(titles(std::slice::from_ref(&coarse)), ["Traffic lane"]);
        let circle = on(180_000, "PRCARE", "precautionary", &[]);
        assert_eq!(
            titles(&[circle, fine]),
            ["Precautionary area", "Traffic lane"]
        );
    }

    #[test]
    fn the_tap_shows_the_maps_danger_symbol() {
        let style = crate::style::danger_icon(BOAT.safety_contour);
        let mut checked = 0;
        for kind in ["rock", "wreck", "obstruction"] {
            for watlev in [None, Some(1), Some(3), Some(4)] {
                for depth in [None, Some(2.0), Some(15.0), Some(30.0)] {
                    for area in [None, Some(1.0), Some(10.0)] {
                        for cat in [None, Some(2)] {
                            let mut props = serde_json::json!({ "kind": kind });
                            let o = props.as_object_mut().unwrap();
                            for (k, v) in [
                                ("watlev", watlev.map(f64::from)),
                                ("depth", depth),
                                ("area", area),
                                ("cat", cat.map(f64::from)),
                            ] {
                                if let Some(v) = v {
                                    o.insert(k.to_string(), v.into());
                                }
                            }
                            let map = eval(&style, &props);
                            let f = found("UWTROC", Layer::Dangers, &[], props.clone());
                            assert_eq!(
                                map.as_str(),
                                Some(danger_icon(&f, &BOAT).as_str()),
                                "{props}"
                            );
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(checked, 288);
    }

    #[test]
    fn an_area_on_two_charts_is_listed_once() {
        let fairway = found(
            "FAIRWY",
            Layer::Areas,
            &[("OBJNAM", "Keystone Harbor Channel")],
            serde_json::json!({}),
        );
        let cables = found("CBLARE", Layer::Areas, &[], serde_json::json!({}));
        // The coarse chart's copies after the fine chart's, as the tap finds them.
        let all = [fairway.clone(), cables.clone(), fairway, cables];
        let out = explain(&all, &BOAT);
        assert_eq!(out.len(), 2, "{out:?}");
    }

    #[test]
    fn what_the_tide_changes_at_a_spot() {
        let water = |datum| crate::objects::WaterAt {
            shoal: 10.0,
            deep: Some(20.0),
            datum,
        };
        // Open water: the depth area. Land, or no chart: nothing.
        let open = readings(&[], &BOAT, Some(&water(12)));
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].measure, Measure::Range(10.0, Some(20.0)));
        assert!(readings(&[], &BOAT, None).is_empty());

        let sounding = found(
            "SOUNDG",
            Layer::Soundings,
            &[],
            serde_json::json!({"depth": 14.0}),
        );
        // A sounding says more than the area around it.
        let here = readings(std::slice::from_ref(&sounding), &BOAT, Some(&water(12)));
        assert_eq!(here.len(), 1);
        assert_eq!(here[0].measure, Measure::Depth(14.0));

        // A danger's depth doesn't stand for the water's: the area is still given.
        let rock = found(
            "UWTROC",
            Layer::Dangers,
            &[("VALSOU", "2")],
            serde_json::json!({}),
        );
        let around = readings(std::slice::from_ref(&rock), &BOAT, Some(&water(12)));
        assert_eq!(around[0].measure, Measure::Depth(2.0));
        assert!(around[0].what.is_some());
        assert_eq!(around[1].measure, Measure::Range(10.0, Some(20.0)));

        // A bridge over the water; not over land, and not on a lake with its own datum.
        let bridge = found(
            "BRIDGE",
            Layer::Overhead,
            &[("VERCLR", "22")],
            serde_json::json!({}),
        );
        let over = readings(std::slice::from_ref(&bridge), &BOAT, Some(&water(12)));
        assert_eq!(over[0].what.as_deref(), Some("Bridge"));
        assert_eq!(over[0].measure, Measure::Clearance(22.0));
        assert_eq!(over.len(), 2, "and the water under it");
        assert!(readings(std::slice::from_ref(&bridge), &BOAT, None).is_empty());
        assert!(readings(&[bridge, sounding], &BOAT, Some(&water(24))).is_empty());
    }

    #[test]
    fn a_green_buoy_with_its_light() {
        let buoy = found(
            "BOYLAT",
            Layer::Marks,
            &[
                ("CATLAM", "1"),
                ("COLOUR", "4"),
                ("BOYSHP", "4"),
                ("OBJNAM", "SR 5"),
            ],
            serde_json::json!({"kind": "buoy", "cat": "lateral", "icon": "mk-buoy-lateral-4-4-0-0"}),
        );
        let light = found(
            "LIGHTS",
            Layer::Lights,
            &[
                ("LITCHR", "2"),
                ("COLOUR", "4"),
                ("SIGPER", "4"),
                ("VALNMR", "4"),
            ],
            serde_json::json!({}),
        );
        let entries = explain(&[buoy, light], &BOAT);
        assert_eq!(entries.len(), 1, "{entries:#?}");
        let e = &entries[0];
        assert_eq!(e.title, "Green port-side buoy");
        assert_eq!(e.name.as_deref(), Some("SR 5"));
        assert_eq!(e.icon.as_deref(), Some("mk-buoy-lateral-4-4-0-0"));
        assert_eq!(
            e.lines,
            [
                "Heading in from sea, keep it on your left (port side).",
                "Shape: a pillar.",
                "Light: flashes green every 4 seconds (Fl G 4s). Visible about 4 nautical miles."
            ]
        );
    }

    #[test]
    fn special_marks_say_what_they_are_for() {
        // Centennial Park Research Lighted Buoy I (US4WA1GK): an ODAS buoy, private.
        let buoy = found(
            "BOYSPP",
            Layer::Marks,
            &[
                ("CATSPM", "9"),
                ("COLOUR", "6"),
                ("BOYSHP", "2"),
                ("STATUS", "8"),
            ],
            serde_json::json!({"kind": "buoy", "cat": "special"}),
        );
        let e = &explain(&[buoy], &BOAT)[0];
        assert_eq!(e.title, "Yellow data buoy (special mark)");
        assert_eq!(
            e.lines,
            [
                "Collects ocean or weather data (ODAS). Keep clear.",
                "Shape: a can (flat top).",
                "Privately maintained."
            ]
        );
        // No purpose given: say what it isn't. A note is shown, not pointed to.
        let other = found(
            "BOYSPP",
            Layer::Marks,
            &[("COLOUR", "6"), ("INFORM", "Race mark, May to September")],
            serde_json::json!({"kind": "buoy", "cat": "special"}),
        );
        let e = &explain(&[other], &BOAT)[0];
        assert_eq!(e.title, "Yellow special buoy");
        assert_eq!(
            e.lines,
            [
                "Not a navigation mark: it marks a special area or feature.",
                "Note: Race mark, May to September"
            ]
        );
    }

    #[test]
    fn cardinal_colours_go_in_a_line() {
        let buoy = found(
            "BOYCAR",
            Layer::Marks,
            &[("CATCAM", "1"), ("COLOUR", "2,6"), ("COLPAT", "1")],
            serde_json::json!({"kind": "buoy", "cat": "cardinal"}),
        );
        let e = &explain(&[buoy], &BOAT)[0];
        assert_eq!(e.title, "North cardinal buoy");
        assert!(
            e.lines
                .contains(&"Colors: black and yellow in horizontal bands.".to_string())
        );
    }

    #[test]
    fn lights_in_words() {
        let light = |attrs: &[(&str, &str)]| {
            light_words(
                &found("LIGHTS", Layer::Lights, attrs, serde_json::json!({})),
                &BOAT,
            )
        };
        assert_eq!(
            light(&[
                ("LITCHR", "2"),
                ("SIGGRP", "(2)"),
                ("COLOUR", "3"),
                ("SIGPER", "6")
            ]),
            "flashes red 2 times every 6 seconds (Fl(2) R 6s)."
        );
        assert_eq!(
            light(&[("LITCHR", "1"), ("COLOUR", "6")]),
            "steady yellow (F Y)."
        );
        assert_eq!(
            light(&[
                ("LITCHR", "4"),
                ("COLOUR", "1"),
                ("SIGPER", "1"),
                ("HEIGHT", "12")
            ]),
            "quick flashes white every second (Q W 1s). 12 m above the water."
        );
        assert_eq!(
            light(&[
                ("LITCHR", "12"),
                ("SIGGRP", "(A)"),
                ("COLOUR", "1"),
                ("SIGPER", "8")
            ]),
            "flashes white the Morse letter A every 8 seconds (Mo(A) W 8s)."
        );
    }

    #[test]
    fn dangers_warn_by_safety_depth() {
        let rock = |depth: &str| {
            found(
                "UWTROC",
                Layer::Dangers,
                &[("VALSOU", depth), ("WATLEV", "3")],
                serde_json::json!({"kind": "rock", "depth": depth.parse::<f64>().unwrap(), "watlev": 3, "area": 10.0}),
            )
        };
        let shallow = &explain(&[rock("1.5")], &BOAT)[0];
        assert_eq!(shallow.title, "Underwater rock");
        assert!(shallow.warning);
        assert_eq!(shallow.icon.as_deref(), Some("dg-isolated"));
        assert_eq!(
            shallow.lines[0],
            "Depth over it: 1.5 m at average daily low tide (MLLW). Extra-low tides can result in water levels lower than indicated here."
        );
        assert_eq!(
            shallow.lines[1],
            "Shallower than your safety depth (3 m): keep clear."
        );
        // Unknown depth, or drying: keep clear, whatever the safety depth.
        let wreck = found(
            "WRECKS",
            Layer::Dangers,
            &[("CATWRK", "2")],
            serde_json::json!({}),
        );
        let e = &explain(&[wreck], &BOAT)[0];
        assert_eq!(e.lines, ["Depth unknown, keep clear."]);
        assert!(e.warning);
        // ...but its symbol isn't the isolated-danger octagon, even in deep water: there's no
        // depth to compare with the safety contour (Chart No. 1 K1).
        let deep_water = found(
            "WRECKS",
            Layer::Dangers,
            &[("CATWRK", "2")],
            serde_json::json!({"kind": "wreck", "cat": 2, "area": 20.0}),
        );
        assert_eq!(
            explain(&[deep_water], &BOAT)[0].icon.as_deref(),
            Some("dg-wreck-dangerous")
        );
        let dries = found(
            "UWTROC",
            Layer::Dangers,
            &[("WATLEV", "4")],
            serde_json::json!({}),
        );
        assert_eq!(
            explain(&[dries], &BOAT)[0].lines,
            [
                "Covered at high tide, uncovered at low tide.",
                "Keep clear."
            ]
        );
        let deep = &explain(&[rock("8")], &BOAT)[0];
        assert!(!deep.warning);
        assert_eq!(deep.icon.as_deref(), Some("dg-hazard"));
        // A depth below zero (it dries) with no WATLEV saying so: a danger, as the look-ahead
        // has it.
        let drying = found(
            "OBSTRN",
            Layer::Dangers,
            &[("VALSOU", "-1")],
            serde_json::json!({"kind": "obstruction", "depth": -1.0, "area": 10.0}),
        );
        let e = &explain(&[drying], &BOAT)[0];
        assert!(e.warning);
        assert_eq!(e.lines.last().map(String::as_str), Some("Keep clear."));
    }

    #[test]
    fn bridges_say_whether_the_mast_fits() {
        let mut bridge = found(
            "BRIDGE",
            Layer::Overhead,
            &[
                ("CATBRG", "1"),
                ("VERCLR", "12.2"),
                ("OBJNAM", "Ballard Bridge"),
            ],
            serde_json::json!({"kind": "bridge", "clr": 12.2}),
        );
        bridge.chart.vertical_datum = 16;
        let boat = |mast| Boat {
            unit: DepthUnit::Feet,
            mast_height: mast,
            ..BOAT
        };
        let e = &explain(std::slice::from_ref(&bridge), &boat(0.0))[0];
        assert_eq!(e.title, "Bridge");
        assert_eq!(e.name.as_deref(), Some("Ballard Bridge"));
        assert_eq!(
            e.callout,
            [
                "Clearance under it: 40 ft at average high tide (MHW). Higher tides leave less room.",
                "Enter your mast height in Settings to check it fits."
            ]
        );
        assert!(e.lines.is_empty());
        assert!(!e.warning);
        // Over the Ship Canal, on the lakes' own datum: no tide to speak of.
        let mut canal = bridge.clone();
        canal.datum = 24;
        let e = &explain(std::slice::from_ref(&canal), &boat(0.0))[0];
        assert_eq!(
            e.callout[0],
            "Clearance under it: 40 ft, as charted. There's no tide here."
        );
        let e = &explain(std::slice::from_ref(&bridge), &boat(15.0))[0];
        assert_eq!(e.callout[1], "Too low for your mast (49 ft).");
        assert!(e.warning);
        let e = &explain(std::slice::from_ref(&bridge), &boat(9.0))[0];
        assert_eq!(e.callout[1], "Your mast (30 ft) fits, with 10 ft to spare.");
        assert!(!e.warning);
        // An opening bridge: closed and open, and it has to open.
        let mut bascule = found(
            "BRIDGE",
            Layer::Overhead,
            &[("CATBRG", "5"), ("VERCCL", "9.1"), ("VERCOP", "39.6")],
            serde_json::json!({"kind": "bridge", "opening": true, "clr": 9.1}),
        );
        bascule.chart.vertical_datum = 16;
        let e = &explain(&[bascule], &boat(15.0))[0];
        assert_eq!(e.title, "Bascule bridge");
        assert_eq!(e.callout[1], "When open: 130 ft.");
        assert_eq!(
            e.callout[2],
            "Too low for your mast (49 ft) unless it opens."
        );
        // A power line: its safe clearance, and why.
        let mut power = found(
            "CBLOHD",
            Layer::Overhead,
            &[("CATCBL", "1"), ("VERCLR", "30"), ("VERCSA", "25")],
            serde_json::json!({"kind": "cable", "power": true, "clr": 25.0}),
        );
        power.chart.vertical_datum = 16;
        let e = &explain(&[power], &boat(0.0))[0];
        assert_eq!(e.title, "Overhead power line");
        assert!(e.lines[0].starts_with("Safe clearance under it: 82 ft"));
        assert!(e.lines[1].starts_with("The wires are 98 ft up"));
    }

    #[test]
    fn the_spans_of_one_bridge_are_one_entry() {
        let span = |attrs: &[(&str, &str)]| {
            found(
                "BRIDGE",
                Layer::Overhead,
                attrs,
                serde_json::json!({"kind": "bridge"}),
            )
        };
        let opening = span(&[("CATBRG", "5"), ("VERCCL", "12.4"), ("HORCLR", "39.9")]);
        let approach = span(&[("CATBRG", "1")]);
        let entries = explain(
            &[approach.clone(), opening.clone(), approach.clone()],
            &BOAT,
        );
        // One bridge: the opening span, with the clearance, and that its fixed spans have none.
        assert_eq!(entries.len(), 1, "{entries:#?}");
        assert_eq!(entries[0].title, "Bascule bridge");
        assert!(entries[0].callout[0].starts_with("Clearance when closed"));
        assert!(
            entries[0]
                .lines
                .iter()
                .any(|l| l == "Its fixed spans beside it have no clearance charted.")
        );
        // Without a span that has a clearance, a span with none says so.
        let entries = explain(std::slice::from_ref(&approach), &BOAT);
        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].callout[0],
            "Clearance not charted for this bridge."
        );
        // Another chart's bridge isn't one of these spans.
        let mut other = approach;
        other.chart.name = "US4OTHER".to_string();
        assert_eq!(explain(&[opening, other], &BOAT).len(), 2);
    }

    #[test]
    fn boundaries_come_with_a_sample_of_their_line() {
        let area = |class: &str, attrs: &[(&str, &str)], kind: &str, shape: Shape| {
            let mut f = found(
                class,
                Layer::Areas,
                attrs,
                serde_json::json!({ "kind": kind }),
            );
            f.shape = shape;
            f
        };
        let swatch = |f: Found| explain(&[f], &BOAT)[0].swatch.clone().unwrap();
        // A restricted area: the map's thin magenta dashes, as an outline.
        let s = swatch(area(
            "RESARE",
            &[("RESTRN", "7")],
            "restricted",
            Shape::Area,
        ));
        assert_eq!(s.shape, "area");
        assert_eq!(s.line.as_deref(), Some(colour::AREA_LIMIT));
        assert_eq!(
            (s.width, s.dash.clone(), s.opacity),
            (1.0, vec![5.0, 3.0], 0.6)
        );
        assert!(s.fill.is_none());
        // A caution area is quieter (drawn only when zoomed in).
        let s = swatch(area("CTNARE", &[], "caution", Shape::Area));
        assert_eq!(s.opacity, 0.5);
        // The edge of a traffic scheme: a heavier dash, as a stroke across.
        let s = swatch(area("TSSBND", &[], "tss boundary", Shape::Line));
        assert_eq!(
            (s.shape, s.width, s.dash.clone()),
            ("line", 2.5, vec![4.0, 2.5])
        );
        // A separation zone is filled, not outlined.
        let s = swatch(area("TSEZNE", &[], "separation zone", Shape::Area));
        assert_eq!(s.fill.as_deref(), Some(colour::TSS_ZONE));
        assert!(s.line.is_none());
        // A cable is a wave; an anchorage's limit is thin green dashes.
        assert!(swatch(area("CBLSUB", &[], "submarine cable", Shape::Line)).wave);
        let s = swatch(area("ACHARE", &[], "anchorage", Shape::Area));
        assert_eq!(s.line.as_deref(), Some(colour::ANCHORAGE));
        // Every one is also in the JSON the app reads.
        let e = &explain(&[area("RESARE", &[], "restricted", Shape::Area)], &BOAT)[0];
        let json = serde_json::to_value(e).unwrap();
        assert_eq!(json["swatch"]["line"], colour::AREA_LIMIT);
        assert_eq!(json["swatch"]["dash"], serde_json::json!([5.0, 3.0]));
    }

    #[test]
    fn an_area_shows_its_maps_symbol_over_its_outline() {
        let caution = found(
            "CTNARE",
            Layer::Areas,
            &[],
            serde_json::json!({ "kind": "caution", "symbol": "ar-caution" }),
        );
        let e = &explain(&[caution], &BOAT)[0];
        assert_eq!(e.icon.as_deref(), Some("ar-caution"));
        assert!(e.swatch.is_some());
    }

    #[test]
    fn a_crowded_tap_lists_everything() {
        let rocks: Vec<Found> = (0..12)
            .map(|i| {
                found(
                    "UWTROC",
                    Layer::Dangers,
                    &[("OBJNAM", &format!("Rock {i}"))],
                    serde_json::json!({}),
                )
            })
            .collect();
        let mut all = rocks;
        all.push(found(
            "CTNARE",
            Layer::Areas,
            &[],
            serde_json::json!({ "kind": "caution" }),
        ));
        let entries = explain(&all, &BOAT);
        assert_eq!(entries.len(), 13);
        assert_eq!(entries[12].title, "Caution area");
    }

    #[test]
    fn a_tap_far_out_lists_the_first_ones_and_how_many_more() {
        let mut all: Vec<Found> = (0..80)
            .map(|i| {
                found(
                    "UWTROC",
                    Layer::Dangers,
                    &[("OBJNAM", &format!("Rock {i}"))],
                    serde_json::json!({}),
                )
            })
            .collect();
        all.push(found(
            "CTNARE",
            Layer::Areas,
            &[],
            serde_json::json!({ "kind": "caution" }),
        ));
        let entries = explain(&all, &BOAT);
        // 50 rocks, the area the tap is in, and the rest counted.
        assert_eq!(entries.len(), MOST + 2);
        assert_eq!(entries[MOST].title, "Caution area");
        assert_eq!(entries[MOST + 1].title, "30 more here");
    }

    #[test]
    fn areas_in_words() {
        let area = |class: &str, attrs: &[(&str, &str)], kind: &str| {
            let mut f = found(
                class,
                Layer::Areas,
                attrs,
                serde_json::json!({ "kind": kind }),
            );
            f.shape = Shape::Area;
            f
        };
        let cable = area("CBLARE", &[("RESTRN", "2,6,24")], "cable area");
        let e = &explain(&[cable], &BOAT)[0];
        assert_eq!(e.title, "Cable area");
        assert_eq!(
            e.lines,
            [
                "Submarine cables.",
                "Anchoring restricted. Trawling restricted. No dragging (anchors, nets)."
            ]
        );
        let lane = area("TSSLPT", &[("ORIENT", "157")], "tss lane");
        let e = &explain(&[lane], &BOAT)[0];
        assert_eq!(e.title, "Traffic lane");
        assert_eq!(e.lines[0], "Ships here head 157° (southeast).");
        let no_entry = area("RESARE", &[("RESTRN", "7"), ("CATREA", "9")], "restricted");
        let e = &explain(&[no_entry], &BOAT)[0];
        assert_eq!((e.title.as_str(), e.warning), ("Military area", true));
        let anchorage = area(
            "ACHARE",
            &[("CATACH", "7"), ("OBJNAM", "Port Madison")],
            "anchorage",
        );
        let e = &explain(&[anchorage], &BOAT)[0];
        assert_eq!(e.title, "Small-craft anchorage");
        assert_eq!(e.name.as_deref(), Some("Port Madison"));
    }

    #[test]
    fn harbour_structures_in_words() {
        let breakwater = found(
            "SLCONS",
            Layer::Structures,
            &[
                ("CATSLC", "1"),
                ("WATLEV", "4"),
                ("OBJNAM", "Shilshole Bay Marina Breakwater"),
            ],
            serde_json::json!({"kind": "breakwater", "watlev": 4}),
        );
        let e = &explain(&[breakwater], &BOAT)[0];
        assert_eq!(e.title, "Breakwater");
        assert_eq!(e.name.as_deref(), Some("Shilshole Bay Marina Breakwater"));
        assert_eq!(
            e.lines,
            ["Covered at high tide, uncovered at low tide: keep clear."]
        );
        assert!(e.warning);
        let dolphin = found(
            "MORFAC",
            Layer::Marks,
            &[("CATMOR", "1")],
            serde_json::json!({"kind": "dolphin", "watlev": 0}),
        );
        let mut dolphin = dolphin;
        dolphin.layer = Layer::Structures;
        let e = &explain(&[dolphin], &BOAT)[0];
        assert_eq!(
            (e.title.as_str(), e.icon.as_deref()),
            ("Dolphin", Some("st-dolphin"))
        );
        assert!(!e.warning);
    }

    #[test]
    fn depths_in_the_users_unit() {
        let feet = Boat {
            unit: DepthUnit::Feet,
            ..BOAT
        };
        let s = found(
            "SOUNDG",
            Layer::Soundings,
            &[],
            serde_json::json!({"depth": 2.0}),
        );
        let e = &explain(&[s], &feet)[0];
        assert_eq!(e.title, "Depth 7 ft");
        assert!(e.warning);
        // In the Ship Canal (a local datum): no word of tides.
        let mut canal = found(
            "SOUNDG",
            Layer::Soundings,
            &[],
            serde_json::json!({"depth": 2.0}),
        );
        canal.datum = 24;
        assert_eq!(
            explain(&[canal], &feet)[0].lines[0],
            "7 ft, measured from the chart's local water level, not from a tide."
        );
        // Open water and land: nothing to explain.
        let mut area = found(
            "DEPARE",
            Layer::DepthAreas,
            &[("DRVAL1", "5")],
            serde_json::json!({}),
        );
        area.shape = Shape::Area;
        assert!(explain(&[area], &BOAT).is_empty());
        assert_eq!(length(40.0, DepthUnit::Metres), "40 m");
        assert_eq!(length(3.25, DepthUnit::Fathoms), "1.8 fm");
    }
}
