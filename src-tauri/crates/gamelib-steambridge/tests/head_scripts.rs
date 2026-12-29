//! The before and after scripts of a bridged Play (quick 261229-txd): the before script is the last step before the launch
//! op, one that cannot be started ends the launch, and a launch the op did not start gets its after script.

// The head rig seeds its tree with unix modes and links, as in every other binary that uses it.
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::sync::atomic::Ordering;

use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::head::run::{run, HeadOptions, HeadOutcome};

fn play(before_fails: bool) -> (HeadOutcome, Vec<(&'static str, usize)>, u32) {
    let case = head_rig::case_named(head_rig::TRACER);
    let rig = head_rig::rig(&case, Shutdown::new());
    rig.ops.before_fails.store(before_fails, Ordering::SeqCst);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    let outcome = runtime.block_on(run(&rig.ctx, &rig.app_id, HeadOptions::default()));
    let calls = rig.ops.scripts.lock().unwrap().clone();
    let launches = rig.ops.switches.launch_calls.load(Ordering::SeqCst);
    (outcome, calls, launches)
}

#[test]
fn the_before_script_runs_once_right_before_the_launch_op() {
    let (outcome, calls, launches) = play(false);
    assert!(outcome.started());
    assert_eq!(calls, [("before", 0)]);
    assert_eq!(launches, 1);
}

#[test]
fn a_before_script_that_cannot_start_ends_the_launch() {
    let (outcome, calls, launches) = play(true);
    assert_eq!(outcome, HeadOutcome::NotStarted);
    assert_eq!(calls, [("before", 0)], "no after script is due");
    assert_eq!(launches, 0);
}
