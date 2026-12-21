//! The bridge-session set (96.2-10, plan-time decision Q5): the appIds of bridged sessions that are live in Rust, read
//! by the Mac Steam restart check as `running_bridged_app_id()`.
//!
//! It answers the lowest appId it holds, or 0, refuses an appId that is not a positive numeric one and is never
//! persisted.

mod common;

use std::time::Duration;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::session::SessionFlags;

fn open(fx: &Fixture, games: &[&str]) -> Owner {
    let library: Vec<_> = games.iter().map(|id| game(id)).collect();
    fx.seed(&library, None);
    fx.open_with_shutdown(tokio::runtime::Handle::current(), Shutdown::new())
}

#[test]
fn the_lowest_live_app_id_is_answered_and_an_end_moves_it_on() {
    let mut flags = SessionFlags::new();
    assert_eq!(flags.running_bridged_app_id(), 0, "empty answers 0");
    assert_eq!(flags.bridge_session_op("30", true), Some(true));
    assert_eq!(flags.bridge_session_op("10", true), Some(true));
    assert_eq!(flags.running_bridged_app_id(), 10);
    assert_eq!(flags.bridge_session_op("10", false), Some(false));
    assert_eq!(flags.running_bridged_app_id(), 30);
    // A repeat set and a clear of an app the set does not hold are both harmless.
    assert_eq!(flags.bridge_session_op("30", true), Some(true));
    assert_eq!(flags.bridge_session_op("99", false), Some(false));
    assert_eq!(flags.running_bridged_app_id(), 30);
    assert_eq!(flags.bridge_session_op("30", false), Some(false));
    assert_eq!(flags.running_bridged_app_id(), 0);
}

#[test]
fn a_non_numeric_zero_or_oversized_app_id_is_refused_and_changes_nothing() {
    let mut flags = SessionFlags::new();
    flags.bridge_session_op("500", true);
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
        assert_eq!(flags.bridge_session_op(bad, true), None, "{bad:?}");
        assert_eq!(flags.bridge_session_op(bad, false), None, "{bad:?}");
    }
    assert_eq!(flags.running_bridged_app_id(), 500);
    // `u32::MAX` itself is an appId.
    assert_eq!(flags.bridge_session_op("4294967295", true), Some(true));
    assert_eq!(flags.running_bridged_app_id(), 500);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_never_persisted_nor_in_the_snapshot_and_does_not_move_the_rev() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx, &["100"]);
    let rev = owner.rev();
    assert_eq!(owner.bridge_session("206060", true), Some(true));
    assert_eq!(owner.running_bridged_app_id(), 206060);
    assert_eq!(owner.rev(), rev, "nothing the mirror holds changed");

    // A write that persists: the document it leaves carries no trace of the set.
    owner.bridge_installed("100", "/bottle/100", PersistClass::Immediate);
    assert!(owner.flush(Duration::from_secs(5)));
    let text = fx.file_text("steam_library").expect("the library file");
    let snapshot = owner.snapshot().to_value().to_string();
    for needle in [
        "bridge_session",
        "bridgeSession",
        "runningBridged",
        "206060",
    ] {
        assert!(!text.contains(needle), "persisted {needle}: {text}");
        assert!(!snapshot.contains(needle), "snapshot {needle}: {snapshot}");
    }

    // A reopened owner (a new boot) starts empty.
    drop(owner);
    let reopened = fx.open_with_shutdown(tokio::runtime::Handle::current(), Shutdown::new());
    assert_eq!(reopened.running_bridged_app_id(), 0);
}
