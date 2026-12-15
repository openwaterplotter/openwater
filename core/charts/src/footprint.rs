//! Where the user has charts, as one shape: the coverage of the installed charts merged
//! together. The app shows the rest of the world under a light "veil", so downloaded areas
//! stand out even zoomed out to the whole world.
//!
//! Merging needs real polygon union: chart outlines overlap (harbour grids over approach
//! charts over coastal ones), and overlapping holes in one polygon don't render reliably.
//! That's `geo`'s boolean operations (MIT/Apache-2.0).

use std::collections::HashSet;

use geo::{BooleanOps, Coord, LineString, MultiPolygon, Polygon};

use crate::{CatalogueCell, InstalledCell};

/// Charts from this usage band up count as "you have charts here": coastal, approach,
/// harbour, berthing. Ocean and offshore overviews don't: one NOAA ocean chart covers the
/// whole North Pacific, which would make everything look downloaded.
pub const MIN_BAND: u8 = 3;

/// Web Mercator's latitude limit: the map shows nothing beyond it.
const MAX_LAT: f64 = 85.051_128_78;

/// The installed charts' coverage (from `MIN_BAND` up), merged into one shape.
pub fn installed(catalogue: &[CatalogueCell], installed: &[InstalledCell]) -> MultiPolygon<f64> {
    let have: HashSet<(&str, &str)> = installed
        .iter()
        .map(|i| (i.source.as_str(), i.name.as_str()))
        .collect();
    let polygons: Vec<Polygon<f64>> = catalogue
        .iter()
        .filter(|c| c.band >= MIN_BAND)
        .filter(|c| have.contains(&(c.source, c.name.as_str())))
        .flat_map(|c| c.coverage.iter())
        .filter(|ring| ring.len() >= 3)
        .map(|ring| {
            let coords: Vec<Coord<f64>> =
                ring.iter().map(|p| Coord { x: p.lon, y: p.lat }).collect();
            Polygon::new(LineString::new(coords), vec![])
        })
        .collect();
    // All at once: merged one by one into the shape so far, every US chart took
    // 856 ms (7,051 outlines, release, desktop); together, 7 ms.
    geo::unary_union(&polygons)
}

/// The whole world except `footprint`: what the app draws the veil over.
pub fn veil(footprint: &MultiPolygon<f64>) -> MultiPolygon<f64> {
    let world = Polygon::new(
        LineString::from(vec![
            (-180.0, -MAX_LAT),
            (180.0, -MAX_LAT),
            (180.0, MAX_LAT),
            (-180.0, MAX_LAT),
            (-180.0, -MAX_LAT),
        ]),
        vec![],
    );
    MultiPolygon::new(vec![world]).difference(footprint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Area;

    const SAMPLE: &str = include_str!("../../../testdata/noaa/ENCProdCat-puget-sound.xml");

    fn installed_cell(name: &str) -> InstalledCell {
        InstalledCell {
            source: "noaa".into(),
            name: name.into(),
            edition: 1,
            update: 0,
            issue_date: String::new(),
            size: 0,
            installed_at: String::new(),
        }
    }

    #[test]
    fn overlapping_charts_merge_and_overviews_dont_count() {
        let catalogue = crate::catalogue::parse_noaa(SAMPLE).unwrap();
        let by_band = |band: u8| {
            catalogue
                .iter()
                .filter(move |c| c.band == band)
                .map(|c| c.name.clone())
        };
        // Every harbour and approach chart in the sample: they overlap each other.
        let names: Vec<String> = by_band(4).chain(by_band(5)).collect();
        let cells: Vec<InstalledCell> = names.iter().map(|n| installed_cell(n)).collect();
        let merged = installed(&catalogue, &cells);
        assert!(!merged.0.is_empty());

        // The merged area is no bigger than the sum of the parts (overlaps counted once)...
        let parts: f64 = catalogue
            .iter()
            .filter(|c| names.contains(&c.name))
            .flat_map(|c| &c.coverage)
            .map(|ring| {
                let coords: Vec<Coord<f64>> =
                    ring.iter().map(|p| Coord { x: p.lon, y: p.lat }).collect();
                Polygon::new(LineString::new(coords), vec![]).unsigned_area()
            })
            .sum();
        assert!(merged.unsigned_area() <= parts + 1e-9);
        // ...and the veil is the rest of the world.
        let world = 360.0 * 2.0 * MAX_LAT;
        let diff = veil(&merged).unsigned_area() + merged.unsigned_area() - world;
        // i_overlay snaps to a fixed-point grid: allow a rounding speck (0.001 sq deg ~ 3 km square).
        assert!(
            diff.abs() < 1e-3,
            "veil + footprint - world = {diff}, footprint {}",
            merged.unsigned_area()
        );

        // An ocean overview alone counts for nothing.
        let ocean: Vec<InstalledCell> = by_band(1).map(|n| installed_cell(&n)).collect();
        assert!(!ocean.is_empty());
        assert!(installed(&catalogue, &ocean).0.is_empty());
    }
}
