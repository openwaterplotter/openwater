//! What the map shows from which zoom (FR-CHT-002): one table for every chart, instead of each
//! chart's own display limits (SCAMIN), which put the same kind of thing up to five zoom levels
//! apart from one place to the next.
//!
//! Two halves. Compiling a chart set works out, for each buoy, light, danger and depth number, from
//! which zoom it has **room** among the more important ones around it (rooms.rs, depth_numbers.rs):
//! the tiles carry that as "room". The map then shows it by the table ([`Kind::shown`]), a style filter: another
//! table is another style, as long as it stays within what the tiles hold ([`Show::in_tiles`]).

use serde_json::{Value, json};

use crate::portrayal::Layer;
use crate::tile::{Item, Shape, Value as Prop};

/// What the table has a row for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    DepthNumbers,
    DepthLines,
    /// Lights seen from [`FAR_NM`] or more.
    FarLights,
    /// Buoys, beacons and all other lights.
    Marks,
    /// Rocks, wrecks and obstructions.
    Dangers,
    /// Rocks in the shallows along a shore ([`SHORE_M`]): zoomed out they'd trace every coastline
    /// with asterisks, and the shore band already says "don't go here".
    ShoreRocks,
    /// Bridges, overhead cables and pipes.
    Overhead,
    /// Traffic lanes and their zones.
    Lanes,
    /// Anchorages, cables, restricted areas: their limits and symbols.
    Limits,
    /// Clearances under bridges and power lines.
    Clearances,
    /// Piers, breakwaters, floating docks.
    Structures,
    /// Piles, dolphins and mooring buoys.
    Piles,
}

/// One row: from which zoom, and how crowded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Show {
    /// None before this zoom.
    pub from: f64,
    /// All of them from this zoom, however crowded.
    pub all: f64,
    /// Between the two, a thing shows once it's this many pixels from the more important ones
    /// around it; an area's limit ([`Kind::Limits`]) once the area is this many pixels across.
    /// 0: no such rule for the kind. Buoys, beacons and lights: far out ([`aids_apart`]).
    pub apart: f64,
}

impl Kind {
    #[cfg(test)]
    pub const ALL: [Kind; 12] = [
        Kind::DepthNumbers,
        Kind::DepthLines,
        Kind::FarLights,
        Kind::Marks,
        Kind::Dangers,
        Kind::ShoreRocks,
        Kind::Overhead,
        Kind::Lanes,
        Kind::Limits,
        Kind::Clearances,
        Kind::Structures,
        Kind::Piles,
    ];

    /// The table.
    pub const fn show(self) -> Show {
        let (from, all, apart) = match self {
            Kind::DepthNumbers => (8.0, 15.0, 36.0),
            Kind::DepthLines => (9.0, 14.0, LINES_APART),
            Kind::FarLights => (7.0, 10.0, AIDS_APART),
            Kind::Marks => (9.0, 14.0, AIDS_APART),
            Kind::Dangers => (10.0, 14.0, DANGERS_APART),
            Kind::ShoreRocks => (13.0, 15.0, DANGERS_APART),
            Kind::Overhead => (9.0, 9.0, 0.0),
            Kind::Lanes => (9.0, 9.0, 0.0),
            Kind::Limits => (10.0, 16.0, LIMIT_SIZE),
            Kind::Clearances => (12.0, 12.0, 0.0),
            Kind::Structures => (9.0, 9.0, 0.0),
            Kind::Piles => (13.0, 13.0, 0.0),
        };
        Show { from, all, apart }
    }
}

/// Aids to navigation find room among each other, whichever row they're in; dangers likewise.
/// This is the aids' distance zoomed out, where they'd cover the coast ([`aids_apart`]).
pub const AIDS_APART: f64 = 28.0;
pub const DANGERS_APART: f64 = 28.0;

/// The aids' distance zoomed in: about as wide as a buoy's symbol, so where a sailor follows
/// a channel its marks show until they'd touch (issue #109).
const AIDS_CLOSE: f64 = 16.0;
/// The zooms between which the distance shrinks from the one to the other: about where the map
/// goes from a stretch of coast to one harbor.
const AIDS_CLOSER: (f64, f64) = (11.0, 13.0);

/// Lights this many pixels apart have room for their descriptions ("Fl G 4s") beside them, however
/// close the marks themselves may be.
pub const WORDS_APART: f64 = 28.0;

/// How many pixels apart aids to navigation have room, at a zoom.
pub fn aids_apart(zoom: f64) -> f64 {
    let (from, to) = AIDS_CLOSER;
    AIDS_APART + (AIDS_CLOSE - AIDS_APART) * ((zoom - from) / (to - from)).clamp(0.0, 1.0)
}

/// Depth contours stay this many pixels from each other and the shore.
pub const LINES_APART: f64 = 6.0;

/// How many pixels across an area is when its limit and symbol show: smaller, they'd cover it.
pub const LIMIT_SIZE: f64 = 90.0;

/// How many zoom levels before a kind's first the tiles have it already, and how many before a
/// thing has room: for a setting that shows more (#59) without compiling again. Each level is up
/// to four times as many things in the tiles.
const SOONER: f64 = 1.0;
const CLOSER: f64 = 1.0;

/// A light seen from this many nautical miles is worth showing on its own, far out.
pub const FAR_NM: f64 = 10.0;

/// A rock in water shallower than this (its depth area's, metres) is one along the shore.
pub const SHORE_M: f64 = 2.0;

impl Show {
    /// The zoom from which a thing that has room from `room` is shown.
    pub fn zoom(&self, room: f64) -> f64 {
        self.from.max(room).min(self.all)
    }

    /// The first zoom whose tiles have it.
    pub fn in_tiles(&self, room: f64) -> u8 {
        let z = (self.from - SOONER).max(room.min(self.all) - CLOSER);
        z.floor().clamp(0.0, 30.0) as u8
    }
}

/// An item's row; None for what the table doesn't decide: the sea, the land and its coastline
/// are always shown, and names have rules of their own (cities.rs, repeated_names.rs).
pub fn kind_of(item: &Item) -> Option<Kind> {
    let has = |key: &str| item.properties.iter().any(|(k, _)| k == key);
    let text = |key: &str| {
        item.properties.iter().find_map(|(k, v)| match v {
            Prop::Text(t) if k == key => Some(t.as_str()),
            _ => None,
        })
    };
    let point = matches!(item.shape, Shape::Points(_));
    Some(match item.layer {
        Layer::Soundings => Kind::DepthNumbers,
        Layer::Contours => Kind::DepthLines,
        Layer::Marks | Layer::Lights if has("far") => Kind::FarLights,
        Layer::Marks | Layer::Lights => Kind::Marks,
        Layer::Dangers if on_shore(item) => Kind::ShoreRocks,
        Layer::Dangers => Kind::Dangers,
        // Pylons and piers.
        Layer::Overhead if point => Kind::Piles,
        Layer::Overhead => Kind::Overhead,
        Layer::OverheadLabels => Kind::Clearances,
        Layer::Structures if point => Kind::Piles,
        Layer::Structures => Kind::Structures,
        Layer::Areas | Layer::AreaLabels => match text("kind") {
            Some(
                "tss lane"
                | "separation zone"
                | "separation line"
                | "tss boundary"
                | "roundabout"
                | "inshore traffic zone"
                | "lane edge"
                | "precautionary",
            ) => Kind::Lanes,
            _ => Kind::Limits,
        },
        Layer::Under
        | Layer::DepthAreas
        | Layer::Land
        | Layer::Coastline
        | Layer::Streams
        | Layer::Names => {
            return None;
        }
    })
}

/// The zoom from which an item is shown, by the table as it comes.
pub fn shown_from(item: &Item) -> Option<f64> {
    let room = item.properties.iter().find_map(|(k, v)| match v {
        Prop::Number(z) if k == "room" => Some(*z),
        _ => None,
    });
    Some(kind_of(item)?.show().zoom(room.unwrap_or(0.0)))
}

/// A rock in the shallows along a shore ([`Kind::ShoreRocks`]).
fn on_shore(item: &Item) -> bool {
    let mut rock = false;
    let mut shallow = false;
    for (k, v) in &item.properties {
        match v {
            Prop::Text(t) if k == "kind" => rock = t == "rock",
            Prop::Number(d) if k == "area" => shallow = *d < SHORE_M,
            _ => {}
        }
    }
    rock && shallow
}

impl Kind {
    /// The style filter for a thing of this kind: is it shown at the map's zoom? (MapLibre takes
    /// the tile's whole zoom.)
    pub fn shown(self) -> Value {
        self.shown_with(json!(["coalesce", ["get", "room"], 0]))
    }

    /// From which zoom a light's description is shown: it has room from one of its own
    /// ([`WORDS_APART`]), also past the zoom where everything of its kind shows, as two printed
    /// over each other can't be read. A tap on the light says it before.
    pub fn words_shown(self) -> Value {
        let room = json!(["coalesce", ["get", "words"], ["get", "room"], 0]);
        json!([">=", ["zoom"], ["max", self.show().from, room]])
    }

    fn shown_with(self, room: Value) -> Value {
        let show = self.show();
        if show.apart <= 0.0 {
            return json!([">=", ["zoom"], show.from]);
        }
        json!([">=", ["zoom"], ["min", show.all, ["max", show.from, room]]])
    }

    /// [`Self::shown`], but from the start of the zoom level in which it gets its room: for a layer
    /// that leaves out what would overlap by itself, so a thing appears as soon as it fits instead
    /// of at the next whole zoom.
    pub fn shown_where_it_fits(self) -> Value {
        self.shown_with(json!(["floor", ["coalesce", ["get", "room"], 0]]))
    }

    /// [`Self::shown`], and not in the kind's first `later` zoom levels: for what's least of it.
    pub fn shown_later(self, later: f64) -> Value {
        json!([
            "all",
            [">=", ["zoom"], self.show().from + later],
            self.shown()
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aids_move_closer_together_zoomed_in() {
        let apart = [9.0, 11.0, 12.0, 13.0, 16.0].map(aids_apart);
        assert_eq!(apart, [28.0, 28.0, 22.0, 16.0, 16.0]);
        // Pixels are halved with each zoom level, so what had room keeps it.
        for z in [10.0, 11.0, 12.0, 12.5] {
            assert!(aids_apart(z + 0.5) <= aids_apart(z) * 0.5_f64.exp2());
        }
    }

    #[test]
    fn a_lights_words_wait_for_room_past_the_zoom_where_all_marks_show() {
        for k in [Kind::Marks, Kind::FarLights] {
            let show = k.show();
            let room = json!(["coalesce", ["get", "words"], ["get", "room"], 0]);
            assert_eq!(
                k.words_shown(),
                json!([">=", ["zoom"], ["max", show.from, room]])
            );
            assert!(k.shown().to_string().contains(&show.all.to_string()));
        }
    }

    #[test]
    fn the_tiles_hold_things_before_the_table_shows_them() {
        for k in Kind::ALL {
            for room in [0.0, 9.3, 20.0] {
                let s = k.show();
                assert!(f64::from(s.in_tiles(room)) <= s.zoom(room) - CLOSER);
            }
        }
    }
}
