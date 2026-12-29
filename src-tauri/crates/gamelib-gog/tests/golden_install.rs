//! The Rust replay of the `install--` and `update--` cases of `golden/install` (92-11 recorded them from the real
//! `GOGGame.install` and `GOGGame.update`, D-13, D-15), through `gamelib_gog::game::{install, update}` over the rig in
//! `install_golden/mod.rs`.
//!
//! **The partition.** 92-16 replays `setup--` and `redist--` (`golden_setup.rs`), 92-21 `install--` and `update--`, 92-23 the rest
//! (`repair--`, `import--`, `move--`, `uninstall--`: the lifecycle replay at the end of this file, over the same rig); a case with
//! another prefix fails naming it, so a case cannot fall between the plans.
//!
//! **What a case compares**, each against the recording and named in the failure: the answer (`result.returned`); every gogdl
//! call (the decoded command, so the order of its words is the builder's alone, the runner, the environment, the sanitizer, the
//! abort id, the log message prefix, the game's log writer); the renderer's `progressUpdate` and `gameStatusUpdate` frames and
//! the other frames it was pushed (`bus`); the log lines (the `Gog` prefix); `installed.json` after; the files under the
//! install folder and the gogdl config folder; the ordered timeline; and, for a Windows build, the elevated spawns, the
//! dialogs, the notifications and the awaiting-user calls.
//!
//! **Deltas** (`golden/install/deltas.json`, each held to its cases below):
//! - `gog-install-post-steps-run-in-ts`: `addShortcuts` and `checkInstalledMacArch` stay in the TS caller (Decision 3), so the
//!   recording's two timeline markers are not Rust's.
//! - `gog-progress-bus-events-are-observer-calls`: the TS emitted `progressUpdate-<app>` on its backend bus; Rust hands the same
//!   payload to the install observer, compared here to equal the `progressUpdate` it goes with.
//! - the fixes of Task 3 (each its own key, in [`DELTAS`] with the cases it names, applied by [`expected_case`]), and the parser's own deltas (`golden/parsers/deltas.json`, read through
//!   `parser_deltas`): a case whose real transcript a parser delta names is compared to what the parser sends over that same
//!   transcript, not to the TS recording.
//!
//! Replay-side facts that are not behaviour: the recording's installed-store `set` markers are dropped from both timelines
//! (`withdraw_install_after_setup_failure` writes the store without a library event; the store itself is compared as
//! `installed.after`), and a recorded CDN failure line quotes the oracle's unscripted-request text where Rust writes the axios
//! category (`gog-update-cdn-failure-logs-the-axios-category`, 92-19), and a recorded install-info parse failure quotes V8's
//! excerpt where Rust writes the stdout length (`gog-install-info-parse-failure-logs-length-only`, 92-19): the lines are
//! compared up to the part those deltas change.
//!
//! The floor ([`INSTALL_FAMILY_FLOOR`]) is the measured count of what this file compares. A tempdir copy of a case with one
//! field edited fails naming the case and the field.
#![cfg(feature = "harness")]

mod argv_decode;
mod install_golden;
mod parser_deltas;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gamelib_gog::command::GogdlCommand;
use gamelib_gog::game::import::import_game;
use gamelib_gog::game::install::install;
use gamelib_gog::game::move_install::move_install;
use gamelib_gog::game::repair::repair;
use gamelib_gog::game::uninstall::{uninstall, RemovalInputs};
use gamelib_gog::game::update::update;
use gamelib_gog::game::{InstallArgs, InstallPorts, Status, UpdateOverwrites};
use gamelib_gog::parse::progress::{Action, ProgressState, ResumeBaselines};
use gamelib_gog::stores::{store, GogStore};
use gamelib_gog::testing::{
    assert_floor, elevated_line_without_path, golden_cases_in, golden_dir, host_form,
    host_form_value, plain_root, HOST_WINDOWS, PATH_PLACEHOLDERS,
};
use gamelib_launch::move_install::scripted::{MoveCall, ScriptedMover, ScriptedRun};
use gamelib_launch::move_install::scrub_paths;
use gamelib_launch::move_install::{MoveFuture, MoveSpawner, OnData, RunOutcome, StartFailure};
use gamelib_launch::runner::call_runner::{join_path, RunnerCallArgs};
use gamelib_launch::runner::sanitize::LogSanitizer;
use install_golden::{
    build_world, english, layout_of, owner_of, replies_of, set_mode, LifecycleMover, Owner,
    Recorder, Roots, ScriptedSteps, World, ACCESS_SENTINEL, APP, BRANCH_SENTINEL, MAC_FOLDER,
    REFRESH_SENTINEL,
};
use serde_json::{json, Map, Value};

/// What this file compares, measured: the fifteen `install--` cases and the ten `update--` cases.
const INSTALL_FAMILY_FLOOR: usize = 25;

/// The delta keys of `golden/install/deltas.json` this file holds, with the cases each names (`None`: a fact of every case).
/// The file holds these keys and the two of 92-16 (`gog-required-redist-sorted-scan`, `gog-setup-bus-events-are-observer-calls`).
const DELTAS: &[(&str, &[&str])] = &[
    ("gog-install-post-steps-run-in-ts", &[]),
    ("gog-progress-bus-events-are-observer-calls", &[]),
    (
        "gog-update-abort-answers-abort",
        &["update--darwin--aborted"],
    ),
    (
        "gog-install-folder-name-error-says-why",
        &["install--darwin--folder-name-empty"],
    ),
    ("gog-install-refuses-an-app-in-flight", &[]),
    (
        "gog-run-without-proof-is-unconfirmed",
        &[
            "install--darwin--capture-title",
            "install--darwin--dlcs-build-workers",
            "install--darwin--private-branch-password",
            "install--darwin--resumed",
            "install--darwin--windows-build",
            "install--win32--setup-ok",
            "update--darwin--capture-title",
            "update--darwin--dlcs-emptied",
            "update--darwin--installed-dlcs-kept",
            "update--darwin--overwrites",
        ],
    ),
    (
        "gog-update-keeps-the-installed-branch",
        &["update--darwin--installed-dlcs-kept"],
    ),
    ("gog-update-clears-the-resume-baseline", &[]),
    (
        "gog-resume-baseline-outlives-the-process",
        &["install--darwin--interrupted"],
    ),
    ("gog-install-language-defaults-to-en-us", &[]),
    (
        "gog-install-records-the-branch",
        &[
            "install--darwin--dlcs-build-workers",
            "install--darwin--private-branch-password",
        ],
    ),
    // No recorded case reaches the arm; `an_update_whose_setup_fails_still_answers_done_and_warns` holds it.
    ("gog-update-setup-failure-is-a-warning", &[]),
    ("gog-update-dlc-uninstallers-scanned-in-name-order", &[]),
    // The `Running elevated` line of the Windows setup (the replay of `golden_setup.rs` holds the `setup--win32--` cases and the
    // lifecycle replay below the `uninstall--win32--` and `move--win32--` ones): `expected_case` need not change, the line is
    // compared through `elevated_line_without_path`.
    (
        "gog-elevated-log-names-no-path",
        &[
            "install--win32--setup-failure-withdrawal",
            "install--win32--setup-ok",
        ],
    ),
];

/// The recorded case as Rust is expected to answer it: the recording with each fix of this plan that names the case applied
/// (D-13, fix as you go; every other case, and every other facet of these, still equals the recording).
fn expected_case(name: &str, golden: &Value) -> Value {
    let mut case = golden.clone();
    let named = |key: &str| {
        DELTAS
            .iter()
            .any(|(k, cases)| *k == key && cases.contains(&name))
    };
    // `gog-update-abort-answers-abort`: the run the user ended answers `abort`, the TS answered `done`.
    if named("gog-update-abort-answers-abort") {
        case["result"]["returned"] = json!({ "status": "abort" });
    }
    // `gog-run-without-proof-is-unconfirmed`: these recordings hold no manifest write and no `Nothing to do` line.
    if named("gog-run-without-proof-is-unconfirmed") {
        case["result"]["returned"] = json!({ "status": "done", "unconfirmed": true });
    }
    // `gog-install-folder-name-error-says-why`: the answer carries the line the TS only logged.
    if named("gog-install-folder-name-error-says-why") {
        case["result"]["returned"] = json!({
            "status": "error",
            "error": "game info folder is undefined in GOG install"
        });
    }
    // `gog-install-records-the-branch`: the TS recorded no channel, so the next update went to the default one.
    if named("gog-install-records-the-branch") {
        let branch = case["input"]["branch"].clone();
        case["installed"]["after"][0]["branch"] = branch.clone();
        for frame in case["bus"].as_array_mut().into_iter().flatten() {
            if frame["args"][0]["install"].is_object() {
                frame["args"][0]["install"]["branch"] = branch.clone();
            }
        }
    }
    // `gog-update-keeps-the-installed-branch`: the install info is asked for the branch the game is on, and the record keeps
    // it; the TS asked for the default branch and wrote `branch: undefined` over it.
    if named("gog-update-keeps-the-installed-branch") {
        let words = case["runnerCalls"][2]["commandParts"]
            .as_array_mut()
            .expect("the install info call");
        words.push(json!("--branch"));
        words.push(json!("beta"));
        case["installed"]["after"][0]["branch"] = json!("beta");
        case["bus"][0]["args"][0]["install"]["branch"] = json!("beta");
    }
    case
}

/// The files Rust is expected to leave under the gogdl config folder: the recording's, and for a case
/// `gog-resume-baseline-outlives-the-process` names the saved size of its download. Not part of [`expected_case`]: the rig
/// reads the recorded listing to decide what it seeds.
fn expected_config_files(name: &str, case: &Value) -> Value {
    let mut files = case["disk"]["gogdlConfig"].clone();
    let named = DELTAS.iter().any(|(key, cases)| {
        *key == "gog-resume-baseline-outlives-the-process" && cases.contains(&name)
    });
    if named {
        files.as_array_mut().expect("a recorded listing").push(
            json!({ "path": "gamelib-resume-totals/1313144493", "bytes": "463270934".len() }),
        );
    }
    files
}

/// The two timeline markers of the TS-owned post steps.
const TS_ONLY_EVENTS: &[&str] = &["game.addShortcuts", "macArch.checkInstalledMacArch"];

/// The start of the Debug line both write for a manifest URL that failed.
const CDN_FAILURE_LINE: &str = "Failed to obtain manifest from CDN for ";
/// The start of the line both write for an unparseable `gogdl info` stdout.
const PARSE_FAILURE_LINE: &str = "Error when parsing JSON file on getInstallInfo ";

/// Whether two texts agree once both are in the host's path form (D-15, windows-latest run 49049417490): the recordings are
/// darwin runs replayed on every host, and on a Windows host the crate joins with `\\` where the recording has `/` after a
/// placeholder. On macOS and Linux this is the identity, so those legs stay byte-exact.
fn same_text_on_host(got: &str, want: &str) -> bool {
    host_form(got, PATH_PLACEHOLDERS, HOST_WINDOWS)
        == host_form(want, PATH_PLACEHOLDERS, HOST_WINDOWS)
}

/// Both sides through `host_form_value` with the one placeholder list. Failure text keeps the raw values.
fn same(case: &str, facet: &str, got: Value, want: Value) -> Result<(), String> {
    if host_form_value(&got, PATH_PLACEHOLDERS, HOST_WINDOWS)
        == host_form_value(&want, PATH_PLACEHOLDERS, HOST_WINDOWS)
    {
        Ok(())
    } else {
        Err(format!("{case}: {facet}: got {got}, recorded {want}"))
    }
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, without_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The call
// ---------------------------------------------------------------------------------------------------------

fn list_of(value: &Value) -> Option<Vec<String>> {
    value.as_array().map(|items| {
        items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    })
}

/// Runs the case's entry over the world.
async fn drive(world: &World, name: &str, case: &Value) -> Result<Status, String> {
    let input = &case["input"];
    let ports = world.ports();
    let host = world.host();
    match case["entry"].as_str() {
        Some("GOGGame.install") => {
            let args = InstallArgs {
                app_name: world.app.to_string(),
                path: world.games_root().to_string_lossy().into_owned(),
                platform_to_install: input["platformToInstall"]
                    .as_str()
                    .ok_or("a platformToInstall")?
                    .to_string(),
                // The oracle's `installArgs` always named the (empty) DLC list.
                install_dlcs: list_of(&input["installDlcs"]).or_else(|| Some(Vec::new())),
                install_language: input["installLanguage"].as_str().map(str::to_string),
                build: input["build"].as_str().map(str::to_string),
                branch: input["branch"].as_str().map(str::to_string),
            };
            install(&world.ctx, &host, &args, &ports).await
        }
        Some("GOGGame.update") => {
            let wanted = ["build", "branch", "language", "dlcs", "dependencies"];
            let overwrites =
                wanted
                    .iter()
                    .any(|key| input.get(key).is_some())
                    .then(|| UpdateOverwrites {
                        build: input["build"].as_str().map(str::to_string),
                        branch: input["branch"].as_str().map(str::to_string),
                        language: input["language"].as_str().map(str::to_string),
                        dlcs: list_of(&input["dlcs"]),
                        dependencies: list_of(&input["dependencies"]),
                    });
            let app = input["app"].as_str().unwrap_or(world.app);
            update(&world.ctx, &host, app, overwrites.as_ref(), &ports).await
        }
        other => Err(format!("{name}: an entry of {other:?}")),
    }
}

// ---------------------------------------------------------------------------------------------------------
// What the parser sends over a transcript a parser delta names
// ---------------------------------------------------------------------------------------------------------

/// The updates and log lines the parser sends over the case's real download or update transcript, when a delta of
/// `golden/parsers/deltas.json` names that transcript's parser case (`None`: the recording holds).
struct ParserExpectation {
    payloads: Vec<Value>,
    lines: Vec<String>,
}

fn parser_expectation(
    world: &World,
    name: &str,
    case: &Value,
) -> Result<Option<ParserExpectation>, String> {
    let action = match case["entry"].as_str() {
        Some("GOGGame.install") => Action::Installing,
        _ => Action::Updating,
    };
    for (reply, (facts, _)) in replies_of(name, case)?.into_iter().zip(&world.replies) {
        let Some((id, word)) = facts else { continue };
        if !parser_deltas::any_names(&format!("progress--{id}--{word}")) {
            continue;
        }
        let mut state = ProgressState::new();
        let mut baselines = ResumeBaselines::new();
        state.begin_run(action);
        let mut outcomes = Vec::new();
        for (pipe, text) in &reply.chunks {
            outcomes.push(state.on_pipe_chunk(action, *pipe, text, &mut baselines, world.app));
        }
        outcomes.extend(state.finish_run(action, &mut baselines, world.app));
        let mut payloads = Vec::new();
        let mut lines = Vec::new();
        for outcome in &outcomes {
            if let Some(payload) = outcome.payload(world.app) {
                payloads.push(payload);
                lines.extend(outcome.log_line(world.title));
            }
        }
        return Ok(Some(ParserExpectation { payloads, lines }));
    }
    Ok(None)
}

// ---------------------------------------------------------------------------------------------------------
// Comparing
// ---------------------------------------------------------------------------------------------------------

/// A recorded tail's words with the sentinel tokens shown as the recording shows them.
fn shown(words: &[String]) -> Vec<String> {
    words
        .iter()
        .map(|w| {
            if [BRANCH_SENTINEL, ACCESS_SENTINEL, REFRESH_SENTINEL].contains(&w.as_str()) {
                "<TOKEN>".to_string()
            } else {
                w.clone()
            }
        })
        .collect()
}

fn check_call(
    name: &str,
    at: usize,
    args: &RunnerCallArgs,
    recorded: &Value,
    world: &World,
) -> Result<(), String> {
    let field = |f: &str| format!("runnerCalls[{at}].{f}");
    let roots = &world.roots;
    let words: Vec<String> = args
        .command_parts
        .iter()
        .map(|w| roots.normalise(w))
        .collect();
    let want_words: Vec<String> = recorded["commandParts"]
        .as_array()
        .ok_or("commandParts")?
        .iter()
        .map(|w| w.as_str().unwrap_or_default().to_string())
        .collect();
    if words.len() < 3 || want_words.len() < 3 {
        return Err(format!("{name}: {}: too few words", field("commandParts")));
    }
    same(
        name,
        &field("commandParts[0..2]"),
        json!(words[..2]),
        json!(want_words[..2]),
    )?;
    // The decoded command: the order of the words is the builder's alone.
    let got: GogdlCommand = argv_decode::decode(name, &shown(&words[2..]))?;
    let want: GogdlCommand = argv_decode::decode(name, &want_words[2..])?;
    if got != want && !same_text_on_host(&format!("{got:?}"), &format!("{want:?}")) {
        return Err(format!(
            "{name}: {}: got {got:?}, recorded {want:?}",
            field("command")
        ));
    }
    // The password is `<TOKEN>` in the recording: both sides decoded it as that, so a missing one is a difference above.
    let runner = &args.runner;
    same(
        name,
        &field("runner"),
        json!({
            "name": runner.name.as_str(),
            "bin": runner.bin,
            "dir": runner.dir.as_deref().map(|d| roots.normalise(d)),
            "logPrefix": runner.log_prefix,
        }),
        recorded["runner"].clone(),
    )?;
    let env: Vec<Value> = args
        .env
        .0
        .iter()
        .map(|(k, v)| json!([k, roots.normalise(v)]))
        .collect();
    same(
        name,
        &field("env"),
        Value::Array(env),
        recorded["env"].clone(),
    )?;
    same(
        name,
        &field("logSanitizer"),
        match args.log_sanitizer {
            Some(LogSanitizer::GogAuth) => json!("gogAuth"),
            None => Value::Null,
            Some(_) => json!("another sanitizer"),
        },
        recorded.get("logSanitizer").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("abortId"),
        json!(args.abort_id),
        recorded.get("abortId").cloned().unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("logMessagePrefix"),
        json!(args.log_message_prefix),
        recorded
            .get("logMessagePrefix")
            .cloned()
            .unwrap_or(Value::Null),
    )?;
    same(
        name,
        &field("observe"),
        json!(args.observe),
        json!(recorded["observe"].as_bool().unwrap_or(false)),
    )?;
    same(
        name,
        &field("skipErrorHandler"),
        json!(args.skip_error_handler),
        json!(recorded["skipErrorHandler"].as_bool().unwrap_or(false)),
    )?;
    // The caller's own log writers (the runner's is the call's, and is not compared).
    let targets = |list: Vec<Value>| -> Vec<Value> {
        list.into_iter()
            .map(without_nulls)
            .filter(|t| t["target"]["kind"] != json!("runner"))
            .collect()
    };
    let got_targets = targets(
        args.log_targets
            .iter()
            .map(|t| serde_json::to_value(t).unwrap())
            .collect(),
    );
    let want_targets = targets(
        recorded["logTargets"]
            .as_array()
            .cloned()
            .unwrap_or_default(),
    );
    same(
        name,
        &field("logTargets"),
        Value::Array(got_targets),
        Value::Array(want_targets),
    )
}

/// One walk of a folder as the oracle listed it: relative paths with `/`, each folder's entries in name order, the size of
/// each file.
fn listing(root: &Path) -> Vec<Value> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<Value>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let mut names: Vec<String> = read
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            let full = dir.join(&name);
            let meta = std::fs::metadata(&full).unwrap();
            if meta.is_dir() {
                walk(root, &full, out);
            } else {
                let relative = full.strip_prefix(root).unwrap().to_string_lossy();
                out.push(json!({ "path": relative.replace('\\', "/"), "bytes": meta.len() }));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

/// The text a recorded log line says where a delta of 92-19 changes the rest of it.
fn log_text(text: &str) -> String {
    if text.starts_with(CDN_FAILURE_LINE) {
        return text.split(", ignoring").next().unwrap_or(text).to_string();
    }
    if text.starts_with(PARSE_FAILURE_LINE) {
        return PARSE_FAILURE_LINE.to_string();
    }
    text.to_string()
}

/// The recorded timeline, as Rust writes it: the TS-owned markers and the store `set` markers dropped, a notification's or a
/// dialog's key as the English it says.
fn recorded_timeline(
    case: &Value,
    title: &str,
    progress: Option<&ParserExpectation>,
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut replaced = false;
    for event in case["timeline"].as_array().into_iter().flatten() {
        let Some(text) = event.as_str() else { continue };
        if TS_ONLY_EVENTS.contains(&text) || text.starts_with("store.installedGamesStore.set") {
            continue;
        }
        if text.starts_with("frontend progressUpdate") {
            if let Some(progress) = progress {
                if !replaced {
                    replaced = true;
                    let status = text.trim_start_matches("frontend progressUpdate");
                    for _ in &progress.payloads {
                        out.push(json!(format!("frontend progressUpdate{status}")));
                    }
                }
                continue;
            }
        }
        out.push(match text.split_once(' ') {
            Some((kind @ ("notification" | "dialog"), key)) => {
                json!(format!("{kind} {}", english(key, title)))
            }
            _ => event.clone(),
        });
    }
    out
}

/// One case.
async fn replay_case(name: &str, golden: &Value) -> Result<(), String> {
    let case = &expected_case(name, golden);
    let world = build_world(name, case)?;
    let status = drive(&world, name, case).await;
    let roots = &world.roots;
    let title = world.title;
    let progress = parser_expectation(&world, name, case)?;

    // The answer.
    let got = match &status {
        Ok(status) => status.to_value(),
        Err(text) => return Err(format!("{name}: result: the op rejected with {text}")),
    };
    same(name, "result", got, case["result"]["returned"].clone())?;

    // The gogdl calls.
    let calls = world.runner.calls.lock().unwrap().clone();
    let recorded_calls = case["runnerCalls"].as_array().ok_or("runnerCalls")?;
    same(
        name,
        "runnerCalls (count)",
        json!(calls.len()),
        json!(recorded_calls.len()),
    )?;
    for (at, (call, recorded)) in calls.iter().zip(recorded_calls).enumerate() {
        check_call(name, at, call, recorded, &world)?;
    }

    // The renderer's frames.
    let frames = world.recorder.frames.lock().unwrap().clone();
    let merged = |channel: &str, args: &[Value]| {
        let mut frame = args[0].as_object().cloned().unwrap_or_default();
        frame.insert("channel".to_string(), json!(channel));
        Value::Object(frame)
    };
    let got_status: Vec<Value> = frames
        .iter()
        .filter(|(channel, _)| channel == "progressUpdate" || channel == "gameStatusUpdate")
        .map(|(channel, args)| merged(channel, args))
        .collect();
    let mut want_status: Vec<Value> = Vec::new();
    let mut replaced = false;
    for frame in case["statusUpdates"].as_array().into_iter().flatten() {
        if let (Some(progress), true) = (&progress, frame["channel"] == json!("progressUpdate")) {
            if !replaced {
                replaced = true;
                for payload in &progress.payloads {
                    want_status.push(merged("progressUpdate", std::slice::from_ref(payload)));
                }
            }
            continue;
        }
        want_status.push(frame.clone());
    }
    same(
        name,
        "statusUpdates",
        Value::Array(got_status),
        Value::Array(want_status),
    )?;
    let got_bus: Vec<Value> = frames
        .iter()
        .filter(|(channel, _)| channel != "progressUpdate" && channel != "gameStatusUpdate")
        .map(|(channel, args)| json!({ "channel": channel, "args": roots.normalise_value(&Value::Array(args.clone())) }))
        .collect();
    same(name, "bus", Value::Array(got_bus), case["bus"].clone())?;

    // The install observer's payloads are the `progressUpdate` payloads (delta `gog-progress-bus-events-are-observer-calls`).
    let observed_progress = world.recorder.observed_progress.lock().unwrap().clone();
    let updates: Vec<Value> = frames
        .iter()
        .filter(|(channel, _)| channel == "progressUpdate")
        .map(|(_, args)| args[0].clone())
        .collect();
    same(
        name,
        "observed progress",
        Value::Array(observed_progress),
        Value::Array(updates),
    )?;

    // The log lines, in order: the `Gog` prefix (what the recording holds with another prefix is another module's).
    let got_logs: Vec<Value> = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, prefix, _)| prefix == "Gog")
        .map(|(level, _, text)| json!([level, log_text(&roots.normalise(text))]))
        .collect();
    let mut want_logs: Vec<Value> = Vec::new();
    let mut replaced = false;
    for line in case["logs"].as_array().into_iter().flatten() {
        if line["prefix"] != json!("Gog") {
            continue;
        }
        let text = line["text"].as_str().unwrap_or_default();
        if let (Some(progress), true) = (&progress, text.starts_with("Progress for ")) {
            if !replaced {
                replaced = true;
                for derived in &progress.lines {
                    want_logs.push(json!(["info", derived]));
                }
            }
            continue;
        }
        want_logs.push(json!([
            line["level"],
            log_text(&elevated_line_without_path(text))
        ]));
    }
    same(
        name,
        "logs",
        Value::Array(got_logs),
        Value::Array(want_logs),
    )?;

    // The installed store after.
    let installed = match store(&world.ctx, GogStore::Installed)
        .ok()
        .and_then(|s| s.get("installed"))
    {
        Some(list) => roots.normalise_value(&list.to_value()),
        None => json!([]),
    };
    same(
        name,
        "installed.after",
        installed,
        case["installed"]["after"].clone(),
    )?;

    // The files.
    same(
        name,
        "disk.install",
        Value::Array(listing(&world.games_root())),
        case["disk"]["install"].clone(),
    )?;
    same(
        name,
        "disk.gogdlConfig",
        Value::Array(listing(&world.ctx.paths.gogdl_config_path)),
        expected_config_files(name, case),
    )?;

    // The timeline.
    let got_timeline: Vec<Value> = world
        .recorder
        .timeline
        .lock()
        .unwrap()
        .iter()
        .filter(|e| !e.starts_with("store.installedGamesStore.set"))
        .map(|e| json!(e))
        .collect();
    same(
        name,
        "timeline",
        Value::Array(got_timeline),
        Value::Array(recorded_timeline(case, title, progress.as_ref())),
    )?;

    // A Windows build: the elevated spawns, the dialogs, the notifications and the awaiting-user calls.
    let want_spawns: Vec<Value> = case["spawns"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| json!({ "command": s["command"], "args": s["args"], "options": s["options"], "script": s["script"] }))
        .collect();
    let got_spawns: Vec<Value> = world
        .spawn
        .calls
        .lock()
        .unwrap()
        .iter()
        .map(|(args, cwd)| spawn_value(roots, args, cwd))
        .collect();
    same(
        name,
        "spawns",
        Value::Array(got_spawns),
        Value::Array(want_spawns.clone()),
    )?;
    let got_dialogs: Vec<Value> = world
        .dialogs
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|(title, message, buttons, answer)| {
            json!({ "title": title, "message": message, "buttons": buttons, "answered": answer })
        })
        .collect();
    let said = |value: &Value| json!(english(value.as_str().unwrap_or_default(), title));
    let want_dialogs: Vec<Value> = case["dialogs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            json!({
                "title": said(&d["title"]),
                "message": said(&d["message"]),
                "buttons": d["buttons"].as_array().into_iter().flatten().map(said).collect::<Vec<_>>(),
                "answered": d["answered"],
            })
        })
        .collect();
    same(
        name,
        "dialogs",
        Value::Array(got_dialogs),
        Value::Array(want_dialogs),
    )?;
    let got_notices: Vec<Value> = world
        .recorder
        .notices
        .lock()
        .unwrap()
        .iter()
        .map(|(title, body)| json!({ "title": title, "body": body }))
        .collect();
    let want_notices: Vec<Value> = case["notifications"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| json!({ "title": said(&n["title"]), "body": said(&n["body"]) }))
        .collect();
    same(
        name,
        "notifications",
        Value::Array(got_notices),
        Value::Array(want_notices),
    )?;
    let want_awaiting: Vec<bool> = if want_spawns.is_empty() {
        Vec::new()
    } else {
        vec![true, false]
    };
    same(
        name,
        "awaiting",
        json!(world.recorder.awaiting.lock().unwrap().clone()),
        json!(want_awaiting),
    )?;

    world
        .replay
        .finish()
        .map_err(|e| format!("{name}: http: {e}"))?;
    Ok(())
}

/// The encoded script of an elevated launch's argv: the `-EncodedCommand` word of the statement.
fn encoded_of(statement: &str) -> Option<&str> {
    let (_, rest) = statement.split_once("'-EncodedCommand','")?;
    rest.split_once('\'').map(|(encoded, _)| encoded)
}

fn base64_decode(text: &str) -> Vec<u8> {
    let value = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            _ => 63,
        }
    };
    let bytes: Vec<u8> = text.bytes().filter(|c| *c != b'=').collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= value(*c) << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

fn decoded_script(encoded: &str) -> Vec<String> {
    let raw = base64_decode(encoded);
    let units: Vec<u16> = raw
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16(&units)
        .unwrap()
        .split('\n')
        .map(str::to_string)
        .collect()
}

/// One elevated launch as the recording writes it: argv with the encoded script as `<ENCODED>`, the decoded script, the options.
fn spawn_value(roots: &install_golden::Roots, args: &[String], cwd: &Option<String>) -> Value {
    let statement = args.get(3).cloned().unwrap_or_default();
    let encoded = encoded_of(&statement).unwrap_or_default().to_string();
    let shown: Vec<String> = args
        .iter()
        .map(|word| {
            if encoded.is_empty() {
                word.clone()
            } else {
                word.replace(&encoded, "<ENCODED>")
            }
        })
        .collect();
    let mut options = Map::new();
    options.insert("windowsHide".to_string(), json!(true));
    if let Some(cwd) = cwd {
        options.insert("cwd".to_string(), json!(cwd));
    }
    roots.normalise_value(&json!({
        "command": "powershell",
        "args": shown,
        "options": options,
        "script": if encoded.is_empty() { Value::Null } else { json!(decoded_script(&encoded)) },
    }))
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

/// Replays every case of `dir` this plan owns; the count compared.
async fn replay_dir(dir: &Path) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in golden_cases_in(dir) {
        if owner_of(&name) != Some(Owner::P92_21) {
            continue;
        }
        replay_case(&name, &case).await?;
        compared += 1;
    }
    Ok(compared)
}

#[tokio::test(start_paused = true)]
async fn golden_install_replays_every_install_and_update_case_to_the_floor() {
    let compared = replay_dir(&golden_dir("install"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_floor("golden/install", compared, INSTALL_FAMILY_FLOOR);
    assert_eq!(
        compared, INSTALL_FAMILY_FLOOR,
        "the floor is the measured count"
    );
}

/// A file with a prefix no plan owns fails naming it: the partition has no gap, and the counts are the manifest's.
#[test]
fn golden_install_partition_names_every_file() {
    let dir = golden_dir("install");
    let mut counts = [0usize; 3];
    let cases = golden_cases_in(&dir);
    for (name, _) in &cases {
        match owner_of(name) {
            Some(Owner::P92_16) => counts[0] += 1,
            Some(Owner::P92_21) => counts[1] += 1,
            Some(Owner::P92_23) => counts[2] += 1,
            None => panic!("{name}: a case no plan owns"),
        }
    }
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.join("MANIFEST.json")).unwrap()).unwrap();
    assert_eq!(
        counts.iter().sum::<usize>() as u64,
        manifest["count"].as_u64().unwrap(),
        "the owners together are the manifest's count"
    );
    assert_eq!(counts[1], INSTALL_FAMILY_FLOOR);
    assert_eq!(counts[2], LIFECYCLE_FLOOR);
}

/// `deltas.json` holds the keys this file names (and the keys of the other plans' replays), each with a reason.
#[test]
fn golden_install_deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("install").join("deltas.json")).expect("deltas.json");
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    for (key, _) in DELTAS.iter().chain(LIFECYCLE_DELTAS) {
        let reason = file
            .get(*key)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("{key}: not in deltas.json"));
        assert!(reason.len() > 80, "{key}: a delta without a reason");
    }
}

/// A case file, the edit to make to it, and the facet the failure must name.
type EditCase<'a> = (&'a str, Box<dyn Fn(&mut Value)>, &'a str);

/// A tempdir copy of a case with one recorded field edited fails naming the case and the field.
#[tokio::test(start_paused = true)]
async fn golden_install_replay_of_an_edited_copy_fails_naming_the_case_and_the_field() {
    let source = golden_dir("install");
    let edits: Vec<EditCase> = vec![
        (
            "install--darwin--capture-title",
            Box::new(|case| case["installed"]["after"][0]["install_size"] = json!("2 B")),
            "installed.after",
        ),
        (
            "install--darwin--download-error",
            Box::new(|case| case["result"]["returned"]["error"] = json!("another text")),
            "result",
        ),
        (
            "update--darwin--overwrites",
            Box::new(|case| case["runnerCalls"][1]["commandParts"][9] = json!("--path-x")),
            "runnerCalls",
        ),
        (
            "install--win32--setup-ok",
            Box::new(|case| case["timeline"][9] = json!("gap:2999")),
            "timeline",
        ),
    ];
    for (name, edit, facet) in edits {
        let dir = tempfile::tempdir().unwrap();
        let mut case: Value =
            serde_json::from_slice(&std::fs::read(source.join(format!("{name}.json"))).unwrap())
                .unwrap();
        edit(&mut case);
        std::fs::write(
            dir.path().join(format!("{name}.json")),
            serde_json::to_vec(&case).unwrap(),
        )
        .unwrap();
        let (_, edited) = golden_cases_in(dir.path())
            .into_iter()
            .find(|(n, _)| n == name)
            .unwrap();
        let error = replay_case(name, &edited)
            .await
            .expect_err("an edited case replays");
        assert!(error.starts_with(&format!("{name}: {facet}")), "{error}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// An app in flight (`gog-install-refuses-an-app-in-flight`)
// ---------------------------------------------------------------------------------------------------------

/// A runner that answers `auth` at once and holds every other run until it is opened, then fails it.
struct HoldRunner {
    started: std::sync::atomic::AtomicUsize,
    open: std::sync::atomic::AtomicBool,
}

impl gamelib_gog::runner::GogRunner for HoldRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a gamelib_launch::runner::call_runner::RunnerHost,
        _sink: std::sync::Arc<dyn gamelib_launch::runner::stream::OutputSink>,
    ) -> gamelib_gog::runner::SeamFuture<'a, gamelib_launch::runner::call_runner::ExecResult> {
        use std::sync::atomic::Ordering;
        Box::pin(async move {
            let done = |stdout: &str, error: Option<&str>| {
                gamelib_launch::runner::call_runner::ExecResult {
                    stdout: stdout.to_string(),
                    stderr: String::new(),
                    full_command: String::new(),
                    error: error.map(str::to_string),
                    abort: None,
                }
            };
            if args.command_parts.get(2).map(String::as_str) == Some("auth") {
                return done(
                    r#"{"access_token":"t","expires_in":3600,"token_type":"bearer","scope":"","session_id":"s","refresh_token":"r","user_id":"u","loginType":0}"#,
                    None,
                );
            }
            self.started.fetch_add(1, Ordering::SeqCst);
            while !self.open.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            done("", Some("Process exited with code 1"))
        })
    }
}

/// Waits until `n` runs have started on the runner.
async fn wait_started(hold: &HoldRunner, n: usize) {
    for _ in 0..2000 {
        if hold.started.load(std::sync::atomic::Ordering::SeqCst) >= n {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("{n} runs never started");
}

/// An install or update of an app whose install or update is in flight answers `<op>:already-running` and starts no run; two
/// apps run side by side; once the first run has ended the app can be installed again (the claim is given back).
#[tokio::test]
async fn an_app_in_flight_is_refused_and_two_apps_run_side_by_side() {
    use std::sync::atomic::Ordering;
    let golden = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(name, _)| name == "install--darwin--capture-title")
        .unwrap()
        .1;
    let world = build_world("install--darwin--capture-title", &golden).unwrap();
    let hold = std::sync::Arc::new(HoldRunner {
        started: std::sync::atomic::AtomicUsize::new(0),
        open: std::sync::atomic::AtomicBool::new(false),
    });
    let ctx = world.ctx.clone().with_runner(hold.clone());
    let ports = world.ports();
    let host = world.host();
    let args = |app: &str| InstallArgs {
        app_name: app.to_string(),
        path: world.games_root().to_string_lossy().into_owned(),
        platform_to_install: "Mac".to_string(),
        install_dlcs: None,
        install_language: Some("en-US".to_string()),
        build: None,
        branch: None,
    };
    let capture = args("1313144493");
    let bloody = args("1542190742");
    let first = install(&ctx, &host, &capture, &ports);
    let driver = async {
        wait_started(&hold, 1).await;
        // The same app: an install and an update are both refused, and neither starts a run.
        let again = install(&ctx, &host, &capture, &ports).await;
        assert_eq!(again, Err("gog_install:already-running".to_string()));
        let updated = update(&ctx, &host, "1313144493", None, &ports).await;
        assert_eq!(updated, Err("gog_update:already-running".to_string()));
        assert_eq!(
            hold.started.load(Ordering::SeqCst),
            1,
            "a refusal starts no run"
        );
        // Another app runs beside it.
        let other = install(&ctx, &host, &bloody, &ports);
        let release = async {
            wait_started(&hold, 2).await;
            hold.open.store(true, Ordering::SeqCst);
        };
        let (other, ()) = tokio::join!(other, release);
        other
    };
    let (first, other) = tokio::join!(first, driver);
    let failed = Ok(Status::error(Some(
        "Process exited with code 1".to_string(),
    )));
    assert_eq!(first, failed);
    assert_eq!(other, failed);
    // The claim was given back: the app is installed again (the run is open now and fails at once).
    let third = install(&ctx, &host, &capture, &ports).await;
    assert_eq!(third, failed);
}

/// A finished update and a failed one clear the resume baseline the run folded (`gog-update-clears-the-resume-baseline`): the
/// baseline belongs to a pause and its resume, and an update that ran to its end is neither (an aborted one keeps it, as an
/// aborted install does: `install_stub.rs`).
#[tokio::test(start_paused = true)]
async fn a_finished_or_failed_update_clears_the_resume_baseline() {
    use gamelib_gog::progress_sink::progress_for;
    let name = "update--darwin--capture-title";
    let golden = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1;
    // Finished.
    let world = build_world(name, &golden).unwrap();
    assert_eq!(drive(&world, name, &golden).await, Ok(unconfirmed()));
    assert_eq!(progress_for(&world.ctx).baseline(world.app), None);
    assert_eq!(progress_for(&world.ctx).saved_total(world.app), None);

    // Failed: the same output, then the exit. The saved total stays, for a retry that continues the update (G-93-1).
    let mut failing = golden.clone();
    failing["reply"][1]["exit"]["code"] = json!(1);
    let world = build_world(name, &failing).unwrap();
    assert_eq!(drive(&world, name, &failing).await, Ok(Status::error(None)));
    assert_eq!(progress_for(&world.ctx).baseline(world.app), None);
    assert!(progress_for(&world.ctx).saved_total(world.app).is_some());
}

/// An install that names no language asks gogdl for `en-US` and records it (`gog-install-language-defaults-to-en-us`): the TS
/// handed gogdl the text `undefined`.
#[tokio::test(start_paused = true)]
async fn an_install_with_no_language_asks_for_en_us() {
    let name = "install--darwin--capture-title";
    let mut golden = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1;
    golden["input"]
        .as_object_mut()
        .unwrap()
        .remove("installLanguage");
    let world = build_world(name, &golden).unwrap();
    assert_eq!(drive(&world, name, &golden).await, Ok(unconfirmed()));
    let calls = world.runner.calls.lock().unwrap().clone();
    let download = calls
        .iter()
        .find(|c| c.command_parts.get(2).map(String::as_str) == Some("download"))
        .expect("a download ran");
    let Ok(GogdlCommand::Download(args)) = argv_decode::decode(name, &download.command_parts[2..])
    else {
        panic!("not a download");
    };
    assert_eq!(args.lang, "en-US");
    let installed = store(&world.ctx, GogStore::Installed)
        .unwrap()
        .get("installed");
    let record = installed.unwrap().to_value();
    assert_eq!(record[0]["language"], json!("en-US"));
}

/// A done run nothing proves: the scripted runner writes no manifest, and the recorded output says nothing about success.
fn unconfirmed() -> Status {
    Status {
        unconfirmed: true,
        ..Status::done()
    }
}

/// The scripted runner, with gogdl's manifest written as the `update` run is made.
struct RewritesTheManifest {
    scripted: std::sync::Arc<install_golden::ScriptRunner>,
    manifest: PathBuf,
}

impl gamelib_gog::runner::GogRunner for RewritesTheManifest {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a gamelib_launch::runner::call_runner::RunnerHost,
        sink: std::sync::Arc<dyn gamelib_launch::runner::stream::OutputSink>,
    ) -> gamelib_gog::runner::SeamFuture<'a, gamelib_launch::runner::call_runner::ExecResult> {
        if args.command_parts.get(2).map(String::as_str) == Some("update") {
            std::fs::write(&self.manifest, "the manifest of the new build").unwrap();
        }
        gamelib_gog::runner::GogRunner::run(&*self.scripted, args, host, sink)
    }
}

/// gogdl prints no success line for an update: a manifest it rewrote, or its `Nothing to do`, is the proof.
#[tokio::test(start_paused = true)]
async fn an_update_is_confirmed_by_a_rewritten_manifest_or_nothing_to_do() {
    let name = "update--darwin--capture-title";
    let golden = case_named(name);
    let nothing = with_stderr_line(&golden, "update-capture-title", "[V2] INFO: Nothing to do");
    for (case, rewrites, expected) in [
        (&golden, true, Status::done()),
        (&golden, false, unconfirmed()),
        (&nothing, false, Status::done()),
    ] {
        let mut world = build_world(name, case).unwrap();
        let manifest = world.ctx.paths.manifests_dir.join(world.app);
        std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
        std::fs::write(&manifest, "the old manifest").unwrap();
        if rewrites {
            let runner = RewritesTheManifest {
                scripted: world.runner.clone(),
                manifest,
            };
            world.ctx = world.ctx.clone().with_runner(std::sync::Arc::new(runner));
        }
        assert_eq!(
            drive(&world, name, case).await,
            Ok(expected),
            "rewrites: {rewrites}"
        );
    }
}

/// `golden` with `transcript`'s output as its download reply, `line` added to stderr, and exit 0.
fn with_stderr_line(golden: &Value, transcript: &str, line: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/transcripts")
        .join(transcript)
        .join("chunks.json");
    let recorded: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut chunks = recorded.as_array().unwrap().clone();
    chunks.push(json!({ "pipe": "stderr", "text": format!("{line}\n") }));
    let mut edited = golden.clone();
    edited["reply"][1] =
        json!({ "source": "synthetic", "chunks": chunks, "exit": { "code": 0, "signal": null } });
    edited
}

fn case_named(name: &str) -> Value {
    golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1
}

fn installed_records(world: &World) -> Value {
    let installed = store(&world.ctx, GogStore::Installed)
        .unwrap()
        .get("installed");
    installed.map_or_else(|| json!([]), |value| value.to_value())
}

/// The gogdl subcommands `world` was asked to run, in order.
fn subcommands(world: &World) -> Vec<String> {
    let calls = world.runner.calls.lock().unwrap();
    calls
        .iter()
        .filter_map(|call| call.command_parts.get(2).cloned())
        .collect()
}

/// gogdl's own report of a run it gave up on, which it ends with exit 0.
const GIVEN_UP: [&str; 2] = [
    "[TASK_EXEC] CRITICAL: Task writer failed",
    "[LINUX] ERROR: Could not fetch game data. Check your connection or auth.",
];

/// A download gogdl reports as failed is an error whatever its exit code: nothing is recorded as installed
/// or updated, and the saved resume total stays as after any failed run.
#[tokio::test(start_paused = true)]
async fn a_reported_failure_with_exit_zero_installs_and_updates_nothing() {
    use gamelib_gog::progress_sink::progress_for;
    let failed = Ok(Status::error(Some(
        "gogdl reported a failed download".to_string(),
    )));
    for line in GIVEN_UP {
        let name = "install--darwin--capture-title";
        let golden = with_stderr_line(&case_named(name), "install-capture-title", line);
        let world = build_world(name, &golden).unwrap();
        let before = installed_records(&world);
        assert_eq!(drive(&world, name, &golden).await, failed, "{line}");
        assert_eq!(installed_records(&world), before, "{line}");
        assert_eq!(
            subcommands(&world).last().map(String::as_str),
            Some("download"),
            "no install info is asked for: {line}"
        );
        assert!(progress_for(&world.ctx).saved_total(world.app).is_some());

        let name = "update--darwin--capture-title";
        let golden = with_stderr_line(&case_named(name), "update-capture-title", line);
        let world = build_world(name, &golden).unwrap();
        let before = installed_records(&world);
        // A failed update answers no text.
        assert_eq!(
            drive(&world, name, &golden).await,
            Ok(Status::error(None)),
            "{line}"
        );
        assert_eq!(installed_records(&world), before, "{line}");
        assert!(progress_for(&world.ctx).saved_total(world.app).is_some());
    }
}

/// The recorded update as one of a Linux build, with what GOG answers for the product before the run (`before`) and after it.
/// A status of 0 is a request that never got an answer.
fn linux_update(before: (u16, Value), after: Option<Value>) -> Value {
    let asked = |expand: &str, token: bool, (status, body): (u16, Value)| {
        let agent = case_named("update--darwin--capture-title")["http"][0]["request"]["headers"]
            ["user-agent"]
            .clone();
        let mut headers = json!({ "user-agent": agent });
        if token {
            headers["authorization"] = json!("Bearer <TOKEN>");
        }
        json!({
            "id": expand,
            "request": {
                "method": "GET",
                "url": format!("https://api.gog.com/products/{APP}?locale=en&expand={expand}"),
                "headers": headers,
            },
            "response": { "status": status, "headers": {}, "json": body },
        })
    };
    let mut golden = case_named("update--darwin--capture-title");
    golden["platform"] = json!("linux");
    golden["installed"]["before"][0]["platform"] = json!("linux");
    golden["http"] = json!([asked("downloads%2Cexpanded_dlcs", true, before)]);
    if let Some(after) = after {
        golden["http"]
            .as_array_mut()
            .unwrap()
            .push(asked("downloads", false, (200, after)));
    }
    golden
}

fn linux_installer(version: &str) -> Value {
    json!({ "downloads": { "installers": [
        { "os": "windows", "version": "9" },
        { "os": "linux", "version": version, "language": "en" },
    ] } })
}

/// gogdl deletes every file of a Linux game when GOG does not answer its product request, and exits 0. GameLib asks for the
/// same data first, and does not start gogdl without it.
#[tokio::test(start_paused = true)]
async fn a_linux_update_gog_does_not_answer_never_starts_gogdl() {
    let name = "update--darwin--capture-title";
    for before in [
        (0, Value::Null),
        (401, json!({ "message": "unauthorized" })),
        (500, Value::Null),
        (200, json!({})),
        (
            200,
            json!({ "downloads": { "installers": [{ "os": "windows" }] } }),
        ),
    ] {
        let golden = linux_update(before.clone(), None);
        let world = build_world(name, &golden).unwrap();
        let records = installed_records(&world);

        let answer = drive(&world, name, &golden).await;

        assert_eq!(subcommands(&world), ["auth"], "{before:?}");
        assert_eq!(world.replay.finish(), Ok(()), "{before:?}");
        assert_eq!(answer, Ok(Status::error(None)), "{before:?}");
        assert_eq!(installed_records(&world), records, "{before:?}");
        let lines = world.recorder.lines.lock().unwrap();
        assert!(
            lines
                .iter()
                .any(|line| line.2.contains("GOG did not answer with a Linux installer")),
            "{before:?}: {lines:?}"
        );
        let frames = world.recorder.frames.lock().unwrap();
        let told = frames.iter().any(|(channel, args)| {
            channel == "gameStatusUpdate" && args[0]["status"] == json!("done")
        });
        assert!(told, "{before:?}: {frames:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_linux_update_gog_answers_runs_gogdl_and_records_the_new_version() {
    let name = "update--darwin--capture-title";
    let golden = linux_update((200, linux_installer("2.0")), Some(linux_installer("2.0")));
    let world = build_world(name, &golden).unwrap();

    let answer = drive(&world, name, &golden).await.unwrap();

    assert_eq!(world.replay.finish(), Ok(()));
    assert_eq!(answer.status, Status::done().status);
    assert_eq!(subcommands(&world), ["auth", "update"]);
    assert_eq!(installed_records(&world)[0]["version"], "2.0");
}

/// The words after `flag` in each gogdl call of `world`, by subcommand.
fn words_after(world: &World, flag: &str) -> Vec<(String, Option<String>)> {
    let calls = world.runner.calls.lock().unwrap();
    calls
        .iter()
        .map(|call| {
            let words = &call.command_parts;
            let at = words.iter().position(|word| word == flag);
            (words[2].clone(), at.map(|at| words[at + 1].clone()))
        })
        .collect()
}

/// A game on a beta channel: an update that names the empty channel leaves it, in the run, in the install info and in the
/// record; one that names none stays on it.
#[tokio::test(start_paused = true)]
async fn an_update_to_the_empty_channel_leaves_the_beta_channel() {
    let name = "update--darwin--installed-dlcs-kept";
    for (asked, expected) in [(Some(""), None), (None, Some("beta"))] {
        let mut golden = case_named(name);
        if let Some(branch) = asked {
            golden["input"]["branch"] = json!(branch);
        }
        let world = build_world(name, &golden).unwrap();
        assert_eq!(installed_records(&world)[0]["branch"], "beta");

        let answer = drive(&world, name, &golden).await.unwrap();

        assert_eq!(answer.status, Status::done().status, "{asked:?}");
        let on = expected.map(str::to_string);
        assert_eq!(
            words_after(&world, "--branch"),
            [
                ("auth".to_string(), None),
                ("update".to_string(), on.clone()),
                ("info".to_string(), on),
            ],
            "{asked:?}"
        );
        assert_eq!(
            installed_records(&world)[0]
                .get("branch")
                .and_then(Value::as_str),
            expected,
            "{asked:?}"
        );
    }
}

/// An update that failed left the game on its channel, whatever it was asked for.
#[tokio::test(start_paused = true)]
async fn a_failed_update_to_the_empty_channel_stays_on_the_beta_channel() {
    let name = "update--darwin--installed-dlcs-kept";
    let mut golden = with_stderr_line(&case_named(name), "update-capture-title", GIVEN_UP[0]);
    golden["input"]["branch"] = json!("");
    let world = build_world(name, &golden).unwrap();

    let answer = drive(&world, name, &golden).await;

    assert_eq!(answer, Ok(Status::error(None)));
    assert_eq!(installed_records(&world)[0]["branch"], "beta");
}

/// A runner whose `auth` answers at once and whose every other run the user ended, after it had reported a failure.
struct AbortedAfterGivingUp;

impl gamelib_gog::runner::GogRunner for AbortedAfterGivingUp {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a gamelib_launch::runner::call_runner::RunnerHost,
        _sink: std::sync::Arc<dyn gamelib_launch::runner::stream::OutputSink>,
    ) -> gamelib_gog::runner::SeamFuture<'a, gamelib_launch::runner::call_runner::ExecResult> {
        Box::pin(async move {
            let auth = args.command_parts.get(2).map(String::as_str) == Some("auth");
            gamelib_launch::runner::call_runner::ExecResult {
                stdout: if auth {
                    r#"{"access_token":"t","expires_in":3600,"token_type":"bearer","scope":"","session_id":"s","refresh_token":"r","user_id":"u","loginType":0}"#.to_string()
                } else {
                    String::new()
                },
                stderr: if auth {
                    String::new()
                } else {
                    GIVEN_UP[0].to_string()
                },
                full_command: String::new(),
                error: None,
                abort: (!auth).then_some(true),
            }
        })
    }
}

/// A run the user ended is an abort, whatever it printed on the way out.
#[tokio::test(start_paused = true)]
async fn a_cancelled_run_that_reported_a_failure_is_still_an_abort() {
    let name = "install--darwin--capture-title";
    let golden = case_named(name);
    let mut world = build_world(name, &golden).unwrap();
    world.ctx = world
        .ctx
        .clone()
        .with_runner(std::sync::Arc::new(AbortedAfterGivingUp));
    assert_eq!(drive(&world, name, &golden).await, Ok(Status::abort()));
}

// ---------------------------------------------------------------------------------------------------------
// The lifecycle family (92-23): repair, import, move and uninstall
// ---------------------------------------------------------------------------------------------------------
//
// The same rig, the other four prefixes. A case runs its entry through `gamelib_gog::game::{repair, import, move_install,
// uninstall}` over the scripted runner, the scripted ports and the [`install_golden::LifecycleMover`], and compares what the
// recording holds: the answer, the gogdl calls, the renderer's frames, the `Gog` and `Backend` log lines, `installed.json`, the
// files, the safety requests, the mover's calls, the Wine calls, the elevated launches, the notices and the ordered timeline.
//
// What the recording holds that Rust does not do (the keys of `deltas.json`, [`LIFECYCLE_DELTAS`]):
// - `gog-lifecycle-post-steps-run-in-ts`: `removeShortcuts`, `removeNonSteamGame`, `addShortcuts` and the redistributables
//   queue calls are TS-owned (Decision 5): their timeline markers are dropped, and the queue element the TS pushed is what the
//   import answers as `redistQueue`.
// - `gog-move-old-folder-delete-through-safety`: each `rm -rf` of the old folder is the safety check and removal of one request;
//   a robocopy move copies (`/E`, no `/MOVE`, no `/MIR`) and removes the old folder through the same guard after an exit
//   below 8; and the Windows destination is built with Windows separators.
// - `gog-move-logs-name-no-path`: a move's log lines name `<path>` where the TS named a folder.
// - `gog-import-failures-carry-no-runtime-text`: no V8 or HTTP library text in a log line or an answer.
// - `gog-elevated-log-names-no-path`: the `Running elevated` line of a setup, an uninstall or a move says `<path>` for the program
//   and each folder argument (`/DIR=<path>`), where the TS named them; the replay compares the recorded line through
//   `elevated_line_without_path`.
// - `gog-import-without-install-info-answers-an-error`: an import whose install info cannot be had answers `error`, where the TS
//   answered done (no recorded case: held by its own test).

/// What the lifecycle replay compares, measured: the five repair, six import, eight move and thirteen uninstall cases.
const LIFECYCLE_FLOOR: usize = 32;

/// The delta keys of `golden/install/deltas.json` the lifecycle replay holds, with the cases each names.
const LIFECYCLE_DELTAS: &[(&str, &[&str])] = &[
    (
        "gog-lifecycle-post-steps-run-in-ts",
        &[
            "import--darwin--scratch-copy",
            "uninstall--darwin--capture-title-layout",
            "uninstall--darwin--keep-saves-around",
            "uninstall--darwin--keep-saves-root",
            "uninstall--darwin--keep-saves-template",
            "uninstall--darwin--unins000-remove-prefix",
            "uninstall--darwin--unins000-wine",
            "uninstall--win32--declined",
            "uninstall--win32--notice-fails",
            "uninstall--win32--unins000-elevated",
        ],
    ),
    (
        "gog-move-old-folder-delete-through-safety",
        &[
            "move--darwin--gnu-rsync",
            "move--darwin--openrsync",
            "move--win32--robocopy",
            "move--win32--robocopy-exit-0",
        ],
    ),
    (
        "gog-move-logs-name-no-path",
        &[
            "move--darwin--gnu-rsync",
            "move--darwin--mv-fails",
            "move--darwin--no-rsync",
            "move--darwin--openrsync",
            "move--darwin--probe-times-out",
            "move--darwin--rsync-partial-transfer",
            "move--win32--robocopy",
            "move--win32--robocopy-exit-0",
        ],
    ),
    ("gog-lifecycle-refuses-an-app-in-flight", &[]),
    ("gog-move-undoes-when-the-record-fails", &[]),
    (
        "gog-uninstall-logs-name-no-path",
        &[
            "uninstall--darwin--capture-title-layout",
            "uninstall--darwin--keep-saves-around",
            "uninstall--darwin--keep-saves-root",
            "uninstall--darwin--keep-saves-template",
            "uninstall--darwin--keep-saves-unreadable",
            "uninstall--darwin--remove-failed",
            "uninstall--darwin--unins000-remove-prefix",
            "uninstall--darwin--unins000-wine",
            "uninstall--win32--declined",
            "uninstall--win32--notice-fails",
            "uninstall--win32--unins000-elevated",
        ],
    ),
    (
        "gog-import-failures-carry-no-runtime-text",
        &["import--darwin--scratch-copy", "import--darwin--unparsable"],
    ),
    (
        "gog-elevated-log-names-no-path",
        &[
            "move--win32--robocopy",
            "move--win32--robocopy-exit-0",
            "uninstall--win32--declined",
            "uninstall--win32--notice-fails",
            "uninstall--win32--unins000-elevated",
        ],
    ),
    // No recorded case reaches the arm; `an_import_without_install_info_answers_an_error_and_records_nothing` holds it.
    ("gog-import-without-install-info-answers-an-error", &[]),
    // No recorded case reaches the arm; `a_move_whose_setup_fails_still_answers_done_and_warns` holds it.
    ("gog-move-setup-failure-is-a-warning", &[]),
];

/// The markers of the timeline that the TS caller owns after a lifecycle op.
const TS_POST_STEPS: &[&str] = &[
    "shortcuts.removeShortcuts",
    "shortcuts.removeNonSteamGame",
    "game.addShortcuts",
    "queue getQueueInformation",
    "queue addToQueue",
];

/// The non-floor protected roots the oracle's `protectedRootsFor` recorded (the other four are the home floor).
const PROTECTED_GIVEN: [&str; 6] = [
    "<HOME>",
    "<HOME>/.config/GameLib",
    "<HOME>/Games/GameLib",
    "<HOME>/Games/GameLib/Prefixes",
    "<HOME>/Games/GameLib/Prefixes/default",
    "<HOME>/Games/GameLib/Prefixes/shared",
];

fn names_case(key: &str, case: &str) -> bool {
    LIFECYCLE_DELTAS
        .iter()
        .any(|(k, cases)| *k == key && cases.contains(&case))
}

/// The removal arguments of a case: an empty census that was read, and the oracle's protected roots.
fn removal_of(world: &World) -> RemovalInputs {
    RemovalInputs {
        known_installs: Some(Vec::new()),
        protected_roots: PROTECTED_GIVEN
            .iter()
            .map(|root| world.roots.expand(root))
            .collect(),
        known_titles: BTreeMap::new(),
    }
}

/// Runs the case's entry over the world.
async fn drive_lifecycle(world: &World, name: &str, case: &Value) -> Result<Value, String> {
    let ports = world.ports();
    let host = world.host();
    let removal = removal_of(world);
    let input = &case["input"];
    let path_of = |key: &str| world.roots.expand(input[key].as_str().unwrap_or_default());
    match case["entry"].as_str() {
        Some("GOGGame.uninstall") => {
            let remove_prefix = input["shouldRemovePrefix"].as_bool().unwrap_or(false);
            uninstall(
                &world.ctx,
                world.app,
                remove_prefix,
                &removal,
                &*world.mover,
                &ports,
            )
            .await
        }
        Some("GOGGame.repair") => repair(&world.ctx, &host, world.app).await,
        Some("GOGGame.importGame") => {
            import_game(&world.ctx, &host, world.app, &path_of("folderPath")).await
        }
        Some("GOGGame.moveInstall") => {
            let new_path = path_of("newInstallPath");
            move_install(
                &world.ctx,
                world.app,
                &new_path,
                &removal,
                &*world.mover,
                &ports,
            )
            .await
            .map(|status| status.to_value())
        }
        other => Err(format!("{name}: an entry of {other:?}")),
    }
}

/// One walk of a folder as the oracle listed it: files with their sizes, a folder that cannot be listed as a leaf of `bytes:
/// "unreadable"`.
fn lifecycle_listing(root: &Path) -> Vec<Value> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<Value>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            let relative = dir.strip_prefix(root).unwrap().to_string_lossy();
            out.push(json!({ "path": relative.replace('\\', "/"), "bytes": "unreadable" }));
            return;
        };
        let mut names: Vec<String> = read
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            let full = dir.join(&name);
            let meta = std::fs::metadata(&full).unwrap();
            if meta.is_dir() {
                walk(root, &full, out);
            } else {
                let relative = full.strip_prefix(root).unwrap().to_string_lossy();
                out.push(json!({ "path": relative.replace('\\', "/"), "bytes": meta.len() }));
            }
        }
    }
    let mut out = Vec::new();
    if root.exists() {
        walk(root, root, &mut out);
    }
    out
}

/// The moved folder's names as the replay compares them: the recorded POSIX destination and its Windows form (the TS ran its
/// win32 cases with POSIX paths on the oracle's host; Rust builds the destination of a Windows move with Windows separators).
struct Destination {
    recorded: String,
    built: String,
    /// The same two as the real paths of the case's profile.
    recorded_real: String,
    built_real: String,
}

fn destination_of(name: &str, case: &Value, roots: &Roots) -> Option<Destination> {
    if !name.starts_with("move--") {
        return None;
    }
    let base = case["input"]["newInstallPath"].as_str()?;
    let recorded = format!("{base}/{MAC_FOLDER}");
    let built = if name.starts_with("move--win32--") {
        join_path(true, base, MAC_FOLDER)
    } else {
        recorded.clone()
    };
    let recorded_real = roots.expand(&recorded);
    let built_real = if name.starts_with("move--win32--") {
        join_path(true, &roots.expand(base), MAC_FOLDER)
    } else {
        recorded_real.clone()
    };
    Some(Destination {
        recorded,
        built,
        recorded_real,
        built_real,
    })
}

/// A recorded text with the moved folder in its Windows form.
fn built_text(destination: &Option<Destination>, text: &str) -> String {
    match destination {
        Some(d) => text.replace(&d.recorded, &d.built),
        None => text.to_string(),
    }
}

fn built_value(destination: &Option<Destination>, value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(built_text(destination, text)),
        Value::Array(items) => {
            Value::Array(items.iter().map(|v| built_value(destination, v)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), built_value(destination, v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether the case's robocopy exited below 8 (a copy that worked).
fn robocopy_worked(case: &Value) -> bool {
    case["spawns"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["command"] == "robocopy")
        .and_then(|s| s["code"].as_i64())
        .is_some_and(|code| (0..8).contains(&code))
}

/// The safety request Rust asks about the old folder after a move that worked: one `game-install` target, no known install
/// (the census was empty and the title's own entry is not a sibling), the oracle's roots, the destination and the folder the
/// user chose.
fn move_request(case: &Value, destination: &Destination) -> Value {
    let old = case["installed"]["before"][0]["install_path"].clone();
    let mut roots: Vec<Value> = PROTECTED_GIVEN.iter().map(|r| json!(r)).collect();
    for name in ["Desktop", "Documents", "Downloads", "Applications"] {
        roots.push(json!(format!("<HOME>/{name}")));
    }
    roots.push(json!(destination.built));
    roots.push(case["input"]["newInstallPath"].clone());
    json!({
        "targets": [{ "id": "1313144493", "path": old, "kind": "game-install" }],
        "knownInstalls": [],
        "selfKey": "gog:1313144493",
        "protectedRoots": roots,
    })
}

/// The safety calls the replay expects: a recording's own for an uninstall, and for a move the check and the removal of the old
/// folder where the TS ran `rm -rf` (or robocopy's `/MOVE`).
fn expected_safety(case: &Value, destination: &Option<Destination>) -> Vec<Value> {
    if let Some(destination) = destination {
        let removes = case["spawns"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|s| s["command"] == "rm")
            || robocopy_worked(case);
        if !removes {
            return Vec::new();
        }
        let request = move_request(case, destination);
        return vec![
            json!(["safety_check_removal", request]),
            json!(["safety_remove_tree", request]),
        ];
    }
    case["rust"].as_array().cloned().unwrap_or_default()
}

/// The mover's probe and spawn calls the replay expects, from the recording's: the rsync probe, each rsync, mv or robocopy run
/// (robocopy copies with `/E`: no `/MOVE`, `/MIR` is `/E`, followed by the bounded retries `/R:2 /W:5`), in the
/// destination's built form.
fn expected_mover_calls(
    roots: &Roots,
    case: &Value,
    destination: &Option<Destination>,
) -> Vec<MoveCall> {
    let words = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .map(|w| {
                let text = roots.expand(w.as_str().unwrap_or_default());
                match destination {
                    Some(d) => text.replace(&d.recorded_real, &d.built_real),
                    None => text,
                }
            })
            .collect()
    };
    let mut calls = Vec::new();
    for run in case["processRuns"].as_array().into_iter().flatten() {
        calls.push(MoveCall::Probe {
            command: run["command"].as_str().unwrap_or_default().to_string(),
            args: words(&run["args"]),
            timeout_ms: u128::from(run["options"]["timeoutMs"].as_u64().unwrap_or(0)),
        });
    }
    for spawn in case["spawns"].as_array().into_iter().flatten() {
        let command = spawn["command"].as_str().unwrap_or_default();
        if ["powershell", "rm"].contains(&command) {
            continue;
        }
        let mut args = words(&spawn["args"]);
        if command == "robocopy" {
            args = args
                .into_iter()
                .filter(|a| a != "/MOVE")
                .flat_map(|a| {
                    if a == "/MIR" {
                        ["/E", "/R:2", "/W:5"].map(str::to_string).to_vec()
                    } else {
                        vec![a]
                    }
                })
                .collect();
        }
        calls.push(MoveCall::Spawn {
            command: command.to_string(),
            args,
        });
    }
    calls
}

/// The timeline the replay expects: the recording's with the TS-owned markers and the store `set` markers dropped, a
/// notification's or a dialog's key as the English it says, and each `rm -rf` the safety check and removal that replace it (a
/// robocopy that worked is followed by the same two).
fn lifecycle_timeline(
    name: &str,
    case: &Value,
    title: &str,
    headless: bool,
    destination: &Option<Destination>,
) -> Vec<Value> {
    let safety = [
        json!("rust safety_check_removal"),
        json!("rust safety_remove_tree"),
    ];
    let mut out: Vec<Value> = Vec::new();
    for event in case["timeline"].as_array().into_iter().flatten() {
        let Some(text) = event.as_str() else { continue };
        if TS_POST_STEPS.contains(&text) || text.starts_with("store.installedGamesStore.set") {
            continue;
        }
        if headless && text.starts_with("notification ") {
            continue;
        }
        match text {
            "spawnAsync rm" => out.extend(safety.clone()),
            "spawnAsync robocopy" => {
                out.push(event.clone());
                if robocopy_worked(case) && destination.is_some() {
                    out.extend(safety.clone());
                }
            }
            _ => out.push(match text.split_once(' ') {
                Some((kind @ ("notification" | "dialog"), key)) => {
                    json!(format!("{kind} {}", english(key, title)))
                }
                _ => event.clone(),
            }),
        }
    }
    let _ = name;
    out
}

/// An uninstall's line as Rust writes it (`gog-uninstall-logs-name-no-path`): the five lines the TS wrote with the install
/// folder in them name `<path>`; every other line is as it was.
fn uninstall_line_without_path(text: &str, install: &str) -> String {
    if text.starts_with("Removing ") {
        "Removing <path>".to_string()
    } else if text.starts_with("Executing uninstall command ") {
        text.replace(&format!("{install}/unins000.exe"), "<path>")
            .replace(&format!("/dir={install}"), "/dir=<path>")
    } else if text.starts_with("Could not list a folder on the way to a save folder")
        || text.starts_with("A save location is the install folder itself")
    {
        text.replace(install, "<path>")
    } else if text.starts_with("Kept ") {
        text.split(": ").next().unwrap_or(text).to_string()
    } else {
        text.to_string()
    }
}

/// A log line's text up to the cause the oracle's HTTP library wrote (`gog-import-failures-carry-no-runtime-text`).
fn lifecycle_log_text(text: &str) -> String {
    if text.starts_with("Unable to get data of ") {
        return text.split(": ").next().unwrap_or(text).to_string();
    }
    text.to_string()
}

/// The `Gog` and `Backend` log lines the replay expects, as `[level, prefix, text]`: a move's lines name `<path>`
/// (`gog-move-logs-name-no-path`), a robocopy exit of 0 logs the finish where the TS logged an error, an import that could not
/// parse says so without V8's text, and every other line is the recording's.
fn expected_lifecycle_logs(
    name: &str,
    case: &Value,
    destination: &Option<Destination>,
) -> Vec<Value> {
    let title = case["logs"][0]["text"]
        .as_str()
        .and_then(|t| t.strip_prefix("Moving "))
        .and_then(|t| t.rsplit_once(" to "))
        .map(|(title, _)| title.to_string());
    let mut out = Vec::new();
    for line in case["logs"].as_array().into_iter().flatten() {
        let prefix = line["prefix"].as_str().unwrap_or_default();
        if !["Gog", "Backend"].contains(&prefix) {
            continue;
        }
        let mut level = line["level"].as_str().unwrap_or_default().to_string();
        let mut text = built_text(destination, line["text"].as_str().unwrap_or_default());
        // The mover's lines name `<path>`; the setup's own line after it names the folder as it runs (not this key's).
        if let (Some(d), false) = (destination, text.starts_with("Running elevated ")) {
            let old = case["installed"]["before"][0]["install_path"]
                .as_str()
                .unwrap_or_default();
            let new_base = case["input"]["newInstallPath"].as_str().unwrap_or_default();
            let origin = format!("{old}/");
            text = scrub_paths(
                &text,
                &[
                    origin.as_str(),
                    old,
                    d.built.as_str(),
                    d.recorded.as_str(),
                    new_base,
                ],
            );
            // Robocopy's exit 0: the TS read it as the failure arm.
            if text == "Error: " && prefix == "Backend" {
                level = "info".to_string();
                text = format!("Finished Moving {}", title.clone().unwrap_or_default());
            }
        }
        if names_case("gog-uninstall-logs-name-no-path", name) {
            let install = case["installed"]["before"][0]["install_path"]
                .as_str()
                .unwrap_or_default();
            text = uninstall_line_without_path(&text, install);
        }
        if name == "import--darwin--unparsable"
            && text.contains("could not parse gogdl import output: ")
        {
            text = text
                .split("could not parse gogdl import output: ")
                .next()
                .map(|head| format!("{head}could not parse gogdl import output"))
                .unwrap_or(text);
        }
        // `gog-elevated-log-names-no-path`: the recorded `Running elevated` line, as Rust writes it.
        let text = elevated_line_without_path(&text);
        out.push(json!([level, prefix, lifecycle_log_text(&text)]));
    }
    out
}

/// The answer the replay expects: the recording's, with an import that could not parse saying so without V8's text.
fn expected_returned(name: &str, case: &Value) -> Value {
    let mut returned = case["result"]["returned"].clone();
    if name == "import--darwin--unparsable" {
        returned["error"] =
            json!("Failed to import 1313144493: could not parse gogdl import output");
    }
    returned
}

/// What the case's `queue` records the TS pushed: the element of its `addToQueue`, if any.
fn recorded_redist_element(case: &Value) -> Option<Value> {
    case["queue"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|call| call["call"] == "addToQueue")
        .map(|call| call["element"].clone())
}

/// One lifecycle case.
async fn replay_lifecycle_case(name: &str, golden: &Value) -> Result<(), String> {
    // `input.unreadable` is a unix permission (`chmod 100` on a folder, `set_mode`); a Windows host has no mode bits, so the folder
    // stays readable and the op answers differently. The case is counted there and compared on the macOS and Linux legs.
    if HOST_WINDOWS && golden["input"]["unreadable"].is_string() {
        return Ok(());
    }
    let world = build_world(name, golden)?;
    let unreadable = golden["input"]["unreadable"]
        .as_str()
        .map(|folder| world.games_root().join(MAC_FOLDER).join(folder));
    let outcome = lifecycle_compare(name, golden, &world).await;
    // The folder the case made unreadable is made readable again, so the profile can be removed.
    if let Some(folder) = unreadable {
        set_mode(&folder, 0o755);
    }
    outcome
}

async fn lifecycle_compare(name: &str, case: &Value, world: &World) -> Result<(), String> {
    let roots = &world.roots;
    let destination = destination_of(name, case, roots);
    let headless = case["input"]["noticeThrows"].as_bool().unwrap_or(false);
    let driven = drive_lifecycle(world, name, case).await;

    // The answer.
    match (&driven, case["threw"].is_null()) {
        (Err(_), false) => {}
        (Err(text), true) => return Err(format!("{name}: result: the op rejected with {text}")),
        (Ok(got), false) => return Err(format!("{name}: result: answered {got}, the TS threw")),
        (Ok(got), true) => {
            let mut got = got.clone();
            let mut redist = None;
            if let Some(object) = got.as_object_mut() {
                redist = object.remove("redistQueue");
                if object.contains_key("fullCommand") {
                    object.insert("fullCommand".to_string(), json!("<REDACTED_BY_RUST>"));
                }
            }
            same(
                name,
                "result",
                roots.normalise_value(&got),
                expected_returned(name, case),
            )?;
            // The queue element the TS pushed (a TS-owned step) is what the import answers as `redistQueue`.
            same(
                name,
                "redistQueue",
                redist.map_or(Value::Null, |element| roots.normalise_value(&element)),
                recorded_redist_element(case).unwrap_or(Value::Null),
            )?;
        }
    }

    // The gogdl calls.
    let calls = world.runner.calls.lock().unwrap().clone();
    let recorded_calls = case["runnerCalls"].as_array().ok_or("runnerCalls")?;
    same(
        name,
        "runnerCalls (count)",
        json!(calls.len()),
        json!(recorded_calls.len()),
    )?;
    for (at, (call, recorded)) in calls.iter().zip(recorded_calls).enumerate() {
        check_call(name, at, call, recorded, world)?;
    }

    // The renderer's frames.
    let frames = world.recorder.frames.lock().unwrap().clone();
    let merged = |channel: &str, args: &[Value]| {
        let mut frame = args[0].as_object().cloned().unwrap_or_default();
        frame.insert("channel".to_string(), json!(channel));
        Value::Object(frame)
    };
    let got_status: Vec<Value> = frames
        .iter()
        .filter(|(channel, _)| channel == "progressUpdate" || channel == "gameStatusUpdate")
        .map(|(channel, args)| merged(channel, args))
        .collect();
    same(
        name,
        "statusUpdates",
        Value::Array(got_status),
        case["statusUpdates"].clone(),
    )?;
    let got_bus: Vec<Value> = frames
        .iter()
        .filter(|(channel, _)| channel != "progressUpdate" && channel != "gameStatusUpdate")
        .map(|(channel, args)| json!({ "channel": channel, "args": roots.normalise_value(&Value::Array(args.clone())) }))
        .collect();
    same(name, "bus", Value::Array(got_bus), case["bus"].clone())?;

    // The log lines, in order: the `Gog` and `Backend` prefixes (what the recording holds with another prefix is another module's).
    // A move built in Windows form records `\\var\\...`-style paths; off Windows such a path is relative, so the library's own
    // check (`install folder missing`) cannot find the folder the mover made inside the profile. The recording's POSIX oracle never
    // saw that line, and no Windows host produces it, so it is this host's one extra line and is the only one dropped (92-31).
    let windows_form_off_windows =
        !HOST_WINDOWS && destination.as_ref().is_some_and(|d| d.built != d.recorded);
    let missing_folder = format!("gog library: install folder missing for {}", world.app);
    let got_logs: Vec<Value> = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, prefix, _)| prefix == "Gog" || prefix == "Backend")
        .filter(|(_, _, text)| !(windows_form_off_windows && *text == missing_folder))
        .map(|(level, prefix, text)| {
            json!([level, prefix, lifecycle_log_text(&roots.normalise(text))])
        })
        .collect();
    same(
        name,
        "logs",
        Value::Array(got_logs),
        Value::Array(expected_lifecycle_logs(name, case, &destination)),
    )?;

    // The installed store after.
    let installed = match store(&world.ctx, GogStore::Installed)
        .ok()
        .and_then(|s| s.get("installed"))
    {
        Some(list) => roots.normalise_value(&list.to_value()),
        None => json!([]),
    };
    same(
        name,
        "installed.after",
        installed,
        built_value(&destination, &case["installed"]["after"]),
    )?;

    // The files: where the TS ran `rm -rf` (a scripted spawn that deleted nothing) or robocopy's `/MOVE` the guard now removes the
    // old folder for real, and its files are gone.
    let mut want_files = case["disk"]["install"].clone();
    if destination.is_some() && !expected_safety(case, &destination).is_empty() {
        if let Some(files) = want_files.as_array_mut() {
            files.retain(|file| {
                !file["path"]
                    .as_str()
                    .unwrap_or_default()
                    .starts_with(&format!("{MAC_FOLDER}/"))
            });
        }
    }
    same(
        name,
        "disk.install",
        Value::Array(lifecycle_listing(&world.games_root())),
        want_files,
    )?;
    same(
        name,
        "disk.gogdlConfig",
        Value::Array(lifecycle_listing(&world.ctx.paths.gogdl_config_path)),
        case["disk"]["gogdlConfig"].clone(),
    )?;

    // The guard: every request it was asked about, with the name of the question.
    let norm = |value: &Value| without_nulls(roots.normalise_value(value));
    let got_safety: Vec<Value> = world
        .mover
        .safety
        .lock()
        .unwrap()
        .iter()
        .map(|(call, request)| json!([call, norm(request)]))
        .collect();
    let want_safety: Vec<Value> = expected_safety(case, &destination)
        .iter()
        .map(|call| json!([call[0], norm(&call[1])]).clone())
        .map(|call| {
            // A recording's request is `[name, [request]]`; the replay's own is `[name, request]`.
            match call[1].as_array() {
                Some(list) if list.len() == 1 => json!([call[0], list[0]]),
                _ => call,
            }
        })
        .collect();
    same(
        name,
        "safety",
        Value::Array(got_safety),
        Value::Array(want_safety),
    )?;

    // The mover's probe and spawns.
    same(
        name,
        "mover misses",
        json!(world.mover.misses().len()),
        json!(0),
    )?;
    same(
        name,
        "mover unused answers",
        json!(world.mover.unconsumed()),
        json!(0),
    )?;
    // A destination outside the profile (or relative on this host) is refused and nothing is made: the case names it.
    same(
        name,
        "mover refused destinations",
        json!(world.mover.refusals()),
        json!([]),
    )?;
    let want_calls = expected_mover_calls(roots, case, &destination);
    let got_calls = world.mover.process_calls();
    if got_calls != want_calls
        && !same_text_on_host(&format!("{got_calls:?}"), &format!("{want_calls:?}"))
    {
        return Err(format!(
            "{name}: mover calls: got {got_calls:?}, recorded {want_calls:?}"
        ));
    }

    // The Wine calls.
    same(
        name,
        "wine",
        roots.normalise_value(&Value::Array(
            world.steps.wine_calls.lock().unwrap().clone(),
        )),
        case["wine"].clone(),
    )?;

    // The timeline.
    let got_timeline: Vec<Value> = world
        .recorder
        .timeline
        .lock()
        .unwrap()
        .iter()
        .filter(|e| !e.starts_with("store.installedGamesStore.set"))
        .map(|e| json!(e))
        .collect();
    same(
        name,
        "timeline",
        Value::Array(got_timeline),
        Value::Array(lifecycle_timeline(
            name,
            case,
            world.title,
            headless,
            &destination,
        )),
    )?;

    // The elevated launches, the dialogs, the notices and the awaiting-user calls.
    let want_spawns: Vec<Value> = case["spawns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["command"] == "powershell")
        .map(|s| built_value(&destination, &json!({ "command": s["command"], "args": s["args"], "options": s["options"], "script": s["script"] })))
        .collect();
    let got_spawns: Vec<Value> = world
        .spawn
        .calls
        .lock()
        .unwrap()
        .iter()
        .map(|(args, cwd)| spawn_value(roots, args, cwd))
        .collect();
    same(
        name,
        "spawns",
        Value::Array(got_spawns),
        Value::Array(want_spawns),
    )?;
    let said = |value: &Value| json!(english(value.as_str().unwrap_or_default(), world.title));
    let got_dialogs: Vec<Value> = world
        .dialogs
        .asked
        .lock()
        .unwrap()
        .iter()
        .map(|(title, message, buttons, answer)| {
            json!({ "title": title, "message": message, "buttons": buttons, "answered": answer })
        })
        .collect();
    let want_dialogs: Vec<Value> = case["dialogs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| {
            json!({
                "title": said(&d["title"]),
                "message": said(&d["message"]),
                "buttons": d["buttons"].as_array().into_iter().flatten().map(&said).collect::<Vec<_>>(),
                "answered": d["answered"],
            })
        })
        .collect();
    same(
        name,
        "dialogs",
        Value::Array(got_dialogs),
        Value::Array(want_dialogs),
    )?;
    let got_notices: Vec<Value> = world
        .recorder
        .notices
        .lock()
        .unwrap()
        .iter()
        .map(|(title, body)| json!({ "title": title, "body": body }))
        .collect();
    // A notification that threw was never shown: the engine had no UI to show it on.
    let want_notices: Vec<Value> = case["notifications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|n| n["throws"] != json!(true))
        .map(|n| json!({ "title": said(&n["title"]), "body": said(&n["body"]) }))
        .collect();
    same(
        name,
        "notifications",
        Value::Array(got_notices),
        Value::Array(want_notices),
    )?;
    let setup_ran = name.starts_with("move--") && !world.spawn.calls.lock().unwrap().is_empty();
    same(
        name,
        "awaiting",
        json!(world.recorder.awaiting.lock().unwrap().clone()),
        json!(if setup_ran {
            vec![true, false]
        } else {
            Vec::new()
        }),
    )?;

    world
        .replay
        .finish()
        .map_err(|e| format!("{name}: http: {e}"))?;
    Ok(())
}

/// Replays every lifecycle case of `dir`; the count compared. Every case runs, so a failure lists all the cases that differ.
async fn replay_lifecycle_dir(dir: &Path) -> Result<usize, String> {
    let mut compared = 0;
    let mut failures = Vec::new();
    for (name, case) in golden_cases_in(dir) {
        if owner_of(&name) != Some(Owner::P92_23) {
            continue;
        }
        match replay_lifecycle_case(&name, &case).await {
            Ok(()) => compared += 1,
            Err(failure) => failures.push(failure),
        }
    }
    if failures.is_empty() {
        Ok(compared)
    } else {
        Err(failures.join("\n"))
    }
}

/// The tracer (D-13): the replayed layout's uninstall through the guard, with every other lifecycle case beside it, at the floor.
#[tokio::test(start_paused = true)]
async fn golden_install_replays_every_lifecycle_case_to_the_floor() {
    let compared = replay_lifecycle_dir(&golden_dir("install"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_floor("golden/install lifecycle", compared, LIFECYCLE_FLOOR);
    assert_eq!(compared, LIFECYCLE_FLOOR, "the floor is the measured count");
}

/// Every delta of the lifecycle family names cases that exist, and a case a delta names is owned by 92-23.
#[test]
fn golden_install_lifecycle_deltas_name_cases_that_exist() {
    let cases: Vec<String> = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    for (key, named) in LIFECYCLE_DELTAS {
        for case in *named {
            assert!(cases.iter().any(|c| c == case), "{key}: no case {case}");
            assert_eq!(owner_of(case), Some(Owner::P92_23), "{key}: {case}");
        }
    }
    // A case whose timeline holds a TS-owned marker is named by `gog-lifecycle-post-steps-run-in-ts`, and none other is.
    for (name, case) in golden_cases_in(&golden_dir("install")) {
        if owner_of(&name) != Some(Owner::P92_23) {
            continue;
        }
        let marked = case["timeline"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|e| TS_POST_STEPS.contains(&e));
        assert_eq!(
            marked,
            names_case("gog-lifecycle-post-steps-run-in-ts", &name),
            "{name}: the post-steps key and the recording disagree"
        );
    }
}

/// A tempdir copy of a lifecycle case with one recorded field edited fails naming the case and the field.
#[tokio::test(start_paused = true)]
async fn golden_install_lifecycle_replay_of_an_edited_copy_fails_naming_the_case_and_the_field() {
    let source = golden_dir("install");
    let edits: Vec<EditCase> = vec![
        (
            "uninstall--darwin--refused",
            Box::new(|case| case["result"]["returned"]["stderr"] = json!("another-reason")),
            "result",
        ),
        (
            "uninstall--darwin--keep-saves-around",
            Box::new(|case| {
                case["rust"][1][1][0]["targets"][0]["path"] = json!("<HOME>/elsewhere")
            }),
            "safety",
        ),
        (
            "import--darwin--app-id-mismatch",
            Box::new(|case| case["logs"][0]["text"] = json!("another line")),
            "logs",
        ),
        (
            "move--darwin--gnu-rsync",
            Box::new(|case| case["spawns"][0]["args"][0] = json!("--another-flag")),
            "mover calls",
        ),
        (
            "repair--darwin--capture-title",
            Box::new(|case| case["runnerCalls"][1]["commandParts"][9] = json!("--path-x")),
            "runnerCalls",
        ),
    ];
    for (name, edit, facet) in edits {
        let dir = tempfile::tempdir().unwrap();
        let mut case: Value =
            serde_json::from_slice(&std::fs::read(source.join(format!("{name}.json"))).unwrap())
                .unwrap();
        edit(&mut case);
        std::fs::write(
            dir.path().join(format!("{name}.json")),
            serde_json::to_vec(&case).unwrap(),
        )
        .unwrap();
        let (_, edited) = golden_cases_in(dir.path())
            .into_iter()
            .find(|(n, _)| n == name)
            .unwrap();
        let error = replay_lifecycle_case(name, &edited)
            .await
            .expect_err("an edited case replays");
        assert!(error.starts_with(&format!("{name}: {facet}")), "{error}");
    }
}

/// The layout case's removal targets and its manifest equal the layout's `before` minus `after`: every file of the layout's
/// install root went, and the `gogdlConfig` manifest with them.
#[tokio::test(start_paused = true)]
async fn the_layout_case_removes_exactly_the_layouts_before_minus_after_set() {
    let name = "uninstall--darwin--capture-title-layout";
    let case = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1;
    let world = build_world(name, &case).unwrap();
    let before = layout_of(&case, "before").unwrap();
    let after = layout_of(&case, "after").unwrap();
    assert!(!before.is_empty());
    let path_of = |file: &Value| {
        let base = match file["root"].as_str() {
            Some("install") => world.games_root().join(MAC_FOLDER),
            _ => world.ctx.paths.gogdl_config_path.clone(),
        };
        base.join(file["path"].as_str().unwrap())
    };
    assert!(before.iter().all(|f| path_of(f).exists()), "seeded");
    let answer = drive_lifecycle(&world, name, &case).await.unwrap();
    assert_eq!(answer, json!({ "stdout": "", "stderr": "" }));
    for file in &before {
        let kept = after.iter().any(|a| a == file);
        assert_eq!(path_of(file).exists(), kept, "{file}");
    }
}

/// Every lifecycle op of an app whose install is in flight answers `<op>:already-running` and starts nothing
/// (`gog-lifecycle-refuses-an-app-in-flight`): no run, no safety question, no record touched; once the first run has ended the
/// app is free again.
#[tokio::test]
async fn every_lifecycle_op_refuses_an_app_in_flight() {
    use std::sync::atomic::Ordering;
    let name = "install--darwin--capture-title";
    let golden = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1;
    let world = build_world(name, &golden).unwrap();
    let hold = std::sync::Arc::new(HoldRunner {
        started: std::sync::atomic::AtomicUsize::new(0),
        open: std::sync::atomic::AtomicBool::new(false),
    });
    let ctx = world.ctx.clone().with_runner(hold.clone());
    let ports = world.ports();
    let host = world.host();
    let removal = removal_of(&world);
    let app = world.app;
    let args = InstallArgs {
        app_name: app.to_string(),
        path: world.games_root().to_string_lossy().into_owned(),
        platform_to_install: "Mac".to_string(),
        install_dlcs: None,
        install_language: Some("en-US".to_string()),
        build: None,
        branch: None,
    };
    let first = install(&ctx, &host, &args, &ports);
    let driver = async {
        wait_started(&hold, 1).await;
        let folder = world.roots.expand("<HOME>/imports/x");
        let moved = world.roots.expand("<HOME>/moved");
        assert_eq!(
            uninstall(&ctx, app, false, &removal, &*world.mover, &ports).await,
            Err("gog_uninstall:already-running".to_string())
        );
        assert_eq!(
            repair(&ctx, &host, app).await,
            Err("gog_repair:already-running".to_string())
        );
        assert_eq!(
            import_game(&ctx, &host, app, &folder).await,
            Err("gog_import:already-running".to_string())
        );
        assert_eq!(
            move_install(&ctx, app, &moved, &removal, &*world.mover, &ports)
                .await
                .map(|status| status.to_value()),
            Err("gog_move_install:already-running".to_string())
        );
        assert_eq!(
            hold.started.load(Ordering::SeqCst),
            1,
            "a refusal starts no run"
        );
        assert!(
            world.mover.safety.lock().unwrap().is_empty(),
            "a refusal asks the guard nothing"
        );
        hold.open.store(true, Ordering::SeqCst);
    };
    let (first, ()) = tokio::join!(first, driver);
    assert_eq!(
        first,
        Ok(Status::error(Some(
            "Process exited with code 1".to_string()
        )))
    );
    // The claim was given back: the uninstall of an app that is not installed is its own failure, not a refusal.
    assert_eq!(
        uninstall(&ctx, app, false, &removal, &*world.mover, &ports).await,
        Err("gog_uninstall:failed".to_string())
    );
}

// ---------------------------------------------------------------------------------------------------------
// An import with no install info (`gog-import-without-install-info-answers-an-error`)
// ---------------------------------------------------------------------------------------------------------

/// An import whose `gogdl info` answers nothing (the real `info-unknown-app` transcript: exit 1, "unable to proceed") answers
/// `error` with one fixed line and records nothing (`gog-import-without-install-info-answers-an-error`). The TS returned from
/// `GOGLibrary.importGame` without a record and `GOGGame.importGame` answered the run's own result, which has no `error`: the
/// answer was done and the game was not installed. No recorded case reaches the arm (each has an info answer), so the case is the
/// scratch-copy import with its `info` reply swapped for the transcript.
#[tokio::test(start_paused = true)]
async fn an_import_without_install_info_answers_an_error_and_records_nothing() {
    let name = "import--darwin--scratch-copy";
    let mut golden = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1;
    golden["reply"][1] = json!({
        "source": "real",
        "transcript": "info-unknown-app",
        "fragment": "recorded",
        "crlf": false,
        "exit": { "code": 1, "signal": null }
    });
    golden["reply"].as_array_mut().unwrap().truncate(2);
    let world = build_world(name, &golden).unwrap();
    let answer = drive_lifecycle(&world, name, &golden)
        .await
        .expect("the op answers");
    let want = "Failed to import 1769415595: no install info";
    assert_eq!(answer["error"], json!(want));
    assert!(answer.get("redistQueue").is_none(), "no queue element");

    // One line, fixed text, no folder and no runtime message (the transcript's own text is gogdl's, not Rust's).
    let lines: Vec<(String, String, String)> = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, _, text)| text.contains("no install info"))
        .cloned()
        .collect();
    assert_eq!(lines.len(), 1, "logged once: {lines:?}");
    assert_eq!(lines[0].0, "error");
    assert_eq!(lines[0].2, want);

    // Nothing recorded, nothing pushed to the library.
    let installed = match store(&world.ctx, GogStore::Installed)
        .ok()
        .and_then(|s| s.get("installed"))
    {
        Some(list) => world.roots.normalise_value(&list.to_value()),
        None => json!([]),
    };
    assert_eq!(installed, golden["installed"]["before"]);
    assert!(
        !world
            .recorder
            .frames
            .lock()
            .unwrap()
            .iter()
            .any(|(channel, _)| channel == "pushGameToLibrary"),
        "a failed import pushes nothing"
    );
}

// ---------------------------------------------------------------------------------------------------------
// The mover writes only inside its profile (92-31)
// ---------------------------------------------------------------------------------------------------------

/// A scripted move that worked, whose destination the case built in Windows form: on macOS and Linux a path that starts with `\`
/// is relative, so a mover that made it would create a backslash-named folder under the working directory (the crate directory).
/// The mover maps a Windows spelling of a profile path back into the profile, and refuses (recording it, making nothing) any other
/// destination: relative on this host, outside the profile, or climbing out of it.
#[tokio::test(start_paused = true)]
async fn the_lifecycle_mover_makes_folders_only_inside_its_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let root = PathBuf::from(plain_root(
        &tmp.path().canonicalize().unwrap().to_string_lossy(),
    ));
    let stray = format!("gamelib-92-31-stray-{}", std::process::id());
    let relative = format!("\\{stray}\\home\\moved\\Game.app");
    let outside = root
        .parent()
        .unwrap()
        .join(format!("{stray}-outside"))
        .to_string_lossy()
        .into_owned();
    let climbing = format!("{}/../{stray}-climbed", root.to_string_lossy());
    let windows_form = format!(
        "{}\\home\\moved\\Game.app",
        root.to_string_lossy().replace('/', "\\")
    );
    let mut scripted = ScriptedMover::new();
    for _ in 0..4 {
        scripted = scripted.spawning(ScriptedRun::exiting(Some(0)));
    }
    let mover = LifecycleMover::new(
        Arc::new(Recorder::default()),
        root.clone(),
        scripted,
        &json!({}),
    )
    .unwrap();
    for destination in [&relative, &outside, &climbing, &windows_form] {
        let args = vec!["source".to_string(), destination.clone()];
        mover.spawn("robocopy", &args, None).await.unwrap();
    }

    assert_eq!(
        mover.refusals(),
        vec![relative.clone(), outside.clone(), climbing.clone()],
        "the relative, outside and climbing destinations are refused, in order, naming each"
    );
    assert!(
        !Path::new(&relative).exists() && !Path::new(&outside).exists(),
        "nothing is created for a refused destination"
    );
    assert!(
        !root
            .parent()
            .unwrap()
            .join(format!("{stray}-climbed"))
            .exists(),
        "a destination that climbs out of the profile makes nothing"
    );
    assert!(
        root.join("home").join("moved").join("Game.app").is_dir(),
        "a Windows-form spelling of a profile path is made at its host path inside the profile"
    );
}

// ---------------------------------------------------------------------------------------------------------
// A move whose record fails (`gog-move-undoes-when-the-record-fails`)
// ---------------------------------------------------------------------------------------------------------

/// What happens to `installed.json` as the forward move ends, so the new path cannot be written to it.
#[derive(Clone, Copy)]
enum Race {
    /// A force-uninstall racing the move: the game has no record any more.
    ForceUninstall,
    /// The file is a folder now: the record is there in memory and every write is refused.
    BlockTheStore,
}

/// A mover that runs `race` as the forward move ends.
struct RaceMover<'a> {
    inner: &'a LifecycleMover,
    ctx: gamelib_gog::ctx::GogCtx,
    app: &'static str,
    race: Race,
    dropped: std::sync::atomic::AtomicBool,
}

impl MoveSpawner for RaceMover<'_> {
    fn probe<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        timeout: std::time::Duration,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        self.inner.probe(command, args, timeout)
    }

    fn spawn<'a>(
        &'a self,
        command: &'a str,
        args: &'a [String],
        on_data: Option<OnData>,
    ) -> MoveFuture<'a, Result<RunOutcome, StartFailure>> {
        Box::pin(async move {
            let outcome = self.inner.spawn(command, args, on_data).await;
            if !self.dropped.swap(true, std::sync::atomic::Ordering::SeqCst) {
                match self.race {
                    Race::ForceUninstall => {
                        gamelib_gog::game::uninstall::force_uninstall(&self.ctx, self.app)
                            .await
                            .unwrap();
                    }
                    Race::BlockTheStore => {
                        // Opened first, so the store still answers from memory.
                        let installed = store(&self.ctx, GogStore::Installed).unwrap();
                        assert!(installed.get("installed").is_some());
                        let blocked = &self.ctx.paths.installed_json;
                        std::fs::remove_file(blocked).unwrap();
                        std::fs::create_dir(blocked).unwrap();
                        std::fs::write(blocked.join("in-the-way"), "x").unwrap();
                    }
                }
            }
            outcome
        })
    }

    fn copy_complete<'a>(
        &'a self,
        _source: &'a str,
        _destination: &'a str,
    ) -> MoveFuture<'a, bool> {
        Box::pin(async { true })
    }

    fn check_removal<'a>(
        &'a self,
        request: &'a gamelib_safety::wire::Request,
    ) -> MoveFuture<'a, gamelib_safety::wire::Reply> {
        self.inner.check_removal(request)
    }

    fn remove_tree<'a>(
        &'a self,
        request: &'a gamelib_safety::wire::Request,
    ) -> MoveFuture<'a, gamelib_safety::wire::RemoveReply> {
        self.inner.remove_tree(request)
    }
}

/// A move whose new path cannot be recorded (the game left the installed list as the files moved) moves the files back through
/// the same mover and answers an error: the files are never left where the record does not point. The TS logged the failure and
/// answered done.
#[tokio::test(start_paused = true)]
async fn a_failed_record_moves_the_files_back_and_answers_an_error() {
    a_move_whose_record_fails(
        Race::ForceUninstall,
        "the game is not in the installed list",
    )
    .await;
}

/// And when `installed.json` refuses the write of the new path (quick 261227-hqf): the TS could not tell.
#[tokio::test(start_paused = true)]
async fn a_refused_write_of_the_new_path_moves_the_files_back_and_answers_an_error() {
    a_move_whose_record_fails(Race::BlockTheStore, "installed.json could not be written").await;
}

async fn a_move_whose_record_fails(race: Race, why: &str) {
    use gamelib_core::process::Pipe;
    let name = "move--darwin--gnu-rsync";
    let case = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1;
    let world = build_world(name, &case).unwrap();
    let gnu = || {
        ScriptedRun::exiting(Some(0)).with_chunks(vec![(
            Pipe::Stdout,
            "rsync  version 3.2.7  protocol version 31".to_string(),
        )])
    };
    // The move and the move back: each probes rsync and runs it.
    let scripted = ScriptedMover::new()
        .probing(gnu())
        .spawning(ScriptedRun::exiting(Some(0)))
        .probing(gnu())
        .spawning(ScriptedRun::exiting(Some(0)));
    let lifecycle = LifecycleMover::new(
        world.recorder.clone(),
        world.roots.root.clone(),
        scripted,
        &json!({}),
    )
    .unwrap();
    let mover = RaceMover {
        inner: &lifecycle,
        ctx: world.ctx.clone(),
        app: world.app,
        race,
        dropped: std::sync::atomic::AtomicBool::new(false),
    };
    let removal = removal_of(&world);
    let old = world
        .roots
        .expand("<HOME>/Games/Hero_of_the_Kingdom_TLT3.app");
    let base = world.roots.expand("<HOME>/moved");
    let new = format!("{base}/{MAC_FOLDER}");

    let answer = move_install(
        &world.ctx,
        world.app,
        &base,
        &removal,
        &mover,
        &world.ports(),
    )
    .await
    .unwrap();

    assert_eq!(
        answer,
        Status::error(Some(format!(
            "Could not record the new install path ({why}); the files are back in the old folder"
        )))
    );
    for (_, _, text) in world.recorder.lines.lock().unwrap().iter() {
        assert!(!text.contains(&old) && !text.contains(&new), "{text}");
    }
    let flags = [
        "--archive",
        "--compress",
        "--no-human-readable",
        "--remove-source-files",
        "--info=name,progress",
    ];
    let rsync = |from: &str, to: &str| {
        let mut args: Vec<String> = flags.iter().map(ToString::to_string).collect();
        args.push(format!("{from}/"));
        args.push(to.to_string());
        MoveCall::Spawn {
            command: "rsync".to_string(),
            args,
        }
    };
    let probe = MoveCall::Probe {
        command: "rsync".to_string(),
        args: vec!["--version".to_string()],
        timeout_ms: 5000,
    };
    // The files go back to the old folder's parent: the move's source is the new folder.
    assert_eq!(
        lifecycle.process_calls(),
        vec![probe.clone(), rsync(&old, &new), probe, rsync(&new, &old)]
    );
    let asked: Vec<String> = lifecycle
        .safety
        .lock()
        .unwrap()
        .iter()
        .map(|(call, request)| {
            format!(
                "{call} {}",
                request["targets"][0]["path"].as_str().unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        asked,
        vec![
            format!("safety_check_removal {old}"),
            format!("safety_remove_tree {old}"),
            format!("safety_check_removal {new}"),
            format!("safety_remove_tree {new}"),
        ],
        "each copy's source folder goes through the guard"
    );
    let logged: Vec<String> = world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|(_, _, text)| text.clone())
        .collect();
    assert!(
        logged.contains(
            &"Error moving Capture Title to <path> GOG could not record the new install path; the files were moved back"
                .to_string()
        ),
        "{logged:?}"
    );
    assert!(
        logged
            .iter()
            .all(|line| !line.contains(&old) && !line.contains(&base)),
        "no line names a folder: {logged:?}"
    );
}

// ---------------------------------------------------------------------------------------------------------
// A setup that fails after the operation (92.2-32, WR-28)
// ---------------------------------------------------------------------------------------------------------

/// The case `name` as a Windows build whose gogdl manifest a setup walks.
fn windows_build_with_setup(name: &str) -> Value {
    let mut golden = golden_cases_in(&golden_dir("install"))
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap()
        .1;
    golden["installed"]["before"][0]["platform"] = json!("windows");
    // Any entry: the rig then seeds the manifest and the redistributables a setup reads.
    golden["disk"]["gogdlConfig"] = json!([{ "path": "manifests", "bytes": 1 }]);
    golden
}

/// The world's ports with the game in a bottle at `prefix` and `winepath -w` answering `winepaths` in order (then the path
/// itself), and the steps that record what the setup asked of Wine.
fn bottled_ports(
    world: &World,
    prefix: &Path,
    winepaths: &[&str],
) -> (InstallPorts, Arc<ScriptedSteps>) {
    let steps = Arc::new(ScriptedSteps {
        wine: Mutex::new(Vec::new()),
        settings: json!({ "winePrefix": prefix.to_string_lossy() }),
        lifecycle: true,
        recorder: world.recorder.clone(),
        wine_calls: Mutex::new(Vec::new()),
        winepaths: Mutex::new(winepaths.iter().map(|a| a.to_string()).collect()),
    });
    let ports = InstallPorts {
        steps: steps.clone(),
        ..world.ports()
    };
    (ports, steps)
}

/// The general-log lines about a setup that could not run: level, prefix, text.
fn setup_failure_lines(world: &World) -> Vec<(String, String, String)> {
    world
        .recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, _, text)| text.starts_with("Failed to run setup instructions"))
        .cloned()
        .collect()
}

/// Lists the world's game and one other in the bottle's `installed_games`, as `prepare_wine_begin` leaves it after a Play; the
/// file's path and the text written.
fn seed_installed_games(prefix: &Path, app: &str) -> (PathBuf, String) {
    let file = prefix.join(gamelib_launch::prepare::installed_games::FILE_NAME);
    let seed = json!([app, "other"]).to_string();
    std::fs::write(&file, &seed).unwrap();
    (file, seed)
}

/// The entries of the bottle's `installed_games`.
fn listed_games(file: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

/// A move whose files moved and whose new path was recorded answers done when the setup that follows fails; the failure is one
/// warning naming the title and the category, and no folder (`gog-move-setup-failure-is-a-warning`, WR-28). The failure also
/// takes the game out of the bottle's `installed_games`, so the next Play runs the setup again; a setup that works leaves the
/// file as it was (WR-30).
#[tokio::test(start_paused = true)]
async fn a_move_whose_setup_fails_still_answers_done_and_warns() {
    let name = "move--darwin--openrsync";
    let golden = windows_build_with_setup(name);
    // An empty `winepath` answer fails the setup; with a working one the same move warns of nothing.
    for (winepaths, fails) in [(&[""][..], true), (&[][..], false)] {
        let world = build_world(name, &golden).unwrap();
        let prefix = tempfile::tempdir().unwrap();
        let (ports, steps) = bottled_ports(&world, prefix.path(), winepaths);
        let new_parent = world.roots.expand("<HOME>/moved");
        let (marks, seed) = seed_installed_games(prefix.path(), world.app);

        let status = move_install(
            &world.ctx,
            world.app,
            &new_parent,
            &removal_of(&world),
            &*world.mover,
            &ports,
        )
        .await;

        assert_eq!(status, Ok(Status::done()), "setup fails: {fails}");
        let installed = store(&world.ctx, GogStore::Installed)
            .unwrap()
            .get("installed")
            .unwrap()
            .to_value();
        assert_eq!(
            installed[0]["install_path"],
            json!(format!("{new_parent}/{MAC_FOLDER}"))
        );
        assert!(
            !steps.wine_calls.lock().unwrap().is_empty(),
            "the setup reached Wine"
        );
        let expected = if fails {
            vec![(
                "warning".to_string(),
                "Gog".to_string(),
                format!(
                    "Failed to run setup instructions on move for {} Error: step",
                    world.title
                ),
            )]
        } else {
            Vec::new()
        };
        assert_eq!(setup_failure_lines(&world), expected);
        if fails {
            assert_eq!(listed_games(&marks), json!(["other"]));
        } else {
            assert_eq!(std::fs::read_to_string(&marks).unwrap(), seed);
        }
    }
}

/// An update whose files and record were written answers done when the setup that follows fails, after the same `done` status
/// and library push a clean update sends (`gog-update-setup-failure-is-a-warning`, WR-28). The failure also takes the game out
/// of the bottle's `installed_games` (WR-30).
#[tokio::test(start_paused = true)]
async fn an_update_whose_setup_fails_still_answers_done_and_warns() {
    let name = "update--darwin--capture-title";
    let mut golden = windows_build_with_setup(name);
    // The record is a Windows build, so the update asks the CDN for the Windows builds.
    for exchange in golden["http"].as_array_mut().unwrap() {
        let url = exchange["request"]["url"].as_str().unwrap();
        exchange["request"]["url"] = json!(url.replace("/os/osx/", "/os/windows/"));
    }
    let world = build_world(name, &golden).unwrap();
    let prefix = tempfile::tempdir().unwrap();
    let (ports, _) = bottled_ports(&world, prefix.path(), &[""]);
    let (marks, _) = seed_installed_games(prefix.path(), world.app);

    let status = update(&world.ctx, &world.host(), world.app, None, &ports).await;

    assert_eq!(status, Ok(unconfirmed()));
    let frames = world.recorder.frames.lock().unwrap().clone();
    let last: Vec<(&str, Option<&str>)> = frames
        .iter()
        .skip(frames.len().saturating_sub(2))
        .map(|(channel, args)| (channel.as_str(), args[0]["status"].as_str()))
        .collect();
    assert_eq!(
        last,
        vec![
            ("gameStatusUpdate", Some("done")),
            ("pushGameToLibrary", None)
        ]
    );
    assert_eq!(
        setup_failure_lines(&world),
        vec![(
            "warning".to_string(),
            "Gog".to_string(),
            "Failed to run setup instructions on update: step".to_string(),
        )]
    );
    assert_eq!(listed_games(&marks), json!(["other"]));
}

/// A move whose setup fails with an error no retry can cure (the record's language is not a language code) keeps the game in
/// the bottle's `installed_games`: a retry would fail the same way, and the launch hook keeps the mark too (WR-30).
#[tokio::test(start_paused = true)]
async fn a_move_whose_setup_cannot_finish_keeps_the_mark() {
    let name = "move--darwin--openrsync";
    let mut golden = windows_build_with_setup(name);
    golden["installed"]["before"][0]["language"] = json!("1");
    let world = build_world(name, &golden).unwrap();
    let prefix = tempfile::tempdir().unwrap();
    let (ports, _) = bottled_ports(&world, prefix.path(), &[]);
    let new_parent = world.roots.expand("<HOME>/moved");
    let (marks, seed) = seed_installed_games(prefix.path(), world.app);

    let status = move_install(
        &world.ctx,
        world.app,
        &new_parent,
        &removal_of(&world),
        &*world.mover,
        &ports,
    )
    .await;

    assert_eq!(status, Ok(Status::done()));
    assert_eq!(
        setup_failure_lines(&world),
        vec![(
            "warning".to_string(),
            "Gog".to_string(),
            format!(
                "Failed to run setup instructions on move for {} Error: language",
                world.title
            ),
        )]
    );
    assert_eq!(std::fs::read_to_string(&marks).unwrap(), seed);
}
