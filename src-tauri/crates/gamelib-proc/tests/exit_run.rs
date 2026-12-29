//! `run_exit_helpers` against real children (96.4 D-964-07): short Helper-class processes started by
//! an exit drain, which runs after the app-wide shutdown token is cancelled. Every child's
//! environment is built from a `FakeHome` (convention 2). Each test names its own label, so the
//! `ChildSet` assertions cannot see another test's children.
#![cfg(unix)]

use gamelib_proc::children;
use gamelib_proc::probe::group_alive;
use gamelib_proc::spawn::{run_exit_helpers, ExitHelperEnd, ExitHelperRun};
use gamelib_testutil::FakeHome;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The bound for a call that is meant to end by itself. A passing run returns as soon as its markers
/// exist; this only limits how long a broken implementation takes to fail.
const HANG_GUARD: Duration = Duration::from_secs(20);

/// Script lines that wait until `marker` exists. They give up with exit code 1 after at least 30 s,
/// longer than `HANG_GUARD`.
fn wait_for(marker: &Path) -> String {
    format!(
        "i=0\n\
         while [ ! -e '{}' ]; do\n\
         i=$((i+1)); [ \"$i\" -gt 600 ] && exit 1\n\
         sleep 0.05\n\
         done\n",
        marker.display()
    )
}

fn sh(home: &FakeHome, script: &str) -> Command {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", script])
        .env_clear()
        .env("PATH", "/bin:/usr/bin");
    home.apply(&mut cmd);
    cmd
}

fn left_in_child_set(label: &str) -> usize {
    children::global()
        .labels()
        .into_iter()
        .filter(|l| *l == label)
        .count()
}

#[test]
fn an_exit_helper_that_exits_reports_its_code() {
    const LABEL: &str = "exit-run-code";
    let home = FakeHome::new("gamelib-exit-run-");
    let runs = run_exit_helpers(vec![sh(&home, "exit 3")], LABEL, Duration::from_secs(2));
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert!(runs[0].pid.is_some(), "{runs:?}");
    assert_eq!(runs[0].end, ExitHelperEnd::Exited(Some(3)), "{runs:?}");
    assert_eq!(left_in_child_set(LABEL), 0);
}

/// Each helper finishes only after it has seen that the other two started, so run one after another
/// the first could never finish.
#[test]
fn exit_helpers_run_concurrently() {
    const LABEL: &str = "exit-run-concurrent";
    let home = FakeHome::new("gamelib-exit-run-");
    let marks: Vec<PathBuf> = (0..3)
        .map(|i| home.root().join(format!("started-{i}")))
        .collect();
    let cmds = marks
        .iter()
        .map(|mine| {
            let waits: String = marks.iter().map(|other| wait_for(other)).collect();
            sh(&home, &format!(": > '{}'\n{waits}", mine.display()))
        })
        .collect();
    let runs = run_exit_helpers(cmds, LABEL, HANG_GUARD);
    assert_eq!(runs.len(), 3, "{runs:?}");
    for run in &runs {
        assert_eq!(run.end, ExitHelperEnd::Exited(Some(0)), "{runs:?}");
    }
}

/// The short call came back while the same helper was still waiting under a longer bound, so the
/// bound it was handed ended it, not the helper's own end.
#[test]
fn an_overrunning_exit_helper_is_ended_with_its_group_at_its_bound() {
    const LABEL: &str = "exit-run-overrun";
    const LONG: &str = "exit-run-overrun-long";
    let home = FakeHome::new("gamelib-exit-run-");
    let started = home.root().join("started");
    let release = home.root().join("release");
    let script = format!(
        "sleep 60 & bg=$!\n: > '{}'\n{}kill $bg\n",
        started.display(),
        wait_for(&release)
    );
    let same = sh(&home, &script);
    let long = std::thread::spawn(move || run_exit_helpers(vec![same], LONG, HANG_GUARD));
    while !started.exists() && !long.is_finished() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let short = run_exit_helpers(vec![sh(&home, &script)], LABEL, Duration::from_millis(400));
    let group_left = short.first().and_then(|r| r.pid).map(group_alive);
    // Release and join before any assertion, so that a failure leaves nothing waiting.
    let released = std::fs::write(&release, "");
    let long = long.join();
    released.expect("the release marker is written");
    assert_eq!(short.len(), 1, "{short:?}");
    assert_eq!(short[0].end, ExitHelperEnd::Overran, "{short:?}");
    assert_eq!(
        group_left,
        Some(false),
        "the backgrounded grandchild outlived the call"
    );
    assert_eq!(left_in_child_set(LABEL), 0);
    let long = long.expect("the long call did not panic");
    assert_eq!(long.len(), 1, "{long:?}");
    assert_eq!(
        long[0].end,
        ExitHelperEnd::Exited(Some(0)),
        "the same helper, given longer, ran to its own end: {long:?}"
    );
}

#[test]
fn a_command_that_cannot_spawn_answers_spawn_failed_and_the_rest_run() {
    const LABEL: &str = "exit-run-spawn-failed";
    let home = FakeHome::new("gamelib-exit-run-");
    let mut missing = Command::new("/nonexistent/gamelib-exit-run-no-such-program");
    missing.env_clear();
    home.apply(&mut missing);
    let runs = run_exit_helpers(
        vec![missing, sh(&home, "exit 0")],
        LABEL,
        Duration::from_secs(2),
    );
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(
        runs[0],
        ExitHelperRun {
            pid: None,
            end: ExitHelperEnd::SpawnFailed
        }
    );
    assert!(runs[1].pid.is_some(), "{runs:?}");
    assert_eq!(runs[1].end, ExitHelperEnd::Exited(Some(0)), "{runs:?}");
    assert_eq!(left_in_child_set(LABEL), 0);
}

#[test]
fn exit_helpers_hold_a_registrant_and_run_after_the_token_is_cancelled() {
    const LABEL: &str = "exit-run-registrant";
    const LATE: &str = "exit-run-after-cancel";
    let home = FakeHome::new("gamelib-exit-run-");
    let started = home.root().join("started");
    let release = home.root().join("release");
    let script = format!(": > '{}'\n{}", started.display(), wait_for(&release));
    let cmd = sh(&home, &script);
    let call = std::thread::spawn(move || run_exit_helpers(vec![cmd], LABEL, HANG_GUARD));
    // The helper has started and cannot end before the release, so the call is in flight.
    while !started.exists() && !call.is_finished() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let still_running = gamelib_core::shutdown::global().drain(Duration::ZERO);
    std::fs::write(&release, "").expect("the release marker is written");
    assert!(
        still_running.contains(&LABEL),
        "the drain did not name the call: {still_running:?}"
    );
    assert!(gamelib_core::shutdown::global().token().is_cancelled());
    let runs = call.join().expect("the call did not panic");
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].end, ExitHelperEnd::Exited(Some(0)), "{runs:?}");
    // A call that starts after the cancel runs too.
    let late = run_exit_helpers(vec![sh(&home, "exit 4")], LATE, Duration::from_secs(2));
    assert_eq!(late.len(), 1, "{late:?}");
    assert_eq!(late[0].end, ExitHelperEnd::Exited(Some(4)), "{late:?}");
}

#[test]
fn no_exit_helper_is_left_in_the_child_set() {
    const LABEL: &str = "exit-run-child-set";
    let home = FakeHome::new("gamelib-exit-run-");
    let runs = run_exit_helpers(
        vec![
            sh(&home, "exit 0"),
            sh(&home, "sleep 30"),
            Command::new("/nonexistent/gamelib-exit-run-no-such-program"),
        ],
        LABEL,
        Duration::from_millis(500),
    );
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert_eq!(runs[0].end, ExitHelperEnd::Exited(Some(0)), "{runs:?}");
    assert_eq!(runs[1].end, ExitHelperEnd::Overran, "{runs:?}");
    assert_eq!(runs[2].end, ExitHelperEnd::SpawnFailed, "{runs:?}");
    assert_eq!(
        left_in_child_set(LABEL),
        0,
        "{:?}",
        children::global().labels()
    );
}
