//! GSV: GNSS Satellites in View. Each satellite's position in the sky and signal
//! strength, for the GPS status view (FR-DAT-001, FR-NAV-003).
//!
//! ```text
//! $GPGSV,3,1,11,03,03,111,00,04,15,270,00,06,01,010,00,13,06,292,00*74
//!        │ │ │  └─ then up to 4 blocks: satellite ID, elevation, azimuth, SNR
//!        │ │ └─ field 2: satellites in view (in total, across all messages)
//!        │ └─ field 1: this message's number
//!        └─ field 0: number of messages in this group
//! ```
//!
//! One sentence has room for 4 satellites, so a receiver sends a *group* ("1 of 3",
//! "2 of 3", ...). [`GsvAssembler`] puts a group back together. NMEA 4.10 adds a
//! signal ID after the last block (e.g. GPS L1 vs L5): one hex digit, and one group per
//! signal.

use crate::error::Error;
use crate::fields::Fields;
use crate::{Body, Talker};

/// Satellites per GSV sentence.
const PER_MESSAGE: usize = 4;
/// The first field of the first satellite block.
const FIRST_BLOCK: usize = 3;

/// One satellite, as seen by the receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SatelliteInfo {
    /// Satellite ID (PRN). The numbering depends on the talker / system.
    pub id: u16,
    /// Degrees above the horizon, 0–90.
    pub elevation_deg: Option<u8>,
    /// Degrees true, 0–359.
    pub azimuth_deg: Option<u16>,
    /// Signal-to-noise ratio, dB-Hz, 0–99. `None` when the satellite isn't tracked.
    pub snr_db: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gsv {
    pub total_messages: u8,
    /// 1-based.
    pub message_number: u8,
    pub satellites_in_view: Option<u8>,
    /// Up to 4. Blocks that are entirely empty (padding) are left out.
    pub satellites: Vec<SatelliteInfo>,
    /// NMEA 4.10+: which signal of the system this group describes.
    pub signal_id: Option<u8>,
}

impl Body for Gsv {
    fn from_fields(f: &Fields<'_>) -> Result<Self, Error> {
        // No upper bound: the standard's field is one digit, but BeiDou alone has more
        // satellites than nine messages hold, and the assembler counts safely to 255.
        let total_messages = match f.u8(0, "total messages")? {
            Some(n) if n >= 1 => n,
            _ => return Err(f.invalid("total messages", 0)),
        };
        let message_number = match f.u8(1, "message number")? {
            Some(n) if (1..=total_messages).contains(&n) => n,
            _ => return Err(f.invalid("message number", 1)),
        };
        // After the 3 header fields come blocks of 4. Some receivers drop the last block's
        // trailing empty fields, so a short last block is fine (missing fields read as
        // empty). One field left over is either the NMEA 4.10 signal ID or a last block cut
        // to its satellite ID: the signal ID is one character, a satellite ID is sent as two
        // digits.
        let rest = f.count().saturating_sub(FIRST_BLOCK);
        let last = f.count().saturating_sub(1);
        let (blocks, signal_id) = if rest % PER_MESSAGE == 1 && f.str(last).len() == 1 {
            (rest / PER_MESSAGE, f.hex_digit(last, "signal ID")?)
        } else {
            (rest.div_ceil(PER_MESSAGE), None)
        };
        if blocks > PER_MESSAGE {
            return Err(f.invalid("satellite", FIRST_BLOCK + PER_MESSAGE * PER_MESSAGE));
        }
        let mut satellites = Vec::with_capacity(blocks);
        for i in (FIRST_BLOCK..).step_by(PER_MESSAGE).take(blocks) {
            if let Some(sat) = satellite(f, i)? {
                satellites.push(sat);
            }
        }
        Ok(Gsv {
            total_messages,
            message_number,
            satellites_in_view: f.u8(2, "satellites in view")?,
            satellites,
            signal_id,
        })
    }

    fn to_fields(&self) -> Vec<String> {
        let mut out = vec![
            self.total_messages.to_string(),
            self.message_number.to_string(),
            self.satellites_in_view
                .map(|n| format!("{n:02}"))
                .unwrap_or_default(),
        ];
        for s in self.satellites.iter().take(PER_MESSAGE) {
            out.extend([
                format!("{:02}", s.id),
                s.elevation_deg
                    .map(|e| format!("{e:02}"))
                    .unwrap_or_default(),
                s.azimuth_deg.map(|a| format!("{a:03}")).unwrap_or_default(),
                s.snr_db.map(|n| format!("{n:02}")).unwrap_or_default(),
            ]);
        }
        if let Some(id) = self.signal_id {
            out.push(format!("{id:X}"));
        }
        out
    }
}

/// The 4-field block starting at `i`. All empty is padding (`None`); otherwise the
/// satellite ID is required.
fn satellite(f: &Fields<'_>, i: usize) -> Result<Option<SatelliteInfo>, Error> {
    let [elevation_at, azimuth_at, snr_at, end] = [1, 2, 3, 4].map(|k| i.saturating_add(k));
    if (i..end).all(|j| f.str(j).is_empty()) {
        return Ok(None);
    }
    let id = f
        .u16(i, "satellite ID")?
        .ok_or_else(|| f.invalid("satellite ID", i))?;
    let elevation_deg = match f.u8(elevation_at, "elevation")? {
        Some(e) if e > 90 => return Err(f.invalid("elevation", elevation_at)),
        e => e,
    };
    let azimuth_deg = match f.u16(azimuth_at, "azimuth")? {
        Some(a) if a > 359 => return Err(f.invalid("azimuth", azimuth_at)),
        a => a,
    };
    let snr_db = match f.u8(snr_at, "SNR")? {
        Some(s) if s > 99 => return Err(f.invalid("SNR", snr_at)),
        s => s,
    };
    Ok(Some(SatelliteInfo {
        id,
        elevation_deg,
        azimuth_deg,
        snr_db,
    }))
}

/// A complete group of GSV sentences: every satellite one receiver sees on one signal.
#[derive(Debug, Clone, PartialEq)]
pub struct SatellitesInView {
    pub talker: Talker,
    pub signal_id: Option<u8>,
    pub satellites: Vec<SatelliteInfo>,
}

/// Collects GSV groups ("1 of 3", "2 of 3", "3 of 3") into [`SatellitesInView`].
///
/// Groups from different talkers (`GP`, `GL`, ...) and signal IDs may be interleaved;
/// each is tracked separately. A group with a missing, repeated or out-of-order part
/// is dropped, and the next "1 of n" starts afresh, so a lost sentence costs one
/// update and never mixes old and new satellites.
///
/// ```
/// use nmea0183::{GsvAssembler, Message, parse};
///
/// let mut gsv = GsvAssembler::default();
/// let mut done = None;
/// for line in [
///     "$GPGSV,2,1,05,10,45,120,40,12,30,045,,25,10,300,35,29,60,010,44*76",
///     "$GPGSV,2,2,05,31,05,200,*49",
/// ] {
///     let s = parse(line)?;
///     if let Message::Gsv(part) = &s.message {
///         done = gsv.add(s.talker, part);
///     }
/// }
/// assert_eq!(done.unwrap().satellites.len(), 5);
/// # Ok::<(), nmea0183::Error>(())
/// ```
#[derive(Debug, Default)]
pub struct GsvAssembler {
    partial: Vec<Partial>,
}

#[derive(Debug)]
struct Partial {
    talker: Talker,
    signal_id: Option<u8>,
    total: u8,
    /// The message number we expect next.
    next: u8,
    satellites: Vec<SatelliteInfo>,
}

/// Talker × signal combinations tracked at once. Real receivers use a handful; the
/// cap keeps garbage input from growing the list without bound.
const MAX_PARTIAL: usize = 16;

impl GsvAssembler {
    /// Add one sentence. Returns the whole group when this was its last part.
    pub fn add(&mut self, talker: Talker, gsv: &Gsv) -> Option<SatellitesInView> {
        let key = |p: &Partial| p.talker == talker && p.signal_id == gsv.signal_id;
        let existing = self.partial.iter().position(key);

        let partial = if gsv.message_number == 1 {
            let fresh = Partial {
                talker,
                signal_id: gsv.signal_id,
                total: gsv.total_messages,
                next: 1,
                satellites: Vec::new(),
            };
            match existing {
                Some(i) => {
                    let slot = self.partial.get_mut(i)?;
                    *slot = fresh;
                    slot
                }
                None => {
                    if self.partial.len() >= MAX_PARTIAL {
                        self.partial.remove(0);
                    }
                    self.partial.push(fresh);
                    self.partial.last_mut()?
                }
            }
        } else {
            let i = existing?;
            let p = self.partial.get_mut(i)?;
            if p.total != gsv.total_messages || p.next != gsv.message_number {
                self.partial.remove(i);
                return None;
            }
            p
        };

        partial.satellites.extend_from_slice(&gsv.satellites);
        if gsv.message_number < gsv.total_messages {
            // Below the total, which is a u8, so this can't overflow (a group of 255 parts).
            partial.next = gsv.message_number.saturating_add(1);
            return None;
        }
        let i = self.partial.iter().position(key)?;
        let done = self.partial.remove(i);
        Some(SatellitesInView {
            talker: done.talker,
            signal_id: done.signal_id,
            satellites: done.satellites,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{Message, encode, parse};

    use super::*;

    fn gsv(line: &str) -> (Talker, Gsv) {
        let s = parse(line).unwrap();
        let Message::Gsv(gsv) = s.message else {
            panic!("not GSV: {line}")
        };
        (s.talker, gsv)
    }

    fn rejected_field(line: &str) -> &'static str {
        match parse(line) {
            Err(Error::InvalidField { field, .. }) => field,
            other => panic!("{line}: expected InvalidField, got {other:?}"),
        }
    }

    const GROUP: [&str; 3] = [
        "$GPGSV,3,1,11,03,03,111,00,04,15,270,00,06,01,010,00,13,06,292,00*74",
        "$GPGSV,3,2,11,14,25,170,00,16,57,208,39,18,67,296,40,19,40,246,00*74",
        "$GPGSV,3,3,11,22,42,067,42,24,14,311,43,27,05,244,00*4D",
    ];

    #[test]
    fn parses_the_classic_example() {
        let (_, g) = gsv(GROUP[0]);
        assert_eq!((g.total_messages, g.message_number), (3, 1));
        assert_eq!(g.satellites_in_view, Some(11));
        assert_eq!(g.satellites.len(), 4);
        assert_eq!(
            g.satellites[3],
            SatelliteInfo {
                id: 13,
                elevation_deg: Some(6),
                azimuth_deg: Some(292),
                snr_db: Some(0),
            }
        );
        assert_eq!(g.signal_id, None);
    }

    #[test]
    fn short_padded_and_signal_id() {
        let (_, g) = gsv("$GPGSV,1,1,03,10,45,120,40,12,30,045,,25,10,300,35,1*52");
        assert_eq!(g.satellites.len(), 3);
        assert_eq!(g.satellites[1].snr_db, None);
        assert_eq!(g.signal_id, Some(1));

        assert!(gsv("$GPGSV,1,1,00*79").1.satellites.is_empty());
        assert_eq!(
            gsv("$GPGSV,1,1,02,10,45,120,40,,,,*4C").1.satellites.len(),
            1
        );
        // Last block without its SNR field at all.
        assert_eq!(
            gsv("$GPGSV,1,1,01,10,45,120*67").1.satellites[0].snr_db,
            None
        );
    }

    #[test]
    fn a_signal_id_is_one_hex_digit() {
        // BeiDou B3A on a multi-band receiver.
        let (_, g) = gsv("$GBGSV,1,1,01,23,45,120,40,B*33");
        assert_eq!(g.signal_id, Some(0xB));
        assert_eq!(g.satellites.len(), 1);
    }

    #[test]
    fn a_last_block_cut_to_its_satellite_id_is_a_satellite() {
        let (_, g) = gsv("$GPGSV,1,1,02,10,45,120,40,12*63");
        assert_eq!(g.signal_id, None);
        let ids: Vec<u16> = g.satellites.iter().map(|s| s.id).collect();
        assert_eq!(ids, [10, 12]);
        assert_eq!(g.satellites[1].elevation_deg, None);
    }

    #[test]
    fn rejects_bad_fields() {
        for (line, field) in [
            ("$GPGSV,1,1,01,10,91,120,40*46", "elevation"),
            ("$GPGSV,1,1,01,10,45,360,40*49", "azimuth"),
            ("$GPGSV,1,1,01,10,45,120,100*7A", "SNR"),
            ("$GPGSV,1,1,01,,45,120,40*4E", "satellite ID"),
            ("$GPGSV,2,3,08,10,45,120,40*47", "message number"),
            ("$GPGSV,0,1,08,10,45,120,40*47", "total messages"),
        ] {
            assert_eq!(rejected_field(line), field, "{line}");
        }
    }

    #[test]
    fn encode_then_parse_gives_the_same_values() {
        for line in GROUP.iter().chain(&[
            "$GPGSV,1,1,03,10,45,120,40,12,30,045,,25,10,300,35,1*52",
            "$GBGSV,1,1,01,23,45,120,40,B*33",
        ]) {
            let (talker, g) = gsv(line);
            assert_eq!(&encode(talker, &Message::Gsv(g)), line);
        }
    }

    #[test]
    fn assembles_a_group() {
        let mut a = GsvAssembler::default();
        let (t, g1) = gsv(GROUP[0]);
        let (_, g2) = gsv(GROUP[1]);
        let (_, g3) = gsv(GROUP[2]);
        assert_eq!(a.add(t, &g1), None);
        assert_eq!(a.add(t, &g2), None);
        let done = a.add(t, &g3).unwrap();
        assert_eq!(done.talker, Talker::GP);
        assert_eq!(done.satellites.len(), 11);
        assert_eq!(done.satellites[10].id, 27);
        assert!(a.partial.is_empty());
    }

    #[test]
    fn interleaved_talkers_are_kept_apart() {
        let mut a = GsvAssembler::default();
        let (t, g1) = gsv(GROUP[0]);
        let (gl, glonass) = gsv("$GLGSV,1,1,02,65,30,100,35,66,20,200,*60");
        assert_eq!(a.add(t, &g1), None);
        let done = a.add(gl, &glonass).unwrap();
        assert_eq!(done.talker, Talker::new("GL").unwrap());
        assert_eq!(done.satellites.len(), 2);
        // The GPS group carries on.
        assert_eq!(a.add(t, &gsv(GROUP[1]).1), None);
        assert_eq!(a.add(t, &gsv(GROUP[2]).1).unwrap().satellites.len(), 11);
    }

    #[test]
    fn a_missing_part_drops_the_group() {
        let mut a = GsvAssembler::default();
        let (t, g1) = gsv(GROUP[0]);
        assert_eq!(a.add(t, &g1), None);
        // Part 2 is lost; part 3 must not complete a group with a hole in it.
        assert_eq!(a.add(t, &gsv(GROUP[2]).1), None);
        assert!(a.partial.is_empty());
        // The next full group works.
        for line in &GROUP[..2] {
            assert_eq!(a.add(t, &gsv(line).1), None);
        }
        assert!(a.add(t, &gsv(GROUP[2]).1).is_some());
    }

    #[test]
    fn a_one_part_group_completes_at_once() {
        let mut a = GsvAssembler::default();
        let (t, g) = gsv("$GPGSV,1,1,00*79");
        assert_eq!(a.add(t, &g).unwrap().satellites, vec![]);
    }

    /// The largest group a u8 allows completes, with no overflow on its last part.
    #[test]
    fn a_255_part_group_completes() {
        let mut a = GsvAssembler::default();
        let part = |n: u8| Gsv {
            total_messages: 255,
            message_number: n,
            satellites_in_view: None,
            satellites: vec![],
            signal_id: None,
        };
        for n in 1..255 {
            assert_eq!(a.add(Talker::GP, &part(n)), None);
        }
        assert!(a.add(Talker::GP, &part(255)).is_some());
        assert!(a.partial.is_empty());
    }
}
