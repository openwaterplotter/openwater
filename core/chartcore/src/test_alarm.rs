//! The test alarm: Test on Settings, Alarms sounds the alarm a few seconds later, as a real one
//! sounds, so the sailor can leave the app or turn the screen off and check they can hear it
//! (and set the phone's alarm volume). Silenced like any alarm, and over by itself after a
//! minute. Apart from the countdown timer, so a test never changes a timer set on a dashboard.
//! Kept in memory only.

use serde::Serialize;

/// How long after Test it sounds.
pub const DELAY_S: f64 = 5.0;
/// How long it sounds at most, unsilenced.
const MOST_S: f64 = 60.0;

#[derive(Debug, Default)]
pub struct TestAlarm {
    /// When it sounds, unix seconds; none: no test.
    sounds_at: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TestView {
    /// Seconds until it sounds (0 once it does).
    pub left_s: f64,
    pub sounding: bool,
}

impl TestAlarm {
    pub fn start(&mut self, now: f64) {
        self.sounds_at = Some(now + DELAY_S);
    }

    /// Silenced, or cancelled before it sounds: over.
    pub fn stop(&mut self) {
        self.sounds_at = None;
    }

    /// One past its minute is over. On the core's timer (`lib.rs` `advance`).
    pub fn advance(&mut self, now: f64) {
        if self.sounds_at.is_some_and(|at| now >= at + MOST_S) {
            self.sounds_at = None;
        }
    }

    /// The test now, if there is one. Changes nothing.
    pub fn view(&self, now: f64) -> Option<TestView> {
        let at = self.sounds_at?;
        if now >= at + MOST_S {
            return None;
        }
        Some(TestView {
            left_s: (at - now).max(0.0),
            sounding: now >= at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sounds_after_the_delay_until_stopped_or_a_minute() {
        let mut t = TestAlarm::default();
        assert_eq!(t.view(100.0), None);
        t.start(100.0);
        let v = t.view(102.0).unwrap();
        assert!(!v.sounding && (v.left_s - 3.0).abs() < 1e-9);
        assert!(t.view(105.0).unwrap().sounding);
        t.stop();
        assert_eq!(t.view(106.0), None);
        t.start(200.0);
        assert!(t.view(264.0).unwrap().sounding);
        assert_eq!(t.view(265.0), None);
    }
}
