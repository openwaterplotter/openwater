//! Chart catalogues: what a source offers, with coverage, editions and downloads.
//!
//! MVP source: NOAA's ENC Product Catalog (<https://charts.noaa.gov/ENCs/ENCProdCat.xml>),
//! one XML file listing every NOAA cell. It's about 10 MB, so it's read as a stream of XML
//! events (quick-xml) rather than loaded as a tree.

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::Error;
use crate::area::Pos;

/// A cell's status in its source's catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellStatus {
    Active,
    /// Withdrawn by the hydrographic office (FR-CUR-006).
    Cancelled,
}

/// One cell a source offers.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogueCell {
    /// Source id, e.g. "noaa".
    pub source: &'static str,
    /// Cell name, e.g. "US5SEAGK".
    pub name: String,
    /// Plain title, e.g. "Seattle and Vicinity, WA".
    pub title: String,
    /// Compilation scale, e.g. 12000.
    pub scale: u32,
    /// Usage band 1 (overview) to 6 (berthing); see [`crate::band_name`].
    pub band: u8,
    pub status: CellStatus,
    pub edition: u32,
    pub update: u32,
    /// Issue date of the latest edition/update (YYYY-MM-DD).
    pub issue_date: String,
    pub zip_url: String,
    pub zip_size: u64,
    /// Coverage outlines (data coverage only: CATCOV=1), each a closed ring of positions.
    pub coverage: Vec<Vec<Pos>>,
}

impl CatalogueCell {
    /// Whether `p` is inside the cell's data coverage.
    pub fn covers(&self, p: crate::Pos) -> bool {
        self.coverage
            .iter()
            .any(|ring| crate::area::inside(ring, p))
    }
}

/// Parse NOAA's ENC Product Catalog.
pub fn parse_noaa(xml: &str) -> Result<Vec<CatalogueCell>, Error> {
    let mut reader = Reader::from_str(xml);
    let mut path: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut cells = Vec::new();
    let mut cell: Option<CatalogueCell> = None;
    // The panel being read: its coverage type and vertices.
    let mut panel_type = String::new();
    let mut ring: Vec<Pos> = Vec::new();
    let mut vertex = (None::<f64>, None::<f64>); // (lat, long)
    // A number in the cell that doesn't read: the cell is left out, not given 0 (an edition 0
    // would show as up to date).
    let mut unreadable = false;

    loop {
        match reader.read_event()? {
            Event::Start(e) => {
                let name = e.name().as_ref().to_string();
                match name.as_str() {
                    "cell" => {
                        cell = Some(empty_cell());
                        unreadable = false;
                    }
                    "panel" => {
                        panel_type.clear();
                        ring.clear();
                    }
                    "vertex" => vertex = (None, None),
                    _ => {}
                }
                path.push(name);
                text.clear();
            }
            Event::Text(t) => text.push_str(&t.xml10_content()),
            // Entities such as &amp; come as their own events in quick-xml 0.42.
            Event::GeneralRef(r) => text.push_str(match r.into_inner().as_ref() {
                "amp" => "&",
                "lt" => "<",
                "gt" => ">",
                "quot" => "\"",
                "apos" => "'",
                _ => "",
            }),
            Event::End(_) => {
                let Some(name) = path.pop() else { continue };
                let value = text.trim();
                // Each element counts only where it belongs: a `<type>` or `<status>` nested
                // somewhere else in the cell is someone else's.
                let parent = path.last().map_or("", String::as_str);
                if let Some(c) = cell.as_mut() {
                    match (parent, name.as_str()) {
                        ("cell", "name") => {
                            c.name = value.to_string();
                            c.band = band_of(value);
                        }
                        ("cell", "lname") => c.title = enc::names::display(value),
                        ("cell", "cscale") => c.scale = number(value, &mut unreadable),
                        ("cell", "status") => {
                            c.status = if value == "Active" {
                                CellStatus::Active
                            } else {
                                CellStatus::Cancelled
                            }
                        }
                        ("cell", "edtn") => c.edition = number(value, &mut unreadable),
                        ("cell", "updn") => c.update = number(value, &mut unreadable),
                        ("cell", "isdt") => c.issue_date = value.to_string(),
                        ("cell", "zipfile_location") => c.zip_url = value.to_string(),
                        ("cell", "zipfile_size") => c.zip_size = number(value, &mut unreadable),
                        ("panel", "type") => panel_type = value.to_string(),
                        ("vertex", "lat") => vertex.0 = value.parse().ok(),
                        ("vertex", "long") => vertex.1 = value.parse().ok(),
                        ("panel", "vertex") => {
                            if let (Some(lat), Some(lon)) = vertex {
                                ring.push(Pos { lon, lat });
                            }
                        }
                        ("cov", "panel") => {
                            // CATCOV=1: covered by data; CATCOV=2: a hole with no data.
                            if panel_type != "CATCOV=2" && ring.len() >= 3 {
                                let mut r = std::mem::take(&mut ring);
                                if r.first() != r.last()
                                    && let Some(&first) = r.first()
                                {
                                    r.push(first);
                                }
                                c.coverage.push(r);
                            }
                        }
                        // Only a real cell name, and a zip on NOAA's own site over HTTPS: the name
                        // becomes a file name and the address is fetched, so a tampered catalogue
                        // mustn't write outside the charts folder.
                        (_, "cell") => {
                            if let Some(done) = cell.take()
                                && !unreadable
                                && crate::install::is_cell_name(&done.name)
                                && noaa_zip(&done.zip_url)
                            {
                                cells.push(done);
                            }
                        }
                        _ => {}
                    }
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(cells)
}

/// `text` as a number; 0 and `unreadable` set when it isn't one.
fn number<T: std::str::FromStr + Default>(text: &str, unreadable: &mut bool) -> T {
    text.parse().unwrap_or_else(|_| {
        *unreadable = true;
        T::default()
    })
}

fn empty_cell() -> CatalogueCell {
    CatalogueCell {
        source: "noaa",
        name: String::new(),
        title: String::new(),
        scale: 0,
        band: 0,
        status: CellStatus::Active,
        edition: 0,
        update: 0,
        issue_date: String::new(),
        zip_url: String::new(),
        zip_size: 0,
        coverage: Vec::new(),
    }
}

/// S-57 cell names start with the producer code (2 letters) and the usage band (1-6),
/// e.g. US**5**SEAGK.
fn band_of(name: &str) -> u8 {
    name.as_bytes()
        .get(2)
        .filter(|b| (b'1'..=b'6').contains(*b))
        .map_or(0, |b| b - b'0')
}

/// A cell's zip on NOAA's chart site, over HTTPS.
fn noaa_zip(url: &str) -> bool {
    ["https://www.charts.noaa.gov/", "https://charts.noaa.gov/"]
        .iter()
        .any(|site| url.starts_with(site))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../testdata/noaa/ENCProdCat-puget-sound.xml");

    #[test]
    fn reads_the_puget_sound_sample() {
        let cells = parse_noaa(SAMPLE).unwrap();
        assert_eq!(cells.len(), 128);
        let seattle = cells.iter().find(|c| c.name == "US5SEAGK").unwrap();
        assert_eq!(seattle.title, "Seattle and Vicinity, WA");
        assert_eq!((seattle.scale, seattle.band), (12000, 5));
        assert_eq!(seattle.status, CellStatus::Active);
        assert_eq!((seattle.edition, seattle.update), (1, 1));
        assert_eq!(
            seattle.zip_url,
            "https://www.charts.noaa.gov/ENCs/US5SEAGK.zip"
        );
        assert!(!seattle.coverage.is_empty());
        assert!(
            seattle
                .coverage
                .iter()
                .all(|r| r.first() == r.last() && r.len() >= 4)
        );
    }

    #[test]
    fn cancelled_cells_and_bands() {
        let cells = parse_noaa(SAMPLE).unwrap();
        assert_eq!(
            cells
                .iter()
                .filter(|c| c.status == CellStatus::Cancelled)
                .count(),
            1
        );
        assert!(cells.iter().all(|c| (1..=6).contains(&c.band)));
    }

    #[test]
    fn entities_in_text() {
        let xml = "<EncProductCatalog><cell><name>US4XXXXX</name><lname>A &amp; B</lname>\
                   <status>Active</status>\
                   <zipfile_location>https://www.charts.noaa.gov/ENCs/US4XXXXX.zip</zipfile_location>\
                   </cell></EncProductCatalog>";
        let cells = parse_noaa(xml).unwrap();
        assert_eq!(cells[0].title, "A & B");
    }

    #[test]
    fn a_cell_with_a_bad_name_or_address_is_left_out() {
        let cell = |name: &str, url: &str| {
            format!(
                "<cell><name>{name}</name><status>Active</status>\
                 <zipfile_location>{url}</zipfile_location></cell>"
            )
        };
        let xml = format!(
            "<EncProductCatalog>{}{}{}{}</EncProductCatalog>",
            cell("US5SEAGK", "https://www.charts.noaa.gov/ENCs/US5SEAGK.zip"),
            cell("../../x", "https://www.charts.noaa.gov/ENCs/x.zip"),
            cell("US5AAAAA", "http://www.charts.noaa.gov/ENCs/US5AAAAA.zip"),
            cell("US5BBBBB", "https://example.com/US5BBBBB.zip"),
        );
        let names: Vec<String> = parse_noaa(&xml)
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["US5SEAGK"]);
    }

    #[test]
    fn only_a_cells_own_elements_count_and_bad_numbers_leave_it_out() {
        let cell = |extra: &str| {
            format!(
                "<cell><name>US5SEAGK</name><status>Active</status><edtn>3</edtn>                 <zipfile_location>https://www.charts.noaa.gov/ENCs/US5SEAGK.zip</zipfile_location>                 {extra}</cell>"
            )
        };
        let read = |extra: &str| {
            parse_noaa(&format!(
                "<EncProductCatalog>{}</EncProductCatalog>",
                cell(extra)
            ))
            .unwrap()
        };
        // A status or edition nested in something else isn't the cell's.
        let nested = read("<notes><status>Cancelled</status><edtn>9</edtn></notes>");
        assert_eq!(
            (nested[0].status, nested[0].edition),
            (CellStatus::Active, 3)
        );
        // An edition or size that isn't a number: the cell is left out, not given 0.
        assert!(read("<zipfile_size>big</zipfile_size>").is_empty());
        assert!(
            parse_noaa(&format!(
                "<EncProductCatalog>{}</EncProductCatalog>",
                cell("").replace("<edtn>3", "<edtn>x")
            ))
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn garbage_is_an_error_or_empty_never_a_panic() {
        for xml in ["", "<", "<cell><name>", "<cell></name>", "&#xffffffff;"] {
            let _ = parse_noaa(xml);
        }
    }
}
