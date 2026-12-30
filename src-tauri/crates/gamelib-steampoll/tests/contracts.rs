//! Cross-plan contract tests (Phase 80, plan 01).

use gamelib_steampoll::constants::*;
use gamelib_steampoll::events::{StateEvent, Survivor};
use gamelib_steampoll::host::{Clock, ProcessRunner};
use gamelib_steampoll::registry::{PollKind, Registry};
use gamelib_steampoll::runtime::{SystemClock, TokioRunner};
use gamelib_steampoll::testing::{FakeClock, RecordingHost, ScriptedRunner};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

#[test]
fn poll_constants_hold_their_pinned_values() {
    // The TS poll these once mirrored is gone; the values stay pinned here because the
    // frontend copy and the saved UAT contract both quote them.
    assert_eq!(GAMELIB_HANDOFF_STATE_FLAGS, 1026);
    assert_eq!(GRACE_TICKS, 20);
    assert_eq!(MAX_TICKS, 7200);
    assert_eq!(STEAM_REQUEST_NO_ACTIVITY_TICKS, 40);
    assert_eq!(MANIFEST_GONE_TICKS, 10);
    assert_eq!(STEAM_INSTALLAPP_RETRY_EVERY_TICKS, 3);
    assert_eq!(STEAM_INSTALLAPP_RETRY_MAX_ATTEMPTS, 13);
    assert_eq!(STEAM_UPDATE_ABANDONED_TICKS, 20);
    assert_eq!(STALLED_TICKS_THRESHOLD, 3);
    assert_eq!(BYTES_PER_MIB, 1024 * 1024);
    assert_eq!(STEAM_BRIDGE_FINISHING_CONTEXT, "steam-bridge-finishing");
    assert_eq!(STATE_FLAG_FULLY_INSTALLED, 0x4);
    assert_eq!(TICK_INTERVAL_MS, 3000);
    assert_eq!(RUNNING_POLL_INTERVAL_MS, 5000);
    assert_eq!(RUNNING_DRAIN_MS, 20_000);
    assert_eq!(CLIENT_UPDATES_TICK_MS, 5000);
    assert_eq!(CLIENT_UPDATES_SETTLE_TICKS, 2);
    assert_eq!(CLIENT_UPDATES_UNKNOWN_TICKS, 12);
}

#[test]
fn state_events_serialise_to_the_camelcase_record_shape() {
    let cases: Vec<(StateEvent, serde_json::Value)> = vec![
        (
            StateEvent::Installed {
                app_id: "10".into(),
                source: "native".into(),
                install_path: "/g".into(),
                size_on_disk: "5".into(),
                buildid: Some("9".into()),
            },
            json!({"kind":"installed","appId":"10","source":"native","installPath":"/g","sizeOnDisk":"5","buildid":"9"}),
        ),
        (
            StateEvent::InstallIncomplete {
                app_id: "10".into(),
            },
            json!({"kind":"installIncomplete","appId":"10"}),
        ),
        (
            StateEvent::UpdateDone {
                app_id: "10".into(),
                completed: true,
            },
            json!({"kind":"updateDone","appId":"10","completed":true}),
        ),
        (
            StateEvent::Uninstalled {
                app_id: "10".into(),
                source: "bottle".into(),
                survivor: Some(Survivor {
                    source: "native".into(),
                    install_path: "/s".into(),
                    size_on_disk: "7".into(),
                    buildid: None,
                }),
            },
            json!({"kind":"uninstalled","appId":"10","source":"bottle","survivor":{"source":"native","installPath":"/s","sizeOnDisk":"7","buildid":null}}),
        ),
        (
            StateEvent::BridgeUninstalled {
                app_id: "10".into(),
            },
            json!({"kind":"bridgeUninstalled","appId":"10"}),
        ),
        (
            StateEvent::ForcedWindowsViaBottleCleared {
                app_id: "10".into(),
            },
            json!({"kind":"forcedWindowsViaBottleCleared","appId":"10"}),
        ),
        (
            StateEvent::MacArchVerdict {
                app_id: "10".into(),
                verdict: "32".into(),
            },
            json!({"kind":"macArchVerdict","appId":"10","verdict":"32"}),
        ),
    ];
    for (ev, wire) in cases {
        assert_eq!(serde_json::to_value(&ev).unwrap(), wire);
        let back: StateEvent = serde_json::from_value(wire).unwrap();
        assert_eq!(back, ev);
    }
}

#[test]
fn ops_sorted_and_unique() {
    let ops = gamelib_steampoll::OPS;
    assert_eq!(ops.len(), 28);
    assert!(ops.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn dispatch_unknown_op_is_an_error() {
    assert_eq!(
        gamelib_steampoll::dispatch("steampoll_nope", &[]),
        Err("steampoll_nope:unknown-op".to_string())
    );
}

fn registry() -> Registry {
    Registry::new(
        tokio::runtime::Handle::current(),
        Arc::new(RecordingHost::default()),
        Arc::new(ScriptedRunner::default()),
        Arc::new(FakeClock::new(0)),
    )
}

#[tokio::test(start_paused = true)]
async fn registry_register_cancel_and_guard_drop() {
    let reg = registry();
    let (token, guard) = reg.register(PollKind::Install, "10");
    assert!(reg.is_active(PollKind::Install, "10"));
    assert!(!reg.is_active(PollKind::Uninstall, "10"));
    assert!(reg.cancel(PollKind::Install, "10"));
    assert!(token.is_cancelled());
    assert!(!reg.cancel(PollKind::Install, "11"));
    drop(guard);
    assert!(!reg.is_active(PollKind::Install, "10"));
    assert_eq!(reg.next_notice_seq(), 1);
    assert_eq!(reg.next_notice_seq(), 2);
}

/// D-29: a poll's registration id is its run generation. It is positive (the run ledger ignores 0),
/// and one counter runs across every kind of poll, so a later registration is always greater.
#[tokio::test(start_paused = true)]
async fn registration_ids_are_positive_and_rise_across_kinds() {
    let reg = registry();
    let (_t1, install) = reg.register(PollKind::Install, "10");
    let (_t2, uninstall) = reg.register(PollKind::Uninstall, "10");
    let (_t3, replaced) = reg.register(PollKind::Install, "10");
    assert!(install.id() >= 1);
    assert!(uninstall.id() > install.id());
    assert!(replaced.id() > uninstall.id());
}

#[tokio::test(start_paused = true)]
async fn registry_replaced_entry_survives_old_guard_drop() {
    let reg = registry();
    let (_t1, g1) = reg.register(PollKind::Running, "0");
    let (_t2, _g2) = reg.register(PollKind::Running, "0");
    drop(g1);
    assert!(reg.is_active(PollKind::Running, "0"));
}

#[tokio::test(start_paused = true)]
async fn cancel_all_and_wait_returns_after_tasks_stop_or_at_deadline() {
    let reg = registry();
    let (token, guard) = reg.register(PollKind::Install, "1");
    reg.spawn(async move {
        token.cancelled().await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        drop(guard);
    });
    assert_eq!(reg.cancel_all_and_wait(Duration::from_secs(10)).await, 0);
    assert!(!reg.is_active(PollKind::Install, "1"));

    let (_token, _stuck) = reg.register(PollKind::Install, "2");
    assert_eq!(reg.cancel_all_and_wait(Duration::from_secs(1)).await, 1);
}

#[tokio::test]
async fn tokio_runner_exit_code_and_timeout() {
    let (prog, argv): (&str, Vec<String>) = if cfg!(windows) {
        ("cmd", vec!["/C".into(), "exit 3".into()])
    } else {
        ("/bin/sh", vec!["-c".into(), "exit 3".into()])
    };
    let out = TokioRunner.run(prog, argv, Duration::from_secs(10)).await;
    assert_eq!(out.code, Some(3));

    let (prog, argv): (&str, Vec<String>) = if cfg!(windows) {
        ("ping", vec!["-n".into(), "6".into(), "127.0.0.1".into()])
    } else {
        ("sleep", vec!["5".into()])
    };
    let out = TokioRunner
        .run(prog, argv, Duration::from_millis(100))
        .await;
    assert_eq!(out.code, None);
}

#[test]
fn system_clock_is_wall_time() {
    assert!(SystemClock.now_ms() > 1_700_000_000_000);
}
