//! Dangers ahead (FR-NAV-012): what's in a corridor along the boat's course, from the chart
//! set's object index, whatever the map's zoom shows. Rocks, wrecks and obstructions that could
//! hurt this boat, water shallower than its safety depth (or land) the corridor runs into, and
//! bridges and overhead cables too low for its mast.
//!
//! Flat geometry in metres around the boat is plenty for a mile or two ahead: `along` is the
//! distance ahead on the course line, `across` the distance to starboard (negative: port).

use crate::Pos;
use crate::geo::{Frame, segment_distance};
use crate::objects::{Object, Shape};
use crate::portrayal::{Layer, Prop};

/// The strip to look along: from the boat, `length_m` ahead on `course_deg` (true), and
/// `half_width_m` either side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corridor {
    pub boat: Pos,
    pub course_deg: f64,
    pub length_m: f64,
    pub half_width_m: f64,
}

impl Corridor {
    /// A position in corridor coordinates: (along, across), metres.
    fn local(&self, p: Pos) -> (f64, f64) {
        let (x, y) = Frame::new(self.boat).xy(p);
        let (s, c) = self.course_deg.to_radians().sin_cos();
        // The course's direction is (s, c) east/north; starboard is (c, -s).
        (x * s + y * c, x * c - y * s)
    }

    /// Back from corridor coordinates to a position.
    fn position(&self, along: f64, across: f64) -> Pos {
        let (s, c) = self.course_deg.to_radians().sin_cos();
        let x = along * s + across * c;
        let y = along * c - across * s;
        Frame::new(self.boat).pos((x, y))
    }

    /// Points along its middle, from the boat to the far end, evenly spaced.
    pub fn middle<const N: usize>(&self) -> [Pos; N] {
        let steps = N.saturating_sub(1).max(1) as f64;
        std::array::from_fn(|i| self.position(self.length_m * i as f64 / steps, 0.0))
    }

    /// Its four corners: near port, far port, far starboard, near starboard.
    pub fn corners(&self) -> [Pos; 4] {
        let (l, w) = (self.length_m, self.half_width_m);
        [
            self.position(0.0, -w),
            self.position(l, -w),
            self.position(l, w),
            self.position(0.0, w),
        ]
    }

    /// [west, south, east, north] around it, to ask the index.
    pub fn bounds(&self) -> [f64; 4] {
        self.corners()
            .iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
                [
                    b[0].min(p.lon),
                    b[1].min(p.lat),
                    b[2].max(p.lon),
                    b[3].max(p.lat),
                ]
            })
    }

    fn contains(&self, (along, across): (f64, f64)) -> bool {
        (0.0..=self.length_m).contains(&along) && across.abs() <= self.half_width_m
    }
}

/// What the corridor runs into.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Hazard {
    /// Which object (its row in the index): the same from one look to the next, so an
    /// acknowledgement sticks to it.
    pub key: i64,
    /// "rock", "wreck", "obstruction", "shallow", "dries", "land", "buoy", "beacon",
    /// "daymark"; for what's too low for the mast "bridge", "opening bridge", "power line",
    /// "cable", "pipe", "conveyor"; or a harbour structure ("breakwater", "dolphin", "pile",
    /// ...: [`STRUCTURES`]).
    pub kind: &'static str,
    /// Where: the danger itself, or where the corridor enters the shallow water or land.
    pub lat: f64,
    pub lon: f64,
    /// Metres ahead along the course, and to starboard (negative: port).
    pub along_m: f64,
    pub across_m: f64,
    /// The danger's charted depth, or the shallowest depth of the water (metres).
    pub depth: Option<f64>,
    /// What's overhead: the clearance under it (metres; None if not charted).
    pub clearance: Option<f64>,
    /// A harbour structure the tide hides: "submerged" (always under water) or "covers"
    /// (covered at high tide, or awash).
    pub tide: Option<&'static str>,
}

/// The harbour structures the look-ahead warns of: those in lines and areas the course runs
/// into, and posts, dolphins and mooring buoys, straight ahead; any the tide hides wherever they
/// are in the corridor. Slow, in harbour, only the hidden ones ([`Limits::harbour`]).
pub const STRUCTURES: [&str; 19] = [
    "breakwater",
    "groin",
    "mole",
    "training wall",
    "causeway",
    "dam",
    "dolphin",
    "deviation dolphin",
    "pile",
    "post",
    "stake",
    "tripod",
    "mooring buoy",
    "pier",
    "wharf",
    "pontoon",
    "floating dock",
    "hulk",
    "gate",
];

/// At this speed or slower (knots) the boat is taken to be manoeuvring in harbour: land and
/// harbour structures it can see aren't warned of. Docking, it heads straight for a pier, and
/// the warning couldn't even be acknowledged inside the last minute.
pub const HARBOUR_KNOTS: f64 = 4.0;

/// The boat's settings that decide what's a danger to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Metres (setting "boat.safety_depth").
    pub safety_depth: f64,
    /// Metres from the water to the top of the mast (setting "boat.mast_height"); 0: not set,
    /// nothing overhead is looked for.
    pub mast_height: f64,
    /// Slow enough to be manoeuvring in harbour ([`HARBOUR_KNOTS`]): land and the harbour
    /// structures it can see aren't warned of.
    pub harbour: bool,
}

/// Everything in the corridor that could hurt a boat with these limits, nearest first.
/// `objects` are the index's objects in the corridor's box at the last zoom (the most
/// detailed charts), in drawing order.
pub fn hazards(objects: &[Object], corridor: &Corridor, limits: Limits) -> Vec<Hazard> {
    let safety_depth = limits.safety_depth;
    let areas = Areas::of(objects);
    let mut out = Vec::new();
    for o in objects {
        match (o.layer, o.shape) {
            (Layer::Dangers, Shape::Point) => {
                let Some(&p) = o.parts.first().and_then(|part| part.first()) else {
                    continue;
                };
                let local = corridor.local(p);
                if corridor.contains(local)
                    && dangerous(o, safety_depth)
                    && !finer_chart_at(&areas, o.chart, p)
                {
                    out.push(hazard(
                        o.id,
                        kind_of(o),
                        p,
                        local,
                        o.prop_number(Prop::Depth),
                    ));
                }
            }
            (Layer::Dangers, _) if dangerous(o, safety_depth) => {
                if let Some(found) = from_the_middle(&o.parts, corridor, o.shape == Shape::Area) {
                    let ((along, across), _) = found;
                    let p = corridor.position(along, across);
                    // A coarser chart's, where a finer chart has it with its depth, or not at
                    // all: a small-scale chart's obstruction of unknown depth can lie tens of
                    // metres from the finer chart's, which has its depth.
                    if finer_chart_at(&areas, o.chart, p) {
                        continue;
                    }
                    let (along, across) = reported(found);
                    out.push(hazard(
                        o.id,
                        kind_of(o),
                        p,
                        (along, across),
                        o.prop_number(Prop::Depth),
                    ));
                }
            }
            // Buoys, beacons and daymarks, but only straight ahead: in a channel they're
            // passed close on either side, well inside the corridor, and that's no danger.
            (Layer::Marks, Shape::Point) => {
                let Some(&p) = o.parts.first().and_then(|part| part.first()) else {
                    continue;
                };
                let local = corridor.local(p);
                if corridor.contains(local) && local.1.abs() <= corridor.half_width_m / 3.0 {
                    let kind = match o.prop_text(Prop::Kind) {
                        Some("beacon") => "beacon",
                        Some("daymark") => "daymark",
                        _ => "buoy",
                    };
                    out.push(hazard(o.id, kind, p, local, None));
                }
            }
            (Layer::Structures, shape) => {
                let Some(kind) = o
                    .prop_text(Prop::Kind)
                    .and_then(|k| STRUCTURES.iter().find(|s| **s == k).copied())
                else {
                    continue;
                };
                let tide = match o.prop_number(Prop::Watlev).map(|w| w as i64) {
                    Some(3) => Some("submerged"),
                    Some(4 | 5) => Some("covers"),
                    _ => None,
                };
                if tide.is_none() && limits.harbour {
                    continue;
                }
                let middle = corridor.half_width_m / 3.0;
                let found = if shape == Shape::Point {
                    let Some(&p) = o.parts.first().and_then(|part| part.first()) else {
                        continue;
                    };
                    let local = corridor.local(p);
                    (corridor.contains(local) && (tide.is_some() || local.1.abs() <= middle))
                        .then_some((p, local))
                } else {
                    from_the_middle(&o.parts, corridor, shape == Shape::Area)
                        .filter(|f| f.0.0 > 1.0 && (tide.is_some() || f.1))
                        .map(|f| (corridor.position(f.0.0, f.0.1), reported(f)))
                };
                if let Some((p, at)) = found {
                    let mut h = hazard(o.id, kind, p, at, None);
                    h.tide = tide;
                    out.push(h);
                }
            }
            (Layer::DepthAreas, Shape::Area) => {
                let d1 = o.prop_number(Prop::Drval1).unwrap_or(0.0);
                if d1 >= safety_depth {
                    continue;
                }
                let kind = if d1 < 0.0 && o.prop_number(Prop::Drval2).is_none_or(|d| d <= 0.0) {
                    "dries"
                } else {
                    "shallow"
                };
                if let Some(e) = area_entry(&areas, o, corridor) {
                    out.push(hazard(o.id, kind, corridor.position(e.0, e.1), e, Some(d1)));
                }
            }
            (Layer::Land, Shape::Area) if !limits.harbour => {
                if let Some(e) = area_entry(&areas, o, corridor) {
                    out.push(hazard(o.id, "land", corridor.position(e.0, e.1), e, None));
                }
            }
            // Bridges, cables and pipes the mast doesn't clear, where the course passes under
            // them; not once under (it's too late, and not news).
            (Layer::Overhead, Shape::Line | Shape::Area) if limits.mast_height > 0.0 => {
                let clearance = o
                    .prop_number(Prop::Clearance)
                    .or_else(|| alongside(o, objects));
                let Some(kind) = too_low(o, clearance, limits.mast_height) else {
                    continue;
                };
                if let Some(found) = from_the_middle(&o.parts, corridor, o.shape == Shape::Area)
                    && found.0.0 > 1.0
                {
                    let ((along, across), _) = found;
                    let mut h = hazard(
                        o.id,
                        kind,
                        corridor.position(along, across),
                        reported(found),
                        None,
                    );
                    h.clearance = clearance;
                    out.push(h);
                }
            }
            _ => {}
        }
    }
    out.sort_by(|a, b| a.along_m.total_cmp(&b.along_m));
    // The same thing twice (adjoining depth areas, a danger on two charts): keep the first.
    let mut kept: Vec<Hazard> = Vec::new();
    for h in out {
        let twice = kept.iter().any(|k| {
            k.kind == h.kind && (k.along_m - h.along_m).hypot(k.across_m - h.across_m) < 30.0
        });
        if !twice {
            kept.push(h);
        }
    }
    kept
}

fn hazard(
    key: i64,
    kind: &'static str,
    p: Pos,
    (along, across): (f64, f64),
    depth: Option<f64>,
) -> Hazard {
    Hazard {
        key,
        kind,
        lat: p.lat,
        lon: p.lon,
        along_m: along,
        across_m: across,
        depth,
        clearance: None,
        tide: None,
    }
}

/// What an overhead object is, if the mast doesn't clear it (`clearance`) by
/// [`MAST_MARGIN_M`](crate::explain::MAST_MARGIN_M): a closed opening bridge by its closed
/// clearance. Cables and pipes of unknown height are too low (as a danger of unknown depth);
/// a bridge without a clearance is a part of one over land or a ramp, not where boats pass.
pub(crate) fn too_low(
    o: &Object,
    clearance: Option<f64>,
    mast_height: f64,
) -> Option<&'static str> {
    let kind = match o.prop_text(Prop::Kind) {
        Some("bridge") if o.props.get("opening").is_some() => "opening bridge",
        Some("bridge") => "bridge",
        Some("cable") if o.props.get("power").is_some() => "power line",
        Some("cable") => "cable",
        Some("pipe") => "pipe",
        Some("conveyor") => "conveyor",
        _ => return None,
    };
    match clearance {
        Some(clr) => (clr < mast_height + crate::explain::MAST_MARGIN_M).then_some(kind),
        None => (!kind.contains("bridge")).then_some(kind),
    }
}

/// Lines this close (metres) and this near parallel (degrees) cross the water together.
const ALONGSIDE_M: f64 = 50.0;
const ALONGSIDE_DEG: f64 = 20.0;

/// The clearance of a charted overhead line running alongside line `o`, which has none: NOAA
/// often charts a crossing's cables in pairs a few metres apart with the clearance on one.
/// Warning of the other as "clearance unknown" at every such crossing would be noise; a lone
/// cable without a clearance still warns. The lowest if several.
pub(crate) fn alongside(o: &Object, objects: &[Object]) -> Option<f64> {
    if o.shape != Shape::Line {
        return None;
    }
    let (a0, a1) = ends(&o.parts)?;
    let origin = a0;
    let frame = Frame::new(origin);
    let xy = |p: Pos| frame.xy(p);
    let direction = |(x0, y0): (f64, f64), (x1, y1): (f64, f64)| (y1 - y0).atan2(x1 - x0);
    let mine = direction(xy(a0), xy(a1));
    let middle = {
        let ((x0, y0), (x1, y1)) = (xy(a0), xy(a1));
        ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
    };
    objects
        .iter()
        .filter(|b| b.id != o.id && b.layer == Layer::Overhead && b.shape == Shape::Line)
        .filter(|b| b.prop_text(Prop::Kind) == o.prop_text(Prop::Kind))
        .filter_map(|b| {
            let clr = b.prop_number(Prop::Clearance)?;
            let (b0, b1) = ends(&b.parts)?;
            // The angle between the lines, either way round: 0 to 90 degrees.
            let turn = (direction(xy(b0), xy(b1)) - mine)
                .to_degrees()
                .rem_euclid(180.0);
            let parallel = turn.min(180.0 - turn) <= ALONGSIDE_DEG;
            let near = b.parts.iter().any(|part| {
                part.windows(2).any(|w| match w {
                    [p, q] => segment_distance(middle, xy(*p), xy(*q)) <= ALONGSIDE_M,
                    _ => false,
                })
            });
            (parallel && near).then_some(clr)
        })
        .min_by(f64::total_cmp)
}

/// A line's first and last positions.
fn ends(parts: &[Vec<Pos>]) -> Option<(Pos, Pos)> {
    Some((*parts.first()?.first()?, *parts.last()?.last()?))
}

pub(crate) fn kind_of(o: &Object) -> &'static str {
    match o.prop_text(Prop::Kind) {
        Some("rock") => "rock",
        Some("wreck") => "wreck",
        _ => "obstruction",
    }
}

/// A danger to this boat, as the tap panel marks them in red (explain.rs): drying, of
/// unknown depth, or shallower than the safety depth; foul ground (safe to pass over) isn't.
pub(crate) fn dangerous(o: &Object, safety_depth: f64) -> bool {
    let dries = matches!(
        o.prop_number(Prop::Watlev).map(|w| w as i64),
        Some(1 | 2 | 4 | 5)
    );
    let foul_ground = o.number("CATOBS").is_some_and(|c| c == 7.0);
    let depth = o.prop_number(Prop::Depth);
    !foul_ground && (dries || depth.is_none_or(|d| d < safety_depth))
}

/// Where the corridor first runs into area `o` (shallow water, land), if it does and the
/// boat isn't in it already (moving about in shallow water isn't news), and if at that spot
/// it's the area on top (the most detailed chart's: a coarser chart's shallow area under a
/// finer chart's deep one isn't real).
fn area_entry(areas: &Areas, o: &Object, corridor: &Corridor) -> Option<(f64, f64)> {
    let found = from_the_middle(&o.parts, corridor, true)?;
    let ((along, across), _) = found;
    if along <= 1.0 {
        return None;
    }
    // A point inside it near where the corridor enters: a few metres on (past the outlines'
    // 2 m simplification, objects.rs), or to either side where only a corner reaches in.
    // None found: report it. Dropping a real danger is the mistake not to make.
    let in_o = |p: Pos| crate::coverage::contains(std::slice::from_ref(&o.parts), p);
    let Some(inside) = [
        (10.0, 0.0),
        (10.0, 10.0),
        (10.0, -10.0),
        (3.0, 0.0),
        (0.0, 5.0),
        (0.0, -5.0),
    ]
    .iter()
    .map(|(on, side)| corridor.position(along + on, across + side))
    .find(|&p| in_o(p)) else {
        return Some(reported(found));
    };
    (!finer_chart_at(areas, o.chart, inside)).then_some(reported(found))
}

/// The depth and land areas among a look's objects, each with its box ([west, south, east,
/// north], degrees), found once so [`finer_chart_at`] doesn't go over every vertex of every
/// area for each danger.
struct Areas<'a>(Vec<(&'a Object, [f64; 4])>);

impl<'a> Areas<'a> {
    fn of(objects: &'a [Object]) -> Areas<'a> {
        Areas(
            objects
                .iter()
                .filter(|a| a.shape == Shape::Area)
                .filter(|a| matches!(a.layer, Layer::DepthAreas | Layer::Land))
                .map(|a| {
                    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                    for q in a.parts.iter().flatten() {
                        b = [
                            b[0].min(q.lon),
                            b[1].min(q.lat),
                            b[2].max(q.lon),
                            b[3].max(q.lat),
                        ];
                    }
                    (a, b)
                })
                .collect(),
        )
    }
}

/// Whether a chart finer than `chart` has `p`: one of its depth or land areas covers it. A coarser
/// chart's danger or shallow water there isn't real: the finer chart decides.
fn finer_chart_at(areas: &Areas, chart: i64, p: Pos) -> bool {
    // Its areas near there (within `reach` metres, in `Frame`'s flat measure: so in degrees,
    // the same at any latitude), and whether one covers a point.
    let reach = SLIVER_M + 1.0;
    let frame = Frame::new(p);
    let near = {
        let corner = frame.pos((reach, reach));
        let (dlon, dlat) = (corner.lon - p.lon, corner.lat - p.lat);
        [p.lon - dlon, p.lat - dlat, p.lon + dlon, p.lat + dlat]
    };
    let over: Vec<&Object> = areas
        .0
        .iter()
        .filter(|(a, b)| a.chart > chart && crate::coverage::boxes_meet(b, &near))
        .map(|(a, _)| *a)
        .collect();
    let covered = |p: Pos| {
        over.iter()
            .any(|a| crate::coverage::contains(std::slice::from_ref(&a.parts), p))
    };
    if covered(p) {
        return true;
    }
    // A sliver between two of a finer chart's areas, which can leave a gap as each outline
    // strays up to SIMPLIFY_M: covered a few metres to either side, or the coarser chart's
    // shallow water shows through it. Covered on one side only is the edge of the finer chart.
    let d = std::f64::consts::FRAC_1_SQRT_2;
    [(1.0, 0.0), (0.0, 1.0), (d, d), (d, -d)]
        .iter()
        .any(|(dx, dy)| {
            let side = |s: f64| frame.pos((dx * s * SLIVER_M, dy * s * SLIVER_M));
            covered(side(1.0)) && covered(side(-1.0))
        })
}

/// How far either side of a point [`finer_chart_at`] looks for a finer chart's areas (metres): wider
/// than a gap between two of them ([`crate::objects::SIMPLIFY_M`] each).
const SLIVER_M: f64 = 3.0 * crate::objects::SIMPLIFY_M;

/// Where the course runs into lines or an area: first in the middle third of the corridor
/// (around the course line), reported as straight ahead; only if they don't reach the middle,
/// the nearest point in the rest, to one side. Shallow water across the whole corridor whose
/// edge happens to touch a corner first is ahead, not "slightly to port". Already in it in the
/// middle (along 0) stays so: not news.
///
/// Returns the real entry point, and whether it's in the middle (then it's reported as
/// across 0, straight ahead). The real point is what to test: a point on the course line,
/// where the area's edge met the middle strip off the line, lands outside the area.
fn from_the_middle(
    parts: &[Vec<Pos>],
    corridor: &Corridor,
    area: bool,
) -> Option<((f64, f64), bool)> {
    let middle = Corridor {
        half_width_m: corridor.half_width_m / 3.0,
        ..*corridor
    };
    match entry(parts, &middle, area) {
        Some(e) => Some((e, true)),
        None => entry(parts, corridor, area).map(|e| (e, false)),
    }
}

/// (along, across) as reported: across 0 for an entry in the middle third.
fn reported(((along, across), middle): ((f64, f64), bool)) -> (f64, f64) {
    (along, if middle { 0.0 } else { across })
}

/// Where the corridor's middle passes under lines or areas `parts` (a bridge), if it does.
pub(crate) fn under(parts: &[Vec<Pos>], corridor: &Corridor, area: bool) -> Option<Pos> {
    from_the_middle(parts, corridor, area)
        .filter(|f| f.1)
        .map(|((along, across), _)| corridor.position(along, across))
}

/// The nearest point (along, across) where lines or rings `parts` are inside the corridor;
/// for an area, also its inside: the corridor's near corners in it give along 0.
fn entry(parts: &[Vec<Pos>], corridor: &Corridor, area: bool) -> Option<(f64, f64)> {
    let w = corridor.half_width_m;
    if area {
        for corner in [(0.0, -w), (0.0, w)] {
            if crate::coverage::contains(
                std::slice::from_ref(&parts.to_vec()),
                corridor.position(corner.0, corner.1),
            ) {
                return Some((0.0, corner.1));
            }
        }
    }
    let mut best: Option<(f64, f64)> = None;
    for part in parts {
        let local: Vec<(f64, f64)> = part.iter().map(|&p| corridor.local(p)).collect();
        for pair in local.windows(2) {
            let [a, b] = pair else { continue };
            if let Some(p) = clip(*a, *b, corridor)
                && best.is_none_or(|(along, _)| p.0 < along)
            {
                best = Some(p);
            }
        }
    }
    best
}

/// The nearest-along point of segment a-b inside the corridor (Liang-Barsky clipping).
fn clip(a: (f64, f64), b: (f64, f64), c: &Corridor) -> Option<(f64, f64)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a.0),
        (dx, c.length_m - a.0),
        (-dy, a.1 + c.half_width_m),
        (dy, c.half_width_m - a.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t0 > t1 {
        return None;
    }
    let at = |t: f64| (a.0 + t * dx, a.1 + t * dy);
    let (p0, p1) = (at(t0), at(t1));
    Some(if p0.0 <= p1.0 { p0 } else { p1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Safety depth 3 m, no mast.
    const DEEP: Limits = Limits {
        safety_depth: 3.0,
        mast_height: 0.0,
        harbour: false,
    };

    const BOAT: Pos = Pos {
        lon: -122.4,
        lat: 47.68,
    };

    /// Heading north, 1 km ahead, 100 m either side.
    fn corridor() -> Corridor {
        Corridor {
            boat: BOAT,
            course_deg: 0.0,
            length_m: 1000.0,
            half_width_m: 100.0,
        }
    }

    /// `north` and `east` metres from the boat.
    fn at(north: f64, east: f64) -> Pos {
        Frame::new(BOAT).pos((east, north))
    }

    fn danger(id: i64, p: Pos, props: serde_json::Value) -> Object {
        Object {
            id,
            chart: 1,
            class: "UWTROC".into(),
            attrs: Default::default(),
            layer: Layer::Dangers,
            props: props.as_object().cloned().unwrap_or_default(),
            shape: Shape::Point,
            parts: vec![vec![p]],
        }
    }

    /// Each its own chart, finer as `id` grows.
    fn area(id: i64, layer: Layer, south: f64, north: f64, drval1: f64) -> Object {
        Object {
            id,
            chart: id,
            class: "DEPARE".into(),
            attrs: Default::default(),
            layer,
            props: serde_json::json!({"drval1": drval1, "drval2": drval1 + 5.0})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            shape: Shape::Area,
            parts: vec![vec![
                at(south, -500.0),
                at(south, 500.0),
                at(north, 500.0),
                at(north, -500.0),
                at(south, -500.0),
            ]],
        }
    }

    #[test]
    fn rocks_in_the_corridor() {
        let objects = [
            danger(
                1,
                at(400.0, 30.0),
                serde_json::json!({"kind": "rock", "depth": 1.0}),
            ),
            // Behind, too far to the side, too far ahead, deep enough: not hazards.
            danger(
                2,
                at(-50.0, 0.0),
                serde_json::json!({"kind": "rock", "depth": 1.0}),
            ),
            danger(3, at(500.0, 300.0), serde_json::json!({"kind": "rock"})),
            danger(4, at(1500.0, 0.0), serde_json::json!({"kind": "rock"})),
            danger(
                5,
                at(200.0, 0.0),
                serde_json::json!({"kind": "wreck", "depth": 12.0}),
            ),
            // Unknown depth: a hazard; to port.
            danger(6, at(150.0, -60.0), serde_json::json!({"kind": "wreck"})),
        ];
        let h = hazards(&objects, &corridor(), DEEP);
        assert_eq!(h.len(), 2, "{h:#?}");
        assert_eq!(h[0].kind, "wreck");
        assert!((h[0].along_m - 150.0).abs() < 1.0 && h[0].across_m < -50.0);
        assert_eq!(h[1].kind, "rock");
        assert!((h[1].along_m - 400.0).abs() < 1.0 && h[1].across_m > 20.0);
    }

    #[test]
    fn a_finer_chart_decides_on_dangers() {
        // A coarser chart's obstruction of unknown depth on the course (chart 1).
        let obstruction = || Object {
            chart: 1,
            ..danger(
                10,
                at(400.0, 0.0),
                serde_json::json!({"kind": "obstruction"}),
            )
        };
        assert_eq!(hazards(&[obstruction()], &corridor(), DEEP).len(), 1);
        // A finer chart (2) has the water there, 20 m deep: the finer chart decides.
        let finer = area(2, Layer::DepthAreas, -200.0, 900.0, 20.0);
        assert!(hazards(&[obstruction(), finer.clone()], &corridor(), DEEP).is_empty());
        // The finer chart's own obstruction is still one.
        let its_own = Object {
            chart: 2,
            ..obstruction()
        };
        assert_eq!(hazards(&[its_own, finer], &corridor(), DEEP).len(), 1);
    }

    #[test]
    fn a_narrow_shoal_on_one_chart_is_found() {
        // An 8 m strip of shoal between two of the same chart's deep areas, drawn after it: not
        // a gap between a finer chart's areas.
        let mut deep_before = area(2, Layer::DepthAreas, -200.0, 600.0, 20.0);
        let mut shoal = area(1, Layer::DepthAreas, 600.0, 608.0, 1.0);
        let mut deep_after = area(3, Layer::DepthAreas, 608.0, 950.0, 20.0);
        for a in [&mut deep_before, &mut shoal, &mut deep_after] {
            a.chart = 1;
        }
        let h = hazards(&[shoal, deep_before, deep_after], &corridor(), DEEP);
        assert_eq!(h.len(), 1, "{h:#?}");
        assert_eq!(h[0].kind, "shallow");
    }

    #[test]
    fn shallow_water_where_the_corridor_enters_it() {
        // Deep water around the boat, a 1 m shoal from 600 m ahead.
        let objects = [
            area(1, Layer::DepthAreas, -200.0, 600.0, 20.0),
            area(2, Layer::DepthAreas, 600.0, 900.0, 1.0),
        ];
        let h = hazards(&objects, &corridor(), DEEP);
        assert_eq!(h.len(), 1, "{h:#?}");
        assert_eq!(h[0].kind, "shallow");
        assert!((h[0].along_m - 600.0).abs() < 1.0, "{}", h[0].along_m);
        assert_eq!(h[0].depth, Some(1.0));
        // Already in it (moving about a shallow marina): not news.
        let inside = [area(1, Layer::DepthAreas, -200.0, 900.0, 1.0)];
        assert!(hazards(&inside, &corridor(), DEEP).is_empty());
        // A coarser chart's shoal under a finer chart's deep water (drawn later): not real.
        let covered = [
            area(1, Layer::DepthAreas, 600.0, 900.0, 1.0),
            area(2, Layer::DepthAreas, 500.0, 950.0, 20.0),
        ];
        assert!(hazards(&covered, &corridor(), DEEP).is_empty());
        // Two of the finer chart's areas side by side with a 3 m gap between them (their
        // outlines simplified): the coarser shoal shows through the gap, but isn't real.
        let gap = [
            area(1, Layer::DepthAreas, 600.0, 900.0, 1.0),
            area(2, Layer::DepthAreas, 500.0, 608.5, 20.0),
            area(3, Layer::DepthAreas, 611.5, 950.0, 30.0),
        ];
        assert!(hazards(&gap, &corridor(), DEEP).is_empty());
        // Where the finer chart ends, just past where the shoal starts, the coarser chart's
        // shoal is the chart.
        let edge = [
            area(1, Layer::DepthAreas, 600.0, 900.0, 1.0),
            area(2, Layer::DepthAreas, 500.0, 606.0, 20.0),
        ];
        assert_eq!(hazards(&edge, &corridor(), DEEP).len(), 1);
        // A slanted edge across the whole corridor, nearer on the port side: still straight
        // ahead, where the course line meets it.
        let mut slanted = area(1, Layer::DepthAreas, 0.0, 0.0, 1.0);
        slanted.parts = vec![vec![
            at(500.0, -500.0),
            at(700.0, 500.0),
            at(2000.0, 500.0),
            at(2000.0, -500.0),
            at(500.0, -500.0),
        ]];
        let h = hazards(&[slanted], &corridor(), DEEP);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].across_m, 0.0);
        assert!((h[0].along_m - 600.0).abs() < 15.0, "{}", h[0].along_m);
        // A shoal reaching only into the starboard edge: to starboard.
        let mut side = area(1, Layer::DepthAreas, 0.0, 0.0, 1.0);
        side.parts = vec![vec![
            at(300.0, 80.0),
            at(300.0, 400.0),
            at(500.0, 400.0),
            at(500.0, 80.0),
            at(300.0, 80.0),
        ]];
        let h = hazards(&[side], &corridor(), DEEP);
        assert!(h[0].across_m > 50.0, "{h:?}");
        // A shoal's corner poking into the middle strip off the course line, the boat in deep
        // water from a finer chart drawn later: tested on the course line, the deep water
        // would be "on top" and the shoal dropped.
        let mut deep = area(9, Layer::DepthAreas, -200.0, 2000.0, 20.0);
        deep.parts = vec![vec![
            at(-200.0, -500.0),
            at(-200.0, 500.0),
            at(250.0, 500.0),
            at(250.0, -500.0),
            at(-200.0, -500.0),
        ]];
        let mut corner = area(10, Layer::DepthAreas, 0.0, 0.0, 1.0);
        corner.parts = vec![vec![
            at(300.0, 25.0),
            at(400.0, 200.0),
            at(250.0, 200.0),
            at(300.0, 25.0),
        ]];
        let mut beyond = area(11, Layer::DepthAreas, 0.0, 0.0, 20.0);
        beyond.parts = vec![vec![
            at(250.0, -500.0),
            at(250.0, 25.0),
            at(300.0, 25.0),
            at(400.0, 200.0),
            at(2000.0, 200.0),
            at(2000.0, -500.0),
            at(250.0, -500.0),
        ]];
        let h = hazards(&[deep, corner, beyond], &corridor(), DEEP);
        assert_eq!(h.len(), 1, "{h:#?}");
        assert_eq!((h[0].key, h[0].kind, h[0].across_m), (10, "shallow", 0.0));
        assert!((h[0].along_m - 300.0).abs() < 5.0, "{}", h[0].along_m);
        // Land ahead.
        let land = [area(1, Layer::Land, 800.0, 2000.0, 0.0)];
        assert_eq!(hazards(&land, &corridor(), DEEP)[0].kind, "land");
    }

    #[test]
    fn buoys_straight_ahead_only() {
        let buoy = |id, north, east| Object {
            layer: Layer::Marks,
            class: "BOYLAT".into(),
            props: serde_json::json!({"kind": "buoy"})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            ..danger(id, at(north, east), serde_json::json!({}))
        };
        // On the course line: a hazard. 60 m off, in a channel: passed, not hit.
        let h = hazards(
            &[buoy(1, 300.0, 10.0), buoy(2, 350.0, 60.0)],
            &corridor(),
            DEEP,
        );
        assert_eq!(h.len(), 1);
        assert_eq!((h[0].kind, h[0].key), ("buoy", 1));
    }

    #[test]
    fn bridges_and_cables_too_low_for_the_mast() {
        let across = |id, north: f64, props: serde_json::Value| Object {
            id,
            chart: 1,
            class: "BRIDGE".into(),
            attrs: Default::default(),
            layer: Layer::Overhead,
            props: props.as_object().cloned().unwrap_or_default(),
            shape: Shape::Line,
            parts: vec![vec![at(north, -500.0), at(north, 500.0)]],
        };
        let objects = [
            across(1, 300.0, serde_json::json!({"kind": "bridge", "clr": 12.0})),
            across(
                2,
                500.0,
                serde_json::json!({"kind": "cable", "power": true}),
            ),
            // A bridge without a clearance: a ramp or a part over land, never warned about.
            across(3, 600.0, serde_json::json!({"kind": "bridge"})),
            across(
                4,
                700.0,
                serde_json::json!({"kind": "bridge", "opening": true, "clr": 5.0}),
            ),
        ];
        let mast = |m| Limits {
            mast_height: m,
            ..DEEP
        };
        // A 15 m mast: the bridge, the power line of unknown height, the opening bridge.
        let h = hazards(&objects, &corridor(), mast(15.0));
        let kinds: Vec<_> = h.iter().map(|h| h.kind).collect();
        assert_eq!(kinds, ["bridge", "power line", "opening bridge"], "{h:#?}");
        assert_eq!(h[0].clearance, Some(12.0));
        assert!((h[0].along_m - 300.0).abs() < 1.0 && h[0].across_m == 0.0);
        // 11.5 m: 0.5 m under the bridge is too close (MAST_MARGIN_M).
        assert_eq!(hazards(&objects, &corridor(), mast(11.5))[0].kind, "bridge");
        // 10 m: clears the bridge by 2 m.
        assert_eq!(
            hazards(&objects, &corridor(), mast(10.0))[0].kind,
            "power line"
        );
        // No mast set: nothing overhead.
        assert!(hazards(&objects, &corridor(), DEEP).is_empty());
        // A power line without a clearance 20 m from a charted one, parallel: it has that one's
        // clearance. 40 m clears a 15 m mast.
        let pair = [
            across(
                5,
                400.0,
                serde_json::json!({"kind": "cable", "power": true, "clr": 40.0}),
            ),
            across(
                6,
                420.0,
                serde_json::json!({"kind": "cable", "power": true}),
            ),
        ];
        assert!(hazards(&pair, &corridor(), mast(15.0)).is_empty());
        // 30 m doesn't clear a 30 m mast: one warning for the pair (20 m apart, the same
        // thing twice), with 30 m.
        let mut low = pair.clone();
        low[0].props.insert("clr".into(), serde_json::json!(30.0));
        let h = hazards(&low, &corridor(), mast(30.0));
        assert_eq!(h.len(), 1, "{h:#?}");
        assert_eq!(h[0].clearance, Some(30.0));
        // Across it, or far off: no help; the lone cable warns.
        let mut crossing = pair.clone();
        crossing[0].parts = vec![vec![at(0.0, 0.0), at(800.0, 10.0)]];
        assert_eq!(
            hazards(&crossing, &corridor(), mast(15.0))[0].clearance,
            None
        );
        let mut far = pair;
        far[1].parts = vec![vec![at(600.0, -500.0), at(600.0, 500.0)]];
        assert_eq!(hazards(&far, &corridor(), mast(15.0))[0].clearance, None);
    }

    #[test]
    fn harbour_structures_ahead() {
        let structure = |id, kind: &str, watlev: i64, shape: Shape, parts: Vec<Vec<Pos>>| Object {
            id,
            chart: 1,
            class: "SLCONS".into(),
            attrs: Default::default(),
            layer: Layer::Structures,
            props: serde_json::json!({"kind": kind, "watlev": watlev})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            shape,
            parts,
        };
        let across = |north: f64| vec![vec![at(north, -500.0), at(north, 500.0)]];
        let objects = [
            // A breakwater across the course: warned of.
            structure(1, "breakwater", 2, Shape::Line, across(300.0)),
            // A pier the tide covers.
            structure(3, "pier", 4, Shape::Line, across(400.0)),
            // A dolphin straight ahead, another well off to the side.
            structure(4, "dolphin", 0, Shape::Point, vec![vec![at(500.0, 5.0)]]),
            structure(5, "dolphin", 0, Shape::Point, vec![vec![at(500.0, 80.0)]]),
            // A submerged pile off to the side: hidden, so warned of anyway.
            structure(6, "pile", 3, Shape::Point, vec![vec![at(600.0, 80.0)]]),
        ];
        let h = hazards(&objects, &corridor(), DEEP);
        let got: Vec<_> = h.iter().map(|h| (h.key, h.kind, h.tide)).collect();
        assert_eq!(
            got,
            [
                (1, "breakwater", None),
                (3, "pier", Some("covers")),
                (4, "dolphin", None),
                (6, "pile", Some("submerged"))
            ],
            "{h:#?}"
        );
        // Slow, in harbour: only what the tide hides; and no land.
        let harbour = Limits {
            harbour: true,
            ..DEEP
        };
        let mut with_land = objects.to_vec();
        with_land.push(area(7, Layer::Land, 800.0, 2000.0, 0.0));
        let h = hazards(&with_land, &corridor(), harbour);
        let got: Vec<_> = h.iter().map(|h| h.key).collect();
        assert_eq!(got, [3, 6], "{h:#?}");
    }

    #[test]
    fn corridor_turns_with_the_course() {
        // Heading east: a rock 300 m east is ahead; one 300 m north is to port, off the strip.
        let east = Corridor {
            course_deg: 90.0,
            ..corridor()
        };
        let objects = [
            danger(1, at(0.0, 300.0), serde_json::json!({"kind": "rock"})),
            danger(2, at(300.0, 0.0), serde_json::json!({"kind": "rock"})),
        ];
        let h = hazards(&objects, &east, DEEP);
        assert_eq!(h.len(), 1);
        assert!((h[0].along_m - 300.0).abs() < 1.0 && h[0].across_m.abs() < 1.0);
        // Its middle: from the boat, due east, to the far end.
        let [near, half, far] = east.middle();
        let along = |p| east.local(p);
        assert!(along(near).0.abs() < 0.1 && (along(far).0 - 1000.0).abs() < 1.0);
        assert!((along(half).0 - 500.0).abs() < 1.0 && along(half).1.abs() < 1.0);
        let b = east.bounds();
        assert!(b[0] <= BOAT.lon + 1e-12 && b[2] > at(0.0, 999.0).lon);
    }
}
