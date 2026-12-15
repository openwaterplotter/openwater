//! NMEA 2000 (FR-DAT-002) as it reaches us over the boat's network: a gateway on the boat's
//! NMEA 2000 backbone sends each CAN frame it sees as a line of text, over TCP or UDP.
//!
//! - [`ydraw`]: the Yacht Devices "RAW" line format (`17:33:21.107 R 09F80102 ...`), which
//!   most network gateways speak (Yacht Devices, and others that copied it).
//! - [`CanId`]: what the frame's 29-bit identifier says (priority, PGN, sender).
//! - [`Assembler`]: a "fast packet" (up to 223 bytes) comes in several frames; this puts them
//!   back together. Single-frame PGNs pass straight through.
//! - [`decode`] / [`encode`]: the PGNs we use, as [`Message`]s in SI units (radians, m/s,
//!   metres, kelvin, pascals, ratios), the units Signal K uses.
//!
//! The field layouts follow canboat's PGN database (Apache-2.0, read as a specification; no
//! code taken). Untrusted input never panics (hard rule 5): it's an error or nothing.

// Parsers never panic on input (hard rule 5): the usual ways to panic, and integer arithmetic
// that can overflow or divide by zero, are compile errors outside tests. The same lints are in
// every parser crate (nmea0183, n2k, ais, gpx, tz) and enc's modules that read chart files.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::arithmetic_side_effects
    )
)]

mod ais_pgn;
mod codes;
mod fast;
mod fields;
mod frame;
#[cfg(test)]
mod known_answers;
mod pgn;
pub mod ydraw;

pub use codes::{DcType, Fluid, GnssMethod, HumiditySource, PressureSource, TemperatureSource};
pub use fast::{Assembler, Packet, frames, is_fast};
pub use frame::{CanId, Frame};
pub use pgn::{Message, North, WindReference, decode, encode, priority};

/// What can be wrong with a line or a packet.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("not a gateway line")]
    NotRaw,
    #[error("bad CAN id")]
    BadId,
    #[error("bad data byte")]
    BadByte,
    #[error("more than 8 data bytes")]
    TooLong,
}
