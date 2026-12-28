//! charts: the chart manager's logic (FR-ACQ-013, FR-CUR, FR-CHM). Which charts a source
//! offers for an area, which are installed, and what each one's status is, in plain words.
//!
//! Built around sources (docs/08-chart-sources.md): NOAA first; others plug in later with
//! their own catalogues. Downloading is in [`download`], converting and installing in [`install`].

// Reads untrusted catalogues from the internet: no ways to panic outside tests.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

pub mod area;
pub mod catalogue;
pub mod chartset;
pub mod download;
pub mod footprint;
pub mod install;
pub mod store;

pub use area::{Area, Pos};
pub use catalogue::{CatalogueCell, CellStatus};
pub use store::{InstalledCell, Store};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("catalog isn't valid XML: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error(transparent)]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("download failed: {0}")]
    Download(String),
    #[error("canceled")]
    Cancelled,
    #[error("couldn't install the chart: {0}")]
    Install(String),
    #[error("couldn't read the chart: {0}")]
    Enc(#[from] enc::Error),
}

/// Usage bands in plain words (hard rule 6: no "usage band 4" on screen).
pub fn band_name(band: u8) -> &'static str {
    match band {
        1 => "Ocean passage",
        2 => "Offshore",
        3 => "Coastal",
        4 => "Approaches",
        5 => "Harbors",
        6 => "Marinas and berths",
        _ => "Other",
    }
}

/// A chart's status for the chart manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Installed, same edition and update as the catalogue.
    UpToDate,
    /// Installed, but the catalogue has a newer edition or update.
    UpdateAvailable,
    /// Offered, not installed.
    NotInstalled,
    /// Installed, but withdrawn by the hydrographic office (FR-CUR-006): don't rely on it.
    Withdrawn,
}

/// One row of the chart manager's list.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaChart {
    pub cell: CatalogueCell,
    pub installed: Option<InstalledCell>,
    pub status: Status,
}

/// The charts that cover `area`, from the catalogue, with their status against what's
/// installed. Sorted by band (overview first), then name. Withdrawn cells appear only if
/// installed: there's nothing to offer otherwise.
pub fn charts_for_area(
    catalogue: &[CatalogueCell],
    installed: &[InstalledCell],
    area: &Area,
) -> Vec<AreaChart> {
    let by_name = installed_by_name(installed);
    let mut out: Vec<AreaChart> = catalogue
        .iter()
        .filter_map(|c| {
            let inst = by_name.get(&(c.source, c.name.as_str())).copied().cloned();
            let status = match (&inst, c.status) {
                (Some(_), CellStatus::Cancelled) => Status::Withdrawn,
                (None, CellStatus::Cancelled) => return None,
                (None, CellStatus::Active) => Status::NotInstalled,
                (Some(i), CellStatus::Active) if (i.edition, i.update) < (c.edition, c.update) => {
                    Status::UpdateAvailable
                }
                (Some(_), CellStatus::Active) => Status::UpToDate,
            };
            // Installed cells outside the area aren't part of this area's list.
            if !c.coverage.iter().any(|ring| area.overlaps(ring)) && status != Status::Withdrawn {
                return None;
            }
            Some(AreaChart {
                cell: c.clone(),
                installed: inst,
                status,
            })
        })
        .collect();
    out.sort_by(|a, b| (a.cell.band, &a.cell.name).cmp(&(b.cell.band, &b.cell.name)));
    out
}

/// The installed cells by (source, name), looked up once per catalogue cell (several thousand)
/// in place of a walk through the list each time.
fn installed_by_name(
    installed: &[InstalledCell],
) -> std::collections::HashMap<(&str, &str), &InstalledCell> {
    installed
        .iter()
        .map(|i| ((i.source.as_str(), i.name.as_str()), i))
        .collect()
}

/// The charts at a position: the most detailed usage band installed there, and the most
/// detailed the catalogue has there (withdrawn cells don't count either way); 0 for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Here {
    pub installed_band: u8,
    pub available_band: u8,
}

impl Here {
    /// The catalogue has more detail here than this device: "Download charts?" asks. Any
    /// more detail, not only where there's nothing below coastal: a place with the coastal
    /// chart and not the approach or harbour charts would otherwise say nothing.
    pub fn more_available(&self) -> bool {
        self.available_band > self.installed_band
    }
}

/// See [`Here`].
pub fn charts_here(catalogue: &[CatalogueCell], installed: &[InstalledCell], p: Pos) -> Here {
    let [here] = charts_at(catalogue, installed, [p]);
    here
}

/// [`charts_here`] for several positions, in one walk through the catalogue.
pub fn charts_at<const N: usize>(
    catalogue: &[CatalogueCell],
    installed: &[InstalledCell],
    at: [Pos; N],
) -> [Here; N] {
    let mut spots = at.map(|p| {
        let none = Here {
            installed_band: 0,
            available_band: 0,
        };
        (p, none)
    });
    let by_name = installed_by_name(installed);
    for c in catalogue.iter().filter(|c| c.status == CellStatus::Active) {
        let mut is_installed = None;
        for (p, here) in &mut spots {
            if !c.covers(*p) {
                continue;
            }
            let installed = *is_installed
                .get_or_insert_with(|| by_name.contains_key(&(c.source, c.name.as_str())));
            let band = if installed {
                &mut here.installed_band
            } else {
                &mut here.available_band
            };
            *band = (*band).max(c.band);
        }
    }
    spots.map(|(_, here)| here)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../testdata/noaa/ENCProdCat-puget-sound.xml");

    fn installed(name: &str, edition: u32, update: u32) -> InstalledCell {
        InstalledCell {
            source: "noaa".into(),
            name: name.into(),
            edition,
            update,
            issue_date: String::new(),
            size: 0,
            installed_at: String::new(),
        }
    }

    #[test]
    fn more_detail_here() {
        let catalogue = catalogue::parse_noaa(SAMPLE).unwrap();
        let shilshole = Pos {
            lon: -122.410_02,
            lat: 47.684_25,
        };
        // Nothing installed: charts on offer.
        assert!(charts_here(&catalogue, &[], shilshole).more_available());
        // The coastal chart alone: the approach and harbour charts are more detailed.
        let coastal = [installed("US3WA1DF", 1, 1)];
        let here = charts_here(&catalogue, &coastal, shilshole);
        assert_eq!(here.installed_band, 3);
        assert!(here.more_available(), "{here:?}");
        // The harbour chart: nothing more detailed to get.
        let harbour = [installed("US5SEAGK", 1, 0)];
        assert!(!charts_here(&catalogue, &harbour, shilshole).more_available());
        // Several spots at once, each its own answer.
        let open_coast = Pos {
            lon: -124.9,
            lat: 48.2,
        };
        assert_eq!(
            charts_at(&catalogue, &coastal, [shilshole, open_coast]),
            [here, charts_here(&catalogue, &coastal, open_coast)]
        );
        // Kansas: no charts, none to get.
        let kansas = Pos {
            lon: -98.0,
            lat: 38.5,
        };
        assert_eq!(
            charts_here(&catalogue, &[], kansas),
            Here {
                installed_band: 0,
                available_band: 0
            }
        );
    }

    #[test]
    fn shilshole_area() {
        let catalogue = catalogue::parse_noaa(SAMPLE).unwrap();
        let area = Area::around(
            Pos {
                lon: -122.410_02,
                lat: 47.684_25,
            },
            area::DEFAULT_SIZE_NM,
        );
        let inst = [installed("US5SEAGK", 1, 0), installed("US3WA1DF", 1, 1)];
        let charts = charts_for_area(&catalogue, &inst, &area);

        let status = |name: &str| {
            charts
                .iter()
                .find(|c| c.cell.name == name)
                .map(|c| c.status)
        };
        // Harbour cell: installed at update 0, catalogue has update 1.
        assert_eq!(status("US5SEAGK"), Some(Status::UpdateAvailable));
        assert_eq!(status("US3WA1DF"), Some(Status::UpToDate));
        assert_eq!(status("US4WA1GJ"), Some(Status::NotInstalled));
        // Sorted overview first; every band named in plain words.
        assert!(charts.windows(2).all(|w| w[0].cell.band <= w[1].cell.band));
        assert!(charts.iter().all(|c| band_name(c.cell.band) != "Other"));
        // A sensible number of cells for 25 nm of Puget Sound (dozens of harbour cells).
        assert!((10..120).contains(&charts.len()), "{} charts", charts.len());
    }

    #[test]
    fn withdrawn_only_when_installed() {
        let catalogue = catalogue::parse_noaa(SAMPLE).unwrap();
        let cancelled = catalogue
            .iter()
            .find(|c| c.status == CellStatus::Cancelled)
            .unwrap();
        let area = Area {
            west: -180.0,
            south: -90.0,
            east: 180.0,
            north: 90.0,
        };
        let none = charts_for_area(&catalogue, &[], &area);
        assert!(none.iter().all(|c| c.cell.name != cancelled.name));
        let inst = [installed(
            &cancelled.name,
            cancelled.edition,
            cancelled.update,
        )];
        let with = charts_for_area(&catalogue, &inst, &area);
        let row = with.iter().find(|c| c.cell.name == cancelled.name).unwrap();
        assert_eq!(row.status, Status::Withdrawn);
    }
}
