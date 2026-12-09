//! A quit while an update's job runs, while a verify's job runs and while an update finish is owed drains inside
//! the exit budget and holds nothing (95.3-11: the Rust shutdown contract, T-95.3-23).
//!
//! The maintenance ops register with the app-wide shutdown through `track_op` (the op's own token is cancelled
//! when a quit begins) and an owed `Update` finish holds a `steambridge-install-finish` registrant until it is
//! sent (D-03). Left alone a quit during an update's TypeScript DRM tail would stall the drain to its deadline and
//! be named as an overrun. The record's watch settles it as the quit begins: exactly one more `done`, no toast, no
//! `update_invalidate`, the registrant dropped. A cancelled `global()` token cannot be reset, so this is the only
//! test of this binary (the `shutdown_install.rs` shape).
//!
//! Driven the way the shell drives it: `ops::dispatch(...)` over contexts whose shutdown is the global one.
//!
//! - app A's update runs to its owed finish (a committed delta); the TypeScript tail has not called back;
//! - app B's update blocks in the delta job until its token is cancelled, then answers `cancelled`, as the real
//!   job does on a quit;
//! - app C's verify blocks in the verify job the same way.
//!
//! The test cancels `global()` and drains with the budget's drain share, then proves the drain returned inside the
//! bound with nothing held, A got one more `done` and no toast, B answered `abort` with its one `done`, C answered
//! `cancelled` with no frame of its own, nothing is owed, a finish for A afterwards answers `sent: false`, and an
//! op that arrives after the quit answers `steambridge:shutting-down` and calls nothing.
#![cfg(unix)]

mod install_ports;

use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_steambridge::install::finish::{owed_count, owed_count_for};
use gamelib_steambridge::install::{self, FinishArgs};
use gamelib_steambridge::maintenance;
use gamelib_steambridge::maintenance::update::{update_op_with, UpdateArgs};
use gamelib_steambridge::maintenance::verify::{verify_op_with, VerifyArgs};
use gamelib_steambridge::ops::{self, SHUTTING_DOWN};
use install_ports::{
    bridge_ctx, committed_delta, update_call, verify_call, MaintRec, Rec, CALL_UPDATE_JOB,
    CALL_VERIFY_JOB,
};
use serde_json::json;

const OWED_APP: &str = "730001";
const BLOCKED_UPDATE_APP: &str = "730002";
const BLOCKED_VERIFY_APP: &str = "730003";
const LATE_APP: &str = "730004";

/// What the real job does on a quit: it ends when the op's token is cancelled, answering `cancelled`.
fn block_until_cancelled(cancel: &gamelib_steaminstall::plan::CancelToken) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !cancel.is_cancelled() {
        assert!(
            Instant::now() < deadline,
            "the job's token was never cancelled by the quit"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    json!({ "status": "cancelled" })
}

#[test]
fn a_quit_mid_update_mid_verify_and_with_an_update_finish_owed_drains_inside_the_budget_holding_nothing(
) {
    let (update_entered_tx, update_entered_rx) = channel::<()>();
    let (verify_entered_tx, verify_entered_rx) = channel::<()>();
    let update_entered = Mutex::new(update_entered_tx);
    let verify_entered = Mutex::new(verify_entered_tx);
    let maint = MaintRec::new(
        Box::new(move |args, cancel| {
            if args["appId"].as_str() == Some(BLOCKED_UPDATE_APP) {
                let _ = update_entered.lock().unwrap().send(());
                return block_until_cancelled(cancel);
            }
            committed_delta()
        }),
        Box::new(move |_, cancel| {
            let _ = verify_entered.lock().unwrap().send(());
            block_until_cancelled(cancel)
        }),
    );
    let rec = Rec::finishing();
    let ictx = Arc::new(rec.ctx(global().clone()));
    let mctx = Arc::new(maint.ctx());
    install::install_for_test(ictx.clone());
    maintenance::install_for_test(mctx.clone());
    let bridge = bridge_ctx(global().clone());

    // App A's update runs to its owed finish: the op answered and the update now waits on the TypeScript DRM tail.
    let answer = ops::dispatch(
        "steambridge_update",
        Some(&bridge),
        &[update_call(OWED_APP)],
    )
    .expect("the update answered");
    assert_eq!(answer["result"]["status"], json!("done"), "{answer}");
    assert_eq!(owed_count_for(OWED_APP), 1, "the finish is owed");
    assert_eq!(
        rec.statuses(OWED_APP),
        ["updating"],
        "only the planning frame: the `done` is the finish's"
    );

    // App B's update and app C's verify are blocked mid-job, each on its own op thread.
    let blocked_update = {
        let bridge = bridge.clone();
        std::thread::spawn(move || {
            ops::dispatch(
                "steambridge_update",
                Some(&bridge),
                &[update_call(BLOCKED_UPDATE_APP)],
            )
        })
    };
    let blocked_verify = {
        let bridge = bridge.clone();
        std::thread::spawn(move || {
            ops::dispatch(
                "steambridge_verify",
                Some(&bridge),
                &[verify_call(BLOCKED_VERIFY_APP)],
            )
        })
    };
    update_entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the update never reached its job");
    verify_entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the verify never reached its job");

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    let started = Instant::now();
    let left = global().drain(ExitBudget::DEFAULT.drain_budget());
    let elapsed = started.elapsed();
    assert!(
        left.is_empty(),
        "work was still registered at the exit deadline: {left:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // B's update answered `abort` (a user cancel, never a failure), sent its one `done` and no toast.
    let blocked_update = blocked_update
        .join()
        .expect("the blocked update thread")
        .expect("the blocked update answered");
    assert_eq!(
        blocked_update["result"]["status"],
        json!("abort"),
        "{blocked_update}"
    );
    assert_eq!(rec.statuses(BLOCKED_UPDATE_APP), ["updating", "done"]);
    assert_eq!(
        owed_count_for(BLOCKED_UPDATE_APP),
        0,
        "an abort owes nothing"
    );

    // C's verify ended as a stop and sent no frame of its own, and owes nothing.
    let blocked_verify = blocked_verify
        .join()
        .expect("the blocked verify thread")
        .expect("the blocked verify answered");
    assert_eq!(
        blocked_verify["outcome"],
        json!("cancelled"),
        "{blocked_verify}"
    );
    assert!(
        rec.statuses(BLOCKED_VERIFY_APP).is_empty(),
        "a verify sends no frame"
    );
    assert_eq!(owed_count_for(BLOCKED_VERIFY_APP), 0);

    // A was settled by the quit: exactly one more `done`, no toast, no invalidate, no marker, nothing owed.
    assert_eq!(rec.dones(OWED_APP), 1, "{:?}", rec.statuses(OWED_APP));
    assert_eq!(rec.toast_count(), 0, "a quit shows no finished toast");
    assert_eq!(
        maint.invalidate_count(),
        0,
        "a quit does not forget the update state"
    );
    assert!(
        rec.finalized(OWED_APP).is_empty(),
        "an update sets no marker"
    );
    assert_eq!(owed_count(), 0);

    // The finish that arrives later (the TypeScript tail ended after the quit) finds nothing and sends nothing.
    let frames = rec.statuses(OWED_APP).len();
    let late = install::finish_op_with(
        &ictx,
        &FinishArgs {
            app_id: OWED_APP.to_string(),
        },
    );
    assert_eq!(late, Ok(json!({ "sent": false })));
    assert_eq!(rec.statuses(OWED_APP).len(), frames);
    assert_eq!(rec.dones(OWED_APP), 1);
    assert_eq!(rec.toast_count(), 0);
    assert_eq!(maint.invalidate_count(), 0);

    // An op that arrives after the quit began answers the shutting-down word and calls nothing.
    let calls_before = maint.call_count();
    let update_late = update_call(LATE_APP);
    let verify_late = verify_call(LATE_APP);
    assert_eq!(
        ops::dispatch(
            "steambridge_update",
            Some(&bridge),
            std::slice::from_ref(&update_late),
        ),
        Err(SHUTTING_DOWN.to_string())
    );
    assert_eq!(
        ops::dispatch(
            "steambridge_verify",
            Some(&bridge),
            std::slice::from_ref(&verify_late),
        ),
        Err(SHUTTING_DOWN.to_string())
    );
    // The same past the dispatcher's own gate: the ops refuse it themselves.
    let update_args: UpdateArgs = serde_json::from_value(update_late).expect("a good payload");
    let verify_args: VerifyArgs = serde_json::from_value(verify_late).expect("a good payload");
    assert_eq!(
        update_op_with(&bridge, &ictx, &mctx, &update_args),
        Err(SHUTTING_DOWN.to_string())
    );
    assert_eq!(
        verify_op_with(&bridge, &ictx, &mctx, &verify_args),
        Err(SHUTTING_DOWN.to_string())
    );
    assert_eq!(maint.call_count(), calls_before, "no port was called");
    assert_eq!(maint.calls_for(CALL_UPDATE_JOB, LATE_APP), 0);
    assert_eq!(maint.calls_for(CALL_VERIFY_JOB, LATE_APP), 0);
    assert!(rec.statuses(LATE_APP).is_empty(), "no frame was sent");
    assert_eq!(owed_count(), 0);

    // No registrant remains.
    assert!(global().drain(Duration::ZERO).is_empty());
}
