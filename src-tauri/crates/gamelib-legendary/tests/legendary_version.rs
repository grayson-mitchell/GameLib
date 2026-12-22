//! `legendary_version` (98.1-11): the version goldens the TypeScript probe recorded, replayed through the op over a
//! scripted runner, and the probe's total bound over the stand-in binary, whose child must be gone afterwards.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::*;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_legendary::dispatch;
use gamelib_legendary::testing::{Chunk, Pipe, RunnerScriptStep, ScriptedRunner, Transcript};
use gamelib_legendary::version::{version, version_bounded, INVALID};
use serde_json::{json, Value};

fn goldens() -> Vec<(String, Value)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../gamelib-app/tests/fixtures/golden/runner_misc");
    let mut cases: Vec<(String, Value)> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".json")?.to_string();
            id.starts_with("version-").then(|| {
                let text = std::fs::read_to_string(entry.path()).unwrap();
                (id, serde_json::from_str(&text).unwrap())
            })
        })
        .collect();
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

fn runner_host(rig: &Rig, case: &Path) -> Value {
    rig.host(case)
}

/// The step that answers as the recorded probe did. A probe that could not start is a runner that answers an error
/// for a call it has no script for.
fn script(probe: &Value) -> Vec<RunnerScriptStep> {
    if probe["throws"] == true {
        return Vec::new();
    }
    let transcript = Transcript {
        case_id: "version".to_string(),
        chunks: vec![Chunk {
            pipe: Pipe::Stdout,
            text: probe["stdout"].as_str().unwrap().to_string(),
        }],
        meta: json!({ "exit": { "code": probe["code"], "signal": null } }),
    };
    let step = RunnerScriptStep::new(&["--version"], "version").with_inline(transcript);
    if probe["timedOut"] == true {
        vec![step.held_after_first_piece()]
    } else {
        vec![step]
    }
}

#[tokio::test]
async fn legendary_version_replays_every_recorded_case() {
    let cases = goldens();
    assert_eq!(cases.len(), 13, "the version goldens");
    for (id, golden) in cases {
        let rig = Rig::new();
        let host = runner_host(&rig, rig.tmp.path());
        let runner = ScriptedRunner::new(script(&golden["probe"]), Vec::new());
        let ctx = rig.ctx.with_runner(runner.clone());
        let answer = if golden["probe"]["timedOut"] == true {
            let host: RunnerHost = serde_json::from_value(host).unwrap();
            let answer = version_bounded(&ctx, &host, Duration::from_millis(100)).await;
            assert_eq!(runner.aborted_ids().len(), 1, "{id}: the run was not ended");
            Value::String(answer)
        } else {
            dispatch("legendary_version", &[host], &ctx).await.unwrap()
        };
        assert_eq!(answer, golden["reply"], "{id}");
        assert_eq!(runner.calls().len(), 1, "{id}");
    }
}

/// A child that never answers is ended at the bound, and is gone: the probe neither outlives its bound nor leaves a
/// process behind.
#[tokio::test]
async fn legendary_version_ends_a_hanging_child_at_its_bound() {
    let rig = Rig::new();
    let case = rig.tmp.path().join("silent-hold");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    let host: RunnerHost = serde_json::from_value(rig.host(&case)).unwrap();

    let started = Instant::now();
    // Long enough for the freshly built stub to start and record its pid, short enough to be a bound.
    let answer = tokio::time::timeout(
        Duration::from_secs(30),
        version_bounded(&rig.ctx, &host, Duration::from_secs(3)),
    )
    .await
    .expect("the probe did not answer");

    assert_eq!(answer, INVALID);
    assert!(started.elapsed() < Duration::from_secs(20));
    let pids = rig.spawned_pids();
    assert_eq!(pids.len(), 1);
    let waiting = Instant::now();
    while pid_alive(pids[0]) {
        assert!(
            waiting.elapsed() < Duration::from_secs(20),
            "the stub is still running"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A binary that cannot be started answers the fixed text, under the production bound.
#[tokio::test]
async fn legendary_version_answers_invalid_for_a_binary_that_cannot_start() {
    let rig = Rig::new();
    std::fs::write(
        rig.home.root().join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/nonexistent/legendary" } })
            .to_string(),
    )
    .unwrap();
    let host: RunnerHost = serde_json::from_value(rig.host(rig.tmp.path())).unwrap();

    assert_eq!(version(&rig.ctx, &host).await, INVALID);
}
