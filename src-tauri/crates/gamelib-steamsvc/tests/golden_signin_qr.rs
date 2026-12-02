//! Replays `golden/signin_qr` (90-05, recorded from the TypeScript `startQRLogin` and `pollQRLogin` over the real
//! token store, config store, sign-in state and `SteamUser`) against [`SignIn`] (90-11, D-10, SC1).
//!
//! A case is a list of steps, each one op the oracle ran. The replay drives the Rust sign-in through the same ops
//! over the scripted ports (`tests/common`, `tests/signin_harness`) under paused tokio time: the scripted CM answers
//! what the recording answered and asserts each call's channel and arguments, the scripted keyring asserts each
//! call's op, value and time, a real `steam_store/config` row holds the config, and the owner's sink keeps the
//! sign-in changes. Per step it compares the renderer reply, the merged call order (Rust channels, keyring calls,
//! config writes, outcome calls), the sign-in state, the config document, the sign-in changes and the time; at the
//! end it requires every recorded CM and keyring call to have been made.
//!
//! The oracle held some calls in flight by hand (a token write, a persona read, a status read) so a sign-out or a
//! newer attempt lands mid-finalise. The cases that did are listed in [`plan`]: the same call is held in the replay
//! and opened at the step where the oracle opened it. Everything else is the recording.

mod common;
mod signin_harness;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_steamsvc::signin::QrReply;
use serde_json::{json, Value};
use signin_harness::*;
use tokio::sync::Notify;

/// Cases whose behaviour is not implemented yet: everything after the tracer (Task 2 empties this).
const PENDING: &[&str] = &[
    "signin_qr--challenge-rotation-reported-once",
    "signin_qr--done-clears-credentials-missing",
    "signin_qr--done-without-account-name-or-steam-id",
    "signin_qr--done-without-username-first",
    "signin_qr--flow-error-status",
    "signin_qr--newer-attempt-after-commit-keeps-account",
    "signin_qr--overlapping-polls-finalise-once",
    "signin_qr--persona-acquire-refused",
    "signin_qr--persona-timeout-fallback",
    "signin_qr--poll-without-start",
    "signin_qr--signout-before-token-write-lands",
    "signin_qr--signout-during-finalise",
    "signin_qr--start-no-flow",
    "signin_qr--start-rejects",
    "signin_qr--start-twice-cancels-previous",
    "signin_qr--superseded-by-newer",
    "signin_qr--superseded-poll-answers-done-for-newer",
    "signin_qr--three-read-failures-cancel",
    "signin_qr--token-write-fails-still-signs-in",
    "signin_qr--two-read-failures-then-recover",
];

const TOKEN: &str = "fake-refresh-token-0001";
const ACCOUNT: &str = "synthetic-account";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Persona {
    /// The persona read answers as scripted.
    Answer,
    /// The persona read is held until the case opens it.
    Held,
    /// The persona read never answers: only the 5000 ms bound ends it.
    Never,
}

/// What the oracle held in flight for a case.
struct Plan {
    /// The first token write's answer is held.
    token_held: bool,
    persona: Persona,
    /// A poll of the first flow is in flight on its status read when a newer attempt starts (step 1).
    status_race: bool,
}

fn plan(id: &str) -> Plan {
    let mut plan = Plan {
        token_held: false,
        persona: Persona::Answer,
        status_race: false,
    };
    match id {
        "signin_qr--superseded-by-newer" | "signin_qr--signout-before-token-write-lands" => {
            plan.token_held = true
        }
        "signin_qr--signout-during-finalise"
        | "signin_qr--newer-attempt-after-commit-keeps-account"
        | "signin_qr--done-without-username-first" => plan.persona = Persona::Held,
        "signin_qr--persona-timeout-fallback" => plan.persona = Persona::Never,
        "signin_qr--superseded-poll-answers-done-for-newer" => plan.status_race = true,
        _ => {}
    }
    plan
}

struct Replay {
    problems: Vec<String>,
    /// Every call of every step, in order.
    order: Vec<String>,
}

async fn replay(case: &Case) -> Replay {
    let id = case.id.as_str();
    // The oracle's `SteamUser` had no anonymous client: the sign-out's `steamcm_anon_close` is not recorded.
    let h = Harness::new(case, &["steamcm_anon_close"]);
    let plan = plan(id);
    let mut problems = Vec::new();
    let mut all_order = Vec::new();

    let token_gate: Option<Arc<Notify>> = plan.token_held.then(|| h.tokens.hold_write());
    let persona_gate: Option<Arc<Notify>> = match plan.persona {
        Persona::Answer => None,
        Persona::Held | Persona::Never => Some(h.cm.hold("steamcm_personas")),
    };
    let mut persona_open = false;
    let mut race: Option<(Arc<Notify>, tokio::task::JoinHandle<QrReply>)> = None;

    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{id} step {index} ({})", step.op());
        let changes_before = h.sink.effective().len();

        if plan.status_race && index == 1 {
            let status = h.cm.hold("steamcm_signin_status");
            let signin = h.signin.clone();
            let handle = tokio::spawn(async move { signin.poll_qr().await });
            settle().await;
            race = Some((status, handle));
        }
        if plan.persona == Persona::Held && step.op() == "wait" && !persona_open {
            persona_open = true;
            if let Some(gate) = &persona_gate {
                gate.notify_one();
            }
        }

        let reply: Value = match step.op() {
            "startQRLogin" => h.signin.start_qr().await.to_wire(),
            "pollQRLogin" => h.signin.poll_qr().await.to_wire(),
            "pollQRLogin x2 (concurrent)" => {
                let (first, second) = tokio::join!(h.signin.poll_qr(), h.signin.poll_qr());
                json!([first.to_wire(), second.to_wire()])
            }
            "pollQRLogin across a newer start" => match race.take() {
                Some((status, handle)) => {
                    status.notify_one();
                    handle.await.expect("the held poll finishes").to_wire()
                }
                None => {
                    problems.push(format!("{at}: no poll was held in flight"));
                    continue;
                }
            },
            "wait" => {
                let ms = step.input()["ms"].as_u64().unwrap_or(0);
                tokio::time::advance(Duration::from_millis(ms)).await;
                json!({ "waited": true })
            }
            "logout" => {
                h.signin.sign_out().await;
                json!({ "done": true })
            }
            "token write lands" => {
                match &token_gate {
                    Some(gate) => gate.notify_one(),
                    None => problems.push(format!("{at}: no token write was held")),
                }
                json!({ "landed": true })
            }
            "persona read lands" => {
                persona_open = true;
                match &persona_gate {
                    Some(gate) => gate.notify_one(),
                    None => problems.push(format!("{at}: no persona read was held")),
                }
                json!({ "landed": true })
            }
            other => {
                problems.push(format!("{at}: an op the replay does not drive: {other}"));
                continue;
            }
        };
        settle().await;
        all_order.extend(compare_step(
            &h,
            &at,
            step,
            &reply,
            changes_before,
            true,
            &mut problems,
        ));
        let debug = format!("{reply:?}");
        for secret in [TOKEN, ACCOUNT] {
            if debug.contains(secret) {
                problems.push(format!("{at}: the reply holds a secret"));
            }
        }
    }
    h.finish(id, &mut problems);
    Replay {
        problems,
        order: all_order,
    }
}

#[tokio::test(start_paused = true)]
async fn the_qr_sign_in_replays_what_the_typescript_did() {
    capture_logs();
    let (cases, manifest) = load_family("signin_qr").expect("golden/signin_qr loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "signin_qr");
        if PENDING.contains(&case.id.as_str()) {
            continue;
        }
        problems.extend(replay(case).await.problems);
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        compared + PENDING.len(),
        manifest.count,
        "every manifest case ran or is pending"
    );
    // The sign-in code logged something, and never the token or the account name (T-90-31).
    assert!(captured_count() > 0, "the log capture saw nothing");
    for secret in [TOKEN, ACCOUNT] {
        assert_eq!(
            lines_holding(secret),
            Vec::<String>::new(),
            "a log line holds a secret"
        );
    }
    report(&format!(
        "golden signin_qr: compared {compared} floor {}",
        manifest.floor
    ));
}

#[tokio::test(start_paused = true)]
async fn the_token_is_written_before_the_persona_logon_that_carries_it() {
    let (cases, _) = load_family("signin_qr").expect("golden/signin_qr loads");
    let case = cases
        .iter()
        .find(|c| c.id == "signin_qr--start-poll-done")
        .expect("the tracer case");
    let run = replay(case).await;
    assert!(run.problems.is_empty(), "{}", run.problems.join("\n"));
    let set = run
        .order
        .iter()
        .position(|e| e == "keyring_set")
        .expect("the token was written");
    let acquire = run
        .order
        .iter()
        .position(|e| e == "steamcm_session_acquire")
        .expect("the persona logon ran");
    assert!(set < acquire, "{:?}", run.order);
}

#[test]
fn every_pending_case_is_in_the_family() {
    let (cases, _) = load_family("signin_qr").expect("golden/signin_qr loads");
    for pending in PENDING {
        assert!(cases.iter().any(|c| c.id == *pending), "{pending}");
    }
}
