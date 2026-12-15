//! ISO/IEC 8211, the record format S-57 files are made of (S-57 Part 3, section 7).
//!
//! A file is a sequence of records. Each record has a 24-byte *leader* (lengths and sizes,
//! as ASCII digits), a *directory* (one entry per field: tag, length, position), and the
//! field data. The first record (DDR) describes the fields; S-57 fixes those layouts, so we
//! skip it and decode the fields we know in `s57`.
//!
//! Everything here reads untrusted bytes: lengths are checked before use and every problem
//! is an [`Error`], never a panic (FR-DAT-009).

use crate::Error;

const LEADER_LEN: usize = 24;
/// Ends each field's data.
pub const FIELD_TERMINATOR: u8 = 0x1e;
/// Ends variable-length text inside a field.
pub const UNIT_TERMINATOR: u8 = 0x1f;

/// One field of a record: its 4-letter tag (e.g. `FRID`) and its bytes, without the
/// trailing field terminator.
#[derive(Debug, Clone, PartialEq)]
pub struct Field<'a> {
    pub tag: &'a str,
    pub data: &'a [u8],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Record<'a> {
    pub fields: Vec<Field<'a>>,
}

impl<'a> Record<'a> {
    pub fn field(&self, tag: &str) -> Option<&Field<'a>> {
        self.fields.iter().find(|f| f.tag == tag)
    }
}

/// Split a whole ISO 8211 file into records. The first (the DDR) is skipped.
pub fn records(bytes: &[u8]) -> Result<Vec<Record<'_>>, Error> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut first = true;
    while at < bytes.len() {
        let rest = bytes.get(at..).ok_or(Error::Truncated("record"))?;
        let (record, len) = record(rest)?;
        if !first {
            out.push(record);
        }
        first = false;
        // At most what's left (`record` read that much), so it can't overflow.
        at = at.saturating_add(len);
    }
    Ok(out)
}

/// One record at the start of `bytes`; returns it and its total length.
fn record(bytes: &[u8]) -> Result<(Record<'_>, usize), Error> {
    let leader = bytes.get(..LEADER_LEN).ok_or(Error::Truncated("leader"))?;
    let record_len = ascii_number(leader.get(0..5), "record length")?;
    let base = ascii_number(leader.get(12..17), "field area address")?;
    let size_len = ascii_number(leader.get(20..21), "field length size")?;
    let size_pos = ascii_number(leader.get(21..22), "field position size")?;
    let size_tag = ascii_number(leader.get(23..24), "field tag size")?;
    // One digit each.
    let entry = size_tag.saturating_add(size_len).saturating_add(size_pos);
    if record_len < LEADER_LEN || base < LEADER_LEN || entry == 0 || size_tag != 4 {
        return Err(Error::Malformed("record leader"));
    }
    let body = bytes.get(..record_len).ok_or(Error::Truncated("record"))?;
    // The directory runs from the leader up to the field terminator before the field area.
    let directory = body
        .get(LEADER_LEN..base.saturating_sub(1))
        .ok_or(Error::Truncated("directory"))?;
    let field_area = body.get(base..).ok_or(Error::Truncated("field area"))?;

    let mut fields = Vec::with_capacity(directory.len().checked_div(entry).unwrap_or(0));
    let len_end = size_tag.saturating_add(size_len);
    for e in directory.chunks_exact(entry) {
        let tag = std::str::from_utf8(e.get(..size_tag).ok_or(Error::Truncated("tag"))?)
            .map_err(|_| Error::Malformed("field tag"))?;
        let len = ascii_number(e.get(size_tag..len_end), "field length")?;
        let pos = ascii_number(e.get(len_end..entry), "field position")?;
        let raw = field_area
            .get(pos..)
            .and_then(|rest| rest.get(..len))
            .ok_or(Error::Truncated("field data"))?;
        // Drop the field terminator.
        let data = raw.strip_suffix(&[FIELD_TERMINATOR]).unwrap_or(raw);
        fields.push(Field { tag, data });
    }
    Ok((Record { fields }, record_len))
}

/// ASCII digits (as used in leaders and directories) to a number.
fn ascii_number(digits: Option<&[u8]>, what: &'static str) -> Result<usize, Error> {
    let digits = digits.ok_or(Error::Truncated(what))?;
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(Error::Malformed(what));
    }
    Ok(digits.iter().fold(0usize, |n, d| {
        n.saturating_mul(10)
            .saturating_add(usize::from(d.saturating_sub(b'0')))
    }))
}

/// Reads binary subfields from one field's data, little-endian as S-57 requires.
pub struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Cursor { data, at: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.at >= self.data.len()
    }

    fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], Error> {
        let bytes = self
            .data
            .get(self.at..)
            .and_then(|rest| rest.get(..n))
            .ok_or(Error::Truncated(what))?;
        // Within the data now, so it can't overflow.
        self.at = self.at.saturating_add(n);
        Ok(bytes)
    }

    pub fn u8(&mut self, what: &'static str) -> Result<u8, Error> {
        Ok(u8::from_le_bytes(self.array(what)?))
    }

    pub fn u16(&mut self, what: &'static str) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.array(what)?))
    }

    pub fn u32(&mut self, what: &'static str) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array(what)?))
    }

    pub fn i32(&mut self, what: &'static str) -> Result<i32, Error> {
        Ok(i32::from_le_bytes(self.array(what)?))
    }

    fn array<const N: usize>(&mut self, what: &'static str) -> Result<[u8; N], Error> {
        self.take(N, what)?
            .try_into()
            .map_err(|_| Error::Truncated(what))
    }

    /// Fixed-width text of `n` bytes (e.g. an 8-character date), with no terminator.
    pub fn fixed(&mut self, n: usize, what: &'static str) -> Result<String, Error> {
        Ok(self.take(n, what)?.iter().map(|&b| char::from(b)).collect())
    }

    /// Text up to (not including) the unit terminator, which is consumed. A missing
    /// terminator at the end of the field is tolerated.
    pub fn text(&mut self, what: &'static str) -> Result<String, Error> {
        let rest = self.data.get(self.at..).ok_or(Error::Truncated(what))?;
        let len = rest
            .iter()
            .position(|&b| b == UNIT_TERMINATOR)
            .unwrap_or(rest.len());
        let bytes = self.take(len, what)?;
        if !self.is_empty() {
            self.at = self.at.saturating_add(1); // the terminator
        }
        // S-57 ATTF text is ASCII or Latin-1; map bytes to chars rather than reject.
        Ok(bytes.iter().map(|&b| char::from(b)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny two-record file: a dummy DDR and one record with fields AAAA and BBBB.
    fn sample() -> Vec<u8> {
        fn record(fields: &[(&str, &[u8])]) -> Vec<u8> {
            let mut dir = Vec::new();
            let mut area = Vec::new();
            for (tag, data) in fields {
                let len = data.len() + 1;
                dir.extend_from_slice(format!("{tag}{len:03}{:04}", area.len()).as_bytes());
                area.extend_from_slice(data);
                area.push(FIELD_TERMINATOR);
            }
            dir.push(FIELD_TERMINATOR);
            let base = LEADER_LEN + dir.len();
            let total = base + area.len();
            let mut r = format!("{total:05}2D     {base:05}   3404").into_bytes();
            r.extend(dir);
            r.extend(area);
            r
        }
        let mut file = record(&[("0000", b"ddr")]);
        file.extend(record(&[("AAAA", &[1, 2, 3]), ("BBBB", b"hi\x1f")]));
        file
    }

    #[test]
    fn reads_records_and_fields() {
        let bytes = sample();
        let recs = records(&bytes).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].field("AAAA").unwrap().data, &[1, 2, 3]);
        let mut c = Cursor::new(recs[0].field("BBBB").unwrap().data);
        assert_eq!(c.text("t").unwrap(), "hi");
        assert!(c.is_empty());
    }

    #[test]
    fn truncated_input_is_an_error_not_a_panic() {
        let bytes = sample();
        for cut in 0..bytes.len() {
            let _ = records(&bytes[..cut]);
        }
        assert!(records(&bytes[..30]).is_err());
    }

    #[test]
    fn cursor_reads_little_endian() {
        let mut c = Cursor::new(&[0x34, 0x12, 0xff, 0xff, 0xff, 0xff]);
        assert_eq!(c.u16("x").unwrap(), 0x1234);
        assert_eq!(c.i32("y").unwrap(), -1);
        assert!(c.u8("z").is_err());
    }
}
