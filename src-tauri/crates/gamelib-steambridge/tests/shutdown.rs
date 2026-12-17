//! The whole shared-redist op, quit by the process-wide shutdown token while an installer runs, leaves no orphan
//! and does no exit-path restore (95.1-03 seam half, 95.1-16 op half: SC2, T-95.1-26, T-95.1-27, Pitfall 4).
//!
//! `ProcWineRunner` runs gamelib-wine's `run_wine_command`, which spawns through gamelib-proc's `SpecProcRunner`
//! (helper class); that runner watches `gamelib_core::shutdown::global()`, and a cancelled token cannot be
//! reset, so this is the only test of this binary (the `gamelib-legendary` `shutdown_stub.rs` shape). The wine
//! context's shutdown is the global one, as in the shell.
//!
//! The op is driven the way the shell drives it: `ops::dispatch("steambridge_redist_install", ...)` on a thread,
//! which holds the `steambridge` registrant for the op, over the production `ProcWineRunner`. The download is
//! scripted to answer one vcredist depot with one entry; the "wine" is a small script that answers `reg` steps at
//! once (so the null display window opens and its marker is written to the ledger) and runs `sleep` for the
//! installer, so the installer is a real long child. The test waits until that child is alive, cancels the token
//! and drains with the budget's drain share, then proves from outside that the drain returned inside the bound with
//! nothing still held, the child no longer exists, the op answered `cancelled`, no `reg` step and no session end
//! ran after the cancel, and the ledger still carries the `displayDriver` marker the next run repairs first.
//!
//! The stand-ins and the setup live in `redist_rig`, shared with `redist_user_cancel.rs` since 95.1-22.
#![cfg(unix)]

mod redist_rig;

use std::fs;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_steambridge::ops;
use gamelib_steambridge::redist::ledger::LEDGER_FILE;
use redist_rig::{find_child, pid_alive, reg_steps, Rig};
use serde_json::json;

#[test]
fn shutdown_during_a_redist_installer_leaves_no_orphan_and_no_exit_path_restore() {
    // The installer's sleep length, this process's own, so `find_child` finds this run's child only.
    let marker = redist_rig::marker("61.7391");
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

    // The op's thread: `ops::dispatch` holds the `steambridge` registrant for the whole op.
    let op = std::thread::spawn(move || {
        ops::dispatch("steambridge_redist_install", Some(&bridge), &[args])
    });

    let pid = find_child(&marker, Duration::from_secs(10)).expect("the installer never started");
    assert!(
        pid_alive(pid),
        "the installer is not running before the exit"
    );
    let reg_before_quit = reg_steps(&log);
    assert!(
        reg_before_quit >= 2,
        "the null display window never opened ({reg_before_quit} reg steps)"
    );
    let marker_on_disk = fs::read_to_string(bottle.join(LEDGER_FILE)).expect("the ledger on disk");
    assert!(
        marker_on_disk.contains("displayDriver"),
        "the window's marker was not written before the switch: {marker_on_disk}"
    );

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    after_cancel.store(true, Ordering::SeqCst);
    global().token().cancel();
    let started = Instant::now();
    let still_held = global().drain(ExitBudget::DEFAULT.drain_budget());
    let elapsed = started.elapsed();

    let answer = op.join().expect("the op thread");
    assert!(
        still_held.is_empty(),
        "work was still registered at the exit deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // No orphan: the installer is gone once the exit drain finished.
    let waited = Instant::now();
    while pid_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the installer (pid {pid}) outlived the shutdown"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let answer = answer.expect("the op answered");
    assert_eq!(answer["status"], json!("cancelled"), "{answer}");

    // The exit path restored nothing and ended no session: no `reg` step and no `wineserver -k` after the
    // cancel, and the marker the next run repairs first is still in the ledger.
    assert_eq!(
        reg_steps(&log),
        reg_before_quit,
        "a reg step ran after the quit"
    );
    assert_eq!(
        engine.kills_after_cancel.load(Ordering::SeqCst),
        0,
        "the session was ended after the quit (ops: {:?})",
        engine.ops.lock().unwrap()
    );
    let ledger = fs::read_to_string(bottle.join(LEDGER_FILE)).expect("the ledger on disk");
    assert!(
        ledger.contains("displayDriver"),
        "the marker was cleared by the exit path: {ledger}"
    );
    assert!(
        !ledger.contains("settled"),
        "a cancelled pass settled: {ledger}"
    );
}
