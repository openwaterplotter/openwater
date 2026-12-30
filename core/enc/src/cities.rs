//! How well known a town is, for the size of its name on the map: the charts don't say (their
//! CATBUA calls Houston a settlement and Everett an urban area).

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::Pos;
use crate::geo::Frame;
use crate::tile::{Item, Value};

/// name, latitude, longitude and rank (0 New York to 7 Everett) of the world's larger cities:
/// Natural Earth 5.1.2's 1:10m populated places, "scalerank" up to 7 (public domain); made by
/// tools/make-cities.py.
const CITIES: &str = include_str!("../data/cities.tsv");

/// How far from the list's point a town of the same name is still that city, in meters: a
/// chart's piece of a city can be at its edge, and other towns share the names (Portland).
const SAME_CITY_M: f64 = 40_000.0;

/// The zoom a listed city's name is worth showing from; None for anything else. The ranks are
/// made to be the zooms the cities show from on a map whose world is 256 px wide at zoom 0;
/// MapLibre's is 512, one zoom less.
pub fn worth_showing_from(item: &Item) -> Option<u8> {
    item.properties.iter().find_map(|(k, v)| match v {
        Value::Int(rank) if k == "rank" => u8::try_from(*rank).ok().map(|r| r.saturating_sub(1)),
        _ => None,
    })
}

/// A listed city's name shown from the zoom it's worth showing at, where its chart hides it for
/// longer; never before the chart's `first` zoom. NOAA's overview chart hides every town alike,
/// Seattle too, until zoom 7.
pub fn shown_sooner(mut item: Item, first: u8) -> Item {
    let Some(from) = worth_showing_from(&item) else {
        return item;
    };
    let from = from.max(first);
    for (k, v) in &mut item.properties {
        if let Value::Number(z) = v
            && k == "minz"
            && *z > f64::from(from)
        {
            *z = f64::from(from);
            item.minzoom = from;
        }
    }
    item
}

/// The rank of the city named `name` at `at`: 0 the best known, 7 the least; None for a town
/// that isn't on the list.
pub fn rank(name: &str, at: Pos) -> Option<u8> {
    static BY_NAME: OnceLock<HashMap<String, Vec<(Pos, u8)>>> = OnceLock::new();
    let cities = BY_NAME.get_or_init(|| {
        let mut cities: HashMap<String, Vec<(Pos, u8)>> = HashMap::new();
        for (name, at, rank) in CITIES.lines().filter_map(city) {
            cities.entry(key(name)).or_default().push((at, rank));
        }
        cities
    });
    let here = Frame::new(at);
    cities
        .get(&key(name))?
        .iter()
        .filter(|(city, _)| {
            let (east, north) = here.xy(*city);
            east.hypot(north) < SAME_CITY_M
        })
        .map(|(_, rank)| *rank)
        .min()
}

fn city(line: &str) -> Option<(&str, Pos, u8)> {
    let mut fields = line.split('\t');
    let name = fields.next()?;
    let lat = fields.next()?.parse().ok()?;
    let lon = fields.next()?.parse().ok()?;
    Some((name, Pos { lon, lat }, fields.next()?.parse().ok()?))
}

/// A name to compare with others: the charts write "Saint Petersburg", the list "St. Petersburg".
pub fn key(name: &str) -> String {
    name.to_lowercase().replace("saint ", "st. ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_a_city() {
        assert!(CITIES.lines().count() > 5_000);
        for line in CITIES.lines() {
            assert!(city(line).is_some_and(|(_, _, rank)| rank <= 7), "{line}");
        }
    }

    #[test]
    fn a_city_shows_before_its_chart_says() {
        let town = |rank: Option<i64>, minz: f64| {
            let mut item = Item {
                layer: crate::portrayal::Layer::Names,
                properties: vec![("minz".to_string(), Value::Number(minz))],
                shape: crate::tile::Shape::Points(vec![]),
                minzoom: minz.floor() as u8,
                maxzoom: 11,
                source: 0,
            };
            if let Some(rank) = rank {
                item.properties.push(("rank".to_string(), Value::Int(rank)));
            }
            item
        };
        let from = |item: Item, first| {
            let item = shown_sooner(item, first);
            let Some((_, Value::Number(minz))) = item.properties.first() else {
                unreachable!()
            };
            (*minz, item.minzoom)
        };
        assert_eq!(from(town(Some(4), 6.2), 0), (3.0, 3));
        assert_eq!(from(town(Some(4), 8.6), 6), (6.0, 6));
        // Never later than the chart says, and other towns as it says.
        assert_eq!(from(town(Some(7), 5.2), 0), (5.2, 5));
        assert_eq!(from(town(None, 6.2), 0), (6.2, 6));
    }

    #[test]
    fn a_city_is_known_by_name_and_place() {
        let at = |lat, lon| Pos { lon, lat };
        assert_eq!(rank("Seattle", at(47.6, -122.4)), Some(2));
        assert_eq!(rank("Saint Petersburg", at(27.8, -82.6)), Some(6));
        // The one in Florida, not Australia's.
        assert_eq!(rank("Melbourne", at(28.1, -80.6)), None);
        assert_eq!(rank("Melbourne", at(-37.8, 145.0)), Some(1));
        assert_eq!(rank("Friday Harbor", at(48.5, -123.0)), None);
    }
}
