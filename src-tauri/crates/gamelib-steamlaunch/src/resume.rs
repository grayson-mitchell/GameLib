//! What a running watch keeps for the next start, and the boot step that follows a proven game again (quick 261231-fqv).

use gamelib_launch::game::record::{RecordMember, MEMBER_REFRESH_PERIOD};

use crate::ports::LaunchCtx;
use crate::watch::{WatchHost, WatchOptions};

/// Whether a record is due: what was `recorded` and when (`written_at`), against what this `look` found.
fn due(
    _recorded: &[RecordMember],
    _written_at: Option<u64>,
    _look: &[RecordMember],
    _now_ms: u64,
) -> bool {
    false
}

/// What a rewrite holds.
fn merged(
    _recorded: &[RecordMember],
    _look: &[RecordMember],
    _answers: impl Fn(&RecordMember) -> bool,
) -> Vec<RecordMember> {
    Vec::new()
}

/// What one boot did with the records, as counts only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResumeReport {
    /// Games followed again.
    pub resumed: usize,
    /// Records removed: no recorded process is the one that was recorded, or the appId is none.
    pub removed: usize,
    /// Records left as they were.
    pub left: usize,
}

/// Follows again every recorded game that can be proven to run.
pub fn resume_games(_ctx: &LaunchCtx, _host: &WatchHost, _opts: WatchOptions) -> ResumeReport {
    ResumeReport::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pid: u32) -> RecordMember {
        RecordMember {
            pid,
            stamp: u64::from(pid) + 100,
        }
    }

    const PERIOD_MS: u64 = 5_000;

    #[test]
    fn a_new_pid_waits_for_the_period() {
        assert!(!due(&[m(1)], Some(1_000), &[m(1), m(2)], 1_000 + PERIOD_MS - 1));
        assert!(due(&[m(1)], Some(1_000), &[m(1), m(2)], 1_000 + PERIOD_MS));
    }

    #[test]
    fn a_look_with_no_recorded_pid_does_not_wait() {
        assert!(due(&[m(1)], Some(1_000), &[m(2)], 1_001));
        assert!(due(&[], None, &[m(2)], 1_000));
    }

    /// A process that ended is no reason to write, and an empty look never writes.
    #[test]
    fn a_look_with_nothing_new_is_never_due() {
        assert!(!due(&[m(1), m(2)], Some(1_000), &[m(1)], u64::MAX));
        assert!(!due(&[m(1)], Some(1_000), &[], u64::MAX));
        assert!(!due(&[], None, &[], u64::MAX));
    }

    #[test]
    fn a_rewrite_keeps_a_recorded_pid_that_still_answers_and_drops_one_that_does_not() {
        let next = merged(&[m(1), m(2), m(3)], &[m(4), m(1)], |p| p.pid != 3);
        assert_eq!(next, [m(4), m(1), m(2)]);
        // The same number with another stamp is another process: the old one answers no more.
        let reused = RecordMember { pid: 1, stamp: 7 };
        assert_eq!(merged(&[m(1)], &[reused], |p| *p == reused), [reused]);
    }
}
