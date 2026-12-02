//! A QR poll whose flow stopped being the live one while its status read was in flight must change nothing
//! (quick 261203-7fx, todo `2026-12-02-steam-sign-in-poll-of-a-superseded-flow-marks-the-newer-attempt-done`).
//!
//! `poll_qr` takes the live slot, awaits the CM's status of that slot's flow, then writes the shared QR state.
//! A newer `startQRLogin` (a click, or the window's own 110 s refresh) or a sign-out can land during that await:
//! it resets the QR state to `waiting`, drops the slot and cancels its flow. The late answer then belongs to an
//! attempt that is over, and applying it marked the newer attempt `done` (or `error`, which is what the CM answers
//! for the flow the newer start just cancelled) with no account behind it.
//!
//! These tests hold the status read in flight, land the newer start (or the sign-out), then open the read with
//! each answer it can bring. The poll must answer from the current state, leave the state, the last-logged status
//! and the newer slot exactly as the newer start made them, and start no finalise. They run over the scripted
//! ports of `tests/common` and `tests/signin_harness`; the one recorded sibling is
//! `golden_signin_qr`'s `signin_qr--superseded-poll-answers-done-for-newer`, kept as the TypeScript wrote it and
//! named in `signin_qr/deltas.json`.

mod common;
mod signin_harness;

use common::*;
use serde_json::{json, Value};
use signin_harness::*;

const TOKEN: &str = "fake-refresh-token-0001";
const ACCOUNT: &str = "synthetic-account";
const STEAM_ID: &str = "76561190000000001";
const URL_A: &str = "https://s.team/q/1/synthetic-a";
const URL_B: &str = "https://s.team/q/1/synthetic-b";
const URL_ROTATED: &str = "https://s.team/q/1/synthetic-rotated";

fn qr_start(flow: &str, url: &str) -> Value {
    json!({
        "channel": "steamcm_signin_qr_start",
        "args": [],
        "reply": { "ok": true, "flowId": flow, "challengeUrl": url },
    })
}

fn status(flow: &str, reply: Value) -> Value {
    json!({
        "channel": "steamcm_signin_status",
        "args": [{ "flowId": flow }],
        "reply": reply,
    })
}

fn status_rejected(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_status",
        "args": [{ "flowId": flow }],
        "reject": "scripted:status:rejected",
    })
}

fn cancel(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_cancel",
        "args": [{ "flowId": flow }],
        "reply": { "ok": true },
    })
}

fn logout() -> Value {
    json!({ "channel": "steamcm_session_logout", "args": [], "reply": { "ok": true } })
}

fn keyring_set() -> Value {
    json!({ "op": "set", "slot": TOKEN_SLOT, "value": TOKEN, "atMs": 0 })
}

fn keyring_delete() -> Value {
    json!({ "op": "delete", "slot": TOKEN_SLOT, "atMs": 0, "reply": null })
}

fn done() -> Value {
    json!({ "status": "done", "refreshToken": TOKEN, "accountName": ACCOUNT, "steamId": STEAM_ID })
}

/// A harness over one inline step holding the CM calls and keyring calls the test makes, in call order.
fn harness(rust: Vec<Value>, keyring: Vec<Value>) -> Harness {
    let case = Case {
        id: "signin_qr--superseded-poll-inline".to_string(),
        value: json!({
            "family": "signin_qr",
            "case": "signin_qr--superseded-poll-inline",
            "seed": { "config": null, "metadata": null, "files": {} },
            "steps": [{
                "op": "inline",
                "input": {},
                "rust": rust,
                "keyring": keyring,
                "outcomes": [],
                "atMs": 0,
            }],
        }),
    };
    Harness::new(&case, &["steamcm_anon_close"])
}

fn waiting() -> Value {
    json!({ "status": "waiting" })
}

fn keyring_calls(order: &[String]) -> Vec<&String> {
    order.iter().filter(|e| e.starts_with("keyring_")).collect()
}

/// A late answer from flow A, for a poll that was in flight when flow B started.
#[tokio::test(start_paused = true)]
async fn a_late_answer_for_a_superseded_flow_leaves_the_newer_attempt_alone() {
    let rows: Vec<(&str, Value)> = vec![
        ("done", status("flow-qr-a", done())),
        (
            "error cancelled",
            status(
                "flow-qr-a",
                json!({ "status": "error", "reason": "cancelled" }),
            ),
        ),
        (
            "waiting with a rotated challenge",
            status(
                "flow-qr-a",
                json!({ "status": "waiting", "challengeUrl": URL_ROTATED }),
            ),
        ),
        ("a rejected read", status_rejected("flow-qr-a")),
    ];
    // Every row runs and reports, so a failing row does not hide the ones after it.
    let mut problems: Vec<String> = Vec::new();
    for (name, late) in rows {
        let h = harness(
            vec![
                qr_start("flow-qr-a", URL_A),
                late,
                cancel("flow-qr-a"),
                qr_start("flow-qr-b", URL_B),
                status(
                    "flow-qr-b",
                    json!({ "status": "waiting", "challengeUrl": URL_B }),
                ),
            ],
            Vec::new(),
        );
        h.signin.start_qr().await;
        let gate = h.cm.hold("steamcm_signin_status");
        let signin = h.signin.clone();
        let poll = tokio::spawn(async move { signin.poll_qr().await });
        settle().await;
        h.signin.start_qr().await;
        let after_start = h.signin.view();
        assert_eq!(
            after_start.session.as_ref().map(|s| s.flow_id.as_str()),
            Some("flow-qr-b"),
            "{name}: the newer attempt is the live one"
        );

        gate.notify_one();
        let late_reply = poll.await.expect("the late poll finishes").to_wire();
        settle().await;
        if late_reply != waiting() {
            problems.push(format!("{name}: the late poll answered {late_reply}"));
        }
        let after_late = h.signin.view();
        if after_late != after_start {
            problems.push(format!(
                "{name}: the late answer changed the newer attempt's state: {after_late:?}, was {after_start:?}"
            ));
        }

        // The newer attempt reads its own flow from the CM and answers that.
        let next = h.signin.poll_qr().await.to_wire();
        settle().await;
        if next != waiting() {
            problems.push(format!("{name}: the newer attempt's poll answered {next}"));
        }
        let order = h.order.take();
        if !order.iter().any(|e| e == "steamcm_signin_status") {
            problems.push(format!(
                "{name}: the newer poll made no status read: {order:?}"
            ));
        }
        if !keyring_calls(&order).is_empty() {
            problems.push(format!("{name}: a keyring call was made: {order:?}"));
        }
        h.finish(name, &mut problems);
    }
    assert!(
        problems.is_empty(),
        "{}",
        problems.join(
            "
"
        )
    );
}

/// The late read finds the old flow already finalising: `read_flow_status` turns that into a "finalising" read,
/// which on the unfixed source marked the newer attempt `done` as well.
#[tokio::test(start_paused = true)]
async fn a_late_answer_for_a_superseded_flow_that_is_finalising_leaves_the_newer_attempt_alone() {
    let h = harness(
        vec![
            qr_start("flow-qr-a", URL_A),
            // Poll 1's read, held. It lands after the flow is finalising, as an `unknownFlow` error.
            status(
                "flow-qr-a",
                json!({ "status": "error", "reason": "unknownFlow" }),
            ),
            // Poll 2's read: the flow is done, so poll 2 starts the finalise.
            status("flow-qr-a", done()),
            cancel("flow-qr-a"),
            qr_start("flow-qr-b", URL_B),
        ],
        vec![keyring_set(), keyring_delete()],
    );
    h.signin.start_qr().await;
    let read_gate = h.cm.hold("steamcm_signin_status");
    let signin = h.signin.clone();
    let poll_one = tokio::spawn(async move { signin.poll_qr().await });
    settle().await;

    let write_gate = h.tokens.hold_write();
    let second = h.signin.poll_qr().await;
    settle().await;
    assert_eq!(second.to_wire(), json!({ "status": "done" }));
    assert!(
        h.signin.view().session.expect("the slot").finalising,
        "poll 2 started the finalise"
    );

    h.signin.start_qr().await;
    let after_start = h.signin.view();
    assert_eq!(
        after_start.session.as_ref().map(|s| s.flow_id.as_str()),
        Some("flow-qr-b")
    );

    read_gate.notify_one();
    let late = poll_one.await.expect("poll 1 finishes");
    settle().await;
    assert_eq!(late.to_wire(), waiting());
    assert_eq!(h.signin.view(), after_start, "the late read landed");

    // The superseded finalise's token write lands: it deletes the token it wrote, and changes nothing else.
    write_gate.notify_one();
    settle().await;
    assert_eq!(
        h.signin.view(),
        after_start,
        "the superseded finalise settled"
    );

    let order = h.order.take();
    assert_eq!(
        keyring_calls(&order),
        vec!["keyring_set", "keyring_delete"],
        "{order:?}"
    );
    let mut problems = Vec::new();
    h.finish("finalising", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A sign-out during the read resets the state to `waiting` and drops the slot; the late `done` must not undo it.
#[tokio::test(start_paused = true)]
async fn a_late_answer_after_a_sign_out_leaves_the_reset_state_alone() {
    let h = harness(
        vec![
            qr_start("flow-qr-a", URL_A),
            status("flow-qr-a", done()),
            cancel("flow-qr-a"),
            logout(),
        ],
        vec![keyring_delete()],
    );
    h.signin.start_qr().await;
    let gate = h.cm.hold("steamcm_signin_status");
    let signin = h.signin.clone();
    let poll = tokio::spawn(async move { signin.poll_qr().await });
    settle().await;

    h.signin.sign_out().await;
    settle().await;
    let after_sign_out = h.signin.view();
    assert!(after_sign_out.session.is_none());
    assert_eq!(after_sign_out.sign_out_count, 1);

    gate.notify_one();
    let late = poll.await.expect("the late poll finishes");
    settle().await;
    assert_eq!(late.to_wire(), waiting());
    assert_eq!(
        h.signin.view(),
        after_sign_out,
        "the late done undid the sign-out"
    );

    let order = h.order.take();
    assert_eq!(keyring_calls(&order), vec!["keyring_delete"], "{order:?}");
    let mut problems = Vec::new();
    h.finish("sign-out", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
