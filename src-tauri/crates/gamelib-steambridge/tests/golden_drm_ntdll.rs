//! The `drm_ntdll` family (97.1-01) replayed through `gamelib_steambridge::clone`: the ntdll detour applier
//! ([`apply_ntdll_patch`]) and the CrossOver allowlist lookup ([`find_ntdll_patch_row`], [`supported_crossover_builds`]),
//! held to the goldens `steamBridgeDrmNtdll.oracle.test.ts` recorded from `ntdllPatch.ts` and `ntdllPatchTable.ts`.
//!
//! **What a recorded step is.** Pure bytes, no rig and no files: one step is one call.
//! - `apply_ntdll_patch`: `input` is `{ clean, payload, row }` (the buffers as base64, the row under its TypeScript field
//!   names); the replay answers [`NtdllPatchResult::Patched`] with the recorded sha256 and the recorded bytes, or
//!   [`NtdllPatchResult::Refused`] with the recorded reason word;
//! - `find_ntdll_patch_row`: `input` is `{ build, cleanSha256 }`; the replay answers the recorded row, or `None` for a
//!   recorded `null` (D-08: an unknown build or hash patches nothing);
//! - `supported_crossover_builds`: the recorded sorted list.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **Deltas** (`drm_ntdll/deltas.json`, [`DELTAS`]): where the Rust answers differently from a recording on purpose, the
//! case is named here and in the file with its reason, and the replay holds the Rust to the delta's own answer. A delta
//! is never a re-record.
//!
//! No unix gate: the replay opens no path.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{load_family_in, report, Case, Step};
use gamelib_steambridge::clone::ntdll_patch::{apply_ntdll_patch, NtdllPatchResult};
use gamelib_steambridge::clone::patch_table::{
    find_ntdll_patch_row, supported_crossover_builds, NtdllPatchRow,
};
use serde_json::{json, Value};

const FAMILY: &str = "drm_ntdll";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_NTDLL_FLOOR: usize = 24;

/// The cases the Rust answers differently from on purpose, each with the refusal word the Rust answers instead (see
/// `deltas.json`).
const DELTAS: [(&str, &str); 1] = [(
    "drm_ntdll--refuse-clean-size-differs",
    "clean size differs from pinned size",
)];

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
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

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("row member `{key}` is not text"))
}

fn number(v: &Value, key: &str) -> Result<u64, String> {
    v[key]
        .as_u64()
        .ok_or_else(|| format!("row member `{key}` is not a number"))
}

fn small(v: &Value, key: &str) -> Result<u32, String> {
    u32::try_from(number(v, key)?).map_err(|_| format!("row member `{key}` is not a u32"))
}

/// The recorded row (TypeScript field names) as the Rust shape, borrowing its text from the recording.
fn row_from_json(v: &Value) -> Result<NtdllPatchRow<'_>, String> {
    Ok(NtdllPatchRow {
        crossover_build: text(v, "crossoverBuild")?,
        clean_size: usize::try_from(number(v, "cleanSize")?)
            .map_err(|_| "cleanSize does not fit".to_string())?,
        clean_sha256: text(v, "cleanSha256")?,
        hook_rva: small(v, "hookRva")?,
        stolen_bytes: text(v, "stolenBytes")?,
        section_name: text(v, "sectionName")?,
        section_rva: small(v, "sectionRva")?,
        section_virtual_size: small(v, "sectionVirtualSize")?,
        section_raw_size: small(v, "sectionRawSize")?,
        section_characteristics: small(v, "sectionCharacteristics")?,
        payload_sha256: text(v, "payloadSha256")?,
        patched_sha256: text(v, "patchedSha256")?,
    })
}

/// The Rust row under the TypeScript field names, to hold an allowlist answer to the recording.
fn row_to_json(row: &NtdllPatchRow<'_>) -> Value {
    json!({
        "crossoverBuild": row.crossover_build,
        "cleanSize": row.clean_size,
        "cleanSha256": row.clean_sha256,
        "hookRva": row.hook_rva,
        "stolenBytes": row.stolen_bytes,
        "sectionName": row.section_name,
        "sectionRva": row.section_rva,
        "sectionVirtualSize": row.section_virtual_size,
        "sectionRawSize": row.section_raw_size,
        "sectionCharacteristics": row.section_characteristics,
        "payloadSha256": row.payload_sha256,
        "patchedSha256": row.patched_sha256,
    })
}

fn delta_reason(case: &str) -> Option<&'static str> {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, reason)| *reason)
}

/// One step's differences from the recording (none when it replays).
fn replay_step(case: &str, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{case} step {index} ({})", step.op());
    let input = step.input();
    let result = step.result();
    match step.op() {
        "apply_ntdll_patch" => {
            let (Some(clean), Some(payload)) = (input["clean"].as_str(), input["payload"].as_str())
            else {
                return vec![format!(
                    "{here}: the input holds no clean or payload buffer"
                )];
            };
            let row = match row_from_json(&input["row"]) {
                Ok(row) => row,
                Err(e) => return vec![format!("{here}: {e}")],
            };
            let answer = apply_ntdll_patch(&decode_base64(clean), &decode_base64(payload), &row);
            match (result["ok"].as_bool(), answer) {
                (Some(true), NtdllPatchResult::Patched { bytes, sha256 }) => {
                    let mut problems = Vec::new();
                    if result["sha256"].as_str() != Some(sha256.as_str()) {
                        problems.push(format!(
                            "{here}: the patched sha256 is {sha256}, the recording holds {}",
                            result["sha256"]
                        ));
                    }
                    let recorded = result["bytes"].as_str().map(decode_base64);
                    if recorded.as_deref() != Some(bytes.as_slice()) {
                        problems.push(format!(
                            "{here}: the patched bytes differ from the recording"
                        ));
                    }
                    problems
                }
                (Some(true), NtdllPatchResult::Refused(reason)) => {
                    vec![format!(
                        "{here}: the recording patched, the Rust refused ({reason})"
                    )]
                }
                (Some(false), NtdllPatchResult::Patched { .. }) => {
                    vec![format!("{here}: the recording refused, the Rust patched")]
                }
                (Some(false), NtdllPatchResult::Refused(reason)) => {
                    let expected = delta_reason(case)
                        .map(str::to_string)
                        .or_else(|| result["reason"].as_str().map(str::to_string));
                    if expected.as_deref() == Some(reason) {
                        Vec::new()
                    } else {
                        vec![format!(
                            "{here}: the refusal is `{reason}`, expected {expected:?} (recording {})",
                            result["reason"]
                        )]
                    }
                }
                (None, _) => vec![format!("{here}: the recorded result has no `ok`")],
            }
        }
        "find_ntdll_patch_row" => {
            let (Some(build), Some(clean_sha)) =
                (input["build"].as_str(), input["cleanSha256"].as_str())
            else {
                return vec![format!("{here}: the input holds no build or hash")];
            };
            let found = find_ntdll_patch_row(build, clean_sha).map(row_to_json);
            let recorded = (!result.is_null()).then(|| result.clone());
            if found == recorded {
                Vec::new()
            } else {
                vec![format!(
                    "{here}: the allowlist answers {found:?}, the recording holds {recorded:?}"
                )]
            }
        }
        "supported_crossover_builds" => {
            let recorded: Vec<&str> = result
                .as_array()
                .map(|list| list.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if supported_crossover_builds() == recorded {
                Vec::new()
            } else {
                vec![format!(
                    "{here}: the supported builds are {:?}, the recording holds {recorded:?}",
                    supported_crossover_builds()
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
fn the_drm_ntdll_goldens_replay_through_the_rust_clone_core() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_ntdll family loads");
    assert!(
        cases.len() >= DRM_NTDLL_FLOOR && manifest.floor >= DRM_NTDLL_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_NTDLL_FLOOR}",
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
        .find(|c| {
            c.value["steps"][0]["op"] == "apply_ntdll_patch"
                && c.value["steps"][0]["result"]["ok"] == true
        })
        .expect("a recorded patch case");
    case.value["steps"][0]["result"]["sha256"] = json!("00".repeat(32));
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
    assert!(
        problems.iter().any(|m| m.contains("sha256")),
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
