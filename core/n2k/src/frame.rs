//! A CAN frame and its 29-bit identifier (ISO 11783, as NMEA 2000 uses it).

/// What a frame's identifier says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CanId {
    /// 0 (most urgent) to 7.
    pub priority: u8,
    /// Parameter Group Number: what the frame carries, e.g. 129025 a position.
    pub pgn: u32,
    /// The sender's address on the bus, 0-253.
    pub source: u8,
    /// Who it's for: 255 everyone. Only a PGN whose "PDU format" byte is under 240 is sent to
    /// one address; the others are always for everyone.
    pub destination: u8,
}

impl CanId {
    /// The fields of a 29-bit identifier (higher bits are ignored).
    pub fn from_raw(id: u32) -> CanId {
        // `as u8` keeps the low 8 bits; the masks say which bits are meant.
        let priority = ((id >> 26) & 0x7) as u8;
        let data_page = (id >> 24) & 0x3;
        let pdu_format = (id >> 16) & 0xFF;
        let pdu_specific = ((id >> 8) & 0xFF) as u8;
        let source = (id & 0xFF) as u8;
        if pdu_format < 240 {
            CanId {
                priority,
                pgn: (data_page << 16) | (pdu_format << 8),
                source,
                destination: pdu_specific,
            }
        } else {
            CanId {
                priority,
                pgn: (data_page << 16) | (pdu_format << 8) | u32::from(pdu_specific),
                source,
                destination: 255,
            }
        }
    }

    /// Back to the 29-bit identifier.
    pub fn to_raw(&self) -> u32 {
        let pgn = self.pgn & 0x3_FFFF;
        let pdu_format = (pgn >> 8) & 0xFF;
        let low = if pdu_format < 240 {
            u32::from(self.destination)
        } else {
            pgn & 0xFF
        };
        (u32::from(self.priority & 0x7) << 26)
            | ((pgn & 0x3_FF00) << 8)
            | (low << 8)
            | u32::from(self.source)
    }
}

/// One CAN frame: its identifier and 0-8 data bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub id: CanId,
    pub data: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broadcast_pgn() {
        // 129025 (position, rapid update) from address 0x23 at priority 2.
        let id = CanId::from_raw(0x09F8_0123);
        assert_eq!(
            id,
            CanId {
                priority: 2,
                pgn: 129_025,
                source: 0x23,
                destination: 255
            }
        );
        assert_eq!(id.to_raw(), 0x09F8_0123);
    }

    #[test]
    fn an_addressed_pgn() {
        // 59904 (ISO request) to address 0x10.
        let id = CanId::from_raw(0x18EA_1023);
        assert_eq!((id.pgn, id.destination, id.source), (59_904, 0x10, 0x23));
        assert_eq!(id.to_raw(), 0x18EA_1023);
    }

    proptest::proptest! {
        #[test]
        fn identifiers_go_both_ways(raw in 0u32..(1 << 29)) {
            proptest::prop_assert_eq!(CanId::from_raw(raw).to_raw(), raw);
        }
    }
}
