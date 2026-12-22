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
//!
//! Sixteen cases are replayed as documented deltas (`signin_qr/deltas.json`, the table [`DELTAS`]); the
//! recordings stay as the TypeScript wrote them and the replay expects the steps [`replayed_case`] derives from
//! them:
//!
//! - quick 261203-7fx: in `signin_qr--superseded-poll-answers-done-for-newer` the TypeScript applied the late
//!   answer of a superseded flow to the newer attempt, and the Rust drops it. Step 2 answers `waiting` with the
//!   state step 1 recorded, and step 3 is the last step of `signin_qr--superseded-by-newer` (the newer flow's own
//!   poll). `signin_superseded_poll` covers the same race over inline scripts, with every answer the late read can
//!   bring.
//! - quick 261203-a4k: in `signin_qr--start-rejects` and `signin_qr--start-no-flow` a failed start left the QR
//!   state at `waiting`, and the Rust leaves it at `error`. Each failed start expects the QR state to be the
//!   reply the recording holds for it, and the poll after the last of them answers that too.
//! - quick 261203-a4l: in `signin_qr--token-write-fails-still-signs-in` the TypeScript swallowed a refused token
//!   write and signed in with no token stored; the Rust refuses a token the store did not confirm. Step 1 (the poll
//!   that read `done`) keeps its reply and its status read and keyring write, and stops there: no `isLoggedIn`, no
//!   `credentialsMissing` delete, no `SignedIn`, no CM logon, no `userData`, the QR state `error` and the config
//!   document as step 0 left it. Steps 2 and 3 carry that state, and step 3 answers what the poll of
//!   `signin_qr--flow-error-status` answers from an `error` state. The sink also hears one `NotSaved` notice (the
//!   notices derive from the recording's rejected keyring `set`, see `expected_notices`).
//! - quick 261203-chx: a poll answers `done` only once the sign-in has settled, with the username. The recorded
//!   TypeScript answered `done` with no username as soon as the flow was done, before the finalise had succeeded,
//!   so a finalise that failed was heard as `done` and then `error`. The Rust answers `waiting` with `approved`
//!   true until the finalise has settled, and the state stays `waiting` until the username is there
//!   ([`approved_poll_case`], applied to every case as the last step of [`replayed_case`]). Thirteen cases
//!   differ, in the steps [`DELTAS`] names; `signin_qr--token-write-fails-still-signs-in` carries this on top of
//!   its a4l steps.
//! - quick 261203-chx: after a sign-out both session states are `waiting`; the TypeScript left the credential
//!   state at `error` (`signed_out_credential_case`). `signin_qr--signout-before-token-write-lands` and
//!   `signin_qr--signout-during-finalise` differ from the logout step on.
//! - quick 261223-h05: the sign-out is done locally before the network logoff, so the same two cases expect the
//!   tail of their logout step's order rewritten (`signed_out_credential_case`).
//! - quick 261203-chx: a failed start whose reply names a flow cancels that flow, so `signin_qr--start-no-flow`
//!   step 1 (a flow id and no challenge) gets one `steamcm_signin_cancel` after the start, the entry
//!   `signin_qr--start-twice-cancels-previous` recorded for that flow id (`failed_start_case`).

mod common;
mod signin_harness;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_steamsvc::signin::QrReply;
use serde_json::{json, Value};
use signin_harness::*;
use tokio::sync::Notify;

/// Cases whose behaviour is not implemented yet: none.
const PENDING: &[&str] = &[];

const DELTAS: &[Delta] = &[
    Delta {
        id: "signin_qr--superseded-poll-answers-done-for-newer",
        quicks: &["261203-7fx"],
        steps: &[2, 3],
    },
    Delta {
        id: "signin_qr--start-rejects",
        quicks: &["261203-a4k"],
        steps: &[0, 1],
    },
    Delta {
        id: "signin_qr--start-no-flow",
        quicks: &["261203-a4k", "261203-chx"],
        steps: &[0, 1, 2, 3],
    },
    Delta {
        id: "signin_qr--token-write-fails-still-signs-in",
        quicks: &["261203-a4l", "261203-chx"],
        steps: &[1, 2, 3],
    },
    Delta {
        id: "signin_qr--done-clears-credentials-missing",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_qr--done-without-account-name-or-steam-id",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_qr--done-without-username-first",
        quicks: &["261203-chx"],
        steps: &[1, 2],
    },
    Delta {
        id: "signin_qr--newer-attempt-after-commit-keeps-account",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_qr--overlapping-polls-finalise-once",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_qr--persona-acquire-refused",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_qr--persona-timeout-fallback",
        quicks: &["261203-chx"],
        steps: &[1, 2],
    },
    Delta {
        id: "signin_qr--signout-before-token-write-lands",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1, 2, 3, 4],
    },
    Delta {
        id: "signin_qr--signout-during-finalise",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1, 2, 3, 4],
    },
    Delta {
        id: "signin_qr--start-poll-done",
        quicks: &["261203-chx"],
        steps: &[3],
    },
    Delta {
        id: "signin_qr--superseded-by-newer",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_qr--two-read-failures-then-recover",
        quicks: &["261203-chx"],
        steps: &[7],
    },
];

/// The recording whose last step is the poll the delta case's newer attempt must answer.
const NEWER_ATTEMPT_RECORDING: &str = "signin_qr--superseded-by-newer";

/// The case the replay expects for `case`: the case itself, except for a delta case (see the module doc).
fn replayed_case(case: &Case, all: &[Case]) -> Case {
    let derived = match case.id.as_str() {
        "signin_qr--superseded-poll-answers-done-for-newer" => superseded_poll_case(case, all),
        "signin_qr--start-rejects" | "signin_qr--start-no-flow" => failed_start_case(case, all),
        "signin_qr--token-write-fails-still-signs-in" => unsaved_token_case(case, all),
        _ => case.clone(),
    };
    // Last, after the derivations that assert on the raw recording (quick 261203-chx).
    signed_out_credential_case(&approved_poll_case(&derived))
}

/// The recording that holds the cancel of the first flow, which a failed start's flow gets too.
const TWICE_RECORDING: &str = "signin_qr--start-twice-cancels-previous";

/// The recording whose last step is a poll answered from the `error` state, with no call made.
const ERROR_POLL_RECORDING: &str = "signin_qr--flow-error-status";

/// A token the store did not confirm is not a sign-in (quick 261203-a4l). The case recorded a poll that read `done`,
/// a REJECTED keyring write, and then the whole sign-in anyway. Step 1 now stops after the write, and the state of
/// every step from there is the one the `error` poll of `signin_qr--flow-error-status` records. Everything the
/// derivation rests on is asserted of the recordings first, so a recording that drifts fails here.
fn unsaved_token_case(case: &Case, all: &[Case]) -> Case {
    let errored = all
        .iter()
        .find(|c| c.id == ERROR_POLL_RECORDING)
        .expect("the recording the delta case borrows its error answer from");
    let last = errored
        .steps()
        .pop()
        .expect("the borrowed recording has steps")
        .value;
    assert_eq!(last["op"], "pollQRLogin", "the borrowed step is a poll");
    assert_eq!(
        last["result"]["order"],
        json!([]),
        "the borrowed poll was answered from the state"
    );
    assert_eq!(last["result"]["reply"], json!({ "status": "error" }));
    assert_eq!(last["result"]["state"]["qr"], json!({ "status": "error" }));

    let mut value = case.value.clone();
    let steps = value["steps"].as_array_mut().expect("the case has steps");
    assert_eq!(steps.len(), 4, "{}: the steps this delta derives", case.id);
    let ops: Vec<&str> = steps
        .iter()
        .map(|step| step["op"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        ops,
        ["startQRLogin", "pollQRLogin", "wait", "pollQRLogin"],
        "{}",
        case.id
    );
    let keyring = steps[1]["keyring"]
        .as_array()
        .expect("step 1 has keyring entries");
    assert_eq!(keyring.len(), 1, "{}: one keyring call", case.id);
    assert_eq!(keyring[0]["op"], "set", "{}", case.id);
    assert!(
        keyring[0].get("reject").is_some(),
        "{}: the recorded write is rejected",
        case.id
    );
    assert_eq!(
        steps[1]["result"]["reply"],
        json!({ "status": "done" }),
        "{}: the poll that read done",
        case.id
    );
    assert_eq!(steps[1]["config"]["isLoggedIn"], json!(true), "{}", case.id);

    let no_config = steps[0]["config"].clone();
    // Step 1: the status read and the write, and nothing after the write.
    let order = steps[1]["result"]["order"]
        .as_array_mut()
        .expect("step 1 records an order");
    let written = order
        .iter()
        .position(|entry| entry == "keyring_set")
        .expect("step 1 records the write");
    order.truncate(written + 1);
    let rust = steps[1]["rust"]
        .as_array_mut()
        .expect("step 1 records CM calls");
    assert_eq!(rust[0]["channel"], "steamcm_signin_status", "{}", case.id);
    rust.truncate(1);
    steps[1]["outcomes"] = json!([]);
    steps[1]["config"] = no_config.clone();
    steps[1]["result"]["state"]["qr"] = last["result"]["state"]["qr"].clone();
    let state = steps[1]["result"]["state"].clone();
    // Step 2, the wait, and step 3, the next poll: the same state and the document step 0 left.
    steps[2]["result"]["state"] = state.clone();
    steps[2]["config"] = no_config.clone();
    steps[3]["result"]["reply"] = last["result"]["reply"].clone();
    steps[3]["result"]["state"] = state;
    steps[3]["config"] = no_config;
    Case {
        id: case.id.clone(),
        value,
    }
}

/// A failed start leaves the QR state at `error` (quick 261203-a4k). Every `startQRLogin` step of these cases
/// recorded the failed reply and the state `waiting`; the state now is that reply, and the poll after the last
/// of them answers it as well. Both are asserted of the recording first, so a recording that drifts fails here.
/// A start whose reply names a flow but no challenge also cancels that flow (quick 261203-chx): the cancel is the
/// one `signin_qr--start-twice-cancels-previous` recorded for that flow id.
fn failed_start_case(case: &Case, all: &[Case]) -> Case {
    let mut value = case.value.clone();
    let steps = value["steps"].as_array_mut().expect("the case has steps");
    let failed = json!({ "status": "error" });
    let waiting = json!({ "status": "waiting" });
    let mut after_failure = false;
    for step in steps.iter_mut() {
        match step["op"].as_str().unwrap_or_default() {
            "startQRLogin" => {
                assert_eq!(
                    step["result"]["reply"], failed,
                    "{}: a failed start",
                    case.id
                );
                assert_eq!(
                    step["result"]["state"]["qr"], waiting,
                    "{}: recorded",
                    case.id
                );
                step["result"]["state"]["qr"] = step["result"]["reply"].clone();
                after_failure = true;
                let named = step["rust"][0]["reply"]["flowId"]
                    .as_str()
                    .map(str::to_string);
                if let Some(flow_id) = named {
                    assert!(
                        step["rust"][0]["reply"]["challengeUrl"].is_null(),
                        "{}: a start that names a flow and a challenge is not a failed one",
                        case.id
                    );
                    let cancel = recorded_cancel(all, TWICE_RECORDING, &flow_id);
                    cancel_failed_start_flow(step, &flow_id, cancel);
                }
            }
            "pollQRLogin" if after_failure => {
                assert_eq!(step["result"]["reply"], waiting, "{}: recorded", case.id);
                assert_eq!(
                    step["result"]["state"]["qr"], waiting,
                    "{}: recorded",
                    case.id
                );
                step["result"]["reply"] = failed.clone();
                step["result"]["state"]["qr"] = failed.clone();
            }
            other => panic!("{}: an op this derivation does not know: {other}", case.id),
        }
    }
    Case {
        id: case.id.clone(),
        value,
    }
}

fn superseded_poll_case(case: &Case, all: &[Case]) -> Case {
    let newer = all
        .iter()
        .find(|c| c.id == NEWER_ATTEMPT_RECORDING)
        .expect("the recording the delta case borrows its last step from");
    let last = newer
        .steps()
        .pop()
        .expect("the borrowed recording has steps")
        .value;
    let mut value = case.value.clone();
    let steps = value["steps"].as_array_mut().expect("the case has steps");
    assert_eq!(steps.len(), 4, "{}: the steps this delta derives", case.id);
    assert_eq!(steps[2]["op"], "pollQRLogin across a newer start");
    assert_eq!(last["op"], "pollQRLogin", "the borrowed step is a poll");
    let after_newer_start = steps[1]["result"]["state"].clone();
    // Only the flow can drift between the two recordings; keep them from drifting apart unseen.
    assert_eq!(
        last["result"]["state"]["session"], after_newer_start["session"],
        "the borrowed poll is of the flow the delta case's newer start made live"
    );
    steps[2]["result"]["reply"] = json!({ "status": "waiting" });
    steps[2]["result"]["state"] = after_newer_start;
    steps[3] = last;
    Case {
        id: case.id.clone(),
        value,
    }
}

const TOKEN: &str = "fake-refresh-token-0001";
const ACCOUNT: &str = "synthetic-account";
const PERSONA: &str = "Synthetic Persona";
const STEAM_ID: &str = "76561190000000001";

/// What the oracle opened a held persona read with.
fn personas_for(name: &str) -> Value {
    json!({ "ok": true, "result": { "personas": { STEAM_ID: { "player_name": name } } } })
}

/// What the oracle opened a held status read with (`doneStatus()`).
fn done_status() -> Value {
    json!({ "status": "done", "refreshToken": TOKEN, "accountName": ACCOUNT, "steamId": STEAM_ID })
}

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
    let plan = plan(id);
    let mut entries = case.rust_calls();
    if plan.persona == Persona::Held {
        answer_held_call(&mut entries, "steamcm_personas", personas_for(PERSONA));
    }
    if plan.status_race {
        answer_held_call(&mut entries, "steamcm_signin_status", done_status());
    }
    let h = Harness::with_entries(case, &["steamcm_anon_close"], entries);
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
        if debug.contains(TOKEN) {
            problems.push(format!("{at}: the reply holds the refresh token"));
        }
    }
    h.finish(id, &mut problems);
    check_notices(&h, case, &mut problems);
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
        problems.extend(replay(&replayed_case(case, &cases)).await.problems);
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
    let run = replay(&replayed_case(case, &cases)).await;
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
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    check_documented_deltas("signin_qr", DELTAS, replayed_case);
}

#[test]
fn every_pending_case_is_in_the_family() {
    let (cases, _) = load_family("signin_qr").expect("golden/signin_qr loads");
    for pending in PENDING {
        assert!(cases.iter().any(|c| c.id == *pending), "{pending}");
    }
}
