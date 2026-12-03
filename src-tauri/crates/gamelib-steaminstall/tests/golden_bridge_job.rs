//! Replays `golden/bridge_job` (90.1-04, recorded from the TypeScript bridge-side depot entry points)
//! against `bridge_ops.rs`.
//!
//! Four ops, each over `Scripted`, comparing every port call (channel and arguments, in order), the
//! renderer emits and the result:
//! - `downloadSteamDepotsRust`: `bridge_ops::download_depots_with` (the bridge update with a delta);
//! - `verifyInstalledDepotsRust`: `bridge_ops::verify_installed_depots_with`;
//! - `downloadSelectedDepotFilesRust`: `bridge_ops::select_files_with`;
//! - `resumeVerifyRust`: `bridge_ops::resume_verify_with` (a thrown error compared as
//!   `{ threw, message }`).
//!
//! What the oracle's scripted jobs emitted while they ran is not in the recording (only the
//! renderer frames it caused are), so it is given here, copied from `steamInstallJob.oracle.test.ts`
//! (`BRIDGE_JOB_CASES`), and fed to the job's host as the recorded job's `events`.
//!
//! Two recorded things are not replayed as recorded, each by an earlier decision:
//! - The `gameStatusUpdate` bus mirror. 90.1-11 (A4) decided Rust sends only the renderer frame, as
//!   golden/progress already does; the replay drops those bus entries from what it expects.
//! - `bridge_job--select-files-path-outside-refused`. The TS sent `..\..\outside.dll` to the crate and
//!   relied on its `path_traversal` refusal (a 90.1-04 D-18 candidate). Rust refuses a path outside
//!   the depot root before any lease or job (T-90.1-50), so the replay expects no call at all and the
//!   same result.
//!
//! An error result was recorded with no i18n catalog, so its `error` is the lookup key (plus any
//! suffix the TS appended); the Rust renders the inline default through an empty `Catalog`. The
//! replay compares the key and suffix, and the rest of the result byte for byte (90.1-11's rule).

mod common;

use common::*;
use std::path::PathBuf;
use std::sync::Mutex;

use gamelib_steaminstall::bridge_ops::{
    download_depots_with, resume_verify_with, select_files_with, verify_installed_depots_with,
    BridgeDepotOpts, DownloadDepotsArgs, Installed, ResumeVerifyArgs, SelectFilesArgs, VerifyArgs,
};
use gamelib_steaminstall::errors::COPIES;
use gamelib_steaminstall::plan::CancelToken;
use serde_json::{json, Value};

/// The cases whose path refusal now happens before any call (T-90.1-50).
const REFUSED_BEFORE_ANY_CALL: [&str; 1] = ["bridge_job--select-files-path-outside-refused"];

/// The oracle's `gid(n)`: `9` and `n`, 19 digits.
fn gid(n: u64) -> String {
    format!("9{n:018}")
}

/// What each case's scripted job emitted while it ran (`ctx.emit` in the oracle), as `JobEvent`s.
fn job_events(case_id: &str, job_id: &str) -> Vec<Value> {
    let event = |seq: u64, body: Value| {
        let mut ev = body;
        ev["jobId"] = json!(job_id);
        ev["seq"] = json!(seq);
        ev
    };
    match case_id {
        "bridge_job--update-delta" => vec![
            event(1, json!({ "kind": "stage", "stage": "delta_planning" })),
            event(
                2,
                json!({
                    "kind": "planned", "totalBytes": 4096, "totalFiles": 2,
                    "depots": [{ "depotId": "101", "gid": gid(101), "size": 1010 }],
                }),
            ),
            event(3, json!({ "kind": "stage", "stage": "delta_committing" })),
        ],
        "bridge_job--verify-clean" => vec![event(
            1,
            json!({ "kind": "planned", "totalBytes": 0, "totalFiles": 2, "depots": [] }),
        )],
        "bridge_job--verify-damaged" => vec![event(
            1,
            json!({
                "kind": "planned", "totalBytes": 2048, "totalFiles": 1,
                "depots": [{ "depotId": "101", "gid": gid(1010), "size": 1010 }],
            }),
        )],
        _ => Vec::new(),
    }
}

/// The recording's `<HOME>/...` paths spelled with this host's separator: a run on Windows joins with
/// `\`, as the TS `join` there would have.
fn host_separators(value: &Value) -> Value {
    match value {
        Value::String(s) if cfg!(windows) => match s.strip_prefix("<HOME>/") {
            Some(rest) => Value::String(format!("<HOME>\\{}", rest.replace('/', "\\"))),
            None => value.clone(),
        },
        Value::Array(items) => Value::Array(items.iter().map(host_separators).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), host_separators(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The oracle's `createUuidNamer`: the n-th id a case asks for is `<UUID-n>`.
fn uuid_namer() -> impl Fn() -> String {
    let next = Mutex::new(0u32);
    move || {
        let mut n = next.lock().unwrap();
        *n += 1;
        format!("<UUID-{n}>")
    }
}

/// The step as the Rust is held to it: the scripted job's events given to its `depot_job_run`, the
/// `gameStatusUpdate` bus mirror dropped (A4), and no call at all for a path refused up front.
fn expected_step(case_id: &str, step: &Step) -> Step {
    let mut value = step.value.clone();
    let rust: Vec<Value> = if REFUSED_BEFORE_ANY_CALL.contains(&case_id) {
        Vec::new()
    } else {
        step.rust()
            .into_iter()
            .map(|mut entry| {
                if entry["channel"] == "depot_job_run" {
                    let job_id = entry["args"][0]["jobId"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    entry["events"] = json!(job_events(case_id, &job_id));
                }
                entry
            })
            .collect()
    };
    value["rust"] = json!(rust);
    value["bus"] = json!(step
        .bus()
        .into_iter()
        .filter(|b| b["event"] != "gameStatusUpdate")
        .collect::<Vec<_>>());
    Step { value }
}

/// The oracle's `depotOptions` with the case's `opts`.
fn bridge_opts(home: &FakeHome, opts: &Value) -> BridgeDepotOpts {
    let steam_root: PathBuf = ["Library", "Application Support", "Steam"]
        .iter()
        .fold(home.path().to_path_buf(), |p, part| p.join(part));
    BridgeDepotOpts {
        os: opts["os"].as_str().unwrap_or_default().to_string(),
        language: opts["language"].as_str().map(str::to_string),
        branch: opts["branch"].as_str().map(str::to_string),
        target_steamapps_dir: steam_root.join("steamapps"),
        installdir: opts["installdir"]
            .as_str()
            .unwrap_or("Oracle Game")
            .to_string(),
        default_steam_path: Some(steam_root.to_string_lossy().into_owned()),
        session_reason: opts["sessionReason"].as_str().map(str::to_string),
        old_gid_by_depot: serde_json::from_value(opts["oldGidByDepot"].clone()).ok(),
        chosen_opt_in_dlc: serde_json::from_value(opts["chosenOptInDlc"].clone()).ok(),
    }
}

/// The recorded no-catalog `error` (a lookup key plus any suffix) against the Rust rendering (the
/// copy's inline default plus the same suffix): equal when the Rust rendered what the key names.
fn same_error(recorded: &str, rust: &str) -> bool {
    COPIES
        .iter()
        .filter(|c| recorded.starts_with(c.key))
        .max_by_key(|c| c.key.len())
        .is_some_and(|c| rust == format!("{}{}", c.default, &recorded[c.key.len()..]))
}

fn run_op(case: &Case, home: &FakeHome, scripted: &std::sync::Arc<Scripted>, step: &Step) -> Value {
    let ctx = build_ctx(case, scripted, home);
    let input = home.expand(step.input());
    let app_id = input["appId"].as_str().unwrap_or_default().to_string();
    let opts = bridge_opts(home, &input["opts"]);
    let extra = &input["extra"];
    let new_id = uuid_namer();
    let cancel = CancelToken::new();
    match step.op() {
        "downloadSteamDepotsRust" => serde_json::to_value(download_depots_with(
            &ctx,
            &DownloadDepotsArgs { app_id, opts },
            &cancel,
            &new_id,
        ))
        .unwrap_or(Value::Null),
        "verifyInstalledDepotsRust" => {
            let installed: Installed =
                serde_json::from_value(extra["installed"].clone()).unwrap_or_default();
            serde_json::to_value(verify_installed_depots_with(
                &ctx,
                &VerifyArgs {
                    app_id,
                    opts,
                    installed,
                },
                &cancel,
                &new_id,
            ))
            .unwrap_or(Value::Null)
        }
        "downloadSelectedDepotFilesRust" => {
            let select_paths: Vec<String> =
                serde_json::from_value(extra["selectPaths"].clone()).unwrap_or_default();
            select_files_with(
                &ctx,
                &SelectFilesArgs {
                    app_id,
                    opts,
                    select_paths,
                },
                &cancel,
                &new_id,
            )
        }
        "resumeVerifyRust" => {
            let args = ResumeVerifyArgs {
                app_id,
                target_steamapps_dir: opts.target_steamapps_dir.clone(),
                installdir: opts.installdir.clone(),
                name: extra["name"].as_str().unwrap_or_default().to_string(),
                os: opts.os.clone(),
                default_steam_path: opts.default_steam_path.clone(),
            };
            match resume_verify_with(&ctx, &args, &new_id) {
                Ok(v) => v,
                Err(e) => e.to_value(),
            }
        }
        other => json!({ "unknownOp": other }),
    }
}

fn replay(case: &Case) -> Vec<String> {
    let case = Case {
        id: case.id.clone(),
        value: host_separators(&case.value),
    };
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        let step = expected_step(&case.id, step);
        scripted.begin(&step);
        let mut got = home.normalise(&run_op(&case, &home, &scripted, &step));
        let recorded = step.result();
        if let (Some(want), Some(rust)) = (recorded["error"].as_str(), got["error"].as_str()) {
            if same_error(want, rust) {
                got["error"] = json!(want);
            }
        }
        if &got != recorded {
            problems.push(format!(
                "step {i} {}: result differs\n  recorded {recorded}\n  rust     {got}",
                step.op()
            ));
        }
        if let Err(p) = scripted.finish() {
            problems.extend(p.into_iter().map(|p| format!("step {i}: {p}")));
        }
    }
    problems
}

#[test]
fn every_bridge_job_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family("bridge_job").expect("golden/bridge_job loads");
    let mut failed = Vec::new();
    for case in &cases {
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(cases.len() >= manifest.floor);
    report("bridge_job", cases.len(), manifest.floor);
}

/// T-90.1-50: a select path outside the depot root is refused with no `depot_*` call, no lease and no
/// CM read (the recorded calls of the refusal case are all dropped, and `Scripted` fails any call).
#[test]
fn a_select_path_outside_the_depot_root_makes_no_call() {
    let (cases, _) = load_family("bridge_job").expect("golden/bridge_job loads");
    let case = cases
        .iter()
        .find(|c| c.id == REFUSED_BEFORE_ANY_CALL[0])
        .expect("the refusal case is recorded");
    assert!(
        case.steps()[0]
            .rust()
            .iter()
            .any(|e| e["channel"] == "depot_job_run"),
        "the TS recording sent the job; the Rust must not"
    );
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
