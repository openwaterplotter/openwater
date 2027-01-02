//! One name for a place in several pieces. An island or a town that crosses the borders of
//! chart cells is a feature in each of them, and Martha's Vineyard would be written on the map
//! four times. Its largest piece has the name; the others get it once the place is larger than
//! the screen, when the first is likely out of view.
//!
//! And between charts over one another: a coarser chart's name stays until a finer one shows the
//! same name ([`finer_from`]).

use std::collections::HashMap;

use crate::portrayal::Layer;
use crate::tile::{Item, Shape, Value};
use crate::{Cell, Geometry, Pos, coverage};

/// Pieces of one name this close are one place, in degrees of latitude (about 2 km): a canal or
/// a chart's edge lies between them. Farther apart they're two places ("Long Island" in New York
/// and in Boston Harbor).
const SAME_PLACE_DEG: f64 = 0.02;

/// Two charts of different scales name one place this close, in degrees of latitude (about
/// 10 km): an overview chart has a town as a point, beside the finer chart's outline of it.
const ACROSS_SCALES_DEG: f64 = 0.1;

/// The other pieces are named once the place is this many pixels across: about a screen.
const SCREEN_PX: f64 = 1000.0;

/// A named piece of a town or of land in one cell.
#[derive(Debug, Clone)]
pub struct Piece {
    /// Its feature in the cell.
    source: usize,
    name: String,
    /// "town" or "land": Vashon is both an island and a town on it.
    pub kind: String,
    /// The cell's intended use and first zoom. Only charts alike in both lie side by side; of
    /// those over one another, each has the name, and the coarser gives way to the finer.
    chart: (u8, u8),
    /// The zoom its name shows from: its display limit, or the cell's first zoom if that's later.
    pub from: f64,
    /// For a listed city, the zoom it's worth showing from ([`crate::cities`]), not yet in `from`.
    pub city_from: Option<u8>,
    /// [west, south, east, north].
    around: [f64; 4],
    /// Where its name is written.
    pub at: Pos,
}

crate::pack::packed!(Piece {
    source,
    name,
    kind,
    chart,
    from,
    city_from,
    around,
    at,
});

impl Piece {
    /// Its cell's first zoom, once that's known.
    pub fn drawn_from(&mut self, first: u8) {
        self.chart.1 = first;
        self.from = self.from.max(f64::from(first));
    }
}

/// A piece and its cell.
type InCell<'a> = (usize, &'a Piece);

/// The towns' and land's names among a cell's `items`, `first` its first zoom.
pub fn pieces(cell: &Cell, items: &[Item], first: u8) -> Vec<Piece> {
    items
        .iter()
        .filter(|i| i.layer == Layer::Names)
        .filter_map(|i| {
            let kind = text(i, "kind").filter(|k| matches!(*k, "town" | "land"))?;
            let Shape::Points(points) = &i.shape else {
                return None;
            };
            let at = *points.first()?;
            let around = match &cell.features.get(i.source)?.geometry {
                Geometry::Area(rings) => coverage::bbox(std::slice::from_ref(rings)),
                _ => [at.lon, at.lat, at.lon, at.lat],
            };
            Some(Piece {
                source: i.source,
                name: text(i, "name")?.to_string(),
                kind: kind.to_string(),
                chart: (cell.id.intended_use, first),
                from: shown_from(i).map_or(f64::from(first), |z| z.max(f64::from(first))),
                city_from: crate::cities::worth_showing_from(i),
                around,
                at,
            })
        })
        .collect()
}

/// The zoom from which a finer chart shows the name `source` has in this chart (`mine`), given
/// that chart's pieces and which of them wait ([`later`]); None if it doesn't have it near there.
pub fn finer_from(mine: &Piece, finer: &[Piece], waiting: &HashMap<usize, f64>) -> Option<u8> {
    finer
        .iter()
        .filter(|p| {
            p.kind == mine.kind
                && close(&p.around, &mine.around, ACROSS_SCALES_DEG)
                && crate::cities::key(&p.name) == crate::cities::key(&mine.name)
        })
        .map(|p| {
            let wait = waiting.get(&p.source).map_or(0, |z| up(*z));
            up(p.from).max(wait)
        })
        .min()
}

/// The whole zoom from which something hidden below `zoom` is drawn (MapLibre compares with the
/// tile's zoom).
fn up(zoom: f64) -> u8 {
    zoom.ceil().clamp(0.0, 30.0) as u8
}

/// The piece that is the cell's feature `source`.
pub fn of(pieces: &[Piece], source: usize) -> Option<&Piece> {
    pieces.iter().find(|p| p.source == source)
}

/// For each cell, given all cells' pieces: the features whose name waits, and until which zoom.
/// `lost_from`: the zoom from which a cell's piece is hidden by a finer chart that doesn't have
/// the name; the others wait no longer than that, or the place would have no name meanwhile.
pub fn later<C: AsRef<[Piece]>>(
    cells: &[C],
    lost_from: &dyn Fn(usize, &Piece) -> Option<u8>,
) -> Vec<HashMap<usize, f64>> {
    let mut out = vec![HashMap::new(); cells.len()];
    let mut same: HashMap<_, Vec<InCell>> = HashMap::new();
    for (cell, pieces) in cells.iter().enumerate() {
        for p in pieces.as_ref() {
            same.entry((&p.name, &p.kind, p.chart))
                .or_default()
                .push((cell, p));
        }
    }
    for named in same.into_values() {
        for place in places(named) {
            if place.len() < 2 {
                continue;
            }
            // The first to show has the name; of those that show together, the largest.
            let main = place.iter().min_by(|(_, a), (_, b)| {
                let size = |p: &Piece| across(&p.around);
                a.from.total_cmp(&b.from).then(size(b).total_cmp(&size(a)))
            });
            let Some(&(main_cell, main)) = main else {
                continue;
            };
            let whole = place
                .iter()
                .fold(main.around, |b, (_, p)| joined(&b, &p.around));
            // MapLibre's world is 512 px wide at zoom 0.
            let fills = (SCREEN_PX * 360.0 / (512.0 * across(&whole).max(1e-6))).log2();
            let lost = lost_from(main_cell, main).map_or(f64::MAX, f64::from);
            let zoom = fills.min(lost);
            for (cell, p) in &place {
                if (*cell, p.source) != (main_cell, main.source)
                    && let Some(waiting) = out.get_mut(*cell)
                {
                    waiting.insert(p.source, zoom);
                }
            }
        }
    }
    out
}

/// The name shown later, if it's one of the cell's `waiting`; None if that's past its last zoom.
pub fn wait(mut item: Item, waiting: &HashMap<usize, f64>) -> Option<Item> {
    if item.layer != Layer::Names {
        return Some(item);
    }
    let Some(zoom) = waiting.get(&item.source) else {
        return Some(item);
    };
    let zoom = shown_from(&item).map_or(*zoom, |z| z.max(*zoom)).max(0.0);
    item.properties.retain(|(k, _)| k != "minz");
    item.properties
        .push(("minz".to_string(), Value::Number(zoom)));
    item.minzoom = item.minzoom.max(zoom.floor() as u8);
    (item.minzoom <= item.maxzoom).then_some(item)
}

/// Pieces of one name sorted into places: those near one another, and what is near those.
fn places(pieces: Vec<InCell>) -> Vec<Vec<InCell>> {
    let mut places: Vec<Vec<InCell>> = Vec::new();
    for piece in pieces {
        let (mut near, far): (Vec<_>, Vec<_>) = places.into_iter().partition(|place| {
            place
                .iter()
                .any(|(_, p)| close(&p.around, &piece.1.around, SAME_PLACE_DEG))
        });
        let mut place = vec![piece];
        place.extend(near.drain(..).flatten());
        places = far;
        places.push(place);
    }
    places
}

/// `b` with all a name in it is compared with: a finer chart's may be that far beside it.
pub fn reach(b: &[f64; 4]) -> [f64; 4] {
    // As far from the equator as the box gets, where a degree of longitude is shortest.
    let lat = b[1].abs().max(b[3].abs());
    let east = ACROSS_SCALES_DEG / shrink(&[0.0, lat, 0.0, lat]);
    [
        b[0] - east,
        b[1] - ACROSS_SCALES_DEG,
        b[2] + east,
        b[3] + ACROSS_SCALES_DEG,
    ]
}

/// Whether two boxes are within `north` degrees of latitude of each other.
fn close(a: &[f64; 4], b: &[f64; 4], north: f64) -> bool {
    let east = north / shrink(a);
    let wider = [a[0] - east, a[1] - north, a[2] + east, a[3] + north];
    coverage::boxes_meet(&wider, b)
}

fn joined(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// How far across a box is on the map, in degrees of longitude (rows are stretched by
/// 1 / cos(latitude)).
fn across(b: &[f64; 4]) -> f64 {
    (b[2] - b[0]).max((b[3] - b[1]) / shrink(b))
}

fn shrink(b: &[f64; 4]) -> f64 {
    ((b[1] + b[3]) / 2.0).to_radians().cos().max(0.05)
}

fn text<'a>(item: &'a Item, key: &str) -> Option<&'a str> {
    item.properties.iter().find_map(|(k, v)| match v {
        Value::Text(t) if k == key => Some(t.as_str()),
        _ => None,
    })
}

fn shown_from(item: &Item) -> Option<f64> {
    item.properties.iter().find_map(|(k, v)| match v {
        Value::Number(z) if k == "minz" => Some(*z),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(name: &str, intended_use: u8, around: [f64; 4]) -> Piece {
        Piece {
            source: 7,
            name: name.to_string(),
            kind: "land".to_string(),
            chart: (intended_use, 11),
            from: 11.0,
            city_from: None,
            around,
            at: Pos {
                lon: around[0],
                lat: around[1],
            },
        }
    }

    #[test]
    fn a_name_stays_until_a_finer_chart_shows_the_same() {
        let coarse = piece("Saint Marks", 3, [0.0, 0.0, 0.0, 0.0]);
        let mut near = piece("St. Marks", 4, [0.05, 0.0, 0.1, 0.1]);
        near.from = 12.6;
        let far = piece("Saint Marks", 4, [0.5, 0.0, 0.6, 0.1]);
        let other = piece("Point Beals", 4, [0.0, 0.0, 0.1, 0.1]);
        let from = |finer: &[Piece], waiting| finer_from(&coarse, finer, &waiting);
        assert_eq!(from(&[far, other], HashMap::new()), None);
        assert_eq!(from(&[near.clone()], HashMap::new()), Some(13));
        assert_eq!(from(&[near], HashMap::from([(7, 14.2)])), Some(15));
    }

    #[test]
    fn a_place_across_cells_is_named_once_until_it_fills_the_screen() {
        let small = piece("Vineyard", 4, [0.0, 0.0, 0.1, 0.1]);
        let large = piece("Vineyard", 4, [0.1, 0.0, 0.4, 0.1]);
        let far = piece("Vineyard", 4, [3.0, 0.0, 3.1, 0.1]);
        let finer = piece("Vineyard", 5, [0.0, 0.0, 0.1, 0.1]);
        let other_name = piece("Nomans Land", 4, [0.0, 0.0, 0.1, 0.1]);
        let cells = [
            vec![small],
            vec![large],
            vec![far],
            vec![finer],
            vec![other_name],
        ];
        let waiting = later(&cells, &|_, _| None);
        // 0.4 degrees are 1000 px at zoom 10.8.
        assert!((waiting[0][&7] - 10.78).abs() < 0.01);
        assert!(waiting[1..].iter().all(HashMap::is_empty));
        // The large one's name is hidden from zoom 9: the small one waits no longer.
        let waiting = later(&cells, &|cell, _| (cell == 1).then_some(9));
        assert_eq!(waiting[0][&7], 9.0);
    }

    #[test]
    fn a_name_shows_no_sooner_than_its_chart() {
        let cell = crate::read_base_file(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/enc/US5SEAGK/US5SEAGK.000"
        ))
        .unwrap();
        let items = crate::portrayal::items(&cell, 14..=16);
        let pieces = pieces(&cell, &items, 14);
        assert!(!pieces.is_empty());
        assert!(pieces.iter().all(|p| p.from >= 14.0));
    }

    #[test]
    fn a_long_row_of_pieces_is_one_place() {
        // The middle one comes last and joins the two ends.
        let at = |w: f64| vec![piece("Key Largo", 4, [w, 0.0, w + 0.1, 0.02])];
        let waiting = later(&[at(0.0), at(0.2), at(0.1)], &|_, _| None);
        assert_eq!(waiting.iter().filter(|w| w.is_empty()).count(), 1);
    }

    #[test]
    fn a_waiting_name_shows_later_or_not_at_all() {
        let item = |maxzoom| Item {
            layer: Layer::Names,
            properties: vec![("minz".to_string(), Value::Number(9.5))],
            shape: Shape::Points(vec![]),
            minzoom: 9,
            maxzoom,
            source: 7,
        };
        let waiting = HashMap::from([(7, 12.4)]);
        let shown = wait(item(16), &waiting).unwrap();
        assert_eq!(shown.minzoom, 12);
        assert_eq!(shown_from(&shown), Some(12.4));
        assert!(wait(item(11), &waiting).is_none());
        assert_eq!(wait(item(11), &HashMap::new()).unwrap().minzoom, 9);
    }
}
