//! What a QR or credential poll tells the window while the finalise of a sign-in runs (quick 261203-chx, the todo
//! `2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds.md`).
//!
//! The recorded TypeScript answered `done` with no username as soon as the flow was done and finalised in the
//! background, so a finalise that then failed (a token the store would not keep, a sign-out) was heard as `done`
//! and then `error`. The Rust answers `done` only once the sign-in is committed and its finalise has settled,
//! and always with the username.
//!
//! While the finalise runs a poll answers `waiting` with `approved: true`: Steam has accepted the sign-in and GameLib
//! is finishing it, so the window shows that, stops its 110 s QR refresh and keeps polling. `approved` is never set
//! with another status, and the session state stays `waiting` until the finalise settles, so a poll before the
//! approval answers a plain `waiting`.
//!
//! A token store that never answers the write cannot keep the window on `waiting` for ever: the finalise gives the
//! write [`TOKEN_WRITE_BOUND_MS`], then the sign-in ends as a refused write does (the poll or the guard submit is
//! told it failed, the user gets the not-saved notice), and a write that lands later is deleted again. A persona
//! with an empty name is no name, so a `done` never carries an empty username.
//!
//! The ports are the scripted ones of `tests/common` and `tests/signin_harness`. Every value here is synthetic.

mod common;
mod signin_harness;

use common::*;
use std::time::Duration;

use gamelib_steamsvc::ports::{ConfigPort, SignInChange, TokenNotice};
use gamelib_steamsvc::signin::{CredentialArgs, GuardArgs, SessionStatus, TOKEN_WRITE_BOUND_MS};
use serde_json::{json, Value};
use signin_harness::*;

const TOKEN: &str = "fake-refresh-token-0001";
const ACCOUNT: &str = "synthetic-account";
const STEAM_ID: &str = "76561190000000001";
const URL_A: &str = "https://s.team/q/1/synthetic-a";
const PERSONA: &str = "Synthetic Persona";
const ACCOUNT_NAME: &str = "synthetic-user";
const PASSWORD: &str = "fake-password-0001";

fn qr_start(flow: &str, url: &str) -> Value {
    json!({
        "channel": "steamcm_signin_qr_start",
        "args": [],
        "reply": { "ok": true, "flowId": flow, "challengeUrl": url },
    })
}

fn cred_start_guard(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_credentials_start",
        "args": [{ "accountName": ACCOUNT_NAME, "password": PASSWORD }],
        "reply": {
            "ok": true, "flowId": flow, "status": "guardRequired",
            "guardType": "device", "canApprove": true,
        },
    })
}

fn status_waiting(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_status",
        "args": [{ "flowId": flow }],
        "reply": { "status": "waiting" },
    })
}

fn status_done(flow: &str, account: &str) -> Value {
    json!({
        "channel": "steamcm_signin_status",
        "args": [{ "flowId": flow }],
        "reply": {
            "status": "done",
            "refreshToken": TOKEN,
            "accountName": account,
            "steamId": STEAM_ID,
        },
    })
}

fn keyring_set() -> Value {
    json!({ "op": "set", "slot": TOKEN_SLOT, "value": TOKEN, "atMs": 0 })
}

/// The persona logon of a committed sign-in, in the order the recordings hold it.
fn persona_logon(name: &str) -> Vec<Value> {
    vec![
        json!({
            "channel": "steamcm_session_acquire",
            "args": [{ "refreshToken": TOKEN, "reason": "login", "logonId": 0 }],
            "reply": { "ok": true, "leaseId": 1, "steamId": STEAM_ID },
        }),
        json!({
            "channel": "steamcm_licenses",
            "args": [{ "leaseId": 1 }],
            "reply": { "ok": true, "result": [] },
        }),
        json!({
            "channel": "steamcm_personas",
            "args": [{ "leaseId": 1, "steamIds": [STEAM_ID] }],
            "reply": { "ok": true, "result": { "personas": { STEAM_ID: { "player_name": name } } } },
        }),
        json!({
            "channel": "steamcm_session_release",
            "args": [{ "leaseId": 1 }],
            "reply": { "ok": true },
        }),
    ]
}

/// A harness over one inline step holding the CM calls and keyring calls the test makes, in call order.
fn harness(rust: Vec<Value>, keyring: Vec<Value>) -> Harness {
    let case = Case {
        id: "signin_finalise_settles-inline".to_string(),
        value: json!({
            "family": "signin_qr",
            "case": "signin_finalise_settles-inline",
            "seed": { "config": Value::Null, "metadata": null, "files": {} },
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

fn cred_args() -> CredentialArgs {
    CredentialArgs {
        account_name: ACCOUNT_NAME.to_string(),
        password: PASSWORD.to_string(),
    }
}

fn signed_in_count(h: &Harness) -> usize {
    h.sink
        .all()
        .iter()
        .filter(|change| **change == SignInChange::SignedIn)
        .count()
}

/// A poll before the approval answers a plain `waiting`. A poll that reads `done` while the token write is held
/// answers `waiting` with `approved` and leaves the state `waiting`, and so does every poll after it, with no CM
/// call. `done` comes once the write has landed, with the username, and the sign-in is committed exactly once.
#[tokio::test(start_paused = true)]
async fn a_poll_answers_done_only_once_the_sign_in_has_settled() {
    capture_logs();
    let mut problems: Vec<String> = Vec::new();
    for credentials in [false, true] {
        let name = if credentials {
            "credential poll"
        } else {
            "QR poll"
        };
        let mut rust = if credentials {
            vec![cred_start_guard("flow-cred-a")]
        } else {
            vec![qr_start("flow-qr-a", URL_A)]
        };
        let (flow, account) = if credentials {
            ("flow-cred-a", ACCOUNT_NAME)
        } else {
            ("flow-qr-a", ACCOUNT)
        };
        rust.push(status_waiting(flow));
        rust.push(status_done(flow, account));
        rust.extend(persona_logon(PERSONA));
        let h = harness(rust, vec![keyring_set()]);
        if credentials {
            let reply = h.signin.start_credentials(cred_args()).await.to_wire();
            if reply["status"] != "guard_required" {
                problems.push(format!("{name}: the start answered {reply}"));
            }
        } else {
            h.signin.start_qr().await;
        }
        h.order.take();

        let poll = |h: &Harness| {
            let signin = h.signin.clone();
            async move {
                if credentials {
                    signin.poll_credentials().await.to_wire()
                } else {
                    signin.poll_qr().await.to_wire()
                }
            }
        };
        let state = |h: &Harness| {
            let view = h.signin.view();
            if credentials {
                view.cred
            } else {
                view.qr
            }
        };

        // Before the approval: a plain `waiting`.
        let first = poll(&h).await;
        if first != json!({ "status": "waiting" }) {
            problems.push(format!(
                "{name}: the poll before the approval answered {first}"
            ));
        }
        settle().await;
        h.order.take();

        // The approval, with the token write held: `waiting` with `approved`, the state `waiting`, finalising.
        let write_gate = h.tokens.hold_write();
        let approved = poll(&h).await;
        settle().await;
        let want_approved = json!({ "status": "waiting", "approved": true });
        if approved != want_approved {
            problems.push(format!(
                "{name}: the poll that read done answered {approved}"
            ));
        }
        if state(&h).status != SessionStatus::Waiting {
            problems.push(format!("{name}: the state was {:?}", state(&h)));
        }
        if !h.signin.view().session.is_some_and(|slot| slot.finalising) {
            problems.push(format!("{name}: the slot is not finalising"));
        }
        if h.config.get("isLoggedIn").is_some() || signed_in_count(&h) != 0 {
            problems.push(format!(
                "{name}: the sign-in was committed before the write landed"
            ));
        }
        h.order.take();

        // A second poll answers the same and makes no call at all.
        let second = poll(&h).await;
        settle().await;
        if second != want_approved {
            problems.push(format!("{name}: the second poll answered {second}"));
        }
        let calls = h.order.take();
        if !calls.is_empty() {
            problems.push(format!("{name}: the second poll made calls {calls:?}"));
        }

        // The write lands: `done`, with the username, and one commit.
        write_gate.notify_one();
        settle().await;
        let done = poll(&h).await;
        settle().await;
        if done != json!({ "status": "done", "username": PERSONA }) {
            problems.push(format!(
                "{name}: the poll after the finalise answered {done}"
            ));
        }
        if h.config.get("isLoggedIn").is_none() || signed_in_count(&h) != 1 {
            problems.push(format!(
                "{name}: the sign-in was not committed exactly once"
            ));
        }
        h.finish(name, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn keyring_delete_at(at_ms: u64) -> Value {
    json!({ "op": "delete", "slot": TOKEN_SLOT, "atMs": at_ms, "reply": null })
}

fn guard_submit(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_guard_submit",
        "args": [{ "flowId": flow, "code": "KQM4F" }],
        "reply": { "ok": true },
    })
}

fn cred_start_email(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_credentials_start",
        "args": [{ "accountName": ACCOUNT_NAME, "password": PASSWORD }],
        "reply": {
            "ok": true, "flowId": flow, "status": "guardRequired",
            "guardType": "email", "canApprove": false,
        },
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    QrPoll,
    CredentialPoll,
    GuardSubmit,
}

/// A token write that never answers ends the sign-in at the bound, on every way a sign-in finishes. One
/// millisecond before it a poll still answers `waiting` with `approved` and the guard submit is still pending. At
/// the bound the polls answer `error` and the submit `expired`, the user is told once, and nothing is committed.
/// The write lands later: its token is deleted again, once, and nothing else changes.
#[tokio::test(start_paused = true)]
async fn a_token_write_that_never_answers_ends_the_sign_in() {
    capture_logs();
    let mut problems: Vec<String> = Vec::new();
    for way in [Way::QrPoll, Way::CredentialPoll, Way::GuardSubmit] {
        let name = match way {
            Way::QrPoll => "QR poll",
            Way::CredentialPoll => "credential poll",
            Way::GuardSubmit => "guard submit",
        };
        let (rust, want_calls): (Vec<Value>, Vec<&str>) = match way {
            Way::QrPoll => (
                vec![
                    qr_start("flow-qr-a", URL_A),
                    status_done("flow-qr-a", ACCOUNT),
                ],
                vec![
                    "steamcm_signin_qr_start",
                    "steamcm_signin_status",
                    "keyring_set",
                ],
            ),
            Way::CredentialPoll => (
                vec![
                    cred_start_guard("flow-cred-a"),
                    status_done("flow-cred-a", ACCOUNT_NAME),
                ],
                vec![
                    "steamcm_signin_credentials_start",
                    "steamcm_signin_status",
                    "keyring_set",
                ],
            ),
            Way::GuardSubmit => (
                vec![
                    cred_start_email("flow-cred-a"),
                    guard_submit("flow-cred-a"),
                    status_done("flow-cred-a", ACCOUNT_NAME),
                ],
                vec![
                    "steamcm_signin_credentials_start",
                    "steamcm_signin_guard_submit",
                    "steamcm_signin_status",
                    "keyring_set",
                ],
            ),
        };
        let h = harness(
            rust,
            vec![keyring_set(), keyring_delete_at(TOKEN_WRITE_BOUND_MS)],
        );
        let write_gate = h.tokens.hold_write();
        let mut submit = None;
        match way {
            Way::QrPoll => {
                h.signin.start_qr().await;
                h.signin.poll_qr().await;
            }
            Way::CredentialPoll => {
                h.signin.start_credentials(cred_args()).await;
                h.signin.poll_credentials().await;
            }
            Way::GuardSubmit => {
                h.signin.start_credentials(cred_args()).await;
                let signin = h.signin.clone();
                submit = Some(tokio::spawn(async move {
                    signin
                        .submit_guard(GuardArgs {
                            code: "KQM4F".to_string(),
                        })
                        .await
                        .to_wire()
                }));
            }
        }
        settle().await;
        let poll = |h: &Harness| {
            let signin = h.signin.clone();
            async move {
                match way {
                    Way::QrPoll => signin.poll_qr().await.to_wire(),
                    _ => signin.poll_credentials().await.to_wire(),
                }
            }
        };
        let approved = json!({ "status": "waiting", "approved": true });

        // One millisecond before the bound: still waiting on the store.
        tokio::time::advance(Duration::from_millis(TOKEN_WRITE_BOUND_MS - 1)).await;
        settle().await;
        match &submit {
            Some(handle) => {
                if handle.is_finished() {
                    problems.push(format!("{name}: the submit ended before the bound"));
                }
            }
            None => {
                let before = poll(&h).await;
                if before != approved {
                    problems.push(format!(
                        "{name}: the poll before the bound answered {before}"
                    ));
                }
            }
        }
        if !h.sink.notices().is_empty() {
            problems.push(format!("{name}: a notice was sent before the bound"));
        }

        // At the bound: the sign-in ends as a refused write does.
        tokio::time::advance(Duration::from_millis(1)).await;
        settle().await;
        match submit.take() {
            Some(handle) => {
                if handle.is_finished() {
                    let reply = handle.await.expect("the submit finishes");
                    if reply != json!({ "status": "error", "reason": "expired" }) {
                        problems.push(format!("{name}: the submit answered {reply}"));
                    }
                } else {
                    handle.abort();
                    problems.push(format!("{name}: the submit was still pending at the bound"));
                }
            }
            None => {
                let at_bound = poll(&h).await;
                if at_bound != json!({ "status": "error" }) {
                    problems.push(format!("{name}: the poll at the bound answered {at_bound}"));
                }
            }
        }
        if h.sink.notices() != vec![TokenNotice::NotSaved] {
            problems.push(format!("{name}: the notices were {:?}", h.sink.notices()));
        }
        if h.config.get("isLoggedIn").is_some() || signed_in_count(&h) != 0 {
            problems.push(format!("{name}: the sign-in was committed"));
        }
        let calls = h.order.take();
        if calls != want_calls {
            problems.push(format!(
                "{name}: the calls were {calls:?}, expected {want_calls:?} (no CM call after the status read)"
            ));
        }
        let at_bound_view = h.signin.view();

        // The write lands late: its token is deleted again, and nothing else moves.
        write_gate.notify_one();
        settle().await;
        let late = h.order.take();
        if late != vec!["keyring_delete".to_string()] {
            problems.push(format!(
                "{name}: after the late write the calls were {late:?}"
            ));
        }
        if h.signin.view() != at_bound_view {
            problems.push(format!("{name}: the late write changed the sign-in state"));
        }
        if h.sink.notices() != vec![TokenNotice::NotSaved] {
            problems.push(format!(
                "{name}: the notices after the late write were {:?}",
                h.sink.notices()
            ));
        }
        if h.config.get("isLoggedIn").is_some() || signed_in_count(&h) != 0 {
            problems.push(format!("{name}: the late write committed the sign-in"));
        }
        h.finish(name, &mut problems);
    }
    // No log line holds a secret of the sign-in.
    for secret in [TOKEN, ACCOUNT, ACCOUNT_NAME, PASSWORD, "KQM4F"] {
        let lines = lines_holding(secret);
        if !lines.is_empty() {
            problems.push(format!("a log line holds a secret: {lines:?}"));
        }
    }
    assert!(captured_count() > 0, "the log capture saw nothing");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The CM client reads a persona's name with protobuf's empty default, so an empty `player_name` is no name: the
/// account name stays, and the window is never told `done` with a username it cannot show.
#[tokio::test(start_paused = true)]
async fn a_persona_without_a_name_signs_in_with_the_account_name() {
    let mut rust = vec![
        qr_start("flow-qr-a", URL_A),
        status_done("flow-qr-a", ACCOUNT),
    ];
    rust.extend(persona_logon(""));
    let h = harness(rust, vec![keyring_set()]);
    h.signin.start_qr().await;
    let approved = h.signin.poll_qr().await.to_wire();
    settle().await;
    let done = h.signin.poll_qr().await.to_wire();

    let mut problems: Vec<String> = Vec::new();
    if approved != json!({ "status": "waiting", "approved": true }) {
        problems.push(format!("the poll that read done answered {approved}"));
    }
    if done != json!({ "status": "done", "username": ACCOUNT }) {
        problems.push(format!("the poll after the finalise answered {done}"));
    }
    let stored = h
        .config
        .inner
        .document()
        .map(|document| document["userData"]["username"].clone());
    if stored != Some(json!(ACCOUNT)) {
        problems.push(format!("userData.username was {stored:?}"));
    }
    h.finish("persona without a name", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
