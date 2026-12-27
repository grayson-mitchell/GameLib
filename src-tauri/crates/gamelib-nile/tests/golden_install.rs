//! The Rust replay of `golden/install` (92.2-09 recorded it from the real `NileGame`, D-13, D-18), through
//! `gamelib_nile::game`: install, update and repair on three platforms, in one family count at the floor.
//!
//! **What a case compares.** Per case, against the recording: the answer (`result`), the nile calls (argv, runner, env, abort
//! id, log message prefix and observe), the log lines in order (level, prefix, text), the renderer's messages (`progress`,
//! `statusUpdates`, `bus`), the sidecar frames the install stall watchdog is fed (`events`), the retry question
//! (`dialogs`), the PowerShell children (`spawnCalls`), the writes the nile stores took, in order (`storeWrites`), the files in
//! nile's config folder (`files`), the in-memory library and installed map (`memory`) and the ordered `timeline` of all of it.
//! The log targets are the shell's to hand, so they are not compared; neither is `gameFiles`, which lists the one seeded
//! `fuel.json` before and after and which no flow touches.
//!
//! **The scripted answers** (the nile transcript's chunks and exit, the PowerShell exit codes, the dialog button) are the oracle's
//! (`install.oracle.test.ts`); the recording holds what each seam delivered, so `delivered` and `reply` give the transcript and
//! the cases below give the rest.
//!
//! **Import.** The nine `import` cases (the real 92.2-06 capture, an `ERROR [IMPORT]` line on an exit-0 run, an exit-1 run, each on
//! three platforms) replay through `gamelib_nile::game::import::nile_import` (92.2-20); the manifest's 75 are all compared.
//!
//! **Deltas.** Rust differs from the TS in a few named places (`golden/install/deltas.json`, each with its reason). A recorded
//! case a delta changes is compared against what Rust does instead, spelled out in [`expected_log`], [`expected_rust`] and
//! [`expected_timeline`]; the DELTAS list holds exactly the keys of the file.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

mod replay;

use std::collections::BTreeMap;
use std::sync::Arc;

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_nile::game::import::nile_import;
use gamelib_nile::game::install::{install, repair, stop, update};
use gamelib_nile::game::InstallArgs;
use gamelib_nile::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

use replay::*;

/// The recorded cases the replay compares: all of the manifest's 75, the nine `import` ones (92.2-20) included.
const INSTALL_REPLAY_FLOOR: usize = 75;

/// The names `golden/install/deltas.json` holds: each is where Rust differs from the TypeScript, with its reason.
const DELTAS: &[&str] = &[
    "nile-fuel-json5-key-order-is-sorted",
    "nile-install-refuses-an-app-in-flight",
    "nile-install-shortcuts-run-after-the-op",
    "nile-install-without-a-record-is-failed",
    "nile-progress-and-setup-bus-events-are-observer-calls",
    "nile-run-without-a-file-check-is-unconfirmed",
    "nile-stop-is-the-abort-not-the-tracked-kill",
    "nile-store-writes-that-change-nothing-are-not-events",
    "nile-update-names-the-folder",
];

// ---------------------------------------------------------------------------------------------------------
// What the oracle scripted
// ---------------------------------------------------------------------------------------------------------

/// The record nile writes into `installed.json` when an install finishes (`installedRecord`), as `JSON.stringify` spells it.
fn installed_text(path: &str, size: Option<u64>) -> String {
    match size {
        Some(size) => {
            format!(r#"[{{"id":"{APP}","version":"1.0.0","path":"{path}","size":{size}}}]"#)
        }
        None => format!(r#"[{{"id":"{APP}","version":"1.0.0","path":"{path}"}}]"#),
    }
}

/// The files nile writes when the `at`-th run of a case ends (the oracle's `finishing` steps).
fn nile_writes(name: &str, at: usize) -> Vec<(String, String)> {
    let standard = installed_text(&format!("<HOME>/Games/{TITLE}"), Some(3_268_445_776));
    let text = match base_name(name) {
        "install-end-diagnostics" => installed_text("<HOME>/Games/secret/install/place", None),
        "install-resumed" if at == 1 => standard,
        "install-resumed" => return Vec::new(),
        "import"
        | "install-real"
        | "install-real-line"
        | "install-real-whole"
        | "install-real-split-mid-line"
        | "install-max-workers"
        | "install-error-line"
        | "install-setup-fails"
        | "install-setup-ok"
        | "install-end-unknown-game" => standard,
        _ => return Vec::new(),
    };
    vec![("installed.json".to_string(), text)]
}

fn script_of(name: &str, case: &Value) -> Result<Script, String> {
    let replies = replies_of(name, case, &nile_writes)?;
    let answers = match base_name(name) {
        // The player answers Cancel.
        "install-setup-fails" => vec![Some(2)],
        _ => Vec::new(),
    };
    Ok(Script {
        replies,
        answers,
        max_workers: case["input"]["maxWorkers"].as_u64(),
        no_dialogs: false,
    })
}

fn spawns_of(name: &str, recorder: Arc<Recorder>) -> Arc<Spawns> {
    let program = "redist\\vc_redist.x64.exe";
    let script = match base_name(name) {
        "install-setup-fails" => vec![(program, vec![ps_exit(5)])],
        "install-setup-ok" => vec![(program, vec![ps_exit(0)])],
        _ => Vec::new(),
    };
    Arc::new(Spawns::new(recorder, script))
}

// ---------------------------------------------------------------------------------------------------------
// What the recording says Rust does, deltas applied
// ---------------------------------------------------------------------------------------------------------

/// The cases whose run the TS answered done and Rust cannot check.
const UNCHECKED_INSTALLS: &[&str] = &[
    "install-end-diagnostics",
    "install-end-unknown-game",
    "install-error-line",
    "install-max-workers",
    "install-real",
    "install-real-line",
    "install-real-split-mid-line",
    "install-real-whole",
    "install-resumed",
    "install-setup-fails",
    "install-setup-ok",
];

/// delta `nile-install-without-a-record-is-failed`: the case whose run left no `installed.json`.
const NOT_RECORDED: &str = "install-end-not-installed";
const NOT_RECORDED_TEXT: &str = "nile left no record of the game in its folder";

/// The updates whose run the TS answered done and Rust cannot check.
const UNCHECKED_UPDATES: &[&str] = &["update", "update-progress"];

/// delta `nile-run-without-a-file-check-is-unconfirmed`: the warning's first word for a case it holds for, else `None`. On
/// Windows the setup of `install-setup-fails` withdraws the install, and that answer stands.
fn unchecked(name: &str) -> Option<&'static str> {
    if name == "install-setup-fails--win32" {
        return None;
    }
    if UNCHECKED_UPDATES.contains(&base_name(name)) {
        return Some("Updated");
    }
    UNCHECKED_INSTALLS
        .contains(&base_name(name))
        .then_some("Installed")
}

/// The folder of the game in the seeded `installed.json`.
fn seeded_folder(case: &Value) -> Value {
    case["input"]["seed"]["warm"]["config"]["installed.json"][0]["path"].clone()
}

/// delta `nile-update-names-the-folder`: an update's recorded words with `--path <folder>`.
///
/// delta `nile-run-without-a-file-check-is-unconfirmed`: the recorded done answer (the second one of `install-resumed`) also
/// says it is unconfirmed.
fn expected_case(name: &str, case: &Value) -> Value {
    let mut case = case.clone();
    if case["entry"] == "NileGame.update" {
        let folder = seeded_folder(&case);
        let words = case["runnerCalls"][0]["commandParts"]
            .as_array_mut()
            .expect("commandParts");
        words.splice(1..1, [json!("--path"), folder]);
    }
    if base_name(name) == NOT_RECORDED {
        case["result"]["returned"] = json!({ "status": "error", "error": NOT_RECORDED_TEXT });
    }
    if unchecked(name).is_none() {
        return case;
    }
    let returned = &mut case["result"]["returned"];
    let answer = if base_name(name) == "install-resumed" {
        &mut returned["second"]
    } else {
        returned
    };
    if answer["status"] == "done" {
        answer["unconfirmed"] = json!(true);
    }
    case
}

/// The recorded log less the lines the TS wrote for what Rust leaves to the launcher.
///
/// delta `nile-install-shortcuts-run-after-the-op`: the TS `install()` started `addShortcuts()` after the install state was
/// written, and its first act is `getGameInfo()`; on a library with no entry for the game that logged the three lines of
/// `getGameInfo` + the empty-object error. Rust adds no shortcut (92.3 runs it after the op answers), so those three are absent.
fn expected_log(name: &str, case: &Value) -> Vec<Value> {
    // delta `nile-install-without-a-record-is-failed`: the one line of a failed install.
    if base_name(name) == NOT_RECORDED {
        return vec![json!(format!(
            "ERROR Nile: Failed to install {APP} {NOT_RECORDED_TEXT}"
        ))];
    }
    let mut lines = case["log"].as_array().cloned().unwrap_or_default();
    if base_name(name) == "install-end-unknown-game" {
        let empty = lines.iter().position(|l| {
            l.as_str()
                .is_some_and(|l| l.contains("returning empty object"))
        });
        if let Some(at) = empty.filter(|at| *at >= 2) {
            lines.drain(at - 2..=at);
        }
    }
    // delta `nile-run-without-a-file-check-is-unconfirmed`: the warning is the last line.
    if let Some(done) = unchecked(name) {
        lines.push(json!(format!(
            "WARNING Nile: {done} {APP}, but its files could not be checked"
        )));
    }
    lines
}

/// delta `nile-install-shortcuts-run-after-the-op` and `nile-stop-is-the-abort-not-the-tracked-kill`: the channels the TS asked
/// the Rust side (`shortcuts_add`, `launch_tracked_kill`) are not asked by these ops; nothing else is recorded.
fn expected_rust(case: &Value) -> Vec<Value> {
    case["rust"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|call| {
            !matches!(
                call["channel"].as_str(),
                Some("shortcuts_add" | "launch_tracked_kill")
            )
        })
        .cloned()
        .collect()
}

/// delta `nile-progress-and-setup-bus-events-are-observer-calls`: the TS backend-bus events `gameStatusUpdate` and
/// `progressUpdate-<app>` are not sent (the renderer gets the message; the install observer gets the payload), and
/// `installAwaitingUser-<app>` is the install observer's awaiting call (the timeline keeps its name).
fn expected_timeline(case: &Value) -> Vec<Value> {
    case["timeline"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| {
            let text = entry.as_str().unwrap_or_default();
            text != "event gameStatusUpdate" && !text.starts_with("event progressUpdate-")
        })
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// One case
// ---------------------------------------------------------------------------------------------------------

fn base_path_of(case: &Value) -> String {
    let words = case["runnerCalls"][0]["commandParts"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    words
        .iter()
        .position(|w| w == "--base-path")
        .and_then(|at| words.get(at + 1))
        .and_then(Value::as_str)
        .unwrap_or("<HOME>/Games")
        .to_string()
}

async fn drive(
    name: &str,
    case: &Value,
    world: &World,
    ports: &gamelib_nile::setup::SetupPorts,
) -> Result<Value, String> {
    let host = RunnerHost::default();
    let ctx = &world.ctx;
    let args = || InstallArgs {
        app_name: APP.to_string(),
        path: world.roots.expand(&base_path_of(case)),
        platform_to_install: Some("Windows".to_string()),
        max_workers: None,
    };
    let status = |s: Result<gamelib_nile::game::Status, String>| s.map(|s| s.to_value());
    match case["entry"].as_str().unwrap_or_default() {
        "NileGame.install" => status(install(ctx, &host, &args(), ports).await),
        "NileGame.install, then NileGame.stop(false)" => {
            let installed = status(install(ctx, &host, &args(), ports).await)?;
            // The tracked kill the TS asked is the launch op's; the cancel of the run is `stop`, which finds none in flight.
            let _ = stop(ctx, APP);
            Ok(installed)
        }
        "NileGame.install (twice, on one manager)" => {
            let first = status(install(ctx, &host, &args(), ports).await)?;
            let second = status(install(ctx, &host, &args(), ports).await)?;
            Ok(json!({ "first": first, "second": second }))
        }
        "NileGame.update" => {
            // An update of a game whose folder is gone runs nothing.
            let folder = seeded_folder(case);
            let folder = folder
                .as_str()
                .ok_or_else(|| format!("{name}: no folder is seeded"))?;
            std::fs::create_dir_all(world.roots.expand(folder)).map_err(|e| e.to_string())?;
            status(update(ctx, &host, APP, None).await)
        }
        "NileGame.repair" => {
            let mut answer = repair(ctx, &host, APP).await?;
            if let Some(map) = answer.as_object_mut() {
                map.remove("fullCommand");
            }
            Ok(answer)
        }
        "NileGame.importGame" => {
            // `--path <folder>` is the recorded call's: the folder the oracle handed `importGame`.
            let folder = case["runnerCalls"][0]["commandParts"][2]
                .as_str()
                .ok_or_else(|| format!("{name}: the recording has no import folder"))?;
            let mut answer = nile_import(ctx, &host, APP, &world.roots.expand(folder)).await?;
            if let Some(map) = answer.as_object_mut() {
                map.remove("fullCommand");
            }
            Ok(answer)
        }
        other => Err(format!("{name}: an entry of {other:?}")),
    }
}

async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let world = world(name, case, script_of(name, case)?)?;
    let spawns = spawns_of(name, world.recorder.clone());
    let ports = ports(Arc::new(Steps::inert()), spawns.clone());

    let before = snapshot_files(&world.ctx.paths.nile_config);
    let answer = drive(name, case, &world, &ports).await?;
    settle(&world.ctx);

    let (awaiting, progress) = expected_frames(case);
    let expect = Expect {
        log: expected_log(name, case),
        rust: expected_rust(case),
        timeline: expected_timeline(case),
        awaiting,
        progress,
    };
    let case = expected_case(name, case);
    compare_install_style(name, &case, &world, &spawns, &before, &answer, expect)
}

async fn replay_cases(cases: &[(String, Value)]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in cases {
        if !selected(name) {
            continue;
        }
        replay_case(name, case).await?;
        compared += 1;
    }
    Ok(compared)
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_manifest_counts_the_cases_on_disk() {
    let dir = golden_dir("install");
    let (count, floor) = manifest_of(&dir);
    assert_eq!(count, golden_cases("install").len());
    assert_eq!(count, floor);
    assert_eq!(count, INSTALL_REPLAY_FLOOR);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn golden_install_replays_every_case_in_one_family_at_the_floor() {
    let cases = golden_cases("install");
    let compared = replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    let floor = if ONLY.is_some() {
        1
    } else {
        INSTALL_REPLAY_FLOOR
    };
    assert_floor("golden/install replay", compared, floor);
}

#[test]
fn deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("install").join("deltas.json"));
    let Ok(bytes) = bytes else {
        assert!(
            ONLY.is_some(),
            "deltas.json exists once the whole family replays"
        );
        return;
    };
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = file.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = DELTAS.to_vec();
    want.sort_unstable();
    assert_eq!(
        keys, want,
        "deltas.json and the replay name the same deltas"
    );
    for (key, reason) in file {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key}: a delta carries its reason"
        );
    }
}

fn edited(case: &Value, edit: impl FnOnce(&mut Value)) -> Value {
    let mut copy = case.clone();
    edit(&mut copy);
    copy
}

#[tokio::test]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("install");
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "install-real--darwin")
        .expect("the tracer case is on disk");
    let mut failing: BTreeMap<&str, Value> = BTreeMap::new();
    failing.insert(
        "result",
        edited(case, |c| c["result"]["returned"]["status"] = json!("abort")),
    );
    failing.insert(
        "commandParts",
        edited(case, |c| {
            c["runnerCalls"][0]["commandParts"][0] = json!("update")
        }),
    );
    failing.insert("progress", edited(case, |c| c["progress"][3] = json!({})));
    failing.insert("log", edited(case, |c| c["log"][0] = json!("INFO Nile: x")));
    failing.insert(
        "files.filesWritten",
        edited(case, |c| c["files"]["filesWritten"] = json!({})),
    );
    for (field, edit) in failing {
        let error = replay_case(name, &edit)
            .await
            .expect_err("an edited case does not replay");
        assert!(
            error.starts_with(&format!("{name}: ")) && error.contains(field),
            "{field}: {error}"
        );
    }
}
