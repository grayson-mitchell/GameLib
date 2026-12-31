//! What a running watch keeps for the next start, and the boot step that follows a proven game again (quick 261231-fqv).
//!
//! The watch of a Steam launch and the follow of a launch without Steam live in memory only. So that a GameLib that
//! crashed, was force quit or was closed while the game stayed open shows Playing again, each leaves a small record
//! ([`gamelib_launch::game::followed`]): the appId and the pids it saw, each with its start stamp. [`Kept`] decides
//! when a watch thread writes it; [`crate::watch::WatchRegistry`] does the write and the removal. [`resume_games`]
//! reads the records at boot and follows again every game one of whose recorded processes is proven to be the same.
//!
//! **A record is only a claim.** It holds no path, and nothing signals a process on its word: Stop signals only what
//! its own scan of the install folder and of the game's declared launcher finds, as before a restart.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_launch::game::followed::{FollowedGame, FOLLOWED_PIDS};
use gamelib_launch::game::record::{RecordMember, MEMBER_REFRESH_PERIOD};

use crate::ports::LaunchCtx;
use crate::procscan::StampedPid;
use crate::watch::{
    self, FollowKind, Handoff, WatchHandle, WatchHost, WatchOptions, WatchRegistry, WatchStatus,
};
use crate::{direct, ops, steam_log, stop};

/// No record is begun after this long into the boot step.
pub const RESUME_BOOT_BOUND: Duration = Duration::from_secs(2);

/// Whether a record is due: what was `recorded` and when (`written_at`), against what this `look` found. A look that
/// names a pid the record lacks is due, at most every [`MEMBER_REFRESH_PERIOD`], but at once when it names none of the
/// recorded pids. A process that ended is no reason to write, and an empty look never writes.
fn due(
    recorded: &[RecordMember],
    written_at: Option<u64>,
    look: &[RecordMember],
    now_ms: u64,
) -> bool {
    if look.iter().all(|pid| recorded.contains(pid)) {
        return false;
    }
    let none_recorded = !look.iter().any(|pid| recorded.contains(pid));
    none_recorded
        || written_at
            .is_none_or(|at| now_ms.saturating_sub(at) >= MEMBER_REFRESH_PERIOD.as_millis() as u64)
}

/// What a rewrite holds: the look's pids, then the recorded ones that still `answers` their stamp. The second half keeps
/// an open launcher in the record while only the game under the folder is being looked at.
fn merged(
    recorded: &[RecordMember],
    look: &[RecordMember],
    answers: impl Fn(&RecordMember) -> bool,
) -> Vec<RecordMember> {
    let mut next: Vec<RecordMember> = Vec::new();
    let still = recorded.iter().filter(|pid| answers(pid));
    for pid in look.iter().chain(still) {
        if next.len() < FOLLOWED_PIDS && !next.iter().any(|had| had.pid == pid.pid) {
            next.push(*pid);
        }
    }
    next
}

/// A scanned process as a record names it.
pub(crate) fn recorded_pid(pid: &StampedPid) -> RecordMember {
    RecordMember {
        pid: pid.pid,
        stamp: pid.stamp,
    }
}

/// What one watch thread has written of its game, and when.
pub(crate) struct Kept {
    pids: Vec<RecordMember>,
    written_at: Option<u64>,
    /// The processes Steam's log named, each stamped when its line was read.
    named: Vec<RecordMember>,
}

impl Kept {
    /// `recorded` is what the record already holds: a resumed follow's proven pids, else nothing.
    pub(crate) fn new(recorded: &[RecordMember]) -> Kept {
        Kept {
            pids: recorded.to_vec(),
            written_at: None,
            named: Vec::new(),
        }
    }

    /// Stamps the pids Steam's log just named, at once and only now: a pid with no stamp is a process that has ended,
    /// and the number may be another process later. Answers the stamps.
    pub(crate) fn name(&mut self, ctx: &LaunchCtx, pids: Vec<u32>) -> Vec<u64> {
        let mut stamps = Vec::new();
        for pid in pids {
            let Some(stamp) = ctx.kill.stamp_of(pid) else {
                continue;
            };
            stamps.push(stamp);
            self.named.retain(|had| had.pid != pid);
            if self.named.len() < FOLLOWED_PIDS {
                self.named.push(RecordMember { pid, stamp });
            }
        }
        stamps
    }

    /// Takes one look that saw the game up, `found` by its scan plus what Steam's log named, and writes the record when
    /// it is due. `owner` is the watch the look is of.
    pub(crate) fn look(
        &mut self,
        ctx: &LaunchCtx,
        registry: &WatchRegistry,
        app_id: &str,
        owner: Option<&Arc<WatchHandle>>,
        found: &[RecordMember],
    ) {
        if !registry.keeps() {
            return;
        }
        let answers = |pid: &RecordMember| ctx.kill.stamp_of(pid.pid) == Some(pid.stamp);
        self.named.retain(answers);
        let mut look = found.to_vec();
        for named in &self.named {
            if !look.iter().any(|pid| pid.pid == named.pid) {
                look.push(*named);
            }
        }
        let now = ctx.clock.now_ms();
        if !due(&self.pids, self.written_at, &look, now) {
            return;
        }
        let next = merged(&self.pids, &look, answers);
        registry.keep(app_id, owner, &next);
        // A write that failed waits like one that did not.
        self.pids = next;
        self.written_at = Some(now);
    }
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

/// What became of one record.
enum Resumed {
    Followed,
    Removed,
    Left,
}

/// Follows again every recorded game that can be proven to run. The only work before a proof is the read of the
/// records and one stamp look per recorded pid; each follow runs on its own watch thread.
pub fn resume_games(ctx: &LaunchCtx, host: &WatchHost, opts: WatchOptions) -> ResumeReport {
    let begun = Instant::now();
    let mut report = ResumeReport::default();
    for game in host.stop.watches.recorded() {
        let outcome = if ctx.shutting_down() || begun.elapsed() >= RESUME_BOOT_BOUND {
            Resumed::Left
        } else {
            resume_one(ctx, host, opts, &game)
        };
        match outcome {
            Resumed::Followed => report.resumed += 1,
            Resumed::Removed => report.removed += 1,
            Resumed::Left => report.left += 1,
        }
    }
    if report != ResumeReport::default() {
        log::info!(
            "SteamGame.follow: after a restart: {} game(s) followed again, {} record(s) removed, {} left",
            report.resumed,
            report.removed,
            report.left
        );
    }
    report
}

fn resume_one(
    ctx: &LaunchCtx,
    host: &WatchHost,
    opts: WatchOptions,
    game: &FollowedGame,
) -> Resumed {
    let watches = &host.stop.watches;
    let app_id = game.app_id.as_str();
    let forget = || {
        if watches.forget_unproven(app_id) {
            Resumed::Removed
        } else {
            Resumed::Left
        }
    };
    if !ops::valid_app_id(app_id) {
        return forget();
    }
    // A game launched while GameLib starts is not a game to resume.
    if watches.wrote(app_id) || watches.get(app_id).is_some() {
        return Resumed::Left;
    }
    let known: Vec<RecordMember> = game
        .pids
        .iter()
        .copied()
        .filter(|pid| ctx.kill.stamp_of(pid.pid) == Some(pid.stamp))
        .collect();
    if known.is_empty() {
        return forget();
    }
    let Some(folder) = stop::resolve_install_folder(ctx, host.stop.libraries.as_ref(), app_id)
    else {
        return Resumed::Left;
    };
    let handoff = Handoff {
        launcher: direct::declared_launcher(ctx, &folder),
        after_stamp: game.pids.iter().map(|pid| pid.stamp).min(),
        claim_log: steam_log::begin(ctx.files.as_ref(), &ctx.paths.home, ctx.platform, app_id),
        known,
        ..Handoff::default()
    };
    let started = watch::start_follow(
        ctx,
        host,
        app_id,
        &folder,
        FollowKind::Resumed,
        opts,
        handoff,
    );
    match started.status {
        WatchStatus::Started => Resumed::Followed,
        WatchStatus::AlreadyWatching | WatchStatus::NotStarted => Resumed::Left,
    }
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
        assert!(!due(
            &[m(1)],
            Some(1_000),
            &[m(1), m(2)],
            1_000 + PERIOD_MS - 1
        ));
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
