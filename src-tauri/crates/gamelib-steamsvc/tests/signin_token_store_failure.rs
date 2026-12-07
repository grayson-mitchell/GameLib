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
use gamelib_steamsvc::signin::{CredentialArgs, GuardArgs};
use gamelib_steamsvc::token::TokenOutcome;
use serde_json::{json, Value};
use signin_harness::*;

const TOKEN: &str = "fake-refresh-token-0001";
const ACCOUNT: &str = "synthetic-account";
const STEAM_ID: &str = "76561190000000001";
const URL_A: &str = "https://s.team/q/1/synthetic-a";
const URL_B: &str = "https://s.team/q/1/synthetic-b";
const PERSONA: &str = "Synthetic Persona";
const ACCOUNT_NAME: &str = "synthetic-user";
const PASSWORD: &str = "fake-password-0001";
const OLDER_TOKEN: &str = "fake-refresh-token-older";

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

/// A write the store refused.
fn keyring_set_refused() -> Value {
    json!({
        "op": "set",
        "slot": TOKEN_SLOT,
        "value": TOKEN,
        "atMs": 0,
        "reject": "keyring:unavailable:denied",
    })
}

/// A read of the slot, answered with `reply` (`null` is an empty slot).
fn keyring_get(reply: Value) -> Value {
    json!({ "op": "get", "slot": TOKEN_SLOT, "atMs": 0, "reply": reply })
}

fn cred_args() -> CredentialArgs {
    CredentialArgs {
        account_name: ACCOUNT_NAME.to_string(),
        password: PASSWORD.to_string(),
    }
}

fn cred_start(reply: Value) -> Value {
    json!({
        "channel": "steamcm_signin_credentials_start",
        "args": [{ "accountName": ACCOUNT_NAME, "password": PASSWORD }],
        "reply": reply,
    })
}

fn status_done_cred(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_status",
        "args": [{ "flowId": flow }],
        "reply": {
            "status": "done",
            "refreshToken": TOKEN,
            "accountName": ACCOUNT_NAME,
            "steamId": STEAM_ID,
        },
    })
}

fn guard_submit(flow: &str) -> Value {
    json!({
        "channel": "steamcm_signin_guard_submit",
        "args": [{ "flowId": flow, "code": "KQM4F" }],
        "reply": { "ok": true },
    })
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
        if poll.to_wire() != json!({ "status": "waiting", "approved": true }) {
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

// ---------------------------------------------------------------------------------------------
// A refused write
// ---------------------------------------------------------------------------------------------

/// The four ways a sign-in finishes, each over a keyring that refuses the token write.
#[derive(Clone, Copy)]
enum Finish {
    QrPoll,
    CredentialPoll,
    CredentialStartSettles,
    GuardSubmit,
}

/// A sign-in whose token write is refused is not a sign-in, on every way a sign-in finishes: nothing is committed
/// (no config document, no change at the sink, no CM call after the flow's status read), the window is told
/// `error`, the user is told once, and nothing is cached: the next read asks the store once.
#[tokio::test(start_paused = true)]
async fn a_sign_in_whose_token_write_fails_is_not_signed_in() {
    capture_logs();
    let rows: Vec<(&str, Finish, Vec<Value>, Vec<&str>)> = vec![
        (
            "QR poll",
            Finish::QrPoll,
            vec![qr_start("flow-qr-a", URL_A), status_done("flow-qr-a")],
            vec![
                "steamcm_signin_qr_start",
                "steamcm_signin_status",
                "keyring_set",
            ],
        ),
        (
            "credential poll",
            Finish::CredentialPoll,
            vec![
                cred_start(json!({
                    "ok": true, "flowId": "flow-cred-a", "status": "waiting", "canApprove": true,
                })),
                status_done_cred("flow-cred-a"),
            ],
            vec![
                "steamcm_signin_credentials_start",
                "steamcm_signin_status",
                "keyring_set",
            ],
        ),
        (
            "credential start that settles",
            Finish::CredentialStartSettles,
            vec![
                cred_start(json!({ "ok": true, "flowId": "flow-cred-a", "status": "waiting" })),
                status_done_cred("flow-cred-a"),
            ],
            vec![
                "steamcm_signin_credentials_start",
                "steamcm_signin_status",
                "keyring_set",
            ],
        ),
        (
            "guard submit",
            Finish::GuardSubmit,
            vec![
                cred_start(json!({
                    "ok": true, "flowId": "flow-cred-a", "status": "guardRequired",
                    "guardType": "email", "canApprove": false,
                })),
                guard_submit("flow-cred-a"),
                status_done_cred("flow-cred-a"),
            ],
            vec![
                "steamcm_signin_credentials_start",
                "steamcm_signin_guard_submit",
                "steamcm_signin_status",
                "keyring_set",
            ],
        ),
    ];
    let mut problems: Vec<String> = Vec::new();
    for (name, finish, rust, want_order) in rows {
        let h = harness(
            Value::Null,
            rust,
            vec![keyring_set_refused(), keyring_get(Value::Null)],
        );
        // The replies, in the order the window hears them.
        let mut replies: Vec<Value> = Vec::new();
        let want_replies: Vec<Value> = match finish {
            Finish::QrPoll => {
                h.signin.start_qr().await;
                replies.push(h.signin.poll_qr().await.to_wire());
                settle().await;
                replies.push(h.signin.poll_qr().await.to_wire());
                vec![
                    json!({ "status": "waiting", "approved": true }),
                    json!({ "status": "error" }),
                ]
            }
            Finish::CredentialPoll => {
                h.signin.start_credentials(cred_args()).await;
                replies.push(h.signin.poll_credentials().await.to_wire());
                settle().await;
                replies.push(h.signin.poll_credentials().await.to_wire());
                vec![
                    json!({ "status": "waiting", "approved": true }),
                    json!({ "status": "error" }),
                ]
            }
            Finish::CredentialStartSettles => {
                replies.push(h.signin.start_credentials(cred_args()).await.to_wire());
                vec![json!({ "status": "error" })]
            }
            Finish::GuardSubmit => {
                h.signin.start_credentials(cred_args()).await;
                let guard = GuardArgs {
                    code: "KQM4F".to_string(),
                };
                replies.push(h.signin.submit_guard(guard).await.to_wire());
                vec![json!({ "status": "error", "reason": "expired" })]
            }
        };
        settle().await;
        if replies != want_replies {
            problems.push(format!(
                "{name}: the window heard {replies:?}, expected {want_replies:?}"
            ));
        }
        if normalise_document(h.config.inner.document().as_ref()).is_some() {
            problems.push(format!(
                "{name}: a config document was written: {:?}",
                h.config.inner.document()
            ));
        }
        if !h.sink.all().is_empty() {
            problems.push(format!("{name}: the sink heard {:?}", h.sink.all()));
        }
        if h.sink.notices() != vec![TokenNotice::NotSaved] {
            problems.push(format!(
                "{name}: the notices were {:?}, expected [NotSaved]",
                h.sink.notices()
            ));
        }
        let order = h.order.take();
        if order != want_order {
            problems.push(format!(
                "{name}: the calls were {order:?}, expected {want_order:?} (no CM call after the status read)"
            ));
        }
        // Nothing was cached: the first read asks the store, and it answers what the store holds (empty).
        let first = h.cached.read("test").await;
        let second = h.cached.read("test").await;
        if first != TokenOutcome::Absent || second != TokenOutcome::Absent {
            problems.push(format!(
                "{name}: the reads answered {first:?} and {second:?}"
            ));
        }
        let reads = h.order.take();
        if reads != vec!["keyring_get".to_string()] {
            problems.push(format!(
                "{name}: the two reads made the calls {reads:?}, expected one keyring_get"
            ));
        }
        h.finish(name, &mut problems);
    }
    // No log line holds a secret of the sign-in (T-a4l-04).
    for secret in [TOKEN, ACCOUNT, ACCOUNT_NAME, PASSWORD] {
        let lines = lines_holding(secret);
        if !lines.is_empty() {
            problems.push(format!("a log line holds a secret: {lines:?}"));
        }
    }
    assert!(captured_count() > 0, "the log capture saw nothing");
    assert!(problems.is_empty(), "{}", text(&problems));
}

/// The account that was signed in before keeps its config document and its stored token as they were.
#[tokio::test(start_paused = true)]
async fn a_failed_sign_in_leaves_an_account_that_was_already_signed_in_as_it_was() {
    let h = harness(
        signed_in_config(),
        vec![qr_start("flow-qr-a", URL_A), status_done("flow-qr-a")],
        vec![keyring_set_refused(), keyring_get(json!(OLDER_TOKEN))],
    );
    let before = h.config.inner.document();
    assert!(before.is_some(), "the seed is a signed-in document");
    h.signin.start_qr().await;
    h.signin.poll_qr().await;
    settle().await;

    let mut problems: Vec<String> = Vec::new();
    let after = h.config.inner.document();
    if after != before {
        problems.push(format!(
            "the config document changed: {after:?}, was {before:?}"
        ));
    }
    if !h.sink.all().is_empty() {
        problems.push(format!("the sink heard {:?}", h.sink.all()));
    }
    let order = h.order.take();
    if order.iter().any(|entry| entry == "keyring_delete") {
        problems.push(format!("a delete was made: {order:?}"));
    }
    if h.sink.notices() != vec![TokenNotice::NotSaved] {
        problems.push(format!("the notices were {:?}", h.sink.notices()));
    }
    let read = h.cached.read("test").await;
    if read.token() != Some(OLDER_TOKEN) {
        problems.push(format!("the store's token was not the older one: {read:?}"));
    }
    h.finish("already signed in", &mut problems);
    assert!(problems.is_empty(), "{}", text(&problems));
}

/// A write that fails after the attempt was superseded stored nothing, so there is nothing to take back: a delete
/// could remove the token of the account that signed in before, or of a newer attempt.
#[tokio::test(start_paused = true)]
async fn a_failed_write_of_a_superseded_attempt_deletes_nothing_and_says_nothing() {
    let rows = [("sign-out", true), ("newer start", false)];
    let mut problems: Vec<String> = Vec::new();
    for (name, sign_out) in rows {
        let (rust, keyring) = if sign_out {
            (
                vec![
                    qr_start("flow-qr-a", URL_A),
                    status_done("flow-qr-a"),
                    cancel("flow-qr-a"),
                    logout(),
                ],
                // The refused write, and the sign-out's own delete: no other keyring call is scripted.
                vec![keyring_set_refused(), keyring_delete()],
            )
        } else {
            (
                vec![
                    qr_start("flow-qr-a", URL_A),
                    status_done("flow-qr-a"),
                    cancel("flow-qr-a"),
                    qr_start("flow-qr-b", URL_B),
                ],
                vec![keyring_set_refused()],
            )
        };
        let h = harness(Value::Null, rust, keyring);
        h.signin.start_qr().await;
        let write_gate = h.tokens.hold_write();
        h.signin.poll_qr().await;
        settle().await;
        if sign_out {
            h.signin.sign_out().await;
        } else {
            h.signin.start_qr().await;
        }
        settle().await;
        let after_other = h.signin.view();
        h.order.take();
        write_gate.notify_one();
        settle().await;

        if !h.order.take().is_empty() {
            problems.push(format!("{name}: a call was made after the write failed"));
        }
        if !h.sink.notices().is_empty() {
            problems.push(format!("{name}: the finalise said {:?}", h.sink.notices()));
        }
        if h.signin.view() != after_other {
            problems.push(format!(
                "{name}: the failed write changed the sign-in state"
            ));
        }
        if h.config.get("isLoggedIn").is_some() {
            problems.push(format!("{name}: isLoggedIn was set"));
        }
        h.finish(name, &mut problems);
    }
    assert!(problems.is_empty(), "{}", text(&problems));
}

/// The token a failed sign-out left behind is never picked up by a sign-in whose own write failed: GameLib cannot
/// show account B while it logs on as account A (T-a4l-01).
#[tokio::test(start_paused = true)]
async fn a_token_left_by_a_failed_sign_out_is_not_picked_up_by_a_failed_sign_in() {
    let h = harness(
        signed_in_config(),
        vec![
            logout(),
            qr_start("flow-qr-a", URL_A),
            status_done("flow-qr-a"),
        ],
        vec![keyring_delete_refused(), keyring_set_refused()],
    );
    h.signin.sign_out().await;
    settle().await;
    h.signin.start_qr().await;
    h.signin.poll_qr().await;
    settle().await;
    h.order.take();

    let mut problems: Vec<String> = Vec::new();
    if h.config.get("isLoggedIn").is_some() {
        problems.push("isLoggedIn is set again".to_string());
    }
    match h.policy.acquire("user-refresh").await {
        AcquireReply::Refused(refusal) if refusal.as_str() == "not-signed-in" => {}
        other => problems.push(format!(
            "the logon was {other:?}, expected a refusal as not signed in"
        )),
    }
    let after = h.order.take();
    if !after.is_empty() {
        problems.push(format!("a keyring or CM call was made: {after:?}"));
    }
    if h.sink.notices() != vec![TokenNotice::NotRemoved, TokenNotice::NotSaved] {
        problems.push(format!("the notices were {:?}", h.sink.notices()));
    }
    h.finish("failed sign-out then failed sign-in", &mut problems);
    assert!(problems.is_empty(), "{}", text(&problems));
}

/// A refused write is not final: the next attempt whose write the store confirms signs in, and says nothing more.
#[tokio::test(start_paused = true)]
async fn a_second_attempt_whose_write_lands_signs_in() {
    let mut rust = vec![
        qr_start("flow-qr-a", URL_A),
        status_done("flow-qr-a"),
        cancel("flow-qr-a"),
        qr_start("flow-qr-b", URL_B),
        status_done("flow-qr-b"),
    ];
    rust.extend(persona_logon());
    let h = harness(
        Value::Null,
        rust,
        vec![keyring_set_refused(), keyring_set()],
    );
    h.signin.start_qr().await;
    h.signin.poll_qr().await;
    settle().await;
    h.signin.start_qr().await;
    let first = h.signin.poll_qr().await.to_wire();
    settle().await;
    let second = h.signin.poll_qr().await.to_wire();

    let mut problems: Vec<String> = Vec::new();
    if first != json!({ "status": "waiting", "approved": true }) {
        problems.push(format!("the second attempt's poll answered {first}"));
    }
    if second != json!({ "status": "done", "username": PERSONA }) {
        problems.push(format!("the poll after the finalise answered {second}"));
    }
    if h.config.get("isLoggedIn").is_none() {
        problems.push("isLoggedIn was not set".to_string());
    }
    // The persona logon of the committed sign-in also reports its healthy verdict, which moves nothing.
    let signed_in = h
        .sink
        .all()
        .iter()
        .filter(|change| **change == SignInChange::SignedIn)
        .count();
    if signed_in != 1 {
        problems.push(format!("the sink heard {:?}", h.sink.all()));
    }
    if h.sink.notices() != vec![TokenNotice::NotSaved] {
        problems.push(format!("the notices were {:?}", h.sink.notices()));
    }
    h.finish("second attempt", &mut problems);
    assert!(problems.is_empty(), "{}", text(&problems));
}
