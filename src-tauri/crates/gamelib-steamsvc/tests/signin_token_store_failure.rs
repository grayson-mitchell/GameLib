//! What a refused token delete and a refused token write leave, and what the user is told (quick 261203-a4l, the
//! two todos `2026-12-02-steam-token-failed-clear-and-write-are-silent.md` and
//! `2026-12-02-steam-sign-in-token-write-failure-still-signs-in.md`). They are one defect seen from two ends:
//! `CachedToken::write` and `CachedToken::clear` threw away what the token store answered.
//!
//! - A failed DELETE does not undo a sign-out: keeping the account signed in because the Keychain refused would
//!   leave the user with no way out. The account is signed out completely (`isLoggedIn`, `userData` and
//!   `credentialsMissing` gone, one `SignedOut`), the user is told once that the saved sign-in is still on this
//!   computer, and the token left behind is never read or used (every reader asks `isLoggedIn` first). The
//!   background finalise of a sign-in that a sign-out superseded says so too, because by then a signed-out
//!   account's token is stored; after a newer start it says nothing, the newer attempt's write replaces the slot.
//! - A failed WRITE is not a sign-in: no `isLoggedIn`, no `userData`, no `SignedIn`, no epoch bump, no CM logon,
//!   nothing cached, and the user is told once. It deletes nothing, because it stored nothing and the slot may hold
//!   an earlier account's token (or a newer attempt's).
//!
//! The ports are the scripted ones of `tests/common` and `tests/signin_harness`; the refusals are scripted
//! keyring entries, never a real password store. Every value here is synthetic.

mod common;
mod signin_harness;

use common::*;
use gamelib_steamsvc::ports::{ConfigPort, Outcome, SignInChange, TokenNotice};
use gamelib_steamsvc::probe::probe_credential_presence;
use gamelib_steamsvc::session::AcquireReply;
use serde_json::{json, Value};
use signin_harness::*;

const TOKEN: &str = "fake-refresh-token-0001";
const ACCOUNT: &str = "synthetic-account";
const STEAM_ID: &str = "76561190000000001";
const URL_A: &str = "https://s.team/q/1/synthetic-a";
const URL_B: &str = "https://s.team/q/1/synthetic-b";

fn qr_start(flow: &str, url: &str) -> Value {
    json!({
        "channel": "steamcm_signin_qr_start",
        "args": [],
        "reply": { "ok": true, "flowId": flow, "challengeUrl": url },
    })
}

fn status_done(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_status",
        "args": [{ "flowId": flow }],
        "reply": {
            "status": "done",
            "refreshToken": TOKEN,
            "accountName": ACCOUNT,
            "steamId": STEAM_ID,
        },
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

/// A delete the store refused.
fn keyring_delete_refused() -> Value {
    json!({
        "op": "delete",
        "slot": TOKEN_SLOT,
        "atMs": 0,
        "reject": "keyring:unavailable:denied",
    })
}

/// A config document of an account that is signed in with its credentials flagged missing.
fn signed_in_config() -> Value {
    json!({
        "isLoggedIn": true,
        "credentialsMissing": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } },
        "userData": { "username": "synthetic-user", "steamId": STEAM_ID },
    })
}

/// A harness over one inline step holding the CM calls and keyring calls the test makes, in call order, from a
/// seed config document (`Value::Null` for none).
fn harness(config: Value, rust: Vec<Value>, keyring: Vec<Value>) -> Harness {
    let case = Case {
        id: "signin_token_store_failure-inline".to_string(),
        value: json!({
            "family": "signin_qr",
            "case": "signin_token_store_failure-inline",
            "seed": { "config": config, "metadata": null, "files": {} },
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

fn keyring_calls(order: &[String]) -> Vec<&String> {
    order.iter().filter(|e| e.starts_with("keyring_")).collect()
}

fn text(problems: &[String]) -> String {
    problems.join("\n")
}

/// A sign-out whose delete is refused still signs out, says so once, and leaves a token nothing reads.
#[tokio::test(start_paused = true)]
async fn a_sign_out_whose_delete_fails_signs_out_says_so_and_leaves_the_token_unused() {
    let h = harness(
        signed_in_config(),
        vec![logout()],
        vec![keyring_delete_refused()],
    );
    h.signin.sign_out().await;
    settle().await;

    let mut problems: Vec<String> = Vec::new();
    if h.sink.all() != vec![SignInChange::SignedOut] {
        problems.push(format!(
            "the sink heard {:?}, expected exactly one SignedOut",
            h.sink.all()
        ));
    }
    if h.sink.notices() != vec![TokenNotice::NotRemoved] {
        problems.push(format!(
            "the notices were {:?}, expected [NotRemoved]",
            h.sink.notices()
        ));
    }
    for key in ["isLoggedIn", "userData", "credentialsMissing"] {
        if h.config.get(key).is_some() {
            problems.push(format!("{key} survived the sign-out"));
        }
    }
    h.order.take();

    // The token that stayed behind is never read or used: not signed in, so the logon is refused and the probe
    // answers unknown, with no keyring call and no CM call.
    match h.policy.acquire("user-refresh").await {
        AcquireReply::Refused(refusal) if refusal.as_str() == "not-signed-in" => {}
        other => problems.push(format!(
            "the logon after the sign-out was {other:?}, expected a refusal as not signed in"
        )),
    }
    let verdict = probe_credential_presence(&*h.config, &h.trigger, &h.cached).await;
    if verdict != Outcome::Unknown {
        problems.push(format!("the probe answered {}", verdict.as_str()));
    }
    let after = h.order.take();
    if !after.is_empty() {
        problems.push(format!("a call was made after the sign-out: {after:?}"));
    }
    h.finish("sign-out", &mut problems);
    assert!(problems.is_empty(), "{}", text(&problems));
}

/// A QR sign-in whose finalise is superseded while its token write is held, then the write lands and the
/// finalise's own delete is refused. Row sign-out: a signed-out account's token is still stored, and the user is
/// told. Row newer start: nobody signed out and the newer attempt's write replaces the slot, so nothing is said.
#[tokio::test(start_paused = true)]
async fn a_superseded_finalise_that_cannot_delete_what_it_wrote_says_so_after_a_sign_out_only() {
    struct Row {
        name: &'static str,
        rust: Vec<Value>,
        keyring: Vec<Value>,
        sign_out: bool,
        want: Vec<TokenNotice>,
    }
    let rows = vec![
        Row {
            name: "sign-out",
            rust: vec![
                qr_start("flow-qr-a", URL_A),
                status_done("flow-qr-a"),
                cancel("flow-qr-a"),
                logout(),
            ],
            // The set, the sign-out's own delete (answered), the finalise's delete (refused).
            keyring: vec![keyring_set(), keyring_delete(), keyring_delete_refused()],
            sign_out: true,
            want: vec![TokenNotice::NotRemoved],
        },
        Row {
            name: "newer start",
            rust: vec![
                qr_start("flow-qr-a", URL_A),
                status_done("flow-qr-a"),
                cancel("flow-qr-a"),
                qr_start("flow-qr-b", URL_B),
            ],
            keyring: vec![keyring_set(), keyring_delete_refused()],
            sign_out: false,
            want: Vec::new(),
        },
    ];
    // Every row runs and reports, so a failing row does not hide the one after it.
    let mut problems: Vec<String> = Vec::new();
    for row in rows {
        let h = harness(Value::Null, row.rust, row.keyring);
        h.signin.start_qr().await;
        let write_gate = h.tokens.hold_write();
        let poll = h.signin.poll_qr().await;
        settle().await;
        if poll.to_wire() != json!({ "status": "done" }) {
            problems.push(format!(
                "{}: the poll answered {}",
                row.name,
                poll.to_wire()
            ));
        }
        if row.sign_out {
            h.signin.sign_out().await;
        } else {
            h.signin.start_qr().await;
        }
        settle().await;
        write_gate.notify_one();
        settle().await;

        if h.sink.notices() != row.want {
            problems.push(format!(
                "{}: the notices were {:?}, expected {:?}",
                row.name,
                h.sink.notices(),
                row.want
            ));
        }
        if h.config.get("isLoggedIn").is_some() {
            problems.push(format!("{}: isLoggedIn was set", row.name));
        }
        if h.sink.all().contains(&SignInChange::SignedIn) {
            problems.push(format!("{}: SignedIn was sent", row.name));
        }
        let order = h.order.take();
        let calls = keyring_calls(&order);
        let want_calls = if row.sign_out { 3 } else { 2 };
        if calls.len() != want_calls {
            problems.push(format!("{}: keyring calls {order:?}", row.name));
        }
        h.finish(row.name, &mut problems);
    }
    assert!(problems.is_empty(), "{}", text(&problems));
}
