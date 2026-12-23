//! Replays `golden/session` (90-04, recorded from the TypeScript `SteamUser` over `RustCmSession`) against
//! [`SessionPolicy`] (90-08, D-10, SC2).
//!
//! A case is a list of steps, each one op the TypeScript oracle ran. The replay drives the Rust policy through the
//! same ops over the scripted ports (`tests/common`): the scripted CM answers what the recording answered and
//! asserts each call's channel and arguments, the scripted token source asserts each keyring call, a real
//! `steam_store/config` row holds the config, and a recording sink keeps the sign-in changes. Per step it compares
//! the result, the config document after the step and the sign-in changes (the `applySignInVerdict`,
//! `noteSignInSucceeded` and `noteSignedOut` outcomes; `record` and `publish` are the sign-in owner's own work
//! after a verdict, not a change the policy makes); at the end it requires every recorded CM and keyring call to
//! have been made, in order.
//!
//! Two halves of the TypeScript are not the policy's and are not replayed through it:
//!
//! - the lease TABLE (`getClient`, the live lease client, the `release` closure) is the shim's (90-16), which
//!   asserts it in its own test. Here a `getClient` step is checked against the policy's held-lease count and
//!   against the leases the scenario itself was granted, and the lease-client call `steamcm_product_info` is
//!   left out of the scripted CM (it is the shim's call in production, and a step that records one is checked to
//!   be a `getProductInfo` step);
//! - the sign-out sequence (90-11) is stood in for by the scenario in `session--signout-during-logon`: the order
//!   is `sign_out_fence`, the trigger reset, the config deletes, the keyring delete, the `SignedOut` change, then
//!   `session_logout`, as `golden/signout` replays it (the recording's order, less its quick 261223-h05 delta).
//!
//! The recorded epoch in an `applySignInVerdict` entry is the TypeScript counter's value and is not compared
//! (the Rust epoch is its own, P-10); the fence is asserted by the tests at the end of this file.
//!
//! Cases replayed as documented deltas (quick 261203-chw, `session/deltas.json`, the table [`DELTAS`]). The
//! recordings stay as the TypeScript wrote them; `rustSession.ts` was deleted in 90-17, so a case is never
//! re-recorded and `deltas.json` is the record of how the Rust differs. [`replayed_case`] derives each expected
//! case from the recording and from a sibling recording of the same outcome, never by hand:
//!
//! - `session--token-absent-sets-credentials-missing`, step 0: the TypeScript set `credentialsMissing` itself and
//!   told nobody. The Rust sends one `expired` verdict and the owner (the `OwnerSink` below stands in for it)
//!   sets the flag, so the step's outcomes become those of step 0 of `session--logon-rejected-credential`, the
//!   same account and the same verdict from a refused credential. The document after the step is the recorded one.
//! - `session--logon-rejected-without-detail`, step 1: the TypeScript remembered nothing for a refusal with no
//!   detail, so `getLogonFailure` answered `null`. The Rust remembers `{message: unknown}` with no eresult, and
//!   still sends no verdict (step 0 does not change: the reply is the same).
//! - `session--ensure-connected-open`, step 0: the TypeScript deleted the flag itself and told nobody. The Rust
//!   sends one `healthy` verdict and the owner clears the flag. The outcomes are those of step 0 of
//!   `session--ensure-connected-closed-acquires` (the same `ensureConnected`, ended connected, whose one outcome
//!   is an `applySignInVerdict` with `healthy`), with the result word `cleared`, the owner's word for a healthy
//!   verdict over a set flag (`verdict.ts`): the donor's seed holds no flag, so its word was `unchanged`. No
//!   recording holds `cleared`, so this one label is named and not borrowed.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use common::*;
use gamelib_steamsvc::ports::{
    Clock, CmPort, ConfigPort, Outcome, SignInChange, SignInSink, TokenNotice,
};
use gamelib_steamsvc::session::{AcquireReply, LeaseGrant, SessionPolicy};
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use serde_json::{json, Value};

/// Cases whose behaviour is not implemented yet: none.
const PENDING: &[&str] = &[];

/// The channels the lease client (the shim's) calls, not the policy.
const SHIM_CHANNELS: &[&str] = &["steamcm_product_info"];

/// A case replayed against a documented difference from the recording (`session/deltas.json`).
struct Delta {
    id: &'static str,
    /// The quick task whose reason in `deltas.json` names the difference.
    quick: &'static str,
    /// The steps the replay expects differently from the recording, and no others.
    steps: &'static [usize],
}

const DELTAS: &[Delta] = &[
    Delta {
        id: "session--ensure-connected-open",
        quick: "261203-chw",
        steps: &[0],
    },
    Delta {
        id: "session--logon-rejected-without-detail",
        quick: "261203-chw",
        steps: &[1],
    },
    Delta {
        id: "session--token-absent-sets-credentials-missing",
        quick: "261203-chw",
        steps: &[0],
    },
];

fn delta_of(id: &str) -> Option<&'static Delta> {
    DELTAS.iter().find(|delta| delta.id == id)
}

fn case_named<'a>(cases: &'a [Case], id: &str) -> &'a Case {
    cases
        .iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("golden/session has no case {id}"))
}

/// The case the replay expects for `case`: the case itself, except for a delta case (see the module doc). `all`
/// is the family, where the sibling recordings a delta borrows from live.
fn replayed_case(case: &Case, all: &[Case]) -> Case {
    let mut value = case.value.clone();
    match case.id.as_str() {
        "session--token-absent-sets-credentials-missing" => {
            let donor = case_named(all, "session--logon-rejected-credential");
            let donor_steps = donor.steps();
            let donor_step = &donor_steps[0];
            let donor_outcomes = donor_step.outcomes();
            assert_eq!(
                donor_outcomes[0]["call"], "applySignInVerdict",
                "{}: the borrowed first entry",
                donor.id
            );
            assert_eq!(donor_outcomes[0]["args"][1], "expired");
            assert_eq!(donor_outcomes[0]["args"][3], "latched");
            let steps = value["steps"].as_array_mut().expect("the case has steps");
            assert_eq!(steps.len(), 1, "{}: the steps this delta derives", case.id);
            assert_eq!(
                steps[0]["outcomes"],
                json!([]),
                "{}: the recorded outcomes are empty",
                case.id
            );
            assert_eq!(
                steps[0]["config"], donor_step.value["config"],
                "{}: both recordings left the same document",
                case.id
            );
            steps[0]["outcomes"] = Value::Array(donor_outcomes);
        }
        "session--ensure-connected-open" => {
            let donor = case_named(all, "session--ensure-connected-closed-acquires");
            let donor_steps = donor.steps();
            let donor_step = &donor_steps[0];
            assert_eq!(donor_step.op(), "ensureConnected");
            let donor_outcomes = donor_step.outcomes();
            assert_eq!(
                donor_outcomes.len(),
                1,
                "{}: the borrowed outcomes",
                donor.id
            );
            assert_eq!(donor_outcomes[0]["call"], "applySignInVerdict");
            assert_eq!(donor_outcomes[0]["args"][1], "healthy");
            assert_eq!(donor_outcomes[0]["args"][3], "unchanged");
            assert!(
                case.seed_config()
                    .is_some_and(|seed| seed.get("credentialsMissing").is_some()),
                "{}: the seed holds the flag",
                case.id
            );
            assert!(
                donor
                    .seed_config()
                    .is_some_and(|seed| seed.get("credentialsMissing").is_none()),
                "{}: the donor's seed holds no flag, which is why its verdict was `unchanged`",
                donor.id
            );
            let steps = value["steps"].as_array_mut().expect("the case has steps");
            assert_eq!(steps.len(), 1, "{}: the steps this delta derives", case.id);
            assert_eq!(
                steps[0]["outcomes"],
                json!([]),
                "{}: the recorded outcomes are empty",
                case.id
            );
            assert_eq!(
                steps[0]["config"], donor_step.value["config"],
                "{}: both recordings left the same document",
                case.id
            );
            // Over a set flag the owner's word for a healthy verdict is `cleared` (verdict.ts). No recording
            // holds that word, so this one label is named here and not borrowed.
            let mut outcomes = donor_outcomes;
            outcomes[0]["args"][3] = json!("cleared");
            steps[0]["outcomes"] = Value::Array(outcomes);
        }
        "session--logon-rejected-without-detail" => {
            let steps = value["steps"].as_array_mut().expect("the case has steps");
            assert_eq!(steps.len(), 2, "{}: the steps this delta derives", case.id);
            assert_eq!(steps[1]["op"], "getLogonFailure");
            assert_eq!(
                steps[1]["result"],
                json!({ "failure": null }),
                "{}: step 1 recorded a null failure",
                case.id
            );
            // The refusal carried no detail, so the failure is the word `unknown` with no eresult: the word
            // `note_logon_rejected` already uses for a detail with no kind. No recording holds this object.
            steps[1]["result"] = json!({ "failure": { "message": "unknown" } });
        }
        _ => return case.clone(),
    }
    Case {
        id: case.id.clone(),
        value,
    }
}

/// Lets the other half of a `join!` run: enough yields for an acquire to reach its held logon.
async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

struct PausedClock {
    start: tokio::time::Instant,
}

impl Clock for PausedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS + self.start.elapsed().as_millis() as u64
    }
}

fn shape_lease(reply: &AcquireReply) -> Value {
    match reply {
        AcquireReply::Granted(grant) => json!({
            "ok": true,
            "steamId": grant.steam_id,
            "licenses": grant.licenses.clone().unwrap_or(Value::Null),
        }),
        AcquireReply::Refused(refusal) => json!({ "ok": false, "reason": refusal.as_str() }),
    }
}

/// The sign-in probe owner, as `applySignInVerdict` is on the TypeScript side: it keeps every change and applies
/// a verdict to the config document (`expired` latches `credentialsMissing`, `healthy` clears it, `unknown`
/// writes nothing), so the document a step leaves is comparable to the recorded one. The policy only SENDS the
/// verdict; this is the owner's half (the shell's, 90-14). The result label of each verdict is kept to compare
/// with the recorded `applySignInVerdict` result.
struct OwnerSink {
    config: Arc<RecordingConfig>,
    changes: Mutex<Vec<SignInChange>>,
    results: Mutex<Vec<&'static str>>,
}

impl OwnerSink {
    fn changes(&self) -> Vec<SignInChange> {
        self.changes.lock().unwrap().clone()
    }
    fn results(&self) -> Vec<&'static str> {
        self.results.lock().unwrap().clone()
    }
}

impl SignInSink for OwnerSink {
    fn changed(&self, change: SignInChange) {
        self.changes.lock().unwrap().push(change);
        let SignInChange::Verdict(outcome) = change else {
            return;
        };
        let set = self.config.get("credentialsMissing").is_some();
        let result = match (outcome, set) {
            (Outcome::Unknown, _) => "unchanged",
            (Outcome::Expired, true) | (Outcome::Healthy, false) => "unchanged",
            (Outcome::Expired, false) => {
                let _ = self
                    .config
                    .set("credentialsMissing", gamelib_store::json::Json::Bool(true));
                "latched"
            }
            (Outcome::Healthy, true) => {
                let _ = self.config.delete("credentialsMissing");
                "cleared"
            }
        };
        self.results.lock().unwrap().push(result);
    }

    fn token_notice(&self, _notice: TokenNotice) {}
}

/// The result labels of a step's recorded `applySignInVerdict` outcomes.
fn expected_results(step: &Step) -> Vec<String> {
    step.outcomes()
        .iter()
        .filter(|entry| entry["call"].as_str() == Some("applySignInVerdict"))
        .map(|entry| entry["args"][3].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The sign-in changes a step's recorded outcomes stand for.
fn expected_changes(step: &Step) -> Vec<SignInChange> {
    step.outcomes()
        .iter()
        .filter(|entry| {
            matches!(
                entry["call"].as_str(),
                Some("applySignInVerdict" | "noteSignInSucceeded" | "noteSignedOut")
            )
        })
        .filter_map(outcome_to_change)
        .collect()
}

/// The token the oracle's `acquireAuthenticatedWithToken` case passes (a synthetic one; the recorded CM call
/// carries it as `refreshToken`, so the scripted CM checks it).
const OVERRIDE_TOKEN: &str = "fake-refresh-token-0002";

/// A secret no reply, Debug line or log may hold: the synthetic token the keyring script answers with.
const SYNTHETIC_TOKEN_MARK: &str = "fake-refresh-token";

async fn replay(case: &Case) -> Vec<String> {
    let id = case.id.as_str();
    let start = tokio::time::Instant::now();
    let mut problems = Vec::new();

    let cm_entries: Vec<Value> = case
        .rust_calls()
        .into_iter()
        .filter(|entry| !SHIM_CHANNELS.contains(&entry["channel"].as_str().unwrap_or_default()))
        .collect();
    let cm = Arc::new(ScriptedCm::new(cm_entries));
    let source = Arc::new(ScriptedTokenSource::for_case(case, start));
    let token = Arc::new(CachedToken::new(
        source.clone(),
        Arc::new(PausedClock { start }),
    ));
    let config = Arc::new(RecordingConfig::seeded(case.seed_config()));
    let sink = Arc::new(OwnerSink {
        config: config.clone(),
        changes: Mutex::new(Vec::new()),
        results: Mutex::new(Vec::new()),
    });
    let trigger = Arc::new(AuthTriggerState::new());
    let policy = SessionPolicy::new(
        cm.clone(),
        config.clone(),
        token.clone(),
        trigger.clone(),
        sink.clone(),
    );

    // The leases the scenario was granted and has not released, oldest first: the shim's lease table.
    let mut granted: Vec<LeaseGrant> = Vec::new();

    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{id} step {index} ({})", step.op());
        let changes_before = sink.changes().len();
        let results_before = sink.results().len();
        let input = step.input();
        let reason = input["reason"]
            .as_str()
            .unwrap_or("user-install")
            .to_string();

        let result = match step.op() {
            "acquireAuthenticated" | "acquireAuthenticatedWithToken" => {
                let reply = if input["signOutWhileLogonPending"] == json!(true) {
                    // The logon is held in flight while the sign-out (90-11's part, stood in for here in the
                    // order golden/signout replays) runs, then it finishes.
                    let finish = cm.hold("steamcm_session_acquire");
                    let acquire = policy.acquire(&reason);
                    let sign_out = async {
                        settle().await;
                        policy.sign_out_fence();
                        trigger.reset();
                        for key in ["isLoggedIn", "userData", "credentialsMissing"] {
                            let _ = config.delete(key);
                        }
                        let _ = token.clear().await;
                        sink.changed(SignInChange::SignedOut);
                        let _ = cm.session_logout().await;
                        finish.notify_one();
                    };
                    tokio::join!(acquire, sign_out).0
                } else if input["shutdownWhileLogonPending"] == json!(true) {
                    let finish = cm.hold("steamcm_session_acquire");
                    let acquire = policy.acquire(&reason);
                    let shut_down = async {
                        settle().await;
                        policy.mark_shutting_down();
                        finish.notify_one();
                    };
                    tokio::join!(acquire, shut_down).0
                } else if step.op() == "acquireAuthenticatedWithToken" {
                    policy
                        .acquire_with_token(&reason, OVERRIDE_TOKEN.to_string())
                        .await
                } else {
                    policy.acquire(&reason).await
                };
                let debug = format!("{reply:?}");
                if debug.contains(SYNTHETIC_TOKEN_MARK) {
                    problems.push(format!("{at}: the reply's Debug output holds a token"));
                }
                if let AcquireReply::Granted(grant) = &reply {
                    granted.push(grant.clone());
                }
                shape_lease(&reply)
            }
            "releaseForShutdown" => {
                policy.mark_shutting_down();
                json!({ "done": true })
            }
            "acquireOpenAuthenticated" => match policy.acquire_open(&reason).await {
                None => json!({ "lease": null }),
                Some(grant) => {
                    let shape = json!({
                        "lease": true,
                        "steamId": grant.steam_id,
                        "licenses": grant.licenses.clone().unwrap_or(Value::Null),
                    });
                    granted.push(grant);
                    shape
                }
            },
            "ensureConnected" => json!({ "connected": policy.ensure_connected().await }),
            "getLogonFailure" => {
                json!({ "failure": policy.logon_failure().map(|f| f.to_wire()) })
            }
            "release" => {
                let lease = input["lease"]
                    .as_u64()
                    .map(|n| n as u32)
                    .or_else(|| granted.last().map(|g| g.lease_id));
                match lease {
                    Some(lease) => {
                        let released = policy.release(lease).await;
                        granted.retain(|g| g.lease_id != lease);
                        json!({ "released": released })
                    }
                    None => json!({ "released": false }),
                }
            }
            "client.getProductInfo"
            | "liveClient.getProductInfo"
            | "staleLiveClient.getProductInfo" => {
                // The lease client is the shim's: nothing here, and the recorded call is the lease client's.
                step.result().clone()
            }
            "getClient" => {
                let held = policy.held_count() > 0;
                let mut shape = json!({ "held": held });
                if let Some(latest) = granted.last().filter(|_| held) {
                    shape["steamId"] = json!(latest.steam_id);
                    shape["licenses"] = latest.licenses.clone().unwrap_or(Value::Null);
                }
                shape
            }
            other => {
                problems.push(format!("{at}: an op the replay does not drive: {other}"));
                continue;
            }
        };
        if &result != step.result() {
            problems.push(format!(
                "{at}: the result was {result}, the recording says {}",
                step.result()
            ));
        }
        // The shim's calls are recorded only on a getProductInfo step.
        let shim_calls = step
            .rust_main()
            .iter()
            .filter(|e| SHIM_CHANNELS.contains(&e["channel"].as_str().unwrap_or_default()))
            .count();
        if shim_calls > 0 && !step.op().ends_with("getProductInfo") {
            problems.push(format!(
                "{at}: a lease-client call outside a getProductInfo step"
            ));
        }
        let want = expected_changes(step);
        let got = sink.changes()[changes_before..].to_vec();
        if got != want {
            problems.push(format!(
                "{at}: the sign-in changes were {got:?}, the recording says {want:?}"
            ));
        }
        let got_results = sink.results()[results_before..].to_vec();
        if got_results != expected_results(step) {
            problems.push(format!(
                "{at}: the owner judged the verdicts {got_results:?}, the recording says {:?}",
                expected_results(step)
            ));
        }
        let document = config.document();
        if document.as_ref() != step.config() {
            problems.push(format!(
                "{at}: the config document was {document:?}, the recording says {:?}",
                step.config()
            ));
        }
    }
    if let Err(left) = cm.finish() {
        problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
    }
    if let Err(left) = source.finish() {
        problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
    }
    problems
}

#[tokio::test(start_paused = true)]
async fn the_session_policy_refuses_fences_and_judges_what_the_typescript_did() {
    let (cases, manifest) = load_family("session").expect("golden/session loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "session");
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
    report(&format!(
        "golden session: compared {compared} floor {}",
        manifest.floor
    ));
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(GOLDEN_ROOT)
            .join("session")
            .join("deltas.json"),
    )
    .expect("session/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = deltas.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut wanted: Vec<&str> = DELTAS.iter().map(|delta| delta.id).collect();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "deltas.json names the replay's delta cases");
    for delta in DELTAS {
        let why = deltas[delta.id].as_str().unwrap_or_default();
        assert!(!why.trim().is_empty(), "{}: the reason is empty", delta.id);
        assert!(
            why.contains(delta.quick),
            "{}: the reason names no quick {}",
            delta.id,
            delta.quick
        );
    }

    // The derived case differs from the recorded one in the named steps only: not vacuous, and nothing hidden.
    let (cases, _) = load_family("session").expect("golden/session loads");
    for case in &cases {
        let derived = replayed_case(case, &cases);
        let differing: Vec<usize> = case
            .steps()
            .iter()
            .zip(derived.steps().iter())
            .enumerate()
            .filter(|(_, (recorded, derived))| recorded.value != derived.value)
            .map(|(index, _)| index)
            .collect();
        let want: &[usize] = delta_of(&case.id).map_or(&[], |delta| delta.steps);
        assert_eq!(differing, want, "{}: the steps the replay changes", case.id);
        assert_eq!(case.steps().len(), derived.steps().len(), "{}", case.id);
    }
}

#[test]
fn every_pending_case_is_in_the_family() {
    let (cases, _) = load_family("session").expect("golden/session loads");
    for pending in PENDING {
        assert!(cases.iter().any(|c| c.id == *pending), "{pending}");
    }
}

// ---------------------------------------------------------------------------------------------
// The fences the goldens cannot reach: the Rust epoch (P-10), idempotent release, the persisted id
// ---------------------------------------------------------------------------------------------

const SEED: fn() -> Value = || {
    json!({
        "isLoggedIn": true,
        "__internal__": { "gamelib": { "schemaVersion": 1 } },
        "userData": { "username": "synthetic-user", "steamId": "76561190000000001" }
    })
};

struct Rig {
    policy: Arc<SessionPolicy>,
    cm: Arc<ScriptedCm>,
    source: Arc<ScriptedTokenSource>,
    sink: Arc<RecordingSink>,
}

/// A policy over a scripted CM (`calls` are the recorded entries it must see) and a keyring that holds one
/// token, read once.
fn rig(calls: Vec<Value>, keyring_reads: usize) -> Rig {
    let start = tokio::time::Instant::now();
    let cm = Arc::new(ScriptedCm::new(calls));
    let reads = (0..keyring_reads)
        .map(|_| {
            json!({ "op": "get", "slot": "steam-refresh-token", "atMs": 0, "reply": "fake-refresh-token-0009" })
        })
        .collect();
    let source = Arc::new(ScriptedTokenSource::new(reads, start));
    let token = Arc::new(CachedToken::new(
        source.clone(),
        Arc::new(PausedClock { start }),
    ));
    let config = Arc::new(RecordingConfig::seeded(Some(&SEED())));
    let sink = Arc::new(RecordingSink::new());
    let policy = Arc::new(SessionPolicy::new(
        cm.clone(),
        config,
        token,
        Arc::new(AuthTriggerState::new()),
        sink.clone(),
    ));
    Rig {
        policy,
        cm,
        source,
        sink,
    }
}

fn acquire_call(reply: Value) -> Value {
    json!({
        "channel": "steamcm_session_acquire",
        "args": [{ "refreshToken": "fake-refresh-token-0009", "reason": "user-install", "logonId": 0 }],
        "leg": "main",
        "reply": reply
    })
}

fn licences_call(lease: u32) -> Value {
    json!({
        "channel": "steamcm_licenses",
        "args": [{ "leaseId": lease }],
        "leg": "main",
        "reply": { "ok": true, "result": [] }
    })
}

fn release_call(lease: u32) -> Value {
    json!({
        "channel": "steamcm_session_release",
        "args": [{ "leaseId": lease }],
        "leg": "main",
        "reply": { "ok": true }
    })
}

fn rejected(kind: &str, eresult: i64) -> Value {
    json!({ "ok": false, "refusal": "logon-rejected", "logonFailure": { "kind": kind, "eresult": eresult } })
}

#[tokio::test(start_paused = true)]
async fn a_credential_verdict_is_sent_once_and_only_under_the_epoch_it_started_in() {
    // Not stale: exactly one Verdict(Expired), and the failure is kept.
    let fresh = rig(vec![acquire_call(rejected("AccessDenied", 15))], 1);
    let reply = fresh.policy.acquire("user-install").await;
    assert_eq!(
        reply.to_wire(),
        json!({ "ok": false, "refusal": "logon-rejected" })
    );
    assert_eq!(
        fresh.sink.changes(),
        vec![SignInChange::Verdict(Outcome::Expired)]
    );
    fresh.cm.finish().expect("the recorded calls were made");
    fresh.source.finish().expect("one keyring read");

    // A sign-in that completes while the logon is in flight moves the epoch: the verdict is stale and is not
    // sent, but the refusal and the failure are still reported.
    let stale = rig(vec![acquire_call(rejected("AccessDenied", 15))], 1);
    let finish = stale.cm.hold("steamcm_session_acquire");
    let acquire = stale.policy.acquire("user-install");
    let sign_in = async {
        settle().await;
        stale.policy.note_signed_in();
        finish.notify_one();
    };
    let (reply, ()) = tokio::join!(acquire, sign_in);
    assert_eq!(
        reply.to_wire(),
        json!({ "ok": false, "refusal": "logon-rejected" })
    );
    assert!(
        stale.sink.changes().is_empty(),
        "a stale verdict is dropped"
    );
    assert!(stale.policy.logon_failure().is_some());
}

#[tokio::test(start_paused = true)]
async fn a_healthy_verdict_is_fenced_by_the_same_epoch() {
    let stale = rig(
        vec![
            acquire_call(json!({ "ok": true, "leaseId": 1, "steamId": "76561190000000001" })),
            licences_call(1),
        ],
        1,
    );
    let finish = stale.cm.hold("steamcm_session_acquire");
    let acquire = stale.policy.acquire("user-install");
    let sign_in = async {
        settle().await;
        stale.policy.note_signed_in();
        finish.notify_one();
    };
    let (reply, ()) = tokio::join!(acquire, sign_in);
    // A sign-in is not a sign-out: the lease is kept, the verdict is dropped.
    assert!(reply.is_ok());
    assert!(stale.sink.changes().is_empty());
    assert_eq!(stale.policy.held_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_release_is_idempotent_and_an_unknown_lease_makes_no_cm_call() {
    let r = rig(
        vec![
            acquire_call(json!({ "ok": true, "leaseId": 4, "steamId": "76561190000000001" })),
            licences_call(4),
            release_call(4),
        ],
        1,
    );
    let reply = r.policy.acquire("user-install").await;
    assert!(reply.is_ok());
    assert_eq!(r.policy.held_count(), 1);
    assert!(r.policy.release(4).await);
    assert!(!r.policy.release(4).await, "the second release is a no-op");
    assert!(
        !r.policy.release(99).await,
        "a lease never handed out is a no-op"
    );
    assert_eq!(r.policy.held_count(), 0);
    r.cm.finish().expect("exactly one release reached the CM");
}

#[tokio::test(start_paused = true)]
async fn the_persisted_steam_id_is_a_numeric_string_or_nothing() {
    for (user_data, want) in [
        (
            json!({ "steamId": "76561190000000001" }),
            Some("76561190000000001"),
        ),
        (json!({ "steamId": "7656119x" }), None),
        (json!({ "steamId": "" }), None),
        (json!({ "steamId": 76561190000000001u64 }), None),
        (json!({ "username": "no-id" }), None),
    ] {
        let start = tokio::time::Instant::now();
        let seed = json!({ "isLoggedIn": true, "__internal__": { "gamelib": { "schemaVersion": 1 } }, "userData": user_data });
        let policy = SessionPolicy::new(
            Arc::new(ScriptedCm::new(Vec::new())),
            Arc::new(RecordingConfig::seeded(Some(&seed))),
            Arc::new(CachedToken::new(
                Arc::new(ScriptedTokenSource::new(Vec::new(), start)),
                Arc::new(PausedClock { start }),
            )),
            Arc::new(AuthTriggerState::new()),
            Arc::new(RecordingSink::new()),
        );
        assert_eq!(policy.persisted_steam_id64().as_deref(), want, "{seed}");
    }
    // No userData at all.
    let start = tokio::time::Instant::now();
    let seed = json!({ "isLoggedIn": true, "__internal__": { "gamelib": { "schemaVersion": 1 } } });
    let policy = SessionPolicy::new(
        Arc::new(ScriptedCm::new(Vec::new())),
        Arc::new(RecordingConfig::seeded(Some(&seed))),
        Arc::new(CachedToken::new(
            Arc::new(ScriptedTokenSource::new(Vec::new(), start)),
            Arc::new(PausedClock { start }),
        )),
        Arc::new(AuthTriggerState::new()),
        Arc::new(RecordingSink::new()),
    );
    assert_eq!(policy.persisted_steam_id64(), None);
}

#[tokio::test(start_paused = true)]
async fn a_sign_out_forgets_the_logon_failure() {
    let r = rig(vec![acquire_call(rejected("RateLimitExceeded", 84))], 1);
    let _ = r.policy.acquire("user-install").await;
    assert!(r.policy.logon_failure().is_some());
    r.policy.sign_out_fence();
    assert!(r.policy.logon_failure().is_none());
}
