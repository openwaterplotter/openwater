//! Units and the civil calendar, one copy for every crate: what a
//! knot and a nautical mile are, how many metres a degree of latitude is, and dates from
//! days since 1970 and back, without a date library; and numbers written in the user's units (`text`).
//!
//! No dependencies and nothing that can panic: parsers use it (hard rule 5).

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

pub mod calendar;
pub mod text;

/// A nautical mile, in metres (exact, by definition).
pub const METRES_PER_NM: f64 = 1852.0;

/// Metres in a degree of latitude: 60 nautical miles, a minute being a mile. For the flat
/// frames used over a few hundred kilometres; a degree of longitude is this times
/// cos(latitude).
pub const METRES_PER_DEGREE: f64 = 60.0 * METRES_PER_NM;

/// A knot in metres per second.
pub const MS_PER_KNOT: f64 = METRES_PER_NM / 3600.0;

/// A knot in kilometres per hour.
pub const KMH_PER_KNOT: f64 = METRES_PER_NM / 1000.0;
