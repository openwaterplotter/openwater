//! The charted objects drawn into a grid of square cells: what each cell is (water, too
//! shallow, a danger, a lane and its direction), and how far each water cell is from the nearest
//! blocked one, which makes water near danger cost more.

use super::{DEPTH_ROUNDING_M, Settings};
use crate::Pos;
use crate::ahead::{self, STRUCTURES};
use crate::geo::Frame;
use crate::objects::{Object, Shape};
use crate::portrayal::{Layer, Prop};

/// The most cells in a grid: about 2.5 million (some 30 MB of working memory, fine on a
/// 2 GB Pi). A larger area gets larger cells.
const MOST_CELLS: f64 = 2_500_000.0;

/// The smallest cell (metres): finer than the charts' own detail would be wasted.
const SMALLEST_CELL_M: f64 = 10.0;

/// A point danger blocks this far around it (metres), or the cell it's in.
const POINT_BLOCK_M: f64 = 8.0;

/// Inside the margin, the cost of the water grows to this many times open water's, at the
/// danger's edge. High enough to keep the margin where there's room, low enough to take a
/// narrow passage rather than a long way round.
const NEAR_COST: f64 = 4.0;

/// Crossing a traffic lane straight across (within 30 degrees of square to its traffic):
/// a little more than open water, so the route crosses where it must and not more often.
const LANE_CROSSING_COST: f64 = 1.3;

/// Travelling along a lane, or across it at a shallow angle: as good as forbidden.
const LANE_ALONG_COST: f64 = 25.0;

/// A separation zone or roundabout (no traffic direction): crossed when it must be.
const ZONE_COST: f64 = 3.0;

/// Shallow water, where it's allowed (above): so costly the route takes as little as it can.
const SHALLOW_COST: f64 = 50.0;

/// Ground that dries, where it's allowed: more costly still.
const DRIES_COST: f64 = 200.0;

/// What a cell of the grid holds, kept as a byte ([`What`]); a harbor structure is
/// [`STRUCTURE_BASE`] plus its place in [`STRUCTURES`]. Each kind's number is its own, not a
/// place in a list of names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    NoChart = 0,
    Water = 1,
    Land = 2,
    Shallow = 3,
    Dries = 4,
    Rock = 5,
    Wreck = 6,
    Obstruction = 7,
    Bridge = 8,
    OpeningBridge = 9,
    PowerLine = 10,
    Cable = 11,
    Pipe = 12,
    Conveyor = 13,
    NoEntry = 14,
    Buoy = 15,
    Beacon = 16,
}

impl Kind {
    const ALL: [Kind; 17] = [
        Kind::NoChart,
        Kind::Water,
        Kind::Land,
        Kind::Shallow,
        Kind::Dries,
        Kind::Rock,
        Kind::Wreck,
        Kind::Obstruction,
        Kind::Bridge,
        Kind::OpeningBridge,
        Kind::PowerLine,
        Kind::Cable,
        Kind::Pipe,
        Kind::Conveyor,
        Kind::NoEntry,
        Kind::Buoy,
        Kind::Beacon,
    ];

    /// As a grid cell holds it.
    const fn what(self) -> What {
        self as What
    }

    /// Its name in a [`Note`], and as the dangers and overhead layers give it.
    fn name(self) -> &'static str {
        match self {
            Kind::NoChart => "chart edge",
            Kind::Water => "water",
            Kind::Land => "land",
            Kind::Shallow => "shallow",
            Kind::Dries => "dries",
            Kind::Rock => "rock",
            Kind::Wreck => "wreck",
            Kind::Obstruction => "obstruction",
            Kind::Bridge => "bridge",
            Kind::OpeningBridge => "opening bridge",
            Kind::PowerLine => "power line",
            Kind::Cable => "cable",
            Kind::Pipe => "pipe",
            Kind::Conveyor => "conveyor",
            Kind::NoEntry => "no entry",
            Kind::Buoy => "buoy",
            Kind::Beacon => "beacon",
        }
    }
}

pub(super) type What = u8;

pub(super) const NO_CHART: What = Kind::NoChart.what();

pub(super) const WATER: What = Kind::Water.what();

const SHALLOW: What = Kind::Shallow.what();

const DRIES: What = Kind::Dries.what();

const STRUCTURE_BASE: What = 32;

/// The plain name of what a cell holds.
pub fn kind_name(what: u8) -> &'static str {
    match what.checked_sub(STRUCTURE_BASE) {
        Some(i) => STRUCTURES
            .get(usize::from(i))
            .copied()
            .unwrap_or("structure"),
        None => Kind::ALL
            .iter()
            .find(|k| k.what() == what)
            .map_or("obstruction", |k| k.name()),
    }
}

/// The cell for a kind named by the dangers, overhead or structures layer: a danger the planner
/// has no kind of its own for is an obstruction.
fn what_of(kind: &str) -> What {
    if let Some(k) = Kind::ALL.iter().find(|k| k.name() == kind) {
        return k.what();
    }
    STRUCTURES
        .iter()
        .position(|k| *k == kind)
        .and_then(|i| u8::try_from(i).ok())
        .map_or(Kind::Obstruction.what(), |i| STRUCTURE_BASE + i)
}

/// A lane's traffic direction (degrees true), or None for a separation zone or roundabout.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lane {
    orient: Option<f64>,
}

pub(super) struct Grid {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) cell: f64,
    /// Metres (in the frame) of cell (0, 0)'s south-west corner.
    x0: f64,
    y0: f64,
    what: Vec<What>,
    /// The chart (its row in the index's chart table) that decided the cell: overlays from a
    /// coarser chart don't count where a finer one covers. 0: none.
    chart: Vec<i64>,
    /// 1 + the index in `lanes` of the lane the cell is in; 0: none.
    lane: Vec<u16>,
    lanes: Vec<Lane>,
    /// Cells to the nearest blocked one (filled by [`Grid::distances`]).
    pub(super) dist: Vec<f32>,
    /// Cells where shallow water and ground that dries may be gone through (at a cost):
    /// near a place in the shallows, or everywhere when there's no other way. Empty: none.
    shallow_ok: Vec<bool>,
}

impl Grid {
    pub(super) fn index(&self, c: i64, r: i64) -> Option<usize> {
        let (c, r) = (usize::try_from(c).ok()?, usize::try_from(r).ok()?);
        (c < self.w && r < self.h).then_some(r * self.w + c)
    }

    pub(super) fn what_at(&self, c: i64, r: i64) -> What {
        self.index(c, r)
            .and_then(|i| self.what.get(i).copied())
            .unwrap_or(NO_CHART)
    }

    pub(super) fn open(&self, c: i64, r: i64) -> bool {
        match self.index(c, r) {
            None => false,
            Some(i) => match self.what.get(i).copied() {
                Some(WATER) => true,
                Some(SHALLOW | DRIES) => self.shallow_ok.get(i).copied().unwrap_or(false),
                _ => false,
            },
        }
    }

    /// Lets the route through shallow water within `reach` metres of `places`, or everywhere.
    pub(super) fn allow_shallow(&mut self, places: &[(f64, f64)], reach: Option<f64>) {
        let (w, cell, x0, y0) = (self.w, self.cell, self.x0, self.y0);
        self.shallow_ok = (0..self.w * self.h)
            .map(|i| {
                let (x, y) = (
                    x0 + ((i % w) as f64 + 0.5) * cell,
                    y0 + ((i / w) as f64 + 0.5) * cell,
                );
                reach.is_none_or(|m| places.iter().any(|p| (x - p.0).hypot(y - p.1) <= m))
            })
            .collect();
    }

    pub(super) fn cell_of(&self, (x, y): (f64, f64)) -> (i64, i64) {
        (
            ((x - self.x0) / self.cell).floor() as i64,
            ((y - self.y0) / self.cell).floor() as i64,
        )
    }

    pub(super) fn centre(&self, c: i64, r: i64) -> (f64, f64) {
        (
            self.x0 + (c as f64 + 0.5) * self.cell,
            self.y0 + (r as f64 + 0.5) * self.cell,
        )
    }

    /// Metres from the cell's middle to the nearest blocked cell's edge.
    pub(super) fn clearance(&self, c: i64, r: i64) -> f64 {
        let d = self
            .index(c, r)
            .and_then(|i| self.dist.get(i).copied())
            .unwrap_or(0.0);
        (f64::from(d) - 0.5).max(0.0) * self.cell
    }

    /// Every cell whose middle is inside the rings (even-odd, so holes stay out), row by row.
    fn fill(&mut self, frame: &Frame, rings: &[Vec<Pos>], mut set: impl FnMut(&mut Grid, usize)) {
        let rings: Vec<Vec<(f64, f64)>> = rings
            .iter()
            .map(|r| r.iter().map(|&p| frame.xy(p)).collect())
            .collect();
        let (mut south, mut north) = (f64::MAX, f64::MIN);
        for p in rings.iter().flatten() {
            south = south.min(p.1);
            north = north.max(p.1);
        }
        if south > north {
            return;
        }
        let (_, r0) = self.cell_of((0.0, south));
        let (_, r1) = self.cell_of((0.0, north));
        let last_row = i64::try_from(self.h).unwrap_or(0) - 1;
        let mut xs = Vec::new();
        for r in r0.max(0)..=r1.min(last_row) {
            let y = self.centre(0, r).1;
            xs.clear();
            for ring in &rings {
                let closing = match (ring.last(), ring.first()) {
                    (Some(a), Some(b)) if a != b => Some((*a, *b)),
                    _ => None,
                };
                let edges = ring
                    .windows(2)
                    .filter_map(|w| match w {
                        [a, b] => Some((*a, *b)),
                        _ => None,
                    })
                    .chain(closing);
                for (a, b) in edges {
                    if (a.1 <= y) != (b.1 <= y) {
                        xs.push(a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for [west, east] in xs.as_chunks::<2>().0 {
                let c0 = ((west - self.x0) / self.cell - 0.5).ceil() as i64;
                let c1 = ((east - self.x0) / self.cell - 0.5).floor() as i64;
                for c in c0.max(0)..=c1.min(i64::try_from(self.w).unwrap_or(0) - 1) {
                    if let Some(i) = self.index(c, r) {
                        set(self, i);
                    }
                }
            }
        }
    }

    /// Every cell a line passes through (sampled at a third of a cell).
    fn stroke(&mut self, frame: &Frame, lines: &[Vec<Pos>], mut set: impl FnMut(&mut Grid, usize)) {
        for line in lines {
            for w in line.windows(2) {
                let [a, b] = w else { continue };
                let (a, b) = (frame.xy(*a), frame.xy(*b));
                let length = (b.0 - a.0).hypot(b.1 - a.1);
                let steps = (length / (self.cell / 3.0)).ceil().max(1.0) as i64;
                let mut last = None;
                for s in 0..=steps {
                    let t = s as f64 / steps as f64;
                    let cell = self.cell_of((a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)));
                    if last == Some(cell) {
                        continue;
                    }
                    last = Some(cell);
                    if let Some(i) = self.index(cell.0, cell.1) {
                        set(self, i);
                    }
                }
            }
        }
    }

    /// Every cell within `radius_m` of a point, and the cell it's in.
    fn disc(
        &mut self,
        frame: &Frame,
        p: Pos,
        radius_m: f64,
        mut set: impl FnMut(&mut Grid, usize),
    ) {
        let xy = frame.xy(p);
        let (c0, r0) = self.cell_of(xy);
        let reach = (radius_m / self.cell).ceil() as i64;
        for r in r0 - reach..=r0 + reach {
            for c in c0 - reach..=c0 + reach {
                let (x, y) = self.centre(c, r);
                if ((c, r) == (c0, r0) || (x - xy.0).hypot(y - xy.1) <= radius_m)
                    && let Some(i) = self.index(c, r)
                {
                    set(self, i);
                }
            }
        }
    }

    /// Blocks cell `i` as `what`, unless a finer chart than `chart` decided it.
    fn block(&mut self, i: usize, what: What, chart: i64) {
        let finer = self.chart.get(i).is_some_and(|&c| c > chart);
        if let (false, Some(w)) = (finer, self.what.get_mut(i)) {
            *w = what;
        }
    }

    /// Each cell's distance (in cells) to the nearest blocked one: two chamfer passes
    /// (1 and the square root of 2), within a few percent of the true distance.
    fn distances(&mut self) {
        const DIAGONAL: f32 = std::f32::consts::SQRT_2;
        let (w, h) = (
            i64::try_from(self.w).unwrap_or(0),
            i64::try_from(self.h).unwrap_or(0),
        );
        let mut dist: Vec<f32> = self
            .what
            .iter()
            .map(|&k| if k == WATER { f32::MAX } else { 0.0 })
            .collect();
        let at = |dist: &[f32], c: i64, r: i64| -> f32 {
            if c < 0 || r < 0 || c >= w || r >= h {
                // Off the grid is as blocked as no chart.
                return 0.0;
            }
            usize::try_from(r * w + c)
                .ok()
                .and_then(|i| dist.get(i).copied())
                .unwrap_or(0.0)
        };
        let mut pass = |order: &mut dyn Iterator<Item = (i64, i64)>, back: i64| {
            for (c, r) in order {
                let here = at(&dist, c, r);
                if here == 0.0 {
                    continue;
                }
                let best = here
                    .min(at(&dist, c - back, r) + 1.0)
                    .min(at(&dist, c, r - back) + 1.0)
                    .min(at(&dist, c - back, r - back) + DIAGONAL)
                    .min(at(&dist, c + back, r - back) + DIAGONAL);
                if let Some(d) = usize::try_from(r * w + c)
                    .ok()
                    .and_then(|i| dist.get_mut(i))
                {
                    *d = best;
                }
            }
        };
        pass(&mut (0..h).flat_map(|r| (0..w).map(move |c| (c, r))), 1);
        pass(
            &mut (0..h).rev().flat_map(|r| (0..w).rev().map(move |c| (c, r))),
            -1,
        );
        self.dist = dist;
    }

    /// What moving into cell (c, r) on `bearing` costs per metre: 1 in open water, more near
    /// danger and in a traffic lane.
    pub(super) fn cost(&self, c: i64, r: i64, bearing: f64, settings: &Settings) -> f64 {
        self.cost_with(c, r, bearing, settings, false)
    }

    /// As [`Grid::cost`]; with `graze`, a lane's outermost cells cost nothing extra. A straight
    /// leg beside a lane slanting across the grid clips the cells of its stepped edge, which
    /// would make every leg along it dearer than the way's staircase, and the staircase stay:
    /// dozens of route points beside the lane.
    pub(super) fn cost_with(
        &self,
        c: i64,
        r: i64,
        bearing: f64,
        settings: &Settings,
        graze: bool,
    ) -> f64 {
        let near = {
            let clear = self.clearance(c, r);
            if settings.margin_m > 0.0 && clear < settings.margin_m {
                1.0 + (NEAR_COST - 1.0) * (settings.margin_m - clear) / settings.margin_m
            } else {
                1.0
            }
        };
        let lane = match self
            .index(c, r)
            .and_then(|i| self.lane.get(i).copied())
            .filter(|&l| l > 0 && settings.avoid_lanes)
            .filter(|_| !(graze && self.lane_edge(c, r)))
            .and_then(|l| self.lanes.get(usize::from(l - 1)))
        {
            None => 1.0,
            Some(Lane { orient: None }) => ZONE_COST,
            Some(Lane {
                orient: Some(orient),
            }) => {
                if square_to(bearing, *orient) {
                    LANE_CROSSING_COST
                } else {
                    LANE_ALONG_COST
                }
            }
        };
        let shallow = match self.what_at(c, r) {
            SHALLOW => SHALLOW_COST,
            DRIES => DRIES_COST,
            _ => 1.0,
        };
        near * lane * shallow
    }

    /// A lane's cell with a cell beside it out of that lane.
    pub(super) fn lane_edge(&self, c: i64, r: i64) -> bool {
        let lane_at = |c, r| self.index(c, r).and_then(|i| self.lane.get(i).copied());
        let here = lane_at(c, r);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dc, dr)| lane_at(c + dc, r + dr) != here)
    }

    /// Moving along a lane rather than across it (for the notes).
    pub(super) fn along_lane(&self, c: i64, r: i64, bearing: f64) -> bool {
        self.index(c, r)
            .and_then(|i| self.lane.get(i).copied())
            .filter(|&l| l > 0)
            .and_then(|l| self.lanes.get(usize::from(l - 1)))
            .and_then(|l| l.orient)
            .is_some_and(|orient| !square_to(bearing, orient))
    }
}

/// Within 30 degrees of square to a lane's traffic direction, either way.
fn square_to(bearing: f64, orient: f64) -> bool {
    let diff = (bearing - orient).rem_euclid(180.0);
    diff.min(180.0 - diff) >= 60.0
}

/// The compass bearing of a move east `dx`, north `dy`.
pub(super) fn bearing_of(dx: f64, dy: f64) -> f64 {
    dx.atan2(dy).to_degrees().rem_euclid(360.0)
}

/// Draws the charted objects into a grid over `bounds` ([west, south, east, north] metres in
/// `frame`).
pub(super) fn draw(
    objects: &[Object],
    frame: &Frame,
    bounds: [f64; 4],
    settings: &Settings,
) -> Grid {
    let [west, south, east, north] = bounds;
    let area = (east - west).max(1.0) * (north - south).max(1.0);
    let cell = (area / MOST_CELLS).sqrt().max(SMALLEST_CELL_M);
    let w = ((east - west) / cell).ceil().max(1.0) as usize;
    let h = ((north - south) / cell).ceil().max(1.0) as usize;
    let mut g = Grid {
        w,
        h,
        cell,
        x0: west,
        y0: south,
        what: vec![NO_CHART; w * h],
        chart: vec![0; w * h],
        lane: vec![0; w * h],
        lanes: Vec::new(),
        dist: Vec::new(),
        shallow_ok: Vec::new(),
    };
    let depth = settings.safety_depth - DEPTH_ROUNDING_M;

    // The water and the land, coarser charts first: a finer chart's areas go on top.
    for o in objects {
        let chart = o.chart;
        let what = match (o.layer, o.shape) {
            (Layer::Land, Shape::Area) => Kind::Land.what(),
            (Layer::DepthAreas, Shape::Area) => {
                let d1 = o.prop_number(Prop::Drval1).unwrap_or(0.0);
                if d1 >= depth {
                    WATER
                } else if d1 < 0.0 && o.prop_number(Prop::Drval2).is_none_or(|d| d <= 0.0) {
                    Kind::Dries.what()
                } else {
                    Kind::Shallow.what()
                }
            }
            _ => continue,
        };
        g.fill(frame, &o.parts, |g, i| {
            if let (Some(k), Some(c)) = (g.what.get_mut(i), g.chart.get_mut(i)) {
                *k = what;
                *c = chart;
            }
        });
    }
    // A shoal or an islet smaller than a cell has no cell's middle in it: its outline blocks
    // the cells it crosses, where its chart is the finest.
    for o in objects {
        let chart = &o.chart;
        let what = match (o.layer, o.shape) {
            (Layer::Land, Shape::Area) => Kind::Land.what(),
            (Layer::DepthAreas, Shape::Area)
                if o.prop_number(Prop::Drval1).unwrap_or(0.0) < depth =>
            {
                Kind::Shallow.what()
            }
            _ => continue,
        };
        g.stroke(frame, &o.parts, |g, i| {
            if g.chart.get(i).is_some_and(|c| c <= chart) {
                g.block(i, what, *chart);
            }
        });
    }
    // What blocks the way on top of the water.
    for o in objects {
        let chart = o.chart;
        let what = match o.layer {
            Layer::Dangers if ahead::dangerous(o, depth) => what_of(ahead::kind_of(o)),
            Layer::Overhead if settings.mast_height > 0.0 => {
                let clearance = o
                    .prop_number(Prop::Clearance)
                    .or_else(|| ahead::alongside(o, objects));
                match ahead::too_low(o, clearance, settings.mast_height) {
                    Some(kind) => what_of(kind),
                    // A bridge with no charted clearance: the route doesn't count on going
                    // under it. On land it changes nothing.
                    None if clearance.is_none()
                        && o.prop_text(Prop::Kind) == Some("bridge")
                        && o.props.get("opening").is_none() =>
                    {
                        Kind::Bridge.what()
                    }
                    None => continue,
                }
            }
            Layer::Structures => match o
                .prop_text(Prop::Kind)
                .and_then(|k| STRUCTURES.iter().find(|s| **s == k))
            {
                Some(kind) => what_of(kind),
                None => continue,
            },
            Layer::Marks if o.shape == Shape::Point => match o.prop_text(Prop::Kind) {
                Some("beacon" | "daymark") => Kind::Beacon.what(),
                _ => Kind::Buoy.what(),
            },
            Layer::Areas => {
                match o.prop_text(Prop::Kind) {
                    Some(kind @ ("tss lane" | "separation zone" | "roundabout"))
                        if o.shape == Shape::Area =>
                    {
                        let orient = (kind == "tss lane")
                            .then(|| o.prop_number(Prop::Orient))
                            .flatten();
                        g.lanes.push(Lane { orient });
                        let Ok(n) = u16::try_from(g.lanes.len()) else {
                            continue;
                        };
                        g.fill(frame, &o.parts, |g, i| {
                            if g.chart.get(i).is_some_and(|&c| c <= chart)
                                && let Some(l) = g.lane.get_mut(i)
                            {
                                *l = n;
                            }
                        });
                        continue;
                    }
                    // Entry prohibited (RESTRN 7).
                    Some("restricted")
                        if o.shape == Shape::Area && no_entry(o.attrs.get("RESTRN")) =>
                    {
                        Kind::NoEntry.what()
                    }
                    _ => continue,
                }
            }
            _ => continue,
        };
        match o.shape {
            Shape::Point => {
                for p in o.parts.iter().flatten() {
                    g.disc(frame, *p, POINT_BLOCK_M, |g, i| g.block(i, what, chart));
                }
            }
            Shape::Line => g.stroke(frame, &o.parts, |g, i| g.block(i, what, chart)),
            Shape::Area => {
                g.fill(frame, &o.parts, |g, i| g.block(i, what, chart));
                g.stroke(frame, &o.parts, |g, i| g.block(i, what, chart));
            }
        }
    }
    g.distances();
    g
}

/// RESTRN "7": entry prohibited (a list such as "1,7").
fn no_entry(restrn: Option<&serde_json::Value>) -> bool {
    restrn
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| s.split(',').any(|v| v.trim() == "7"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_and_structure_reads_back_by_name() {
        for (i, k) in Kind::ALL.iter().enumerate() {
            assert_eq!(usize::from(k.what()), i, "{k:?}");
            assert_eq!(what_of(k.name()), k.what());
            assert_eq!(kind_name(k.what()), k.name());
        }
        for s in STRUCTURES {
            assert_eq!(kind_name(what_of(s)), s);
        }
        assert_eq!(what_of("something new"), Kind::Obstruction.what());
    }
}
