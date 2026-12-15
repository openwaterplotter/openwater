//! The one clock calculated values read (docs/10 §10.7): the real time plus the time slider's offset
//! (FR-UI-013). Alarms and logs keep to the real time and never use this. The offset isn't saved,
//! so it's 0 at each start.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::Shared;

/// How far the timeline goes: as good as forever ahead for a plan, a year; back, a day at most:
/// the screens let it go back only as far as a graph's history reaches, and only on a dashboard
/// with one, else never before now.
const EARLIEST_S: f64 = -86_400.0;
const LATEST_S: f64 = 365.0 * 86_400.0;

/// The real time, unix seconds: for what doesn't follow the Clock, such as when a trip can leave.
pub fn real_unix() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// A timer that ticks every `period`. A tick missed while the computer slept (or a step ran
/// long) is skipped, not made up: tokio's default fires every missed tick at once, so a night
/// asleep came back as thousands of ticks in a row.
pub fn every(period: std::time::Duration) -> tokio::time::Interval {
    let mut timer = tokio::time::interval(period);
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    timer
}

/// The time shown, in unix seconds.
pub fn now_unix(shared: &Shared) -> f64 {
    real_unix() + shared.clock_offset_s
}

/// Show the time `seconds` from now, within the slider's range. Nonsense is ignored.
pub fn shift(shared: &mut Shared, seconds: f64) {
    if seconds.is_finite() {
        shared.clock_offset_s = seconds.clamp(EARLIEST_S, LATEST_S);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A paused clock moves only when told to (or when everything waits on a timer), so an hour
    // passes at once.
    #[tokio::test(start_paused = true)]
    async fn a_timer_skips_what_it_missed_while_asleep() {
        let period = std::time::Duration::from_secs(1);
        let mut timer = every(period);
        timer.tick().await; // the first tick is at once
        tokio::time::advance(std::time::Duration::from_secs(3600)).await;
        timer.tick().await; // the late tick
        // The next is a whole period away, not the 3599 missed ones in a row.
        let next = tokio::time::timeout(period / 2, timer.tick()).await;
        assert!(next.is_err());
    }

    #[test]
    fn the_offset_moves_the_clock_within_its_range() {
        let mut s = Shared::default();
        let real = now_unix(&s);
        shift(&mut s, 3600.0);
        assert!((now_unix(&s) - real - 3600.0).abs() < 5.0);
        shift(&mut s, 1e12);
        assert_eq!(s.clock_offset_s, LATEST_S);
        shift(&mut s, -1e12);
        assert_eq!(s.clock_offset_s, EARLIEST_S);
        shift(&mut s, f64::NAN);
        assert_eq!(s.clock_offset_s, EARLIEST_S);
    }
}
