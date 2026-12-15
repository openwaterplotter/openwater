//! Fast packets: a PGN longer than one frame's 8 bytes (up to 223) is sent as a run of
//! frames. The first byte of each says which run (a 3-bit sequence number, top bits) and which
//! frame of it (5 bits, from 0); frame 0's second byte is the length, then 6 bytes of data,
//! and every frame after it carries 7.

use std::collections::HashMap;

use crate::{CanId, Frame};

/// The longest a fast packet can be: 6 + 31 × 7.
const MOST_BYTES: usize = 223;

/// The PGNs sent as fast packets, among those we read or write.
pub fn is_fast(pgn: u32) -> bool {
    matches!(
        pgn,
        126_996 // product information (not read; listed so its frames aren't read as single ones)
            | 127_489
            | 127_506
            | 128_275
            | 129_029
            | 129_038
            | 129_039
            | 129_040
            | 129_041
            | 129_284
            | 129_285
            | 129_540
            | 129_794
            | 129_798
            | 129_802
            | 129_809
            | 129_810
            | 130_577
    )
}

/// One whole PGN: from a single frame, or a fast packet put back together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub id: CanId,
    pub data: Vec<u8>,
}

/// Puts fast packets back together, per sender and PGN.
#[derive(Debug, Clone, Default)]
pub struct Assembler {
    partial: HashMap<(u8, u32), Partial>,
}

#[derive(Debug, Clone)]
struct Partial {
    sequence: u8,
    /// The frame expected next.
    next: u8,
    length: usize,
    data: Vec<u8>,
}

impl Assembler {
    /// Add a frame; a whole packet when this frame finishes one. A frame out of order (one
    /// lost on the way) drops the run it belongs to, and the packet is waited for again.
    ///
    /// A run whose last frames were lost waits with no time limit, but not for long: the
    /// sender's next packet of that PGN replaces it (its frame 0) or drops it (any later
    /// frame, whose sequence number differs). Joining it to a later packet with the same
    /// 3-bit sequence number would take eight whole packets lost in between.
    pub fn add(&mut self, frame: &Frame) -> Option<Packet> {
        if !is_fast(frame.id.pgn) {
            return Some(Packet {
                id: frame.id,
                data: frame.data.clone(),
            });
        }
        let (&first, rest) = frame.data.split_first()?;
        let sequence = first >> 5;
        let counter = first & 0x1F;
        let key = (frame.id.source, frame.id.pgn);
        if counter == 0 {
            let (&length, bytes) = rest.split_first()?;
            let length = usize::from(length).min(MOST_BYTES);
            let mut data = Vec::with_capacity(length);
            data.extend_from_slice(bytes);
            if data.len() >= length {
                self.partial.remove(&key);
                data.truncate(length);
                return Some(Packet { id: frame.id, data });
            }
            self.partial.insert(
                key,
                Partial {
                    sequence,
                    next: 1,
                    length,
                    data,
                },
            );
            return None;
        }
        let p = self.partial.get_mut(&key)?;
        if p.sequence != sequence || p.next != counter {
            self.partial.remove(&key);
            return None;
        }
        p.data.extend_from_slice(rest);
        // Matched a 5-bit frame counter just above, so it can't overflow.
        p.next = p.next.saturating_add(1);
        if p.data.len() >= p.length {
            let mut p = self.partial.remove(&key)?;
            p.data.truncate(p.length);
            return Some(Packet {
                id: frame.id,
                data: p.data,
            });
        }
        // More frames than a packet can have: something's wrong with this run.
        if p.next > 31 {
            self.partial.remove(&key);
        }
        None
    }
}

/// The frames that send `data` as PGN `id.pgn`: one frame, or a fast packet's run with
/// sequence number `sequence` (0-7; a sender counts it up for each packet of a PGN).
pub fn frames(id: CanId, data: &[u8], sequence: u8) -> Vec<Frame> {
    if !is_fast(id.pgn) {
        return vec![Frame {
            id,
            data: data.iter().take(8).copied().collect(),
        }];
    }
    let data = data.get(..data.len().min(MOST_BYTES)).unwrap_or_default();
    let seq = (sequence & 0x7) << 5;
    // Can't lose anything: the length is at most 223.
    let mut first = vec![seq, data.len() as u8];
    let (head, tail) = data.split_at(data.len().min(6));
    first.extend_from_slice(head);
    pad(&mut first);
    let mut out = vec![Frame { id, data: first }];
    for (i, chunk) in tail.chunks(7).enumerate() {
        let mut bytes = vec![seq | (i.saturating_add(1) as u8 & 0x1F)];
        bytes.extend_from_slice(chunk);
        pad(&mut bytes);
        out.push(Frame { id, data: bytes });
    }
    out
}

/// Frames are sent whole: unused bytes are 0xFF.
fn pad(bytes: &mut Vec<u8>) {
    bytes.resize(8, 0xFF);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(pgn: u32, source: u8) -> CanId {
        CanId {
            priority: 3,
            pgn,
            source,
            destination: 255,
        }
    }

    #[test]
    fn a_fast_packet_comes_back_together() {
        let data: Vec<u8> = (0..43).collect();
        let run = frames(id(129_029, 7), &data, 2);
        assert_eq!(run.len(), 1 + 6); // 6 + 7 × 6 = 48 ≥ 43
        let mut a = Assembler::default();
        let mut got = None;
        for f in &run {
            got = a.add(f);
        }
        assert_eq!(got.unwrap().data, data);
    }

    #[test]
    fn two_senders_at_once_and_a_lost_frame() {
        let data: Vec<u8> = (0..20).collect();
        let one = frames(id(129_029, 1), &data, 0);
        let two = frames(id(129_029, 2), &data, 0);
        let mut a = Assembler::default();
        // Interleaved: both come through.
        let mut whole = 0;
        for (x, y) in one.iter().zip(&two) {
            whole += usize::from(a.add(x).is_some()) + usize::from(a.add(y).is_some());
        }
        assert_eq!(whole, 2);
        // Frame 1 lost: nothing, and the next run is read again.
        assert!(a.add(&one[0]).is_none());
        assert!(a.add(&one[2]).is_none());
        assert!(a.add(&one[1]).is_none());
        for f in &one {
            whole += usize::from(a.add(f).is_some());
        }
        assert_eq!(whole, 3);
    }

    /// A sender that starts its next packet before the last one finished (its last frames
    /// lost): the new frame 0 replaces the old run, and only the new packet comes out.
    #[test]
    fn a_new_run_mid_run_replaces_the_old() {
        let old: Vec<u8> = (0..30).collect();
        let new: Vec<u8> = (100..130).collect();
        let old_run = frames(id(129_029, 1), &old, 1);
        let new_run = frames(id(129_029, 1), &new, 2);
        let mut a = Assembler::default();
        assert!(a.add(&old_run[0]).is_none());
        assert!(a.add(&old_run[1]).is_none());
        let got: Vec<Packet> = new_run.iter().filter_map(|f| a.add(f)).collect();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].data, new);
        // What's left of the old run goes nowhere: no packet made of two runs.
        assert!(old_run[2..].iter().all(|f| a.add(f).is_none()));
    }

    /// The rest of an old run after a new one has started (same sequence number, as after
    /// eight lost packets) isn't joined to the new run's start.
    #[test]
    fn frames_of_a_stale_run_are_not_spliced_in() {
        let old: Vec<u8> = (0..30).collect();
        let new: Vec<u8> = (100..130).collect();
        let old_run = frames(id(129_029, 1), &old, 3);
        let new_run = frames(id(129_029, 1), &new, 3);
        let mut a = Assembler::default();
        assert!(a.add(&new_run[0]).is_none());
        // Frame 2 of the old run where frame 1 is expected: dropped, and the run with it.
        assert!(a.add(&old_run[2]).is_none());
        assert!(new_run[1..].iter().all(|f| a.add(f).is_none()));
        // The next whole run comes through.
        let got = new_run.iter().find_map(|f| a.add(f));
        assert_eq!(got.map(|p| p.data), Some(new));
    }

    #[test]
    fn a_single_frame_pgn_passes_through() {
        let f = Frame {
            id: id(129_025, 1),
            data: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        assert_eq!(Assembler::default().add(&f).unwrap().data, f.data);
    }

    proptest::proptest! {
        #[test]
        fn never_panics(frames in proptest::collection::vec(
            (proptest::sample::select(vec![129_029u32, 129_794, 127_489]),
             proptest::collection::vec(proptest::num::u8::ANY, 0..=8)), 0..64)) {
            let mut a = Assembler::default();
            for (pgn, data) in frames {
                if let Some(p) = a.add(&Frame { id: id(pgn, 1), data }) {
                    proptest::prop_assert!(p.data.len() <= MOST_BYTES);
                }
            }
        }

        #[test]
        fn any_length_goes_both_ways(len in 0usize..=223, seq in 0u8..8) {
            let data: Vec<u8> = (0..len).map(|i| i as u8).collect();
            let mut a = Assembler::default();
            let got = frames(id(129_794, 9), &data, seq).iter().find_map(|f| a.add(f));
            proptest::prop_assert_eq!(got.map(|p| p.data), Some(data));
        }
    }
}
