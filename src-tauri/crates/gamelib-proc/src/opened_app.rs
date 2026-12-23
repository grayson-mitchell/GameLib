//! Ends an app that `/usr/bin/open` started for a run.
//!
//! `open` asks macOS to start the app, so the app is a child of launchd: it leads a process group of its own and is
//! no descendant of `open`. No group kill and no walk of the parent chain from the opener finds it, and SIGTERM to
//! `open` leaves it running (measured on macOS 27.2).
//!
//! Which process is ours: the first, by start stamp, that runs from inside the app's bundle and started after the
//! run's tracked leader (`open`, or the wrapper around it) did. A copy the player already had open started earlier,
//! so it is never matched. A second copy started later is not the first, so it is not matched either. Nothing has to
//! be listed before the launch, and the same rule works for a re-adopted run, whose leader stamp is in its record.
//!
//! The signal itself is `kill_tree`'s, which proves the start stamp again before it sends anything.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::diag::diag;
use crate::kill_tree::{
    kill_game_tree, terminate_stamped_pids, KillOutcome, StampedOutcome, StampedPid,
};
use crate::probe;

/// How long to keep looking for an app that has not appeared yet. A Stop can land while `open` is still about to
/// start it: with `open` ended 20 ms after it began, the app still appeared about 20 ms later.
const LATE_APP_LOOK: Duration = Duration::from_millis(500);

/// How often to look again during [`LATE_APP_LOOK`].
const LATE_APP_POLL: Duration = Duration::from_millis(20);

/// Ends the app at `bundle` that was started for the run whose tracked leader carries `opener_stamp`, within
/// `grace` between the polite request and the forced one. When nothing runs from the bundle yet, it looks again for
/// at most half a second, never past `grace`. `true` when this call ended the app.
///
/// `bundle` may come from a launch record on disk, so anything but an absolute path to an `.app` is refused before
/// anything is read.
pub fn end_opened_app(bundle: &Path, opener_stamp: u64, grace: Duration) -> bool {
    if !names_an_app(bundle) {
        diag("opened app: the path is not an app bundle; nothing was signalled");
        return false;
    }
    let began = Instant::now();
    let look = LATE_APP_LOOK.min(grace);
    loop {
        if let Some(app) = find(bundle, opener_stamp) {
            let ended = end(app, grace.saturating_sub(began.elapsed()));
            if ended {
                diag(&format!("opened app {}: ended", app.pid));
            } else {
                diag(&format!("opened app {}: was not ended", app.pid));
            }
            return ended;
        }
        let left = look.saturating_sub(began.elapsed());
        if left.is_zero() {
            diag("opened app: nothing had started");
            return false;
        }
        std::thread::sleep(left.min(LATE_APP_POLL));
    }
}

/// An absolute path whose last component ends in `.app`.
fn names_an_app(bundle: &Path) -> bool {
    bundle.is_absolute()
        && bundle
            .file_name()
            .is_some_and(|name| Path::new(name).extension().is_some_and(|ext| ext == "app"))
}

/// The app of the run, among what runs from inside `bundle` now.
fn find(bundle: &Path, opener_stamp: u64) -> Option<StampedPid> {
    let running: Vec<(u32, u64)> = probe::pids_running_inside(bundle)
        .into_iter()
        .filter(|&pid| pid > 1 && pid != std::process::id())
        .filter_map(|pid| Some((pid, probe::start_time(pid)?)))
        .collect();
    first_started_after(&running, opener_stamp)
}

/// Of `running` as (pid, start stamp), the one with the smallest stamp later than `opener_stamp`.
fn first_started_after(running: &[(u32, u64)], opener_stamp: u64) -> Option<StampedPid> {
    running
        .iter()
        .filter(|&&(_, stamp)| stamp > opener_stamp)
        .min_by_key(|&&(_, stamp)| stamp)
        .map(|&(pid, stamp)| StampedPid { pid, stamp })
}

/// Ends the app's own group when it leads one, as an app launchd started does, and otherwise the one process.
fn end(app: StampedPid, grace: Duration) -> bool {
    if probe::pgid_of(app.pid) == Some(app.pid) {
        return kill_game_tree(app.pid, app.stamp, grace) == KillOutcome::Killed;
    }
    terminate_stamped_pids(&[app], grace, &|| false)
        .iter()
        .any(|(_, outcome)| matches!(outcome, StampedOutcome::Terminated | StampedOutcome::Killed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_process_started_after_the_opener_is_the_one() {
        let running = [(30, 300), (20, 200), (40, 400), (10, 100)];
        assert_eq!(
            first_started_after(&running, 150),
            Some(StampedPid {
                pid: 20,
                stamp: 200
            })
        );
        // An equal stamp is not after the opener.
        assert_eq!(
            first_started_after(&running, 200),
            Some(StampedPid {
                pid: 30,
                stamp: 300
            })
        );
        assert_eq!(first_started_after(&running, 400), None);
        assert_eq!(first_started_after(&[], 0), None);
    }

    #[test]
    fn only_an_absolute_app_bundle_is_looked_at() {
        let absolute = std::env::temp_dir().join("Some.app");
        assert!(names_an_app(&absolute));
        for refused in [
            Path::new("Some.app"),
            Path::new("Applications/Some.app"),
            &std::env::temp_dir(),
            &std::env::temp_dir().join("Some.app/Contents"),
            &std::env::temp_dir().join(".app"),
            &std::env::temp_dir().join("Some.application"),
            Path::new("/"),
            Path::new(""),
        ] {
            assert!(!names_an_app(refused), "{}", refused.display());
        }
        // A refusal answers at once: it never waits for an app to appear.
        let began = Instant::now();
        assert!(!end_opened_app(
            Path::new("Some.app"),
            0,
            Duration::from_secs(10)
        ));
        assert!(began.elapsed() < LATE_APP_LOOK);
    }
}
