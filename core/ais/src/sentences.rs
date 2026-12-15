//! AIS messages in NMEA 0183 sentences (feature `nmea0183`, on by default): putting a message
//! split over several `!AIVDM` sentences back together, and writing one as sentences.

use nmea0183::{Talker, Vdm};

use crate::{Bits, Error, Message, decode, encode};

/// Payload characters in one sentence when encoding. Senders keep a sentence within NMEA's
/// 82 characters; 60 payload characters leave room for the rest.
const PER_SENTENCE: usize = 60;
/// Messages being put together at once. Sequence IDs are 0-9, so a few is plenty.
const PENDING: usize = 8;
/// The longest payload we'll collect (a 5-slot message is about 170 characters).
const MAX_PAYLOAD: usize = 1024;

/// Puts multi-sentence messages back together. One per connection: fragments from two
/// connections must not be mixed.
#[derive(Debug, Default, Clone)]
pub struct Assembler {
    pending: Vec<Pending>,
    orphans: u64,
}

#[derive(Debug, Clone)]
struct Pending {
    own: bool,
    sequence_id: Option<u8>,
    channel: Option<char>,
    fragments: u8,
    /// The fragment number expected next.
    next: u8,
    payload: String,
}

impl Assembler {
    /// Add one fragment (`own` for VDO). Returns the message when this completes one, and
    /// `None` while waiting for more or when the fragment's earlier ones never came (a
    /// routine loss on the radio, counted in [`Self::orphans`]).
    pub fn add(&mut self, vdm: &Vdm, own: bool) -> Result<Option<Message>, Error> {
        if vdm.fragments == 1 {
            return decode_payload(&vdm.payload, vdm.fill_bits).map(Some);
        }
        let same = |p: &Pending| {
            p.own == own && p.sequence_id == vdm.sequence_id && p.channel == vdm.channel
        };
        if vdm.fragment == 1 {
            // A new message; anything unfinished with the same ID was lost.
            self.pending.retain(|p| !same(p));
            if self.pending.len() >= PENDING {
                self.pending.remove(0);
            }
            self.pending.push(Pending {
                own,
                sequence_id: vdm.sequence_id,
                channel: vdm.channel,
                fragments: vdm.fragments,
                next: 2,
                payload: vdm.payload.clone(),
            });
            return Ok(None);
        }
        let Some(i) = self
            .pending
            .iter()
            .position(|p| same(p) && p.fragments == vdm.fragments && p.next == vdm.fragment)
        else {
            self.orphans = self.orphans.saturating_add(1);
            return Ok(None);
        };
        // `i` came from `position`, so `get_mut` finds it; this just avoids indexing.
        let Some(p) = self.pending.get_mut(i) else {
            return Ok(None);
        };
        p.payload.push_str(&vdm.payload);
        // Matched a one-digit fragment number just above, so it can't overflow.
        p.next = p.next.saturating_add(1);
        if p.payload.len() > MAX_PAYLOAD {
            self.pending.remove(i);
            return Err(Error::BadPayload);
        }
        if vdm.fragment < vdm.fragments {
            return Ok(None);
        }
        let p = self.pending.remove(i);
        decode_payload(&p.payload, vdm.fill_bits).map(Some)
    }

    /// Fragments that arrived without the ones before them, since this assembler was made.
    pub fn orphans(&self) -> u64 {
        self.orphans
    }
}

fn decode_payload(payload: &str, fill_bits: u8) -> Result<Message, Error> {
    decode(&Bits::from_armor(payload, fill_bits)?)
}

/// A message as `!AIVDM` sentences (`!AIVDO` when `own`), split as needed; `sequence_id`
/// ties a split message's sentences together. Empty for a message too long for AIS's nine
/// sentences, which `encode` never makes: its longest, a 161-character safety text, takes
/// three.
pub fn sentences(m: &Message, own: bool, channel: Option<char>, sequence_id: u8) -> Vec<String> {
    let (payload, fill) = encode(m).to_armor();
    // The payload is plain ASCII, so splitting by bytes keeps characters whole.
    let chunks: Vec<&str> = payload
        .as_bytes()
        .chunks(PER_SENTENCE)
        .filter_map(|c| std::str::from_utf8(c).ok())
        .collect();
    let Ok(fragments @ 1..=9) = u8::try_from(chunks.len()) else {
        return Vec::new();
    };
    chunks
        .iter()
        .zip(1u8..)
        .map(|(chunk, n)| {
            let vdm = Vdm {
                fragments,
                fragment: n,
                sequence_id: (fragments > 1).then_some(sequence_id % 10),
                channel,
                payload: chunk.to_string(),
                fill_bits: if n == fragments { fill } else { 0 },
            };
            let message = if own {
                nmea0183::Message::Vdo(vdm)
            } else {
                nmea0183::Message::Vdm(vdm)
            };
            nmea0183::encode(Talker::AI, &message)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Body;

    fn back(lines: &[String]) -> Option<Message> {
        let mut a = Assembler::default();
        let mut out = None;
        for l in lines {
            let nmea0183::Message::Vdm(vdm) = nmea0183::parse(l).ok()?.message else {
                return None;
            };
            out = a.add(&vdm, false).ok()?;
        }
        out
    }

    /// A safety text far past what AIS carries is cut to its 161 characters, which take three
    /// sentences, never more than the nine a sentence's fragment count allows.
    #[test]
    fn a_long_text_is_cut_to_three_sentences() {
        let m = Message {
            repeat: 0,
            mmsi: 970_123_456,
            body: Body::SafetyText("MOB ACTIVE ".repeat(200)),
        };
        let lines = sentences(&m, false, Some('A'), 7);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.starts_with("!AIVDM,3,")));
        let Some(Message {
            body: Body::SafetyText(text),
            ..
        }) = back(&lines)
        else {
            panic!("{lines:?}")
        };
        assert_eq!(text.chars().count(), 161);
        assert!(text.starts_with("MOB ACTIVE MOB"));
    }

    /// Our own transponder's messages go out as AIVDO.
    #[test]
    fn own_messages_are_vdo() {
        let m = Message {
            repeat: 0,
            mmsi: 366_123_456,
            body: Body::ClassB(crate::Position::default()),
        };
        let lines = sentences(&m, true, None, 0);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("!AIVDO,1,1,,"), "{}", lines[0]);
    }
}
