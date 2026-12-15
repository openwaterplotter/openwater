//! The countdown timer: one for the boat, set to a length, started, paused and reset from any
//! Timer tile, so every Timer tile counts down the same; at zero it sounds as the other alarms do
//! (alarms.rs, anchor.rs), and silencing one silences it. Real time, never the timeline's Clock
//! (a race start doesn't wait for the slider).
//!
//! Kept in memory: a restart forgets a timer running.

use serde::Serialize;

/// The longest timer: a day.
const MOST_S: f64 = 86_400.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Timer {
    length_s: f64,
    /// Running: when it reaches zero, unix seconds.
    ends: Option<f64>,
    /// Paused (or not started): the seconds left.
    left_s: f64,
    /// It reached zero: sounding until silenced or reset.
    done: bool,
    silenced: bool,
}

impl Default for Timer {
    fn default() -> Self {
        Timer {
            length_s: 300.0,
            ends: None,
            left_s: 300.0,
            done: false,
            silenced: false,
        }
    }
}

/// What the shells show (the state's `timer`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimerView {
    pub length_s: f64,
    pub running: bool,
    /// Running: when it reaches zero (the shell counts down to it between states).
    pub ends_unix: Option<f64>,
    /// The seconds left now.
    pub left_s: f64,
    pub done: bool,
    pub silenced: bool,
}

impl Timer {
    /// A new length: stopped, full. A length that isn't one is ignored.
    pub fn set(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds >= 1.0 {
            self.length_s = seconds.min(MOST_S).round();
            self.reset();
        }
    }

    pub fn start(&mut self, now: f64) {
        if self.ends.is_none() && !self.done && self.left_s > 0.0 {
            self.ends = Some(now + self.left_s);
        }
    }

    pub fn pause(&mut self, now: f64) {
        if let Some(e) = self.ends.take() {
            self.left_s = (e - now).max(0.0);
        }
    }

    /// Back to its length, stopped, quiet.
    pub fn reset(&mut self) {
        *self = Timer {
            length_s: self.length_s,
            left_s: self.length_s,
            ..Timer::default()
        };
    }

    pub fn silence(&mut self) {
        if self.done {
            self.silenced = true;
        }
    }

    /// Reaching zero now? On the core's timer (`lib.rs` `advance`).
    pub fn advance(&mut self, now: f64) {
        if let Some(e) = self.ends
            && now >= e
        {
            self.ends = None;
            self.left_s = 0.0;
            self.done = true;
        }
    }

    #[cfg(test)]
    pub fn sounding(&self) -> bool {
        self.done && !self.silenced
    }

    /// The timer at `now`: at zero once its end has passed, even before [`Timer::advance`] has
    /// seen it. Changes nothing.
    pub fn view(&self, now: f64) -> TimerView {
        let ended = self.ends.is_some_and(|e| now >= e);
        TimerView {
            length_s: self.length_s,
            running: self.ends.is_some() && !ended,
            ends_unix: if ended { None } else { self.ends },
            left_s: match self.ends {
                _ if ended => 0.0,
                Some(e) => (e - now).max(0.0),
                None => self.left_s,
            },
            done: self.done || ended,
            silenced: self.silenced,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_down_pauses_and_sounds_at_zero() {
        let mut t = Timer::default();
        t.set(60.0);
        t.start(1000.0);
        assert_eq!(t.view(1030.0).left_s, 30.0);
        t.pause(1030.0);
        // Paused: no time passes.
        assert_eq!(t.view(1100.0).left_s, 30.0);
        t.start(1100.0);
        let v = t.view(1131.0);
        assert!(v.done && !v.running && v.left_s == 0.0);
        // Shown at zero at once; sounding from the core's next look.
        assert!(!t.sounding());
        t.advance(1131.0);
        assert!(t.sounding());
        t.silence();
        assert!(!t.sounding());
        t.reset();
        let v = t.view(1200.0);
        assert!(!v.done && v.left_s == 60.0 && !v.running);
        // Nonsense lengths are ignored.
        t.set(f64::NAN);
        t.set(-5.0);
        assert_eq!(t.view(1200.0).length_s, 60.0);
    }
}
