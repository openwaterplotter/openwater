//! Suggested routes (FR-NAV-015): a route between two places that keeps the boat in water at
//! least its safety depth, clear of charted dangers, under every bridge and overhead line with
//! room for its mast, and out of traffic lanes (crossing them straight across where it must),
//! 30 m from all of it where there's room.
//!
//! How: the charted objects around the two places (the object index, as the look-ahead
//! reads it) are drawn into a grid of square cells. The finest chart covering a cell decides
//! what it is: water, land, too shallow; dangers, structures and too-low bridges and lines
//! block the cells they touch; traffic lanes are marked with their direction. Each water
//! cell's distance to the nearest blocked one makes the water near danger cost more, so the
//! route keeps its margin where it can and only goes closer in a narrow passage. The
//! cheapest way through the grid (A*, 16 directions) is then straightened into a few legs,
//! each no costlier than the way it replaces, and every leg is checked again on the charted
//! shapes themselves ([`check`], the look-ahead's search).
//!
//! Depths are as charted (no tide is added): what the chart measures them from is reported
//! with the result, as are the heights the clearances are measured from.
//!
//! Here the settings, the result and the second-pass check; the grid in `grid`, the search in
//! `search`, the straightening in `legs`, and what the route says about itself in `notes`.

mod grid;
mod legs;
mod notes;
mod search;

pub use grid::kind_name;

use crate::Pos;
use crate::ahead::{self, Corridor, Limits};
use crate::geo::Frame;
use crate::objects::{Object, Shape};
use crate::portrayal::{Layer, Prop};
use grid::{Grid, NO_CHART, WATER, What, bearing_of, draw};
use legs::{straighten, tidy};
use notes::{ON_THE_LEG_M, measure_grid_notes, min_of, notes_from_grid, one_each};
use search::{nearest_water, reachable, search};

/// The tile layers a route is planned from.
pub const LAYERS: [Layer; 7] = [
    Layer::DepthAreas,
    Layer::Land,
    Layer::Dangers,
    Layer::Overhead,
    Layer::Structures,
    Layer::Areas,
    Layer::Marks,
];

/// The farthest two places can be apart (metres, about 110 nm): farther, plan it in parts.
pub const FARTHEST_M: f64 = 200_000.0;

/// Room left around the two places (metres): at least this, or a quarter of the distance.
const ROOM_M: f64 = 3_000.0;

/// With no way in that room, it's looked for again in this much (or half the distance): the
/// way round an island can be long, when the bridges that would cut it short are too low.
const WIDE_ROOM_M: f64 = 12_000.0;

/// And with still no way, in this much (or one and a half times the distance): round the end of
/// a long island, tens of kilometres beyond both places. The cells are larger then (at most
/// [`MOST_CELLS`]).
const WIDEST_ROOM_M: f64 = 40_000.0;

/// A place in water shallower than the safety depth, or on land beside it (a dock in a
/// shallow bay), is reached through the shallow water within this far of it (metres), the
/// way a boat goes in on the tide: never straight over land.
const SHALLOW_REACH_M: f64 = 3_000.0;

/// Charted depths are rounded where a chart in feet or fathoms was made metric: its 18 ft
/// (3 fathom) line is 5.4 m, while 18 ft is 5.49 m. Water charted this close to the safety
/// depth counts as deep enough, or an 18 ft safety depth would shut every 18 ft channel.
const DEPTH_ROUNDING_M: f64 = 0.1;

/// Within this far of the start or the end (metres) the boat is in harbour, where everything
/// is close: a leg passing near something there isn't noted, only one running into it (as
/// the look-ahead in harbour).
const HARBOUR_M: f64 = 300.0;

/// What the route keeps to: the boat's settings, unless changed for this route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Metres of water the boat needs (setting "boat.safety_depth").
    pub safety_depth: f64,
    /// Metres from the water to the top of the mast (setting "boat.mast_height"); 0: not set,
    /// nothing overhead is looked at.
    pub mast_height: f64,
    /// How far from dangers, shallow water and land to keep where there's room (metres).
    pub margin_m: f64,
    /// Stay out of traffic lanes, crossing them straight across.
    pub avoid_lanes: bool,
}

/// Something on or near a leg for the sailor to check.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Note {
    /// The leg: from route point `leg` to `leg + 1` of [`Plan::points`] (0-based).
    pub leg: usize,
    /// What it is: "rock", "shallow", "land", "bridge", "traffic lane", ... ([`kind_name`]).
    pub kind: &'static str,
    /// How far the leg passes from it (metres); 0: the leg goes over, through or under it.
    pub distance_m: f64,
    /// Where it is.
    pub lat: f64,
    pub lon: f64,
    /// Shallow water: the least depth charted there (metres); a danger: its depth.
    pub depth_m: Option<f64>,
    /// A bridge or line overhead: its charted clearance (metres).
    pub clearance_m: Option<f64>,
    /// About the start or end place itself (on land, at a dock): the route begins or ends at
    /// the nearest water instead.
    pub place: bool,
}

impl Note {
    fn new(leg: usize, kind: &'static str, distance_m: f64, p: Pos) -> Note {
        Note {
            leg,
            kind,
            distance_m,
            lat: p.lat,
            lon: p.lon,
            depth_m: None,
            clearance_m: None,
            place: false,
        }
    }
}

/// A suggested route.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// From the start to the end, both included.
    pub points: Vec<Pos>,
    /// Narrow legs, and anything a leg runs into, by leg.
    pub notes: Vec<Note>,
    /// The grid's cell (metres): the detail it was planned at.
    pub cell_m: f64,
}

/// Why no route was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// The places are farther apart than [`FARTHEST_M`].
    TooFar,
    /// No installed chart covers the start, or the end.
    NoChartAtStart,
    NoChartAtEnd,
    /// Every way is blocked (by land, shallow water, a low bridge, ...).
    NoWay,
}

/// The box (degrees: [west, south, east, north]) whose charts a route between `from` and
/// `to` is planned from; None if they're farther apart than [`FARTHEST_M`]. Longitudes aren't
/// wrapped, so two places either side of the 180° meridian are a world apart and refused:
/// every box below runs west to east without crossing it.
pub fn bounds(from: Pos, to: Pos) -> Option<[f64; 4]> {
    bounds_with(from, to, 0)
}

/// The box with room for a way round: step 0 the near box, 1 [`WIDE_ROOM_M`], 2
/// [`WIDEST_ROOM_M`].
fn bounds_with(from: Pos, to: Pos, step: u8) -> Option<[f64; 4]> {
    let frame = Frame::new(from);
    let (x, y) = frame.xy(to);
    let distance = x.hypot(y);
    if distance > FARTHEST_M || !distance.is_finite() {
        return None;
    }
    let room = match step {
        0 => (distance / 4.0).max(ROOM_M),
        1 => (distance / 2.0).max(WIDE_ROOM_M),
        _ => (distance * 1.5).max(WIDEST_ROOM_M),
    };
    let sw = frame.pos((x.min(0.0) - room, y.min(0.0) - room));
    let ne = frame.pos((x.max(0.0) + room, y.max(0.0) + room));
    Some([sw.lon, sw.lat, ne.lon, ne.lat])
}

/// A suggested route, looked for in widening steps: in deep water near the two places; then in
/// deep water with room for a long way round, and a longer one; only then through shallow
/// water anywhere. `load` reads the charted objects in a box ([west, south, east, north], in
/// [`LAYERS`], in drawing order). The route, and the objects it was planned in (for [`check`]).
pub fn suggest<E>(
    mut load: impl FnMut([f64; 4]) -> Result<Vec<Object>, E>,
    from: Pos,
    to: Pos,
    settings: Settings,
) -> Result<(Plan, Vec<Object>), Problem> {
    let mut last: Option<([f64; 4], Vec<Object>)> = None;
    for step in 0..=2 {
        let b = bounds_with(from, to, step).ok_or(Problem::TooFar)?;
        let objects = match last.take() {
            Some((was, objects)) if was == b => objects,
            _ => load(b).map_err(|_| Problem::NoWay)?,
        };
        match plan_in(&objects, b, from, to, settings, false) {
            Err(Problem::NoWay) => last = Some((b, objects)),
            other => return other.map(|p| (p, objects)),
        }
    }
    // Through the shallows, in the widest box.
    let (b, objects) = last.ok_or(Problem::NoWay)?;
    plan_in(&objects, b, from, to, settings, true).map(|p| (p, objects))
}

/// A suggested route from `from` to `to` through the charted `objects` (those in
/// [`bounds`]'s box, in [`LAYERS`], in drawing order), through shallow water anywhere when
/// there's no other way.
pub fn plan(objects: &[Object], from: Pos, to: Pos, settings: Settings) -> Result<Plan, Problem> {
    let b = bounds(from, to).ok_or(Problem::TooFar)?;
    plan_in(objects, b, from, to, settings, true)
}

/// A route planned in box `b`; through shallow water anywhere only if `shallows_anywhere`.
fn plan_in(
    objects: &[Object],
    b: [f64; 4],
    from: Pos,
    to: Pos,
    settings: Settings,
    shallows_anywhere: bool,
) -> Result<Plan, Problem> {
    let [west, south, east, north] = b;
    let frame = Frame::new(from);
    let (x0, y0) = frame.xy(Pos {
        lon: west,
        lat: south,
    });
    let (x1, y1) = frame.xy(Pos {
        lon: east,
        lat: north,
    });
    let mut g = draw(objects, &frame, [x0, y0, x1, y1], &settings);
    let (start_xy, end_xy) = (frame.xy(from), frame.xy(to));
    let charted = |xy| {
        let (c, r) = g.cell_of(xy);
        g.what_at(c, r) != NO_CHART
    };
    if !charted(start_xy) {
        return Err(Problem::NoChartAtStart);
    }
    if !charted(end_xy) {
        return Err(Problem::NoChartAtEnd);
    }
    // Both ends in the same water: the end moved into the water the start reaches, or else the
    // start into the end's (a start in a pocket of deep water, e.g. in a marina's shallows).
    let ends = |g: &Grid| {
        let start = nearest_water(g, start_xy, None)?;
        let from_start = reachable(g, start.0);
        if let Some(end) = nearest_water(g, end_xy, Some(&from_start)) {
            return Some((start, end));
        }
        let end = nearest_water(g, end_xy, None)?;
        let from_end = reachable(g, end.0);
        Some((nearest_water(g, start_xy, Some(&from_end))?, end))
    };
    // A place that isn't in deep water (in the shallows, on land or a dock beside them) is
    // reached through the shallow water near it, not by a straight leg from the nearest deep
    // water, which could cross land.
    let not_deep: Vec<(f64, f64)> = [start_xy, end_xy]
        .into_iter()
        .filter(|&xy| {
            let (c, r) = g.cell_of(xy);
            g.what_at(c, r) != WATER
        })
        .collect();
    if !not_deep.is_empty() {
        g.allow_shallow(&not_deep, Some(SHALLOW_REACH_M));
    }
    let attempt = |g: &Grid| {
        let ((start, start_in), (end, end_in)) = ends(g)?;
        let cells = search(g, start, end, &settings)?;
        Some((start_in, end_in, cells))
    };
    // No way in deep water (a shallow bar across the way): through the shallows, noted, rather
    // than no route at all.
    let found = match attempt(&g) {
        Some(found) => found,
        None if shallows_anywhere => {
            g.allow_shallow(&[], None);
            attempt(&g).ok_or(Problem::NoWay)?
        }
        None => return Err(Problem::NoWay),
    };
    let (start_in, end_in, cells) = found;
    let mut way: Vec<((f64, f64), f64)> = cells
        .iter()
        .map(|&((c, r), cost)| (g.centre(c, r), cost))
        .collect();
    // The places themselves where they're in water; otherwise a leg from (to) the water.
    if start_in.is_none()
        && let Some(first) = way.first_mut()
    {
        first.0 = start_xy;
    }
    if end_in.is_none()
        && let Some(last) = way.last_mut()
    {
        last.0 = end_xy;
    }
    let mut points = tidy(&g, straighten(&g, &way, &settings), &settings);
    if start_in.is_some() {
        points.insert(0, start_xy);
    }
    // The end on land or at a dock: the route ends in the water nearest it, never with a leg
    // over the land; a note says so.
    let mut notes = notes_from_grid(&g, &frame, &points, &settings);
    // A leg from a dock or a shallow anchorage to the water, or back: one note at the place.
    // The start's leg off the dock is noted once, at the place; the end's last leg is in the
    // water, its notes kept.
    let mut at_place = |leg: usize, what: Option<What>, p: Pos, start: bool| {
        if let Some(what) = what {
            if start {
                notes.retain(|n| !(n.leg == leg && n.distance_m == 0.0));
            }
            notes.push(Note {
                place: true,
                ..Note::new(leg, kind_name(what), 0.0, p)
            });
        }
    };
    at_place(0, start_in, from, true);
    at_place(
        points.len().saturating_sub(2),
        end_in,
        points.last().map_or(to, |p| frame.pos(*p)),
        false,
    );
    let in_harbour = |n: &Note| {
        [from, to].iter().any(|p| {
            let (x, y) = Frame::new(*p).xy(Pos {
                lat: n.lat,
                lon: n.lon,
            });
            x.hypot(y) < HARBOUR_M
        })
    };
    notes.retain(|n| n.distance_m == 0.0 || !in_harbour(n));
    Ok(Plan {
        points: points.into_iter().map(|p| frame.pos(p)).collect(),
        notes: one_each(notes),
        cell_m: g.cell,
    })
}

/// The second check: each leg searched on the charted shapes themselves, as the look-ahead
/// searches the course (a narrow strip along it), for what a grid's cells could miss. Notes
/// for what's found on legs that have none for it already.
pub fn check(objects: &[Object], points: &[Pos], settings: Settings, notes: &mut Vec<Note>) {
    let limits = Limits {
        safety_depth: settings.safety_depth - DEPTH_ROUNDING_M,
        mast_height: settings.mast_height,
        harbour: false,
    };
    let last = points.len().saturating_sub(2);
    let ends = [points.first().copied(), points.last().copied()];
    for (leg, w) in points.windows(2).enumerate() {
        let [a, b] = w else { continue };
        let frame = Frame::new(*a);
        let (x, y) = frame.xy(*b);
        let corridor = Corridor {
            boat: *a,
            course_deg: bearing_of(x, y),
            length_m: x.hypot(y),
            half_width_m: ON_THE_LEG_M,
        };
        let found = ahead::hazards(objects, &corridor, limits);
        measure_grid_notes(
            objects, &corridor, limits, settings, leg, &found, ends, notes,
        );
        for h in found {
            // The leg off a dock or into one runs into the dock's water: noted already.
            let at_an_end = (leg == 0 && h.along_m < 30.0)
                || (leg == last && h.along_m > corridor.length_m - 30.0);
            if let Some(n) = notes
                .iter_mut()
                .find(|n| n.leg == leg && n.kind == h.kind && !n.place)
            {
                n.depth_m = min_of(n.depth_m, h.depth);
                n.clearance_m = n.clearance_m.or(h.clearance);
            } else if !at_an_end && !matches!(h.kind, "buoy" | "beacon" | "daymark") {
                notes.push(Note {
                    depth_m: h.depth,
                    clearance_m: h.clearance,
                    ..Note::new(
                        leg,
                        h.kind,
                        0.0,
                        Pos {
                            lat: h.lat,
                            lon: h.lon,
                        },
                    )
                });
            }
        }
        // Every bridge the leg passes under, whatever the mast: the sailor checks its clearance
        // against the tide.
        for o in objects.iter().filter(|o| o.layer == Layer::Overhead) {
            let kind = match o.prop_text(Prop::Kind) {
                Some("bridge") if o.props.get("opening").is_some() => "opening bridge",
                Some("bridge") => "bridge",
                _ => continue,
            };
            if notes.iter().any(|n| n.leg == leg && n.kind == kind) {
                continue;
            }
            if let Some(p) = ahead::under(&o.parts, &corridor, o.shape == Shape::Area) {
                let clearance = o
                    .prop_number(Prop::Clearance)
                    .or_else(|| ahead::alongside(o, objects));
                notes.push(Note {
                    clearance_m: clearance,
                    ..Note::new(leg, kind, 0.0, p)
                });
            }
        }
    }
    *notes = one_each(std::mem::take(notes));
}

#[cfg(test)]
mod tests {
    use super::*;
    const HOME: Pos = Pos {
        lon: -122.4,
        lat: 47.68,
    };
    const BOAT: Settings = Settings {
        safety_depth: 3.0,
        mast_height: 15.0,
        margin_m: 30.0,
        avoid_lanes: true,
    };
    /// `north` and `east` metres from HOME.
    fn at(north: f64, east: f64) -> Pos {
        Frame::new(HOME).pos((east, north))
    }
    fn metres(p: Pos) -> (f64, f64) {
        let (x, y) = Frame::new(HOME).xy(p);
        (y, x)
    }
    fn object(
        id: i64,
        layer: Layer,
        shape: Shape,
        parts: Vec<Vec<Pos>>,
        props: serde_json::Value,
    ) -> Object {
        Object {
            id,
            chart: 1,
            class: String::new(),
            attrs: Default::default(),
            layer,
            props: props.as_object().cloned().unwrap_or_default(),
            shape,
            parts,
        }
    }
    /// A rectangle from (south, west) to (north, east), metres from HOME.
    fn rect(south: f64, west: f64, north: f64, east: f64) -> Vec<Vec<Pos>> {
        vec![vec![
            at(south, west),
            at(south, east),
            at(north, east),
            at(north, west),
            at(south, west),
        ]]
    }
    /// Deep water everywhere around HOME (10 km square).
    fn sea() -> Object {
        object(
            1,
            Layer::DepthAreas,
            Shape::Area,
            rect(-5000.0, -5000.0, 5000.0, 5000.0),
            serde_json::json!({"drval1": 20.0, "drval2": 50.0}),
        )
    }
    /// The closest any leg comes to a point (metres).
    fn closest(plan: &Plan, p: Pos) -> f64 {
        let (py, px) = metres(p);
        plan.points
            .windows(2)
            .filter_map(|w| match w {
                [a, b] => Some((metres(*a), metres(*b))),
                _ => None,
            })
            .map(|((ay, ax), (by, bx))| {
                let (dx, dy) = (bx - ax, by - ay);
                let len2 = dx * dx + dy * dy;
                let t = if len2 > 0.0 {
                    (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (px - (ax + t * dx)).hypot(py - (ay + t * dy))
            })
            .fold(f64::MAX, f64::min)
    }

    #[test]
    fn a_route_across_the_date_line_is_refused_not_planned_wrong() {
        // Near Attu: 2 nm apart, but on either side of 180°.
        let from = Pos {
            lon: 179.98,
            lat: 52.9,
        };
        let to = Pos {
            lon: -179.98,
            lat: 52.9,
        };
        assert_eq!(bounds(from, to), None);
        assert!(bounds(from, Pos { lon: 179.9, ..to }).is_some());
    }

    #[test]
    fn open_water_is_one_leg() {
        let plan = super::plan(&[sea()], at(0.0, 0.0), at(2000.0, 1500.0), BOAT).expect("a route");
        assert_eq!(plan.points.len(), 2, "{:?}", plan.points);
        assert!(plan.notes.is_empty(), "{:?}", plan.notes);
    }

    #[test]
    fn around_an_island_with_room() {
        // An island 1 km wide across the way, the margin kept from it.
        let island = object(
            2,
            Layer::Land,
            Shape::Area,
            rect(800.0, -500.0, 1200.0, 500.0),
            serde_json::json!({}),
        );
        let plan =
            super::plan(&[sea(), island], at(0.0, 0.0), at(2000.0, 0.0), BOAT).expect("a route");
        assert!(plan.points.len() >= 3, "{:?}", plan.points);
        for corner in [
            at(800.0, -500.0),
            at(800.0, 500.0),
            at(1200.0, -500.0),
            at(1200.0, 500.0),
        ] {
            assert!(closest(&plan, corner) >= 25.0, "{}", closest(&plan, corner));
        }
        assert!(plan.notes.is_empty(), "{:?}", plan.notes);
        // No longer than the way round by more than a little.
        let length: f64 = plan
            .points
            .windows(2)
            .filter_map(|w| match w {
                [a, b] => {
                    let ((ay, ax), (by, bx)) = (metres(*a), metres(*b));
                    Some((bx - ax).hypot(by - ay))
                }
                _ => None,
            })
            .sum();
        assert!(length < 2600.0, "{length}");
    }

    #[test]
    fn shallow_water_rocks_and_low_bridges_are_kept_clear_of() {
        let shoal = object(
            2,
            Layer::DepthAreas,
            Shape::Area,
            rect(900.0, -300.0, 1100.0, 300.0),
            serde_json::json!({"drval1": 1.0, "drval2": 2.0}),
        );
        let rock = object(
            3,
            Layer::Dangers,
            Shape::Point,
            vec![vec![at(500.0, 100.0)]],
            serde_json::json!({"kind": "rock", "depth": 0.5}),
        );
        let plan = super::plan(&[sea(), shoal, rock], at(0.0, 0.0), at(2000.0, 0.0), BOAT)
            .expect("a route");
        assert!(closest(&plan, at(1000.0, 0.0)) > 300.0);
        assert!(closest(&plan, at(500.0, 100.0)) >= 25.0);

        // A bridge with 12 m under it across a channel: a 15 m mast can't pass, a 10 m one can.
        let land_w = object(
            2,
            Layer::Land,
            Shape::Area,
            rect(-5000.0, -5000.0, 5000.0, -100.0),
            serde_json::json!({}),
        );
        let land_e = object(
            3,
            Layer::Land,
            Shape::Area,
            rect(-5000.0, 100.0, 5000.0, 5000.0),
            serde_json::json!({}),
        );
        let bridge = object(
            4,
            Layer::Overhead,
            Shape::Line,
            vec![vec![at(1000.0, -150.0), at(1000.0, 150.0)]],
            serde_json::json!({"kind": "bridge", "clr": 12.0}),
        );
        let channel = [sea(), land_w, land_e, bridge];
        assert_eq!(
            super::plan(&channel, at(0.0, 0.0), at(2000.0, 0.0), BOAT).err(),
            Some(Problem::NoWay)
        );
        let small = Settings {
            mast_height: 10.0,
            ..BOAT
        };
        let through =
            super::plan(&channel, at(0.0, 0.0), at(2000.0, 0.0), small).expect("under it");
        // 200 m wide: the middle is 100 m from either shore, so the margin is kept.
        assert!(through.notes.is_empty(), "{:?}", through.notes);
    }

    #[test]
    fn a_narrow_passage_is_taken_and_noted() {
        // Land either side of a 40 m gap, a long way round otherwise.
        let west = object(
            2,
            Layer::Land,
            Shape::Area,
            rect(900.0, -5000.0, 1100.0, -20.0),
            serde_json::json!({}),
        );
        let east = object(
            3,
            Layer::Land,
            Shape::Area,
            rect(900.0, 20.0, 1100.0, 5000.0),
            serde_json::json!({}),
        );
        let plan = super::plan(&[sea(), west, east], at(0.0, 0.0), at(2000.0, 0.0), BOAT)
            .expect("a route");
        assert!(closest(&plan, at(1000.0, 0.0)) < 15.0, "{:?}", plan.points);
        let narrow = plan.notes.iter().find(|n| n.kind == "land").expect("noted");
        assert!(
            narrow.distance_m < 27.0 && narrow.distance_m > 0.0,
            "{narrow:?}"
        );
    }

    #[test]
    fn traffic_lanes_are_crossed_square() {
        // A lane running north-east across the way (traffic 045), 400 m wide.
        let lane = object(
            2,
            Layer::Areas,
            Shape::Area,
            vec![vec![
                at(-2000.0, -1800.0),
                at(-2000.0, -2400.0),
                at(2400.0, 2000.0),
                at(3000.0, 2000.0),
                at(-2000.0, -1800.0),
            ]],
            serde_json::json!({"kind": "tss lane", "orient": 45.0}),
        );
        // From west of the lane to north-east, along it: the route crosses rather than follows.
        let plan = plan(
            &[sea(), lane.clone()],
            at(1500.0, -1500.0),
            at(2500.0, 1000.0),
            BOAT,
        )
        .expect("a route");
        assert!(
            !plan.notes.iter().any(|n| n.kind == "traffic lane"),
            "{:?} {:?}",
            plan.points,
            plan.notes
        );
        // Lanes allowed: one straight leg.
        let any = Settings {
            avoid_lanes: false,
            ..BOAT
        };
        let straight = super::plan(&[sea(), lane], at(1500.0, -1500.0), at(2500.0, 1000.0), any)
            .expect("a route");
        assert_eq!(straight.points.len(), 2);
    }

    #[test]
    fn a_route_pressed_against_a_slanting_lane_keeps_few_legs() {
        // A lane 400 m wide (traffic 030), its east edge running 030 through HOME, ending 2 km
        // north; the place is beyond its end, on its side, so the way runs along its edge, in a
        // few legs, not a staircase.
        let e = |n: f64| n * 30f64.to_radians().tan();
        let w = 400.0 / 30f64.to_radians().cos();
        let lane = object(
            2,
            Layer::Areas,
            Shape::Area,
            vec![vec![
                at(-4000.0, e(-4000.0)),
                at(2000.0, e(2000.0)),
                at(2000.0, e(2000.0) - w),
                at(-4000.0, e(-4000.0) - w),
                at(-4000.0, e(-4000.0)),
            ]],
            serde_json::json!({"kind": "tss lane", "orient": 30.0}),
        );
        let plan = plan(
            &[sea(), lane],
            at(-3000.0, e(-3000.0) + 5.0),
            at(3500.0, e(3500.0) - 250.0),
            BOAT,
        )
        .expect("a route");
        assert!(plan.points.len() <= 3, "{:?}", plan.points);
        assert!(
            !plan.notes.iter().any(|n| n.kind == "traffic lane"),
            "{:?}",
            plan.notes
        );
    }

    #[test]
    fn places_off_the_charts_or_in_shallow_water() {
        assert_eq!(
            super::plan(&[sea()], at(0.0, 0.0), at(0.0, 6000.0), BOAT).err(),
            Some(Problem::NoChartAtEnd)
        );
        assert_eq!(
            plan(
                &[sea()],
                at(0.0, 0.0),
                Pos {
                    lon: -110.0,
                    lat: 47.68
                },
                BOAT
            )
            .err(),
            Some(Problem::TooFar)
        );
        // A marina: the boat in 2 m water inside it; the route starts there and the leg out is
        // noted.
        let marina = object(
            2,
            Layer::DepthAreas,
            Shape::Area,
            rect(-100.0, -100.0, 100.0, 100.0),
            serde_json::json!({"drval1": 2.0, "drval2": 3.0}),
        );
        let plan =
            super::plan(&[sea(), marina], at(0.0, 0.0), at(1500.0, 0.0), BOAT).expect("a route");
        assert_eq!(metres(plan.points[0]).0.round(), 0.0);
        let first = plan.notes.first().expect("noted");
        assert_eq!((first.leg, first.kind), (0, "shallow"));
    }

    #[test]
    fn a_shallow_bay_is_entered_by_its_mouth_never_over_land() {
        // A bay of 1 m water behind a spit of land, open to the north. The boat comes from the
        // west, and the route mustn't jump the spit.
        let bay = object(
            2,
            Layer::DepthAreas,
            Shape::Area,
            rect(-1000.0, 200.0, 1000.0, 1200.0),
            serde_json::json!({"drval1": 1.0, "drval2": 2.0}),
        );
        let spit = object(
            3,
            Layer::Land,
            Shape::Area,
            rect(-1200.0, 0.0, 800.0, 200.0),
            serde_json::json!({}),
        );
        let east = object(
            4,
            Layer::Land,
            Shape::Area,
            rect(-1200.0, 1200.0, 1000.0, 1400.0),
            serde_json::json!({}),
        );
        let south = object(
            5,
            Layer::Land,
            Shape::Area,
            rect(-1200.0, 0.0, -1000.0, 1400.0),
            serde_json::json!({}),
        );
        let place = at(-500.0, 700.0);
        let plan = super::plan(
            &[sea(), bay, spit, east, south],
            at(-500.0, -1500.0),
            place,
            BOAT,
        )
        .expect("a route");
        assert_eq!(
            plan.points.last().map(|p| metres(*p).0.round()),
            Some(-500.0)
        );
        // Round the end of the spit (north of 800 m), not over it.
        assert!(
            plan.points.iter().any(|p| metres(*p).0 > 800.0),
            "{:?}",
            plan.points.iter().map(|p| metres(*p)).collect::<Vec<_>>()
        );
        let kinds: Vec<_> = plan.notes.iter().map(|n| n.kind).collect();
        assert!(!kinds.contains(&"land"), "{kinds:?}");
        assert_eq!(
            kinds.iter().filter(|k| **k == "shallow").count(),
            1,
            "{kinds:?}"
        );
    }

    #[test]
    fn a_place_on_land_ends_in_the_water_nearest_it() {
        // An island; the place picked 60 m inside its south shore.
        let island = object(
            2,
            Layer::Land,
            Shape::Area,
            rect(1000.0, -500.0, 1500.0, 500.0),
            serde_json::json!({}),
        );
        let plan =
            super::plan(&[sea(), island], at(0.0, 0.0), at(1060.0, 0.0), BOAT).expect("a route");
        let end = metres(*plan.points.last().expect("points"));
        assert!(end.0 < 1000.0 && end.0 > 950.0, "{end:?}");
        let note = plan.notes.iter().find(|n| n.place).expect("noted");
        assert_eq!(note.kind, "land");
    }

    #[test]
    fn every_bridge_passed_under_is_noted() {
        // A bridge with 40 m clearance across the way: the 15 m mast clears it, but it's
        // listed with its clearance.
        let bridge = object(
            2,
            Layer::Overhead,
            Shape::Line,
            vec![vec![at(1000.0, -2000.0), at(1000.0, 2000.0)]],
            serde_json::json!({"kind": "bridge", "clr": 40.0}),
        );
        let objects = [sea(), bridge];
        let mut plan = super::plan(&objects, at(0.0, 0.0), at(2000.0, 0.0), BOAT).expect("a route");
        check(&objects, &plan.points, BOAT, &mut plan.notes);
        let bridge = plan
            .notes
            .iter()
            .find(|n| n.kind == "bridge")
            .expect("the bridge");
        assert_eq!(bridge.clearance_m, Some(40.0));
    }

    #[test]
    fn what_a_cell_says_is_measured_on_the_chart() {
        // A leg north, and the grid's note of running into something 1 km along it.
        let points = [at(0.0, 0.0), at(2000.0, 0.0)];
        let checked = |thing: Object, kind: &'static str| {
            let plain = [sea(), thing];
            let mut notes = vec![Note::new(0, kind, 0.0, at(1000.0, 30.0))];
            check(&plain, &points, BOAT, &mut notes);
            notes
        };
        let shoal = |west: f64, east: f64| {
            object(
                2,
                Layer::DepthAreas,
                Shape::Area,
                rect(900.0, west, 1100.0, east),
                serde_json::json!({"drval1": 1.0, "drval2": 2.0}),
            )
        };
        // 20 m off the line, inside the 30 m margin: passed at about that.
        let beside = checked(shoal(20.0, 200.0), "shallow");
        assert_eq!(beside.len(), 1, "{beside:?}");
        assert!((beside[0].distance_m - 20.0).abs() < 3.0, "{beside:?}");
        // 100 m off: not noted.
        assert!(checked(shoal(100.0, 200.0), "shallow").is_empty());
        // Over it: noted as before.
        let over = checked(shoal(-50.0, 50.0), "shallow");
        assert_eq!(over.first().map(|n| n.distance_m), Some(0.0), "{over:?}");
        // A buoy 15 m off is passed, not news.
        let buoy = object(
            2,
            Layer::Marks,
            Shape::Point,
            vec![vec![at(1000.0, 15.0)]],
            serde_json::json!({"kind": "buoy"}),
        );
        assert!(checked(buoy, "buoy").is_empty());
    }

    #[test]
    fn a_finer_chart_decides() {
        // A coarse chart's shoal, a finer chart's deep water over it: the way is clear.
        let mut coarse = object(
            2,
            Layer::DepthAreas,
            Shape::Area,
            rect(900.0, -3000.0, 1100.0, 3000.0),
            serde_json::json!({"drval1": 1.0, "drval2": 2.0}),
        );
        coarse.chart = 1;
        let mut fine = object(
            3,
            Layer::DepthAreas,
            Shape::Area,
            rect(500.0, -4000.0, 1500.0, 4000.0),
            serde_json::json!({"drval1": 10.0, "drval2": 20.0}),
        );
        fine.chart = 2;
        let plan = super::plan(&[sea(), coarse, fine], at(0.0, 0.0), at(2000.0, 0.0), BOAT)
            .expect("a route");
        assert_eq!(plan.points.len(), 2, "{:?}", plan.points);
    }
}
