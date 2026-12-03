//! The answer of a sign-in attempt that is over must change nothing of the attempt that replaced it.
//!
//! - QR (quick 261203-7fx, todo `2026-12-02-steam-sign-in-poll-of-a-superseded-flow-marks-the-newer-attempt-done`):
//!   `poll_qr` takes the live slot, awaits the CM's status of that slot's flow, then writes the shared QR state.
//!   A newer `startQRLogin` (a click, or the window's own 110 s refresh) or a sign-out can land during that await:
//!   it resets the QR state to `waiting`, drops the slot and cancels its flow. The late answer then belongs to an
//!   attempt that is over, and applying it marked the newer attempt `done` (or `error`, which is what the CM
//!   answers for the flow the newer start just cancelled) with no account behind it.
//! - Credentials (quick 261203-a4k, todo
//!   `2026-12-03-steam-credential-poll-or-settle-of-a-superseded-attempt-writes-the-newer-attempts-state`): the same
//!   race for `poll_credentials`, and for the 1 s settle wait (a credential start with no guard, or a guard
//!   submit), whose error arms and run-out wrote the shared credential state with no check at all.
//! - A failed start (quick 261203-a4k, todo `2026-12-02-steam-sign-in-rejected-start-leaves-the-session-state-waiting`):
//!   it leaves its family's state at `error`, unless a newer start or a sign-out has taken over.
//! - A start that succeeds late (quick 261203-nwv, todo
//!   `2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot`): the older attempt's start
//!   is in flight, a newer start (of either kind) or a sign-out lands, and then the older start's reply opens with a
//!   flow. It installs no slot, cancels that flow by its id and answers `error`.
//!
//! These tests hold the status read (or the start) in flight, land the newer start (or the sign-out), then open it
//! with each answer it can bring. The late call must answer from the current state, leave the state, the
//! last-logged status and the newer slot exactly as the newer start made them, and start no finalise. They run
//! over the scripted ports of `tests/common` and `tests/signin_harness`; the one recorded sibling is
//! `golden_signin_qr`'s `signin_qr--superseded-poll-answers-done-for-newer`, kept as the TypeScript wrote it and
//! named in `signin_qr/deltas.json`.

mod common;
mod signin_harness;

use common::*;
use gamelib_steamsvc::signin::{CredentialArgs, GuardArgs};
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
    assert_eq!(
        second.to_wire(),
        json!({ "status": "waiting", "approved": true })
    );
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

// ---------------------------------------------------------------------------------------------
// Credentials (quick 261203-a4k)
// ---------------------------------------------------------------------------------------------

const ACCOUNT_NAME: &str = "synthetic-user";
const PASSWORD: &str = "fake-password-0001";

fn cred_args() -> CredentialArgs {
    CredentialArgs {
        account_name: ACCOUNT_NAME.to_string(),
        password: PASSWORD.to_string(),
    }
}

fn cred_start_entry(reply: Value) -> Value {
    json!({
        "channel": "steamcm_signin_credentials_start",
        "args": [{ "accountName": ACCOUNT_NAME, "password": PASSWORD }],
        "reply": reply,
    })
}

/// A credential start that answers `guardRequired` at once.
fn cred_start_guard(flow: &str) -> Value {
    cred_start_entry(json!({
        "ok": true, "flowId": flow, "status": "guardRequired", "guardType": "email", "canApprove": false,
    }))
}

/// A credential start that answers `waiting` with no approval: the call enters the settle wait.
fn cred_start_waiting(flow: &str) -> Value {
    cred_start_entry(json!({ "ok": true, "flowId": flow, "status": "waiting" }))
}

fn guard_submit_entry(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_guard_submit",
        "args": [{ "flowId": flow, "code": "KQM4F" }],
        "reply": { "ok": true },
    })
}

/// A late answer from flow A, for a credential poll that was in flight when flow B started.
#[tokio::test(start_paused = true)]
async fn a_late_answer_for_a_superseded_credential_flow_leaves_the_newer_attempt_alone() {
    let rows: Vec<(&str, Value)> = vec![
        ("done", status("flow-cred-a", done())),
        (
            "error cancelled",
            status(
                "flow-cred-a",
                json!({ "status": "error", "reason": "cancelled" }),
            ),
        ),
        ("waiting", status("flow-cred-a", waiting())),
        ("a rejected read", status_rejected("flow-cred-a")),
    ];
    let mut problems: Vec<String> = Vec::new();
    for (name, late) in rows {
        let h = harness(
            vec![
                cred_start_guard("flow-cred-a"),
                late,
                cancel("flow-cred-a"),
                cred_start_guard("flow-cred-b"),
                status("flow-cred-b", waiting()),
            ],
            Vec::new(),
        );
        h.signin.start_credentials(cred_args()).await;
        let gate = h.cm.hold("steamcm_signin_status");
        let signin = h.signin.clone();
        let poll = tokio::spawn(async move { signin.poll_credentials().await });
        settle().await;
        h.signin.start_credentials(cred_args()).await;
        let after_start = h.signin.view();
        assert_eq!(
            after_start.session.as_ref().map(|s| s.flow_id.as_str()),
            Some("flow-cred-b"),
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
        let next = h.signin.poll_credentials().await.to_wire();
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
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The late read finds the old credential flow already finalising: `read_flow_status` turns that into a
/// "finalising" read, which on the unfixed source marked the newer attempt `done` as well.
#[tokio::test(start_paused = true)]
async fn a_late_answer_for_a_superseded_credential_flow_that_is_finalising_leaves_the_newer_attempt_alone(
) {
    let h = harness(
        vec![
            cred_start_guard("flow-cred-a"),
            // Poll 1's read, held. It lands after the flow is finalising, as an `unknownFlow` error.
            status(
                "flow-cred-a",
                json!({ "status": "error", "reason": "unknownFlow" }),
            ),
            // Poll 2's read: the flow is done, so poll 2 starts the finalise.
            status("flow-cred-a", done()),
            cancel("flow-cred-a"),
            cred_start_guard("flow-cred-b"),
        ],
        vec![keyring_set(), keyring_delete()],
    );
    h.signin.start_credentials(cred_args()).await;
    let read_gate = h.cm.hold("steamcm_signin_status");
    let signin = h.signin.clone();
    let poll_one = tokio::spawn(async move { signin.poll_credentials().await });
    settle().await;

    let write_gate = h.tokens.hold_write();
    let second = h.signin.poll_credentials().await;
    settle().await;
    assert_eq!(
        second.to_wire(),
        json!({ "status": "waiting", "approved": true })
    );
    assert!(
        h.signin.view().session.expect("the slot").finalising,
        "poll 2 started the finalise"
    );

    h.signin.start_credentials(cred_args()).await;
    let after_start = h.signin.view();
    assert_eq!(
        after_start.session.as_ref().map(|s| s.flow_id.as_str()),
        Some("flow-cred-b")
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

/// The settle wait of a credential start or a guard submit, whose flow is superseded while its status read is in
/// flight. Two ways into the wait times two late answers.
#[tokio::test(start_paused = true)]
async fn a_late_answer_to_the_settle_wait_of_a_superseded_credential_flow_leaves_the_newer_attempt_alone(
) {
    #[derive(Clone, Copy)]
    enum Way {
        Start,
        GuardSubmit,
    }
    let late_answers: Vec<(&str, Value)> = vec![
        (
            "error cancelled",
            status(
                "flow-cred-a",
                json!({ "status": "error", "reason": "cancelled" }),
            ),
        ),
        ("done", status("flow-cred-a", done())),
    ];
    let mut problems: Vec<String> = Vec::new();
    for way in [Way::Start, Way::GuardSubmit] {
        for (answer, late) in &late_answers {
            let name = format!(
                "{} / {answer}",
                match way {
                    Way::Start => "start with no guard",
                    Way::GuardSubmit => "guard submit",
                }
            );
            let mut script = match way {
                Way::Start => vec![cred_start_waiting("flow-cred-a")],
                Way::GuardSubmit => vec![
                    cred_start_guard("flow-cred-a"),
                    guard_submit_entry("flow-cred-a"),
                ],
            };
            script.extend([
                late.clone(),
                cancel("flow-cred-a"),
                cred_start_guard("flow-cred-b"),
                status("flow-cred-b", waiting()),
            ]);
            let h = harness(script, Vec::new());
            if matches!(way, Way::GuardSubmit) {
                h.signin.start_credentials(cred_args()).await;
            }
            let gate = h.cm.hold("steamcm_signin_status");
            let signin = h.signin.clone();
            let call = tokio::spawn(async move {
                match way {
                    Way::Start => signin.start_credentials(cred_args()).await.to_wire(),
                    Way::GuardSubmit => signin
                        .submit_guard(GuardArgs {
                            code: "kqm4f".to_string(),
                        })
                        .await
                        .to_wire(),
                }
            });
            settle().await;
            h.signin.start_credentials(cred_args()).await;
            let after_start = h.signin.view();
            assert_eq!(
                after_start.session.as_ref().map(|s| s.flow_id.as_str()),
                Some("flow-cred-b"),
                "{name}: the newer attempt is the live one"
            );

            gate.notify_one();
            let own = call.await.expect("the superseded call finishes");
            settle().await;
            let want = match way {
                Way::Start => json!({ "status": "error" }),
                Way::GuardSubmit => json!({ "status": "error", "reason": "expired" }),
            };
            if own != want {
                problems.push(format!("{name}: the superseded call answered {own}"));
            }
            let after_late = h.signin.view();
            if after_late != after_start {
                problems.push(format!(
                    "{name}: the late answer changed the newer attempt's state: {after_late:?}, was {after_start:?}"
                ));
            }
            let next = h.signin.poll_credentials().await.to_wire();
            settle().await;
            if next != waiting() {
                problems.push(format!("{name}: the newer attempt's poll answered {next}"));
            }
            let order = h.order.take();
            if !keyring_calls(&order).is_empty() {
                problems.push(format!("{name}: a keyring call was made: {order:?}"));
            }
            h.finish(&name, &mut problems);
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The settle wait reads 200 times, 1 s apart, and then gives up. A newer start that lands just before it gives
/// up must not be marked `error` by it.
#[tokio::test(start_paused = true)]
async fn a_settle_wait_that_runs_out_after_a_newer_start_leaves_the_newer_attempt_alone() {
    let mut script = vec![cred_start_waiting("flow-cred-a")];
    for _ in 0..gamelib_steamsvc::signin::RUST_WAIT_MAX_ITERATIONS {
        script.push(status("flow-cred-a", waiting()));
    }
    script.extend([
        cancel("flow-cred-a"),
        cred_start_guard("flow-cred-b"),
        status("flow-cred-b", waiting()),
    ]);
    let h = harness(script, Vec::new());
    let signin = h.signin.clone();
    let call = tokio::spawn(async move { signin.start_credentials(cred_args()).await.to_wire() });
    // After the 200th read (at 199 000 ms) and before the wait ends (at 200 000 ms).
    tokio::time::sleep(std::time::Duration::from_millis(199_500)).await;
    h.signin.start_credentials(cred_args()).await;
    let after_start = h.signin.view();
    assert_eq!(
        after_start.session.as_ref().map(|s| s.flow_id.as_str()),
        Some("flow-cred-b")
    );

    let own = call.await.expect("the superseded call finishes");
    settle().await;
    let mut problems = Vec::new();
    if own != json!({ "status": "error" }) {
        problems.push(format!("the superseded call answered {own}"));
    }
    let after_run_out = h.signin.view();
    if after_run_out != after_start {
        problems.push(format!(
            "the run-out changed the newer attempt's state: {after_run_out:?}, was {after_start:?}"
        ));
    }
    let next = h.signin.poll_credentials().await.to_wire();
    settle().await;
    if next != waiting() {
        problems.push(format!("the newer attempt's poll answered {next}"));
    }
    h.finish("run-out", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// A failed start (quick 261203-a4k)
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Qr,
    Cred,
}

fn qr_start_rejected() -> Value {
    json!({ "channel": "steamcm_signin_qr_start", "args": [], "reject": "scripted:start:rejected" })
}

fn qr_start_failed() -> Value {
    json!({
        "channel": "steamcm_signin_qr_start",
        "args": [],
        "reply": { "ok": false, "kind": "timeout" },
    })
}

fn cred_start_rejected() -> Value {
    json!({
        "channel": "steamcm_signin_credentials_start",
        "args": [{ "accountName": ACCOUNT_NAME, "password": PASSWORD }],
        "reject": "scripted:start:rejected",
    })
}

fn cred_start_failed() -> Value {
    cred_start_entry(json!({ "ok": false, "kind": "eresult", "eresult": 5 }))
}

/// The start of `kind`, answered as the renderer sees it.
async fn start(h: &Harness, kind: Kind) -> Value {
    match kind {
        Kind::Qr => h.signin.start_qr().await.to_wire(),
        Kind::Cred => h.signin.start_credentials(cred_args()).await.to_wire(),
    }
}

async fn poll(h: &Harness, kind: Kind) -> Value {
    match kind {
        Kind::Qr => h.signin.poll_qr().await.to_wire(),
        Kind::Cred => h.signin.poll_credentials().await.to_wire(),
    }
}

/// A start that fails leaves the state at `error`, so a poll after it says so, and the next start begins over.
#[tokio::test(start_paused = true)]
async fn a_start_after_a_failed_one_begins_from_waiting() {
    let rows: Vec<(&str, Kind, Value)> = vec![
        ("QR start rejected", Kind::Qr, qr_start_rejected()),
        ("QR start with no flow", Kind::Qr, qr_start_failed()),
        (
            "credential start rejected",
            Kind::Cred,
            cred_start_rejected(),
        ),
    ];
    let mut problems: Vec<String> = Vec::new();
    for (name, kind, failing) in rows {
        let (second, flow) = match kind {
            Kind::Qr => (qr_start("flow-qr-b", URL_B), "flow-qr-b"),
            Kind::Cred => (cred_start_guard("flow-cred-b"), "flow-cred-b"),
        };
        let h = harness(vec![failing, second, status(flow, waiting())], Vec::new());
        let first = start(&h, kind).await;
        if first != json!({ "status": "error" }) {
            problems.push(format!("{name}: the failed start answered {first}"));
        }
        h.order.take();
        let after = poll(&h, kind).await;
        if after != json!({ "status": "error" }) {
            problems.push(format!(
                "{name}: the poll after the failure answered {after}"
            ));
        }
        if !h.order.take().is_empty() {
            problems.push(format!("{name}: the poll after the failure called the CM"));
        }
        let again = start(&h, kind).await;
        if again["status"] == "error" {
            problems.push(format!("{name}: the second start answered {again}"));
        }
        let next = poll(&h, kind).await;
        settle().await;
        if next != waiting() {
            problems.push(format!(
                "{name}: the poll after the second start answered {next}"
            ));
        }
        h.finish(name, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A start answered late fails after a newer start, itself still in flight: there is no slot to compare, so
/// only an attempt number tells whether it is still the newest.
#[tokio::test(start_paused = true)]
async fn a_start_that_fails_after_a_newer_start_leaves_the_newer_attempt_alone() {
    let rows: Vec<(&str, Kind, Value)> = vec![
        ("QR start rejected", Kind::Qr, qr_start_rejected()),
        ("QR start with no flow", Kind::Qr, qr_start_failed()),
        (
            "credential start rejected",
            Kind::Cred,
            cred_start_rejected(),
        ),
        ("credential start failed", Kind::Cred, cred_start_failed()),
    ];
    let mut problems: Vec<String> = Vec::new();
    for (name, kind, failing) in rows {
        let (channel, second, flow) = match kind {
            Kind::Qr => (
                "steamcm_signin_qr_start",
                qr_start("flow-qr-b", URL_B),
                "flow-qr-b",
            ),
            Kind::Cred => (
                "steamcm_signin_credentials_start",
                cred_start_guard("flow-cred-b"),
                "flow-cred-b",
            ),
        };
        let h = harness(vec![failing, second, status(flow, waiting())], Vec::new());
        let gate_a = h.cm.hold(channel);
        let signin = h.signin.clone();
        let a = tokio::spawn(async move {
            match kind {
                Kind::Qr => signin.start_qr().await.to_wire(),
                Kind::Cred => signin.start_credentials(cred_args()).await.to_wire(),
            }
        });
        settle().await;
        let gate_b = h.cm.hold(channel);
        let signin = h.signin.clone();
        let b = tokio::spawn(async move {
            match kind {
                Kind::Qr => signin.start_qr().await.to_wire(),
                Kind::Cred => signin.start_credentials(cred_args()).await.to_wire(),
            }
        });
        settle().await;
        let in_flight = h.signin.view();

        gate_a.notify_one();
        let own = a.await.expect("the failing start finishes");
        settle().await;
        if own != json!({ "status": "error" }) {
            problems.push(format!("{name}: the failed start answered {own}"));
        }
        let after_failure = h.signin.view();
        if after_failure != in_flight {
            problems.push(format!(
                "{name}: the late failure changed the newer attempt's state: {after_failure:?}, was {in_flight:?}"
            ));
        }

        gate_b.notify_one();
        let newer = b.await.expect("the newer start finishes");
        settle().await;
        if newer["status"] == "error" {
            problems.push(format!("{name}: the newer start answered {newer}"));
        }
        let next = poll(&h, kind).await;
        settle().await;
        if next != waiting() {
            problems.push(format!("{name}: the newer attempt's poll answered {next}"));
        }
        h.finish(name, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A sign-out resets the QR state to `waiting`; a start that fails after it must not undo that.
#[tokio::test(start_paused = true)]
async fn a_start_that_fails_after_a_sign_out_leaves_the_reset_state_alone() {
    let h = harness(vec![qr_start_rejected(), logout()], vec![keyring_delete()]);
    let gate = h.cm.hold("steamcm_signin_qr_start");
    let signin = h.signin.clone();
    let start = tokio::spawn(async move { signin.start_qr().await.to_wire() });
    settle().await;

    h.signin.sign_out().await;
    settle().await;
    let after_sign_out = h.signin.view();
    assert_eq!(after_sign_out.qr.to_wire(), waiting());
    assert_eq!(after_sign_out.sign_out_count, 1);

    gate.notify_one();
    let own = start.await.expect("the failing start finishes");
    settle().await;
    assert_eq!(own, json!({ "status": "error" }));
    assert_eq!(
        h.signin.view(),
        after_sign_out,
        "the late failure undid the sign-out's reset"
    );
    let mut problems = Vec::new();
    h.finish("sign-out", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// A start that succeeds late (quick 261203-nwv)
// ---------------------------------------------------------------------------------------------

/// One row of the late successful start table: start A is in flight when start B is made.
struct LateStart {
    name: &'static str,
    a_kind: Kind,
    a_entry: Value,
    a_flow: &'static str,
    b_kind: Kind,
    b_entry: Value,
    b_flow: &'static str,
    /// B is itself still in flight when A's reply lands (A is released first, then B).
    b_in_flight: bool,
}

fn start_channel(kind: Kind) -> &'static str {
    match kind {
        Kind::Qr => "steamcm_signin_qr_start",
        Kind::Cred => "steamcm_signin_credentials_start",
    }
}

fn spawn_start(h: &Harness, kind: Kind) -> tokio::task::JoinHandle<Value> {
    let signin = h.signin.clone();
    tokio::spawn(async move {
        match kind {
            Kind::Qr => signin.start_qr().await.to_wire(),
            Kind::Cred => signin.start_credentials(cred_args()).await.to_wire(),
        }
    })
}

/// A start whose reply opens with a usable flow, but lands after a newer start (of either kind) has moved the
/// attempt number: it must install no slot, cancel the flow it brought, by id, and answer `error`.
#[tokio::test(start_paused = true)]
async fn a_start_that_succeeds_after_a_newer_start_leaves_the_newer_attempt_alone() {
    let rows = vec![
        LateStart {
            name: "QR after QR",
            a_kind: Kind::Qr,
            a_entry: qr_start("flow-qr-a", URL_A),
            a_flow: "flow-qr-a",
            b_kind: Kind::Qr,
            b_entry: qr_start("flow-qr-b", URL_B),
            b_flow: "flow-qr-b",
            b_in_flight: false,
        },
        LateStart {
            name: "credentials after credentials",
            a_kind: Kind::Cred,
            a_entry: cred_start_guard("flow-cred-a"),
            a_flow: "flow-cred-a",
            b_kind: Kind::Cred,
            b_entry: cred_start_guard("flow-cred-b"),
            b_flow: "flow-cred-b",
            b_in_flight: false,
        },
        LateStart {
            name: "credentials with no guard after credentials",
            a_kind: Kind::Cred,
            a_entry: cred_start_waiting("flow-cred-a"),
            a_flow: "flow-cred-a",
            b_kind: Kind::Cred,
            b_entry: cred_start_guard("flow-cred-b"),
            b_flow: "flow-cred-b",
            b_in_flight: false,
        },
        LateStart {
            name: "QR after credentials",
            a_kind: Kind::Qr,
            a_entry: qr_start("flow-qr-a", URL_A),
            a_flow: "flow-qr-a",
            b_kind: Kind::Cred,
            b_entry: cred_start_guard("flow-cred-b"),
            b_flow: "flow-cred-b",
            b_in_flight: false,
        },
        LateStart {
            name: "credentials after QR",
            a_kind: Kind::Cred,
            a_entry: cred_start_guard("flow-cred-a"),
            a_flow: "flow-cred-a",
            b_kind: Kind::Qr,
            b_entry: qr_start("flow-qr-b", URL_B),
            b_flow: "flow-qr-b",
            b_in_flight: false,
        },
        LateStart {
            name: "QR after QR still in flight",
            a_kind: Kind::Qr,
            a_entry: qr_start("flow-qr-a", URL_A),
            a_flow: "flow-qr-a",
            b_kind: Kind::Qr,
            b_entry: qr_start("flow-qr-b", URL_B),
            b_flow: "flow-qr-b",
            b_in_flight: true,
        },
    ];
    // Every row runs and reports, so a failing row does not hide the ones after it.
    let mut problems: Vec<String> = Vec::new();
    for row in rows {
        let name = row.name;
        let h = harness(
            vec![
                row.a_entry,
                row.b_entry,
                cancel(row.a_flow),
                status(row.b_flow, waiting()),
            ],
            Vec::new(),
        );
        let gate_a = h.cm.hold(start_channel(row.a_kind));
        let a = spawn_start(&h, row.a_kind);
        settle().await;

        let mut b_pending = None;
        if row.b_in_flight {
            let gate_b = h.cm.hold(start_channel(row.b_kind));
            let b = spawn_start(&h, row.b_kind);
            settle().await;
            b_pending = Some((gate_b, b));
        } else {
            let b = start(&h, row.b_kind).await;
            settle().await;
            if b["status"] == "error" {
                problems.push(format!("{name}: the newer start answered {b}"));
            }
        }
        let before = h.signin.view();

        gate_a.notify_one();
        let own = a.await.expect("the late start finishes");
        settle().await;
        if own != json!({ "status": "error" }) {
            problems.push(format!("{name}: the late start answered {own}"));
        }
        let after = h.signin.view();
        if after != before {
            problems.push(format!(
                "{name}: the late start changed the newer attempt's state: {after:?}, was {before:?}"
            ));
        }

        if let Some((gate_b, b)) = b_pending {
            gate_b.notify_one();
            let newer = b.await.expect("the newer start finishes");
            settle().await;
            if newer["status"] == "error" {
                problems.push(format!("{name}: the newer start answered {newer}"));
            }
            let live = h.signin.view().session.map(|s| s.flow_id);
            if live.as_deref() != Some(row.b_flow) {
                problems.push(format!(
                    "{name}: the live slot after the newer start is {live:?}"
                ));
            }
        }

        // The newer attempt reads its own flow from the CM and answers that.
        h.order.take();
        let next = poll(&h, row.b_kind).await;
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
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A sign-out resets the sign-in state and drops the slot; a start that succeeds after it must not install a slot.
#[tokio::test(start_paused = true)]
async fn a_start_that_succeeds_after_a_sign_out_leaves_the_reset_state_alone() {
    let h = harness(
        vec![qr_start("flow-qr-a", URL_A), logout(), cancel("flow-qr-a")],
        vec![keyring_delete()],
    );
    let gate = h.cm.hold("steamcm_signin_qr_start");
    let start = spawn_start(&h, Kind::Qr);
    settle().await;

    h.signin.sign_out().await;
    settle().await;
    let after_sign_out = h.signin.view();
    assert!(after_sign_out.session.is_none());
    assert_eq!(after_sign_out.qr.to_wire(), waiting());
    assert_eq!(after_sign_out.sign_out_count, 1);

    gate.notify_one();
    let own = start.await.expect("the late start finishes");
    settle().await;
    let mut problems = Vec::new();
    if own != json!({ "status": "error" }) {
        problems.push(format!("the late start answered {own}"));
    }
    let after = h.signin.view();
    if after != after_sign_out {
        problems.push(format!(
            "the late start undid the sign-out's reset: {after:?}, was {after_sign_out:?}"
        ));
    }
    h.finish("sign-out", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
