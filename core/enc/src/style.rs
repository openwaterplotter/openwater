//! The MapLibre style for compiled chart tiles (ADR-0003: "a generated style for each
//! palette"). Its colors are the day palette's.
//!
//! Settings-dependent parts (safety depth and the shallow/safety/deep contours) are plain
//! style expressions, so the app can change them at run time by setting paint properties,
//! without recompiling tiles: see [`depth_area_colour`] and friends, which the app mirrors.
//!
//! Colours are our own, following the S-52 *ideas* in its specification (darker blue for
//! shallower water, drying areas green, safety contour emphasised), not the IHO's colour
//! tables (Q15).

use crate::detail::{Kind, SHORE_M};
use crate::explain::DepthUnit;
use serde_json::{Value, json};

/// Day palette.
pub mod colour {
    pub const NO_DATA: &str = "#d3d6d9";
    pub const LAND: &str = "#e4d5a5";
    pub const COAST: &str = "#4d4031";
    /// Drying (intertidal) areas: uncovered at low water, covered at high water.
    pub const DRYING: &str = "#a3c99c";
    pub const VERY_SHALLOW: &str = "#86b6e0";
    pub const SHALLOW: &str = "#aacdea";
    pub const MEDIUM: &str = "#cfe2f2";
    pub const DEEP: &str = "#f4f8fb";
    pub const CONTOUR: &str = "#7792a8";
    pub const SAFETY_CONTOUR: &str = "#1e2a33";
    pub const SOUNDING_SHALLOW: &str = "#111418";
    pub const SOUNDING_DEEP: &str = "#7c848c";
    /// Soundings with the tide in them (FR-ENV-004): purple, darker under the safety depth.
    pub const SOUNDING_TIDE_SHALLOW: &str = "#4a1d96";
    pub const SOUNDING_TIDE: &str = "#8a6bc4";
    pub const LIGHT: &str = "#b5179e";
    pub const DANGER_TEXT: &str = "#1b1f24";
    pub const DANGER_OUTLINE: &str = "#3a3f44";
    /// Names: water in blue italics, land in brown italics, towns and landmarks dark.
    pub const SEA_NAME: &str = "#2f5f8a";
    pub const LAND_NAME: &str = "#6b5532";
    pub const TOWN_NAME: &str = "#2b2f33";
    /// Bridges grey (S-52's CHGRD), overhead cables and pipes dark and dashed.
    pub const BRIDGE: &str = "#9ba1a8";
    pub const BRIDGE_EDGE: &str = "#5d646c";
    pub const OVERHEAD: &str = "#3d434a";
    /// Harbour structures: land-coloured with the coast's dark edge (ECDIS, Chart No. 1 F).
    pub const STRUCTURE_EDGE: &str = "#4d4031";
    /// Areas and routeing (ECDIS): limits magenta, traffic separation zones and lines lilac.
    pub const AREA_LIMIT: &str = "#b03c95";
    pub const TSS_ZONE: &str = "#dcb6d6";
    /// Anchorage limits thin green.
    pub const ANCHORAGE: &str = "#3f9b54";
}

/// How a line is drawn: its day colour, width, dash pattern (in line widths; empty: solid) and
/// opacity. The map's layers and the tap panel's swatches (enc::explain) both read these, so
/// what the panel shows beside a boundary is what the map draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineLook {
    pub colour: &'static str,
    pub width: f64,
    pub dash: &'static [f64],
    pub opacity: f64,
}

impl LineLook {
    const fn new(colour: &'static str, width: f64, dash: &'static [f64], opacity: f64) -> Self {
        LineLook {
            colour,
            width,
            dash,
            opacity,
        }
    }

    /// The layer's `paint` for it.
    fn paint(&self) -> Value {
        let mut paint = serde_json::Map::new();
        paint.insert("line-color".to_string(), json!(self.colour));
        paint.insert("line-width".to_string(), json!(self.width));
        if !self.dash.is_empty() {
            paint.insert("line-dasharray".to_string(), json!(self.dash));
        }
        if self.opacity < 1.0 {
            paint.insert("line-opacity".to_string(), json!(self.opacity));
        }
        Value::Object(paint)
    }
}

/// The line looks of areas, routeing, overhead objects and harbour structures.
pub mod look {
    use super::{LineLook, colour};

    /// An area's limit, and a caution or information area's (drawn only when zoomed in).
    pub const LIMIT: LineLook = LineLook::new(colour::AREA_LIMIT, 1.0, &[5.0, 3.0], 0.6);
    pub const LIMIT_QUIET: LineLook = LineLook::new(colour::AREA_LIMIT, 1.0, &[5.0, 3.0], 0.5);
    pub const LANE_EDGE: LineLook = LineLook::new(colour::AREA_LIMIT, 1.0, &[], 0.8);
    pub const TSS_BOUNDARY: LineLook = LineLook::new(colour::AREA_LIMIT, 2.5, &[4.0, 2.5], 1.0);
    pub const FERRY: LineLook = LineLook::new(colour::AREA_LIMIT, 1.0, &[6.0, 2.0, 1.0, 2.0], 0.5);
    pub const ANCHORAGE_LIMIT: LineLook = LineLook::new(colour::ANCHORAGE, 1.0, &[4.0, 3.0], 1.0);
    pub const PIPELINE: LineLook = LineLook::new(colour::AREA_LIMIT, 1.2, &[6.0, 3.0], 0.7);
    pub const SEPARATION_LINE: LineLook = LineLook::new(colour::TSS_ZONE, 5.0, &[], 1.0);
    /// A submarine cable is a wave; its colour and opacity.
    pub const CABLE_WAVE: LineLook = LineLook::new(colour::AREA_LIMIT, 2.0, &[], 0.6);
    /// Separation zones and roundabouts are filled, not outlined.
    pub const ZONE_FILL: (&str, f64) = (colour::TSS_ZONE, 0.6);

    pub const BRIDGE_OUTLINE: LineLook = LineLook::new(colour::BRIDGE_EDGE, 1.2, &[], 1.0);
    pub const BRIDGE_LINE: LineLook = LineLook::new(colour::BRIDGE_EDGE, 3.0, &[], 1.0);
    pub const PIPE: LineLook = LineLook::new(colour::OVERHEAD, 1.6, &[], 1.0);
    pub const CABLE: LineLook = LineLook::new(colour::OVERHEAD, 1.6, &[4.0, 2.5], 1.0);
    pub const CONVEYOR: LineLook = LineLook::new(colour::OVERHEAD, 3.0, &[3.0, 1.5], 1.0);

    /// A structure's edge: an area's, a line's, and a tidal or submerged one's (dashed).
    pub const STRUCTURE_AREA_EDGE: LineLook = LineLook::new(colour::STRUCTURE_EDGE, 1.0, &[], 1.0);
    pub const STRUCTURE_LINE: LineLook = LineLook::new(colour::STRUCTURE_EDGE, 2.0, &[], 1.0);
    pub const STRUCTURE_TIDAL: LineLook =
        LineLook::new(colour::STRUCTURE_EDGE, 1.5, &[3.0, 2.0], 1.0);
}

/// The contours that split the depth shades, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthSettings {
    pub shallow_contour: f64,
    pub safety_contour: f64,
    pub deep_contour: f64,
    /// The user's safety depth: soundings shallower than this are emphasised.
    pub safety_depth: f64,
}

/// S-52's rule for picking the safety contour: the shallowest contour in the data that is
/// at least as deep as the safety depth (or the deepest there is).
pub fn pick_contour(contours: &[f64], depth: f64) -> f64 {
    contours
        .iter()
        .copied()
        .find(|&c| c >= depth)
        .or_else(|| contours.last().copied())
        .unwrap_or(depth)
}

/// The depth and land areas' edge: none. One round water shows the tiles' seams, and a coarse
/// chart's land has its edge under the finer chart's water, where it would show as a hairline.
/// The coastline is drawn over the land's edge and smooths it.
const NO_EDGE: &str = "rgba(0, 0, 0, 0)";

pub fn depth_area_colour(s: &DepthSettings) -> Value {
    json!([
        "case",
        [
            "all",
            ["<", ["get", "drval1"], 0],
            ["<=", ["get", "drval2"], 0]
        ],
        colour::DRYING,
        ["<", ["get", "drval1"], s.shallow_contour],
        colour::VERY_SHALLOW,
        ["<", ["get", "drval1"], s.safety_contour],
        colour::SHALLOW,
        ["<", ["get", "drval1"], s.deep_contour],
        colour::MEDIUM,
        colour::DEEP
    ])
}

pub fn contour_colour(s: &DepthSettings) -> Value {
    json!([
        "case",
        ["==", ["get", "valdco"], s.safety_contour],
        colour::SAFETY_CONTOUR,
        colour::CONTOUR
    ])
}

pub fn contour_width(s: &DepthSettings) -> Value {
    json!([
        "case",
        ["==", ["get", "valdco"], s.safety_contour],
        2.5,
        0.8
    ])
}

pub fn sounding_colour(s: &DepthSettings) -> Value {
    json!([
        "case",
        ["<", ["get", "depth"], s.safety_depth],
        colour::SOUNDING_SHALLOW,
        colour::SOUNDING_DEEP
    ])
}

/// Hide point objects below the zoom their SCAMIN asks for.
fn scamin_filter() -> Value {
    json!([">=", ["zoom"], ["coalesce", ["get", "minz"], 0]])
}

/// Whether a danger (rock, wreck, obstruction) is an **isolated danger** to this boat (S-52,
/// Chart No. 1 K1: "isolated danger of depth less than the safety contour"): its charted
/// depth no deeper than the safety contour, in water at least as deep as the safety contour.
/// Only with a charted depth (a danger of unknown depth can't be compared): those, and drying
/// rocks without a drying height, keep their own symbols. The same danger in water that's
/// already shallow (along a shore) isn't one either: it's inside the shaded shallow area
/// already. Both apps restyle this through [`depth_restyle`] when the safety contour changes;
/// the tap panel's `explain::danger_icon` makes the same choice in Rust.
pub fn danger_is_isolated(safety_contour: f64) -> Value {
    json!([
        "all",
        ["has", "depth"],
        ["<=", ["get", "depth"], safety_contour],
        ["has", "area"],
        [">=", ["get", "area"], safety_contour]
    ])
}

/// What each layer shows at the map's zoom, by the table (detail.rs): its whole filter, for the
/// layers the table decides.
fn table_filters() -> Vec<(&'static str, Value)> {
    let point = json!(["==", ["geometry-type"], "Point"]);
    let polygon = json!(["==", ["geometry-type"], "Polygon"]);
    let line = json!(["==", ["geometry-type"], "LineString"]);
    let kind = |k: &str| json!(["==", ["get", "kind"], k]);
    let aids = json!([
        "case",
        ["has", "far"],
        Kind::FarLights.shown(),
        Kind::Marks.shown()
    ]);
    // One with a light shows together with its flare, a layer of its own, and the two sides of a
    // channel together.
    let marks = json!([
        "case",
        ["any", ["has", "pair"], ["has", "far"], ["has", "lit"]],
        aids,
        Kind::Marks.shown_where_it_fits()
    ]);
    let shore_rock = json!([
        "all",
        kind("rock"),
        ["<", ["coalesce", ["get", "area"], 99], SHORE_M]
    ]);
    let (lanes, limits) = (Kind::Lanes.shown(), Kind::Limits.shown());
    let overhead = Kind::Overhead.shown();
    let wires = Kind::Overhead.shown_later(WIRES_LATER);
    let by_scheme = json!(["case", lane_part(), lanes, limits]);
    let watlev = |values: &[u8]| json!(["match", ["get", "watlev"], values, true, false]);
    let structures = Kind::Structures.shown();
    let piles = Kind::Piles.shown();
    let symbol_pile = json!([
        "match",
        ["get", "kind"],
        ["dolphin", "deviation dolphin", "mooring buoy"],
        true,
        false
    ]);
    vec![
        ("depcnt", Kind::DepthLines.shown()),
        ("soundg", Kind::DepthNumbers.shown()),
        (
            "areas-zone",
            json!([
                "all",
                lanes,
                polygon,
                [
                    "match",
                    ["get", "kind"],
                    ["separation zone", "roundabout"],
                    true,
                    false
                ]
            ]),
        ),
        (
            "areas-separation-line",
            json!(["all", lanes, kind("separation line")]),
        ),
        ("areas-lane-edge", json!(["all", lanes, kind("lane edge")])),
        (
            "areas-tss-boundary",
            json!(["all", lanes, kind("tss boundary")]),
        ),
        ("areas-ferry", json!(["all", limits, kind("ferry route")])),
        (
            "areas-anchorage",
            json!(["all", limits, polygon, kind("anchorage")]),
        ),
        (
            "areas-cable",
            json!([
                "all",
                Kind::Limits.shown_later(CABLES_LATER),
                kind("submarine cable")
            ]),
        ),
        (
            "areas-pipeline",
            json!([
                "all",
                Kind::Limits.shown_later(CABLES_LATER),
                kind("submarine pipeline")
            ]),
        ),
        (
            "areas-limit",
            // A precautionary area's limit comes as lines of its own, without the cuts where two
            // charts meet (items.rs).
            json!([
                "all",
                by_scheme,
                ["!", quiet_area()],
                [
                    "==",
                    ["geometry-type"],
                    ["case", kind("precautionary"), "LineString", "Polygon"]
                ],
                [
                    "!",
                    [
                        "match",
                        ["get", "kind"],
                        [
                            "separation zone",
                            "roundabout",
                            "tss lane",
                            "anchorage",
                            "cable area",
                            "pipeline area"
                        ],
                        true,
                        false
                    ]
                ]
            ]),
        ),
        (
            "areas-limit-quiet",
            json!([
                "all",
                Kind::Limits.shown_later(QUIET_LATER),
                polygon,
                quiet_area()
            ]),
        ),
        (
            "areas-label",
            json!([
                "all",
                by_scheme,
                ["!=", ["get", "symbol"], "ar-arrow"],
                [
                    "any",
                    Kind::Limits.shown_later(QUIET_SYMBOLS_LATER),
                    [
                        "!",
                        [
                            "any",
                            quiet_area(),
                            [
                                "match",
                                ["get", "kind"],
                                ["cable area", "pipeline area"],
                                true,
                                false
                            ]
                        ]
                    ]
                ]
            ]),
        ),
        (
            "areas-arrow",
            json!([
                "all",
                Kind::Lanes.shown_later(ARROWS_LATER),
                ["==", ["get", "symbol"], "ar-arrow"]
            ]),
        ),
        (
            "structures-area",
            json!(["all", structures, polygon, ["!=", ["get", "watlev"], 3]]),
        ),
        (
            "structures-edge",
            json!([
                "all",
                structures,
                ["!=", ["geometry-type"], "Point"],
                ["!", watlev(&[3, 4, 5])]
            ]),
        ),
        (
            "structures-edge-tidal",
            json!([
                "all",
                structures,
                ["!=", ["geometry-type"], "Point"],
                watlev(&[3, 4, 5])
            ]),
        ),
        (
            "structures-dot",
            json!(["all", piles, point, ["!", symbol_pile]]),
        ),
        (
            "structures-point",
            json!(["all", piles, point, symbol_pile]),
        ),
        ("overhead-area", json!(["all", overhead, polygon])),
        ("overhead-outline", json!(["all", overhead, polygon])),
        (
            "overhead-bridge",
            json!(["all", overhead, line, kind("bridge")]),
        ),
        ("overhead-pipe", json!(["all", wires, line, kind("pipe")])),
        ("overhead-cable", json!(["all", wires, line, kind("cable")])),
        (
            "overhead-conveyor",
            json!(["all", wires, line, kind("conveyor")]),
        ),
        ("overhead-pylon", json!(["all", piles, point])),
        ("overhead-label", Kind::Clearances.shown()),
        (
            "dangers-area",
            json!([
                "all",
                Kind::Dangers.shown(),
                ["!=", ["geometry-type"], "Point"]
            ]),
        ),
        (
            "dangers",
            json!([
                "all",
                point,
                [
                    "case",
                    shore_rock,
                    Kind::ShoreRocks.shown(),
                    Kind::Dangers.shown()
                ]
            ]),
        ),
        ("lights", aids.clone()),
        (
            "lights-label",
            json!([
                "all",
                [">=", ["zoom"], Kind::Marks.show().from + LIGHT_WORDS_LATER],
                [
                    "case",
                    ["has", "far"],
                    Kind::FarLights.words_shown(),
                    Kind::Marks.words_shown()
                ]
            ]),
        ),
        ("marks", json!(["all", ["!", always_drawn()], marks])),
        ("marks-always", json!(["all", always_drawn(), marks])),
    ]
}

/// How many zoom levels after the rest of their kind: submarine cables and pipelines; overhead
/// cables, pipes and conveyors, after bridges; the limits of areas that only inform, and their
/// symbols; traffic lanes' arrows; what lights say.
const CABLES_LATER: f64 = 1.0;
const WIRES_LATER: f64 = 2.0;
const QUIET_LATER: f64 = 3.0;
const QUIET_SYMBOLS_LATER: f64 = 2.0;
const ARROWS_LATER: f64 = 2.0;
const LIGHT_WORDS_LATER: f64 = 3.0;

/// A traffic separation scheme's part, or a precautionary area.
fn lane_part() -> Value {
    json!([
        "any",
        scheme_part(),
        ["==", ["get", "kind"], "precautionary"]
    ])
}

/// The danger's symbol in the sprite (symbols::DANGERS; Chart No. 1 section K, ECDIS).
pub fn danger_icon(safety_contour: f64) -> Value {
    let dries = json!(["match", ["get", "watlev"], [1, 2, 4, 5], true, false]);
    json!([
        "case",
        danger_is_isolated(safety_contour),
        "dg-isolated",
        ["all", ["==", ["get", "kind"], "rock"], dries.clone()],
        "dg-rock-awash",
        ["has", "depth"],
        [
            "case",
            ["<=", ["get", "depth"], 20],
            "dg-hazard",
            "dg-hazard-deep"
        ],
        ["==", ["get", "kind"], "rock"],
        "dg-rock-unknown",
        ["==", ["get", "kind"], "wreck"],
        [
            "case",
            ["==", ["get", "cat"], 2],
            "dg-wreck-dangerous",
            "dg-wreck"
        ],
        dries,
        "dg-obstn-dries",
        "dg-obstn"
    ])
}

/// A depth (metres, `depth` an expression) as chart text in `unit`: metres as S-52 does (tenths
/// below 31 m), feet whole, fathoms with tenths below 10 fm. Soundings and dangers use it.
pub fn depth_text(unit: DepthUnit, depth: Value) -> Value {
    match unit {
        DepthUnit::Metres => json!(["case", ["<", depth, 31],
            ["number-format", depth, { "min-fraction-digits": 1, "max-fraction-digits": 1 }],
            ["number-format", depth, { "max-fraction-digits": 0 }]]),
        DepthUnit::Feet => {
            json!(["number-format", ["*", depth, 3.28084], { "max-fraction-digits": 0 }])
        }
        DepthUnit::Fathoms => json!(["case", ["<", depth, 18.288],
            ["number-format", ["/", depth, 1.8288], { "min-fraction-digits": 1, "max-fraction-digits": 1 }],
            ["number-format", ["/", depth, 1.8288], { "max-fraction-digits": 0 }]]),
    }
}

/// The depth written inside a hazard's oval (dg-hazard), in metres as soundings are; nothing
/// for the other symbols.
fn danger_text(safety_contour: f64) -> Value {
    danger_text_in(DepthUnit::Metres, safety_contour)
}

fn danger_text_in(unit: DepthUnit, safety_contour: f64) -> Value {
    json!([
        "case",
        [
            "all",
            ["has", "depth"],
            ["!", danger_is_isolated(safety_contour)],
            [
                "!",
                [
                    "all",
                    ["==", ["get", "kind"], "rock"],
                    ["match", ["get", "watlev"], [1, 2, 4, 5], true, false]
                ]
            ]
        ],
        depth_text(unit, json!(["get", "depth"])),
        ""
    ])
}

/// Which danger is drawn where several would overlap (the important one clearly, the rest
/// when zoomed in): isolated dangers first, then drying ones, then the rest, the shallowest
/// first.
pub fn danger_priority(safety_contour: f64) -> Value {
    json!([
        "case",
        danger_is_isolated(safety_contour),
        0,
        ["match", ["get", "watlev"], [1, 2, 4, 5], true, false],
        1,
        ["has", "depth"],
        [
            "+",
            2,
            ["/", ["min", ["max", ["get", "depth"], 0], 100], 100]
        ],
        3
    ])
}

/// A traffic separation scheme's part: its lanes, separation zones and lines, boundary,
/// roundabouts, inshore traffic zones, the lanes' and zones' edges, and the precautionary
/// areas that touch it ("scheme", items.rs). A precautionary area on its own isn't.
fn scheme_part() -> Value {
    json!([
        "any",
        [
            "match",
            ["get", "kind"],
            [
                "tss lane",
                "separation zone",
                "separation line",
                "tss boundary",
                "roundabout",
                "inshore traffic zone",
                "lane edge"
            ],
            true,
            false
        ],
        [
            "all",
            ["==", ["get", "kind"], "precautionary"],
            ["has", "scheme"]
        ]
    ])
}

/// An area that only informs (a caution area, a reserve with nothing restricted): its limit and
/// symbol only when zoomed in.
fn quiet_area() -> Value {
    json!([
        "any",
        ["==", ["get", "kind"], "caution"],
        ["==", ["get", "symbol"], "ar-info"]
    ])
}

/// Whose clearance and how much: "Bridge clearance 7.6 m", "... closed" for an opening bridge,
/// "Power line clearance 29.3 m"; nothing without one. In the user's unit: [`depth_restyle`]'s
/// `clearance_text_in`.
fn clearance_text() -> Value {
    clearance_text_in(true)
}

/// The same in feet unless `metres` (heights are in feet where depths are in fathoms).
fn clearance_text_in(metres: bool) -> Value {
    let figure = if metres {
        json!(["number-format", ["get", "clr"], { "max-fraction-digits": 1 }])
    } else {
        json!(["number-format", ["*", ["get", "clr"], 3.28084], { "max-fraction-digits": 0 }])
    };
    json!([
        "case",
        ["has", "clr"],
        [
            "concat",
            whose(),
            " clearance ",
            figure,
            if metres { " m" } else { " ft" },
            ["case", ["has", "opening"], " closed", ""]
        ],
        ""
    ])
}

/// The looks that follow the user's depth unit and safety depth (FR-CHT-003, ADR-0006), for an
/// app to set on the loaded style's layers in place, with no reload: {layer id: {"paint": {..},
/// "layout": {..}}}. `contours` are the chart set's (its style's "chartplotter:contours"). Both apps call
/// this (chartcore's `depth_restyle`).
///
/// With `tide_m` (FR-ENV-004; the tides layer on, the height of the tide shown, metres): each
/// tidal sounding is the charted depth plus the tide, in purple italics so it can't be taken for
/// a charted number (still darker where the charted depth is under the safety depth: no credit
/// for the tide), and drying areas cover and uncover, as the desktop draws them.
pub fn depth_restyle(
    contours: &[f64],
    unit: DepthUnit,
    safety_depth: f64,
    tide_m: Option<f64>,
) -> Value {
    let s = DepthSettings {
        shallow_contour: pick_contour(contours, 2.0),
        safety_contour: pick_contour(contours, safety_depth),
        deep_contour: pick_contour(contours, 30.0),
        safety_depth,
    };
    // Contour labels in the unit (the contours themselves stay where the chart has them).
    let (valdco, decimals) = match unit {
        DepthUnit::Metres => (json!(["get", "valdco"]), 1),
        DepthUnit::Feet => (json!(["*", ["get", "valdco"], 3.28084]), 0),
        DepthUnit::Fathoms => (json!(["/", ["get", "valdco"], 1.8288]), 1),
    };
    let charted = json!(["get", "depth"]);
    let regular = json!(["literal", ["Noto Sans Regular"]]);
    let (area, sounding_ink, sounding_text, sounding_font) = match tide_m {
        None => (
            depth_area_colour(&s),
            sounding_colour(&s),
            depth_text(unit, charted),
            regular,
        ),
        Some(t) => {
            let (d1, d2) = (json!(["get", "drval1"]), json!(["get", "drval2"]));
            let ranged = json!(["all", ["has", "tidal"], [">", d2, d1]]);
            (
                json!([
                    "case",
                    // Under the water's edge at this tide: from drying green to shallow blue with
                    // how much of its range is covered (where the edge lies within it isn't known).
                    ["all", ranged, ["<", ["+", d1, t], 0]],
                    [
                        "interpolate",
                        ["linear"],
                        ["/", ["max", ["+", d2, t], 0], ["-", d2, d1]],
                        0,
                        colour::DRYING,
                        1,
                        colour::VERY_SHALLOW
                    ],
                    // Covered: never more than the shallow blue.
                    ["all", ranged, ["<", d1, 0]],
                    colour::VERY_SHALLOW,
                    depth_area_colour(&s)
                ]),
                json!([
                    "case",
                    ["has", "tidal"],
                    [
                        "case",
                        ["<", ["get", "depth"], s.safety_depth],
                        colour::SOUNDING_TIDE_SHALLOW,
                        colour::SOUNDING_TIDE
                    ],
                    sounding_colour(&s)
                ]),
                json!([
                    "case",
                    ["has", "tidal"],
                    depth_text(unit, json!(["max", ["+", ["get", "depth"], t], 0])),
                    depth_text(unit, charted)
                ]),
                json!([
                    "case",
                    ["has", "tidal"],
                    ["literal", ["Noto Sans Italic"]],
                    regular
                ]),
            )
        }
    };
    json!({
        "under": { "paint": { "fill-color": ["case", ["has", "land"], colour::LAND, area] } },
        "depare": { "paint": { "fill-color": ["case", ["has", "land"], colour::LAND, area],
                               "fill-outline-color": NO_EDGE } },
        "streams": { "paint": { "line-color": area, "line-width": 1.2 } },
        "depcnt": { "paint": { "line-color": contour_colour(&s), "line-width": contour_width(&s) } },
        "soundg": { "paint": { "text-color": sounding_ink },
                    "layout": { "text-field": sounding_text, "text-font": sounding_font } },
        "dangers": { "layout": { "icon-image": danger_icon(s.safety_contour),
                                 "symbol-sort-key": danger_priority(s.safety_contour),
                                 "text-field": danger_text_in(unit, s.safety_contour) } },
        "depcnt-label": { "layout": { "text-field": ["number-format", valdco, { "max-fraction-digits": decimals }] } },
        "overhead-label": { "layout": { "text-field": clearance_text_in(unit == DepthUnit::Metres) } },
    })
}

/// What an overhead object is, in a word for its label.
fn whose() -> Value {
    json!([
        "match",
        ["get", "kind"],
        "bridge",
        "Bridge",
        "pipe",
        "Pipe",
        "conveyor",
        "Conveyor",
        ["case", ["has", "power"], "Power line", "Cable"]
    ])
}

/// The ECDIS mark on an overhead object: an opening bridge's bull's-eye, else the radar
/// starburst, else none.
fn overhead_icon() -> Value {
    json!([
        "case",
        ["has", "opening"],
        "ov-opening",
        ["has", "radar"],
        "ov-radar",
        ""
    ])
}

/// The tiles' source, as every layer names it.
const SRC: &str = "enc";

/// The whole style. `tiles_url` and `glyphs_url` are written as given (the app fills in
/// placeholders such as {TILES_DIR}); `contours` are the cell's contour depths; `bounds`
/// is [west, south, east, north] of the chart.
pub fn style(
    bounds: [f64; 4],
    tiles_url: &str,
    glyphs_url: &str,
    sprite_url: &str,
    contours: &[f64],
    safety_depth: f64,
) -> Value {
    let s = DepthSettings {
        shallow_contour: pick_contour(contours, 2.0),
        safety_contour: pick_contour(contours, safety_depth),
        deep_contour: pick_contour(contours, 30.0),
        safety_depth,
    };
    let mut filters: std::collections::HashMap<&str, Value> = table_filters().into_iter().collect();
    // In drawing order: MapLibre draws the list first to last and places labels last to
    // first, so a label later in the list wins the room.
    let mut layers = [
        sea_and_land(&s),
        area_lines(),
        structures(),
        overhead(),
        area_symbols(),
        names(),
        depths(&s),
        structure_points(),
        clearances(),
        danger_lines(),
        lights(),
        danger_points(&s),
        marks(),
        lane_arrows(),
    ]
    .concat();
    for layer in &mut layers {
        let by_table = layer
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| filters.remove(id));
        if let (Some(filter), Some(layer)) = (by_table, layer.as_object_mut()) {
            layer.insert("filter".to_string(), filter);
        }
    }
    json!({
        "version": 8,
        "name": "ChartPlotter chart, day (spike S2)",
        "metadata": { "chartplotter:format": crate::compile::FORMAT,
                      "chartplotter:contours": contours, "chartplotter:safety_depth": safety_depth,
                      "chartplotter:bounds": bounds },
        "sources": { SRC: { "type": "vector", "url": tiles_url } },
        "glyphs": glyphs_url,
        "sprite": sprite_url,
        "layers": layers,
    })
}

/// The sea and the land: depth areas, land, depth contours, the coastline.
fn sea_and_land(s: &DepthSettings) -> Vec<Value> {
    vec![
        json!({ "id": "background", "type": "background", "paint": { "background-color": colour::NO_DATA } }),
        // Beyond a chart's own zooms, to fill what finer charts leave empty: under them all.
        json!({ "id": "under", "type": "fill", "source": SRC, "source-layer": "under",
          "paint": { "fill-color": ["case", ["has", "land"], colour::LAND, depth_area_colour(s)],
                     "fill-antialias": false } }),
        // Depth areas and land areas (flagged "land") in one layer, each chart's together,
        // coarsest first (compile::tile_layer): a finer chart's water covers a coarser one's
        // land.
        json!({ "id": "depare", "type": "fill", "source": SRC, "source-layer": "depare",
          "paint": { "fill-color": ["case", ["has", "land"], colour::LAND, depth_area_colour(s)],
                     "fill-outline-color": NO_EDGE,
                     // Smoothed one by one, the land under two areas side by side shows between them.
                     "fill-antialias": false } }),
        stripes("under"),
        stripes("depare"),
        json!({ "id": "depcnt", "type": "line", "source": SRC, "source-layer": "depcnt",
          "paint": { "line-color": contour_colour(s), "line-width": contour_width(s) } }),
        json!({ "id": "coalne", "type": "line", "source": SRC, "source-layer": "coalne",
          "paint": { "line-color": colour::COAST, "line-width": 1.2 } }),
        // Over the coastline: a creek a pixel wide would be only its two banks.
        json!({ "id": "streams", "type": "line", "source": SRC, "source-layer": "streams",
          "layout": { "line-cap": "round", "line-join": "round" },
          "paint": { "line-color": depth_area_colour(s), "line-width": 1.2 } }),
    ]
}

/// Over the water `layer` draws past twice its chart's scale (enlarged.rs).
fn stripes(layer: &str) -> Value {
    json!({ "id": format!("{layer}-enlarged"), "type": "fill", "source": SRC, "source-layer": layer,
      "filter": ["all", ["has", "from"], [">=", ["zoom"], ["get", "from"]]],
      "paint": { "fill-pattern": "ar-enlarged", "fill-antialias": false,
                 "fill-opacity": enlarged_opacity(None) } })
}

/// The layers [`enlarged_opacity`] is for.
pub const ENLARGED_LAYERS: [&str; 2] = ["under-enlarged", "depare-enlarged"];

/// The stripes' "fill-opacity" with `finest` the most detailed chart in view
/// ([`crate::enlarged::Enlarged`]): light, and only on coarser charts' water. None: none.
pub fn enlarged_opacity(finest: Option<u8>) -> Value {
    json!(["case", ["<", ["get", "from"], finest.unwrap_or(0)], 0.45, 0])
}

/// Areas' fills and limits.
fn area_lines() -> Vec<Value> {
    vec![
        // Areas (Chart No. 1 sections M, N, ECDIS): separation zones shaded lilac, separation
        // lines lilac; the scheme's boundary heavy magenta dashes; other areas' limits thin
        // magenta dashes, ferry routes dash-dot. Under the harbour structures and the charts'
        // points; what each area is by its symbol (below) and on tap. One line layer per dash
        // pattern (no data expressions for line-dasharray).
        json!({ "id": "areas-zone", "type": "fill", "source": SRC, "source-layer": "areas",
          "paint": { "fill-color": look::ZONE_FILL.0, "fill-opacity": look::ZONE_FILL.1 } }),
        json!({ "id": "areas-separation-line", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": look::SEPARATION_LINE.paint() }),
        // Lanes' and separation zones' edges, thin and solid: where lanes meet at a junction
        // buoy NOAA cuts them round a circle, which is how the circle shows.
        json!({ "id": "areas-lane-edge", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": look::LANE_EDGE.paint() }),
        json!({ "id": "areas-tss-boundary", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": look::TSS_BOUNDARY.paint() }),
        // Few lines: anchorages thin green dashes; cable and pipeline areas no outline, the
        // cables themselves wavy (pipelines dashed); caution areas and restricted areas with
        // nothing restricted (reserves: "i") only from zoom 13; the rest lighter.
        json!({ "id": "areas-ferry", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": look::FERRY.paint() }),
        json!({ "id": "areas-anchorage", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": look::ANCHORAGE_LIMIT.paint() }),
        json!({ "id": "areas-cable", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": { "line-pattern": "ar-cable-wave", "line-width": 6, "line-opacity": 0.6 } }),
        json!({ "id": "areas-pipeline", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": look::PIPELINE.paint() }),
        json!({ "id": "areas-limit", "type": "line", "source": SRC, "source-layer": "areas",
          // A precautionary area's limit comes as lines of its own, without the cuts where two
          // charts meet (items.rs).
          "paint": look::LIMIT.paint() }),
        json!({ "id": "areas-limit-quiet", "type": "line", "source": SRC, "source-layer": "areas",
          "paint": look::LIMIT_QUIET.paint() }),
    ]
}

/// Harbour structures' shapes.
fn structures() -> Vec<Value> {
    vec![
        // Harbour structures (Chart No. 1 section F, ECDIS): piers, breakwaters, pontoons and
        // the like land-coloured with a dark edge; those the tide covers (watlev 4, 5)
        // intertidal green, those always under water (3) only a dashed edge; tidal and
        // submerged edges dashed. One line layer per dash pattern (MapLibre Native takes no
        // data expression for line-dasharray).
        json!({ "id": "structures-area", "type": "fill", "source": SRC, "source-layer": "structures",
          "paint": { "fill-color": ["match", ["get", "watlev"], [4, 5], colour::DRYING, colour::LAND] } }),
        json!({ "id": "structures-edge", "type": "line", "source": SRC, "source-layer": "structures",
          "paint": { "line-color": colour::STRUCTURE_EDGE,
                     "line-width": ["case", ["==", ["geometry-type"], "Polygon"],
                                    look::STRUCTURE_AREA_EDGE.width, look::STRUCTURE_LINE.width] } }),
        json!({ "id": "structures-edge-tidal", "type": "line", "source": SRC, "source-layer": "structures",
          "paint": look::STRUCTURE_TIDAL.paint() }),
    ]
}

/// What a mast can hit.
fn overhead() -> Vec<Value> {
    vec![
        // What a mast can hit, as Chart No. 1's ECDIS column draws it (D20-D28): bridges grey
        // with a dark outline, overhead cables dashed, pipes solid, conveyors and cableways in
        // heavy dashes, pylons as a ringed dot. One line layer per dash pattern: MapLibre
        // Native takes no data expression for line-dasharray, and drops a layer that has one.
        json!({ "id": "overhead-area", "type": "fill", "source": SRC, "source-layer": "overhead",
          "paint": { "fill-color": colour::BRIDGE } }),
        json!({ "id": "overhead-outline", "type": "line", "source": SRC, "source-layer": "overhead",
          "paint": look::BRIDGE_OUTLINE.paint() }),
        json!({ "id": "overhead-bridge", "type": "line", "source": SRC, "source-layer": "overhead",
          "paint": look::BRIDGE_LINE.paint() }),
        json!({ "id": "overhead-pipe", "type": "line", "source": SRC, "source-layer": "overhead",
          "paint": look::PIPE.paint() }),
        json!({ "id": "overhead-cable", "type": "line", "source": SRC, "source-layer": "overhead",
          "paint": look::CABLE.paint() }),
        json!({ "id": "overhead-conveyor", "type": "line", "source": SRC, "source-layer": "overhead",
          "paint": look::CONVEYOR.paint() }),
        json!({ "id": "overhead-pylon", "type": "symbol", "source": SRC, "source-layer": "overhead",
          "layout": { "icon-image": "ov-pylon", "icon-allow-overlap": true } }),
    ]
}

/// What each area is, by its symbol.
fn area_symbols() -> Vec<Value> {
    vec![
        // What an area is, at a point inside (anchor, no anchoring, no entry, "!", "i", cable,
        // fish, precautionary triangle) and a traffic lane's arrow along its traffic. Always
        // drawn (soundings crowd most areas, and a lane without its arrow says nothing), under
        // every label above it in the list, and never pushing one off the chart.
        json!({ "id": "areas-label", "type": "symbol", "source": SRC, "source-layer": "areas-label",
          "layout": { "icon-image": ["get", "symbol"],
                      "icon-rotate": ["coalesce", ["get", "orient"], 0],
                      "icon-rotation-alignment": "map",
                      "icon-size": ["match", ["get", "symbol"], "ar-arrow", 1.3, 1],
                      "icon-allow-overlap": true, "icon-ignore-placement": true },
          "paint": { "icon-opacity": 0.85 } }),
    ]
}

/// The least known city still written large: Natural Earth's "scalerank" (cities.rs), 0 New York
/// to 7 Everett.
const WELL_KNOWN: u8 = 6;

/// The size of the names. A name's size says how well known the place is, never how large it is
/// on the map: well-known cities at one size, larger zoomed out, all other towns, islands and
/// points at another.
fn name_size() -> Value {
    let at = |city: f64| {
        json!([
            "match",
            ["get", "kind"],
            "town",
            [
                "case",
                ["<=", ["coalesce", ["get", "rank"], 99], WELL_KNOWN],
                city,
                14
            ],
            "land",
            14,
            "sea",
            12,
            10
        ])
    };
    json!([
        "interpolate",
        ["linear"],
        ["zoom"],
        8,
        at(24.0),
        13,
        at(18.0)
    ])
}

/// Where a name may go, in ems from its spot, nearest first: a town's or land's moves aside for
/// what's drawn there; a sea name stays in its water, and a landmark's beside its dot. One
/// offset for each anchor: MapLibre ignores a second one for the same.
fn name_places() -> Value {
    json!([
        "match",
        ["get", "kind"],
        ["town", "land"],
        [
            "literal",
            [
                "center",
                [0, 0],
                "bottom",
                [0, -0.3],
                "top",
                [0, 0.3],
                "left",
                [0.6, 0],
                "right",
                [-0.6, 0],
                "top-left",
                [0.4, 0.8],
                "top-right",
                [-0.4, 0.8],
                "bottom-left",
                [0.4, -0.8],
                "bottom-right",
                [-0.4, -0.8]
            ]
        ],
        "sea",
        ["literal", ["center", [0, 0]]],
        ["literal", ["left", [0.6, 0]]]
    ])
}

/// Place names.
fn names() -> Vec<Value> {
    vec![
        // Names: sea areas, land regions, towns, landmarks. Before every other label in the
        // list, so MapLibre places them last: a name never pushes a sounding, a mark or a
        // danger off the chart; it waits for room instead. Towns first among them, the best
        // known before the others, then water, then land, then landmarks.
        json!({ "id": "names-dot", "type": "circle", "source": SRC, "source-layer": "names",
          "filter": ["all", scamin_filter(), ["==", ["get", "kind"], "landmark"]],
          "paint": { "circle-radius": ["case", ["get", "conspicuous"], 3, 2],
                     "circle-color": colour::TOWN_NAME } }),
        json!({ "id": "names", "type": "symbol", "source": SRC, "source-layer": "names",
          "filter": scamin_filter(),
          "layout": {
              "text-field": ["get", "name"],
              "text-font": ["match", ["get", "kind"],
                  "town", ["literal", ["Noto Sans Regular"]],
                  "landmark", ["case", ["get", "conspicuous"], ["literal", ["Noto Sans Bold"]], ["literal", ["Noto Sans Regular"]]],
                  ["literal", ["Noto Sans Italic"]]],
              "text-size": name_size(),
              "text-max-width": ["match", ["get", "kind"], ["town", "land"], 6, 8],
              "symbol-sort-key": ["match", ["get", "kind"],
                  "town", ["/", ["min", ["coalesce", ["get", "rank"], 9], 9], 10],
                  "sea", 1, "land", 2, 3],
              "text-variable-anchor-offset": name_places() },
          "paint": { "text-color": ["match", ["get", "kind"],
                         "sea", colour::SEA_NAME, "land", colour::LAND_NAME, colour::TOWN_NAME],
                     "text-halo-color": "#ffffff", "text-halo-width": 1.2 } }),
    ]
}

/// Contour labels and soundings.
fn depths(s: &DepthSettings) -> Vec<Value> {
    vec![
        json!({ "id": "depcnt-label", "type": "symbol", "source": SRC, "source-layer": "depcnt", "minzoom": 14,
          "layout": { "symbol-placement": "line", "text-field": ["number-format", ["get", "valdco"], { "max-fraction-digits": 1 }],
                      "text-font": ["Noto Sans Regular"], "text-size": 10 },
          "paint": { "text-color": colour::CONTOUR, "text-halo-color": "#ffffff", "text-halo-width": 1 } }),
        json!({ "id": "soundg", "type": "symbol", "source": SRC, "source-layer": "soundg",
          "layout": {
              // S-52 shows tenths below 31 m; whole metres deeper.
              "text-field": ["case", ["<", ["get", "depth"], 31],
                  ["number-format", ["get", "depth"], { "min-fraction-digits": 1, "max-fraction-digits": 1 }],
                  ["number-format", ["get", "depth"], { "max-fraction-digits": 0 }]],
              // Where two would touch, the shallower: a shoal shows close to deeper ones
              // (depth_numbers.rs), which mustn't push it off. The shallows along the shore last:
              // where two charts meet, theirs mustn't push a channel's depth off. No depth is
              // near 100,000 m.
              "symbol-sort-key": ["+", ["get", "depth"], ["case", ["has", "shore"], 1.0e5, 0]],
              "text-font": ["Noto Sans Regular"], "text-size": 11, "text-allow-overlap": false },
          "paint": { "text-color": sounding_colour(s) } }),
    ]
}

/// Harbour structures charted as points.
fn structure_points() -> Vec<Value> {
    vec![
        // Piles, posts and bollards as dots; dolphins, deviation dolphins and mooring buoys
        // as their symbols (F20-F22, Q40). After the soundings in the list, so placed first.
        json!({ "id": "structures-dot", "type": "circle", "source": SRC, "source-layer": "structures",
          "paint": { "circle-radius": 2, "circle-color": colour::STRUCTURE_EDGE } }),
        json!({ "id": "structures-point", "type": "symbol", "source": SRC, "source-layer": "structures",
          "layout": { "icon-image": ["match", ["get", "kind"], "dolphin", "st-dolphin",
                                     "deviation dolphin", "st-deviation", "st-mooring-buoy"],
                      "icon-allow-overlap": true } }),
    ]
}

/// Clearances under bridges and lines.
fn clearances() -> Vec<Value> {
    vec![
        // Clearances, saying whose ("Bridge clearance 75 ft", "Power line clearance 96 ft": a
        // power line can run along a bridge), from zoom 12, at the point the compiler chose
        // ("overhead-label"); after the soundings in the list, so placed before them. With the
        // opening bridge's bull's-eye or the radar starburst (ECDIS), which stay when the words
        // don't fit. In metres here; [`depth_restyle`] writes them in the user's unit.
        json!({ "id": "overhead-label", "type": "symbol", "source": SRC, "source-layer": "overhead-label",
          "layout": { "text-field": clearance_text(), "icon-image": overhead_icon(), "text-optional": true,
                      "text-font": ["Noto Sans Regular"], "text-size": 11, "text-offset": [0, -1.2],
                      "text-max-width": 16 },
          "paint": { "text-color": colour::TOWN_NAME, "text-halo-color": "#ffffff", "text-halo-width": 1.5 } }),
    ]
}

/// Dangers charted as lines and areas.
fn danger_lines() -> Vec<Value> {
    vec![
        // Dangers (FR-CHT-001): areas and lines dotted; points as their ECDIS symbols (below,
        // after the lights' labels so those can't hide them).
        json!({ "id": "dangers-area", "type": "line", "source": SRC, "source-layer": "dangers",
          "paint": { "line-color": colour::DANGER_OUTLINE, "line-width": 1.2, "line-dasharray": [1, 2] } }),
    ]
}

/// Buoys, beacons and their lights: placed first those with room from the lowest zoom (in steps of
/// [`crate::rooms::STEP`]). Of two sides of a channel that nearly coincide, the same one is on top
/// in both layers: a red mark mustn't seem to have the green one's light.
fn aid_order() -> Value {
    json!([
        "+",
        ["coalesce", ["get", "room"], 0],
        ["*", 0.1, ["coalesce", ["get", "pair"], 0]]
    ])
}

/// The marks no other may hide, drawn even where they overlap: the two sides of a channel
/// (rooms::facing), as one side alone misleads (#109), those that mark a danger, and those with a
/// light seen from far.
fn always_drawn() -> Value {
    json!([
        "any",
        ["has", "pair"],
        ["has", "far"],
        [
            "match",
            ["get", "cat"],
            ["cardinal", "isolated_danger"],
            true,
            false
        ]
    ])
}

/// The other marks ([`always_drawn`]): placed first the more important kind
/// ([`crate::rooms::mark_rank`]), then as [`aid_order`]. By room alone a channel's buoy made way for
/// a research buoy that had room sooner.
fn mark_order() -> Value {
    json!([
        "+",
        [
            "*",
            100,
            [
                "match",
                ["get", "cat"],
                ["lateral", "safe_water"],
                2,
                "special",
                3,
                4
            ]
        ],
        aid_order()
    ])
}

/// Lights and their descriptions.
fn lights() -> Vec<Value> {
    vec![
        // Lights: a flare in the light's colour (Chart No. 1 P1, ECDIS), from the light's
        // position; under the marks (drawn later), so it sticks out from its buoy. Never
        // hides anything, never hidden.
        json!({ "id": "lights", "type": "symbol", "source": SRC, "source-layer": "lights",
          "layout": { "icon-image": ["match", ["get", "colour"], 3, "lt-red", 4, "lt-green",
                                     [1, 6, 11], "lt-yellow", "lt-magenta"],
                      "symbol-sort-key": aid_order(),
                      "icon-allow-overlap": true, "icon-ignore-placement": true } }),
        // A light's description ("Fl G 4s") beside its mark, from zoom 13. It may overlap its
        // own mark (otherwise it was dropped next to nearly every buoy), but still keeps
        // later labels such as soundings off it.
        json!({ "id": "lights-label", "type": "symbol", "source": SRC, "source-layer": "lights",
          "layout": { "text-field": ["get", "desc"], "text-font": ["Noto Sans Regular"], "text-size": 11,
                      "text-anchor": "left", "text-offset": [1.3, -0.6],
                      "text-allow-overlap": true },
          "paint": { "text-color": colour::LIGHT, "text-halo-color": "#ffffff", "text-halo-width": 1.2 } }),
    ]
}

/// Dangers charted as points.
fn danger_points(s: &DepthSettings) -> Vec<Value> {
    vec![
        // Rocks, wrecks and obstructions as their ECDIS symbols (Chart No. 1 section K): the
        // magenta isolated-danger octagon for those shallower than the safety depth in
        // deeper water; quiet symbols for the rest, a known depth written in a dotted oval.
        // Where they'd overlap, the most dangerous is drawn and the others wait until
        // zoomed in: two clear symbols beat six piled up. Placed before every label but the
        // marks'.
        json!({ "id": "dangers", "type": "symbol", "source": SRC, "source-layer": "dangers",
          "layout": { "icon-image": danger_icon(s.safety_contour),
                      "symbol-sort-key": danger_priority(s.safety_contour),
                      "text-field": danger_text(s.safety_contour),
                      "text-font": ["Noto Sans Regular"], "text-size": 10,
                      "text-allow-overlap": true, "text-ignore-placement": true },
          "paint": { "text-color": ["case", ["<=", ["coalesce", ["get", "depth"], 0], 20],
                                    colour::DANGER_TEXT, colour::SOUNDING_DEEP] } }),
    ]
}

/// Buoys, beacons and daymarks.
fn marks() -> Vec<Value> {
    // ECDIS simplified symbols (as in Chart No. 1's ECDIS column), drawn by the compiler into the
    // sprite (symbols.rs), with the mark's name below from zoom 15 (a cardinal without one says
    // which side to pass: N, E, S, W); the name is optional, so a crowded name never hides its mark.
    // Where marks would overlap, the more important kind is drawn, and of one kind the one with
    // room from the lowest zoom (rooms.rs), so it doesn't go away again on zooming in.
    let layer = |id: &str, overlap: bool, order: Value| {
        json!({ "id": id, "type": "symbol", "source": SRC, "source-layer": "marks",
          "layout": { "icon-image": ["get", "icon"], "icon-padding": 0, "icon-allow-overlap": overlap,
                      "symbol-sort-key": order,
                      "text-field": ["step", ["zoom"], "", 15, ["coalesce", ["get", "name"],
                          ["match", ["get", "catcam"], 1, "N", 2, "E", 3, "S", 4, "W", ""]]],
                      "text-optional": true,
                      "text-font": ["Noto Sans Italic"], "text-size": 10,
                      "text-anchor": "top", "text-offset": [0, 1.1], "text-max-width": 8 },
          "paint": { "text-color": "#333333", "text-halo-color": "#ffffff", "text-halo-width": 1 } })
    };
    // Last in the list, so MapLibre places marks before any other label, and first of all those
    // that always show.
    vec![
        layer("marks", false, mark_order()),
        layer("marks-always", true, aid_order()),
    ]
}

/// Traffic lanes' arrows.
fn lane_arrows() -> Vec<Value> {
    vec![
        // Traffic lanes' arrows, repeated along each lane, spaced by the chart's scale; from
        // zoom 12, centred, sharp. Last in the list, so placed before every other symbol, and
        // kept apart from each other only: the same lane on two or three charts would put
        // arrows side by side. Never hide another symbol.
        json!({ "id": "areas-arrow", "type": "symbol", "source": SRC, "source-layer": "areas-label",
          "layout": { "icon-image": "ar-arrow",
                      "icon-rotate": ["coalesce", ["get", "orient"], 0],
                      "icon-rotation-alignment": "map",
                      "icon-padding": 30, "icon-ignore-placement": true } }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restyled_in_metres_is_the_compiled_style() {
        let contours = [2.0, 5.0, 10.0, 30.0];
        let compiled = style([0.0; 4], "t", "g", "s", &contours, 5.0);
        let restyle = depth_restyle(&contours, DepthUnit::Metres, 5.0, None);
        // A constant written as an expression (["literal", x]) is the style's plain x.
        let plain = |v: &Value| match v.as_array().map(Vec::as_slice) {
            Some([op, x]) if op == "literal" => x.clone(),
            _ => v.clone(),
        };
        let layer = |id: &str| {
            compiled["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["id"] == id)
                .unwrap()
                .clone()
        };
        for (id, looks) in restyle.as_object().unwrap() {
            let l = layer(id);
            for part in ["paint", "layout"] {
                for (name, value) in looks[part].as_object().into_iter().flatten() {
                    assert_eq!(l[part][name], plain(value), "{id} {part} {name}");
                }
            }
        }
    }

    #[test]
    fn a_more_important_mark_never_makes_way_for_a_lesser_one() {
        let s = style([0.0; 4], "t", "g", "s", &[2.0, 5.0, 10.0], 5.0);
        let layers = s["layers"].as_array().unwrap();
        let marks = layers.iter().find(|l| l["id"] == "marks").unwrap();
        let order = &marks["layout"]["symbol-sort-key"];
        assert_eq!(order[2], aid_order());
        // A kind's step is more than any difference in room.
        assert!(order[1][1].as_f64().unwrap() > 2.0 * f64::from(crate::compile::MAX_ZOOM));
        // The kinds rank as they do when room is found for them.
        let kinds = order[1][2].as_array().unwrap();
        let (last, cases) = kinds[2..].split_last().unwrap();
        let rank = |cat: &str| {
            crate::rooms::mark_rank(&crate::tile::Item {
                layer: crate::portrayal::Layer::Marks,
                properties: vec![("cat".into(), crate::tile::Value::Text(cat.into()))],
                shape: crate::tile::Shape::Points(Vec::new()),
                minzoom: 0,
                maxzoom: 0,
                source: 0,
            })
        };
        for case in cases.chunks(2) {
            let cats = case[0].as_array().cloned().unwrap_or(vec![case[0].clone()]);
            for cat in cats {
                assert_eq!(
                    f64::from(rank(cat.as_str().unwrap())),
                    case[1].as_f64().unwrap()
                );
            }
        }
        assert_eq!(f64::from(rank("other")), last.as_f64().unwrap());
        // Those that rank before a channel's marks aren't in this layer: nothing hides them.
        for cat in ["cardinal", "isolated_danger"] {
            assert!(rank(cat) < rank("lateral"));
            assert!(
                always_drawn()[3][2]
                    .as_array()
                    .unwrap()
                    .contains(&json!(cat))
            );
        }
    }

    #[test]
    fn only_the_marks_that_always_show_overlap() {
        let s = style([0.0; 4], "t", "g", "s", &[2.0, 5.0, 10.0], 5.0);
        let layers = s["layers"].as_array().unwrap();
        let place = |id: &str| layers.iter().position(|l| l["id"] == id).unwrap();
        let (marks, always) = (place("marks"), place("marks-always"));
        // The same side of a pair on top for its mark and its light.
        for i in [always, place("lights")] {
            assert_eq!(layers[i]["layout"]["symbol-sort-key"], aid_order());
        }
        // Placed before the other marks, so those make room.
        assert!(always > marks);
        for (i, overlap) in [(marks, false), (always, true)] {
            assert_eq!(layers[i]["layout"]["icon-allow-overlap"], overlap);
            // Every mark is in one of the two, from the same zoom.
            let which = &layers[i]["filter"][1];
            if overlap {
                assert_eq!(*which, always_drawn());
            } else {
                assert_eq!(*which, json!(["!", always_drawn()]));
            }
            assert_eq!(layers[i]["filter"][2], layers[marks]["filter"][2]);
        }
    }

    #[test]
    fn traffic_schemes_wait_for_the_buoys() {
        let s = style([0.0; 4], "t", "g", "s", &[2.0, 5.0, 10.0], 5.0);
        let layer = |id: &str| {
            s["layers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["id"] == id)
                .unwrap()
                .clone()
        };
        for id in [
            "areas-zone",
            "areas-separation-line",
            "areas-lane-edge",
            "areas-tss-boundary",
        ] {
            let filter = layer(id)["filter"].as_array().unwrap().clone();
            assert!(filter.contains(&Kind::Lanes.shown()), "{id}");
        }
        // Layers that draw other areas too go by which it is.
        for id in ["areas-limit", "areas-label"] {
            let filter = layer(id)["filter"].as_array().unwrap().clone();
            let by_scheme = json!([
                "case",
                lane_part(),
                Kind::Lanes.shown(),
                Kind::Limits.shown()
            ]);
            assert!(filter.contains(&by_scheme), "{id}");
        }
        assert!(Kind::Lanes.show().from >= Kind::Marks.show().from);
    }

    #[test]
    fn where_depths_touch_the_shallower_stays_but_the_shore_gives_way() {
        let layers = depths(&DepthSettings {
            shallow_contour: 2.0,
            safety_contour: 5.0,
            deep_contour: 10.0,
            safety_depth: 3.0,
        });
        let soundg = layers.iter().find(|l| l["id"] == "soundg").unwrap();
        let key = &soundg["layout"]["symbol-sort-key"];
        assert_eq!(key[1], json!(["get", "depth"]));
        assert_eq!(key[2], json!(["case", ["has", "shore"], 1.0e5, 0]));
    }

    #[test]
    fn with_the_tide_tidal_soundings_add_it_in_italics() {
        let r = depth_restyle(&[2.0, 5.0, 10.0], DepthUnit::Metres, 3.0, Some(1.5));
        let soundg = &r["soundg"];
        // Tidal ones: depth + 1.5 m, purple, italic; the others as charted.
        assert_eq!(
            soundg["layout"]["text-field"][2][2][1][1],
            json!(["+", ["get", "depth"], 1.5])
        );
        assert_eq!(
            soundg["paint"]["text-color"][2][2],
            colour::SOUNDING_TIDE_SHALLOW
        );
        assert_eq!(
            soundg["layout"]["text-font"][2],
            json!(["literal", ["Noto Sans Italic"]])
        );
        // Drying areas cover with the tide.
        assert_eq!(r["depare"]["paint"]["fill-color"][3][2][2][1][1][2], 1.5);
        assert_eq!(
            r["under"]["paint"]["fill-color"],
            r["depare"]["paint"]["fill-color"]
        );
    }

    #[test]
    fn restyled_in_feet_writes_feet() {
        let r = depth_restyle(&[2.0, 5.0, 10.0], DepthUnit::Feet, 3.0, None);
        assert_eq!(r["soundg"]["layout"]["text-field"][1][2], 3.28084);
        assert_eq!(r["overhead-label"]["layout"]["text-field"][2][4], " ft");
        // The safety contour follows the safety depth: 5 m for 3 m.
        assert_eq!(r["depcnt"]["paint"]["line-width"][1][2], 5.0);
    }

    const US5SEAGK: [f64; 8] = [0.0, 1.8, 3.6, 5.4, 9.1, 18.2, 91.4, 182.8];

    #[test]
    fn safety_contour_is_the_next_deeper_one() {
        assert_eq!(pick_contour(&US5SEAGK, 5.0), 5.4);
        assert_eq!(pick_contour(&US5SEAGK, 5.4), 5.4);
        assert_eq!(pick_contour(&US5SEAGK, 10.0), 18.2);
        assert_eq!(pick_contour(&US5SEAGK, 500.0), 182.8);
        assert_eq!(pick_contour(&[], 7.0), 7.0);
    }

    #[test]
    fn every_position_of_a_name_has_its_own_anchor() {
        let places = name_places();
        let list = places[3][1].as_array().unwrap();
        let anchors: std::collections::HashSet<_> = list
            .iter()
            .step_by(2)
            .map(|a| a.as_str().unwrap())
            .collect();
        assert_eq!(anchors.len(), list.len() / 2);
    }

    #[test]
    fn style_mentions_every_tile_layer() {
        let style = style(
            [0.0; 4],
            "mbtiles://x",
            "file://y/{fontstack}/{range}.pbf",
            "file://z/sprite",
            &US5SEAGK,
            5.0,
        );
        // The style's layer names are text: each must be a tile layer's, and each
        // tile layer drawn.
        let named: Vec<&str> = style["layers"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|l| l["source-layer"].as_str())
            .collect();
        for name in &named {
            assert!(crate::portrayal::Layer::from_name(name).is_some(), "{name}");
        }
        // Land is drawn in the depth areas' layer (compile::tile_layer).
        for layer in crate::portrayal::Layer::ALL {
            if layer == crate::portrayal::Layer::Land {
                continue;
            }
            assert!(named.contains(&layer.name()), "{layer:?}");
        }
    }

    #[test]
    fn what_fills_the_gaps_is_drawn_under_the_charts() {
        let style = style(
            [0.0; 4],
            "mbtiles://x",
            "file://y/{fontstack}/{range}.pbf",
            "file://z/sprite",
            &US5SEAGK,
            5.0,
        );
        let at = |id: &str| {
            style["layers"]
                .as_array()
                .unwrap()
                .iter()
                .position(|l| l["id"] == id)
                .unwrap()
        };
        assert!(at("under") < at("depare"));
        // Land is drawn with the water, in the depth areas' layer (compile::tile_layer).
        assert!(
            style["layers"]
                .as_array()
                .unwrap()
                .iter()
                .all(|l| l["id"] != "lndare")
        );
        let depare = &style["layers"][at("depare")]["paint"];
        assert_eq!(depare["fill-color"][2], colour::LAND);
        assert_eq!(depare["fill-outline-color"], NO_EDGE);
        // The stripes over all the water, under the depths, and none until an app knows its view.
        for id in ENLARGED_LAYERS {
            assert!(at("depare") < at(id) && at(id) < at("soundg"));
            let paint = &style["layers"][at(id)]["paint"];
            assert_eq!(paint["fill-opacity"], enlarged_opacity(None));
        }
    }
}
