//! The production runner seam end to end (92-14, D-17): a gogdl command run by the crate through `CallRunnerSeam` (so
//! `gamelib_launch::runner::call_runner` over a `SpawnClass::Helper` child) against `gamelib-gog-stub`, the stand-in
//! binary that replays a recorded transcript.
//!
//! The stub is the user's alternative binary (`altGogdlBin` of the global settings, the way a real user points GameLib
//! at their own gogdl), so the crate resolves it exactly as it resolves the real one. The case it replays and the
//! files it writes reach it through the runner host's environment, which is the environment a real child inherits.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::Arc;

use common::*;
use gamelib_gog::command::{GogdlCommand, Secret};
use gamelib_gog::dispatch;
use gamelib_gog::runner::{run_gogdl, RunError, RunOptions};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::{LogHandOff, NullSink};
use serde_json::{json, Value};

/// The trimmed stdout of the real `version` transcript: what the op answers.
fn version_answer() -> String {
    let chunks: Value = serde_json::from_str(
        &std::fs::read_to_string(transcript("version").join("chunks.json")).unwrap(),
    )
    .unwrap();
    chunks
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["pipe"] == "stdout")
        .map(|c| c["text"].as_str().unwrap())
        .collect::<String>()
        .trim()
        .to_string()
}

fn runner_host(rig: &Rig, case: &std::path::Path) -> RunnerHost {
    serde_json::from_value(rig.host(case)).unwrap()
}

/// The tracer: `gog_version` runs the stub through `run_gogdl` and `CallRunnerSeam` and answers what the real
/// transcript printed.
#[tokio::test]
async fn gog_version_runs_the_stub_through_the_production_seam() {
    let rig = Rig::new();
    let case = transcript("version");

    let answer = dispatch("gog_version", &[rig.host(&case)], &rig.ctx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(answer, json!(version_answer()));
    assert_eq!(answer, json!("1.3.0"));
    // The stub saw the argv `runRunnerCommand` builds (the auth config path first) and the config root of the
    // context as `GOGDL_CONFIG_PATH`.
    let record = rig.recorded();
    assert_eq!(
        record["argv"],
        json!([
            "--auth-config-path",
            rig.ctx.paths.auth_json.to_string_lossy(),
            "--version"
        ])
    );
    assert_eq!(
        record["gogdlConfigPath"],
        json!(rig.ctx.paths.gogdl_config_root.to_string_lossy())
    );
    assert_eq!(rig.spawn_count(), 1);
}

/// No `altGogdlBin` and no bundled binary: the op answers `invalid` (the TS `getGogdlVersion` did on an error) and
/// the run reports the resolver's fixed text, never a path.
#[tokio::test]
async fn gog_version_without_a_binary_answers_invalid() {
    let rig = Rig::without_binary();
    let case = transcript("version");

    let answer = dispatch("gog_version", &[rig.host(&case)], &rig.ctx)
        .await
        .unwrap();
    assert_eq!(answer, json!("invalid"));
    assert_eq!(rig.spawn_count(), 0, "nothing was spawned");

    let err = run_gogdl(
        &rig.ctx,
        &GogdlCommand::Version,
        RunOptions::default(),
        &runner_host(&rig, &case),
        Arc::new(NullSink),
    )
    .await
    .unwrap_err();
    assert_eq!(err, RunError::Binary("runner binary not found".to_string()));
    assert!(!err.text().contains('/'), "{}", err.text());
}

/// A failing `gog_version` (the stub exits non-zero) answers `invalid` too.
#[tokio::test]
async fn gog_version_of_a_failing_run_answers_invalid() {
    let rig = Rig::new();
    let case = scripted_case(rig.tmp.path(), "failing", "", "boom\n", 3);

    let answer = dispatch("gog_version", &[rig.host(&case)], &rig.ctx)
        .await
        .unwrap();
    assert_eq!(answer, json!("invalid"));
}

/// T-92-66: a failed `auth` run that printed a token and an `auth --code` run whose code is on the argv put neither
/// literal in a log line, a `RunError` or the result's `error`. The sanitizer follows the command, so the caller
/// passes none.
#[tokio::test]
async fn a_failed_auth_run_leaks_no_token_and_no_code() {
    let (rig, log) = Rig::logged();
    let token_case = scripted_case(
        rig.tmp.path(),
        "auth-token",
        "{\"access_token\":\"tok-PLANTED-1\",\"expires_in\":3600,\"user_id\":\"u1\"}\n",
        "",
        1,
    );
    // The runner's own log writer, as the golden records it, so the child's stdout does reach a log.
    let runner_log: LogHandOff = serde_json::from_value(
        json!({ "target": { "kind": "runner", "runner": "gog" }, "disabled": false, "rotate": true }),
    )
    .unwrap();
    let options = RunOptions {
        abort_id: Some("gogdl-auth".to_string()),
        log_targets: vec![runner_log],
        ..RunOptions::default()
    };
    let auth = run_gogdl(
        &rig.ctx,
        &GogdlCommand::Auth,
        options.clone(),
        &runner_host(&rig, &token_case),
        Arc::new(NullSink),
    )
    .await
    .expect("the run started");
    assert!(auth.error.is_some(), "the stub exited 1");

    let code_case = scripted_case(rig.tmp.path(), "auth-code", "", "invalid grant\n", 1);
    let coded = run_gogdl(
        &rig.ctx,
        &GogdlCommand::AuthCode {
            code: Secret::new("code-PLANTED-2"),
        },
        options,
        &runner_host(&rig, &code_case),
        Arc::new(NullSink),
    )
    .await
    .expect("the run started");
    assert!(coded.error.is_some(), "the stub exited 1");
    // The stub did receive the code (the run is real), so the redaction below is not vacuous.
    assert!(rig.recorded()["argv"]
        .to_string()
        .contains("code-PLANTED-2"));

    let lines = log.all().join("\n");
    assert!(
        lines.contains("Running command"),
        "the run was logged at all: {lines}"
    );
    // The printed token reached the runner's log (so the check below is not vacuous), already sanitized.
    assert!(
        lines.contains("access_token"),
        "the stdout was not logged: {lines}"
    );
    for planted in ["tok-PLANTED-1", "code-PLANTED-2"] {
        assert!(!lines.contains(planted), "{planted} reached a log: {lines}");
        for result in [&auth, &coded] {
            assert!(
                !result
                    .error
                    .as_deref()
                    .unwrap_or_default()
                    .contains(planted),
                "{planted} reached the error"
            );
        }
    }
}
