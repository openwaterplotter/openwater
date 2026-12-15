//! A question asked again and again (a tap, a tide card, a suggested route) whose answers come
//! back from other threads: only the latest asking's answer is kept.

/// The number of the latest asking. Ask, take the number to the worker, and keep its answer
/// only if [`is`](Latest::is) still says yes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Latest(u64);

impl Latest {
    /// A new asking: its number. Answers to every earlier one are now dropped.
    pub(crate) fn ask(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(1);
        self.0
    }

    /// Whether `number` is still the latest asking.
    pub(crate) fn is(self, number: u64) -> bool {
        self.0 == number
    }

    /// The latest asking's number.
    pub(crate) fn number(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_answer_is_kept() {
        let mut asked = Latest::default();
        let first = asked.ask();
        let second = asked.ask();
        assert!(!asked.is(first) && asked.is(second));
        asked.ask(); // the card closed: nothing pending is wanted
        assert!(!asked.is(second));
    }
}
