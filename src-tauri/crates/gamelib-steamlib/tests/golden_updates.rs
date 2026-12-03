//! Replays `golden/updates` against the owner's update-state cache (D-03 group 3, D-24).
//!
//! The oracle ran the real `detectSteamUpdates` with scripted ACFs, Steam pids and PICS answers, and
//! recorded per step the observation at the boundary 89-19's `steamlib_update_observe` shim will carry
//! (`observe`: the pass's clock, `force`, the Steam probe, each candidate's ACF fields and the PICS
//! outcome and builds), the TS's ACF reads in the order `classify` made them (`rust`), the states the TS
//! decided (`results`) and the cache before and after (`cacheBefore`, `cacheAfter`, `picsAtBefore`,
//! `picsAtAfter`). The oracle was deleted in 89-19, so no case can be recorded again: the 45 recordings
//! and `MANIFEST.json` stay as recorded, and a changed expectation is a named entry in `deltas.json`.
//!
//! Each detect step becomes one `update_observe` per observation and must decide the expected state; the
//! cache the owner is left with must equal the expected one, including the time PICS last answered. The
//! owner decides which apps need PICS, so the apps it says need it must be exactly the ones the TS put in
//! its batched call (`pics.requested`). `setEstimate` goes through `update_set_estimate`, and both
//! `invalidate` and `updateDone` (which invalidates whether or not the update completed) through
//! `update_invalidate`. The `pushGameToLibrary` that `updateDone` emits is the TS's and is not compared.
//!
//! Translation (quick 261203-qaq, todo c). A detect step's observations are built by walking its `rust`
//! ACF reads in order. A read whose app has a recorded candidate is that candidate's observation. A
//! bridge read (`steampoll_acf_read_update_from_dir`) whose reply is not ACF fields is an unreadable
//! observation: no candidate, PICS not asked, and the step's clock, force and Steam probe. A native read
//! that answered nothing is no Steam-registered install and is not observed.
//!
//! The expectation is the recording with two rules applied to every case:
//!
//! - R (todo b): a recorded `registered`/`current` result with no reason and no target, for an app the TS
//!   asked PICS about, whose read failed or timed out and for which the owner held no state before it,
//!   is expected `unknown` with reason `pics-failed` or `pics-timeout`, and so is its `cacheAfter` entry.
//! - U (todo c): an unreadable observation is expected `unknown`/`acf-unreadable` with the installed
//!   build and branch of the owner's prior state (else `""` and `public`), no target and the pass clock,
//!   inserted into `results` at its position; it is the app's `cacheAfter` value, and its PICS time is
//!   null.
//!
//! `cacheBefore`/`picsAtBefore` are compared with the recording. A case whose expectation differs from
//! its recording must be named in `deltas.json`, and a named case must differ.

mod common;

use std::collections::BTreeSet;

use common::*;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::updates::{
    PicsInput, UpdateEstimate, UpdateKind, UpdateObservation, UpdateStateValue,
};
use gamelib_steampoll::acf_state::AcfUpdateFields;
use serde_json::{json, Value};
use tokio::runtime::Handle;

fn kind_of(v: &Value) -> UpdateKind {
    serde_json::from_value(v.clone()).expect("a candidate kind")
}

fn pics_of(observe: &Value, app_id: &str) -> PicsInput {
    let pics = &observe["pics"];
    match pics["outcome"].as_str().expect("outcome") {
        "not-asked" => PicsInput::NotAsked,
        "failure" => PicsInput::Failed,
        "timeout" => PicsInput::Timeout,
        "answer" => PicsInput::Answer {
            branches: pics["builds"].get(app_id).cloned(),
        },
        other => panic!("a PICS outcome the replay does not know: {other}"),
    }
}

/// One recorded candidate's observation, decoded as the TS sends it.
fn candidate_observation(observe: &Value, c: &Value) -> UpdateObservation {
    let app_id = c["appId"].as_str().expect("appId").to_string();
    let candidate: AcfUpdateFields =
        serde_json::from_value(c["candidate"].clone()).expect("candidate fields");
    UpdateObservation {
        pics: pics_of(observe, &app_id),
        app_id,
        kind: kind_of(&c["kind"]),
        candidate: Some(candidate),
        steam_not_running: observe["steamNotRunning"]
            .as_bool()
            .expect("steamNotRunning"),
        force: observe["force"].as_bool().expect("force"),
        now_ms: observe["nowMs"].as_u64().expect("nowMs"),
    }
}

/// Whether a recorded ACF read answered the ACF's update fields.
fn is_acf_fields(reply: &Value) -> bool {
    reply.get("buildid").is_some_and(Value::is_string)
}

/// The translation: a detect step's observations, in the order `classify` read the ACFs.
fn observations(step: &Value) -> Vec<UpdateObservation> {
    let observe = &step["observe"];
    let candidates = observe["candidates"].as_array().expect("candidates");
    let mut out = Vec::new();
    for call in step["rust"].as_array().expect("rust") {
        let app_id = call["args"][0]["appId"].as_str().expect("appId");
        if let Some(c) = candidates.iter().find(|c| c["appId"] == app_id) {
            out.push(candidate_observation(observe, c));
        } else if call["channel"] == "steampoll_acf_read_update_from_dir"
            && !is_acf_fields(&call["reply"])
        {
            out.push(UpdateObservation {
                app_id: app_id.to_string(),
                kind: UpdateKind::Bridge,
                candidate: None,
                pics: PicsInput::NotAsked,
                steam_not_running: observe["steamNotRunning"]
                    .as_bool()
                    .expect("steamNotRunning"),
                force: observe["force"].as_bool().expect("force"),
                now_ms: observe["nowMs"].as_u64().expect("nowMs"),
            });
        }
        // A native read that answered nothing is no Steam-registered install: nothing is observed.
    }
    let sent: Vec<&str> = out
        .iter()
        .filter(|o| o.candidate.is_some())
        .map(|o| o.app_id.as_str())
        .collect();
    let recorded: Vec<&str> = candidates
        .iter()
        .map(|c| c["appId"].as_str().expect("appId"))
        .collect();
    assert_eq!(
        sent, recorded,
        "every recorded candidate is one ACF read, in order"
    );
    out
}

/// Rule R (todo b): the expected state for a recorded result, if the rule moves it.
fn rule_r(
    recorded: &Value,
    obs: &UpdateObservation,
    asked: bool,
    held_before: bool,
) -> Option<Value> {
    let reason = match obs.pics {
        PicsInput::Failed => "pics-failed",
        PicsInput::Timeout => "pics-timeout",
        _ => return None,
    };
    let applies = asked
        && !held_before
        && recorded["kind"] == "registered"
        && recorded["state"] == "current"
        && recorded.get("reason").is_none()
        && recorded.get("targetBuild").is_none();
    applies.then(|| {
        let mut v = recorded.clone();
        v["state"] = json!("unknown");
        v["reason"] = json!(reason);
        v
    })
}

/// Rule U (todo c): the expected state for an unreadable observation, given the owner's prior state.
fn rule_u(prior: &Value, obs: &UpdateObservation) -> Value {
    let carried =
        |key: &str, default: &str| prior.get(key).cloned().unwrap_or_else(|| json!(default));
    json!({
        "appId": obs.app_id,
        "kind": "bridge",
        "state": "unknown",
        "installedBuild": carried("installedBuild", ""),
        "branch": carried("branch", "public"),
        "reason": "acf-unreadable",
        "checkedAt": obs.now_ms,
    })
}

fn state_value(owner: &Owner, app_id: &str) -> Value {
    owner
        .update_state(app_id)
        .map(|s| serde_json::to_value(s).expect("serialise"))
        .unwrap_or(Value::Null)
}

fn pics_at_value(owner: &Owner, app_id: &str) -> Value {
    owner
        .update_pics_at(app_id)
        .map(Value::from)
        .unwrap_or(Value::Null)
}

/// Compares the owner's cache with `cache` (states) and `at` (PICS times), app by app.
fn compare_cache(owner: &Owner, what: &str, cache: &Value, at: &Value) {
    for (app, want) in cache.as_object().expect("a cache") {
        assert_eq!(state_value(owner, app), *want, "{what}: state of {app}");
    }
    for (app, want) in at.as_object().expect("PICS times") {
        assert_eq!(
            pics_at_value(owner, app),
            *want,
            "{what}: PICS time of {app}"
        );
    }
}

/// Replays one case; returns how many decisions it compared, and whether its expectation differs from
/// its recording in some step.
fn replay(id: &str, case: &Value) -> (usize, bool) {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = fx.open(Handle::current());
    let mut decisions = 0;
    let mut differs = false;
    for (n, step) in case["steps"].as_array().expect("steps").iter().enumerate() {
        compare_cache(
            &owner,
            &format!("{id} step {n} before"),
            &step["cacheBefore"],
            &step["picsAtBefore"],
        );
        let mut cache_after = step["cacheAfter"].clone();
        let mut pics_after = step["picsAtAfter"].clone();
        let op = &step["input"]["op"];
        match op["op"].as_str().expect("op") {
            "detect" => {
                let observe = &step["observe"];
                let observations = observations(step);
                let requested: Vec<&str> = observe["pics"]["requested"]
                    .as_array()
                    .map(|a| a.iter().map(|v| v.as_str().expect("appId")).collect())
                    .unwrap_or_default();
                // The owner says which apps PICS is asked about, before the call is made. With no client
                // there is no call and `requested` is empty, so the recording does not name them: every
                // candidate of that case must need PICS. An unreadable observation never does.
                let no_client = observe["pics"]["outcome"] == "failure"
                    && observe["pics"]["calls"]
                        .as_array()
                        .is_some_and(Vec::is_empty);
                let asked = |obs: &UpdateObservation| {
                    obs.candidate.is_some()
                        && (no_client || requested.contains(&obs.app_id.as_str()))
                };
                for obs in &observations {
                    assert_eq!(
                        owner.update_needs_pics(obs),
                        asked(obs),
                        "{id} step {n} app {}: needs PICS",
                        obs.app_id
                    );
                }
                let mut recorded = step["results"].as_array().expect("results").iter();
                let mut expected = Vec::new();
                let mut results = Vec::new();
                for obs in &observations {
                    let prior = state_value(&owner, &obs.app_id);
                    let want = if obs.candidate.is_none() {
                        let v = rule_u(&prior, obs);
                        cache_after[&obs.app_id] = v.clone();
                        pics_after[&obs.app_id] = Value::Null;
                        v
                    } else {
                        let rec = recorded.next().expect("a recorded result");
                        match rule_r(rec, obs, asked(obs), !prior.is_null()) {
                            Some(v) => {
                                cache_after[&obs.app_id] = v.clone();
                                v
                            }
                            None => rec.clone(),
                        }
                    };
                    expected.push(want);
                    let reply = owner.update_observe(obs);
                    assert_eq!(reply.app_id, obs.app_id);
                    results.push(serde_json::to_value(reply.state.expect("a state")).unwrap());
                    decisions += 1;
                }
                assert!(
                    recorded.next().is_none(),
                    "{id} step {n}: every recorded result is replayed"
                );
                let expected = Value::Array(expected);
                differs |= expected != step["results"];
                assert_eq!(
                    Value::Array(results),
                    expected,
                    "{id} step {n}: the decided states"
                );
            }
            "setEstimate" => {
                let estimate: UpdateEstimate =
                    serde_json::from_value(op["estimate"].clone()).expect("estimate");
                owner.update_set_estimate(op["appId"].as_str().expect("appId"), estimate);
            }
            "invalidate" | "updateDone" => {
                let reply = owner.update_invalidate(op["appId"].as_str().expect("appId"));
                assert_eq!(reply.state, None);
            }
            other => panic!("{id}: an op the replay does not know: {other}"),
        }
        differs |= cache_after != step["cacheAfter"] || pics_after != step["picsAtAfter"];
        compare_cache(
            &owner,
            &format!("{id} step {n} after"),
            &cache_after,
            &pics_after,
        );
    }
    (decisions, differs)
}

const DELTAS: [&str; 2] = [
    "updates--bridge-acf-unreadable-no-candidate",
    "updates--registered-pics-failure-no-prior-acf-current",
];

#[tokio::test]
async fn golden_updates_replays_every_recorded_case() {
    let cases = slice_cases("updates");
    let (count, floor) = manifest("updates");
    assert_eq!(cases.len() as u64, count, "every recorded case is a file");
    assert!(cases.len() as u64 >= floor);
    let deltas = delta_ids("updates");
    let mut compared = 0u64;
    let mut decisions = 0usize;
    for (id, case) in &cases {
        let (replayed, differs) = replay(id, &case.to_value());
        assert_eq!(
            differs,
            deltas.contains(id),
            "{id}: the expectation differs from the recording exactly when deltas.json names the case"
        );
        decisions += replayed;
        compared += 1;
    }
    assert_eq!(compared, count);
    report(&format!(
        "golden updates: compared {compared} floor {floor}"
    ));
    report(&format!("golden updates: decisions replayed {decisions}"));
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    let want: BTreeSet<String> = DELTAS.iter().map(|s| s.to_string()).collect();
    assert_eq!(delta_ids("updates"), want);
    let cases: BTreeSet<String> = slice_cases("updates")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let path = golden_dir("updates").join("deltas.json");
    let deltas: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("read deltas.json")).expect("parse");
    for id in DELTAS {
        assert!(
            cases.contains(id),
            "deltas.json names a case that does not exist: {id}"
        );
        let reason = deltas[id].as_str().unwrap_or_default();
        assert!(reason.len() > 100, "{id}: a delta carries its reason");
    }
}

/// One recorded case by id.
fn recorded(id: &str) -> Value {
    parse_file(&golden_dir("updates").join(format!("{id}.json"))).to_value()
}

/// The one observation of a recorded detect step.
fn only_observation(step: &Value) -> UpdateObservation {
    let mut all = observations(step);
    assert_eq!(all.len(), 1, "the step observes one app");
    all.remove(0)
}

/// Todo a (quick 261203-qaq): a pending pass between two PICS answers, composed from three recorded
/// observations because the oracle cannot record a new case. The pending decision stores the ACF's
/// target, so it must clear the PICS time; the next pass that is not pending, inside the TTL, must ask
/// PICS again and take the answer's build instead of reusing the ACF's as if PICS had said it.
#[tokio::test]
async fn a_pending_pass_between_two_pics_answers_asks_pics_again() {
    let stale = recorded("updates--registered-stale-build");
    let pending = recorded("updates--acf-pending-target-differs");
    let reuse = recorded("updates--ttl-reuse-registered");
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = fx.open(Handle::current());

    // Pass 1: PICS answers 200 at T0.
    let s0 = &stale["steps"][0];
    let first = only_observation(s0);
    let t0 = first.now_ms;
    assert!(owner.update_needs_pics(&first));
    owner.update_observe(&first);
    assert_eq!(state_value(&owner, "1000"), s0["cacheAfter"]["1000"]);
    assert_eq!(pics_at_value(&owner, "1000"), s0["picsAtAfter"]["1000"]);

    // Pass 2: the ACF says an update to 300 is pending, at T0 + 500.
    let mut second = only_observation(&pending["steps"][0]);
    second.now_ms = t0 + 500;
    assert!(
        !owner.update_needs_pics(&second),
        "a pending ACF is not asked about"
    );
    owner.update_observe(&second);
    let held = owner.update_state("1000").expect("a state");
    assert_eq!(held.state, UpdateStateValue::Stale);
    assert_eq!(held.target_build.as_deref(), Some("300"));
    assert!(held.pending.is_some(), "the pending counters");
    assert_eq!(
        owner.update_pics_at("1000"),
        None,
        "the target held is the ACF's, so no PICS time stands beside it"
    );

    // Pass 3: not pending, Steam not running, at T0 + 1000 (inside the TTL). PICS answers 200 again.
    let mut third = only_observation(&reuse["steps"][1]);
    assert_eq!(third.now_ms, t0 + 1_000);
    third.pics = pics_of(&s0["observe"], "1000");
    assert!(
        owner.update_needs_pics(&third),
        "the held target was never a PICS answer, so PICS is asked again"
    );
    let decided = owner.update_observe(&third).state.expect("a state");
    assert_eq!(decided.state, UpdateStateValue::Stale);
    assert_eq!(
        decided.target_build.as_deref(),
        Some("200"),
        "the answer's build, not the ACF's 300"
    );
    assert_eq!(decided.pending, None);
    assert_eq!(owner.update_pics_at("1000"), Some(t0 + 1_000));
}
