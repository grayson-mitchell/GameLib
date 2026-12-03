//! Replays `golden/updates` against the owner's update-state cache (D-03 group 3, D-24).
//!
//! The oracle ran the real `detectSteamUpdates` with scripted ACFs, Steam pids and PICS answers, and
//! recorded per step the observation at the boundary 89-19's `steamlib_update_observe` shim will carry
//! (`observe`: the pass's clock, `force`, the Steam probe, each candidate's ACF fields and the PICS
//! outcome and builds), the states the TS decided (`results`) and the cache before and after
//! (`cacheBefore`, `cacheAfter`, `picsAtBefore`, `picsAtAfter`).
//!
//! Each detect step becomes one `update_observe` per candidate and must decide the recorded state; the
//! cache the owner is left with must equal the recorded one, including the time PICS last answered. The
//! owner decides which apps need PICS, so the apps it says need it must be exactly the ones the TS put in
//! its batched call (`pics.requested`). `setEstimate` goes through `update_set_estimate`, and both
//! `invalidate` and `updateDone` (which invalidates whether or not the update completed) through
//! `update_invalidate`. The `pushGameToLibrary` that `updateDone` emits is the TS's and is not compared.

mod common;

use common::*;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::updates::{PicsInput, UpdateEstimate, UpdateKind, UpdateObservation};
use gamelib_steampoll::acf_state::AcfUpdateFields;
use serde_json::Value;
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

fn observations(observe: &Value) -> Vec<UpdateObservation> {
    observe["candidates"]
        .as_array()
        .expect("candidates")
        .iter()
        .map(|c| {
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
        })
        .collect()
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

fn compare_cache(owner: &Owner, id: &str, n: usize, when: &str, step: &Value) {
    let (cache, at) = if when == "before" {
        ("cacheBefore", "picsAtBefore")
    } else {
        ("cacheAfter", "picsAtAfter")
    };
    for (app, want) in step[cache].as_object().expect(cache) {
        assert_eq!(
            state_value(owner, app),
            *want,
            "{id} step {n} {cache} {app}"
        );
    }
    for (app, want) in step[at].as_object().expect(at) {
        assert_eq!(pics_at_value(owner, app), *want, "{id} step {n} {at} {app}");
    }
}

/// Replays one case; returns how many decisions it compared.
fn replay(id: &str, case: &Value) -> usize {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = fx.open(Handle::current());
    let mut decisions = 0;
    for (n, step) in case["steps"].as_array().expect("steps").iter().enumerate() {
        compare_cache(&owner, id, n, "before", step);
        let op = &step["input"]["op"];
        match op["op"].as_str().expect("op") {
            "detect" => {
                let observe = &step["observe"];
                let observations = observations(observe);
                let requested: Vec<&str> = observe["pics"]["requested"]
                    .as_array()
                    .map(|a| a.iter().map(|v| v.as_str().expect("appId")).collect())
                    .unwrap_or_default();
                // The owner says which apps PICS is asked about, before the call is made. With no client
                // there is no call and `requested` is empty, so the recording does not name them: every
                // candidate of that case must need PICS.
                let no_client = observe["pics"]["outcome"] == "failure"
                    && observe["pics"]["calls"]
                        .as_array()
                        .is_some_and(Vec::is_empty);
                for obs in &observations {
                    let expected = no_client || requested.contains(&obs.app_id.as_str());
                    assert_eq!(
                        owner.update_needs_pics(obs),
                        expected,
                        "{id} step {n} app {}: needs PICS",
                        obs.app_id
                    );
                }
                let mut results = Vec::new();
                for obs in &observations {
                    let reply = owner.update_observe(obs);
                    assert_eq!(reply.app_id, obs.app_id);
                    results.push(serde_json::to_value(reply.state.expect("a state")).unwrap());
                    decisions += 1;
                }
                assert_eq!(
                    Value::Array(results),
                    step["results"],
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
        compare_cache(&owner, id, n, "after", step);
    }
    decisions
}

#[tokio::test]
async fn golden_updates_replays_every_recorded_case() {
    let cases = slice_cases("updates");
    let (count, floor) = manifest("updates");
    assert_eq!(cases.len() as u64, count, "every recorded case is a file");
    assert!(cases.len() as u64 >= floor);
    let mut compared = 0u64;
    let mut decisions = 0usize;
    for (id, case) in &cases {
        decisions += replay(id, &case.to_value());
        compared += 1;
    }
    assert_eq!(compared, count);
    report(&format!(
        "golden updates: compared {compared} floor {floor}"
    ));
    report(&format!("golden updates: decisions replayed {decisions}"));
}
