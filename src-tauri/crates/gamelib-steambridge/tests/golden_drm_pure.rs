//! The `drm_pure` family (97.1-03) replayed through `gamelib_steambridge::drm`: the DRM launch anchor, the step error, the
//! launch environment and command parts, and the Windows path of the game, held to the goldens
//! `steamBridgeDrmPure.oracle.test.ts` recorded from `steamclientLayerMode.ts`, `gameDrmLaunch.ts`, `drmPaths.ts` and
//! `drmRegistry.ts`.
//!
//! **What a recorded step is.** Pure values, no rig and no files: one step is one call.
//! - `format_bridge_drm_anchor`: `input` is `{ fields }`; the answer is the line, or `None` for a recorded `null`;
//! - `drm_notice_reason`, `drm_step_error`: the step word in, `drm-<step>` or the normalised error out;
//! - `drm_bottle_win_path`, `drm_wine_debug_from_env`, `drm_env_constants`: the input and the answer, or the constants;
//! - `drm_launch_environment`: the builder's input (the live form is fixed) and the composed launch: the environment in
//!   order, the wrapper argv and the command parts, or the TypeScript's own refusal cause.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **Deltas** (`drm_pure/deltas.json`, [`DELTAS`]): where the Rust answers differently from a recording on purpose, the
//! case is named here and in the file with its reason, and the replay holds the Rust to the delta's own answer. A delta
//! is never a re-record.
//!
//! No unix gate: the replay opens no path.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use common::{load_family_in, report, Case, Step};
use gamelib_steambridge::drm::env::{
    build_drm_launch_environment, drm_bottle_win_path, drm_wine_debug_from_env, DrmEnvInput,
    DRM_DLLOVERRIDES_CHANNEL, DRM_DLLPATH_CHANNEL, DRM_LAUNCH_FORM, MAC_STEAM_CLIENT_SUBPATH,
};
use gamelib_steambridge::drm::mode::{
    drm_notice_reason, drm_step_error, format_bridge_drm_anchor, BridgeDrmAnchorFields, DrmStep,
};
use gamelib_steambridge::drm::paths::{
    build_drm_paths, new_drm_launch_id, steamclient_layer_component_id,
};
use gamelib_steambridge::drm::registry::{
    build_drm_registry_commands, drm_registry_mismatches, drm_registry_staged_in_user_reg,
    is_phase52_forwarder_bytes, DRM_COMPONENT_FILES, DRM_HELPER_WIN, DRM_REG_ADD_RETRIES,
    DRM_REG_ADD_TIMEOUT_MS, DRM_STEAMCLIENT64_WIN, DRM_STEAM_DIR_SEGMENTS, DRM_STEAM_DIR_WIN,
    DRM_VALVE_FILES, MAX_USER_REG_BYTES,
};
use gamelib_wine::wine_cmd::env::EnvEntry;
use serde_json::{json, Value};

const FAMILY: &str = "drm_pure";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_PURE_FLOOR: usize = 51;

/// The cases the Rust answers differently from on purpose, each with the answer the Rust gives instead (see
/// `deltas.json`). None yet.
const DELTAS: [(&str, &str); 0] = [];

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

/// Standard base64 (RFC 4648, padded or not), enough for a golden's buffer.
fn decode_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

fn path_json(path: Option<PathBuf>) -> Value {
    path.map_or(Value::Null, |p| {
        Value::String(p.to_string_lossy().into_owned())
    })
}

/// The probe pairs of a `build_drm_paths` step: `[[appId, launchId], ...]`.
fn trace_pairs(v: &Value) -> Result<Vec<(String, String)>, String> {
    v["trace"]
        .as_array()
        .ok_or("member `trace` is not a list")?
        .iter()
        .map(|pair| match (pair[0].as_str(), pair[1].as_str()) {
            (Some(a), Some(l)) => Ok((a.to_string(), l.to_string())),
            _ => Err("a trace probe is not a pair of text".to_string()),
        })
        .collect()
}

fn step_word(word: &str) -> Result<DrmStep, String> {
    DrmStep::from_wire(word).ok_or_else(|| format!("`{word}` is not a DRM step"))
}

fn env_json(env: &[EnvEntry]) -> Value {
    Value::Array(
        env.iter()
            .map(|e| json!({ "key": e.key, "value": e.value }))
            .collect(),
    )
}

/// The builder's input as the recorder wrote it.
fn env_input(v: &Value) -> Result<DrmEnvInput, String> {
    let base = v["base"]
        .as_array()
        .ok_or("member `base` is not a list")?
        .iter()
        .map(|e| {
            Ok(EnvEntry {
                key: text(e, "key")?.to_string(),
                value: text(e, "value")?.to_string(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(DrmEnvInput {
        app_id: text(v, "appId")?.to_string(),
        trace_file: text(v, "traceFile")?.to_string(),
        mac_steam_client_dir: text(v, "macSteamClientDir")?.to_string(),
        steam_dir_host: text(v, "steamDirHost")?.to_string(),
        windows_dll_dir: text(v, "windowsDllDir")?.to_string(),
        unix_dll_dir: text(v, "unixDllDir")?.to_string(),
        base,
        overlay_tokens: if v["overlayTokens"].is_null() {
            Vec::new()
        } else {
            text_list(v, "overlayTokens")?
        },
        wine_debug: v["wineDebug"].as_str().map(str::to_string),
        helper_win_path: text(v, "helperWinPath")?.to_string(),
        game_win_path: text(v, "gameWinPath")?.to_string(),
    })
}

fn delta_answer(case: &str) -> Option<&'static str> {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, answer)| *answer)
}

/// One step's differences from the recording (none when it replays).
fn replay_step(case: &str, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{case} step {index} ({})", step.op());
    let input = step.input();
    let result = step.result();
    let outcome: Result<Vec<String>, String> = (|| match step.op() {
        "format_bridge_drm_anchor" => {
            let f = &input["fields"];
            let fields = BridgeDrmAnchorFields {
                app_id: text(f, "appId")?.to_string(),
                crossover: text(f, "crossover")?.to_string(),
                client: text(f, "client")?.to_string(),
                trace: text(f, "trace")?.to_string(),
            };
            let found = format_bridge_drm_anchor(&fields).map_or(Value::Null, Value::String);
            Ok(differs(&here, "the anchor line", &found, result))
        }
        "drm_notice_reason" => {
            let found = drm_notice_reason(step_word(text(input, "step")?)?);
            Ok(differs(&here, "the reason", &json!(found), result))
        }
        "drm_step_error" => {
            let err = drm_step_error(step_word(text(input, "step")?)?, text(input, "cause")?);
            let found = json!({
                "status": "error",
                "step": err.step.as_str(),
                "cause": err.cause,
            });
            Ok(differs(&here, "the step error", &found, result))
        }
        "drm_bottle_win_path" => {
            let found = drm_bottle_win_path(text(input, "bottleDir")?, text(input, "hostPath")?)
                .map_or(Value::Null, Value::String);
            Ok(differs(&here, "the Windows path", &found, result))
        }
        "drm_wine_debug_from_env" => {
            let found =
                drm_wine_debug_from_env(input["value"].as_str()).map_or(Value::Null, Value::String);
            Ok(differs(&here, "the WINEDEBUG value", &found, result))
        }
        "drm_env_constants" => {
            let found = json!({
                "dllpathChannel": DRM_DLLPATH_CHANNEL,
                "dlloverridesChannel": DRM_DLLOVERRIDES_CHANNEL,
                "launchForm": DRM_LAUNCH_FORM,
                "macSteamClientSubpath": MAC_STEAM_CLIENT_SUBPATH,
            });
            Ok(differs(&here, "the constants", &found, result))
        }
        "drm_launch_environment" => {
            let found = match build_drm_launch_environment(&env_input(input)?) {
                Ok(built) => json!({
                    "status": "ok",
                    "env": env_json(&built.env),
                    "wrapperArgs": built.wrapper_args,
                    "commandParts": built.command_parts,
                }),
                Err(cause) => json!({ "status": "error", "cause": cause }),
            };
            let expected = match delta_answer(case) {
                Some(cause) => json!({ "status": "error", "cause": cause }),
                None => result.clone(),
            };
            Ok(differs(&here, "the launch environment", &found, &expected))
        }
        "build_drm_paths" => {
            let found = match build_drm_paths(Path::new(text(input, "appFolder")?)) {
                None => Value::Null,
                Some(paths) => {
                    let each = |key: &str,
                                get: &dyn Fn(&str) -> Option<PathBuf>|
                     -> Result<Vec<Value>, String> {
                        Ok(text_list(input, key)?
                            .iter()
                            .map(|v| path_json(get(v)))
                            .collect())
                    };
                    let traces: Vec<Value> = trace_pairs(input)?
                        .iter()
                        .map(|(a, l)| path_json(paths.trace_file(a, l)))
                        .collect();
                    json!({
                        "root": path_json(Some(paths.root.clone())),
                        "valveClientRoot": path_json(Some(paths.valve_client_root.clone())),
                        "runnersRoot": path_json(Some(paths.runners_root.clone())),
                        "componentRoot": path_json(Some(paths.component_root.clone())),
                        "traceRoot": path_json(Some(paths.trace_root.clone())),
                        "valveClientDirs": each("valveClient", &|v| paths.valve_client_dir(v))?,
                        "runnerDirs": each("runner", &|b| paths.runner_dir(b))?,
                        "runnerAppPaths": each("runner", &|b| paths.runner_app_path(b))?,
                        "componentDirs": each("component", &|i| paths.component_dir(i))?,
                        "traceFiles": traces,
                    })
                }
            };
            Ok(differs(&here, "the layout", &found, result))
        }
        "steamclient_layer_component_id" => {
            let found = steamclient_layer_component_id(text(input, "build")?)
                .map_or(Value::Null, Value::String);
            Ok(differs(&here, "the component id", &found, result))
        }
        "new_drm_launch_id" => {
            let now = input["now"]
                .as_f64()
                .ok_or("member `now` is not a number")?;
            // A float converts to a `u64` by saturating: a negative time is `0`, as the TypeScript answered.
            let found = new_drm_launch_id(now as u64);
            Ok(differs(&here, "the launch id", &json!(found), result))
        }
        "drm_registry_constants" => {
            let found = json!({
                "steamDirSegments": DRM_STEAM_DIR_SEGMENTS,
                "steamDirWin": DRM_STEAM_DIR_WIN,
                "steamclient64Win": DRM_STEAMCLIENT64_WIN,
                "helperWin": DRM_HELPER_WIN,
                "valveFiles": DRM_VALVE_FILES,
                "componentFiles": DRM_COMPONENT_FILES,
                "regAddTimeoutMs": DRM_REG_ADD_TIMEOUT_MS,
                "regAddRetries": DRM_REG_ADD_RETRIES,
                "maxUserRegBytes": MAX_USER_REG_BYTES,
            });
            Ok(differs(&here, "the constants", &found, result))
        }
        "build_drm_registry_commands" => {
            let found = json!(build_drm_registry_commands());
            Ok(differs(&here, "the registry commands", &found, result))
        }
        "drm_registry_mismatches" => {
            let found = json!(drm_registry_mismatches(text(input, "text")?));
            Ok(differs(&here, "the mismatches", &found, result))
        }
        "drm_registry_staged_in_user_reg" => {
            let found = json!(drm_registry_staged_in_user_reg(text(input, "text")?));
            Ok(differs(&here, "the staged answer", &found, result))
        }
        "drm_registry_mismatches_sized" => {
            let chars = input["chars"]
                .as_u64()
                .ok_or("member `chars` is not a number")?;
            let body = " ".repeat(usize::try_from(chars).map_err(|_| "chars does not fit")?);
            let found = json!(drm_registry_mismatches(&body));
            Ok(differs(&here, "the mismatches", &found, result))
        }
        "is_phase52_forwarder_bytes" => {
            let found = json!(is_phase52_forwarder_bytes(&decode_base64(text(
                input, "bytes"
            )?)));
            Ok(differs(&here, "the marker answer", &found, result))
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
fn the_drm_pure_goldens_replay_through_the_rust_drm_values() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_pure family loads");
    assert!(
        cases.len() >= DRM_PURE_FLOOR && manifest.floor >= DRM_PURE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_PURE_FLOOR}",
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
        .find(|c| c.value["steps"][0]["op"] == "format_bridge_drm_anchor")
        .expect("a recorded anchor case");
    case.value["steps"][0]["result"] = json!("[bridge-drm] tampered");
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
