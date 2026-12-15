//! A quit with an install finish owed, and another install blocked mid-depot, drains inside the exit budget and
//! holds nothing (95.2-10: SC2, D-03, T-95.2-20, research Pitfall 2).
//!
//! The owed finish holds a `steambridge-install-finish` registrant until it is sent (D-03). Left alone, a quit
//! during the TypeScript DRM tail would stall the drain to its deadline and be named as an overrun. The record's
//! watch settles it as the quit begins: the finalized marker, exactly one more `done`, no toast, the registrant
//! dropped. A cancelled `global()` token cannot be reset, so this is the only test of this binary (the
//! `shutdown.rs` shape).
//!
//! Driven the way the shell drives it: `ops::dispatch("steambridge_install", ...)` over an install context whose
//! shutdown is the global one. App A's install runs to its owed finish; app B's blocks in the depot until the token
//! is cancelled and then answers `abort`, as the real depot does on a quit. The test cancels `global()` and drains
//! with the budget's drain share, then proves the drain returned inside the bound with nothing held, A got one
//! more `done` and no toast, B's op answered, and a finish for A afterwards answers false and sends nothing.
#![cfg(unix)]

mod install_ports;

use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_steambridge::install::finish::{owed_count, owed_count_for};
use gamelib_steambridge::install::{self, FinishArgs};
use gamelib_steambridge::ops;
use install_ports::{bridge_ctx, install_call, Rec};
use serde_json::json;

const OWED_APP: &str = "720001";
const BLOCKED_APP: &str = "720002";

#[test]
fn a_quit_with_a_finish_owed_and_an_install_mid_depot_drains_inside_the_budget_holding_nothing() {
    let (entered_tx, entered_rx) = channel::<()>();
    let entered = Mutex::new(entered_tx);
    let rec = Rec::new(Box::new(move |args| {
        if args["appId"].as_str() == Some(BLOCKED_APP) {
            let _ = entered.lock().unwrap().send(());
            // The depot's own behaviour on a quit: it ends when the token is cancelled, as an abort.
            while !global().token().is_cancelled() {
                std::thread::sleep(Duration::from_millis(5));
            }
            return Ok(json!({ "result": { "status": "abort" } }));
        }
        Ok(json!({ "result": { "status": "done" } }))
    }));
    let ctx = Arc::new(rec.ctx(global().clone()));
    install::install_for_test(ctx.clone());
    let bridge = bridge_ctx(global().clone());

    // App A runs to its owed finish: the op answered and the install now waits on the TypeScript DRM tail.
    let answer = ops::dispatch(
        "steambridge_install",
        Some(&bridge),
        &[install_call(OWED_APP)],
    )
    .expect("the install answered");
    assert_eq!(answer["result"]["status"], json!("done"), "{answer}");
    assert_eq!(owed_count_for(OWED_APP), 1, "the finish is owed");
    assert_eq!(rec.dones(OWED_APP), 0, "no terminal frame yet");

    // App B is blocked mid-depot on the op's own thread.
    let blocked = {
        let bridge = bridge.clone();
        std::thread::spawn(move || {
            ops::dispatch(
                "steambridge_install",
                Some(&bridge),
                &[install_call(BLOCKED_APP)],
            )
        })
    };
    entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the second install never reached the depot");

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    let started = Instant::now();
    let left = global().drain(ExitBudget::DEFAULT.drain_budget());
    let elapsed = started.elapsed();
    assert!(
        left.is_empty(),
        "work was still registered at the exit deadline: {left:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // B's op answered (an abort: a user cancel, never a failure) and sent no frame of its own.
    let blocked = blocked
        .join()
        .expect("the blocked op thread")
        .expect("the blocked op answered");
    assert_eq!(blocked["result"]["status"], json!("abort"), "{blocked}");
    assert_eq!(rec.dones(BLOCKED_APP), 0);

    // A was settled by the quit: the marker set, exactly one more `done`, no toast, and nothing owed.
    assert_eq!(rec.dones(OWED_APP), 1, "{:?}", rec.statuses(OWED_APP));
    assert_eq!(rec.finalized(OWED_APP).last(), Some(&true));
    assert_eq!(rec.toast_count(), 0, "a quit shows no finished toast");
    assert_eq!(owed_count(), 0);

    // The finish that arrives later (the TypeScript tail ended after the quit) finds nothing and sends nothing.
    let frames = rec.statuses(OWED_APP).len();
    let late = install::finish_op_with(
        &ctx,
        &FinishArgs {
            app_id: OWED_APP.to_string(),
        },
    );
    assert_eq!(late, Ok(json!({ "sent": false })));
    assert_eq!(rec.statuses(OWED_APP).len(), frames);
    assert_eq!(rec.dones(OWED_APP), 1);
    assert_eq!(rec.toast_count(), 0);

    // No registrant remains.
    assert!(global().drain(Duration::ZERO).is_empty());
}
