//! `run_exit_helpers` against real children (96.4 D-964-07): short Helper-class processes started by
//! an exit drain, which runs after the app-wide shutdown token is cancelled. Every child's
//! environment is built from a `FakeHome` (convention 2). Each test names its own label, so the
//! `ChildSet` assertions cannot see another test's children.
#![cfg(unix)]

use gamelib_proc::children;
use gamelib_proc::probe::group_alive;
use gamelib_proc::spawn::{run_exit_helpers, ExitHelperEnd, ExitHelperRun};
use gamelib_testutil::FakeHome;
use std::process::Command;
use std::time::{Duration, Instant};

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

#[test]
fn exit_helpers_run_concurrently() {
    const LABEL: &str = "exit-run-concurrent";
    let home = FakeHome::new("gamelib-exit-run-");
    let cmds = (0..3).map(|_| sh(&home, "sleep 0.4")).collect();
    let started = Instant::now();
    let runs = run_exit_helpers(cmds, LABEL, Duration::from_secs(2));
    let took = started.elapsed();
    assert_eq!(runs.len(), 3, "{runs:?}");
    for run in &runs {
        assert_eq!(run.end, ExitHelperEnd::Exited(Some(0)), "{runs:?}");
    }
    assert!(
        took < Duration::from_millis(1000),
        "three 0.4 s helpers took {took:?}: they ran one after another"
    );
}

#[test]
fn an_overrunning_exit_helper_is_ended_with_its_group_inside_the_bound() {
    const LABEL: &str = "exit-run-overrun";
    let home = FakeHome::new("gamelib-exit-run-");
    let started = Instant::now();
    let runs = run_exit_helpers(
        vec![sh(&home, "sleep 30 & sleep 30")],
        LABEL,
        Duration::from_millis(400),
    );
    let took = started.elapsed();
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].end, ExitHelperEnd::Overran, "{runs:?}");
    assert!(
        took < Duration::from_millis(650),
        "the call took {took:?} against a 400 ms bound"
    );
    let pid = runs[0].pid.expect("the helper started");
    assert!(
        !group_alive(pid),
        "the backgrounded grandchild outlived the call"
    );
    assert_eq!(left_in_child_set(LABEL), 0);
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
    let cmd = sh(&home, "sleep 0.3");
    let call =
        std::thread::spawn(move || run_exit_helpers(vec![cmd], LABEL, Duration::from_secs(2)));
    // The call is inside its 0.3 s sleep and holds its registrant by now.
    std::thread::sleep(Duration::from_millis(100));
    let still_running = gamelib_core::shutdown::global().drain(Duration::ZERO);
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
