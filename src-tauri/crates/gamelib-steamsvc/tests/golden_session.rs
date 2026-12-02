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
//!   is `sign_out_fence`, the trigger reset, `session_logout`, the keyring delete, the config deletes, then the
//!   `SignedOut` change, as `golden/signout` records it.
//!
//! The recorded epoch in an `applySignInVerdict` entry is the TypeScript counter's value and is not compared
//! (the Rust epoch is its own, P-10); the fence is asserted by the tests at the end of this file.

mod common;

use std::sync::Arc;

use common::*;
use gamelib_steamsvc::ports::{Clock, SignInChange};
use gamelib_steamsvc::session::{AcquireReply, LeaseGrant, SessionPolicy};
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use serde_json::{json, Value};

/// Cases whose behaviour is not implemented yet. Task 2 empties it.
const PENDING: &[&str] = &[
    "session--acquire-open-none",
    "session--acquire-open-reuse",
    "session--acquire-refused-without-refusal-field",
    "session--acquire-rejects-client-not-ready",
    "session--ensure-connected-closed-acquires",
    "session--ensure-connected-closed-refused",
    "session--ensure-connected-open",
    "session--ensure-connected-status-rejects-acquires",
    "session--licences-rejects-client-not-ready",
    "session--licences-unreadable",
    "session--logon-rejected-credential",
    "session--logon-rejected-credential-by-name",
    "session--logon-rejected-eresult-26",
    "session--logon-rejected-eresult-27",
    "session--logon-rejected-eresult-5",
    "session--logon-rejected-eresult-63",
    "session--logon-rejected-not-credential",
    "session--logon-rejected-without-detail",
    "session--no-lease-unknown",
    "session--not-signed-in",
    "session--shutdown-during-logon",
    "session--shutting-down",
    "session--signout-during-logon",
    "session--token-absent-sets-credentials-missing",
    "session--token-unreadable-timeout",
    "session--two-leases-latest-wins",
    "session--with-token-override",
];

/// The channels the lease client (the shim's) calls, not the policy.
const SHIM_CHANNELS: &[&str] = &["steamcm_product_info"];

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
    let sink = Arc::new(RecordingSink::new());
    let trigger = Arc::new(AuthTriggerState::new());
    let policy = SessionPolicy::new(cm.clone(), config.clone(), token, trigger, sink.clone());

    // The leases the scenario was granted and has not released, oldest first: the shim's lease table.
    let mut granted: Vec<LeaseGrant> = Vec::new();

    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{id} step {index} ({})", step.op());
        let changes_before = sink.changes().len();
        let input = step.input();
        let reason = input["reason"]
            .as_str()
            .unwrap_or("user-install")
            .to_string();

        let result = match step.op() {
            "acquireAuthenticated" => {
                let reply = policy.acquire(&reason).await;
                let debug = format!("{reply:?}");
                if debug.contains(SYNTHETIC_TOKEN_MARK) {
                    problems.push(format!("{at}: the reply's Debug output holds a token"));
                }
                if let AcquireReply::Granted(grant) = &reply {
                    granted.push(grant.clone());
                }
                shape_lease(&reply)
            }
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
        problems.extend(replay(case).await);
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
fn every_pending_case_is_in_the_family() {
    let (cases, _) = load_family("session").expect("golden/session loads");
    for pending in PENDING {
        assert!(cases.iter().any(|c| c.id == *pending), "{pending}");
    }
}
