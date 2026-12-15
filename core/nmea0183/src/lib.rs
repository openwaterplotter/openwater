//! NMEA 0183 parsing and encoding for chartcore (FR-DAT-001, FR-DAT-009).
//!
//! - [`parse`] turns one line from a device into a [`Sentence`], or a [`Error`].
//!   It never panics, whatever the input (FR-DAT-009).
//! - [`encode`] does the reverse; the simulator (`chartsim`) uses it.
//!
//! ```
//! use nmea0183::{Message, parse};
//!
//! let s = parse("$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A")?;
//! if let Message::Rmc(rmc) = s.message {
//!     assert_eq!(rmc.sog_knots, Some(22.4));
//! }
//! # Ok::<(), nmea0183::Error>(())
//! ```
//!
//! Supported so far: RMC, GGA, GLL, VTG, HDT, HDM, HDG, ZDA, GSA, GSV, and the AIS
//! wrappers VDM and VDO (the `ais` crate reads what's inside); and the instruments'
//! (FR-DAT-011): DPT, DBT, DBS, DBK, MWV, MWD, MTW, VHW, VLW, VDR, RSA, ROT, RPM, MDA, ALR and
//! XDR.
//!
//! **The status field** (`A` good, `V` the device's warning) works the same in every sentence:
//! a value whose status is `V` is left out (`None`), so it can't be shown by mistake.
//! What the warning doesn't cover stays: RMC and GLL keep their time (and RMC its date and
//! variation) without a fix. Encoding writes `A` when the values it covers are there.
//!
//! To add a sentence type: write a struct, implement the crate-internal `Body` trait
//! for it, add a [`Message`] variant and a match arm in [`parse`] and [`encode`].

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

mod depth;
mod error;
mod fields;
mod frame;
mod gga;
mod gll;
mod gsa;
mod gsv;
mod hdg;
mod hdm;
mod hdt;
mod rmc;
mod steering;
mod tag;
mod vdm;
mod vtg;
mod water;
mod weather;
mod wind;
mod xdr;
mod zda;

pub use depth::{DepthBelow, Dpt};
pub use error::Error;
pub use fields::{Date, LatLon, UtcTime};
pub use frame::{Talker, checksum};
pub use gga::{FixQuality, Gga};
pub use gll::Gll;
pub use gsa::{FixType, Gsa};
pub use gsv::{Gsv, GsvAssembler, SatelliteInfo, SatellitesInView};
pub use hdg::Hdg;
pub use hdm::Hdm;
pub use hdt::Hdt;
pub use rmc::Rmc;
pub use steering::{Rot, Rpm, RpmSource, Rsa};
pub use tag::{TagBlock, split_tag_block, write_tag_block};
pub use vdm::{Vdm, is_armor_char};
pub use vtg::Vtg;
pub use water::{Mtw, Vdr, Vhw, Vlw};
pub use weather::{Alr, Mda};
pub use wind::{Mwd, Mwv, WindReference};
pub use xdr::{Measurement, Xdr};
pub use zda::Zda;

use fields::Fields;

/// One parsed sentence: who sent it and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Sentence {
    pub talker: Talker,
    pub message: Message,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Rmc(Rmc),
    Gga(Gga),
    Gll(Gll),
    Vtg(Vtg),
    Hdt(Hdt),
    Hdm(Hdm),
    Hdg(Hdg),
    Zda(Zda),
    Gsa(Gsa),
    Gsv(Gsv),
    /// AIS from other ships (R2, FR-DAT-010).
    Vdm(Vdm),
    /// AIS our own transponder sent.
    Vdo(Vdm),
    /// Depth below the transducer, and the transducer's offset.
    Dpt(Dpt),
    /// Depth below the transducer.
    Dbt(DepthBelow),
    /// Depth below the surface.
    Dbs(DepthBelow),
    /// Depth below the keel.
    Dbk(DepthBelow),
    Mwv(Mwv),
    Mwd(Mwd),
    Mtw(Mtw),
    Vhw(Vhw),
    Vlw(Vlw),
    Vdr(Vdr),
    Rsa(Rsa),
    Rot(Rot),
    Rpm(Rpm),
    Mda(Mda),
    Alr(Alr),
    Xdr(Xdr),
}

/// Positioning mode indicator (RMC, GLL, VTG; NMEA 2.3+).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixMode {
    Autonomous,
    Differential,
    Estimated,
    Manual,
    Simulator,
    NotValid,
    Precise,
    RtkFixed,
    RtkFloat,
}

impl FixMode {
    pub fn from_char(c: char) -> Option<FixMode> {
        use FixMode::*;
        Some(match c {
            'A' => Autonomous,
            'D' => Differential,
            'E' => Estimated,
            'M' => Manual,
            'S' => Simulator,
            'N' => NotValid,
            'P' => Precise,
            'R' => RtkFixed,
            'F' => RtkFloat,
            _ => return None,
        })
    }

    pub fn as_char(self) -> char {
        use FixMode::*;
        match self {
            Autonomous => 'A',
            Differential => 'D',
            Estimated => 'E',
            Manual => 'M',
            Simulator => 'S',
            NotValid => 'N',
            Precise => 'P',
            RtkFixed => 'R',
            RtkFloat => 'F',
        }
    }
}

/// What every sentence type implements: how to read and write its fields. Framing and
/// checksums are handled once, in `frame`; which formatter (`RMC`) goes with which type is
/// in the `sentences!` table below, as some types serve several (VDM and VDO, DBT, DBS
/// and DBK).
pub(crate) trait Body {
    /// `$`, or `!` for sentences that wrap other data (AIS).
    const START: char = '$';
    fn from_fields(fields: &Fields<'_>) -> Result<Self, Error>
    where
        Self: Sized;
    fn to_fields(&self) -> Vec<String>;
}

/// The sentences this crate reads and writes: formatter, [`Message`] variant, and the type
/// that holds its fields. Writes `parse_message` and `Message`'s `formatter`, `start` and
/// `fields`, so each sentence is listed once.
macro_rules! sentences {
    ($($formatter:literal => $variant:ident($ty:ty),)*) => {
        fn parse_message(formatter: &str, fields: &[&str]) -> Result<Message, Error> {
            Ok(match formatter {
                $($formatter => {
                    Message::$variant(<$ty>::from_fields(&Fields::new($formatter, fields))?)
                })*
                other => return Err(Error::Unsupported(other.to_string())),
            })
        }

        impl Message {
            /// The sentence's 3-letter formatter, e.g. `RMC`.
            pub fn formatter(&self) -> &'static str {
                match self {
                    $(Message::$variant(_) => $formatter,)*
                }
            }

            fn start(&self) -> char {
                match self {
                    $(Message::$variant(_) => <$ty as Body>::START,)*
                }
            }

            fn fields(&self) -> Vec<String> {
                match self {
                    $(Message::$variant(m) => m.to_fields(),)*
                }
            }
        }
    };
}

sentences! {
    "RMC" => Rmc(Rmc),
    "GGA" => Gga(Gga),
    "GLL" => Gll(Gll),
    "VTG" => Vtg(Vtg),
    "HDT" => Hdt(Hdt),
    "HDM" => Hdm(Hdm),
    "HDG" => Hdg(Hdg),
    "ZDA" => Zda(Zda),
    "GSA" => Gsa(Gsa),
    "GSV" => Gsv(Gsv),
    "VDM" => Vdm(Vdm),
    "VDO" => Vdo(Vdm),
    "DPT" => Dpt(Dpt),
    "DBT" => Dbt(DepthBelow),
    "DBS" => Dbs(DepthBelow),
    "DBK" => Dbk(DepthBelow),
    "MWV" => Mwv(Mwv),
    "MWD" => Mwd(Mwd),
    "MTW" => Mtw(Mtw),
    "VHW" => Vhw(Vhw),
    "VLW" => Vlw(Vlw),
    "VDR" => Vdr(Vdr),
    "RSA" => Rsa(Rsa),
    "ROT" => Rot(Rot),
    "RPM" => Rpm(Rpm),
    "MDA" => Mda(Mda),
    "ALR" => Alr(Alr),
    "XDR" => Xdr(Xdr),
}

/// Parse one line (with or without trailing CR/LF). A TAG block in front is checked and
/// skipped; [`split_tag_block`] reads it.
pub fn parse(line: &str) -> Result<Sentence, Error> {
    let (_, line) = split_tag_block(line)?;
    let frame = frame::parse_frame(line)?;
    Ok(Sentence {
        talker: frame.talker,
        message: parse_message(frame.formatter, &frame.fields)?,
    })
}

/// Encode a message as `$...*hh` (`!...*hh` for AIS), without the trailing CR/LF.
pub fn encode(talker: Talker, message: &Message) -> String {
    frame::write_sentence(
        message.start(),
        talker,
        message.formatter(),
        &message.fields(),
    )
}
