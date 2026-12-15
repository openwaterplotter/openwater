//! Answers to what each chart asks about its own view (docs/10 §10.12): the wind barbs and
//! colors, the current arrows, and the tide its soundings use. Each chart has a view name
//! ([`HOME`] for the Home chart; a dashboard's chart tile has its own), so two charts at
//! different places or zooms each get their own answers instead of overwriting each other's.
//!
//! The work for an answer happens in the background. A newer question from the same chart
//! makes the older one stale: its answer is dropped when it arrives, so a chart never shows
//! barbs for where it was a moment ago. Another chart's questions don't affect it.

use std::collections::{BTreeMap, HashMap};

use serde::{Serialize, Serializer};

/// The Home chart's view name, and the one a command without a view means.
pub const HOME: &str = "home";

/// The view a command names, or [`HOME`]. (`serde(default = ...)` needs a function.)
pub fn home() -> String {
    HOME.to_string()
}

/// One answer per view, of type `T`.
#[derive(Debug)]
pub struct PerView<T> {
    slots: HashMap<String, Slot<T>>,
    /// The last question's number, over all views: each is unique, so a shell seeing a number
    /// change knows there's a new answer even after a view was closed and opened again.
    last: u64,
}

#[derive(Debug)]
struct Slot<T> {
    /// The latest question's number.
    asked: u64,
    answer: Option<T>,
}

// Not derived: that would ask for `T: Default`, which an empty map doesn't need.
impl<T> Default for PerView<T> {
    fn default() -> Self {
        PerView {
            slots: HashMap::new(),
            last: 0,
        }
    }
}

impl<T> PerView<T> {
    /// A new question from `view`: its number. An answer to an older question from the same
    /// view is stale from now on.
    pub fn ask(&mut self, view: &str) -> u64 {
        self.last += 1;
        let seq = self.last;
        self.slots
            .entry(view.to_string())
            .or_insert_with(|| Slot {
                asked: 0,
                answer: None,
            })
            .asked = seq;
        seq
    }

    /// Whether `seq` is still `view`'s latest question (else don't bother working it out).
    pub fn is_latest(&self, view: &str, seq: u64) -> bool {
        self.slots.get(view).is_some_and(|s| s.asked == seq)
    }

    /// The answer to question `seq`, kept if no newer question came from `view` since (and the
    /// view wasn't closed); returns whether it was kept.
    pub fn answer(&mut self, view: &str, seq: u64, answer: T) -> bool {
        match self.slots.get_mut(view) {
            Some(s) if s.asked == seq => {
                s.answer = Some(answer);
                true
            }
            _ => false,
        }
    }

    /// Nothing is showing in `view` (the layer off, or zoomed too far out): its answer goes,
    /// and one being worked out is stale.
    pub fn clear(&mut self, view: &str) {
        self.last += 1;
        if let Some(s) = self.slots.get_mut(view) {
            s.asked = self.last;
            s.answer = None;
        }
    }

    /// Every view's answer is out of date (e.g. a new forecast): all go, and every view asks
    /// again.
    pub fn clear_all(&mut self) {
        for s in self.slots.values_mut() {
            self.last += 1;
            s.asked = self.last;
            s.answer = None;
        }
    }

    /// The chart showing `view` is gone (a dashboard closed): forget it.
    pub fn close(&mut self, view: &str) {
        self.slots.remove(view);
    }

    pub fn get(&self, view: &str) -> Option<&T> {
        self.slots.get(view).and_then(|s| s.answer.as_ref())
    }

    /// Each view's answer, for code that reads them all.
    pub fn answers(&self) -> impl Iterator<Item = (&String, &T)> {
        self.slots
            .iter()
            .filter_map(|(v, s)| s.answer.as_ref().map(|a| (v, a)))
    }
}

/// In the state: `{"home": answer, "dash-1": answer}`, the views that have an answer, in name
/// order (so the state's text doesn't change when nothing did).
impl<T: Serialize> Serialize for PerView<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let sorted: BTreeMap<&String, &T> = self.answers().collect();
        sorted.serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_view_keeps_its_own_answer() {
        let mut p = PerView::default();
        let a = p.ask(HOME);
        let b = p.ask("dash-1");
        assert!(p.answer(HOME, a, "home's"));
        assert!(p.answer("dash-1", b, "the tile's"));
        assert_eq!(p.get(HOME), Some(&"home's"));
        assert_eq!(p.get("dash-1"), Some(&"the tile's"));
    }

    #[test]
    fn a_newer_question_makes_the_older_answer_stale_for_that_view_only() {
        let mut p = PerView::default();
        let old = p.ask(HOME);
        let other = p.ask("dash-1");
        let new = p.ask(HOME);
        assert!(!p.is_latest(HOME, old));
        assert!(!p.answer(HOME, old, 1));
        assert!(p.answer(HOME, new, 2));
        // The tile's question is still its latest.
        assert!(p.answer("dash-1", other, 3));
        assert_eq!((p.get(HOME), p.get("dash-1")), (Some(&2), Some(&3)));
    }

    #[test]
    fn clearing_and_closing() {
        let mut p = PerView::default();
        let a = p.ask(HOME);
        let working = p.ask("dash-1");
        p.answer(HOME, a, 1);
        p.clear(HOME);
        assert_eq!(p.get(HOME), None);
        p.close("dash-1");
        // An answer for a closed view is dropped, not kept for nobody.
        assert!(!p.answer("dash-1", working, 2));
        let b = p.ask(HOME);
        p.answer(HOME, b, 3);
        p.clear_all();
        assert_eq!(p.get(HOME), None);
        // Numbers never repeat, even after a view is closed and opened again.
        assert!(p.ask("dash-1") > b);
    }

    #[test]
    fn in_the_state_only_views_with_an_answer_in_name_order() {
        let mut p = PerView::default();
        let z = p.ask("zebra");
        p.ask("waiting");
        let a = p.ask(HOME);
        p.answer("zebra", z, 1);
        p.answer(HOME, a, 2);
        assert_eq!(
            serde_json::to_string(&p).unwrap(),
            r#"{"home":2,"zebra":1}"#
        );
    }
}
