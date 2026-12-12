//! The Rust replay of the `install--` and `update--` cases of `golden/install` (92-11 recorded them from the real
//! `GOGGame.install` and `GOGGame.update`, D-13, D-15), through `gamelib_gog::game::{install, update}` over the rig in
//! `install_golden/mod.rs`.
//!
//! **The partition.** 92-16 replays `setup--` and `redist--` (`golden_setup.rs`), this plan `install--` and `update--`, 92-23
//! the rest (it adds its `PREFIXES_92_23` replay to this file and reuses the rig); a case with another prefix fails naming it,
//! so a case cannot fall between the plans.
//!
//! **What a case compares**, each against the recording and named in the failure: the answer (`result.returned`); every gogdl
//! call (the decoded command, so the order of its words is the builder's alone, the runner, the environment, the sanitizer, the
//! abort id, the log message prefix, the game's log writer); the renderer's `progressUpdate` and `gameStatusUpdate` frames and
//! the other frames it was pushed (`bus`); the log lines (the `Gog` prefix); `installed.json` after; the files under the
//! install folder and the gogdl config folder; the ordered timeline; and, for a Windows build, the elevated spawns, the
//! dialogs, the notifications and the awaiting-user frames.
//!
//! **Deltas** (`golden/install/deltas.json`, each held to its cases below):
//! - `gog-install-post-steps-run-in-ts`: `addShortcuts` and `checkInstalledMacArch` stay in the TS caller (Decision 3), so the
//!   recording's two timeline markers are not Rust's.
//! - `gog-progress-bus-events-are-sidecar-frames`: the TS emitted `progressUpdate-<app>` on its backend bus; Rust sends the same
//!   payload as one `gogProgress` frame, compared here to equal the `progressUpdate` it goes with.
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

use std::path::Path;

use gamelib_gog::command::GogdlCommand;
use gamelib_gog::game::install::install;
use gamelib_gog::game::update::update;
use gamelib_gog::game::{InstallArgs, Status, UpdateOverwrites};
use gamelib_gog::parse::progress::{Action, ProgressState, ResumeBaselines};
use gamelib_gog::stores::{store, GogStore};
use gamelib_gog::testing::{assert_floor, golden_cases_in, golden_dir};
use gamelib_launch::runner::call_runner::RunnerCallArgs;
use gamelib_launch::runner::sanitize::LogSanitizer;
use install_golden::{
    build_world, english, owner_of, replies_of, Owner, World, ACCESS_SENTINEL, BRANCH_SENTINEL,
    REFRESH_SENTINEL,
};
use serde_json::{json, Map, Value};

/// What this file compares, measured: the fifteen `install--` cases and the ten `update--` cases.
const INSTALL_FAMILY_FLOOR: usize = 25;

/// The delta keys of `golden/install/deltas.json` this file holds, with the cases each names (`None`: a fact of every case).
/// The file holds these keys and the two of 92-16 (`gog-required-redist-sorted-scan`, `gog-setup-bus-events-are-sidecar-frames`).
const DELTAS: &[(&str, &[&str])] = &[
    ("gog-install-post-steps-run-in-ts", &[]),
    ("gog-progress-bus-events-are-sidecar-frames", &[]),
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
        "gog-update-keeps-the-installed-branch",
        &["update--darwin--installed-dlcs-kept"],
    ),
    ("gog-update-clears-the-resume-baseline", &[]),
    ("gog-install-language-defaults-to-en-us", &[]),
    ("gog-update-dlc-uninstallers-scanned-in-name-order", &[]),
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
    // `gog-install-folder-name-error-says-why`: the answer carries the line the TS only logged.
    if named("gog-install-folder-name-error-says-why") {
        case["result"]["returned"] = json!({
            "status": "error",
            "error": "game info folder is undefined in GOG install"
        });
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

/// The two timeline markers of the TS-owned post steps.
const TS_ONLY_EVENTS: &[&str] = &["game.addShortcuts", "macArch.checkInstalledMacArch"];

/// The start of the Debug line both write for a manifest URL that failed.
const CDN_FAILURE_LINE: &str = "Failed to obtain manifest from CDN for ";
/// The start of the line both write for an unparseable `gogdl info` stdout.
const PARSE_FAILURE_LINE: &str = "Error when parsing JSON file on getInstallInfo ";

fn same(case: &str, facet: &str, got: Value, want: Value) -> Result<(), String> {
    if got == want {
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
    if got != want {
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

    // The sidecar's `gogProgress` frames are the `progressUpdate` payloads (delta `gog-progress-bus-events-are-sidecar-frames`).
    let sidecar = world.recorder.sidecar.lock().unwrap().clone();
    let progress_frames: Vec<Value> = sidecar
        .iter()
        .filter(|(channel, _)| channel == "gogProgress")
        .map(|(_, args)| args[0].clone())
        .collect();
    let updates: Vec<Value> = frames
        .iter()
        .filter(|(channel, _)| channel == "progressUpdate")
        .map(|(_, args)| args[0].clone())
        .collect();
    same(
        name,
        "gogProgress frames",
        Value::Array(progress_frames),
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
        want_logs.push(json!([line["level"], log_text(text)]));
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
        case["disk"]["gogdlConfig"].clone(),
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

    // A Windows build: the elevated spawns, the dialogs, the notifications and the awaiting-user frames.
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
}

/// `deltas.json` holds the keys this file names (and the keys of the other plans' replays), each with a reason.
#[test]
fn golden_install_deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("install").join("deltas.json")).expect("deltas.json");
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    for (key, _) in DELTAS {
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
    assert_eq!(drive(&world, name, &golden).await, Ok(Status::done()));
    assert_eq!(progress_for(&world.ctx).baseline(world.app), None);

    // Failed: the same output, then the exit.
    let mut failing = golden.clone();
    failing["reply"][1]["exit"]["code"] = json!(1);
    let world = build_world(name, &failing).unwrap();
    assert_eq!(drive(&world, name, &failing).await, Ok(Status::error(None)));
    assert_eq!(progress_for(&world.ctx).baseline(world.app), None);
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
    assert_eq!(drive(&world, name, &golden).await, Ok(Status::done()));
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
