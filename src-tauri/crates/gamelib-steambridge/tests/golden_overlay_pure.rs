//! The `overlay_pure` family (97.2-01) replayed through `gamelib_steambridge::overlay`: the overlay's pure decisions and
//! values, held to the goldens `steamBridgeOverlayPure.oracle.test.ts` recorded from `overlayPolicy.ts`.
//!
//! **What a recorded step is.** Pure values, no rig and no files: one step is one call.
//! - `resolve_overlay_enabled`: `input` is `{ platform, userOverride?, knownFixOff }`, the answer is `{ enabled, source }`;
//! - `parse_overlay_override`: `input` is `{ value? }`, the answer is the word;
//! - `is_abnormal_overlay_exit`: `input` is `{ firstMatchAt?, stoppedAt, wrapperCode? }` (a `null` code reads as none);
//! - `build_overlay_paths`: `input` is `{ appFolder, runner }`, the answer is `null` or the roots and each getter's answer;
//! - `format_overlay_notice_line`, `format_overlay_exit_notice_line`, `overlay_step_error`: the line, or the normalised
//!   error, for the recorded step, cause and appId;
//! - `overlay_steps`, `overlay_step_text`: the six step words and their catalogue key and English text, in order.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **Deltas** (`overlay_pure/deltas.json`, [`DELTAS`]): where the Rust answers differently from a recording on purpose, the
//! case is named here and in the file with its reason, and the replay holds the Rust to the delta's own answer. A delta
//! is never a re-record.
//!
//! **No run evidence.** The recordings predate `RunEvidence` (quick 261224-e7i), so every `is_abnormal_overlay_exit` step
//! is replayed with `RunEvidence::default()`, which is exactly the recorded rule.
//!
//! No unix gate: the replay opens no path.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use common::{load_family_in, report, Case, Step};
use gamelib_steambridge::overlay::input_fix::{overlay_input_probe_from_env, OverlayProbe};
use gamelib_steambridge::overlay::notice::{
    format_overlay_exit_notice_line, format_overlay_notice_line, overlay_step_error, OverlayStep,
    OVERLAY_STEP_TEXT,
};
use gamelib_steambridge::overlay::paths::build_overlay_paths;
use gamelib_steambridge::overlay::policy::{
    is_abnormal_overlay_exit, parse_overlay_override, resolve_overlay_enabled, OverlayOverride,
};
use gamelib_steambridge::overlay::tokens::{
    append_cx_env_tokens, build_overlay_cx_tokens, build_overlay_env_vars, merge_overlay_env_vars,
    OverlayEnvArgs,
};
use gamelib_steambridge::session::registry::RunEvidence;
use gamelib_wine::wine_cmd::env::EnvEntry;
use serde_json::{json, Value};

const FAMILY: &str = "overlay_pure";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const OVERLAY_PURE_FLOOR: usize = 35;

/// The cases the Rust answers differently from on purpose, each with the answer the Rust gives instead (see
/// `deltas.json`).
///
/// `probe-app-id-must-be-digits`: the TypeScript's `overlayInputProbeFromEnv` joined whatever appId it was given into the
/// probe's log path, so `../../x` named a log outside the trace root (T-97.2-01). The Rust arms no probe for an appId that is
/// not one to ten digits, so every step of the case answers no probe (`null`) where the recording holds one.
const DELTAS: [(&str, &str); 1] = [("overlay_pure--probe-app-id-must-be-digits", "null")];

fn delta_answer(case: &str) -> Option<&'static str> {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, answer)| *answer)
}

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

fn differs(here: &str, what: &str, found: &Value, recorded: &Value) -> Vec<String> {
    if found == recorded {
        Vec::new()
    } else {
        vec![format!(
            "{here}: {what}: the Rust answers {found}, the recording holds {recorded}"
        )]
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("member `{key}` is not text"))
}

fn text_list(v: &Value, key: &str) -> Result<Vec<String>, String> {
    v[key]
        .as_array()
        .ok_or_else(|| format!("member `{key}` is not a list"))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("member `{key}` holds a non-text item"))
        })
        .collect()
}

fn step_word(word: &str) -> Result<OverlayStep, String> {
    OverlayStep::from_wire(word).ok_or_else(|| format!("`{word}` is not an overlay step"))
}

fn path_json(path: Option<PathBuf>) -> Value {
    path.map_or(Value::Null, |p| {
        Value::String(p.to_string_lossy().into_owned())
    })
}

fn env_entries(v: &Value, key: &str) -> Result<Vec<EnvEntry>, String> {
    v[key]
        .as_array()
        .ok_or_else(|| format!("member `{key}` is not a list"))?
        .iter()
        .map(|e| {
            Ok(EnvEntry {
                key: text(e, "key")?.to_string(),
                value: text(e, "value")?.to_string(),
            })
        })
        .collect()
}

fn env_json(env: &[EnvEntry]) -> Value {
    Value::Array(
        env.iter()
            .map(|e| json!({ "key": e.key, "value": e.value }))
            .collect(),
    )
}

fn optional_text(v: &Value, key: &str) -> Result<Option<String>, String> {
    match v.get(key) {
        None => Ok(None),
        Some(t) => t
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| format!("member `{key}` is not text")),
    }
}

fn probe_from(v: &Value) -> Result<OverlayProbe, String> {
    Ok(OverlayProbe {
        dylib_path: text(v, "dylibPath")?.to_string(),
        log_path: text(v, "logPath")?.to_string(),
        experiment: optional_text(v, "experiment")?,
    })
}

fn env_args(v: &Value) -> Result<OverlayEnvArgs, String> {
    Ok(OverlayEnvArgs {
        app_id: text(v, "appId")?.to_string(),
        shim_path: text(v, "shimPath")?.to_string(),
        steam_bin_dir: text(v, "steamBinDir")?.to_string(),
        cmdtab_path: None,
        input_module_path: optional_text(v, "inputModulePath")?,
        probe: v.get("probe").map(probe_from).transpose()?,
    })
}

fn probe_json(probe: Option<OverlayProbe>) -> Value {
    match probe {
        None => Value::Null,
        Some(p) => {
            let mut out = json!({ "dylibPath": p.dylib_path, "logPath": p.log_path });
            if let Some(experiment) = p.experiment {
                out["experiment"] = Value::String(experiment);
            }
            out
        }
    }
}

/// A recorded integer member: `None` for an absent or `null` one.
fn whole(v: &Value, key: &str) -> Result<Option<i64>, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("member `{key}` is not a whole number")),
    }
}

/// One step's differences from the recording (none when it replays).
fn replay_step(case: &str, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{case} step {index} ({})", step.op());
    let input = step.input();
    let result = step.result();
    let outcome: Result<Vec<String>, String> = (|| match step.op() {
        "resolve_overlay_enabled" => {
            let decision = resolve_overlay_enabled(
                text(input, "platform")?,
                input.get("userOverride"),
                input["knownFixOff"]
                    .as_bool()
                    .ok_or("member `knownFixOff` is not a boolean")?,
            );
            let found = json!({
                "enabled": decision.enabled,
                "source": decision.source.as_str(),
            });
            Ok(differs(&here, "the decision", &found, result))
        }
        "parse_overlay_override" => {
            let found = match parse_overlay_override(input.get("value")) {
                OverlayOverride::Automatic => "automatic",
                OverlayOverride::On => "on",
                OverlayOverride::Off => "off",
            };
            Ok(differs(&here, "the override", &json!(found), result))
        }
        "is_abnormal_overlay_exit" => {
            let first = whole(input, "firstMatchAt")?
                .map(|n| u64::try_from(n).map_err(|_| "firstMatchAt is negative"))
                .transpose()?;
            let stopped =
                u64::try_from(whole(input, "stoppedAt")?.ok_or("member `stoppedAt` is missing")?)
                    .map_err(|_| "stoppedAt is negative")?;
            let code = whole(input, "wrapperCode")?
                .map(|n| i32::try_from(n).map_err(|_| "wrapperCode does not fit"))
                .transpose()?;
            let found = is_abnormal_overlay_exit(first, stopped, code, RunEvidence::default());
            Ok(differs(&here, "the verdict", &json!(found), result))
        }
        "build_overlay_paths" => {
            let found = match build_overlay_paths(Path::new(text(input, "appFolder")?)) {
                None => Value::Null,
                Some(paths) => {
                    let builds = text_list(input, "runner")?;
                    let each = |get: &dyn Fn(&str) -> Option<PathBuf>| -> Vec<Value> {
                        builds.iter().map(|b| path_json(get(b))).collect()
                    };
                    json!({
                        "root": path_json(Some(paths.root.clone())),
                        "runnersRoot": path_json(Some(paths.runners_root.clone())),
                        "traceRoot": path_json(Some(paths.trace_root.clone())),
                        "runnerDirs": each(&|b| paths.runner_dir(b)),
                        "runnerCxRoots": each(&|b| paths.runner_cx_root(b)),
                    })
                }
            };
            Ok(differs(&here, "the layout", &found, result))
        }
        "format_overlay_notice_line" => {
            let found = format_overlay_notice_line(
                text(input, "appId")?,
                step_word(text(input, "step")?)?,
                text(input, "cause")?,
            );
            Ok(differs(&here, "the notice line", &json!(found), result))
        }
        "format_overlay_exit_notice_line" => {
            let found = format_overlay_exit_notice_line(text(input, "appId")?);
            Ok(differs(
                &here,
                "the exit notice line",
                &json!(found),
                result,
            ))
        }
        "overlay_step_error" => {
            let err = overlay_step_error(step_word(text(input, "step")?)?, text(input, "cause")?);
            let found = json!({
                "status": "error",
                "step": err.step.as_str(),
                "cause": err.cause,
            });
            Ok(differs(&here, "the step error", &found, result))
        }
        "overlay_steps" => {
            let found: Vec<&str> = OverlayStep::ALL.iter().map(|s| s.as_str()).collect();
            Ok(differs(&here, "the step words", &json!(found), result))
        }
        "overlay_step_text" => {
            let found: Vec<Value> = OVERLAY_STEP_TEXT
                .iter()
                .map(|(step, key, en)| json!({ "step": step.as_str(), "key": key, "en": en }))
                .collect();
            Ok(differs(&here, "the step text", &json!(found), result))
        }
        "append_cx_env_tokens" => {
            let env = env_entries(input, "env")?;
            let tokens = text_list(input, "tokens")?;
            let found = match append_cx_env_tokens(&env, &tokens) {
                Some(merged) => json!({ "status": "ok", "env": env_json(&merged) }),
                None => json!({ "status": "error", "cause": "invalid CX_ENV value" }),
            };
            Ok(differs(&here, "the CX_ENV merge", &found, result))
        }
        "build_overlay_env_vars" => {
            let found = match build_overlay_env_vars(&env_args(input)?) {
                Ok(vars) => json!({ "status": "ok", "vars": env_json(&vars) }),
                Err(e) => json!({ "status": "error", "step": e.step.as_str(), "cause": e.cause }),
            };
            Ok(differs(&here, "the env vars", &found, result))
        }
        "build_overlay_cx_tokens" => {
            let found = match build_overlay_cx_tokens(&env_args(input)?) {
                Ok(tokens) => json!({ "status": "ok", "tokens": tokens }),
                Err(e) => json!({ "status": "error", "step": e.step.as_str(), "cause": e.cause }),
            };
            Ok(differs(&here, "the CX_ENV tokens", &found, result))
        }
        "merge_overlay_env_vars" => {
            let merged =
                merge_overlay_env_vars(&env_entries(input, "env")?, &env_entries(input, "vars")?);
            Ok(differs(&here, "the merged env", &env_json(&merged), result))
        }
        "overlay_input_probe_from_env" => {
            let env = &input["env"];
            let now = input["now"]
                .as_u64()
                .ok_or("member `now` is not a number")?;
            let found = probe_json(overlay_input_probe_from_env(
                env["GAMELIB_OVERLAY_INPUT_PROBE"].as_str(),
                env["GAMELIB_OVERLAY_RELEASE_EXPERIMENT"].as_str(),
                text(input, "appId")?,
                Path::new(text(input, "traceRoot")?),
                Path::new(text(input, "dylibPath")?),
                now,
            ));
            let expected = match delta_answer(case) {
                Some(_) => Value::Null,
                None => result.clone(),
            };
            Ok(differs(&here, "the probe", &found, &expected))
        }
        other => Err(format!("op `{other}` is not one this replay knows")),
    })();
    match outcome {
        Ok(problems) => problems,
        Err(why) => vec![format!("{here}: {why}")],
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
fn the_overlay_pure_goldens_replay_through_the_rust_overlay_values() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the overlay_pure family loads");
    assert!(
        cases.len() >= OVERLAY_PURE_FLOOR && manifest.floor >= OVERLAY_PURE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {OVERLAY_PURE_FLOOR}",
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
        .find(|c| c.value["steps"][0]["op"] == "resolve_overlay_enabled")
        .expect("a recorded policy case");
    case.value["steps"][0]["result"] = json!({ "enabled": false, "source": "tampered" });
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
