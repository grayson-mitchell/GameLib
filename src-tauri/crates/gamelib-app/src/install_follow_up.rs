//! The follow-up passes after a window focus: one focus is followed by a bounded series of install-state passes, so a
//! game Steam finishes removing after the focus pass loses its installed badge without a second focus. The focus pass
//! alone reads the disk once, and a removal still in progress at that instant was not looked at again until the next
//! focus.
//!
//! No uninstall poll covers three cases, and these passes are for them: an uninstall started in Steam, a hand-over
//! the poll gave up on after two minutes without seeing activity, and a hand-over that was running when GameLib was
//! closed.
//!
//! The schedule is fixed offsets from the focus. It does not rest on Steam's uninstalling flag: whether Steam writes
//! that bit to the manifest on disk is not proven, so those passes come whether or not it is ever seen. While a pass
//! does see it, the next one comes sooner, for a limited time: a flag stuck in a manifest does not keep a run going.
//!
//! This is a loop over a port. The crate still has no clock, thread or timer: the port says how long it is since the
//! focus, and the shell (`steam_reconcile.rs`) owns every wait and every way of ending one.

use std::time::Duration;

/// The fixed follow-up passes, each this long after the focus.
const FOLLOW_UPS: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_secs(60),
];

/// While the uninstalling flag is seen, the next pass comes this long after the last.
const RECHECK: Duration = Duration::from_secs(3);

/// No recheck for the flag is later than this long after the focus.
const RECHECK_UNTIL: Duration = Duration::from_secs(180);

/// What one pass saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassSeen {
    /// The titles the pass was asked about.
    pub titles: usize,
    /// The entries it changed.
    pub changed: usize,
    /// The appIds it saw with Steam's uninstalling flag.
    pub uninstalling: Vec<String>,
    /// Every step ran and no root's read failed.
    pub complete: bool,
    /// A read was given up on because it did not return in time. It still holds its thread.
    pub stalled: bool,
}

/// How a wait ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// Its time came.
    Due,
    /// A newer focus took over, or exit has begun.
    Over,
}

/// What the run calls.
pub trait FocusPort {
    /// How long it is since the focus that started this run.
    fn since_focus(&self) -> Duration;
    /// Waits until `after_focus` past that focus, or until the run is over.
    fn wait_until(&self, after_focus: Duration) -> Wait;
    /// One install-state pass. `None`: another pass was running, exit began, or it failed (already logged).
    fn pass(&self) -> Option<PassSeen>;
    fn log(&self, message: &str);
}

/// The line for one pass: `after` is when a follow-up began, `None` for the focus pass.
fn line(after: Option<Duration>, seen: &PassSeen) -> String {
    let after = after.map_or_else(String::new, |since| format!(" +{} s", since.as_secs()));
    let uninstalling = if seen.uninstalling.is_empty() {
        "none".to_string()
    } else {
        seen.uninstalling.join(", ")
    };
    let incomplete = if seen.complete { "" } else { " (incomplete)" };
    format!(
        "Steam: focus reconcile{after}: {} titles, {} changed, uninstalling: {uninstalling}{incomplete}",
        seen.titles, seen.changed
    )
}

/// What a run keeps between its passes.
#[derive(Default)]
struct Seen {
    /// Whether the flag was there when last known.
    flagged: bool,
    /// The appIds of the last line written.
    written: Vec<String>,
}

impl Seen {
    /// A complete pass says where the flag is now; one that is not complete can only add to what is known.
    fn note(&mut self, pass: &PassSeen) {
        let flagged = !pass.uninstalling.is_empty();
        self.flagged = flagged || (self.flagged && !pass.complete);
    }

    fn write(&mut self, port: &impl FocusPort, after: Option<Duration>, pass: PassSeen) {
        port.log(&line(after, &pass));
        self.written = pass.uninstalling;
    }

    /// When the next pass is due, this long after the focus: a recheck while the flag is there, else the first fixed
    /// offset still ahead (one a slow pass ran past is not made up).
    fn next(&self, since: Duration) -> Option<Duration> {
        Some(since + RECHECK)
            .filter(|at| self.flagged && *at <= RECHECK_UNTIL)
            .or_else(|| FOLLOW_UPS.into_iter().find(|offset| *offset > since))
    }
}

/// One focus's run: the focus pass at once, then a pass at each time [`Seen::next`] names. It ends when none is left,
/// when a wait answers [`Wait::Over`], when a pass finds no titles to follow, or when a pass stalls: the read it gave
/// up on keeps a thread of a small pool until the disk answers, and another pass would add one more.
///
/// The focus pass always writes its line. A follow-up writes one when it changed something, or when the appIds it saw
/// uninstalling are not those of the last line. A pass that did not run leaves what is known as it was.
pub fn run_focus(port: &impl FocusPort) {
    let mut seen = Seen::default();
    if let Some(pass) = port.pass() {
        if pass.titles == 0 {
            return;
        }
        seen.note(&pass);
        let stalled = pass.stalled;
        seen.write(port, None, pass);
        if stalled {
            return;
        }
    }
    while let Some(next) = seen.next(port.since_focus()) {
        if port.wait_until(next) == Wait::Over {
            return;
        }
        let began = port.since_focus();
        if let Some(pass) = port.pass() {
            if pass.titles == 0 {
                return;
            }
            seen.note(&pass);
            let stalled = pass.stalled;
            if pass.changed > 0 || pass.uninstalling != seen.written {
                seen.write(port, Some(began), pass);
            }
            if stalled {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    /// One installed title in a library, on a clock that only the waits and the passes move.
    struct Fake {
        clock: Cell<Duration>,
        /// When the title's manifest goes; `None`: it stays.
        gone_at: Option<Duration>,
        installed: Cell<bool>,
        /// Whether the manifest carries the uninstalling flag for as long as it is there.
        flag: bool,
        /// What the first passes answer, in order; the passes after them read the manifest.
        script: RefCell<VecDeque<Option<PassSeen>>>,
        titles: usize,
        complete: bool,
        /// How long the focus pass takes.
        first_pass_takes: Duration,
        /// Whether the focus pass does not run.
        first_pass_skipped: bool,
        /// How many waits come due before one answers `Over`.
        waits_due: usize,
        waits: Cell<usize>,
        /// When each pass began.
        passes: RefCell<Vec<u64>>,
        lines: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new() -> Fake {
            Fake {
                clock: Cell::new(Duration::ZERO),
                gone_at: None,
                installed: Cell::new(true),
                flag: false,
                script: RefCell::new(VecDeque::new()),
                titles: 1,
                complete: true,
                first_pass_takes: Duration::ZERO,
                first_pass_skipped: false,
                waits_due: usize::MAX,
                waits: Cell::new(0),
                passes: RefCell::new(Vec::new()),
                lines: RefCell::new(Vec::new()),
            }
        }

        fn run(self) -> (Vec<u64>, Vec<String>) {
            run_focus(&self);
            (self.passes.into_inner(), self.lines.into_inner())
        }
    }

    impl FocusPort for Fake {
        fn since_focus(&self) -> Duration {
            self.clock.get()
        }

        fn wait_until(&self, after_focus: Duration) -> Wait {
            assert!(after_focus > self.clock.get(), "a wait for a time gone by");
            if self.waits.get() == self.waits_due {
                return Wait::Over;
            }
            self.waits.set(self.waits.get() + 1);
            self.clock.set(after_focus);
            Wait::Due
        }

        fn pass(&self) -> Option<PassSeen> {
            let began = self.clock.get();
            let first = self.passes.borrow().is_empty();
            self.passes.borrow_mut().push(began.as_secs());
            assert!(self.passes.borrow().len() < 100, "the run does not end");
            if first {
                self.clock.set(began + self.first_pass_takes);
                if self.first_pass_skipped {
                    return None;
                }
            }
            if let Some(scripted) = self.script.borrow_mut().pop_front() {
                return scripted;
            }
            let gone = self.gone_at.is_some_and(|at| began >= at);
            let changed = usize::from(gone && self.installed.replace(false));
            let uninstalling = if self.flag && !gone {
                vec!["440".to_string()]
            } else {
                Vec::new()
            };
            Some(PassSeen {
                titles: self.titles,
                changed,
                uninstalling,
                complete: self.complete,
                stalled: false,
            })
        }

        fn log(&self, message: &str) {
            self.lines.borrow_mut().push(message.to_string());
        }
    }

    #[test]
    fn a_title_removed_after_the_focus_pass_is_found_by_a_follow_up() {
        let mut fake = Fake::new();
        fake.gone_at = Some(secs(6));

        let (passes, lines) = fake.run();

        assert_eq!(passes, [0, 5, 15, 30, 60]);
        assert_eq!(
            lines,
            [
                "Steam: focus reconcile: 1 titles, 0 changed, uninstalling: none",
                "Steam: focus reconcile +15 s: 1 titles, 1 changed, uninstalling: none",
            ]
        );
    }

    #[test]
    fn an_offset_a_slow_pass_ran_past_is_not_made_up() {
        let mut fake = Fake::new();
        fake.first_pass_takes = secs(12);

        assert_eq!(fake.run().0, [0, 15, 30, 60]);
    }

    #[test]
    fn a_focus_pass_that_did_not_run_is_still_followed_up() {
        let mut fake = Fake::new();
        fake.first_pass_skipped = true;

        let (passes, lines) = fake.run();

        assert_eq!(passes, [0, 5, 15, 30, 60]);
        assert!(lines.is_empty());
    }

    #[test]
    fn a_wait_that_is_over_ends_the_run() {
        let mut fake = Fake::new();
        fake.gone_at = Some(secs(6));
        fake.waits_due = 1;

        let (passes, lines) = fake.run();

        assert_eq!(passes, [0, 5]);
        assert_eq!(
            lines,
            ["Steam: focus reconcile: 1 titles, 0 changed, uninstalling: none"]
        );
    }

    #[test]
    fn a_library_with_no_titles_gets_one_quiet_pass() {
        let mut fake = Fake::new();
        fake.titles = 0;

        let (passes, lines) = fake.run();

        assert_eq!(passes, [0]);
        assert!(lines.is_empty());
    }

    #[test]
    fn a_pass_that_is_not_complete_says_so() {
        let mut fake = Fake::new();
        fake.complete = false;
        fake.gone_at = Some(secs(5));

        assert_eq!(
            fake.run().1,
            [
                "Steam: focus reconcile: 1 titles, 0 changed, uninstalling: none (incomplete)",
                "Steam: focus reconcile +5 s: 1 titles, 1 changed, uninstalling: none (incomplete)",
            ]
        );
    }

    fn saw(changed: usize, uninstalling: &[&str], complete: bool) -> Option<PassSeen> {
        Some(PassSeen {
            titles: 1,
            changed,
            uninstalling: uninstalling.iter().map(ToString::to_string).collect(),
            complete,
            stalled: false,
        })
    }

    /// Quick 261229-c3h review WR2-01: a library on a network folder that stopped answering.
    #[test]
    fn a_stalled_pass_ends_the_run() {
        let stalled = |uninstalling| {
            saw(0, uninstalling, false).map(|pass| PassSeen {
                stalled: true,
                ..pass
            })
        };
        let focus = Fake::new();
        focus.script.borrow_mut().push_back(stalled(&[]));
        let (passes, lines) = focus.run();
        assert_eq!(passes, [0]);
        assert_eq!(
            lines,
            ["Steam: focus reconcile: 1 titles, 0 changed, uninstalling: none (incomplete)"]
        );

        // The flag seen before the stall asks for no recheck.
        let later = Fake::new();
        let script = [saw(0, &["440"], true), stalled(&["440"])];
        later.script.borrow_mut().extend(script);
        assert_eq!(later.run().0, [0, 3]);
    }

    #[test]
    fn the_flag_is_rechecked_every_three_seconds_until_the_manifest_goes() {
        let mut fake = Fake::new();
        fake.flag = true;
        fake.gone_at = Some(secs(37));

        let (passes, lines) = fake.run();

        let mut expected: Vec<u64> = (0..=39).step_by(3).collect();
        expected.push(60);
        assert_eq!(passes, expected);
        assert_eq!(
            lines.last().map(String::as_str),
            Some("Steam: focus reconcile +39 s: 1 titles, 1 changed, uninstalling: none")
        );
    }

    #[test]
    fn a_flag_that_never_clears_stops_being_rechecked() {
        let mut fake = Fake::new();
        fake.flag = true;

        let (passes, lines) = fake.run();

        assert_eq!(passes, (0..=180).step_by(3).collect::<Vec<u64>>());
        assert_eq!(
            lines,
            ["Steam: focus reconcile: 1 titles, 0 changed, uninstalling: 440"]
        );
    }

    #[test]
    fn a_missing_or_partial_pass_does_not_forget_the_flag() {
        let fake = Fake::new();
        fake.script.borrow_mut().extend([
            saw(0, &["440"], true),
            // Did not run: the flag is still known.
            None,
            // Not complete and saw none: it can only add, so the flag is still known.
            saw(0, &[], false),
            // Complete and saw none: the flag is gone.
            saw(0, &[], true),
        ]);

        assert_eq!(fake.run().0, [0, 3, 6, 9, 15, 30, 60]);
    }

    #[test]
    fn a_partial_pass_that_sees_the_flag_adds_it() {
        let fake = Fake::new();
        fake.script
            .borrow_mut()
            .extend([saw(0, &[], true), saw(0, &["440"], false)]);

        assert_eq!(fake.run().0, [0, 5, 8, 15, 30, 60]);
    }

    #[test]
    fn a_recheck_writes_a_line_only_for_news() {
        let fake = Fake::new();
        {
            let mut script = fake.script.borrow_mut();
            // The focus pass, then the first sight of the flag.
            script.extend([saw(0, &[], true), saw(0, &["440"], true)]);
            // Ten rechecks with nothing new.
            script.extend(std::iter::repeat_with(|| saw(0, &["440"], true)).take(10));
            // Another title joins, then one entry changes.
            script.extend([saw(0, &["440", "730"], true), saw(1, &["440", "730"], true)]);
        }

        assert_eq!(
            fake.run().1,
            [
                "Steam: focus reconcile: 1 titles, 0 changed, uninstalling: none",
                "Steam: focus reconcile +5 s: 1 titles, 0 changed, uninstalling: 440",
                "Steam: focus reconcile +38 s: 1 titles, 0 changed, uninstalling: 440, 730",
                "Steam: focus reconcile +41 s: 1 titles, 1 changed, uninstalling: 440, 730",
                "Steam: focus reconcile +44 s: 1 titles, 0 changed, uninstalling: none",
            ]
        );
    }
}
