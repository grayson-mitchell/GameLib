//! The `drm_trace` family (97.1-02) replayed through `gamelib_steambridge::drm::trace`: the `[drm-trace]` line grammar, the
//! `[bridge-drm]` anchor, the evidence extraction over an app log, the launch-segment locator, the trace-file writer and
//! the relog writer, held to the goldens `steamBridgeDrmTrace.oracle.test.ts` recorded from `drmTrace.ts` and
//! `gameDrmLaunch.ts`.
//!
//! **What a recorded step is.** One step is one call.
//! - `parse_drm_trace_line`, `format_drm_trace_line`, `app_log_payload`, `parse_drm_launch_anchor`,
//!   `parse_drm_trace_file`, `extract_drm_evidence`, `score_legacy_p2p_join`: pure text in, the recorded answer out;
//! - `parse_drm_trace_file_sized` and `extract_drm_evidence_sized`: the input names a generated text (built here exactly
//!   as the recorder builds it) and the result is the counts that show a cap;
//! - `drm_app_log_segment_for`: the files in, `{ location, segment, evidence }` out;
//! - `prepare_drm_trace_file`: the case's seed files are written into a fake HOME, the input's `setup` is applied, the call
//!   runs, and the answer and the tree under `<HOME>/Games` are compared;
//! - `relog_drm_trace`: the same, and the answered log lines are compared.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **Deltas** (`drm_trace/deltas.json`, [`DELTAS`]): where the Rust answers differently from a recording on purpose, the
//! case is named here and in the file with its reason, and the replay holds the Rust to the delta's own line. A delta
//! is never a re-record.
//!
//! The file ops (`prepare_drm_trace_file`, `relog_drm_trace`) are unix-only: they depend on `O_NOFOLLOW` and on modes.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_steambridge::drm::trace::{
    app_log_payload, drm_app_log_segment_for, extract_drm_evidence, format_drm_trace_line,
    parse_drm_launch_anchor, parse_drm_trace_file, parse_drm_trace_line, score_legacy_p2p_join,
    segment_text, AppLogText, DrmP2pEvent, DrmTraceEvent, ParsedDrmTrace,
};
use serde_json::{json, Value};

const FAMILY: &str = "drm_trace";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_TRACE_FLOOR: usize = 106;

/// The cases the Rust answers differently from on purpose, each with the log line the Rust answers instead (see
/// `deltas.json`).
const DELTAS: [(&str, &str); 1] = [(
    "drm_trace--relog-error-the-parent-of-the-trace-file-is-a-file",
    "SteamGame: DRM trace for appId 219990 not relogged (error: stat failed)",
)];

/// The logger header every recorded app-log line carries, and the anchor the generated texts hold.
const HEADER: &str = "(12:00:00) [INFO]:    [Steam]:        ";

fn anchor_body(app_id: &str) -> String {
    format!(
        "[bridge-drm] appId={app_id} mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=/g/a b/Library/Application Support/GameLib/steam-bridge/drm/trace/219990-1.log"
    )
}

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

/// `Some(value)` for a recorded value, `None` for a recorded `null`.
fn recorded(value: &Value) -> Option<&Value> {
    (!value.is_null()).then_some(value)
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

#[cfg(unix)]
fn delta_line(case: &str) -> Option<&'static str> {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, line)| *line)
}

/// The text a `*_sized` step names, as the recorder builds it.
fn sized_text(app_id: &str, lines: usize, total_chars: usize) -> String {
    let body = vec![format!("[drm-trace] appId={app_id} pid=1 role=game event=call name=a"); lines]
        .join("\n");
    if total_chars == 0 {
        return body;
    }
    let newline = usize::from(lines > 0);
    let pad = total_chars - body.len() - newline;
    format!(
        "{body}{}{}",
        if lines > 0 { "\n" } else { "" },
        " ".repeat(pad)
    )
}

fn evidence_sized_text(app_id: &str, kind: &str, count: usize) -> String {
    let mut out = vec![format!("{HEADER}{}", anchor_body(app_id))];
    for i in 0..count {
        let tail = if kind == "call" {
            format!("pid=200 role=game event=call name=c{i}")
        } else {
            format!("pid=200 role=game event=p2p op=send peer=2 bytes={}", i + 1)
        };
        out.push(format!(
            "{HEADER}bridge drm [{app_id}]: [drm-trace] appId={app_id} {tail}"
        ));
    }
    out.join("\n")
}

/// The files a segment step names.
fn files_of(input: &Value) -> Option<Vec<AppLogText>> {
    input["files"]
        .as_array()?
        .iter()
        .map(|f| {
            Some(AppLogText {
                mtime_ms: f["mtimeMs"].as_f64()?,
                text: f["text"].as_str()?.to_string(),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The file ops
// ---------------------------------------------------------------------------------------------

#[cfg(unix)]
fn apply_setup(input: &Value) {
    use std::os::unix::fs::PermissionsExt;
    for s in input["setup"].as_array().into_iter().flatten() {
        let path = Path::new(s["path"].as_str().expect("a setup path"));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("a setup parent");
        }
        match s["kind"].as_str().expect("a setup kind") {
            "dir" => std::fs::create_dir_all(path).expect("a setup dir"),
            "file" => std::fs::write(path, s["to"].as_str().unwrap_or_default()).expect("a file"),
            "sparse" => {
                let file = std::fs::File::create(path).expect("a sparse file");
                file.set_len(s["size"].as_u64().unwrap_or(0))
                    .expect("a sparse length");
            }
            "chmod" => std::fs::set_permissions(
                path,
                std::fs::Permissions::from_mode(
                    u32::try_from(s["size"].as_u64().unwrap_or(0o700)).expect("a mode"),
                ),
            )
            .expect("a setup chmod"),
            "symlink" => std::os::unix::fs::symlink(s["to"].as_str().expect("a link target"), path)
                .expect("a setup link"),
            other => panic!("setup kind {other}"),
        }
    }
}

/// Every file under `dir` as `{ path, size }` (a link as `{ path, size: 0, link: true }`), sorted by path: the oracle's
/// `treeManifest`.
#[cfg(unix)]
fn tree_manifest(dir: &Path) -> Value {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    let mut entries: Vec<(String, Value)> = files
        .iter()
        .map(|full| {
            let rel = full
                .strip_prefix(dir)
                .expect("under the dir")
                .to_string_lossy()
                .replace('\\', "/");
            let meta = std::fs::symlink_metadata(full).expect("a listed file");
            let entry = if meta.file_type().is_symlink() {
                json!({ "path": rel, "size": 0, "link": true })
            } else {
                json!({ "path": rel, "size": meta.len() })
            };
            (rel, entry)
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(entries.into_iter().map(|(_, v)| v).collect())
}

#[cfg(unix)]
fn replay_prepare(here: &str, step: &Step, home: &FakeHome) -> Vec<String> {
    use gamelib_steambridge::drm::trace::prepare_drm_trace_file;
    use std::os::unix::fs::PermissionsExt;
    let input = home.expand(step.input());
    apply_setup(&input);
    let (Some(folder), Some(app_id), Some(now)) = (
        input["appFolder"].as_str(),
        input["appId"].as_str(),
        input["now"].as_f64(),
    ) else {
        return vec![format!("{here}: the input holds no folder, appId or now")];
    };
    let answer = match prepare_drm_trace_file(Path::new(folder), app_id, now.trunc() as u64) {
        Ok(prepared) => {
            let root = prepared.path.parent().expect("a trace root").to_path_buf();
            let mode = std::fs::metadata(&root)
                .map(|m| m.permissions().mode() & 0o777)
                .unwrap_or(0);
            json!({
                "status": "ok",
                "traceFile": prepared.path.to_string_lossy(),
                "traceRoot": root.to_string_lossy(),
                "traceRootMode": format!("{mode:o}"),
            })
        }
        Err(cause) => json!({ "status": "error", "cause": cause }),
    };
    let mut problems = differs(here, "the answer", &home.normalise(&answer), step.result());
    let tree = tree_manifest(&home.path().join("Games"));
    problems.extend(differs(
        here,
        "the tree under Games",
        &tree,
        step.tree().unwrap_or(&Value::Null),
    ));
    problems
}

#[cfg(unix)]
fn replay_relog(case: &str, here: &str, step: &Step, home: &FakeHome) -> Vec<String> {
    use gamelib_steambridge::drm::trace::relog_drm_trace;
    let input = home.expand(step.input());
    apply_setup(&input);
    let (Some(app_id), Some(trace_file)) = (input["appId"].as_str(), input["traceFile"].as_str())
    else {
        return vec![format!("{here}: the input holds no appId or traceFile")];
    };
    let lines = relog_drm_trace(app_id, Path::new(trace_file));
    let expected = match delta_line(case) {
        Some(line) => json!([line]),
        None => step.result()["lines"].clone(),
    };
    let mut problems = differs(here, "the log lines", &json!(lines), &expected);
    // No line holds the profile's path or a raw trace byte: only the grammar and fixed words reach the log.
    for line in &lines {
        if line.contains(&home.text()) {
            problems.push(format!("{here}: a log line holds the profile path: {line}"));
        }
    }
    problems
}

#[cfg(not(unix))]
fn replay_prepare(_here: &str, _step: &Step, _home: &FakeHome) -> Vec<String> {
    Vec::new()
}

#[cfg(not(unix))]
fn replay_relog(_case: &str, _here: &str, _step: &Step, _home: &FakeHome) -> Vec<String> {
    Vec::new()
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// One step's differences from the recording (none when it replays).
fn replay_step(case: &str, index: usize, step: &Step, home: &FakeHome) -> Vec<String> {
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
            differs(here.as_str(), "the line", &json!(line), result)
        }
        "app_log_payload" => {
            let Some(line) = input["line"].as_str() else {
                return vec![format!("{here}: the input holds no line")];
            };
            differs(&here, "the payload", &json!(app_log_payload(line)), result)
        }
        "parse_drm_launch_anchor" => {
            let Some(payload) = input["payload"].as_str() else {
                return vec![format!("{here}: the input holds no payload")];
            };
            let found = parse_drm_launch_anchor(payload).map_or(Value::Null, |a| json!(a));
            differs(&here, "the anchor", &found, result)
        }
        "parse_drm_trace_file" => {
            let (Some(app_id), Some(text)) = (input["appId"].as_str(), input["text"].as_str())
            else {
                return vec![format!("{here}: the input holds no appId or text")];
            };
            differs(
                &here,
                "the parsed file",
                &json!(parse_drm_trace_file(text, app_id)),
                result,
            )
        }
        "parse_drm_trace_file_sized" => {
            let (Some(app_id), Some(lines), Some(total)) = (
                input["appId"].as_str(),
                input["lines"].as_u64(),
                input["totalChars"].as_u64(),
            ) else {
                return vec![format!(
                    "{here}: the input holds no appId, lines or totalChars"
                )];
            };
            let text = sized_text(app_id, lines as usize, total as usize);
            let found = match parse_drm_trace_file(&text, app_id) {
                ParsedDrmTrace::Oversize => json!({ "status": "oversize" }),
                ParsedDrmTrace::Ok { events, rejected } => json!({
                    "status": "ok",
                    "events": events.len(),
                    "rejected": rejected,
                    "first": events.first().map_or(Value::Null, |e| json!(e)),
                    "last": events.last().map_or(Value::Null, |e| json!(e)),
                }),
            };
            differs(&here, "the counts", &found, result)
        }
        "extract_drm_evidence" => {
            let (Some(app_id), Some(text)) = (input["appId"].as_str(), input["text"].as_str())
            else {
                return vec![format!("{here}: the input holds no appId or text")];
            };
            differs(
                &here,
                "the evidence",
                &json!(extract_drm_evidence(app_id, text)),
                result,
            )
        }
        "extract_drm_evidence_sized" => {
            let (Some(app_id), Some(kind), Some(count)) = (
                input["appId"].as_str(),
                input["kind"].as_str(),
                input["count"].as_u64(),
            ) else {
                return vec![format!("{here}: the input holds no appId, kind or count")];
            };
            let e =
                extract_drm_evidence(app_id, &evidence_sized_text(app_id, kind, count as usize));
            let found = json!({
                "anchored": e.anchored,
                "calls": e.game_calls.len(),
                "firstCall": e.game_calls.first(),
                "lastCall": e.game_calls.last(),
                "p2p": e.game_p2p.len(),
                "firstSeq": e.game_p2p.first().map(|p| p.seq),
                "lastSeq": e.game_p2p.last().map(|p| p.seq),
            });
            differs(&here, "the counts", &found, result)
        }
        "score_legacy_p2p_join" => {
            let Ok(events) = serde_json::from_value::<Vec<DrmP2pEvent>>(input["events"].clone())
            else {
                return vec![format!("{here}: the input holds no events the Rust reads")];
            };
            differs(
                &here,
                "the score",
                &json!(score_legacy_p2p_join(&events)),
                result,
            )
        }
        "drm_app_log_segment_for" => {
            let (Some(app_id), Some(files)) = (input["appId"].as_str(), files_of(input)) else {
                return vec![format!("{here}: the input holds no appId or files")];
            };
            let location = drm_app_log_segment_for(app_id, &files);
            let segment = location.as_ref().map(|at| segment_text(&files, at));
            let found = json!({
                "location": location,
                "segment": segment,
                "evidence": segment.as_deref().map(|text| extract_drm_evidence(app_id, text)),
            });
            differs(&here, "the segment", &found, result)
        }
        "prepare_drm_trace_file" => replay_prepare(&here, step, home),
        "relog_drm_trace" => replay_relog(case, &here, step, home),
        other => vec![format!("{here}: op `{other}` is not one this replay knows")],
    }
}

/// A case's differences from its recording, naming the case.
fn replay_case(case: &Case) -> Result<usize, Vec<String>> {
    let home = FakeHome::for_case(case);
    let steps = case.steps();
    let mut problems = Vec::new();
    if steps.is_empty() {
        problems.push(format!("{}: the case records no step", case.id));
    }
    for (index, step) in steps.iter().enumerate() {
        problems.extend(replay_step(&case.id, index, step, &home));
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

/// A grammar that accepted one line too many, or one too few, is seen: the recorded accepted and rejected lines both exist
/// in the family (a family of only accepts, or only refusals, would replay a lenient or a strict parser as correct).
#[test]
fn the_family_holds_both_accepted_and_refused_lines() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let (mut accepted, mut refused) = (0, 0);
    for case in &cases {
        for step in case.steps() {
            if step.op() == "parse_drm_trace_line" {
                if step.result().is_null() {
                    refused += 1;
                } else {
                    accepted += 1;
                }
            }
        }
    }
    assert!(
        accepted >= 15 && refused >= 40,
        "{accepted} accepted, {refused} refused"
    );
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
