//! Subordinate stations: places where NOAA measured the tide for a short time and kept only how
//! it differed from a nearby reference station's. Most small harbors are of this kind (2,242 of
//! NOAA's 3,502 stations). The rule is NOAA's: each high or low of the reference is moved by the
//! station's time offset for highs or for lows, and its height multiplied by a ratio (type "R")
//! or has a fixed amount added (type "F", in feet in NOAA's file). Checked against NOAA's own
//! predictions in `tests/against_noaa.rs`.
//!
//! Between a high and the next low NOAA publishes only the turning points, so heights in between
//! follow a half cosine from one to the next: the usual way to read a tide table.

use crate::{Extreme, Station};

/// How a subordinate station's heights follow its reference's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeightRule {
    /// Height times the number.
    Ratio,
    /// Height plus the number, in metres.
    Fixed,
}

impl HeightRule {
    /// NOAA's letter for it: "R" a ratio, "F" a fixed amount.
    pub fn from_letter(letter: &str) -> Option<HeightRule> {
        match letter {
            "R" => Some(HeightRule::Ratio),
            "F" => Some(HeightRule::Fixed),
            _ => None,
        }
    }
}

/// What a file gives fixed height offsets in: NOAA's own files feet, the app's bundle metres
/// (tools/tides/build-bundle.py converts them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeightUnit {
    Feet,
    Metres,
}

/// One station's offsets for its highs or for its lows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offset {
    /// Minutes later than the reference (negative: earlier).
    pub minutes: f64,
    /// The ratio, or the metres to add (see [`HeightRule`]).
    pub height: f64,
}

impl Offset {
    /// From a file's numbers, checked the same way for every file: both there and
    /// finite, the time within [`MAX_TIDE_OFFSET_MINUTES`]; a fixed height in metres. Err: what
    /// isn't usable, for the file's own error.
    pub fn checked(
        minutes: Option<f64>,
        height: Option<f64>,
        rule: HeightRule,
        unit: HeightUnit,
    ) -> Result<Offset, &'static str> {
        let number = |v: Option<f64>| v.filter(|x| x.is_finite()).ok_or("an offset");
        let minutes = number(minutes)?;
        if minutes.abs() > MAX_TIDE_OFFSET_MINUTES {
            return Err("a time offset");
        }
        let scale = match (rule, unit) {
            (HeightRule::Fixed, HeightUnit::Feet) => 0.3048,
            _ => 1.0,
        };
        Ok(Offset {
            minutes,
            height: number(height)? * scale,
        })
    }
}

/// A subordinate tide station.
#[derive(Debug, Clone, PartialEq)]
pub struct Subordinate {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// The reference station whose predictions this one's follow.
    pub reference_id: String,
    pub rule: HeightRule,
    pub high: Offset,
    pub low: Offset,
}

/// How far either side of a time to look for the highs and lows around it: a tide turns at least
/// every 25 hours even at a diurnal station, plus room for the offsets.
const REACH_S: f64 = 26.0 * 3600.0;

/// The largest time offset believed, in minutes: NOAA's are minutes to a few hours. Far more would
/// make the search for the reference's turning points very long, so a file that says so is refused.
pub const MAX_TIDE_OFFSET_MINUTES: f64 = 24.0 * 60.0;

impl Subordinate {
    fn shift(&self, e: &Extreme) -> Extreme {
        let o = if e.high { self.high } else { self.low };
        Extreme {
            unix: e.unix + o.minutes * 60.0,
            height_m: match self.rule {
                HeightRule::Ratio => e.height_m * o.height,
                HeightRule::Fixed => e.height_m + o.height,
            },
            high: e.high,
        }
    }

    /// The highs and lows from `from` to `to` (unix seconds), from the reference station's.
    pub fn extremes(&self, reference: &Station, from: f64, to: f64) -> Vec<Extreme> {
        let slack = 12.0 * 3600.0 + self.high.minutes.abs().max(self.low.minutes.abs()) * 60.0;
        let mut out: Vec<Extreme> = reference
            .extremes(from - slack, to + slack)
            .iter()
            .map(|e| self.shift(e))
            .filter(|e| e.unix >= from && e.unix <= to)
            .collect();
        out.sort_by(|a, b| a.unix.total_cmp(&b.unix));
        out
    }

    /// The height at `unix`, between the high and low either side of it; none if the reference
    /// gives no turning point on one side (never expected within a day of a real station).
    pub fn height(&self, reference: &Station, unix: f64) -> Option<f64> {
        let around = self.extremes(reference, unix - REACH_S, unix + REACH_S);
        between(&around, unix)
    }

    /// The heights at many times (a day's curve, a time slider): the highs and lows are found
    /// once for the whole span, where [`Subordinate::height`] looks them up for each call and is
    /// about a thousand times slower than a reference station's height.
    pub fn heights(&self, reference: &Station, times: &[f64]) -> Vec<Option<f64>> {
        let from = times.iter().copied().fold(f64::INFINITY, f64::min);
        let to = times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if from > to {
            return Vec::new();
        }
        let around = self.extremes(reference, from - REACH_S, to + REACH_S);
        times.iter().map(|&t| between(&around, t)).collect()
    }
}

/// The height at `unix` on the half cosine between the high and low either side of it, from
/// turning points in order of time.
fn between(around: &[Extreme], unix: f64) -> Option<f64> {
    let next = around.partition_point(|e| e.unix <= unix);
    let before = around.get(next.checked_sub(1)?)?;
    let after = around.get(next)?;
    let fraction = (unix - before.unix) / (after.unix - before.unix);
    Some(
        before.height_m
            + (after.height_m - before.height_m) * (1.0 - (std::f64::consts::PI * fraction).cos())
                / 2.0,
    )
}
