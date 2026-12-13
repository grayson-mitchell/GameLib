//! The `drm_trace` family (97.1-02) replayed through `gamelib_steambridge::drm::trace`: the `[drm-trace]` line grammar, the
//! evidence extraction over an app log, held to the goldens `steamBridgeDrmTrace.oracle.test.ts` recorded from
//! `drmTrace.ts`.
//!
//! **What a recorded step is.** Pure text, no rig and no files: one step is one call.
//! - `parse_drm_trace_line`: `input` is `{ line }`; the replay answers the recorded event, or `None` for a recorded `null`;
//! - `format_drm_trace_line`: `input` is `{ event }` (the TypeScript field names); the replay answers the recorded line;
//! - `extract_drm_evidence`: `input` is `{ appId, text }`; the replay answers the recorded `DrmEvidence`.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **Deltas** (`drm_trace/deltas.json`, [`DELTAS`]): where the Rust answers differently from a recording on purpose, the
//! case is named here and in the file with its reason. A delta is never a re-record.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{load_family_in, report, Case, Step};
use gamelib_steambridge::drm::trace::{
    extract_drm_evidence, format_drm_trace_line, parse_drm_trace_line, DrmTraceEvent,
};
use serde_json::{json, Value};

const FAMILY: &str = "drm_trace";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_TRACE_FLOOR: usize = 2;

/// The cases the Rust answers differently from on purpose (see `deltas.json`).
const DELTAS: [(&str, &str); 0] = [];

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

/// `Some(value)` for a recorded value, `None` for a recorded `null`.
fn recorded(value: &Value) -> Option<&Value> {
    (!value.is_null()).then_some(value)
}

/// One step's differences from the recording (none when it replays).
fn replay_step(case: &str, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{case} step {index} ({})", step.op());
    let input = step.input();
    let result = step.result();
    match step.op() {
        "parse_drm_trace_line" => {
            let Some(line) = input["line"].as_str() else {
                return vec![format!("{here}: the input holds no line")];
            };
            let found = parse_drm_trace_line(line).map(|ev| json!(ev));
            if found.as_ref() == recorded(result) {
                Vec::new()
            } else {
                vec![format!(
                    "{here}: the Rust parses {found:?}, the recording holds {result}"
                )]
            }
        }
        "format_drm_trace_line" => {
            let Ok(event) = serde_json::from_value::<DrmTraceEvent>(input["event"].clone()) else {
                return vec![format!("{here}: the input holds no event the Rust reads")];
            };
            let line = format_drm_trace_line(&event);
            if result.as_str() == Some(line.as_str()) {
                Vec::new()
            } else {
                vec![format!(
                    "{here}: the Rust formats `{line}`, the recording holds {result}"
                )]
            }
        }
        "extract_drm_evidence" => {
            let (Some(app_id), Some(text)) = (input["appId"].as_str(), input["text"].as_str())
            else {
                return vec![format!("{here}: the input holds no appId or text")];
            };
            let found = json!(extract_drm_evidence(app_id, text));
            if &found == result {
                Vec::new()
            } else {
                vec![format!(
                    "{here}: the Rust reads {found}, the recording holds {result}"
                )]
            }
        }
        other => vec![format!("{here}: op `{other}` is not one this replay knows")],
    }
}

/// A case's differences from its recording, naming the case.
fn replay_case(case: &Case) -> Result<usize, Vec<String>> {
    let steps = case.steps();
    let mut problems = Vec::new();
    if steps.is_empty() {
        problems.push(format!("{}: the case records no step", case.id));
    }
    for (index, step) in steps.iter().enumerate() {
        problems.extend(replay_step(&case.id, index, step));
    }
    if problems.is_empty() {
        Ok(steps.len())
    } else {
        Err(problems)
    }
}

#[test]
fn the_drm_trace_goldens_replay_through_the_rust_grammar() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_trace family loads");
    assert!(
        cases.len() >= DRM_TRACE_FLOOR && manifest.floor >= DRM_TRACE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_TRACE_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut failures: Vec<String> = Vec::new();
    let mut steps = 0;
    for case in &cases {
        match replay_case(case) {
            Ok(n) => steps += n,
            Err(found) => failures.extend(found),
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    report(FAMILY, cases.len(), manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {} of {} cases ({steps} steps)",
        cases.len(),
        cases.len()
    ));
}

/// The replay can fail (82 D-05): a recording with one result tampered with is reported naming the case.
#[test]
fn a_tampered_recording_fails_the_replay_naming_the_case() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.value["steps"][0]["op"] == "extract_drm_evidence")
        .expect("a recorded evidence case");
    case.value["steps"][0]["result"]["helperEvents"] = json!(99);
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// An op the replay does not know is a failure, not a skip.
#[test]
fn an_unknown_op_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases.into_iter().next().expect("a recorded case");
    case.value["steps"][0]["op"] = json!("something_else");
    let problems = replay_case(&case).expect_err("an unknown op must fail the replay");
    assert!(problems
        .iter()
        .any(|m| m.contains("not one this replay knows")));
}

/// `deltas.json` (absent when there is none) names exactly the cases [`DELTAS`] answers differently.
#[test]
fn deltas_json_names_exactly_the_documented_deltas() {
    let path = golden_root().join(FAMILY).join("deltas.json");
    let named: BTreeSet<String> = match std::fs::read_to_string(&path) {
        Ok(text) => {
            let v: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
            let map = v.as_object().expect("deltas.json is an object");
            for (id, reason) in map {
                assert!(
                    reason.as_str().is_some_and(|r| !r.trim().is_empty()),
                    "delta {id} has no reason"
                );
            }
            map.keys().cloned().collect()
        }
        Err(_) => BTreeSet::new(),
    };
    let table: BTreeSet<String> = DELTAS.iter().map(|(id, _)| (*id).to_string()).collect();
    assert_eq!(named, table, "deltas.json and DELTAS name different cases");
}
