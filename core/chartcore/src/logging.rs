//! The core's log: what went wrong in the background, kept for bug reports.
//!
//! Code anywhere in the core writes with the `log` crate's macros (`log::warn!`,
//! `log::error!`). The last [`KEPT`] lines are held in memory and added to a saved report
//! ([`crate::system::save_report`]); each also goes to stderr, which a desktop shell started
//! from a terminal shows. Other crates' messages are kept from warnings up, the core's from
//! information up.
//!
//! The log goes into reports the user sends, so messages say what failed, not where: no file
//! paths (they hold the user's name), positions or network names.
//!
//! A panic anywhere in the process is logged too ([`init`] installs a panic hook), with where
//! it happened, before the usual message: a command or a call from a shell that panics is
//! caught and the core carries on, so the log is where it shows.

use std::collections::VecDeque;
use std::sync::{Mutex, Once};

use log::{Level, LevelFilter, Log, Metadata, Record};

/// How many lines are kept.
const KEPT: usize = 400;

/// The longest a kept line may be, in characters; the rest is cut.
const LONGEST: usize = 500;

static LOGGER: CoreLog = CoreLog {
    lines: Mutex::new(VecDeque::new()),
};

struct CoreLog {
    lines: Mutex<VecDeque<String>>,
}

impl Log for CoreLog {
    fn enabled(&self, meta: &Metadata) -> bool {
        let floor = if meta.target().starts_with("chartcore") {
            Level::Info
        } else {
            Level::Warn
        };
        meta.level() <= floor
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = one_line(format!(
            "{} {} {}: {}",
            crate::system::utc_stamp(),
            record.level(),
            record.target(),
            record.args()
        ));
        eprintln!("{line}");
        // A panic while the lock was held poisons it; the lines are still good, so take them
        // anyway (as `crate::lock` does).
        keep(
            &mut self.lines.lock().unwrap_or_else(|p| p.into_inner()),
            line,
        );
    }

    fn flush(&self) {}
}

/// `text` on one line (a panic's message comes on a line of its own after where it was), cut
/// to [`LONGEST`].
fn one_line(text: String) -> String {
    let mut line = text.replace(['\r', '\n'], " ");
    if let Some((cut, _)) = line.char_indices().nth(LONGEST) {
        line.truncate(cut);
    }
    line
}

/// Add `line` to `lines`, dropping the oldest past [`KEPT`].
fn keep(lines: &mut VecDeque<String>, line: String) {
    if lines.len() >= KEPT {
        lines.pop_front();
    }
    lines.push_back(line);
}

/// Start the log and the panic hook. Only the first call does anything, so every
/// [`crate::Core::start`] may call it.
pub fn init() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // Fails only if the program (a test harness, a shell) has its own logger already:
        // then messages go there instead.
        if log::set_logger(&LOGGER).is_ok() {
            log::set_max_level(LevelFilter::Info);
        }
        let earlier = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let name = thread.name().unwrap_or("unnamed");
            // The message and where it happened, e.g. "panicked at core/x.rs:10:5: ...".
            log::error!(target: "chartcore::panic", "thread {name} {info}");
            earlier(info);
        }));
    });
}

/// The kept lines, oldest first, one per line.
pub fn recent() -> String {
    let lines = LOGGER.lines.lock().unwrap_or_else(|p| p.into_inner());
    lines.iter().fold(String::new(), |mut all, line| {
        all.push_str(line);
        all.push('\n');
        all
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_one_line_cut_and_dropped_oldest_first() {
        assert_eq!(one_line("at x.rs:1:\nboom\r\n".into()), "at x.rs:1: boom  ");
        let long = one_line("é".repeat(LONGEST * 2));
        assert_eq!(long.chars().count(), LONGEST);
        let mut lines = VecDeque::new();
        for i in 0..=KEPT {
            keep(&mut lines, format!("line {i}"));
        }
        assert_eq!(lines.len(), KEPT);
        assert_eq!(lines.front().map(String::as_str), Some("line 1"));
        assert_eq!(
            lines.back().map(String::as_str),
            Some(&*format!("line {KEPT}"))
        );
    }

    #[test]
    fn only_the_cores_information_is_kept() {
        let meta = |level, target| Metadata::builder().level(level).target(target).build();
        assert!(LOGGER.enabled(&meta(Level::Info, "chartcore::tracks")));
        assert!(!LOGGER.enabled(&meta(Level::Debug, "chartcore::tracks")));
        assert!(LOGGER.enabled(&meta(Level::Warn, "rustls::client")));
        assert!(!LOGGER.enabled(&meta(Level::Info, "rustls::client")));
    }

    #[test]
    fn a_panic_is_logged_with_where_it_happened() {
        init();
        let caught = std::panic::catch_unwind(|| panic!("a test panic"));
        assert!(caught.is_err());
        let kept = recent();
        let line = kept.lines().find(|l| l.contains("a test panic")).unwrap();
        assert!(line.contains("ERROR chartcore::panic"), "{line}");
        assert!(line.contains("logging.rs"), "{line}");
    }
}
