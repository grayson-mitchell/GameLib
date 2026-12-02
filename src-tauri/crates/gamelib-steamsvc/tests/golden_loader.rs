//! Pins the shared golden loader and the scripted ports (90-02) so every replay in 90-07 to 90-13 can trust
//! them: a missing family errors, a manifest that disagrees with the files fails, a scripted call with
//! different arguments fails naming the channel, a leftover recorded call fails.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::*;
use gamelib_steamsvc::ports::{
    CmPort, ConfigPort, Emitter, Outcome, SignInChange, SignInSink, TokenFailure, TokenSource,
};
use gamelib_store::json::Json;
use serde_json::{json, Value};

fn write_json(path: &Path, value: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_string_pretty(value).unwrap()).unwrap();
}

/// A one-step case whose Rust makes `steamcm_session_acquire_open` and whose keyring reads once.
fn inline_case(name: &str) -> Value {
    json!({
        "family": "inline",
        "case": name,
        "tag": "sign-in",
        "platform": "darwin",
        "seed": { "config": null, "metadata": null, "files": {} },
        "steps": [{
            "op": "acquire",
            "input": {},
            "result": { "ok": true },
            "rust": [
                { "channel": "steamcm_session_acquire_open", "args": [{ "reason": "refresh" }],
                  "reply": { "ok": true, "leaseId": 7 }, "leg": "main" },
                { "channel": "steamcm_session_release", "args": [{ "leaseId": 7 }],
                  "reply": {}, "leg": "main" },
                { "channel": "steamcm_licenses", "args": [{ "leaseId": 7 }],
                  "reply": { "ok": true }, "leg": "backfill" }
            ],
            "keyring": [
                { "op": "get", "slot": "steam-refresh-token", "atMs": 0, "reply": "fake-refresh-token-0001" }
            ],
            "emits": [],
            "outcomes": [],
            "config": null,
            "atMs": 0
        }]
    })
}

fn write_family(root: &Path, family: &str, names: &[&str], count: usize, floor: usize) {
    for name in names {
        write_json(
            &root.join(family).join(format!("{name}.json")),
            &inline_case(name),
        );
    }
    write_json(
        &root.join(family).join("MANIFEST.json"),
        &json!({ "count": count, "floor": floor }),
    );
}

#[test]
fn a_family_that_is_not_recorded_is_an_explicit_error_not_an_empty_list() {
    let root = tempfile::tempdir().unwrap();
    let err = load_family_in(root.path(), "nowhere").unwrap_err();
    assert!(err.contains("not recorded"), "{err}");
    assert!(err.contains("nowhere"), "{err}");
}

#[test]
fn a_manifest_whose_count_differs_from_the_files_fails() {
    let root = tempfile::tempdir().unwrap();
    write_family(root.path(), "inline", &["a", "b"], 3, 1);
    let err = load_family_in(root.path(), "inline").unwrap_err();
    assert!(err.contains("3 cases"), "{err}");
    assert!(err.contains("2 case files"), "{err}");

    // A count below the floor fails even when it matches the files.
    let below = tempfile::tempdir().unwrap();
    write_family(below.path(), "inline", &["a"], 1, 2);
    assert!(load_family_in(below.path(), "inline")
        .unwrap_err()
        .contains("floor"));
}

#[test]
fn a_recorded_family_loads_in_name_order_with_its_manifest() {
    let root = tempfile::tempdir().unwrap();
    write_family(root.path(), "inline", &["b", "a"], 2, 2);
    let (cases, manifest) = load_family_in(root.path(), "inline").unwrap();
    assert_eq!(manifest, Manifest { count: 2, floor: 2 });
    assert_eq!(
        cases.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    let case = &cases[0];
    assert_eq!(case.tag(), "sign-in");
    assert_eq!(case.platform(), "darwin");
    assert!(case.seed_config().is_none());
    let step = &case.steps()[0];
    assert_eq!(step.op(), "acquire");
    // The backfill entry is the TypeScript's own call, not the Rust's.
    assert_eq!(step.rust().len(), 3);
    assert_eq!(case.rust_calls().len(), 2);
    assert_eq!(case.keyring_calls().len(), 1);
    report(&format!(
        "golden loader: loaded {} floor {}",
        manifest.count, manifest.floor
    ));
}

#[tokio::test]
async fn a_scripted_call_with_different_args_fails_naming_the_channel() {
    let root = tempfile::tempdir().unwrap();
    write_family(root.path(), "inline", &["a"], 1, 1);
    let (cases, _) = load_family_in(root.path(), "inline").unwrap();
    let cm = ScriptedCm::for_case(&cases[0]);

    let reply = cm
        .session_acquire_open("a different reason".to_string())
        .await;
    assert!(reply.is_err());
    let problems = cm.problems();
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].contains("steamcm_session_acquire_open"),
        "{problems:?}"
    );
    assert!(cm.finish().is_err());
}

#[tokio::test]
async fn a_leftover_recorded_call_fails_naming_its_channel() {
    let root = tempfile::tempdir().unwrap();
    write_family(root.path(), "inline", &["a"], 1, 1);
    let (cases, _) = load_family_in(root.path(), "inline").unwrap();
    let cm = ScriptedCm::for_case(&cases[0]);

    // The first recorded call is made correctly and answers its reply; the second is never made.
    let reply = cm
        .session_acquire_open("refresh".to_string())
        .await
        .unwrap();
    assert_eq!(reply, json!({ "ok": true, "leaseId": 7 }));
    let left = cm.finish().unwrap_err();
    assert_eq!(left.len(), 1);
    assert!(left[0].contains("steamcm_session_release"), "{left:?}");

    // Made in full, the case finishes clean.
    let again = ScriptedCm::for_case(&cases[0]);
    again
        .session_acquire_open("refresh".to_string())
        .await
        .unwrap();
    again.session_release(7).await.unwrap();
    assert!(again.finish().is_ok());
}

#[tokio::test]
async fn an_unrecorded_extra_call_is_a_problem_and_a_recorded_reject_is_an_err() {
    let cm = ScriptedCm::new(vec![json!({
        "channel": "steamcm_session_status", "args": [], "reject": "steamcm:join", "leg": "main"
    })]);
    assert_eq!(cm.session_status().await, Err("steamcm:join".to_string()));
    assert!(cm.session_logout().await.is_err());
    let problems = cm.finish().unwrap_err();
    assert!(
        problems[0].contains("steamcm_session_logout"),
        "{problems:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn the_scripted_token_source_checks_op_value_and_the_paused_clock() {
    let entries = vec![
        json!({ "op": "get", "slot": "steam-refresh-token", "atMs": 0, "reply": null }),
        json!({ "op": "set", "slot": "steam-refresh-token", "value": "fake-refresh-token-0001",
                "atMs": 5000, "reply": null }),
        json!({ "op": "get", "slot": "steam-refresh-token", "atMs": 5000,
                "reject": "rustInvoke timed out" }),
    ];
    let source = ScriptedTokenSource::new(entries, tokio::time::Instant::now());

    assert_eq!(source.read("startup".into()).await, Ok(None));
    tokio::time::advance(Duration::from_millis(5000)).await;
    assert_eq!(source.write("fake-refresh-token-0001".into()).await, Ok(()));
    assert_eq!(
        source.read("user-refresh".into()).await,
        Err(TokenFailure::Timeout)
    );
    assert!(source.finish().is_ok());

    // A call at the wrong time and a call with the wrong value are both problems.
    let late = ScriptedTokenSource::new(
        vec![json!({ "op": "get", "slot": "steam-refresh-token", "atMs": 100, "reply": "x" })],
        tokio::time::Instant::now(),
    );
    let _ = late.read("startup".into()).await;
    assert!(
        late.problems()[0].contains("100 ms"),
        "{:?}",
        late.problems()
    );

    let wrong = ScriptedTokenSource::new(
        vec![
            json!({ "op": "set", "slot": "steam-refresh-token", "value": "fake-refresh-token-0001",
                     "atMs": 5000, "reply": null }),
        ],
        tokio::time::Instant::now(),
    );
    let _ = wrong.write("some-other-value".into()).await;
    assert_eq!(wrong.problems().len(), 1);
}

#[test]
fn the_recording_config_is_a_real_store_seeded_from_the_case() {
    let seed =
        json!({ "isLoggedIn": false, "__internal__": { "gamelib": { "schemaVersion": 1 } } });
    let config = RecordingConfig::seeded(Some(&seed));
    assert_eq!(config.get("isLoggedIn"), Some(Json::Bool(false)));
    config.set("isLoggedIn", Json::Bool(true)).unwrap();
    assert_eq!(config.document().unwrap()["isLoggedIn"], json!(true));
    config.delete("isLoggedIn").unwrap();
    assert!(config.document().unwrap().get("isLoggedIn").is_none());
    // Deleting an absent key is success.
    config.delete("isLoggedIn").unwrap();

    let empty = RecordingConfig::seeded(None);
    assert!(empty.document().is_none());
    assert!(empty.get("anything").is_none());
}

#[test]
fn recorded_outcomes_map_to_sign_in_changes_and_the_sink_and_emitter_keep_order() {
    let calls = [
        json!({ "call": "noteSignInSucceeded", "args": ["steam"] }),
        json!({ "call": "noteSignedOut", "args": ["steam"] }),
        json!({ "call": "applySignInVerdict", "args": ["steam", "expired"] }),
        json!({ "call": "record", "args": ["steam", "healthy"] }),
        json!({ "call": "publish", "args": [] }),
    ];
    let mapped: Vec<Option<SignInChange>> = calls.iter().map(outcome_to_change).collect();
    assert_eq!(
        mapped,
        [
            Some(SignInChange::SignedIn),
            Some(SignInChange::SignedOut),
            Some(SignInChange::Verdict(Outcome::Expired)),
            Some(SignInChange::Verdict(Outcome::Healthy)),
            None,
        ]
    );

    let sink = RecordingSink::new();
    for change in mapped.into_iter().flatten() {
        sink.changed(change);
    }
    assert_eq!(sink.changes().len(), 4);

    let emitter = RecordingEmitter::new();
    let as_port: &dyn Emitter = &emitter;
    as_port.emit("steamAuthChanged", vec![json!({ "ok": true })]);
    assert_eq!(
        emitter.emits(),
        [json!({ "channel": "steamAuthChanged", "args": [{ "ok": true }] })]
    );
}

/// The loader reads the three families 90-01 recorded: the contract is the shape the TypeScript wrote, so a
/// drift between the two fails here, not in a later plan's replay.
#[test]
fn the_families_the_oracle_recorded_load() {
    for (family, floor) in [("token", 27), ("trigger", 40), ("probe", 9)] {
        let (cases, manifest) = load_family(family).unwrap();
        assert_eq!(manifest.count, cases.len());
        assert!(manifest.floor >= floor, "{family}");
        for case in &cases {
            assert_eq!(case.family(), family);
            assert!(!case.steps().is_empty(), "{}", case.id);
            for step in case.steps() {
                assert!(step.value.get("atMs").is_some(), "{}", case.id);
            }
        }
        report(&format!(
            "golden {family}: compared {} floor {}",
            cases.len(),
            manifest.floor
        ));
    }
    // A family nothing recorded yet is an error, not an empty replay.
    assert!(load_family("never-recorded")
        .unwrap_err()
        .contains("not recorded"));
}
