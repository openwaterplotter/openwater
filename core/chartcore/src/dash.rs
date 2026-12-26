//! The dashboards' rules (docs/10 §10.3, §10.6, §10.12), for both apps: what
//! each kind of tile is and how big, where a tile fits, the dashboards a new install has, and
//! the changes to the list of dashboards. The apps keep only the drawing (cells in pixels, the
//! view over a big dashboard).
//!
//! A dashboard is the same JSON everywhere (setting "dashboards.list", and .owdash files):
//! `{id, name, style, layouts: [{cols, rows, tiles: [{id, type, x, y, w, h, ...}]}]}`. It stays
//! JSON here, so a tile's fields these rules don't know are kept as they are.
//!
//! The apps call [`call`] with an operation's name and its arguments as JSON (the shape of the
//! core's commands, ADR-0005): pure functions, nothing kept between calls. Bad arguments give
//! null, never a panic.

use serde_json::{Value, json};

/// Which app asks: a kind of tile may be smaller in one (Android's timeline has a narrow form
/// the desktop's lacks).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum App {
    Desktop,
    Android,
}

impl App {
    fn of(args: &Value) -> Self {
        match str_of(args, "app") {
            "android" => Self::Android,
            _ => Self::Desktop,
        }
    }
}

/// What a kind of tile can be: its smallest and usual size in cells (w, h), and what it's called
/// in the Add list. No tile changes size with the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kind {
    pub min: (i64, i64),
    pub size: (i64, i64),
    pub title: &'static str,
}

const fn k(min: (i64, i64), size: (i64, i64), title: &'static str) -> Kind {
    Kind { min, size, title }
}

const KINDS: [(&str, Kind); 28] = [
    ("chart", k((6, 4), (8, 6), "Chart")),
    ("number", k((2, 2), (3, 2), "Number")),
    // A level bar for any value that is a percentage (tank, battery charge, engine load).
    ("percent", k((2, 2), (3, 2), "Percentage")),
    // The wind: angle and speed, as a dial, boat view, half dial, strip or one big number.
    ("wind", k((2, 2), (4, 4), "Wind")),
    // Any direction (heading, course, the wind's direction): a card, a rose, a number or a tape.
    ("direction", k((2, 2), (4, 4), "Direction")),
    // Up to 10 percentages side by side, as bars (tanks, batteries).
    ("bars", k((3, 3), (6, 4), "Percentages")),
    ("position", k((3, 2), (5, 3), "Position")),
    // The tide at the station nearest the boat: numbers, or the curve.
    ("tide", k((3, 3), (4, 4), "Tide")),
    // One engine or generator: a row for each part shown.
    ("engine", k((4, 2), (6, 3), "Engine")),
    ("battery", k((3, 3), (4, 4), "Battery")),
    // The anchor watch: a circle round the anchor, the boat and its trail, and its buttons.
    ("anchor", k((4, 4), (5, 5), "Anchor alarm")),
    // The crew overboard button (FR-NAV-010): the whole tile is the button.
    ("mob", k((2, 2), (3, 3), "Crew overboard")),
    // The timeline (the Chart page's time slider): a strip. Android's may be 4 wide (below).
    ("timeline", k((6, 2), (12, 2), "Timeline")),
    ("clock", k((2, 2), (3, 2), "Clock")),
    ("sun", k((3, 2), (4, 3), "Sunrise and sunset")),
    ("moon", k((3, 3), (4, 3), "Moon")),
    // The sun's path across the sky today; day and night along a bar.
    ("sunpath", k((3, 2), (5, 3), "Sun path")),
    ("daylight", k((4, 2), (6, 2), "Day and night")),
    // The next highs and lows; the current near the boat; the depth with the tide.
    ("tidetimes", k((3, 2), (4, 4), "Tide times")),
    ("current", k((3, 3), (4, 3), "Current")),
    ("tidedepth", k((2, 2), (3, 2), "Depth with tide")),
    ("eta", k((3, 2), (4, 3), "Arrival time")),
    ("timer", k((3, 3), (4, 4), "Timer")),
    // Follow / Stop for the route: just the button.
    ("follow", k((2, 1), (3, 2), "Follow route")),
    // A message the user typed; a picture the user chose.
    ("text", k((2, 1), (4, 2), "Text")),
    ("image", k((2, 2), (4, 4), "Picture")),
    // This plotter's own state: rings for CPU, memory and storage.
    ("plotter", k((4, 3), (6, 4), "This plotter")),
    // Getting started: on the Default, and a new dashboard's "Chart and values"; not in Add.
    ("welcome", k((4, 3), (7, 5), "Getting started")),
];

/// A kind of tile, for `app`; an unknown kind is 1 x 1 at least, 2 x 2 as usual.
pub fn kind(type_: &str, app: App) -> Kind {
    let found = KINDS.iter().find(|(t, _)| *t == type_).map(|(_, k)| *k);
    let mut kind = found.unwrap_or(k((1, 1), (2, 2), ""));
    // Android's timeline puts the time and buttons over the strip when narrow.
    if type_ == "timeline" && app == App::Android {
        kind.min = (4, 2);
    }
    kind
}

/// The usual size of a new tile: some looks are wide or tall (a wind strip or half dial, a
/// compass, a compass tape, a tide curve).
pub fn size_for(type_: &str, shape: &str, app: App) -> (i64, i64) {
    match (type_, shape) {
        ("wind", "strip") => (8, 3),
        ("wind", "half") => (6, 4),
        ("wind", "compass") => (5, 6),
        ("direction", "tape") => (8, 3),
        ("tide", "curve") => (6, 4),
        _ => kind(type_, app).size,
    }
}

/// A direction tile's usual look for a value: a steering compass's card for a heading, a rose
/// for the rest.
pub fn direction_shape(path: &str) -> &'static str {
    if path.contains("heading") {
        "card"
    } else {
        "rose"
    }
}

/// A direction tile's second direction: the heading and the course over ground go together.
pub fn direction_also(path: &str) -> &'static str {
    match path {
        "navigation.headingTrue" => "navigation.courseOverGroundTrue",
        "navigation.headingMagnetic" => "navigation.courseOverGroundMagnetic",
        "navigation.courseOverGroundTrue" => "navigation.headingTrue",
        "navigation.courseOverGroundMagnetic" => "navigation.headingMagnetic",
        _ => "",
    }
}

/// The groups values are listed under when sorted by group, in order.
pub const GROUPS: [&str; 11] = [
    "Navigation",
    "Wind",
    "Depth",
    "Water",
    "Weather and cabin",
    "Engine",
    "Batteries and power",
    "Tanks",
    "Steering",
    "This plotter",
    "Other",
];

pub fn group_of(path: &str) -> &'static str {
    let starts = |s: &str| path.starts_with(s);
    // The computer's own, and a Signal K server's Raspberry Pi monitor's.
    if starts("environment.plotter.") || starts("environment.rpi.") {
        "This plotter"
    } else if starts("navigation.") {
        "Navigation"
    } else if starts("environment.wind.") {
        "Wind"
    } else if starts("environment.depth.") {
        "Depth"
    } else if starts("environment.water.") || starts("environment.current") {
        "Water"
    } else if starts("environment.") {
        "Weather and cabin"
    } else if starts("propulsion.") {
        "Engine"
    } else if starts("electrical.") {
        "Batteries and power"
    } else if starts("tanks.") {
        "Tanks"
    } else if starts("steering.") {
        "Steering"
    } else {
        "Other"
    }
}

/// A limit worth suggesting when a percentage tile is set up, from what the value is (the user
/// confirms or changes it): ("below" or "above", level in %).
pub fn suggest_limit(path: &str) -> Option<(&'static str, i64)> {
    if path.starts_with("tanks.wasteWater.") || path.starts_with("tanks.blackWater.") {
        Some(("above", 80))
    } else if path.starts_with("tanks.") {
        Some(("below", 25))
    } else if path.starts_with("electrical.batteries.") && path.ends_with("stateOfCharge") {
        // Half: as low as a lead-acid battery should go, so safe for any.
        Some(("below", 50))
    } else if path.starts_with("propulsion.") && path.ends_with("engineLoad") {
        Some(("above", 90))
    } else {
        None
    }
}

/// The usual values' names and short names, for a tile whose value isn't being sent (so the
/// core hasn't named it).
const USUAL: [(&str, &str, &str); 6] = [
    ("navigation.speedOverGround", "Speed over ground", "SOG"),
    (
        "navigation.courseOverGroundTrue",
        "Course over ground",
        "COG",
    ),
    ("navigation.headingTrue", "Heading", "HDG"),
    (
        "navigation.courseOverGroundMagnetic",
        "Course over ground (magnetic)",
        "COG M",
    ),
    ("navigation.headingMagnetic", "Heading (magnetic)", "HDG M"),
    ("environment.depth.belowTransducer", "Depth", "DBT"),
];

/// A usual value's short name ("SOG"), "" for the rest.
pub fn usual_short(path: &str) -> &'static str {
    USUAL.iter().find(|u| u.0 == path).map_or("", |u| u.2)
}

/// Words for a value from its Signal K path: a usual one's name, else its last two parts,
/// "environment.depth.belowKeel" -> "Depth below keel".
pub fn name_from_path(path: &str) -> String {
    if let Some(u) = USUAL.iter().find(|u| u.0 == path) {
        return u.1.to_string();
    }
    let parts: Vec<&str> = path
        .split('.')
        .filter(|p| !p.is_empty() && p.parse::<f64>().is_err())
        .collect();
    let last = parts
        .get(parts.len().saturating_sub(2)..)
        .unwrap_or_default();
    let mut words = String::new();
    for c in last.join(" ").chars() {
        if c.is_ascii_uppercase() {
            words.push(' ');
        }
        words.push(c.to_ascii_lowercase());
    }
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A tile's place on the grid, in cells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cells {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Cells {
    /// A tile's place; none for a tile without a whole one.
    fn of(t: &Value) -> Option<Self> {
        let n = |k: &str| {
            t.get(k)
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
                .map(|v| v as i64)
        };
        Some(Self {
            x: n("x")?,
            y: n("y")?,
            w: n("w")?,
            h: n("h")?,
        })
    }

    fn overlaps(&self, o: &Self) -> bool {
        self.x < o.x.saturating_add(o.w)
            && o.x < self.x.saturating_add(self.w)
            && self.y < o.y.saturating_add(o.h)
            && o.y < self.y.saturating_add(self.h)
    }

    fn right(&self) -> i64 {
        self.x.saturating_add(self.w)
    }

    fn bottom(&self) -> i64 {
        self.y.saturating_add(self.h)
    }
}

/// A grid's tiles as places, with their ids.
fn places(tiles: &[Value]) -> Vec<(&str, Cells)> {
    tiles
        .iter()
        .filter_map(|t| {
            Some((
                t.get("id").and_then(Value::as_str).unwrap_or(""),
                Cells::of(t)?,
            ))
        })
        .collect()
}

/// Whether `r` fits on a cols x rows grid without covering any of `tiles` (the one with id
/// `ignore`, the tile being moved, aside).
pub fn free(tiles: &[Value], cols: i64, rows: i64, r: Cells, ignore: &str) -> bool {
    if r.x < 0 || r.y < 0 || r.w < 1 || r.h < 1 || r.right() > cols || r.bottom() > rows {
        return false;
    }
    places(tiles)
        .iter()
        .all(|(id, c)| (!ignore.is_empty() && *id == ignore) || !c.overlaps(&r))
}

/// The first place, in reading order, where a w x h tile fits; none if none.
pub fn find_place(
    tiles: &[Value],
    cols: i64,
    rows: i64,
    w: i64,
    h: i64,
    ignore: &str,
) -> Option<(i64, i64)> {
    for y in 0..=rows.saturating_sub(h) {
        for x in 0..=cols.saturating_sub(w) {
            if free(tiles, cols, rows, Cells { x, y, w, h }, ignore) {
                return Some((x, y));
            }
        }
    }
    None
}

/// The biggest free space between `tiles`, by area; none if there's none. For each row, how far
/// up each cell is free; then the widest run at each height.
pub fn biggest_free(tiles: &[Value], cols: i64, rows: i64) -> Option<Cells> {
    let mut best: Option<Cells> = None;
    let width = usize::try_from(cols).unwrap_or(0);
    let mut up = vec![0i64; width];
    for y in 0..rows {
        for (x, u) in (0i64..).zip(up.iter_mut()) {
            *u = if free(tiles, cols, rows, Cells { x, y, w: 1, h: 1 }, "") {
                *u + 1
            } else {
                0
            };
        }
        for start in 0..width {
            let mut h = i64::MAX;
            for (right, u) in up.iter().enumerate().skip(start) {
                h = h.min(*u);
                if h == 0 {
                    break;
                }
                let w = (right - start + 1) as i64;
                if w * h > best.map_or(0, |b| b.w * b.h) {
                    best = Some(Cells {
                        x: start as i64,
                        y: y - h + 1,
                        w,
                        h,
                    });
                }
            }
        }
    }
    best
}

/// Where a new tile of `type_` goes and how big, the same in both apps. At a tapped cell (x, y):
/// its usual size with a corner there, then smaller, each way down to its least, which is
/// always tried. From Add with no cell (x < 0): the first place it fits on the screen
/// (screen_cols x screen_rows), else anywhere on the dashboard, at its usual size or smaller.
/// None when it fits nowhere.
#[allow(clippy::too_many_arguments)]
pub fn new_tile(
    tiles: &[Value],
    cols: i64,
    rows: i64,
    screen: (i64, i64),
    type_: &str,
    shape: &str,
    at: (i64, i64),
    app: App,
) -> Option<Cells> {
    let sizes = sizes_down(type_, shape, app);
    if at.0 < 0 {
        // Every size on the screen before any past its edge.
        let grids = [(screen.0.min(cols), screen.1.min(rows)), (cols, rows)];
        return grids.iter().find_map(|&(c, r)| {
            sizes.iter().find_map(|&(w, h)| {
                find_place(tiles, c, r, w, h, "").map(|(x, y)| Cells { x, y, w, h })
            })
        });
    }
    let (x, y) = at;
    sizes.iter().find_map(|&(w, h)| {
        let corners = [
            (x, y),
            (x - w + 1, y),
            (x, y - h + 1),
            (x - w + 1, y - h + 1),
        ];
        corners
            .into_iter()
            .map(|(x, y)| Cells { x, y, w, h })
            .find(|c| free(tiles, cols, rows, *c, ""))
    })
}

/// A new tile's sizes to try, biggest first: its usual size, then a cell less each way, neither
/// below its least, down to its least.
fn sizes_down(type_: &str, shape: &str, app: App) -> Vec<(i64, i64)> {
    let (min_w, min_h) = kind(type_, app).min;
    let (mut w, mut h) = size_for(type_, shape, app);
    let mut out = vec![(w, h)];
    while w > min_w || h > min_h {
        w = (w - 1).max(min_w);
        h = (h - 1).max(min_h);
        out.push((w, h));
    }
    out
}

/// Where a tile is on a cols x rows grid: "in", "cut" (across its right or bottom edge) or "out"
/// (wholly past it, not shown).
pub fn place_of(t: Cells, cols: i64, rows: i64) -> &'static str {
    if t.x >= cols || t.y >= rows {
        "out"
    } else if t.right() > cols || t.bottom() > rows {
        "cut"
    } else {
        "in"
    }
}

/// The arrangement to show: the dashboard's latest (layouts are kept oldest first). Null when
/// it has none.
pub fn layout_of(dash: &Value) -> Value {
    dash.get("layouts")
        .and_then(Value::as_array)
        .and_then(|l| l.last())
        .cloned()
        .unwrap_or(Value::Null)
}

/// The dashboard (a copy) with `tiles` as its one arrangement. Its grid is at least what's shown
/// (cols x rows) and as far as any tile reaches, so a tile past this screen's edge is kept.
pub fn with_tiles(dash: &Value, cols: i64, rows: i64, tiles: &[Value]) -> Value {
    let (mut c, mut r) = (cols, rows);
    for (_, t) in places(tiles) {
        c = c.max(t.right());
        r = r.max(t.bottom());
    }
    let mut d = dash.clone();
    if let Some(o) = d.as_object_mut() {
        o.insert(
            "layouts".into(),
            json!([{ "cols": c, "rows": r, "tiles": tiles }]),
        );
    }
    d
}

/// The next free id: `prefix` and the lowest number not taken by `items`' ids.
fn next_id(items: &[Value], prefix: &str) -> String {
    let taken = |s: &str| {
        items
            .iter()
            .any(|t| t.get("id").and_then(Value::as_str) == Some(s))
    };
    (1u32..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

/// A new tile id in a layout: "t" and the next free number.
pub fn new_tile_id(tiles: &[Value]) -> String {
    next_id(tiles, "t")
}

/// A new dashboard id: "d" and the next free number.
pub fn new_dash_id(dashes: &[Value]) -> String {
    next_id(dashes, "d")
}

/// The most dashboards kept.
pub const MOST_DASHBOARDS: usize = 20;

/// The list with dashboard `id` moved `by` places (-1: up, earlier in the swipe order); not past
/// either end.
pub fn moved(dashes: &[Value], id: &str, by: i64) -> Vec<Value> {
    let mut out = dashes.to_vec();
    let Some(i) = out
        .iter()
        .position(|d| d.get("id").and_then(Value::as_str) == Some(id))
    else {
        return out;
    };
    let last = out.len().saturating_sub(1) as i64;
    let j = (i as i64).saturating_add(by).clamp(0, last) as usize;
    let d = out.remove(i);
    out.insert(j, d);
    out
}

/// `name`, or "name (2)", "name (3)"... where `taken` has it already; at most 40 characters.
pub fn free_name(name: &str, taken: &[String]) -> String {
    let base: String = name.trim().chars().take(40).collect();
    let base = if base.is_empty() {
        "Dashboard".to_string()
    } else {
        base
    };
    if !taken.contains(&base) {
        return base;
    }
    (2u32..)
        .map(|n| {
            let end = format!(" ({n})");
            let head: String = base
                .chars()
                .take(40usize.saturating_sub(end.chars().count()))
                .collect();
            head + &end
        })
        .find(|tried| !taken.contains(tried))
        .unwrap_or(base)
}

/// `dashes` with `incoming` (from a file) added at the end, each with an id of its own and a
/// name not already used; as many as there's room for: the list, how many were added and how
/// many weren't.
pub fn with_imported(dashes: &[Value], incoming: &[Value]) -> (Vec<Value>, usize, usize) {
    let mut out = dashes.to_vec();
    let mut added = 0;
    for d in incoming {
        if out.len() >= MOST_DASHBOARDS {
            break;
        }
        let mut c = d.clone();
        let names: Vec<String> = out
            .iter()
            .map(|x| {
                x.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        let id = new_dash_id(&out);
        if let Some(o) = c.as_object_mut() {
            let name = free_name(o.get("name").and_then(Value::as_str).unwrap_or(""), &names);
            o.insert("id".into(), id.into());
            o.insert("name".into(), name.into());
            o.remove("made");
            // One brought in is meant to be seen.
            o.remove("hidden");
            out.push(c);
            added += 1;
        }
    }
    (out, added, incoming.len() - added)
}

/// A cell is about 1 cm on the screen (docs/10 §10.3).
pub const CELL_MM: f64 = 10.0;

/// What a dashboard was made on: its grid (cols x rows, as laid out), the screen that is
/// roughly, corner to corner, in inches (as screens are sold), and how many tiles it has.
pub fn made_on(dash: &Value) -> Value {
    let l = layout_of(dash);
    if l.is_null() {
        return Value::Null;
    }
    let n = |k: &str| l.get(k).and_then(Value::as_i64).unwrap_or(0);
    let (cols, rows) = (n("cols"), n("rows"));
    let w = cols as f64 * CELL_MM / 25.4;
    let h = rows as f64 * CELL_MM / 25.4;
    let tiles = l.get("tiles").and_then(Value::as_array).map_or(0, Vec::len);
    json!({ "cols": cols, "rows": rows, "inches": w.hypot(h).round() as i64, "tiles": tiles })
}

/// The values worth a tile of their own beside the chart on the Default dashboard, best first:
/// one or two tiles from data the boat is sending and that's useful. Speed and course over
/// ground come late: the chart already shows them.
const DEFAULT_VALUES: [&str; 9] = [
    "environment.depth.belowTransducer",
    "environment.depth.belowKeel",
    "environment.depth.belowSurface",
    "environment.wind.speedApparent",
    "environment.wind.speedTrue",
    "navigation.speedThroughWater",
    "navigation.speedOverGround",
    "navigation.headingTrue",
    "environment.water.temperature",
];

/// The one or two values the Default dashboard shows: the best of those the boat sends
/// (`paths`), one depth and one wind at most; speed over ground while it sends none of them.
pub fn default_values(paths: &[String]) -> Vec<&'static str> {
    let family = |p: &str| {
        if p.contains(".depth.") {
            "depth".to_string()
        } else if p.contains(".wind.") {
            "wind".to_string()
        } else {
            p.to_string()
        }
    };
    let mut out: Vec<&'static str> = Vec::new();
    let mut families: Vec<String> = Vec::new();
    for p in DEFAULT_VALUES {
        if out.len() < 2 && paths.iter().any(|s| s == p) && !families.contains(&family(p)) {
            families.push(family(p));
            out.push(p);
        }
    }
    if out.is_empty() {
        out.push("navigation.speedOverGround");
    }
    out
}

/// The Default dashboard for a cols x rows grid (docs/10 §10.12): the chart, one or two values
/// the boat sends (`paths`, ordered by the core, with `names` and `shorts` from it), and the
/// Getting started tile. Wide: the chart on the left, the values and Getting started down the
/// right. Narrow (a phone upright): the chart on top, the rest below.
pub fn make_default(
    cols: i64,
    rows: i64,
    paths: &[String],
    names: &Value,
    shorts: &Value,
) -> Value {
    let values = default_values(paths);
    let chart = kind("chart", App::Desktop);
    let welcome = kind("welcome", App::Desktop);
    let mut tiles: Vec<Value> = Vec::new();
    let mut add = |type_: &str, x: i64, y: i64, w: i64, h: i64, extra: Value| {
        let mut t = json!({ "id": format!("t{}", tiles.len() + 1), "type": type_, "x": x, "y": y, "w": w, "h": h });
        if let (Some(t), Value::Object(extra)) = (t.as_object_mut(), extra) {
            t.extend(extra);
        }
        tiles.push(t);
    };
    let number = |p: &str| {
        let named = |m: &Value| m.get(p).and_then(Value::as_str).map(str::to_string);
        json!({
            "path": p,
            "name": named(names).unwrap_or_else(|| name_from_path(p)),
            "short": named(shorts).unwrap_or_else(|| usual_short(p).to_string()),
        })
    };
    let no_wind = || json!({ "wind": false });
    let col_w = welcome.min.0.max((cols as f64 * 0.32).round() as i64);
    if cols - col_w >= chart.min.0 && rows >= chart.min.1 {
        add("chart", 0, 0, cols - col_w, rows, no_wind());
        // The values a quarter of the height each, 2 to 4 cells; Getting started in the rest.
        let num_h = (rows / 4).clamp(2, 4);
        let count = (values.len() as i64)
            .min((rows - welcome.min.1) / num_h)
            .max(0);
        for (i, p) in (0..count).zip(values.iter()) {
            add("number", cols - col_w, i * num_h, col_w, num_h, number(p));
        }
        if rows - count * num_h >= welcome.min.1 {
            add(
                "welcome",
                cols - col_w,
                count * num_h,
                col_w,
                rows - count * num_h,
                json!({}),
            );
        }
    } else {
        // Narrow: the chart on top, a row of the values, Getting started at the bottom.
        let num_h = 2;
        let welcome_h = if rows >= chart.min.1 + num_h + welcome.min.1 && cols >= welcome.min.0 {
            welcome.min.1.max((rows as f64 * 0.3).floor() as i64)
        } else {
            0
        };
        let mut chart_h = rows - num_h - welcome_h;
        if chart_h >= chart.min.1 && cols >= chart.min.0 {
            add("chart", 0, 0, cols, chart_h, no_wind());
        } else {
            chart_h = 0;
        }
        let across = (values.len() as i64).min((cols / 2).max(1));
        let w = cols / across.max(1);
        if chart_h + num_h <= rows {
            for (c, p) in (0..across).zip(values.iter()) {
                let cw = if c == across - 1 { cols - c * w } else { w };
                add("number", c * w, chart_h, cw, num_h, number(p));
            }
        }
        if welcome_h > 0 {
            add("welcome", 0, rows - welcome_h, cols, welcome_h, json!({}));
        }
    }
    json!({ "id": "default", "name": "Default", "made": true,
            "layouts": [{ "cols": cols, "rows": rows, "tiles": tiles }] })
}

/// The second dashboard a new install has (made on a 26 x 16 grid and exported): at anchor,
/// the anchor alarm with its chart, the wind's direction, depth, the tide, the sun and a
/// timeline.
pub fn anchoring() -> Value {
    json!({
        "id": "anchoring", "name": "Anchoring",
        "style": { "background": "tiles", "labels": "full", "layout": "far", "size": "fill" },
        "layouts": [{ "cols": 26, "rows": 16, "tiles": [
            { "id": "t1", "type": "anchor", "x": 0, "y": 0, "w": 12, "h": 10, "chart": true, "label": "" },
            { "id": "t2", "type": "direction", "x": 12, "y": 0, "w": 6, "h": 8, "label": "Wind from",
              "name": "Wind from (magnetic)", "path": "environment.wind.directionMagnetic", "shape": "rose",
              "short": "TWD M", "also": "" },
            { "id": "t3", "type": "chart", "x": 18, "y": 0, "w": 8, "h": 10, "follow_buttons": false,
              "layers": { "ais": true, "currents": false, "tides": true, "wind": false }, "layers_button": false,
              "route": false, "route_bar": false, "speed": false, "timeline_button": false, "zoom_buttons": false,
              "wind": false, "wind_button": false },
            { "id": "t4", "type": "tide", "x": 0, "y": 10, "w": 15, "h": 4, "shape": "curve", "label": "" },
            { "id": "t5", "type": "number", "x": 12, "y": 8, "w": 6, "h": 2, "label": "", "name": "Depth",
              "path": "environment.depth.belowTransducer", "short": "DBT" },
            { "id": "t6", "type": "timeline", "x": 0, "y": 14, "w": 26, "h": 2 },
            { "id": "t7", "type": "sun", "x": 15, "y": 10, "w": 11, "h": 4, "shape": "nautical", "zone": "boat", "label": "" }
        ] }]
    })
}

/// A needle's scale before it's set up, in SI units: what suits the value's kind, with the
/// usual bands for a battery's voltage and an engine's red line; widened for a value `now`
/// already beyond it. {lo, hi, bands: [{c, lo, hi}]}.
pub fn gauge_start(path: &str, kind: &str, now: f64) -> Value {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    let kn = units::MS_PER_KNOT;
    let band = |c: &str, lo: f64, hi: f64| json!({ "c": c, "lo": lo, "hi": hi });
    let (lo, mut hi, bands) = match kind {
        "speed" => (
            0.0,
            if path.starts_with("environment.wind.") {
                40.0
            } else {
                10.0
            } * kn,
            vec![],
        ),
        "depth" => (0.0, 30.0, vec![]),
        "distance" => (0.0, 18520.0, vec![]),
        "temperature" => (273.15, 373.15, vec![]),
        // A 24 V bank, or a 12 V one.
        "voltage" if now.is_finite() && now > 18.0 => (
            20.0,
            30.0,
            vec![
                band("red", 20.0, 23.6),
                band("yellow", 23.6, 24.4),
                band("green", 24.4, 29.2),
            ],
        ),
        "voltage" => (
            10.0,
            15.0,
            vec![
                band("red", 10.0, 11.8),
                band("yellow", 11.8, 12.2),
                band("green", 12.2, 14.6),
            ],
        ),
        "current" => (-50.0, 50.0, vec![]),
        "percent" => (0.0, 1.0, vec![]),
        "pressure" => (0.0, 6e5, vec![]),
        "air_pressure" => (96000.0, 105000.0, vec![]),
        "rpm" => (
            0.0,
            4000.0 / 60.0,
            vec![band("red", 3600.0 / 60.0, 4000.0 / 60.0)],
        ),
        "flow" => (0.0, 30.0 / 3.6e6, vec![]),
        "power" => (0.0, 1000.0, vec![]),
        "angle" if path.contains("wind.angle") => (-PI, PI, vec![]),
        // The turn for the route point: port red, starboard green, as the boat's lights.
        "angle" if path.ends_with("nextPoint.angle") => (
            -FRAC_PI_2,
            FRAC_PI_2,
            vec![band("red", -FRAC_PI_2, 0.0), band("green", 0.0, FRAC_PI_2)],
        ),
        "angle" => (-FRAC_PI_4, FRAC_PI_4, vec![]),
        _ => (0.0, 100.0, vec![]),
    };
    if now.is_finite() && now > hi {
        hi = now * 1.25;
    }
    json!({ "lo": lo, "hi": hi, "bands": bands })
}

// ---- The calls from the apps ----

fn str_of<'a>(args: &'a Value, k: &str) -> &'a str {
    args.get(k).and_then(Value::as_str).unwrap_or("")
}

fn int_of(args: &Value, k: &str) -> Option<i64> {
    args.get(k)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v.round() as i64)
}

fn list_of<'a>(args: &'a Value, k: &str) -> &'a [Value] {
    args.get(k)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn strings_of(args: &Value, k: &str) -> Vec<String> {
    list_of(args, k)
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn cells_json(c: Cells) -> Value {
    json!({ "x": c.x, "y": c.y, "w": c.w, "h": c.h })
}

fn pair(p: (i64, i64)) -> Value {
    json!([p.0, p.1])
}

/// Operation `op` with `args` (a JSON object): its answer, or null for an unknown operation or
/// arguments missing, logged, as a misspelled name in a shell is found no other way. The
/// operations, by name, are the functions above.
pub fn call(op: &str, args: &Value) -> Value {
    call_or_none(op, args).unwrap_or_else(|| {
        log::warn!("dash_call: \"{op}\" is no operation, or lacks an argument it needs");
        Value::Null
    })
}

fn call_or_none(op: &str, a: &Value) -> Option<Value> {
    let app = App::of(a);
    let path = str_of(a, "path");
    let grid = || Some((int_of(a, "cols")?, int_of(a, "rows")?));
    Some(match op {
        "kind" => {
            let k = kind(str_of(a, "type"), app);
            json!({ "min": pair(k.min), "size": pair(k.size), "title": k.title })
        }
        "titles" => Value::Object(
            KINDS
                .iter()
                .map(|(t, _)| (t.to_string(), kind(t, app).title.into()))
                .collect(),
        ),
        "size_for" => pair(size_for(str_of(a, "type"), str_of(a, "shape"), app)),
        "direction_shape" => direction_shape(path).into(),
        "direction_also" => direction_also(path).into(),
        "group_of" => group_of(path).into(),
        "groups" => json!(GROUPS),
        "suggest_limit" => suggest_limit(path).map_or(
            Value::Null,
            |(side, level)| json!({ "side": side, "level": level }),
        ),
        "name_from_path" => name_from_path(path).into(),
        "usual_short" => usual_short(path).into(),
        "free" => {
            let (cols, rows) = grid()?;
            let r = Cells {
                x: int_of(a, "x")?,
                y: int_of(a, "y")?,
                w: int_of(a, "w")?,
                h: int_of(a, "h")?,
            };
            free(list_of(a, "tiles"), cols, rows, r, str_of(a, "ignore")).into()
        }
        "find_place" => {
            let (cols, rows) = grid()?;
            let at = find_place(
                list_of(a, "tiles"),
                cols,
                rows,
                int_of(a, "w")?,
                int_of(a, "h")?,
                str_of(a, "ignore"),
            );
            at.map_or(Value::Null, |(x, y)| json!({ "x": x, "y": y }))
        }
        "biggest_free" => {
            let (cols, rows) = grid()?;
            biggest_free(list_of(a, "tiles"), cols, rows).map_or(Value::Null, cells_json)
        }
        "new_tile" => {
            let (cols, rows) = grid()?;
            let screen = (
                int_of(a, "screen_cols").unwrap_or(cols),
                int_of(a, "screen_rows").unwrap_or(rows),
            );
            let at = (int_of(a, "x").unwrap_or(-1), int_of(a, "y").unwrap_or(-1));
            let c = new_tile(
                list_of(a, "tiles"),
                cols,
                rows,
                screen,
                str_of(a, "type"),
                str_of(a, "shape"),
                at,
                app,
            );
            c.map_or(Value::Null, cells_json)
        }
        "place_of" => {
            let (cols, rows) = grid()?;
            place_of(Cells::of(a.get("tile")?)?, cols, rows).into()
        }
        "layout_of" => layout_of(a.get("dash")?),
        "with_tiles" => {
            let (cols, rows) = grid()?;
            with_tiles(a.get("dash")?, cols, rows, list_of(a, "tiles"))
        }
        "new_tile_id" => new_tile_id(list_of(a, "tiles")).into(),
        "new_dash_id" => new_dash_id(list_of(a, "dashes")).into(),
        "moved" => Value::Array(moved(
            list_of(a, "dashes"),
            str_of(a, "id"),
            int_of(a, "by")?,
        )),
        "free_name" => free_name(str_of(a, "name"), &strings_of(a, "taken")).into(),
        "with_imported" => {
            let (list, added, skipped) =
                with_imported(list_of(a, "dashes"), list_of(a, "incoming"));
            json!({ "list": list, "added": added, "skipped": skipped })
        }
        "made_on" => made_on(a.get("dash")?),
        "most_dashboards" => MOST_DASHBOARDS.into(),
        "make_default" => {
            let (cols, rows) = grid()?;
            let none = Value::Null;
            make_default(
                cols,
                rows,
                &strings_of(a, "paths"),
                a.get("names").unwrap_or(&none),
                a.get("shorts").unwrap_or(&none),
            )
        }
        "anchoring" => anchoring(),
        "gauge_start" => {
            let now = a.get("now").and_then(Value::as_f64).unwrap_or(f64::NAN);
            gauge_start(path, str_of(a, "kind"), now)
        }
        _ => return None,
    })
}

/// [`call`] with JSON text, as the bridges pass it: the answer as `{"r": answer}` (so a bare
/// number or null is still a JSON object for the apps' parsers).
pub fn call_json(op: &str, args: &str) -> String {
    let args: Value = serde_json::from_str(args).unwrap_or(Value::Null);
    json!({ "r": call(op, &args) }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    fn tiles_of(d: &Value) -> Vec<Value> {
        d["layouts"][0]["tiles"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn types(t: &[Value]) -> Vec<&str> {
        t.iter().map(|x| x["type"].as_str().unwrap_or("")).collect()
    }

    // The chart, one or two useful values the boat sends, Getting started.
    #[test]
    fn default_is_a_chart_two_values_and_getting_started() {
        let sent = paths(&[
            "navigation.speedOverGround",
            "navigation.headingTrue",
            "environment.depth.belowTransducer",
            "environment.depth.belowKeel",
            "environment.wind.speedApparent",
            "navigation.gnss.satellites",
        ]);
        let t = tiles_of(&make_default(20, 12, &sent, &Value::Null, &Value::Null));
        assert_eq!(t[0]["type"], "chart");
        assert_eq!(
            (t[0]["x"].clone(), t[0]["y"].clone(), t[0]["h"].clone()),
            (json!(0), json!(0), json!(12))
        );
        let numbers: Vec<&Value> = t.iter().filter(|x| x["type"] == "number").collect();
        // Depth and wind first (one of each), not speed: the chart shows it.
        let shown: Vec<&Value> = numbers.iter().map(|n| &n["path"]).collect();
        assert_eq!(
            shown,
            [
                &json!("environment.depth.belowTransducer"),
                &json!("environment.wind.speedApparent")
            ]
        );
        let welcome: Vec<&Value> = t.iter().filter(|x| x["type"] == "welcome").collect();
        assert_eq!(welcome.len(), 1);
        let wy = welcome[0]["y"].as_i64().unwrap_or(0);
        assert_eq!(wy + welcome[0]["h"].as_i64().unwrap_or(0), 12);
        assert!(numbers.iter().all(|n| n["x"] == t[0]["w"]
            && n["y"].as_i64().unwrap_or(0) + n["h"].as_i64().unwrap_or(0) <= wy));
        // Nothing useful sent yet: speed over ground, which comes with the GPS.
        let none = tiles_of(&make_default(20, 12, &[], &Value::Null, &Value::Null));
        assert_eq!(none[1]["path"], "navigation.speedOverGround");
        assert_eq!(none[1]["name"], "Speed over ground");
        assert_eq!(none[1]["short"], "SOG");
        // The Pi's 7in screen (13 x 9) has room for all three too.
        let pi = tiles_of(&make_default(13, 9, &sent, &Value::Null, &Value::Null));
        assert_eq!(types(&pi), ["chart", "number", "number", "welcome"]);
        // The core's names when it has them.
        let named = make_default(
            15,
            8,
            &paths(&["environment.depth.belowTransducer"]),
            &json!({ "environment.depth.belowTransducer": "Named by the core" }),
            &Value::Null,
        );
        assert_eq!(tiles_of(&named)[1]["name"], "Named by the core");
        assert_eq!(anchoring()["name"], "Anchoring");
    }

    #[test]
    fn default_on_a_narrow_screen_puts_the_chart_on_top() {
        let t = tiles_of(&make_default(7, 15, &[], &Value::Null, &Value::Null));
        assert_eq!(t[0]["type"], "chart");
        assert_eq!(
            (t[0]["x"].clone(), t[0]["y"].clone(), t[0]["w"].clone()),
            (json!(0), json!(0), json!(7))
        );
        let chart_h = t[0]["h"].as_i64().unwrap_or(0);
        assert!(
            t.iter()
                .filter(|x| x["type"] == "number")
                .all(|n| n["y"].as_i64().unwrap_or(0) >= chart_h)
        );
        assert_eq!(types(&t), ["chart", "number", "welcome"]);
    }

    #[test]
    fn the_latest_arrangement_is_shown() {
        let d = json!({ "layouts": [{ "cols": 50, "rows": 27, "tiles": [] }, { "cols": 26, "rows": 16, "tiles": [] }] });
        assert_eq!(layout_of(&d)["cols"], 26);
        assert_eq!(layout_of(&json!({ "layouts": [] })), Value::Null);
        assert_eq!(layout_of(&Value::Null), Value::Null);
    }

    #[test]
    fn dashboards_moved_imported_and_described() {
        let (a, b, c) = (
            json!({ "id": "d1", "name": "Sailing" }),
            json!({ "id": "d2", "name": "Motoring" }),
            json!({ "id": "d3", "name": "Anchor" }),
        );
        let list = [a.clone(), b.clone(), c];
        let ids = |l: &[Value]| {
            l.iter()
                .map(|d| d["id"].as_str().unwrap_or("").to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&moved(&list, "d3", -1)), ["d1", "d3", "d2"]);
        assert_eq!(ids(&moved(&list, "d1", -1)), ["d1", "d2", "d3"]);
        assert_eq!(ids(&moved(&list, "d1", 1)), ["d2", "d1", "d3"]);
        assert_eq!(ids(&moved(&list, "dx", 1)), ["d1", "d2", "d3"]);
        // Imported: new ids, names made unique.
        let file = [
            json!({ "id": "d1", "name": "Sailing", "made": true }),
            json!({ "id": "d9", "name": "Night", "hidden": true }),
        ];
        let (l, added, skipped) = with_imported(&[a, b], &file);
        assert_eq!(ids(&l), ["d1", "d2", "d3", "d4"]);
        let names: Vec<&Value> = l.iter().map(|d| &d["name"]).collect();
        assert_eq!(
            names,
            [
                &json!("Sailing"),
                &json!("Motoring"),
                &json!("Sailing (2)"),
                &json!("Night")
            ]
        );
        assert!(l[3].get("hidden").is_none() && l[2].get("made").is_none());
        assert_eq!((added, skipped), (2, 0));
        let long = "x".repeat(40);
        assert_eq!(
            free_name(&long, std::slice::from_ref(&long))
                .chars()
                .count(),
            40
        );
        // No room past 20.
        let full: Vec<Value> = (1..=19)
            .map(|i| json!({ "id": format!("d{i}"), "name": format!("D{i}") }))
            .collect();
        let (l2, added2, skipped2) = with_imported(&full, &file);
        assert_eq!((l2.len(), added2, skipped2), (20, 1, 1));
        // Made on a 50 x 29 grid: about a 23 inch screen.
        let m = made_on(&json!({ "layouts": [{ "cols": 50, "rows": 29, "tiles": [{}, {}] }] }));
        assert_eq!(
            m,
            json!({ "cols": 50, "rows": 29, "inches": 23, "tiles": 2 })
        );
        assert_eq!(made_on(&json!({ "layouts": [] })), Value::Null);
    }

    #[test]
    fn tiles_in_cut_or_past_the_edge() {
        let t = Cells {
            x: 10,
            y: 2,
            w: 4,
            h: 3,
        };
        assert_eq!(place_of(t, 20, 10), "in");
        assert_eq!(place_of(t, 12, 10), "cut");
        assert_eq!(place_of(t, 14, 4), "cut");
        assert_eq!(place_of(t, 10, 10), "out");
        assert_eq!(place_of(t, 20, 2), "out");
    }

    #[test]
    fn with_tiles_keeps_one_arrangement_reaching_every_tile() {
        let d = json!({ "id": "d1", "name": "A", "layouts": [{ "cols": 50, "rows": 27, "tiles": [] }, { "cols": 26, "rows": 16, "tiles": [] }] });
        // Saved on a small screen with a tile past its edge: the grid reaches it, so it's kept.
        let d = with_tiles(
            &d,
            15,
            8,
            &[json!({ "id": "t1", "type": "number", "x": 20, "y": 3, "w": 3, "h": 2, "mine": 1 })],
        );
        assert_eq!(d["layouts"].as_array().map(Vec::len), Some(1));
        assert_eq!(
            (
                d["layouts"][0]["cols"].clone(),
                d["layouts"][0]["rows"].clone()
            ),
            (json!(23), json!(8))
        );
        assert_eq!(d["layouts"][0]["tiles"][0]["mine"], 1);
        let d = with_tiles(&d, 30, 20, &[]);
        assert_eq!(
            (
                d["layouts"][0]["cols"].clone(),
                d["layouts"][0]["rows"].clone()
            ),
            (json!(30), json!(20))
        );
    }

    #[test]
    fn names_for_values_not_sent() {
        assert_eq!(
            name_from_path("environment.depth.belowKeel"),
            "Depth below keel"
        );
        assert_eq!(
            name_from_path("tanks.fuel.0.currentLevel"),
            "Fuel current level"
        );
        assert_eq!(name_from_path("navigation.headingTrue"), "Heading");
        assert_eq!(name_from_path(""), "");
        assert_eq!(usual_short("navigation.headingMagnetic"), "HDG M");
    }

    #[test]
    fn limits_suggested_from_what_the_value_is() {
        assert_eq!(
            suggest_limit("tanks.fuel.0.currentLevel"),
            Some(("below", 25))
        );
        assert_eq!(
            suggest_limit("tanks.blackWater.0.currentLevel"),
            Some(("above", 80))
        );
        assert_eq!(
            suggest_limit("electrical.batteries.house.capacity.stateOfCharge"),
            Some(("below", 50))
        );
        assert_eq!(
            suggest_limit("propulsion.main.engineLoad"),
            Some(("above", 90))
        );
        assert_eq!(suggest_limit("environment.outside.relativeHumidity"), None);
    }

    #[test]
    fn sizes_and_looks() {
        assert_eq!(size_for("wind", "dial", App::Desktop), (4, 4));
        assert_eq!(size_for("wind", "strip", App::Desktop), (8, 3));
        assert_eq!(size_for("direction", "tape", App::Android), (8, 3));
        assert_eq!(size_for("tide", "curve", App::Desktop), (6, 4));
        assert_eq!(size_for("number", "", App::Desktop), (3, 2));
        assert_eq!(kind("timeline", App::Desktop).min, (6, 2));
        assert_eq!(kind("timeline", App::Android).min, (4, 2));
        assert_eq!(kind("nothing", App::Desktop).min, (1, 1));
        assert_eq!(direction_shape("navigation.headingMagnetic"), "card");
        assert_eq!(direction_shape("environment.wind.directionTrue"), "rose");
        assert_eq!(
            direction_also("navigation.headingTrue"),
            "navigation.courseOverGroundTrue"
        );
        assert_eq!(direction_also("environment.current.setTrue"), "");
        assert_eq!(group_of("environment.rpi.cpu.temperature"), "This plotter");
        assert_eq!(group_of("environment.current.drift"), "Water");
    }

    #[test]
    fn free_and_find_place() {
        let tiles = [json!({ "id": "a", "x": 0, "y": 0, "w": 3, "h": 2 })];
        assert!(!free(
            &tiles,
            10,
            5,
            Cells {
                x: 2,
                y: 1,
                w: 3,
                h: 2
            },
            ""
        ));
        assert!(free(
            &tiles,
            10,
            5,
            Cells {
                x: 2,
                y: 1,
                w: 3,
                h: 2
            },
            "a"
        ));
        assert!(!free(
            &tiles,
            10,
            5,
            Cells {
                x: 8,
                y: 0,
                w: 3,
                h: 2
            },
            ""
        ));
        assert_eq!(find_place(&tiles, 10, 5, 3, 2, ""), Some((3, 0)));
        assert_eq!(find_place(&tiles, 3, 2, 1, 1, ""), None);
        assert_eq!(
            new_tile_id(&[json!({ "id": "t1" }), json!({ "id": "t3" })]),
            "t2"
        );
        // Under a 3 x 2 tile on a 6 x 4 grid: the rest of the top two rows is 3 x 2, the bottom
        // two rows 6 x 2, the biggest.
        assert_eq!(
            biggest_free(&tiles, 6, 4),
            Some(Cells {
                x: 0,
                y: 2,
                w: 6,
                h: 2
            })
        );
        assert_eq!(
            biggest_free(&[json!({ "x": 0, "y": 0, "w": 2, "h": 2 })], 2, 2),
            None
        );
    }

    // Shrunk each way down to its least, which is always tried.
    #[test]
    fn a_new_tile_where_tapped_tries_down_to_its_least() {
        // An anchor tile (5 x 5, least 4 x 4) in a 4 x 4 gap: Android's way gets there.
        let tiles = [json!({ "id": "a", "x": 4, "y": 0, "w": 4, "h": 8 })];
        let c = new_tile(&tiles, 8, 8, (8, 8), "anchor", "", (0, 0), App::Desktop);
        assert_eq!(
            c,
            Some(Cells {
                x: 0,
                y: 0,
                w: 4,
                h: 4
            })
        );
        // A tile tapped near the right: a corner of it there.
        let c = new_tile(&[], 10, 10, (10, 10), "number", "", (9, 0), App::Desktop);
        assert_eq!(
            c,
            Some(Cells {
                x: 7,
                y: 0,
                w: 3,
                h: 2
            })
        );
        // No room at all.
        assert_eq!(
            new_tile(&[], 3, 8, (3, 8), "anchor", "", (0, 0), App::Desktop),
            None
        );
    }

    // From Add, on the screen first, at the look's size.
    #[test]
    fn a_new_tile_from_add_goes_on_the_screen_first() {
        // A 20 x 10 dashboard on a 10 x 10 screen, full on the screen but for a 4 x 3 corner.
        let tiles = [
            json!({ "id": "a", "x": 0, "y": 0, "w": 10, "h": 7 }),
            json!({ "id": "b", "x": 0, "y": 7, "w": 6, "h": 3 }),
        ];
        let c = new_tile(
            &tiles,
            20,
            10,
            (10, 10),
            "wind",
            "strip",
            (-1, -1),
            App::Desktop,
        );
        // The wind strip (8 x 3) fits past the edge at its size, but the screen comes first: as big
        // as fits there (sizes 8 x 3, 7 x 2 ... 4 x 2).
        assert_eq!(
            c,
            Some(Cells {
                x: 6,
                y: 7,
                w: 4,
                h: 2
            })
        );
        // Nothing fits on the screen: past it, at the look's size.
        let full = [json!({ "id": "a", "x": 0, "y": 0, "w": 10, "h": 10 })];
        let c = new_tile(
            &full,
            20,
            10,
            (10, 10),
            "wind",
            "strip",
            (-1, -1),
            App::Desktop,
        );
        assert_eq!(
            c,
            Some(Cells {
                x: 10,
                y: 0,
                w: 8,
                h: 3
            })
        );
    }

    #[test]
    fn gauge_scales_to_start_with() {
        let g = gauge_start("electrical.batteries.house.voltage", "voltage", 25.1);
        assert_eq!(
            (g["lo"].clone(), g["hi"].clone()),
            (json!(20.0), json!(30.0))
        );
        assert_eq!(gauge_start("x", "voltage", 12.6)["bands"][0]["hi"], 11.8);
        assert_eq!(gauge_start("x", "depth", 50.0)["hi"], 62.5);
        assert_eq!(
            gauge_start(
                "navigation.courseGreatCircle.nextPoint.angle",
                "angle",
                f64::NAN
            )["bands"][1]["c"],
            "green"
        );
    }

    #[test]
    fn calls_by_name() {
        assert_eq!(
            call_json("kind", r#"{"type":"chart"}"#),
            r#"{"r":{"min":[6,4],"size":[8,6],"title":"Chart"}}"#
        );
        assert_eq!(
            call_json(
                "free",
                r#"{"tiles":[],"cols":4,"rows":4,"x":0,"y":0,"w":2,"h":2}"#
            ),
            r#"{"r":true}"#
        );
        assert_eq!(
            call_json(
                "find_place",
                r#"{"tiles":[],"cols":1,"rows":1,"w":2,"h":2}"#
            ),
            r#"{"r":null}"#
        );
        // Missing or bad arguments, an unknown call, text that isn't JSON: null, no panic.
        assert_eq!(call_json("free", "{}"), r#"{"r":null}"#);
        assert_eq!(call_json("nothing", "{}"), r#"{"r":null}"#);
        assert_eq!(call_json("moved", "not json"), r#"{"r":null}"#);
        assert_eq!(call("titles", &json!({}))["anchor"], "Anchor alarm");
    }
}
