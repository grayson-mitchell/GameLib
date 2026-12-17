//! The whole shared-redist op, cancelled by the user while a real installer child runs, ends that child and keeps the
//! user-cancel contract (95.1-22: G-95.1-1, 95.1-REVIEW WR-01, SC2 for the user's cancel).
//!
//! It is its own binary because `shutdown.rs` cancels `gamelib_core::shutdown::global()`, which cannot be reset, and
//! because the redist slot and the tracked-op registry are process-wide. This test never cancels `global()` and never
//! drains it (a drain cancels the token): a user cancel is not a quit.
//!
//! It cancels with `gamelib_steaminstall::ops::cancel_tracked_app`, which is the `steaminstall_cancel` arm's own
//! by-app call; the arm itself needs an `InstallCtx`, which no bridge test builds.
//!
//! The asserts are the user-cancel contract of `src/redist/run.rs`'s module doc, not the quit rules: a user cancel
//! still restores the display on a fresh token (`reg delete`, then `reg query`), clears the ledger's `displayDriver`
//! marker and ends the session, where a quit does none of the three.
//!
//! This proves the common path, where the cancel lands while the child runs. A cancel that lands between the two steps
//! of `ProcWineRunner`'s cancel forward is proven deterministically by the `cancel_forward` unit tests in `src/prod.rs`.
#![cfg(unix)]

mod redist_rig;

use std::fs;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::global;
use gamelib_steambridge::ops;
use gamelib_steambridge::redist::ledger::LEDGER_FILE;
use gamelib_steaminstall::ops::cancel_tracked_app;
use redist_rig::{find_child, pid_alive, reg_steps, steps, Rig};
use serde_json::json;

#[test]
fn a_user_cancel_during_a_redist_installer_ends_the_real_child_and_keeps_the_user_cancel_contract()
{
    // The installer's sleep length, this process's own, so `find_child` finds this run's child only.
    let marker = redist_rig::marker("61.7394");
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let Rig {
        bridge,
        args,
        log,
        bottle,
        engine,
        after_cancel,
    } = redist_rig::rig(&root, &marker);

    let (answered, answers) = std::sync::mpsc::channel();
    let op = std::thread::spawn(move || {
        let answer = ops::dispatch("steambridge_redist_install", Some(&bridge), &[args]);
        let _ = answered.send(answer);
    });

    let pid = find_child(&marker, Duration::from_secs(10)).expect("the installer never started");
    assert!(
        pid_alive(pid),
        "the installer is not running before the user cancel"
    );
    let reg_before_cancel = reg_steps(&log);
    assert!(
        reg_before_cancel >= 2,
        "the null display window never opened ({reg_before_cancel} reg steps)"
    );
    let marker_on_disk = fs::read_to_string(bottle.join(LEDGER_FILE)).expect("the ledger on disk");
    assert!(
        marker_on_disk.contains("displayDriver"),
        "the window's marker was not written before the switch: {marker_on_disk}"
    );

    let steps_before_cancel = steps(&log).len();
    after_cancel.store(true, Ordering::SeqCst);
    assert_eq!(
        cancel_tracked_app(redist_rig::APP_ID),
        1,
        "the run does not hold exactly one tracked op for its app"
    );

    let waited = Instant::now();
    while pid_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "WR-01: the installer (pid {pid}) outlived the user cancel by 5 s; a lost cancel waits for the 300 s \
             installer bound"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let answer = answers
        .recv_timeout(Duration::from_secs(20))
        .expect("the op did not answer within 20 s of the user cancel");
    op.join().expect("the op thread");
    let answer = answer.expect("the op answered");
    assert_eq!(answer["status"], json!("cancelled"), "{answer}");

    assert!(
        !global().token().is_cancelled(),
        "a user cancel cancelled the app's shutdown token"
    );

    let logged = steps(&log);
    assert_eq!(
        logged[steps_before_cancel..],
        ["reg delete", "reg query"],
        "the steps after the cancel are not exactly the display restore (all steps: {logged:?})"
    );
    assert_eq!(
        find_child(&marker, Duration::from_millis(300)),
        None,
        "an installer child is running after the user cancel"
    );
    assert_eq!(
        engine.kills_after_cancel.load(Ordering::SeqCst),
        1,
        "the restore's session end did not run exactly once (ops: {:?})",
        engine.ops.lock().unwrap()
    );
    let ledger = fs::read_to_string(bottle.join(LEDGER_FILE)).expect("the ledger on disk");
    assert!(
        !ledger.contains("displayDriver"),
        "the restore did not clear the marker: {ledger}"
    );
    assert!(
        !ledger.contains("settled"),
        "a cancelled pass settled: {ledger}"
    );

    assert_eq!(
        cancel_tracked_app(redist_rig::APP_ID),
        0,
        "the run's tracked op is still registered after the op answered"
    );
}
