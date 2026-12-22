//! Replays `golden/signin_credentials` (90-05, recorded from the TypeScript `startCredentialLogin`,
//! `pollCredentialLogin` and `submitSteamGuardCode`) against [`SignIn`] (90-11, D-10, SC1).
//!
//! Same method as `golden_signin_qr`: each step's op is driven through the Rust sign-in over the scripted ports
//! under paused tokio time, and the reply, the merged call order, the sign-in state, the config document, the
//! sign-in changes and the time are compared per step. The 1 s settle wait is a real `tokio::time::sleep` under
//! paused time, so a step's `atMs` (200 000 for the 200-read bound) is compared to the clock the replay ends on.
//!
//! The cases the oracle held a call in flight for are listed in [`plan`]: the persona read, and for
//! `guard-submit-overlapping-poll` a guard submit still waiting when a poll lands.
//!
//! Eight cases are replayed as documented deltas (`signin_credentials/deltas.json`, the table [`DELTAS`]). The
//! recordings stay as the TypeScript wrote them and the replay expects the steps [`replayed_case`] derives:
//!
//! - quick 261203-a4k: in `signin_credentials--start-error` the last start was rejected and the TypeScript left
//!   the credential state at `waiting`, while the Rust leaves it at `error`. The replay expects step 3's state to
//!   be the one step 2 recorded (the same failed start, `error`).
//! - quick 261203-chx: a poll answers `done` only once the sign-in has settled, with the username. The recorded
//!   TypeScript answered `done` with no username as soon as the flow was done, so a finalise that failed was heard
//!   as `done` and then `error`. The Rust answers `waiting` with `approved` true until the finalise has settled,
//!   and the state stays `waiting` until the username is there ([`approved_poll_case`], applied to every case as
//!   the last step of [`replayed_case`]). Six cases differ, in the steps [`DELTAS`] names.
//! - quick 261203-chx: after a sign-out both session states are `waiting`; the TypeScript left the credential
//!   state at `error` (`signed_out_credential_case`, from the logout step on until a credential start). A
//!   credential poll before any start answers `waiting`. `signin_credentials--poll-without-start` and
//!   `signin_credentials--signout-before-userdata` differ from the logout step on.
//! - quick 261223-h05: the sign-out is done locally before the network logoff, so the same two cases expect the
//!   tail of their logout step's order rewritten (`signed_out_credential_case`).
//! - quick 261203-chx: a failed start whose reply names a flow cancels that flow, so
//!   `signin_credentials--start-error` step 2 (`flow-cred-a`, status `denied`) gets one `steamcm_signin_cancel`
//!   after the start, the entry `signin_credentials--start-twice-cancels-previous` recorded for that flow id
//!   (`failed_start_case`).

mod common;
mod signin_harness;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_steamsvc::signin::{CredentialArgs, GuardArgs, GuardReply};
use serde_json::{json, Value};
use signin_harness::*;
use tokio::sync::Notify;

/// Cases whose behaviour is not implemented yet: none.
const PENDING: &[&str] = &[];

const DELTAS: &[Delta] = &[
    Delta {
        id: "signin_credentials--start-error",
        quicks: &["261203-a4k", "261203-chx"],
        steps: &[2, 3],
    },
    Delta {
        id: "signin_credentials--poll-without-start",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1, 2],
    },
    Delta {
        id: "signin_credentials--guard-required-approve-only",
        quicks: &["261203-chx"],
        steps: &[2],
    },
    Delta {
        id: "signin_credentials--guard-submit-overlapping-poll",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_credentials--overlapping-polls-finalise-once",
        quicks: &["261203-chx"],
        steps: &[1],
    },
    Delta {
        id: "signin_credentials--persona-timeout-fallback",
        quicks: &["261203-chx"],
        steps: &[1, 2],
    },
    Delta {
        id: "signin_credentials--poll-done-without-username-first",
        quicks: &["261203-chx"],
        steps: &[1, 2],
    },
    Delta {
        id: "signin_credentials--signout-before-userdata",
        quicks: &["261203-chx", "261223-h05"],
        steps: &[1, 2, 3, 4],
    },
];

/// The case the replay expects for `case`: the case itself, except for a delta case (see the module doc).
fn replayed_case(case: &Case, all: &[Case]) -> Case {
    let derived = if case.id == "signin_credentials--start-error" {
        failed_start_case(case, all)
    } else {
        case.clone()
    };
    // Last, after the derivation that asserts on the raw recording (quick 261203-chx).
    signed_out_credential_case(&approved_poll_case(&derived))
}

/// The recording that holds the cancel of the first flow, which a failed start's flow gets too.
const TWICE_RECORDING: &str = "signin_credentials--start-twice-cancels-previous";

/// A failed start leaves the credential state at `error` (quick 261203-a4k), and a failed start whose reply names
/// a flow cancels that flow (quick 261203-chx): step 2 (`flow-cred-a`, status `denied`) gets one
/// `steamcm_signin_cancel` after the start, the entry `signin_credentials--start-twice-cancels-previous` recorded
/// for that flow id.
fn failed_start_case(case: &Case, all: &[Case]) -> Case {
    let mut value = case.value.clone();
    let steps = value["steps"].as_array_mut().expect("the case has steps");
    assert_eq!(steps.len(), 4, "{}: the steps this delta derives", case.id);
    let failed = json!({ "status": "error" });
    for index in [2, 3] {
        assert_eq!(steps[index]["op"], "startCredentialLogin");
        assert_eq!(steps[index]["result"]["reply"], failed, "step {index}");
    }
    // Only the credential state differs between the two recordings; keep them from drifting apart unseen.
    let mut earlier = steps[2]["result"]["state"].clone();
    let mut recorded = steps[3]["result"]["state"].clone();
    assert_eq!(
        earlier["cred"], failed,
        "step 2 recorded the failed start's state"
    );
    assert_eq!(
        recorded["cred"],
        json!({ "status": "waiting" }),
        "step 3 recorded"
    );
    earlier["cred"] = Value::Null;
    recorded["cred"] = Value::Null;
    assert_eq!(
        earlier, recorded,
        "the two steps' states differ in `cred` only"
    );
    steps[3]["result"]["state"] = steps[2]["result"]["state"].clone();
    assert_eq!(
        steps[2]["rust"][0]["reply"]["status"], "denied",
        "step 2 is the flow with an unusable status"
    );
    let cancel = recorded_cancel(all, TWICE_RECORDING, "flow-cred-a");
    cancel_failed_start_flow(&mut steps[2], "flow-cred-a", cancel);
    Case {
        id: case.id.clone(),
        value,
    }
}

const PASSWORD: &str = "fake-password-0001";
const TOKEN: &str = "fake-refresh-token-0001";
const ACCOUNT: &str = "synthetic-user";
const PERSONA: &str = "Synthetic Persona";
const STEAM_ID: &str = "76561190000000001";

/// Strings that must never reach a log line (T-90-31): the password, the guard codes the cases send (as sent
/// and as normalised), the refresh token and the account name.
const NEVER_LOGGED: &[&str] = &[
    PASSWORD, TOKEN, ACCOUNT, "AB12C", "ab12c", "KQM4F", "WRONG", "RIGHT",
];

fn personas_for(name: &str) -> Value {
    json!({ "ok": true, "result": { "personas": { STEAM_ID: { "player_name": name } } } })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Persona {
    Answer,
    /// Held until the case opens it.
    Held,
    /// Never answers: only the 5000 ms bound ends it.
    Never,
}

struct Plan {
    persona: Persona,
    /// A guard submit is in flight (waiting on the finalise) when step 1, a poll, runs.
    submit_race: bool,
}

fn plan(id: &str) -> Plan {
    let mut plan = Plan {
        persona: Persona::Answer,
        submit_race: false,
    };
    match id {
        "signin_credentials--guard-submit-overlapping-poll" => {
            plan.persona = Persona::Held;
            plan.submit_race = true;
        }
        "signin_credentials--poll-done-without-username-first"
        | "signin_credentials--signout-before-userdata" => plan.persona = Persona::Held,
        "signin_credentials--persona-timeout-fallback" => plan.persona = Persona::Never,
        _ => {}
    }
    plan
}

async fn replay(case: &Case) -> Vec<String> {
    let id = case.id.as_str();
    let plan = plan(id);
    let mut entries = case.rust_calls();
    if plan.persona == Persona::Held {
        answer_held_call(&mut entries, "steamcm_personas", personas_for(PERSONA));
    }
    // The oracle's `SteamUser` had no anonymous client: the sign-out's `steamcm_anon_close` is not recorded.
    let h = Harness::with_entries(case, &["steamcm_anon_close"], entries);
    let mut problems = Vec::new();

    let persona_gate: Option<Arc<Notify>> = match plan.persona {
        Persona::Answer => None,
        Persona::Held | Persona::Never => Some(h.cm.hold("steamcm_personas")),
    };
    let mut persona_open = false;
    let mut race: Option<tokio::task::JoinHandle<GuardReply>> = None;
    let steps = case.steps();

    for (index, step) in steps.iter().enumerate() {
        let at = format!("{id} step {index} ({})", step.op());
        let changes_before = h.sink.effective().len();

        if plan.submit_race && index == 1 {
            let code = steps[2].input()["code"].as_str().unwrap_or_default();
            let signin = h.signin.clone();
            let args = GuardArgs {
                code: code.to_string(),
            };
            race = Some(tokio::spawn(async move { signin.submit_guard(args).await }));
            settle().await;
        }
        if plan.persona == Persona::Held && step.op() == "wait" && !persona_open {
            persona_open = true;
            if let Some(gate) = &persona_gate {
                gate.notify_one();
            }
        }

        let reply: Value = match step.op() {
            "startCredentialLogin" => {
                let args = CredentialArgs {
                    account_name: step.input()["accountName"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    password: step.input()["password"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                };
                h.signin.start_credentials(args).await.to_wire()
            }
            "pollCredentialLogin" => h.signin.poll_credentials().await.to_wire(),
            "pollCredentialLogin x2 (concurrent)" => {
                let (first, second) =
                    tokio::join!(h.signin.poll_credentials(), h.signin.poll_credentials());
                json!([first.to_wire(), second.to_wire()])
            }
            "submitSteamGuardCode" => match race.take() {
                Some(handle) => {
                    persona_open = true;
                    if let Some(gate) = &persona_gate {
                        gate.notify_one();
                    }
                    handle.await.expect("the held submit finishes").to_wire()
                }
                None => {
                    let args = GuardArgs {
                        code: step.input()["code"]
                            .as_str()
                            .unwrap_or_default()
                            .to_string(),
                    };
                    h.signin.submit_guard(args).await.to_wire()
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
        compare_step(&h, &at, step, &reply, changes_before, false, &mut problems);
        let debug = format!("{reply:?}");
        for secret in [PASSWORD, TOKEN] {
            if debug.contains(secret) {
                problems.push(format!("{at}: the reply holds a secret"));
            }
        }
    }
    h.finish(id, &mut problems);
    check_notices(&h, case, &mut problems);
    problems
}

#[tokio::test(start_paused = true)]
async fn the_credential_sign_in_replays_what_the_typescript_did() {
    capture_logs();
    let (cases, manifest) =
        load_family("signin_credentials").expect("golden/signin_credentials loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "signin_credentials");
        if PENDING.contains(&case.id.as_str()) {
            continue;
        }
        problems.extend(replay(&replayed_case(case, &cases)).await);
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        compared + PENDING.len(),
        manifest.count,
        "every manifest case ran or is pending"
    );
    assert!(captured_count() > 0, "the log capture saw nothing");
    for secret in NEVER_LOGGED {
        assert_eq!(
            lines_holding(secret),
            Vec::<String>::new(),
            "a log line holds a secret"
        );
    }
    report(&format!(
        "golden signin_credentials: compared {compared} floor {}",
        manifest.floor
    ));
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    check_documented_deltas("signin_credentials", DELTAS, replayed_case);
}

#[test]
fn every_pending_case_is_in_the_family() {
    let (cases, _) = load_family("signin_credentials").expect("golden/signin_credentials loads");
    for pending in PENDING {
        assert!(cases.iter().any(|c| c.id == *pending), "{pending}");
    }
}

#[test]
fn the_password_and_the_guard_code_are_redacted_in_debug() {
    let args = CredentialArgs {
        account_name: ACCOUNT.to_string(),
        password: PASSWORD.to_string(),
    };
    let guard = GuardArgs {
        code: "KQM4F".to_string(),
    };
    let text = format!("{args:?} {guard:?}");
    for secret in [PASSWORD, ACCOUNT, "KQM4F"] {
        assert!(!text.contains(secret), "{text}");
    }
}

#[test]
fn the_password_appears_only_in_the_start_step_and_its_call() {
    // The golden loader's input is where the password lives; no reply or state may carry it.
    let (cases, _) = load_family("signin_credentials").expect("golden/signin_credentials loads");
    for case in &cases {
        for step in case.steps() {
            let result = step.result().to_string();
            assert!(!result.contains(PASSWORD), "{}: {result}", case.id);
        }
    }
}
