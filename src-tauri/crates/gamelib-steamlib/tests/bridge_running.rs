//! The bridge-running set (90.2-07, ruling 5, D-17): the owner's copy of the union of the TS bridge tables, written
//! through `steamlib_bridge_running` and read by the Mac Steam restart check as `running_bridged_app_id()`.
//!
//! It answers the lowest appId it holds, or 0 (the TS `runningBridgedAppId`'s determinism), refuses an appId that is
//! not a positive numeric one, is never persisted, and is emptied at sidecar EOF.

mod common;

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::dispatch::{dispatch, facade};
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::session::{BridgeRunningOp, SessionFlags};
use serde_json::json;

static FACADE: Mutex<()> = Mutex::new(());

/// Serialises the tests that touch the process-wide facade, and leaves it empty on the way out.
struct FacadeGuard(#[allow(dead_code)] MutexGuard<'static, ()>);

impl FacadeGuard {
    fn take() -> FacadeGuard {
        let guard = FacadeGuard(FACADE.lock().unwrap_or_else(|e| e.into_inner()));
        facade::reset_for_test();
        guard
    }
}

impl Drop for FacadeGuard {
    fn drop(&mut self) {
        facade::reset_for_test();
    }
}

fn open(fx: &Fixture, games: &[&str]) -> Owner {
    let library: Vec<_> = games.iter().map(|id| game(id)).collect();
    fx.seed(&library, None);
    fx.open_with_shutdown(tokio::runtime::Handle::current(), Shutdown::new())
}

#[test]
fn the_lowest_running_app_id_is_answered_and_a_clear_moves_it_on() {
    let mut flags = SessionFlags::new();
    assert_eq!(flags.running_bridged_app_id(), 0, "empty answers 0");
    assert_eq!(
        flags.bridge_running_op("30", BridgeRunningOp::Set),
        Some(true)
    );
    assert_eq!(
        flags.bridge_running_op("10", BridgeRunningOp::Set),
        Some(true)
    );
    assert_eq!(flags.running_bridged_app_id(), 10);
    assert_eq!(
        flags.bridge_running_op("10", BridgeRunningOp::Clear),
        Some(false)
    );
    assert_eq!(flags.running_bridged_app_id(), 30);
    // A repeat set and a clear of an app the set does not hold are both harmless.
    assert_eq!(
        flags.bridge_running_op("30", BridgeRunningOp::Set),
        Some(true)
    );
    assert_eq!(
        flags.bridge_running_op("99", BridgeRunningOp::Clear),
        Some(false)
    );
    assert_eq!(flags.running_bridged_app_id(), 30);
    assert_eq!(
        flags.bridge_running_op("30", BridgeRunningOp::Clear),
        Some(false)
    );
    assert_eq!(flags.running_bridged_app_id(), 0);
}

#[test]
fn a_non_numeric_zero_or_oversized_app_id_is_refused_and_changes_nothing() {
    let mut flags = SessionFlags::new();
    flags.bridge_running_op("500", BridgeRunningOp::Set);
    for bad in [
        "",
        "0",
        "00",
        "abc",
        "10a",
        "-1",
        " 1",
        "4294967296",
        "12345678901",
    ] {
        assert_eq!(
            flags.bridge_running_op(bad, BridgeRunningOp::Set),
            None,
            "{bad:?}"
        );
        assert_eq!(
            flags.bridge_running_op(bad, BridgeRunningOp::Clear),
            None,
            "{bad:?}"
        );
    }
    assert_eq!(flags.running_bridged_app_id(), 500);
    // `u32::MAX` itself is an appId.
    assert_eq!(
        flags.bridge_running_op("4294967295", BridgeRunningOp::Set),
        Some(true)
    );
    assert_eq!(flags.running_bridged_app_id(), 500);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_set_is_never_persisted_nor_in_the_snapshot_and_does_not_move_the_rev() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx, &["100"]);
    let rev = owner.rev();
    assert_eq!(
        owner.bridge_running("100", BridgeRunningOp::Set),
        Some(true)
    );
    assert_eq!(owner.bridge_running("40", BridgeRunningOp::Set), Some(true));
    assert_eq!(owner.running_bridged_app_id(), 40);
    assert_eq!(owner.rev(), rev, "nothing the mirror holds changed");

    // A write that persists: the document it leaves carries no trace of the set.
    owner.bridge_installed("100", "/bottle/100", PersistClass::Immediate);
    assert!(owner.flush(Duration::from_secs(5)));
    let text = fx.file_text("steam_library").expect("the library file");
    for needle in ["bridge_running", "bridgeRunning", "runningBridged"] {
        assert!(!text.contains(needle), "persisted {needle}: {text}");
    }
    let snapshot = owner.snapshot().to_value().to_string();
    for needle in ["bridge_running", "bridgeRunning", "runningBridged"] {
        assert!(!snapshot.contains(needle), "snapshot {needle}: {snapshot}");
    }

    // A reopened owner (a new boot) starts empty.
    drop(owner);
    let reopened = fx.open_with_shutdown(tokio::runtime::Handle::current(), Shutdown::new());
    assert_eq!(reopened.running_bridged_app_id(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sidecar_eof_clear_empties_the_set() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx, &["100"]);
    owner.bridge_running("100", BridgeRunningOp::Set);
    owner.bridge_running("200", BridgeRunningOp::Set);
    assert_eq!(owner.clear_bridge_running(), 2);
    assert_eq!(owner.running_bridged_app_id(), 0);
    assert_eq!(
        owner.clear_bridge_running(),
        0,
        "a second clear finds nothing"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_op_answers_the_app_and_whether_it_runs_and_refuses_bad_args() {
    let _guard = FacadeGuard::take();
    let op = "steamlib_bridge_running";
    // Bad args answer bad-args before the owner is looked up.
    for bad in [
        json!({ "appId": "0", "op": "set" }),
        json!({ "appId": "4294967296", "op": "set" }),
        json!({ "appId": "abc", "op": "set" }),
        json!({ "appId": "10", "op": "toggle" }),
        json!({ "appId": "10" }),
        json!({ "appId": "10", "op": "set", "extra": 1 }),
    ] {
        assert_eq!(
            dispatch(op, std::slice::from_ref(&bad)),
            Err(format!("{op}:bad-args")),
            "{bad}"
        );
    }
    assert_eq!(
        dispatch(op, &[json!({ "appId": "10", "op": "set" })]),
        Err(format!("{op}:no-owner"))
    );

    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx, &[]);
    facade::install_for_test(owner.clone());
    assert_eq!(
        dispatch(op, &[json!({ "appId": "30", "op": "set" })]),
        Ok(json!({ "appId": "30", "running": true }))
    );
    assert_eq!(
        dispatch(op, &[json!({ "appId": "10", "op": "set" })]),
        Ok(json!({ "appId": "10", "running": true }))
    );
    assert_eq!(owner.running_bridged_app_id(), 10);
    assert_eq!(
        dispatch(op, &[json!({ "appId": "10", "op": "clear" })]),
        Ok(json!({ "appId": "10", "running": false }))
    );
    assert_eq!(owner.running_bridged_app_id(), 30);
}

/// 96.2-10 (Q5): a live Rust session is kept in a set of its own beside the TS bridge-running set. The Mac Steam restart
/// check reads the union and answers its lowest appId, and a sidecar EOF empties only the TS set, so a session that
/// outlives the sidecar keeps refusing the restart.
#[test]
fn a_bridge_session_set_is_read_with_the_ts_set_and_survives_the_sidecar_eof_clear() {
    let mut flags = SessionFlags::new();
    assert_eq!(flags.bridge_session_op("206060", true), Some(true));
    assert_eq!(
        flags.running_bridged_app_id(),
        206060,
        "a session alone answers"
    );

    assert_eq!(
        flags.bridge_running_op("300", BridgeRunningOp::Set),
        Some(true)
    );
    assert_eq!(
        flags.running_bridged_app_id(),
        300,
        "the lowest of the union"
    );

    assert_eq!(flags.clear_bridge_running(), 1, "the count is the TS set's");
    assert_eq!(
        flags.running_bridged_app_id(),
        206060,
        "the session set survives the clear"
    );

    assert_eq!(flags.bridge_session_op("206060", false), Some(false));
    assert_eq!(flags.running_bridged_app_id(), 0);
    // A repeat clear, and a clear of an app the set does not hold, are harmless.
    assert_eq!(flags.bridge_session_op("206060", false), Some(false));
    for bad in ["", "0", "abc", "4294967296", " 1"] {
        assert_eq!(flags.bridge_session_op(bad, true), None, "{bad:?}");
    }
    assert_eq!(flags.running_bridged_app_id(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_owner_answers_the_union_of_the_session_set_and_the_ts_set_and_a_session_is_never_persisted(
) {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx, &["100"]);
    let rev = owner.rev();
    assert_eq!(owner.bridge_session("206060", true), Some(true));
    owner.bridge_running("300", BridgeRunningOp::Set);
    assert_eq!(owner.running_bridged_app_id(), 300);
    assert_eq!(
        owner.clear_bridge_running(),
        1,
        "the sidecar's EOF empties the TS set only"
    );
    assert_eq!(owner.running_bridged_app_id(), 206060);
    assert_eq!(owner.rev(), rev, "nothing the mirror holds changed");
    assert_eq!(owner.bridge_session("206060", false), Some(false));
    assert_eq!(owner.running_bridged_app_id(), 0);

    // Nothing of a session is persisted or in the snapshot.
    owner.bridge_session("206060", true);
    owner.bridge_installed("100", "/bottle/100", PersistClass::Immediate);
    assert!(owner.flush(Duration::from_secs(5)));
    let text = fx.file_text("steam_library").expect("the library file");
    let snapshot = owner.snapshot().to_value().to_string();
    for needle in ["bridge_session", "bridgeSession", "206060"] {
        assert!(!text.contains(needle), "persisted {needle}: {text}");
        assert!(!snapshot.contains(needle), "snapshot {needle}: {snapshot}");
    }
}
