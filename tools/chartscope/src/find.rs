//! Finding a text in what charts say: every attribute of every object (S-57), the kinds of objects,
//! and the facts about the chart itself. All charts of a folder at once, or one.
//!
//! What was read stays in memory, some 150 MB for 1,300 charts, so that a search can follow the
//! typing: reading them again takes seconds, looking through them hundredths of one. A chart is read
//! again when its files change.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use enc::{Geometry, coverage};
use serde::Serialize;

use crate::cell::{self, Attribute};
use crate::{files, set};

/// Hits sent for each group, the closest ones.
const MOST_HITS: usize = 200;

/// What's looked for. S-57's words for its numbers are the page's (web/s57.js), which says here
/// which of them have the text.
#[derive(Debug, Default)]
pub struct Wanted {
    pub text: String,
    /// Object classes by code.
    pub classes: Vec<u16>,
    /// Attributes by code, and one of their numbers: 75 (COLOUR), 4.
    pub values: Vec<(u16, String)>,
}

#[derive(Debug, Serialize)]
pub struct Found {
    /// Charts looked through.
    pub charts: usize,
    /// Names first, then other texts, then kinds of objects, then meanings of numbers.
    pub groups: Vec<Group>,
}

/// The hits in one attribute of one kind of object, in a fact about the chart, or all objects of a
/// kind.
#[derive(Debug, Serialize)]
pub struct Group {
    /// None: about the chart itself.
    pub class: Option<u16>,
    /// None in a group of all objects of the class.
    pub attribute: Option<Attribute>,
    /// As the page names it among a cell's facts.
    pub fact: Option<&'static str>,
    pub total: usize,
    pub in_charts: usize,
    /// At most [`MOST_HITS`], the closest first.
    pub hits: Vec<Hit>,
}

#[derive(Debug, Serialize)]
pub struct Hit {
    pub chart: String,
    pub path: PathBuf,
    pub scale: u32,
    pub intended_use: u8,
    /// Its place in the cell's list of objects ([`crate::cell::Cell`]). None: the chart itself.
    pub object: Option<usize>,
    /// The object's (OBJNAM).
    pub name: Option<String>,
    /// All of the text that was found, as stored. Empty in a group of all objects of a class.
    pub value: String,
    /// Longitude and latitude, the middle of its box for a line or an area.
    pub at: Option<[f32; 2]>,
}

/// A chart's words.
struct Words {
    name: String,
    path: PathBuf,
    scale: u32,
    intended_use: u8,
    facts: Vec<(&'static str, String)>,
    /// All attributes' values, one after the other, each with a line break after it.
    text: String,
    /// The same in small letters ([`small`]).
    low: String,
    /// Where each value starts, in order.
    values: Vec<Value>,
    /// The attributes that [`Value::attribute`] counts through.
    attributes: Vec<Attribute>,
    objects: Vec<Thing>,
}

struct Value {
    start: u32,
    object: u32,
    attribute: u16,
}

struct Thing {
    class: u16,
    at: Option<[f32; 2]>,
}

/// When a chart's base file and its folder last changed: an update adds a file.
type Stamp = [Option<SystemTime>; 2];
/// None: it can't be read.
type Kept = HashMap<PathBuf, (Stamp, Option<Arc<Words>>)>;
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// Looks through the cells of a folder. Those that can't be read are left out: All charts lists them.
/// One whose update the app refuses is looked through as the page shows it, without that update.
pub fn in_folder(folder: &Path, wanted: &Wanted) -> std::io::Result<Found> {
    let mut cells = files::folder(folder)?.files;
    cells.retain(|f| f.path.extension().is_some_and(|e| e == "000"));
    let paths: Vec<PathBuf> = cells.into_iter().map(|f| f.path).collect();
    Ok(look(&paths, wanted))
}

pub fn in_cell(cell: &Path, wanted: &Wanted) -> Found {
    look(&[cell.to_path_buf()], wanted)
}

fn look(cells: &[PathBuf], wanted: &Wanted) -> Found {
    let text = small(wanted.text.trim());
    let read = set::each(cells, |path| {
        let words = words_of(path)?;
        let hits = hits(&words, &text, wanted);
        Some((words, hits))
    });
    let mut read: Vec<_> = read.into_iter().flatten().collect();
    read.sort_by(|a, b| a.0.name.cmp(&b.0.name));

    let mut groups: HashMap<Key, Vec<(u8, usize, Place)>> = HashMap::new();
    for (chart, (_, hits)) in read.iter().enumerate() {
        for (key, closeness, place) in hits {
            groups
                .entry(*key)
                .or_default()
                .push((*closeness, chart, *place));
        }
    }
    let mut groups: Vec<(Key, Vec<_>)> = groups.into_iter().collect();
    // The class and attribute last, so that the order is always the same.
    groups.sort_by_key(|(key, hits)| (key.rank, Reverse(hits.len()), format!("{key:?}")));
    Found {
        charts: read.len(),
        groups: groups
            .into_iter()
            .map(|(key, mut hits)| {
                let mut charts: Vec<usize> = hits.iter().map(|(_, chart, _)| *chart).collect();
                charts.dedup();
                hits.sort_unstable();
                Group {
                    class: key.class,
                    attribute: key.attribute,
                    fact: key.fact,
                    total: hits.len(),
                    in_charts: charts.len(),
                    hits: hits
                        .iter()
                        .take(MOST_HITS)
                        .filter_map(|(_, chart, place)| Some(hit(&read.get(*chart)?.0, *place)))
                        .collect(),
                }
            })
            .collect(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    rank: Rank,
    class: Option<u16>,
    attribute: Option<Attribute>,
    fact: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Rank {
    Name,
    Fact,
    Text,
    Class,
    Meaning,
}

/// Where in a chart: a fact, a value, or an object as a whole, each by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Fact(usize),
    Value(usize),
    Object(usize),
}

/// Everything in a chart that fits, with how closely (0 best).
fn hits(words: &Words, text: &str, wanted: &Wanted) -> Vec<(Key, u8, Place)> {
    let mut found = Vec::new();
    let of_value = |i: usize, rank| {
        let value = words.values.get(i)?;
        let attribute = *words.attributes.get(usize::from(value.attribute))?;
        Some(Key {
            rank: match rank {
                Rank::Text if attribute == Attribute::Read("OBJNAM") => Rank::Name,
                other => other,
            },
            class: Some(words.objects.get(value.object as usize)?.class),
            attribute: Some(attribute),
            fact: None,
        })
    };
    if !text.is_empty() {
        for (i, (fact, value)) in words.facts.iter().enumerate() {
            let low = small(value);
            if let Some(at) = low.find(text) {
                let key = Key {
                    rank: Rank::Fact,
                    class: None,
                    attribute: None,
                    fact: Some(fact),
                };
                found.push((key, closeness(&low, at, text), Place::Fact(i)));
            }
        }
        let mut from = 0;
        while let Some(at) = words.low.get(from..).and_then(|rest| rest.find(text)) {
            let at = from + at;
            let i = words
                .values
                .partition_point(|v| v.start as usize <= at)
                .saturating_sub(1);
            let value = value(words, &words.low, i);
            let start = words.values.get(i).map_or(0, |v| v.start as usize);
            // Once for each value, however often it's in it.
            from = start + value.len() + 1;
            if let Some(key) = of_value(i, Rank::Text) {
                found.push((
                    key,
                    closeness(value, at.saturating_sub(start), text),
                    Place::Value(i),
                ));
            }
        }
    }
    if !wanted.classes.is_empty() {
        for (i, object) in words.objects.iter().enumerate() {
            if wanted.classes.contains(&object.class) {
                let key = Key {
                    rank: Rank::Class,
                    class: Some(object.class),
                    attribute: None,
                    fact: None,
                };
                let unnamed = name_of(words, i).is_none();
                found.push((key, u8::from(unnamed), Place::Object(i)));
            }
        }
    }
    // The numbers looked for of each of the chart's attributes.
    let numbers: Vec<Vec<&str>> = words
        .attributes
        .iter()
        .map(|a| {
            let is = |code: u16| match a {
                Attribute::Read(acronym) => enc::catalogue::attribute(code) == Some(*acronym),
                Attribute::NotRead(its) => *its == code,
            };
            let of_it = wanted.values.iter().filter(|(code, _)| is(*code));
            of_it.map(|(_, number)| number.as_str()).collect()
        })
        .collect();
    if numbers.iter().any(|n| !n.is_empty()) {
        for (i, v) in words.values.iter().enumerate() {
            let numbers = numbers.get(usize::from(v.attribute));
            let Some(numbers) = numbers.filter(|n| !n.is_empty()) else {
                continue;
            };
            // Some attributes have several: "4,1".
            let mut its = value(words, &words.low, i).split(',');
            if its.any(|n| numbers.contains(&n.trim()))
                && let Some(key) = of_value(i, Rank::Meaning)
            {
                found.push((key, 0, Place::Value(i)));
            }
        }
    }
    found
}

/// 0: the whole value. 1: its beginning. 2: the beginning of a word in it. 3: within a word.
fn closeness(value: &str, at: usize, text: &str) -> u8 {
    if value.trim().len() == text.len() {
        0
    } else if at == 0 {
        1
    } else {
        let before = value.get(..at).and_then(|b| b.chars().next_back());
        3 - u8::from(before.is_some_and(|c| !c.is_alphanumeric()))
    }
}

/// A value, from [`Words::text`] or [`Words::low`].
fn value<'a>(words: &Words, text: &'a str, i: usize) -> &'a str {
    let start = |i: usize| words.values.get(i).map(|v| v.start as usize);
    let end = start(i + 1).unwrap_or(text.len());
    let from = start(i).unwrap_or(end);
    // Without its line break.
    text.get(from..end.saturating_sub(1)).unwrap_or_default()
}

fn name_of(words: &Words, object: usize) -> Option<&str> {
    let first = words
        .values
        .partition_point(|v| (v.object as usize) < object);
    (first..words.values.len())
        .take_while(|i| {
            let v = words.values.get(*i);
            v.is_some_and(|v| v.object as usize == object)
        })
        .find(|i| {
            let v = words.values.get(*i);
            v.and_then(|v| words.attributes.get(usize::from(v.attribute)))
                == Some(&Attribute::Read("OBJNAM"))
        })
        .map(|i| value(words, &words.text, i).trim())
        .filter(|name| !name.is_empty())
}

fn hit(words: &Words, place: Place) -> Hit {
    let (object, value) = match place {
        Place::Fact(i) => (None, words.facts.get(i).map(|(_, v)| v.as_str())),
        Place::Value(i) => (
            words.values.get(i).map(|v| v.object as usize),
            Some(value(words, &words.text, i)),
        ),
        Place::Object(i) => (Some(i), None),
    };
    Hit {
        chart: words.name.clone(),
        path: words.path.clone(),
        scale: words.scale,
        intended_use: words.intended_use,
        object,
        name: object
            .and_then(|o| name_of(words, o))
            .map(ToOwned::to_owned),
        value: value.unwrap_or_default().to_owned(),
        at: object.and_then(|o| words.objects.get(o)?.at),
    }
}

/// A chart's words, read the first time and when it has changed. None: it can't be read.
fn words_of(path: &Path) -> Option<Arc<Words>> {
    let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let stamp = [changed(path), path.parent().and_then(changed)];
    // Poisoned only by a panic while adding one, which leaves the others usable.
    let kept = || KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((read_at, words)) = kept().as_ref().and_then(|k| k.get(path))
        && *read_at == stamp
    {
        return words.clone();
    }
    let words = read(path).map(Arc::new);
    kept()
        .get_or_insert_default()
        .insert(path.to_path_buf(), (stamp, words.clone()));
    words
}

/// In small letters, É as é too, with every letter at the same place as before. The few letters whose
/// small one is longer or shorter stay as they are.
fn small(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut low = c.to_lowercase();
            match (low.next(), low.next()) {
                (Some(l), None) if l.len_utf8() == c.len_utf8() => l,
                _ => c,
            }
        })
        .collect()
}

fn read(path: &Path) -> Option<Words> {
    let cell = enc::read_file(path)
        .or_else(|_| cell::before_refusal(path))
        .ok()?;
    let mut words = Words {
        name: path.file_stem()?.to_string_lossy().into_owned(),
        path: path.to_path_buf(),
        scale: cell.scale,
        intended_use: cell.id.intended_use,
        // Its name and title are the page's to look through, with the list of charts it has.
        facts: vec![
            ("Issued", dashed(&cell.id.issue_date)),
            ("Depths from", enc::datum::named(cell.sounding_datum)),
            ("Heights from", enc::datum::named(cell.vertical_datum)),
        ],
        text: String::new(),
        low: String::new(),
        values: Vec::new(),
        attributes: Vec::new(),
        objects: Vec::with_capacity(cell.features.len()),
    };
    for (object, f) in cell.features.iter().enumerate() {
        words.objects.push(Thing {
            class: f.code,
            at: middle(&f.geometry),
        });
        let known = f.attrs.iter().map(|(k, v)| (Attribute::Read(k), v));
        let other = f.other.iter().map(|(k, v)| (Attribute::NotRead(*k), v));
        for (attribute, value) in known.chain(other) {
            let i = words.attributes.iter().position(|a| *a == attribute);
            let i = i.unwrap_or_else(|| {
                words.attributes.push(attribute);
                words.attributes.len() - 1
            });
            words.values.push(Value {
                start: u32::try_from(words.text.len()).ok()?,
                object: u32::try_from(object).ok()?,
                attribute: u16::try_from(i).ok()?,
            });
            // Its own line breaks would end it early.
            words.text.extend(
                value
                    .chars()
                    .map(|c| if c == '\n' || c == '\r' { ' ' } else { c }),
            );
            words.text.push('\n');
        }
    }
    words.low = small(&words.text);
    Some(words)
}

/// 20251203 as 2025-12-03, as the page shows dates.
fn dashed(date: &str) -> String {
    match (date.get(..4), date.get(4..6), date.get(6..)) {
        (Some(year), Some(month), Some(day)) if day.len() == 2 => format!("{year}-{month}-{day}"),
        _ => date.to_owned(),
    }
}

fn middle(geometry: &Geometry) -> Option<[f32; 2]> {
    let [w, s, e, n] = match geometry {
        Geometry::None => return None,
        Geometry::Point(p) => [p.lon, p.lat, p.lon, p.lat],
        Geometry::Soundings(all) => {
            let all: Vec<_> = all.iter().map(|(p, _)| *p).collect();
            coverage::bbox(&[vec![all]])
        }
        Geometry::Lines(parts) | Geometry::Area(parts) => {
            coverage::bbox(std::slice::from_ref(parts))
        }
    };
    (w <= e).then_some([((w + e) / 2.0) as f32, ((s + n) / 2.0) as f32])
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/enc/US5SEAGK");

    fn text(text: &str) -> Wanted {
        Wanted {
            text: text.into(),
            ..Wanted::default()
        }
    }

    /// Names first, in any letters, with the object's place in the list the page gets.
    #[test]
    fn a_name() {
        let path = Path::new(FOLDER).join("US5SEAGK.000");
        let found = in_folder(Path::new(FOLDER), &text(" magnolia bluff ")).unwrap();
        assert_eq!(found.charts, 1);
        let cell = crate::cell::read(&path, true).unwrap();
        let mut classes = Vec::new();
        for group in &found.groups {
            assert_eq!(group.attribute, Some(Attribute::Read("OBJNAM")));
            assert_eq!((group.total, group.in_charts), (group.hits.len(), 1));
            for hit in &group.hits {
                let object = &cell.objects[hit.object.unwrap()];
                assert_eq!(Some(object.code), group.class);
                let named = |(k, v): &(Attribute, String)| {
                    *k == Attribute::Read("OBJNAM") && *v == "Magnolia Bluff"
                };
                assert!(object.attributes.iter().any(named));
                assert_eq!(hit.name.as_deref(), Some("Magnolia Bluff"));
                let [lon, lat] = hit.at.unwrap();
                assert!((-122.5..-122.3).contains(&lon) && (47.5..47.8).contains(&lat));
                classes.push(object.class.unwrap());
            }
        }
        classes.sort();
        assert_eq!(classes, ["BUAARE", "LNDRGN", "LNDRGN"]);
        assert_eq!(in_cell(&path, &text("magnolia bluff")).groups.len(), 2);
        assert!(in_cell(&path, &text("no such place")).groups.is_empty());
        assert_eq!(in_cell(Path::new("missing.000"), &text("a")).charts, 0);
    }

    /// Kinds of objects and the meanings of numbers, which the page looks up; and the chart's facts.
    #[test]
    fn more_than_names() {
        let path = Path::new(FOLDER).join("US5SEAGK.000");
        let cell = crate::cell::read(&path, true).unwrap();
        // 73 is LNDRGN.
        let wanted = Wanted {
            classes: vec![73],
            ..Wanted::default()
        };
        let found = in_cell(&path, &wanted);
        let regions = cell.objects.iter().filter(|o| o.code == 73).count();
        assert_eq!(found.groups[0].total, regions);
        assert!(found.groups[0].hits[0].name.is_some(), "named ones first");

        let wanted = Wanted {
            // COLOUR, green.
            values: vec![(75, "4".into())],
            ..Wanted::default()
        };
        let found = in_cell(&path, &wanted);
        let total: usize = found.groups.iter().map(|g| g.total).sum();
        let green = |(k, v): &(Attribute, String)| {
            *k == Attribute::Read("COLOUR") && v.split(',').any(|n| n == "4")
        };
        let greens = cell
            .objects
            .iter()
            .filter(|o| o.attributes.iter().any(green));
        assert_eq!(total, greens.count());
        assert!(total > 0);

        let found = in_cell(&path, &text("mllw"));
        let fact = found.groups.iter().find(|g| g.fact.is_some()).unwrap();
        assert_eq!((fact.fact, fact.total), (Some("Depths from"), 1));
        assert_eq!(fact.hits[0].object, None);
    }

    #[test]
    fn closest_first() {
        let at = |value: &str, text: &str| closeness(value, value.find(text).unwrap(), text);
        assert_eq!(at("fox island", "fox island"), 0);
        assert_eq!(at("fox island light", "fox island"), 1);
        assert_eq!(at("little fox island", "fox island"), 2);
        assert_eq!(at("firefox island", "fox island"), 3);
        assert_eq!(dashed("20251203"), "2025-12-03");
        assert_eq!(dashed("2025"), "2025");
    }

    /// Letters other than A to Z, as on Canadian and Puerto Rican charts.
    #[test]
    fn accents() {
        assert_eq!(small("Île d'ORLÉANS, Ángel"), "île d'orléans, ángel");
        // Its small letter is longer: left alone, so that what follows keeps its place.
        assert_eq!(small("\u{130}A"), "\u{130}a");
        let name = "Île d'Orléans";
        let words = Words {
            name: "A".into(),
            path: "A.000".into(),
            scale: 1,
            intended_use: 1,
            facts: Vec::new(),
            text: format!("{name}\nB\n"),
            low: small(&format!("{name}\nB\n")),
            values: vec![
                Value {
                    start: 0,
                    object: 0,
                    attribute: 0,
                },
                Value {
                    start: name.len() as u32 + 1,
                    object: 0,
                    attribute: 0,
                },
            ],
            attributes: vec![Attribute::Read("OBJNAM")],
            objects: vec![Thing {
                class: 71,
                at: None,
            }],
        };
        for text in ["île", "orléans"] {
            let found = hits(&words, text, &Wanted::default());
            assert_eq!(found.len(), 1, "{text}");
            assert_eq!(hit(&words, found[0].2).value, name);
        }
    }

    /// A chart that the app refuses for a damaged update is on the page as it was before that, and is
    /// looked through like that, with the same numbers for its objects.
    #[test]
    fn a_refused_update() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("US5SEAGK.000");
        std::fs::copy(Path::new(FOLDER).join("US5SEAGK.000"), &path).unwrap();
        std::fs::write(dir.path().join("US5SEAGK.001"), "not an update").unwrap();
        assert!(enc::read_file(&path).is_err());
        let found = in_cell(&path, &text("magnolia bluff"));
        assert_eq!((found.charts, found.groups.len()), (1, 2));
        let cell = crate::cell::read(&path, true).unwrap();
        for hit in found.groups.iter().flat_map(|g| &g.hits) {
            let named = |(_, v): &(Attribute, String)| v == "Magnolia Bluff";
            let object = &cell.objects[hit.object.unwrap()];
            assert!(object.attributes.iter().any(named));
        }
    }

    /// A chart that changed is read again.
    #[test]
    fn an_update_arrives() {
        let dir = tempfile::tempdir().unwrap();
        let copy = |ext: &str| {
            let name = format!("US5SEAGK.{ext}");
            std::fs::copy(Path::new(FOLDER).join(&name), dir.path().join(&name)).unwrap();
        };
        copy("000");
        let path = dir.path().join("US5SEAGK.000");
        let issued = || {
            let found = in_cell(&path, &text("20"));
            let group = found.groups.into_iter().find(|g| g.fact == Some("Issued"));
            group.unwrap().hits[0].value.clone()
        };
        let before = issued();
        copy("001");
        assert_ne!(issued(), before);
    }
}
