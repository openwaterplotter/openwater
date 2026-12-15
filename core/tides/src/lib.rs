//! Tide prediction on the device from harmonic constants (FR-ENV-001): no internet needed once a
//! station's constants are stored. Plain functions of time, like the rest of the core: the shells
//! never see the maths, only [`Station::height`] and [`Station::extremes`].
//!
//! The method is the standard harmonic one: the height is the sum over a station's constituents
//! of `f·A·cos(V + u − κ)`, with `A` and `κ` the station's amplitude and phase (from NOAA's
//! CO-OPS), `V` the constituent's equilibrium argument for the instant, and `f`, `u` the nodal
//! corrections for the moon's 18.6-year cycle ([`astro`], [`constituents`]). Heights are metres
//! above MLLW, the datum US charts' depths are given from.
//!
//! Data: NOAA CO-OPS, public domain. [`noaa`] reads its station, datum and constants files; the
//! parsers return errors and never panic (hard rule 5).

#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic
    )
)]

pub mod astro;
pub mod bundle;
pub mod constituents;
pub mod currents;
pub mod noaa;
pub mod subordinate;

use constituents::Def;

/// One constituent at one station.
#[derive(Debug, Clone, Copy)]
pub struct Constituent {
    def: &'static Def,
    /// In the unit of the [`Harmonic`] it's part of: metres for a tide, knots for a current.
    pub amplitude: f64,
    /// Degrees, relative to Greenwich (NOAA's "phase_GMT", κ').
    pub phase_deg: f64,
}

impl Constituent {
    pub fn name(&self) -> &'static str {
        self.def.name
    }
}

/// The harmonic sum on its own, in whatever unit its amplitudes are: a tide's height in metres,
/// a current's flow in knots. [`Station`] is a tide's; the currents use it as it is.
#[derive(Debug, Clone)]
pub struct Harmonic {
    pub constituents: Vec<Constituent>,
    /// The constant the sum is added to: for a tide, mean sea level above MLLW; for a current,
    /// its mean flow.
    pub mean: f64,
}

/// A high or a low of a [`Harmonic`]'s value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    /// Unix seconds.
    pub unix: f64,
    pub value: f64,
    pub high: bool,
}

/// A tide station: where it is, its constants, and how its datum lies.
#[derive(Debug, Clone)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// The tide, in metres above MLLW.
    pub tide: Harmonic,
    /// Constituents NOAA gave that we don't know (so aren't in the sum); none is expected.
    pub skipped: Vec<String>,
}

/// A high or a low water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extreme {
    /// Unix seconds.
    pub unix: f64,
    pub height_m: f64,
    pub high: bool,
}

impl Station {
    /// The height of the tide above MLLW in metres at `unix` seconds ([`Harmonic::value`]).
    pub fn height(&self, unix: f64) -> f64 {
        self.tide.value(unix)
    }

    /// The height with the nodal corrections for the instant itself
    /// ([`Harmonic::value_instant`]).
    pub fn height_instant(&self, unix: f64) -> f64 {
        self.tide.value_instant(unix)
    }

    /// The high and low waters from `from` to `to` (unix seconds) ([`Harmonic::turns`]).
    pub fn extremes(&self, from: f64, to: f64) -> Vec<Extreme> {
        self.tide
            .turns(from, to)
            .into_iter()
            .map(|t| Extreme {
                unix: t.unix,
                height_m: t.value,
                high: t.high,
            })
            .collect()
    }
}

impl Harmonic {
    /// The value at `unix` seconds.
    ///
    /// The nodal corrections are fixed for the middle of the (UTC) calendar year, as NOAA's
    /// published predictions do, to match NOAA's tables, which sailors compare with, over a
    /// smoother curve: across New Year a tide's height can step, usually by a few centimetres
    /// and by up to 13 cm where the tide is very large (Knik Arm, Alaska).
    /// See [`Harmonic::value_instant`] for the other way.
    pub fn value(&self, unix: f64) -> f64 {
        self.value_with(unix, &self.corrections(astro::mid_year(unix)))
    }

    /// The value with the nodal corrections for the instant itself: continuous, and for a tide
    /// up to about 6 cm (Seattle, 2026) from NOAA's tables.
    pub fn value_instant(&self, unix: f64) -> f64 {
        self.value_with(unix, &self.corrections(unix))
    }

    /// Each constituent's nodal correction at `nodal_unix`, in the order of `constituents`.
    fn corrections(&self, nodal_unix: f64) -> Vec<astro::Correction> {
        let nodes = astro::Nodes::at(&astro::at(nodal_unix));
        self.constituents
            .iter()
            .map(|c| c.def.nodal(&nodes))
            .collect()
    }

    fn value_with(&self, unix: f64, corrections: &[astro::Correction]) -> f64 {
        let a = astro::at(unix);
        let sum: f64 = self
            .constituents
            .iter()
            .zip(corrections)
            .map(|(c, n)| {
                let angle = c.def.argument(&a) + n.u - c.phase_deg;
                n.f * c.amplitude * angle.to_radians().cos()
            })
            .sum();
        self.mean + sum
    }

    /// The highs and lows from `from` to `to` (unix seconds), found by stepping and then
    /// narrowing each turning point to a few seconds.
    ///
    /// Each look uses one year's nodal corrections throughout, so the small step in
    /// [`Harmonic::value`] at the New Year is never taken for a turning point (it was, at about
    /// one station in ten; the reported height is still [`Harmonic::value`]'s).
    pub fn turns(&self, from: f64, to: f64) -> Vec<Turn> {
        const STEP: f64 = 600.0;
        let mut out: Vec<Turn> = Vec::new();
        let mut t = from;
        let mut year = astro::mid_year(t);
        let mut nodal = self.corrections(year);
        let (mut a, mut b) = (
            self.value_with(t - STEP, &nodal),
            self.value_with(t, &nodal),
        );
        while t <= to + STEP {
            let this_year = astro::mid_year(t);
            if this_year != year {
                year = this_year;
                nodal = self.corrections(year);
                a = self.value_with(t - STEP, &nodal);
                b = self.value_with(t, &nodal);
            }
            let c = self.value_with(t + STEP, &nodal);
            // b is a turning point when it is above (or below) both neighbours.
            if (b > a && b >= c) || (b < a && b <= c) {
                let high = b > a;
                let (mut lo, mut hi) = (t - STEP, t + STEP);
                // Golden-section search for the extreme within the three samples.
                let g = 0.381_966;
                for _ in 0..30 {
                    let (x1, x2) = (lo + g * (hi - lo), hi - g * (hi - lo));
                    let (h1, h2) = (self.value_with(x1, &nodal), self.value_with(x2, &nodal));
                    if (h1 > h2) == high {
                        hi = x2;
                    } else {
                        lo = x1;
                    }
                }
                let when = (lo + hi) / 2.0;
                if when >= from && when <= to {
                    let turn = Turn {
                        unix: when,
                        value: self.value(when),
                        high,
                    };
                    // Highs and lows take turns on a smooth curve, so two highs (or lows) in a
                    // row come only from either side of the New Year: one turn seen twice, or a
                    // tiny wiggle at a nearly flat tide that the step moved. Keep the greater.
                    match out.last_mut() {
                        Some(last) if last.high == high => {
                            if (turn.value > last.value) == high {
                                *last = turn;
                            }
                        }
                        _ => out.push(turn),
                    }
                }
            }
            a = b;
            b = c;
            t += STEP;
        }
        out
    }
}
