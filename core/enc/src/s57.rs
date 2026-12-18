//! S-57 records (S-57 Part 3): the dataset header and parameters, vector records (nodes and
//! edges, the shared geometry) and feature records (the charted objects, pointing at
//! vectors), plus applying update files (S-57 Part 3, section 8).
//!
//! Field layouts follow S-57 Part 3, section 7 (binary, lexical level 0/1, little-endian).
//! Unknown fields are ignored.

use std::collections::HashMap;

use crate::Error;
use crate::iso8211::{Cursor, Record};

/// Record name: (RCNM, RCID). RCNM says which kind of record.
pub type VectorName = (u8, u32);

pub const RCNM_FEATURE: u8 = 100;
pub const RCNM_ISOLATED_NODE: u8 = 110;
pub const RCNM_CONNECTED_NODE: u8 = 120;
pub const RCNM_EDGE: u8 = 130;

/// The "delete this attribute" value in an update (S-57 Part 3, 8.4.2.2).
const DELETE_VALUE: &str = "\u{7f}";

/// Dataset identification (DSID): which cell, edition and update a file is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DatasetId {
    /// Cell name, e.g. "US5SEAGK.000" (as stored in DSNM).
    pub name: String,
    pub edition: u32,
    pub update: u32,
    /// Update application date (YYYYMMDD): all updates up to this date are in the base.
    pub update_date: String,
    /// Issue date (YYYYMMDD).
    pub issue_date: String,
    /// What the cell is meant for (INTU): 1 overview, 2 general, 3 coastal, 4 approach,
    /// 5 harbour, 6 berthing; 0 not given.
    pub intended_use: u8,
}

/// Dataset parameters (DSPM): how to turn stored integers into degrees and metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Compilation scale, e.g. 12000 for 1:12,000.
    pub scale: u32,
    /// Coordinate multiplication factor: degrees = stored / comf.
    pub comf: f64,
    /// Sounding multiplication factor: metres = stored / somf.
    pub somf: f64,
    /// Vertical (heights) and sounding (depths) datum, VERDAT codes.
    pub vertical_datum: u8,
    pub sounding_datum: u8,
}

/// A pointer from a vector record to another vector (VRPT).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VectorPointer {
    pub name: VectorName,
    /// Topology indicator: 1 = beginning node, 2 = end node (for edges).
    pub topi: u8,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Vector {
    /// Record version (RVER): updates must target exactly the next one.
    pub version: u16,
    /// 2-D coordinates (SG2D), as stored: (y, x) integers.
    pub points: Vec<(i32, i32)>,
    /// 3-D coordinates (SG3D, soundings): (y, x, depth) integers.
    pub points3: Vec<(i32, i32, i32)>,
    pub pointers: Vec<VectorPointer>,
}

/// A pointer from a feature to the vectors that make its geometry (FSPT).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialPointer {
    pub name: VectorName,
    /// Orientation: 1 = forward, 2 = reverse, 255 = null (forward).
    pub ornt: u8,
    /// Usage: 1 = exterior, 2 = interior, 3 = exterior boundary truncated by the cell edge.
    pub usag: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeatureRecord {
    pub rcid: u32,
    pub version: u16,
    /// Geometric primitive: 1 = point, 2 = line, 3 = area, 255 = none.
    pub prim: u8,
    /// Object class code (OBJL), e.g. 42 = DEPARE.
    pub objl: u16,
    /// Attributes as (code, value text), from ATTF.
    pub attrs: Vec<(u16, String)>,
    pub spatial: Vec<SpatialPointer>,
}

/// Everything read from one cell, after any updates.
#[derive(Debug, Default)]
pub struct Dataset {
    pub id: DatasetId,
    pub params: Option<Params>,
    pub vectors: HashMap<VectorName, Vector>,
    pub features: HashMap<u32, FeatureRecord>,
    /// Feature RCIDs in file order (new ones from updates at the end), so output is stable.
    pub order: Vec<u32>,
}

impl Dataset {
    /// The features in file order.
    pub fn features_in_order(&self) -> impl Iterator<Item = &FeatureRecord> {
        self.order.iter().filter_map(|id| self.features.get(id))
    }
}

/// Decode the records of a base cell (`.000`).
pub fn decode(records: &[Record<'_>]) -> Result<Dataset, Error> {
    let mut ds = Dataset::default();
    for r in records {
        if let Some(f) = r.field("DSID") {
            ds.id = dataset_id(f.data)?;
        } else if let Some(f) = r.field("DSPM") {
            ds.params = Some(params(f.data)?);
        } else if let Some(f) = r.field("VRID") {
            let (rcnm, rcid, version, _) = record_id(f.data)?;
            ds.vectors.insert((rcnm, rcid), vector(r, version)?);
        } else if let Some(f) = r.field("FRID") {
            let feature = feature(f.data, r)?;
            ds.order.push(feature.rcid);
            ds.features.insert(feature.rcid, feature);
        }
    }
    Ok(ds)
}

/// Apply one update file (`.001`, `.002`, ...) to a dataset. Updates must be applied in
/// order and to the edition they were made for: a file for another edition, one whose
/// update number isn't the next one, or a record update that doesn't target the record's next
/// version, is refused, because applying it would silently produce a wrong chart. The file's
/// identification (DSID, its first record) is checked before anything changes.
pub fn apply_update(ds: &mut Dataset, records: &[Record<'_>]) -> Result<(), Error> {
    let Some(dsid) = records.first().and_then(|r| r.field("DSID")) else {
        return Err(Error::Malformed("update file doesn't start with its DSID"));
    };
    let id = dataset_id(dsid.data)?;
    // Edition 0 in an update: its publisher has cancelled the cell (S-57 Appendix B.1, the ENC
    // Product Specification; such a file holds only the DSID).
    if id.edition == 0 {
        return Err(Error::Cancelled);
    }
    if id.edition != ds.id.edition {
        return Err(Error::UpdateEdition {
            have: ds.id.edition,
            got: id.edition,
        });
    }
    if ds.id.update.checked_add(1) != Some(id.update) {
        return Err(Error::UpdateOrder {
            have: ds.id.update,
            got: id.update,
        });
    }
    ds.id.update = id.update;
    ds.id.update_date = id.update_date;
    ds.id.issue_date = id.issue_date;
    for r in records.iter().skip(1) {
        if let Some(f) = r.field("VRID") {
            let (rcnm, rcid, version, ruin) = record_id(f.data)?;
            update_vector(ds, r, (rcnm, rcid), version, ruin)?;
        } else if let Some(f) = r.field("FRID") {
            update_feature(ds, f.data, r)?;
        }
    }
    Ok(())
}

fn update_vector(
    ds: &mut Dataset,
    r: &Record<'_>,
    name: VectorName,
    version: u16,
    ruin: u8,
) -> Result<(), Error> {
    match ruin {
        1 => {
            ds.vectors.insert(name, vector(r, version)?);
        }
        2 => {
            ds.vectors.remove(&name);
        }
        3 => {
            let v = ds
                .vectors
                .get_mut(&name)
                .ok_or(Error::UpdateTarget("vector record"))?;
            check_version(v.version, version)?;
            v.version = version;
            if let Some(ctl) = r.field("VRPC") {
                let (op, index, count) = control(ctl.data, "VRPC")?;
                let new = vector_pointers(r)?;
                splice(&mut v.pointers, op, index, count, new)?;
            }
            if let Some(ctl) = r.field("SGCC") {
                let (op, index, count) = control(ctl.data, "SGCC")?;
                // Sounding nodes have 3-D coordinates. Decide by the record being updated,
                // not by the update: a delete carries no coordinates at all.
                if !v.points3.is_empty() || r.field("SG3D").is_some() {
                    let new = sg3d(r)?;
                    splice(&mut v.points3, op, index, count, new)?;
                } else {
                    let new = sg2d(r)?;
                    splice(&mut v.points, op, index, count, new)?;
                }
            }
        }
        _ => return Err(Error::Malformed("vector update instruction (RUIN)")),
    }
    Ok(())
}

fn update_feature(ds: &mut Dataset, frid: &[u8], r: &Record<'_>) -> Result<(), Error> {
    let mut c = Cursor::new(frid);
    let _rcnm = c.u8("RCNM")?;
    let rcid = c.u32("RCID")?;
    let _prim = c.u8("PRIM")?;
    let _grup = c.u8("GRUP")?;
    let _objl = c.u16("OBJL")?;
    let version = c.u16("RVER")?;
    let ruin = c.u8("RUIN")?;
    match ruin {
        1 => {
            let feature = feature(frid, r)?;
            if !ds.features.contains_key(&feature.rcid) {
                ds.order.push(feature.rcid);
            }
            ds.features.insert(feature.rcid, feature);
        }
        2 => {
            ds.features.remove(&rcid);
        }
        3 => {
            let f = ds
                .features
                .get_mut(&rcid)
                .ok_or(Error::UpdateTarget("feature record"))?;
            check_version(f.version, version)?;
            f.version = version;
            // Attributes: each one listed replaces the old value, is added if new, or is
            // removed if its value is the delete marker.
            for (code, value) in attributes(r)? {
                let existing = f.attrs.iter().position(|(c, _)| *c == code);
                match (existing, value == DELETE_VALUE) {
                    (Some(i), true) => {
                        f.attrs.remove(i);
                    }
                    (Some(i), false) => {
                        if let Some(slot) = f.attrs.get_mut(i) {
                            slot.1 = value;
                        }
                    }
                    (None, false) => f.attrs.push((code, value)),
                    (None, true) => {}
                }
            }
            if let Some(ctl) = r.field("FSPC") {
                let (op, index, count) = control(ctl.data, "FSPC")?;
                let new = spatial_pointers(r)?;
                splice(&mut f.spatial, op, index, count, new)?;
            }
        }
        _ => return Err(Error::Malformed("feature update instruction (RUIN)")),
    }
    Ok(())
}

fn check_version(current: u16, update: u16) -> Result<(), Error> {
    // A record already at the last version (65535) can't be updated.
    if current.checked_add(1) == Some(update) {
        Ok(())
    } else {
        Err(Error::UpdateVersion { current, update })
    }
}

/// An update control field (VRPC, SGCC, FSPC): instruction (1 insert, 2 delete,
/// 3 modify), 1-based index, count.
fn control(data: &[u8], what: &'static str) -> Result<(u8, usize, usize), Error> {
    let mut c = Cursor::new(data);
    let op = c.u8(what)?;
    let index = usize::from(c.u16(what)?);
    let count = usize::from(c.u16(what)?);
    Ok((op, index, count))
}

/// Apply an insert/delete/modify instruction to a list, at a 1-based index.
fn splice<T>(
    list: &mut Vec<T>,
    op: u8,
    index: usize,
    count: usize,
    new: Vec<T>,
) -> Result<(), Error> {
    let at = index
        .checked_sub(1)
        .ok_or(Error::Malformed("update index 0"))?;
    // Both from 16-bit fields; at worst it stays past the end, and is refused.
    let end = at.saturating_add(count);
    match op {
        1 if at <= list.len() => {
            list.splice(at..at, new);
        }
        2 if end <= list.len() => {
            list.drain(at..end);
        }
        3 if end <= list.len() && new.len() == count => {
            list.splice(at..end, new);
        }
        _ => return Err(Error::Malformed("update instruction out of range")),
    }
    Ok(())
}

fn dataset_id(data: &[u8]) -> Result<DatasetId, Error> {
    let mut c = Cursor::new(data);
    let _rcnm = c.u8("RCNM")?;
    let _rcid = c.u32("RCID")?;
    let _expp = c.u8("EXPP")?;
    let intended_use = c.u8("INTU")?;
    let name = c.text("DSNM")?;
    // Not a number is a damaged file: never 0, which in an update means the cell is cancelled.
    let edition = c
        .text("EDTN")?
        .trim()
        .parse()
        .map_err(|_| Error::Malformed("edition number (EDTN)"))?;
    let update = c
        .text("UPDN")?
        .trim()
        .parse()
        .map_err(|_| Error::Malformed("update number (UPDN)"))?;
    let update_date = c.fixed(8, "UADT")?;
    let issue_date = c.fixed(8, "ISDT")?;
    Ok(DatasetId {
        name,
        edition,
        update,
        update_date,
        issue_date,
        intended_use,
    })
}

/// VRID: (RCNM, RCID, RVER, RUIN).
fn record_id(data: &[u8]) -> Result<(u8, u32, u16, u8), Error> {
    let mut c = Cursor::new(data);
    Ok((c.u8("RCNM")?, c.u32("RCID")?, c.u16("RVER")?, c.u8("RUIN")?))
}

fn params(data: &[u8]) -> Result<Params, Error> {
    let mut c = Cursor::new(data);
    let _rcnm = c.u8("RCNM")?;
    let _rcid = c.u32("RCID")?;
    let _hdat = c.u8("HDAT")?;
    let vertical_datum = c.u8("VDAT")?;
    let sounding_datum = c.u8("SDAT")?;
    let scale = c.u32("CSCL")?;
    let _duni = c.u8("DUNI")?;
    let _huni = c.u8("HUNI")?;
    let _puni = c.u8("PUNI")?;
    let _coun = c.u8("COUN")?;
    let comf = c.u32("COMF")?;
    let somf = c.u32("SOMF")?;
    if comf == 0 || somf == 0 {
        return Err(Error::Malformed("DSPM multiplication factors"));
    }
    Ok(Params {
        scale,
        comf: f64::from(comf),
        somf: f64::from(somf),
        vertical_datum,
        sounding_datum,
    })
}

fn vector(r: &Record<'_>, version: u16) -> Result<Vector, Error> {
    Ok(Vector {
        version,
        points: sg2d(r)?,
        points3: sg3d(r)?,
        pointers: vector_pointers(r)?,
    })
}

fn sg2d(r: &Record<'_>) -> Result<Vec<(i32, i32)>, Error> {
    let mut out = Vec::new();
    if let Some(f) = r.field("SG2D") {
        let mut c = Cursor::new(f.data);
        while !c.is_empty() {
            out.push((c.i32("YCOO")?, c.i32("XCOO")?));
        }
    }
    Ok(out)
}

fn sg3d(r: &Record<'_>) -> Result<Vec<(i32, i32, i32)>, Error> {
    let mut out = Vec::new();
    if let Some(f) = r.field("SG3D") {
        let mut c = Cursor::new(f.data);
        while !c.is_empty() {
            out.push((c.i32("YCOO")?, c.i32("XCOO")?, c.i32("VE3D")?));
        }
    }
    Ok(out)
}

fn vector_pointers(r: &Record<'_>) -> Result<Vec<VectorPointer>, Error> {
    let mut out = Vec::new();
    if let Some(f) = r.field("VRPT") {
        let mut c = Cursor::new(f.data);
        while !c.is_empty() {
            let name = (c.u8("RCNM")?, c.u32("RCID")?);
            let _ornt = c.u8("ORNT")?;
            let _usag = c.u8("USAG")?;
            let topi = c.u8("TOPI")?;
            let _mask = c.u8("MASK")?;
            out.push(VectorPointer { name, topi });
        }
    }
    Ok(out)
}

fn attributes(r: &Record<'_>) -> Result<Vec<(u16, String)>, Error> {
    let mut out = Vec::new();
    if let Some(f) = r.field("ATTF") {
        let mut c = Cursor::new(f.data);
        while !c.is_empty() {
            let code = c.u16("ATTL")?;
            let value = c.text("ATVL")?;
            out.push((code, value));
        }
    }
    Ok(out)
}

fn spatial_pointers(r: &Record<'_>) -> Result<Vec<SpatialPointer>, Error> {
    let mut out = Vec::new();
    if let Some(f) = r.field("FSPT") {
        let mut c = Cursor::new(f.data);
        while !c.is_empty() {
            let name = (c.u8("RCNM")?, c.u32("RCID")?);
            let ornt = c.u8("ORNT")?;
            let usag = c.u8("USAG")?;
            let _mask = c.u8("MASK")?;
            out.push(SpatialPointer { name, ornt, usag });
        }
    }
    Ok(out)
}

fn feature(frid: &[u8], r: &Record<'_>) -> Result<FeatureRecord, Error> {
    let mut c = Cursor::new(frid);
    let _rcnm = c.u8("RCNM")?;
    let rcid = c.u32("RCID")?;
    let prim = c.u8("PRIM")?;
    let _grup = c.u8("GRUP")?;
    let objl = c.u16("OBJL")?;
    let version = c.u16("RVER")?;
    Ok(FeatureRecord {
        rcid,
        version,
        prim,
        objl,
        attrs: attributes(r)?,
        spatial: spatial_pointers(r)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record update must target the record's next version; one at the last version
    /// (65535) can't be updated, and the number doesn't wrap round to 0.
    #[test]
    fn record_versions_follow_on_and_never_wrap() {
        assert!(check_version(1, 2).is_ok());
        assert!(check_version(1, 1).is_err());
        assert!(check_version(1, 3).is_err());
        assert!(check_version(65_534, 65_535).is_ok());
        assert!(matches!(
            check_version(65_535, 0),
            Err(Error::UpdateVersion {
                current: 65_535,
                update: 0
            })
        ));
    }

    #[test]
    fn splice_follows_s57_instructions() {
        let mut v = vec![10, 20, 30, 40];
        splice(&mut v, 1, 2, 1, vec![15]).unwrap(); // insert before the 2nd
        assert_eq!(v, [10, 15, 20, 30, 40]);
        splice(&mut v, 2, 4, 2, vec![]).unwrap(); // delete the 4th and 5th
        assert_eq!(v, [10, 15, 20]);
        splice(&mut v, 3, 1, 2, vec![11, 16]).unwrap(); // modify the 1st and 2nd
        assert_eq!(v, [11, 16, 20]);
        assert!(splice(&mut v, 2, 3, 5, vec![]).is_err());
        assert!(splice(&mut v, 1, 0, 1, vec![1]).is_err());
    }

    #[test]
    fn versions_must_follow_on() {
        assert!(check_version(1, 2).is_ok());
        assert!(check_version(1, 1).is_err());
        assert!(check_version(1, 3).is_err());
        // The last version: no update can follow, and none wraps round to 0.
        assert!(check_version(u16::MAX, 0).is_err());
        assert!(check_version(u16::MAX, u16::MAX).is_err());
    }

    /// A DSID field: RCNM, RCID, EXPP, INTU, then the name, edition and update number (text
    /// ending in the unit terminator) and the two dates.
    fn dsid(edition: &str, update: &str) -> Vec<u8> {
        let mut d = vec![10, 1, 0, 0, 0, 1, 5];
        for text in ["US5WA22M.000", edition, update] {
            d.extend_from_slice(text.as_bytes());
            d.push(0x1f);
        }
        d.extend_from_slice(b"2026120120261201");
        d
    }

    #[test]
    fn a_damaged_edition_number_isnt_a_cancellation() {
        let id = dataset_id(&dsid("3", "2")).unwrap();
        assert_eq!((id.edition, id.update), (3, 2));
        assert_eq!(dataset_id(&dsid("0", "1")).unwrap().edition, 0);
        assert!(matches!(
            dataset_id(&dsid("3x", "2")),
            Err(Error::Malformed(_))
        ));
        assert!(matches!(
            dataset_id(&dsid("3", "")),
            Err(Error::Malformed(_))
        ));
    }
}
