//! Replays `golden/signout` (90-04, recorded from `SteamUser.logout()` over the real token store, config store,
//! sign-in state and anonymous client) against [`SignIn::sign_out`] (90-11, D-10, SC1).
//!
//! The order is the contract (Pitfall 4): the session fence, the one anonymous-session close, the sign-in slot
//! reset, the trigger reset (before the first await), `isLoggedIn`, `userData` and `credentialsMissing` deleted,
//! the token clear (invalidating the cache first), `SignedOut`, and `steamcm_session_logout` last. A case is a list
//! of steps; the replay drives `acquire` (through [`SessionPolicy`]), `sign_out` and the token read over the
//! scripted ports and compares per step the result, the call order, the state a sign-out resets, the config
//! document and the sign-in changes.
//!
//! Two differences from the recordings are replayed as documented deltas (`signout/deltas.json`, the table
//! [`DELTAS`]).
//!
//! - quick 261223-h05 (90 WR-05): the TypeScript awaited the CM logout before it removed the token and the session
//!   keys, so a quit during the logout left the user signed in. The Rust does the local sign-out first and the CM
//!   logoff last ([`signed_out_case`] rewrites the tail of each logout step's order).
//! - quick 261203-chx: after a sign-out both session states are `waiting`. The TypeScript reset the credential
//!   state to `error` (a recorded D-18 todo), so a credential poll before any start answered `error` for a flow
//!   nobody started. The recordings stay as the TypeScript wrote them and the replay expects what
//!   [`signed_out_case`] derives: the `signIn.cred` of every logout's `after`, and of the `before` of a logout
//!   that follows another one, is `waiting`. Quick 261205-2aj edited one thing into the recordings themselves:
//!   the trigger's `unlocked` member is gone with the latch it recorded (it had no reader), and `label` stays.
//!
//! What is not compared, and why:
//!
//! - `liveClientHeld` and the `leasesDropped` order entry belong to the lease table, which stays TypeScript (the
//!   shim, 90-16); `generationBump` and the two `reset*` entries are the TypeScript's internal markers. The
//!   fence itself is asserted by effect in the tests at the end of this file.
//! - The oracle's sign-in state had no flow-cancel hook, so its sign-out never sent `steamcm_signin_cancel` for the
//!   dirtied flow. The Rust sign-out does (production wires it); the harness swallows the channel and the replay
//!   asserts one cancel was issued exactly when a flow was live.

mod common;
mod signin_harness;

use common::*;
use gamelib_steamsvc::ports::{ConfigPort, SignInChange};
use gamelib_steamsvc::probe::is_logged_in;
use gamelib_steamsvc::session::AcquireReply;
use gamelib_steamsvc::signin::{SessionState, SessionStatus};
use gamelib_steamsvc::trigger::SteamAuthTrigger;
use serde_json::{json, Value};
use signin_harness::*;

/// Cases whose behaviour is not implemented yet: none.
const PENDING: &[&str] = &[];

const DELTAS: &[Delta] = &[
    Delta {
        id: "signout--already-signed-out",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[0, 1],
    },
    Delta {
        id: "signout--clear-token-fails",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1],
    },
    Delta {
        id: "signout--clears-credentials-missing",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[0],
    },
    Delta {
        id: "signout--rust-logout-rejects",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1],
    },
    Delta {
        id: "signout--signed-in-with-lease",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1],
    },
    Delta {
        id: "signout--then-acquire-refused",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1],
    },
];

fn session_state(wire: &Value) -> SessionState {
    let status = match wire["status"].as_str() {
        Some("done") => SessionStatus::Done,
        Some("error") => SessionStatus::Error,
        _ => SessionStatus::Waiting,
    };
    SessionState {
        status,
        username: wire["username"].as_str().map(str::to_string),
    }
}

fn logged_status(wire: &Value) -> Option<SessionStatus> {
    match wire.as_str() {
        Some("done") => Some(SessionStatus::Done),
        Some("error") => Some(SessionStatus::Error),
        Some("waiting") => Some(SessionStatus::Waiting),
        _ => None,
    }
}

/// The state a sign-out resets, as the oracle's `state()` records it (minus `liveClientHeld`).
fn state_view(h: &Harness) -> Value {
    let view = h.signin.view();
    let stored = |key: &str| {
        h.config
            .get(key)
            .map_or(Value::Null, |value| value.to_value())
    };
    json!({
        "isLoggedIn": is_logged_in(&*h.config),
        "userData": stored("userData"),
        "credentialsMissing": stored("credentialsMissing"),
        "signIn": {
            "session": view.session.as_ref().map(|slot| json!({ "flowId": slot.flow_id })),
            "qr": view.qr.to_wire(),
            "qrLastLogged": view.qr_last_logged.map(|s| s.as_str()),
            "cred": view.cred.to_wire(),
            "signOutCount": view.sign_out_count,
        },
        "trigger": {
            "label": h.trigger.current_label(),
        },
    })
}

/// A recorded state without the lease table's `liveClientHeld`.
fn without_lease_table(state: &Value) -> Value {
    let mut state = state.clone();
    if let Some(object) = state.as_object_mut() {
        object.remove("liveClientHeld");
    }
    state
}

fn shape_lease(reply: &AcquireReply) -> Value {
    match reply {
        AcquireReply::Granted(grant) => json!({ "ok": true, "steamId": grant.steam_id }),
        AcquireReply::Refused(refusal) => json!({ "ok": false, "reason": refusal.as_str() }),
    }
}

struct Replay {
    problems: Vec<String>,
    /// The order of every sign-out the case ran, concatenated.
    sign_out_order: Vec<String>,
    /// Every change the sink heard that moved something (a verdict that moved nothing is left out).
    changes: Vec<SignInChange>,
}

async fn replay(case: &Case) -> Replay {
    let id = case.id.as_str();
    let mut sign_out_order = Vec::new();
    // The oracle's sign-in state had no flow-cancel hook: `steamcm_signin_cancel` is not recorded.
    let h = Harness::new(case, &["steamcm_signin_cancel"]);
    let mut problems = Vec::new();

    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{id} step {index} ({})", step.op());
        let changes_before = h.sink.effective().len();
        let mut want_cancels = 0;
        let (got, want): (Value, Value) = match step.op() {
            "acquireAuthenticated" => {
                let reason = step.input()["reason"].as_str().unwrap_or("user-install");
                let reply = h.policy.acquire(reason).await;
                settle().await;
                (shape_lease(&reply), step.result().clone())
            }
            "getCredentials" => {
                let outcome = h.cached.read(h.trigger.current_label()).await;
                let got = match outcome.token() {
                    Some(token) => json!({ "credentials": { "refreshToken": token } }),
                    None => json!({ "credentials": null }),
                };
                (got, step.result().clone())
            }
            "logout" => {
                // Dirty every field a sign-out resets, as the oracle did, and check the starting state first.
                let before = &step.input()["before"];
                if !before["signIn"]["session"].is_null() {
                    want_cancels = 1;
                    h.signin.seed_state(
                        before["signIn"]["session"]["flowId"]
                            .as_str()
                            .unwrap_or_default(),
                        session_state(&before["signIn"]["qr"]),
                        logged_status(&before["signIn"]["qrLastLogged"]),
                        session_state(&before["signIn"]["cred"]),
                    );
                }
                // A `startup` label is the fresh state: there is nothing to seed.
                if let Some(trigger) = before["trigger"]["label"]
                    .as_str()
                    .and_then(SteamAuthTrigger::from_label)
                    .filter(|trigger| *trigger != SteamAuthTrigger::Startup)
                {
                    h.trigger.note(trigger);
                }
                let seeded = state_view(&h);
                if seeded != without_lease_table(before) {
                    problems.push(format!(
                        "{at}: the state before the sign-out was {seeded}, the recording says {}",
                        without_lease_table(before)
                    ));
                }
                h.order.take();
                let cancels_before = h.hcm.swallowed().len();
                h.signin.sign_out().await;
                settle().await;
                let cancels = h.hcm.swallowed().len() - cancels_before;
                if cancels != want_cancels {
                    problems.push(format!(
                        "{at}: {cancels} flow cancels were issued, expected {want_cancels}"
                    ));
                }
                let order = h.order.take();
                let tail: Vec<&str> = order.iter().rev().take(2).map(String::as_str).collect();
                if tail != ["steamcm_session_logout", "noteSignedOut"] {
                    problems.push(format!(
                        "{at}: the CM logoff was not last, after SignedOut: {order:?}"
                    ));
                }
                sign_out_order.extend(order.clone());
                let got = json!({ "order": order, "after": state_view(&h) });
                let recorded = &step.result();
                let want = json!({
                    "order": expected_order(step),
                    "after": without_lease_table(&recorded["after"]),
                });
                (got, want)
            }
            other => {
                problems.push(format!("{at}: an op the replay does not drive: {other}"));
                continue;
            }
        };
        if got != want {
            problems.push(format!(
                "{at}: the result was {got}, the recording says {want}"
            ));
        }
        let document = h.config.inner.document();
        if normalise_document(document.as_ref()) != normalise_document(step.config()) {
            problems.push(format!(
                "{at}: the config document was {document:?}, the recording says {:?}",
                step.config()
            ));
        }
        let changes = h.sink.effective()[changes_before..].to_vec();
        let wanted = expected_changes(step);
        if changes != wanted {
            problems.push(format!(
                "{at}: the sign-in changes were {changes:?}, the recording says {wanted:?}"
            ));
        }
        if h.at_ms() != step.at_ms() {
            problems.push(format!("{at}: the step ended at {} ms", h.at_ms()));
        }
        if step.op() != "logout" {
            h.order.take();
        }
    }
    h.finish(id, &mut problems);
    check_notices(&h, case, &mut problems);
    Replay {
        problems,
        sign_out_order,
        changes: h.sink.effective(),
    }
}

#[tokio::test(start_paused = true)]
async fn sign_out_runs_in_the_recorded_order() {
    let (cases, manifest) = load_family("signout").expect("golden/signout loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "signout");
        if PENDING.contains(&case.id.as_str()) {
            continue;
        }
        problems.extend(replay(&signed_out_case(case)).await.problems);
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        compared + PENDING.len(),
        manifest.count,
        "every manifest case ran or is pending"
    );
    report(&format!(
        "golden signout: compared {compared} floor {}",
        manifest.floor
    ));
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    check_documented_deltas("signout", DELTAS, |case, _| signed_out_case(case));
}

#[test]
fn every_pending_case_is_in_the_family() {
    let (cases, _) = load_family("signout").expect("golden/signout loads");
    for pending in PENDING {
        assert!(cases.iter().any(|c| c.id == *pending), "{pending}");
    }
}

#[tokio::test(start_paused = true)]
async fn in_signed_in_with_lease_the_sink_hears_signed_out_after_the_config_deletes() {
    let (cases, _) = load_family("signout").expect("golden/signout loads");
    let case = cases
        .iter()
        .find(|c| c.id == "signout--signed-in-with-lease")
        .expect("the case");
    let run = replay(&signed_out_case(case)).await;
    assert!(run.problems.is_empty(), "{}", run.problems.join("\n"));
    // The sink hears exactly one SignedOut, after the three config deletes and the token clear, and the CM logoff
    // comes after all of them.
    assert_eq!(run.changes, vec![SignInChange::SignedOut]);
    let tail: Vec<&str> = run
        .sign_out_order
        .iter()
        .rev()
        .take(6)
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        vec![
            "steamcm_session_logout",
            "noteSignedOut",
            "keyring_delete",
            "config.delete:credentialsMissing",
            "config.delete:userData",
            "config.delete:isLoggedIn"
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// What the goldens cannot reach: the fence by effect (P-10, T-90-21) and the synchronous prefix
// ---------------------------------------------------------------------------------------------

/// A one-step case that carries only what the harness reads: the seed config, the CM calls and the keyring calls.
fn synthetic_case(config: Value, rust: Vec<Value>, keyring: Vec<Value>) -> Case {
    Case {
        id: "synthetic".to_string(),
        value: json!({
            "family": "signout",
            "case": "synthetic",
            "seed": { "config": config, "metadata": null, "files": {} },
            "steps": [{ "op": "synthetic", "rust": rust, "keyring": keyring }],
        }),
    }
}

const SIGNED_IN: fn() -> Value = || {
    json!({
        "isLoggedIn": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } },
        "userData": { "username": "synthetic-user", "steamId": "76561190000000001" }
    })
};

fn call(channel: &str, args: Value, reply: Value) -> Value {
    json!({ "channel": channel, "args": args, "leg": "main", "reply": reply })
}

#[tokio::test(start_paused = true)]
async fn the_sign_out_is_done_locally_while_the_cm_logoff_is_in_flight() {
    let rust = vec![
        call(
            "steamcm_anon_close",
            json!([{ "reason": "logout" }]),
            json!({ "ok": true }),
        ),
        call("steamcm_session_logout", json!([]), json!({ "ok": true })),
    ];
    let keyring =
        vec![json!({ "op": "delete", "slot": "steam-refresh-token", "atMs": 0, "reply": null })];
    let case = synthetic_case(SIGNED_IN(), rust, keyring);
    let h = Harness::new(&case, &[]);
    h.trigger.note(SteamAuthTrigger::UserRefresh);
    assert_eq!(h.trigger.current_label(), "user-refresh");

    // The logout is held in flight: everything before its first real wait has already run.
    let finish = h.cm.hold("steamcm_session_logout");
    let signin = h.signin.clone();
    let task = tokio::spawn(async move { signin.sign_out().await });
    settle().await;
    assert_eq!(
        h.trigger.current_label(),
        "startup",
        "the trigger reset waited for the CM logout"
    );
    assert_eq!(h.signin.view().sign_out_count, 1);
    assert!(
        h.config.get("isLoggedIn").is_none(),
        "isLoggedIn waited for the CM logout"
    );
    assert!(
        h.order.take().iter().any(|e| e == "keyring_delete"),
        "the Keychain delete waited for the CM logout"
    );
    assert_eq!(
        h.sink.all(),
        vec![SignInChange::SignedOut],
        "SignedOut waited for the CM logout"
    );

    finish.notify_one();
    task.await.expect("the sign-out finishes");
    assert_eq!(h.sink.all(), vec![SignInChange::SignedOut]);
    assert!(h.config.get("isLoggedIn").is_none());
    let mut problems = Vec::new();
    h.finish("synthetic", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[tokio::test(start_paused = true)]
async fn a_logon_in_flight_when_the_sign_out_lands_keeps_no_lease_and_sends_no_verdict() {
    let rust = vec![
        call(
            "steamcm_session_acquire",
            json!([{ "refreshToken": "fake-refresh-token-0001", "reason": "user-install", "logonId": 0 }]),
            json!({ "ok": true, "leaseId": 1, "steamId": "76561190000000001" }),
        ),
        call(
            "steamcm_anon_close",
            json!([{ "reason": "logout" }]),
            json!({ "ok": true }),
        ),
        call("steamcm_session_logout", json!([]), json!({ "ok": true })),
        call(
            "steamcm_session_release",
            json!([{ "leaseId": 1 }]),
            json!({ "ok": true }),
        ),
    ];
    let keyring = vec![
        json!({ "op": "get", "slot": "steam-refresh-token", "atMs": 0, "reply": "fake-refresh-token-0001" }),
        json!({ "op": "delete", "slot": "steam-refresh-token", "atMs": 0, "reply": null }),
    ];
    let case = synthetic_case(SIGNED_IN(), rust, keyring);
    let h = Harness::new(&case, &[]);

    let finish = h.cm.hold("steamcm_session_acquire");
    let policy = h.policy.clone();
    let acquire = tokio::spawn(async move { policy.acquire("user-install").await });
    settle().await;
    h.signin.sign_out().await;
    settle().await;
    finish.notify_one();
    let reply = acquire.await.expect("the acquire finishes");
    assert_eq!(
        shape_lease(&reply),
        json!({ "ok": false, "reason": "not-signed-in" })
    );
    // The lease the logon was granted is released, and the epoch moved: the healthy verdict is dropped.
    assert_eq!(h.sink.all(), vec![SignInChange::SignedOut]);
    assert_eq!(h.policy.held_count(), 0);
    let mut problems = Vec::new();
    h.finish("synthetic", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[tokio::test(start_paused = true)]
async fn a_failed_anonymous_close_and_a_failed_cm_logout_do_not_stop_the_sign_out() {
    let rust = vec![
        json!({ "channel": "steamcm_anon_close", "args": [{ "reason": "logout" }], "leg": "main", "reject": "steamcm:join" }),
        json!({ "channel": "steamcm_session_logout", "args": [], "leg": "main", "reject": "rustInvoke timed out" }),
    ];
    let keyring =
        vec![json!({ "op": "delete", "slot": "steam-refresh-token", "atMs": 0, "reply": null })];
    let case = synthetic_case(SIGNED_IN(), rust, keyring);
    let h = Harness::new(&case, &[]);
    h.signin.sign_out().await;
    settle().await;
    assert_eq!(h.sink.all(), vec![SignInChange::SignedOut]);
    assert!(h.config.get("isLoggedIn").is_none());
    assert!(h.config.get("userData").is_none());
    let mut problems = Vec::new();
    h.finish("synthetic", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
