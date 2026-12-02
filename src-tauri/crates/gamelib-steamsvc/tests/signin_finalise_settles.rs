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
//! The ports are the scripted ones of `tests/common` and `tests/signin_harness`. Every value here is synthetic.

mod common;
mod signin_harness;

use common::*;
use gamelib_steamsvc::ports::{ConfigPort, SignInChange};
use gamelib_steamsvc::signin::{CredentialArgs, SessionStatus};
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
fn persona_logon() -> Vec<Value> {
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
            "reply": { "ok": true, "result": { "personas": { STEAM_ID: { "player_name": PERSONA } } } },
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
        rust.extend(persona_logon());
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
