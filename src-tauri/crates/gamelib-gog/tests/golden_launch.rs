//! The Rust replay of `golden/launch` (92-10 recorded it from the real `GOGGame.launch`, `getCyberpunkMods` and
//! `setCyberpunkModConfig` over a scripted launcher and runner, D-13): every case, through `gamelib_gog::launch`.
//!
//! A case names the platform, the game's install seed, the settings, the launcher's answers, the gogdl replies and the facts the
//! TS rig fixed. The replay builds a world over a disposable profile (`launch_golden`: a scripted runner that spawns nothing,
//! scripted launcher steps, recorders for the renderer, the UI and the logs), runs the entry and compares what the TS recorded:
//! the answer, what each gogdl call settled with and was handed, what comet was started with and wrote, the launcher calls, the
//! wine commands, the `spawnAsync` calls, the Rust channels, the status pushes, the dialogs, the general and per-game log lines,
//! the installed-store writes and the order of all of them.
//!
//! The golden's placeholders are real directories of the profile while a case runs and placeholders again in what is compared;
//! the sentinel tokens of the synthetic `auth` answer are `<TOKEN>` (T-92-131: a token anywhere else is a failure naming the
//! facet). `golden/launch/deltas.json` names every difference (D-13): each is a case whose expected answer the replay rewrites in
//! one named place ([`apply_deltas`]), and the tests that read the file prove the two agree.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod launch_golden;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use gamelib_engine::launch::step::{SelectArgs, SelectReply};
use gamelib_engine::testing::FixedClock;
use gamelib_gog::elevation::{ElevatedFuture, ElevatedSpawn, ElevationError};
use gamelib_gog::launch::{
    self,
    redmod::{cyberpunk_mods, set_cyberpunk_mod_config},
    steps::{prefix_updated_hook, LaunchError},
    LaunchArguments, LaunchRequest,
};
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::runner::SeamFuture;
use gamelib_gog::setup::{SetupSteps, StepFailed, WineCommand};
use gamelib_gog::stores::{store, GogStore};
use gamelib_gog::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use gamelib_launch::prepare::installed_games;
use gamelib_launch::runner::call_runner::note_handler_verdict;
use gamelib_launch::runner::error_handler::HandlerVerdict;
use gamelib_launch::runner::stream::LogHandOff;
use gamelib_log::frame::FrameTarget;
use launch_golden::{
    build_world, build_world_on_clock, call_value, same_on_host, Sentinels, World,
};
use serde_json::{json, Value};

/// The text a run that cannot start answers with.
const RUN_ERROR_TEXT: &str = "runner binary is a stale flat layout";
const SLICE: &str = "launch";
/// The cases the oracle records (`LAUNCH_FLOOR` of `launch.oracle.test.ts`): the committed MANIFEST says no fewer.
const LAUNCH_FLOOR: usize = 56;
/// The tracer case: the native mac launch.
const TRACER: &str = "launch--darwin--native";
/// The differences `deltas.json` names; the file holds exactly these.
const DELTAS: [&str; 12] = [
    "gog-redmod-logs-to-the-game-log-under-gog",
    "gog-comet-stopped-on-every-launch-outcome",
    "gog-comet-redacts-tokens-across-chunks",
    "gog-redmod-success-launches-the-game",
    "gog-launch-prefix-log-names-no-path",
    "gog-comet-disabled-log-is-not-observed",
    "gog-launch-runner-rejection-text-is-fixed",
    "gog-launch-setup-runs-on-the-launch-engine",
    "gog-launch-failure-says-the-game-did-not-start",
    "gog-launch-setup-failure-launches-or-retries-once",
    "gog-launch-disable-umu-ignored",
    "gog-comet-values-joined-to-their-flags",
];

// ---------------------------------------------------------------------------------------------------------
// Deltas
// ---------------------------------------------------------------------------------------------------------

/// What the golden expects after the named differences: each rewrite is one case's, documented in `deltas.json`. A case can be
/// named by more than one difference; each one is its own function.
fn apply_deltas(id: &str, expected: &mut Value) {
    delta_prefix_log(id, expected);
    delta_setup_on_the_launch_engine(id, expected);
    delta_comet_disabled_log(id, expected);
    delta_run_error_text(id, expected);
    delta_redmod_success(id, expected);
    delta_comet_split_token(id, expected);
    delta_comet_stopped(id, expected);
    delta_redmod_log(id, expected);
    delta_did_not_start(id, expected);
    delta_disable_umu_ignored(id, expected);
    delta_comet_joined_values(id, expected);
}

/// `gog-comet-values-joined-to-their-flags` (quick 261230-qo8): comet is handed `<flag>=<value>`. The TS passed the two as
/// two arguments, and comet reads a value of its own that begins with a dash as an option.
fn delta_comet_joined_values(id: &str, expected: &mut Value) {
    if !matches!(
        id,
        "launch--darwin--comet-alt-bin"
            | "launch--darwin--comet-disable-logs"
            | "launch--darwin--comet-killed-after-abort"
            | "launch--darwin--comet-killed-after-runner-error"
            | "launch--darwin--comet-redacts-token-substrings"
            | "launch--darwin--comet-runner-throws"
            | "launch--darwin--comet-started"
            | "launch--darwin--comet-token-split-across-chunks"
    ) {
        return;
    }
    let argv = expected["comet"]["spawn"]["argv"]
        .as_array()
        .expect("comet's recorded argv");
    let mut recorded = argv.iter().filter_map(Value::as_str);
    let mut joined = Vec::new();
    while let Some(flag) = recorded.next() {
        if flag == "--quit" {
            joined.push(json!(flag));
            continue;
        }
        let value = recorded.next().expect("the flag's value");
        joined.push(json!(format!("{flag}={value}")));
    }
    expected["comet"]["spawn"]["argv"] = Value::Array(joined);
}

/// `gog-launch-disable-umu-ignored` (quick 261227-k0y): the Disable umu setting is retired and a saved `true` is not read,
/// so this case launches as its sibling without the setting does. The recorded input keeps it.
fn delta_disable_umu_ignored(id: &str, expected: &mut Value) {
    if id != "launch--linux--proton-umu-disabled" {
        return;
    }
    let (_, sibling) = case_named("launch--linux--proton-umu");
    expected["runnerCalls"] = sibling["runnerCalls"].clone();
    expected["timeline"] = sibling["timeline"].clone();
    let calls = sibling["rust"].as_array().expect("the sibling's calls");
    let at = calls
        .iter()
        .position(|call| call[0] == "info_umu_get")
        .expect("the sibling asks for the umu id");
    expected["rust"]
        .as_array_mut()
        .expect("the case's calls")
        .insert(at, calls[at].clone());
}

/// G-92.2-2: a launch that failed before the game ran, or right as it started, says so in one dialog. The TS only
/// logged it.
fn delta_did_not_start(id: &str, expected: &mut Value) {
    if !matches!(
        id,
        "launch--darwin--runner-error"
            | "launch--darwin--comet-killed-after-runner-error"
            | "launch--darwin--comet-runner-throws"
    ) {
        return;
    }
    expected["dialogs"] = json!([did_not_start()]);
    let timeline = expected["timeline"].as_array_mut().expect("timeline");
    let at = timeline
        .iter()
        .rposition(|entry| entry.as_str() == Some("flushLogForwarder"))
        .expect("the launch's last step");
    timeline.splice(
        at..at,
        [
            json!("appState.raiseMainWindowForInAppDialog"),
            json!("frontend showDialog Launch aborted"),
        ],
    );
}

/// The one dialog of a launch that did not start.
fn did_not_start() -> Value {
    json!({
        "title": "Launch aborted",
        "message": format!(
            "{} didn't start. Check the launch log (Settings > Logs).",
            launch_golden::TITLE
        ),
        "type": "ERROR",
    })
}

/// The general log names no path (Prohibition 1): the line says what happened to the prefix, not where.
fn delta_prefix_log(id: &str, expected: &mut Value) {
    if matches!(
        id,
        "setup--darwin--prefix-updated" | "setup--darwin--engine-refused"
    ) {
        expected["logs"][0]["text"] = json!("Created/Updated Wineprefix");
    }
}

/// G-92.2-2: the setup inside a launch runs on the engine the launch selected, so neither case asks the engine step or the
/// Wine check again, and a step that would have refused no longer skips the setup: that case runs it, as the other does.
fn delta_setup_on_the_launch_engine(id: &str, expected: &mut Value) {
    let refused = match id {
        "setup--darwin--prefix-updated" => false,
        "setup--darwin--engine-refused" => true,
        _ => return,
    };
    const CHANNELS: [&str; 2] = ["engine_launch_select", "launch_check_wine_before_launch"];
    let rust = expected["rust"].as_array_mut().expect("rust");
    rust.retain(|call| !CHANNELS.iter().any(|channel| call[0] == json!(channel)));
    let timeline = expected["timeline"].as_array_mut().expect("timeline");
    let gone: Vec<usize> = (0..timeline.len())
        .filter(|at| {
            CHANNELS
                .iter()
                .any(|channel| timeline[*at] == json!(format!("rust {channel}")))
        })
        .collect();
    timeline.retain(|entry| {
        !CHANNELS
            .iter()
            .any(|channel| *entry == json!(format!("rust {channel}")))
    });
    for log in expected["logs"].as_array_mut().expect("logs") {
        let step = log["step"].as_u64().unwrap_or(0) as usize;
        let before = gone.iter().filter(|at| **at < step).count();
        log["step"] = json!(step - before);
    }
    if !refused {
        return;
    }
    // What running the setup records, read from the recording of the case that ran it.
    let (_, ran) = case_named("setup--darwin--prefix-updated");
    let verify = ran["launcherCalls"]
        .as_array()
        .and_then(|calls| {
            calls
                .iter()
                .find(|c| c["step"] == json!("verifyWinePrefix"))
        })
        .expect("the setup that ran verified its prefix")
        .clone();
    expected["launcherCalls"]
        .as_array_mut()
        .expect("launcherCalls")
        .push(verify);
    let timeline = expected["timeline"].as_array_mut().expect("timeline");
    let at = timeline
        .iter()
        .position(|entry| entry.as_str() == Some("frontend gameStatusUpdate launching"))
        .expect("the hook's status is on the timeline");
    timeline.insert(at, json!("launcher.verifyWinePrefix"));
    // The `no usable engine` line gives way to what the setup says, one step later (after the prefix check).
    let mut no_manifest = ran["logs"][1].clone();
    no_manifest["step"] = json!(at + 1);
    expected["logs"][1] = no_manifest;
}

/// A disabled comet log sends nothing, so nothing observes the lines the TS writer was handed and dropped.
fn delta_comet_disabled_log(id: &str, expected: &mut Value) {
    if id != "launch--darwin--comet-disable-logs" {
        return;
    }
    expected["comet"]["lines"] = json!([]);
    let removed: Vec<usize> = expected["timeline"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, entry)| entry.as_str() == Some("comet log"))
        .map(|(at, _)| at)
        .collect();
    if let Some(items) = expected["timeline"].as_array_mut() {
        items.retain(|entry| entry.as_str() != Some("comet log"));
    }
    for log in expected["logs"].as_array_mut().into_iter().flatten() {
        let step = log["step"].as_u64().unwrap_or(0) as usize;
        let before = removed.iter().filter(|at| **at < step).count();
        log["step"] = json!(step - before);
    }
}

/// The TS logged the JavaScript error a rejected run threw; the launch logs the fixed text of the failure (a run that cannot
/// start answers `RunError`, whose text never names a path or an argument).
fn delta_run_error_text(id: &str, expected: &mut Value) {
    if id != "launch--darwin--comet-runner-throws" {
        return;
    }
    expected["logs"][1]["text"] = json!(format!("Error: {RUN_ERROR_TEXT}"));
    expected["writerLines"][1]["text"] = json!(format!("Error: {RUN_ERROR_TEXT}"));
    if let Some(items) = expected["timeline"].as_array_mut() {
        for entry in items {
            if entry.as_str() == Some("writer ERROR Error: synthetic runner rejection") {
                *entry = json!(format!("writer ERROR Error: {RUN_ERROR_TEXT}"));
            }
        }
    }
}

/// D-13 (d): REDmod's output is the game's own log. The TS also wrote its stdout into `gamelib.log` at Info under `Gog`, and the
/// `No mods selected` warning without the `Gog` prefix every other line of the launch carries.
fn delta_redmod_log(id: &str, expected: &mut Value) {
    if !id.starts_with("cyberpunk--") || expected["input"].get("deploy").is_none() {
        return;
    }
    let stdout = expected["input"]["deploy"]["stdout"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let Some(logs) = expected["logs"].as_array_mut() else {
        return;
    };
    logs.retain(|log| {
        !(log["level"] == json!("info")
            && log["prefix"] == json!("Gog")
            && log["text"] == json!(stdout))
    });
    for log in logs {
        if log["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("No mods selected"))
        {
            log["prefix"] = json!("Gog");
        }
    }
}

/// D-13 (c): comet is stopped when the run could not go on too. The stop is a `Killing Comet!` line and the abort (the TS
/// `unregister` and `kill`), before the exception lines.
fn delta_comet_stopped(id: &str, expected: &mut Value) {
    if id != "launch--darwin--comet-runner-throws" {
        return;
    }
    expected["comet"]["unregister"] = json!(true);
    expected["comet"]["kill"] = json!(true);
    let at = expected["timeline"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .position(|e| e.as_str().is_some_and(|e| e.starts_with("writer ERROR")))
        })
        .expect("the exception is on the timeline");
    if let Some(items) = expected["timeline"].as_array_mut() {
        items.insert(at, json!("comet kill"));
        items.insert(at, json!("comet unregister"));
    }
    let logs = expected["logs"].as_array_mut().expect("logs");
    let last = logs.len() - 1;
    logs[last]["step"] = json!(at + 2);
    logs.insert(
        last,
        json!({ "step": at, "level": "info", "prefix": "Gog", "text": "Killing Comet!" }),
    );
}

/// D-13 (b): a token cut across two chunks is redacted whole. The first piece is held until the second arrives, so the text
/// before the token is written alone and the rest follows with the token replaced.
fn delta_comet_split_token(id: &str, expected: &mut Value) {
    if id == "launch--darwin--comet-token-split-across-chunks" {
        expected["comet"]["lines"] = json!(["access=", "<redacted> end\n"]);
    }
}

/// D-13 (a): a deploy whose stderr holds `deploy has succeeded` worked, so the game starts: the case is the launch of
/// `cyberpunk--darwin--redmod-deploy` (the same gogdl call, `--prefer-task 0` and all) after the deploy's own lines, with no
/// failure dialog.
fn delta_redmod_success(id: &str, expected: &mut Value) {
    if id != "cyberpunk--darwin--redmod-stderr-success-quirk" {
        return;
    }
    let (_, launched) = case_named("cyberpunk--darwin--redmod-deploy");
    expected["runnerCalls"] = launched["runnerCalls"].clone();
    expected["delivered"] = json!([[]]);
    expected["result"]["execResults"] = launched["result"]["execResults"].clone();
    expected["dialogs"] = json!([]);
    expected["statusUpdates"] = launched["statusUpdates"].clone();
    expected["comet"]["writer"] = json!({ "runner": "comet" });
    let upto = expected["timeline"]
        .as_array()
        .and_then(|items| items.iter().position(|e| e.as_str() == Some("writer raw")))
        .expect("the deploy's log write is on the timeline");
    let mut timeline: Vec<Value> = expected["timeline"].as_array().unwrap()[..=upto].to_vec();
    timeline.extend(
        [
            "frontend gameStatusUpdate playing",
            "runner launch",
            "flushLogForwarder",
        ]
        .map(|e| json!(e)),
    );
    expected["timeline"] = Value::Array(timeline);
}

// ---------------------------------------------------------------------------------------------------------
// Running a case
// ---------------------------------------------------------------------------------------------------------

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

fn values(list: &std::sync::Mutex<Vec<Value>>) -> Value {
    Value::Array(list.lock().unwrap().clone())
}

/// The funnel's `launch` frame of a case.
fn request_of(world: &World, input: &Value) -> LaunchRequest {
    let launch = &input["launch"];
    LaunchRequest {
        app_name: world.app.clone(),
        launch_arguments: launch
            .get("launchArguments")
            .map(|arguments| serde_json::from_value::<LaunchArguments>(arguments.clone()).unwrap()),
        args: launch["args"]
            .as_array()
            .map(|args| {
                args.iter()
                    .filter_map(|a| a.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        no_gui: false,
        log: LogHandOff {
            target: FrameTarget {
                kind: "game".to_string(),
                app_name: Some(world.app.clone()),
                runner: Some("gog".to_string()),
                log_type: Some("launch".to_string()),
            },
            disabled: false,
            rotate: true,
        },
        host: world.host.clone(),
    }
}

/// Runs the case's entry, answering what the TS answered.
async fn run_entry(world: &World, golden: &Value) -> Result<Value, String> {
    match golden["entry"].as_str().ok_or("entry")? {
        "answerFunnelHook launch" => {
            let outcome = launch::launch(
                &world.ctx,
                world.steps.as_ref(),
                request_of(world, &golden["input"]),
            )
            .await;
            Ok(outcome.to_value())
        }
        "GOGLibraryManager.getCyberpunkMods" => Ok(json!(cyberpunk_mods(&world.ctx))),
        "GOGLibraryManager.setCyberpunkModConfig" => {
            set_cyberpunk_mod_config(&world.ctx, true, &["modB".to_string()]);
            Ok(Value::Null)
        }
        other => Err(format!("an entry this replay does not know: {other}")),
    }
}

/// The golden's words for what the replay recorded: placeholders for the profile's directories, `<TOKEN>` for the two tokens,
/// `<USER_ID>` and `<USERNAME>`.
fn words(world: &World, value: &Value) -> Value {
    let tokens = &world.tokens;
    let text = |t: &str| {
        world
            .roots
            .normalise(t)
            .replace(tokens.access.as_str(), "<TOKEN>")
            .replace(tokens.refresh.as_str(), "<TOKEN>")
            .replace(tokens.user_id.as_str(), "<USER_ID>")
            .replace(tokens.username.as_str(), "<USERNAME>")
    };
    launch_golden::map_strings(value, &text)
}

/// T-92-131: a token is allowed in the runner calls' argv and env (comet's own argv), in what gogdl's `auth` printed and
/// nowhere else.
fn guard(world: &World, facets: &[(&str, Value)]) -> Result<(), String> {
    for (name, facet) in facets {
        let text = facet.to_string();
        for token in [&world.tokens.access, &world.tokens.refresh] {
            if text.contains(token.as_str()) {
                return Err(format!("token leaked into {name}"));
            }
        }
    }
    Ok(())
}

/// The comet facet of a golden: what it was started with, what its log was written, whether it was stopped.
fn comet_facet(world: &World, expected_has_writer: bool) -> Value {
    let started = world.runner.comet_call.lock().unwrap().clone();
    let spawn = started.as_ref().map(|call| {
        let cmd = match &call.runner.dir {
            Some(dir) => format!("{dir}/{}", call.runner.bin),
            None => call.runner.bin.clone(),
        };
        json!({ "cmd": cmd, "argv": call.command_parts, "id": call.abort_id })
    });
    let disable_logs = world.input["settings"]["disableLogs"] == json!(true);
    let writer = if expected_has_writer {
        if disable_logs {
            json!({ "runner": "comet", "disableLogs": true })
        } else {
            json!({ "runner": "comet" })
        }
    } else {
        Value::Null
    };
    json!({
        "spawn": spawn,
        "lines": world.recorded.comet_lines.lock().unwrap().clone(),
        "unregister": *world.runner.comet_unregistered.lock().unwrap(),
        "kill": *world.runner.comet_killed.lock().unwrap(),
        "writer": writer,
    })
}

/// One golden case against the Rust launch.
async fn replay_case(id: &str, golden: &Value) -> Result<(), String> {
    check(golden["case"] == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 24] = [
        "family",
        "case",
        "platform",
        "entry",
        "input",
        "reply",
        "runnerCalls",
        "delivered",
        "result",
        "rust",
        "http",
        "threw",
        "replyNote",
        "launcherCalls",
        "wineCommands",
        "spawnAsync",
        "comet",
        "statusUpdates",
        "dialogs",
        "bus",
        "logs",
        "writerLines",
        "storeWrites",
        "timeline",
    ];
    for key in golden
        .as_object()
        .ok_or("the case is not an object")?
        .keys()
    {
        check(KNOWN_KEYS.contains(&key.as_str()), || {
            format!("the golden has a facet this replay does not compare: {key}")
        })?;
    }
    let world = build_world(id, golden, Sentinels::default(), None)?;
    let answer = run_entry(&world, golden).await?;

    let mut expected = golden.clone();
    apply_deltas(id, &mut expected);

    // The answer and what each gogdl call settled with.
    let got_answer = words(&world, &answer);
    check(
        same_on_host(&got_answer, &expected["result"]["returned"]),
        || {
            format!(
                "the answer is {got_answer}, golden {}",
                expected["result"]["returned"]
            )
        },
    )?;
    let exec = Value::Array(world.runner.exec_results.lock().unwrap().clone());
    let got_exec = words(&world, &exec);
    check(
        same_on_host(&got_exec, &expected["result"]["execResults"]),
        || {
            format!(
                "the run results are {got_exec}, golden {}",
                expected["result"]["execResults"]
            )
        },
    )?;

    // Every gogdl call, in the shape the TS recorded it.
    let calls: Vec<Value> = world
        .runner
        .calls
        .lock()
        .unwrap()
        .iter()
        .map(|call| call_value(call, &world.roots))
        .collect();
    let got_calls = words(&world, &Value::Array(calls));
    // The runner's own log target is the call's, not the caller's: it is not compared.
    let mut want_calls = expected["runnerCalls"].clone();
    for call in want_calls.as_array_mut().into_iter().flatten() {
        if let Some(targets) = call["logTargets"].as_array_mut() {
            targets.retain(|t| t["target"]["kind"] != json!("runner"));
        }
    }
    check(same_on_host(&got_calls, &want_calls), || {
        format!("runner calls differ.\nRust:   {got_calls}\ngolden: {want_calls}")
    })?;
    let delivered = json!(world.runner.delivered.lock().unwrap().clone());
    let got_delivered = words(&world, &delivered);
    check(same_on_host(&got_delivered, &expected["delivered"]), || {
        format!(
            "delivered output differs.\nRust:   {got_delivered}\ngolden: {}",
            expected["delivered"]
        )
    })?;

    // The launcher, the wine commands, the spawns and the Rust channels.
    let played = world
        .recorded
        .status_updates
        .lock()
        .unwrap()
        .iter()
        .any(|update| update["status"] == json!("playing"));
    let comet = comet_facet(&world, played);
    let mut facets: Vec<(&str, Value, Value)> = vec![
        (
            "launcherCalls",
            values(&world.records.launcher_calls),
            expected["launcherCalls"].clone(),
        ),
        (
            "wineCommands",
            values(&world.records.wine_commands),
            expected["wineCommands"].clone(),
        ),
        (
            "spawnAsync",
            values(&world.records.spawn_async),
            expected["spawnAsync"].clone(),
        ),
        (
            "rust",
            values(&world.records.rust),
            expected["rust"].clone(),
        ),
        (
            "statusUpdates",
            values(&world.recorded.status_updates),
            expected["statusUpdates"].clone(),
        ),
        (
            "dialogs",
            values(&world.recorded.dialogs),
            expected["dialogs"].clone(),
        ),
        ("bus", values(&world.recorded.bus), expected["bus"].clone()),
        (
            "logs",
            values(&world.recorded.logs),
            expected["logs"].clone(),
        ),
        (
            "writerLines",
            values(&world.recorded.writer_lines),
            expected["writerLines"].clone(),
        ),
        (
            "storeWrites",
            values(&world.recorded.store_writes),
            expected["storeWrites"].clone(),
        ),
        ("comet", comet.clone(), expected["comet"].clone()),
        ("http", json!([]), expected["http"].clone()),
    ];
    // The split token's two ranges are how the golden writes the pieces a per-chunk redaction left.
    let split = world
        .tokens
        .access
        .split_at(10.min(world.tokens.access.len()));
    let guarded: Vec<(&str, Value)> = facets
        .iter()
        .filter(|(name, _, _)| *name != "comet")
        .map(|(name, got, _)| (*name, got.clone()))
        .collect();
    guard(&world, &guarded)?;
    guard(&world, &[("comet.lines", comet["lines"].clone())])?;
    for (name, got, want) in facets.iter_mut() {
        let mut got = words(&world, got);
        if *name == "comet" {
            let lines: Vec<Value> = got["lines"]
                .as_array()
                .map(|lines| {
                    lines
                        .iter()
                        .map(|line| {
                            let text = line.as_str().unwrap_or_default();
                            json!(text
                                .replace(split.0, "<TOKEN:0-10>")
                                .replace(split.1, "<TOKEN:10->"))
                        })
                        .collect()
                })
                .unwrap_or_default();
            got["lines"] = Value::Array(lines);
        }
        check(same_on_host(&got, want), || {
            format!("{name} differ.\nRust:   {got}\ngolden: {want}")
        })?;
    }

    // The order of everything. The TS-only forwarder flush has no counterpart.
    let got_order: Vec<String> = world
        .recorded
        .timeline
        .lock()
        .unwrap()
        .iter()
        .map(|entry| {
            words(&world, &json!(entry))
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    let want_order: Vec<String> = expected["timeline"]
        .as_array()
        .ok_or("timeline")?
        .iter()
        .filter_map(Value::as_str)
        .filter(|entry| *entry != "flushLogForwarder")
        .map(str::to_string)
        .collect();
    check(same_on_host(&json!(got_order), &json!(want_order)), || {
        format!("order differs.\nRust:   {got_order:?}\ngolden: {want_order:?}")
    })?;

    // Nothing is left holding the exit.
    check(
        world.shutdown.drain(Duration::from_millis(100)).is_empty(),
        || "a registrant is still held after the op".to_string(),
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------------------

/// Every case of the slice (`deltas.json` is the list of differences, not a case).
fn cases() -> Vec<(String, Value)> {
    golden_cases(SLICE)
        .into_iter()
        .filter(|(id, _)| id != "deltas")
        .collect()
}

fn case_named(name: &str) -> (String, Value) {
    cases()
        .into_iter()
        .find(|(id, _)| id == name)
        .unwrap_or_else(|| panic!("no case {name}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tracer_replays_the_native_mac_launch() {
    let (id, golden) = case_named(TRACER);
    replay_case(&id, &golden)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_launch_golden_replays() {
    let all = cases();
    let mut failures = Vec::new();
    for (id, golden) in &all {
        if let Err(error) = replay_case(id, golden).await {
            failures.push(format!("{id}: {error}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, all.len(), "MANIFEST count");
    assert_eq!(floor, LAUNCH_FLOOR, "MANIFEST floor");
    assert_floor("launch", all.len(), floor);
}

/// G-92.2-2: a setup inside a launch runs on the engine the launch selected. It asks no engine step of its own and releases
/// none, whatever a second step would have answered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_setup_inside_a_launch_asks_no_engine_step_and_releases_no_engine() {
    for name in [
        "setup--darwin--prefix-updated",
        "setup--darwin--engine-refused",
    ] {
        let (id, golden) = case_named(name);
        let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
        run_entry(&world, &golden).await.unwrap();
        assert_eq!(
            (
                world.records.engine_steps.load(Ordering::SeqCst),
                world.records.engine_releases.load(Ordering::SeqCst),
            ),
            (0, 0),
            "{id}: (engine steps, engine releases)"
        );
    }
}

/// A setup that only checks its prefix: it runs on the launch's settings, so the engine side is never asked. A setup checks
/// its prefix once, so `runs` counts the setups. With `hangs`, that check never answers.
#[derive(Default)]
struct HookSetup {
    runs: AtomicUsize,
    hangs: bool,
}

impl SetupSteps for HookSetup {
    fn game_settings(&self, _app_name: &str) -> Value {
        json!({})
    }

    fn engine_step<'a>(&'a self, _args: SelectArgs) -> SeamFuture<'a, SelectReply> {
        unreachable!("a setup inside a launch asks no engine step")
    }

    fn launch_settings(&self, _key: &str, _stored: &Value) -> Value {
        unreachable!("the launch settings are handed in")
    }

    fn end_engine_launch(&self, _key: &str) {
        unreachable!("a setup inside a launch releases no engine")
    }

    fn check_wine<'a>(&'a self, _app: &'a str, _settings: &'a Value) -> SeamFuture<'a, bool> {
        unreachable!("the launch checked its Wine")
    }

    fn verify_wine_prefix<'a>(
        &'a self,
        _settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        if self.hangs {
            return Box::pin(std::future::pending());
        }
        Box::pin(async { Ok(()) })
    }

    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        _settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, StepFailed>> {
        Box::pin(async move { Ok(path.to_string()) })
    }

    fn run_wine_command<'a>(
        &'a self,
        _command: WineCommand,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async { Ok(()) })
    }
}

struct NoSpawn;

impl ElevatedSpawn for NoSpawn {
    fn spawn<'a>(&'a self, _args: Vec<String>, _cwd: Option<String>) -> ElevatedFuture<'a> {
        Box::pin(async { Err(ElevationError::Spawn) })
    }
}

/// Runs the launch's prefix hook for the setup case's game, with `installed_games` holding `listed` in a marked folder.
/// `broken` makes the game's manifest unreadable, so the setup fails. Answers the hook's answer, the file afterwards and
/// the general log.
async fn run_hook(broken: bool, listed: &str) -> (Result<(), LaunchError>, String, Vec<Value>) {
    let (id, golden) = case_named("setup--darwin--prefix-updated");
    let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
    if broken {
        // A manifest that is there and cannot be read.
        std::fs::create_dir_all(world.ctx.paths.manifests_dir.join(&world.app)).unwrap();
    }
    let folder = world.roots.root.join("bottle");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(installed_games::FILE_NAME), listed).unwrap();

    let answer = prefix_updated_hook(
        &world.ctx,
        &HookSetup::default(),
        &NoSpawn,
        false,
        &world.app,
        &json!({}),
        Some(&folder),
    )
    .await;

    let file = std::fs::read_to_string(folder.join(installed_games::FILE_NAME)).unwrap();
    let logs = world.recorded.logs.lock().unwrap().clone();
    (answer, file, logs)
}

/// G-92.2-2: the folder was marked before the setup ran. A setup that fails takes the game back out, so the next launch
/// runs it again; a setup that succeeds leaves the mark.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_setup_that_fails_inside_a_launch_takes_the_game_back_out_of_the_folder() {
    let listed = format!("[\"other\",\"{}\"]", launch_golden::APP);

    let (answer, file, _) = run_hook(true, &listed).await;
    assert!(answer.is_err(), "the setup was to fail");
    assert_eq!(file, "[\"other\"]");

    let (answer, file, _) = run_hook(false, &listed).await;
    assert_eq!(answer, Ok(()));
    assert_eq!(file, listed);
}

/// A mark that cannot be taken back is one fixed line with no path, and the setup's own error is still the answer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_mark_that_cannot_be_taken_back_is_logged_and_the_setup_error_is_answered() {
    let (removed, _, _) = run_hook(true, "[]").await;
    let (answer, file, logs) = run_hook(true, "not json").await;

    assert_eq!(answer, removed);
    assert_eq!(file, "not json");
    let line = format!(
        "Could not take {} back out of the bottle after its setup failed",
        launch_golden::APP
    );
    assert!(
        logs.iter()
            .any(|log| log["prefix"] == "Gog" && log["text"] == json!(line)),
        "{logs:?}"
    );
}

/// One world of the setup case and its bottle folder, for a test that plays the game more than once.
struct HookWorld {
    world: World,
    folder: PathBuf,
}

/// A v2 manifest with nothing to run: its setup succeeds. A test of a success also checks that no line says the game
/// launched without it, which is what a refused manifest would answer `Ok` with.
const EMPTY_MANIFEST: &str = r#"{"version":2,"products":[],"dependencies":[]}"#;

impl HookWorld {
    fn new(manifest: &str) -> HookWorld {
        let (id, golden) = case_named("setup--darwin--prefix-updated");
        let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
        let folder = world.roots.root.join("bottle");
        let this = HookWorld { world, folder };
        this.set_manifest(manifest);
        this
    }

    fn set_manifest(&self, manifest: &str) {
        let path = self.world.ctx.paths.manifests_dir.join(&self.world.app);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if path.is_dir() {
            std::fs::remove_dir(&path).unwrap();
        }
        std::fs::write(path, manifest).unwrap();
    }

    /// A manifest that is there and cannot be read: a failure a retry can cure.
    fn make_the_manifest_unreadable(&self) {
        let path = self.world.ctx.paths.manifests_dir.join(&self.world.app);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(path).unwrap();
    }

    /// The record `gogdl import` leaves when it answers no `installedLanguage`.
    fn remove_the_install_language(&self) {
        let installed = store(&self.world.ctx, GogStore::Installed).unwrap();
        let mut list = installed.get("installed").unwrap().to_value();
        list[0].as_object_mut().unwrap().remove("language").unwrap();
        installed.set("installed", list.into()).unwrap();
        refresh_installed(&self.world.ctx);
    }

    /// The mark the wine prepare writes before it runs the hook: `true` when the game is new to the folder.
    fn mark(&self) -> bool {
        installed_games::update(&self.folder, &self.world.app).unwrap()
    }

    async fn hook(&self, steps: &HookSetup) -> Result<(), LaunchError> {
        prefix_updated_hook(
            &self.world.ctx,
            steps,
            &NoSpawn,
            false,
            &self.world.app,
            &json!({}),
            Some(&self.folder),
        )
        .await
    }

    /// One Play, as the wine prepare does it: mark, then the hook only when the mark was new. `None` when no setup ran
    /// and the launch went straight to the game.
    async fn play(&self, steps: &HookSetup) -> Option<Result<(), LaunchError>> {
        if !self.mark() {
            return None;
        }
        Some(self.hook(steps).await)
    }

    /// Whether the session's table holds a failure for this game and folder. Asking records one, so this is a test's last
    /// question.
    fn record_failure(&self) -> bool {
        self.world
            .ctx
            .failed_setups()
            .record_failure(&self.folder, &self.world.app)
    }

    fn listed(&self) -> bool {
        std::fs::read_to_string(self.folder.join(installed_games::FILE_NAME))
            .unwrap()
            .contains(&self.world.app)
    }

    /// The general log's warnings that say the game launches without its setup.
    fn launched_without_setup(&self) -> Vec<String> {
        self.world
            .recorded
            .logs
            .lock()
            .unwrap()
            .iter()
            .filter(|log| log["level"] == "warning" && log["prefix"] == "Gog")
            .filter_map(|log| log["text"].as_str().map(str::to_string))
            .filter(|text| text.contains("launching without it"))
            .collect()
    }
}

/// Two Plays of a game whose setup cannot finish: both reach the game, and the setup runs on the first only.
async fn plays_twice_and_sets_up_once(game: &HookWorld, category: &str) {
    let steps = HookSetup::default();

    assert_eq!(game.play(&steps).await, Some(Ok(())), "Play 1");
    assert!(game.listed(), "the mark is kept");
    assert_eq!(
        game.launched_without_setup(),
        [format!(
            "Setup for {} cannot finish ({category}); launching without it",
            game.world.app
        )]
    );

    assert_eq!(game.play(&steps).await, None, "Play 2 runs no setup");
    assert_eq!(steps.runs.load(Ordering::SeqCst), 1);
}

/// G-92.2-2, CR-02: an install record with no language fails the setup the same way on every Play, so the game launches
/// without it, on the first Play.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_with_no_install_language_launches_on_the_first_play() {
    let game = HookWorld::new(EMPTY_MANIFEST);
    game.remove_the_install_language();
    plays_twice_and_sets_up_once(&game, "language").await;
}

/// The same for a manifest of a shape the walk refuses.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_with_a_refused_manifest_launches_on_the_first_play() {
    let game = HookWorld::new(r#"{"version":1}"#);
    plays_twice_and_sets_up_once(&game, "manifest").await;
}

/// The category line of the launch a Play failed with.
fn failure(answer: Option<Result<(), LaunchError>>) -> String {
    answer
        .expect("a setup ran")
        .expect_err("the launch was to fail")
        .general
}

/// CR-02: a failure a retry can cure fails the launch once. The next one keeps the mark and launches without the setup.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_curable_setup_failure_fails_one_play_then_launches_without_the_setup() {
    let game = HookWorld::new(EMPTY_MANIFEST);
    game.make_the_manifest_unreadable();
    let steps = HookSetup::default();

    assert_eq!(failure(game.play(&steps).await), "Error: read", "Play 1");
    assert!(!game.listed(), "the mark is taken back");

    assert_eq!(game.play(&steps).await, Some(Ok(())), "Play 2");
    assert!(game.listed(), "the mark is kept");
    assert_eq!(
        game.launched_without_setup(),
        [format!(
            "Setup for {} failed again (read); launching without it",
            game.world.app
        )]
    );

    assert_eq!(game.play(&steps).await, None, "Play 3 runs no setup");
    assert_eq!(steps.runs.load(Ordering::SeqCst), 2);
}

/// A setup that succeeds forgets the earlier failure: a later one is a first failure again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_success_forgets_the_earlier_failure() {
    let game = HookWorld::new(EMPTY_MANIFEST);
    game.make_the_manifest_unreadable();
    let steps = HookSetup::default();
    assert_eq!(failure(game.play(&steps).await), "Error: read");

    game.set_manifest(EMPTY_MANIFEST);
    assert_eq!(game.play(&steps).await, Some(Ok(())));
    assert!(game.listed());
    assert_eq!(game.launched_without_setup(), Vec::<String>::new());

    // The bottle forgot the game (it was made again), and the setup fails once more.
    installed_games::remove(&game.folder, &game.world.app).unwrap();
    game.make_the_manifest_unreadable();
    assert_eq!(failure(game.play(&steps).await), "Error: read");
    assert!(!game.listed());
}

/// WR-27: the funnel drops the launch future when GameLib quits. A setup cut short that way leaves no mark.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_launch_dropped_during_its_setup_takes_the_game_back_out() {
    let game = HookWorld::new(EMPTY_MANIFEST);
    let steps = HookSetup {
        hangs: true,
        ..HookSetup::default()
    };
    assert!(game.mark());

    let waited = tokio::time::timeout(Duration::from_millis(50), game.hook(&steps)).await;

    assert!(waited.is_err(), "the setup was to hang");
    assert_eq!(steps.runs.load(Ordering::SeqCst), 1);
    assert!(!game.listed());
}

/// WR-27: a setup that returns once shutdown has begun may have been cut short, so the mark is taken back even when this
/// game already failed once, and the setup's answer passes through.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_setup_that_fails_after_shutdown_began_takes_the_mark_back_without_the_bound() {
    let game = HookWorld::new(EMPTY_MANIFEST);
    game.make_the_manifest_unreadable();
    let steps = HookSetup::default();
    assert_eq!(failure(game.play(&steps).await), "Error: read");

    game.world.ctx.shutdown().token().cancel();

    assert_eq!(failure(game.play(&steps).await), "Error: read", "Play 2");
    assert!(!game.listed());
    assert_eq!(game.launched_without_setup(), Vec::<String>::new());
    // The table was not written: Play 1's failure is still there.
    assert!(game.record_failure());
}

/// A failure that arrives during shutdown is not recorded either.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failure_during_shutdown_is_not_recorded() {
    let game = HookWorld::new(EMPTY_MANIFEST);
    game.make_the_manifest_unreadable();
    game.world.ctx.shutdown().token().cancel();

    assert_eq!(
        failure(game.play(&HookSetup::default()).await),
        "Error: read"
    );

    assert!(!game.record_failure());
}

/// The same for a setup that answers Ok: GOG's `run_wine_command` drops the command's result, so a step the quit cut
/// short can look like it worked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_setup_that_succeeds_after_shutdown_began_leaves_no_mark() {
    let game = HookWorld::new(EMPTY_MANIFEST);
    let steps = HookSetup::default();
    game.world.ctx.shutdown().token().cancel();

    assert_eq!(game.play(&steps).await, Some(Ok(())));

    assert_eq!(steps.runs.load(Ordering::SeqCst), 1);
    assert!(!game.listed());
    assert_eq!(game.launched_without_setup(), Vec::<String>::new());
}

/// The vacuous-pass guard: the manifest counts the files on disk and the floor is the one 92-10 recorded.
#[test]
fn the_manifest_counts_the_case_files_and_the_floor_holds() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, cases().len(), "MANIFEST count");
    assert_eq!(floor, LAUNCH_FLOOR, "MANIFEST floor");
    assert!(count >= 50);
}

/// A named edit of a golden case.
type Edit<'a> = (&'a str, &'a dyn Fn(&mut Value));

/// Each comparison can fail: the tracer, edited, is refused, and the failure names the field.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_case_fails_each_comparison() {
    let (id, golden) = case_named(TRACER);
    let edits: [Edit; 12] = [
        ("answer", &|g| {
            g["result"]["returned"]["launched"] = json!(false)
        }),
        ("run result", &|g| {
            g["result"]["execResults"][0]["stderr"] = json!("x")
        }),
        ("runner argv", &|g| {
            g["runnerCalls"][0]["commandParts"][3] = json!("Other")
        }),
        ("runner env", &|g| {
            g["runnerCalls"][0]["env"][0][1] = json!("elsewhere")
        }),
        ("spawn class", &|g| {
            g["runnerCalls"][0]["spawnClass"] = json!("helper")
        }),
        ("launcher call", &|g| {
            g["launcherCalls"][0]["step"] = json!("other")
        }),
        ("status update", &|g| {
            g["statusUpdates"][0]["status"] = json!("done")
        }),
        ("dialog", &|g| {
            g["dialogs"] = json!([{ "title": "x", "type": "ERROR" }])
        }),
        (
            "log line",
            &|g| {
                g["logs"] =
                    json!([{ "step": 0, "level": "error", "prefix": "Gog", "text": "extra" }])
            },
        ),
        ("rust channel", &|g| g["rust"] = json!([])),
        ("comet", &|g| g["comet"]["kill"] = json!(true)),
        ("call order", &|g| {
            g["timeline"].as_array_mut().unwrap().swap(1, 2)
        }),
    ];
    for (what, edit) in edits {
        let mut edited = golden.clone();
        edit(&mut edited);
        assert!(
            replay_case(&id, &edited).await.is_err(),
            "an edited {what} still replayed"
        );
    }
}

/// Each named difference is applied to the case it names, and to no other: the rewrite changes the golden.
#[test]
fn every_delta_changes_the_case_it_names_and_only_that_one() {
    const DELTA_CASES: [&str; 16] = [
        "cyberpunk--darwin--redmod-deploy",
        "cyberpunk--win32--redmod-deploy",
        "cyberpunk--darwin--redmod-none-selected-loads-all",
        "launch--darwin--comet-token-split-across-chunks",
        "cyberpunk--darwin--redmod-stderr-success-quirk",
        "setup--darwin--prefix-updated",
        "setup--darwin--engine-refused",
        "launch--darwin--comet-disable-logs",
        "launch--darwin--comet-runner-throws",
        "launch--darwin--runner-error",
        "launch--darwin--comet-killed-after-runner-error",
        "launch--linux--proton-umu-disabled",
        "launch--darwin--comet-alt-bin",
        "launch--darwin--comet-killed-after-abort",
        "launch--darwin--comet-redacts-token-substrings",
        "launch--darwin--comet-started",
    ];
    for (id, golden) in cases() {
        let mut expected = golden.clone();
        apply_deltas(&id, &mut expected);
        assert_eq!(
            expected != golden,
            DELTA_CASES.contains(&id.as_str()),
            "{id}: a delta applied (or missing)"
        );
    }
}

#[test]
fn deltas_json_names_exactly_the_differences_this_replay_knows() {
    let text = std::fs::read_to_string(golden_dir(SLICE).join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let mut keys: Vec<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let mut known = DELTAS.to_vec();
    known.sort_unstable();
    assert_eq!(keys, known);
    for (key, reason) in deltas.as_object().unwrap() {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key} has no reason"
        );
    }
}

/// T-92-131: planted tokens appear in no log line, answer or error, and in the argv of comet's own call only.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn planted_tokens_reach_no_log_answer_or_error() {
    let (id, golden) = case_named("launch--darwin--comet-redacts-token-substrings");
    let tokens = Sentinels {
        access: "tok-PLANTED-24-access".to_string(),
        refresh: "tok-PLANTED-24-refresh".to_string(),
        user_id: "tok-PLANTED-24-user".to_string(),
        username: "tok-PLANTED-24-name".to_string(),
    };
    let world = build_world(&id, &golden, tokens.clone(), None).unwrap();
    let answer = run_entry(&world, &golden).await.unwrap();
    let comet = world.runner.comet_call.lock().unwrap().clone().unwrap();
    for joined in [
        format!("--access-token={}", tokens.access),
        format!("--refresh-token={}", tokens.refresh),
    ] {
        assert!(comet.command_parts.contains(&joined));
    }
    let everything = json!({
        "answer": answer,
        "logs": values(&world.recorded.logs),
        "writerLines": values(&world.recorded.writer_lines),
        "cometLines": world.recorded.comet_lines.lock().unwrap().clone(),
        "dialogs": values(&world.recorded.dialogs),
        "launcherCalls": values(&world.records.launcher_calls),
        "timeline": world.recorded.timeline.lock().unwrap().clone(),
    })
    .to_string();
    for token in [&tokens.access, &tokens.refresh] {
        assert!(!everything.contains(token.as_str()), "a token leaked");
    }
}

/// `gog_cyberpunk_mods` and `gog_set_cyberpunk_mod_config` are CLI-only ops: the strict arguments, the fixed `<op>:bad-args`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_two_redmod_ops_answer_and_refuse_bad_arguments() {
    let (id, golden) = case_named("redmod-list--darwin--mixed");
    let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
    let ctx = &world.ctx;
    assert_eq!(
        gamelib_gog::dispatch("gog_cyberpunk_mods", &[], ctx).await,
        Ok(json!(["modA", "modB"]))
    );
    assert_eq!(
        gamelib_gog::dispatch("gog_cyberpunk_mods", &[json!(1)], ctx).await,
        Err("gog_cyberpunk_mods:bad-args".to_string())
    );
    assert_eq!(
        gamelib_gog::dispatch(
            "gog_set_cyberpunk_mod_config",
            &[json!({ "enabled": true, "modsToLoad": ["modB"], "extra": 1 })],
            ctx
        )
        .await,
        Err("gog_set_cyberpunk_mod_config:bad-args".to_string())
    );
    assert_eq!(
        gamelib_gog::dispatch(
            "gog_set_cyberpunk_mod_config",
            &[json!({ "enabled": true, "modsToLoad": ["modB"] })],
            ctx
        )
        .await,
        Ok(Value::Null)
    );
}

/// D-13 (a): a deploy that failed shows the dialog, answers `false` and starts no game (the TS answered `true` here and went on
/// for a deploy that worked); the deploy's own output is in the game's log either way.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_redmod_deploy_shows_the_dialog_answers_false_and_starts_no_game() {
    let (id, mut golden) = case_named("cyberpunk--darwin--redmod-stderr-success-quirk");
    golden["input"]["deploy"] = json!({ "stdout": "", "stderr": "ERROR: could not deploy\n" });
    let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
    let answer = run_entry(&world, &golden).await.unwrap();
    assert_eq!(answer["launched"], json!(false));
    assert!(world.runner.calls.lock().unwrap().is_empty(), "gogdl ran");
    let dialogs = values(&world.recorded.dialogs);
    assert_eq!(dialogs[0]["title"], json!("Mod deploy failed"));
    assert!(values(&world.recorded.status_updates)
        .as_array()
        .unwrap()
        .is_empty());
    assert!(values(&world.recorded.writer_lines)
        .to_string()
        .contains("could not deploy"));
}

/// A deploy that exited with an error fails even with nothing on stderr; the success line is the only stderr that is not a failure.
#[test]
fn a_redmod_deploy_is_judged_by_its_exit_and_its_stderr() {
    use gamelib_gog::launch::redmod::deploy_failed;
    use gamelib_gog::launch::steps::CommandOutput;
    let out = |stdout: &str, stderr: &str, code: Option<i32>| CommandOutput {
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
        code,
    };
    assert!(deploy_failed(&out("", "", Some(3))));
    assert!(deploy_failed(&out("", "REDmod: boom\n", None)));
    assert!(!deploy_failed(&out("done", "", None)));
    assert!(!deploy_failed(&out(
        "",
        "REDmod: deploy has succeeded\n",
        Some(0)
    )));
}

/// D-17: the stop is bounded. A comet that ignores the stop it is told does not hold the launch past `COMET_STOP_BOUND`.
#[tokio::test(start_paused = true)]
async fn a_comet_that_ignores_the_stop_is_waited_for_no_longer_than_the_bound() {
    use gamelib_gog::launch::comet::COMET_STOP_BOUND;
    let (id, golden) = case_named("launch--darwin--comet-started");
    let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
    world
        .runner
        .comet_deaf
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let started = tokio::time::Instant::now();
    let answer = run_entry(&world, &golden).await.unwrap();
    let waited = started.elapsed();
    assert_eq!(answer["launched"], json!(true));
    assert!(waited >= COMET_STOP_BOUND, "waited {waited:?}");
    assert!(
        waited < COMET_STOP_BOUND + Duration::from_secs(1),
        "waited {waited:?}"
    );
    // Dropping the launch's own future ended the comet run, and nothing is left holding the exit.
    assert!(world.shutdown.drain(Duration::from_millis(100)).is_empty());
}

/// D-13 (d): what REDmod prints is in the game's own launch log and in no line of `gamelib.log`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn redmod_output_is_in_the_game_log_and_not_in_the_general_log() {
    let (id, mut golden) = case_named("cyberpunk--darwin--redmod-deploy");
    golden["input"]["deploy"] =
        json!({ "stdout": "REDMOD-OUT-MARKER stdout\n", "stderr": "REDMOD-ERR-MARKER\n" });
    let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
    run_entry(&world, &golden).await.unwrap();
    let general = values(&world.recorded.logs).to_string();
    assert!(!general.contains("REDMOD-OUT-MARKER"), "{general}");
    assert!(!general.contains("REDMOD-ERR-MARKER"), "{general}");
    let game_log = values(&world.recorded.writer_lines).to_string();
    assert!(game_log.contains("REDMOD-OUT-MARKER") && game_log.contains("REDMOD-ERR-MARKER"));
}

// ---------------------------------------------------------------------------------------------------------
// The "didn't start" dialog (G-92.2-2)
// ---------------------------------------------------------------------------------------------------------

const RUNNER_ERROR: &str = "launch--darwin--runner-error";

/// Runs the case with the runner noting `verdict` for the game's run, answering the dialogs shown.
async fn dialogs_of(world: &World, golden: &Value, verdict: Option<HandlerVerdict>) -> Value {
    *world.runner.verdict.lock().unwrap() = verdict;
    let answer = run_entry(world, golden).await.unwrap();
    assert_eq!(answer["launched"], json!(false));
    values(&world.recorded.dialogs)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_run_says_the_game_did_not_start_unless_its_handler_already_spoke() {
    let (id, golden) = case_named(RUNNER_ERROR);
    for (verdict, want) in [
        (HandlerVerdict::Shown, json!([])),
        (HandlerVerdict::Ignored, json!([did_not_start()])),
        (HandlerVerdict::Nothing, json!([did_not_start()])),
    ] {
        let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
        assert_eq!(
            dialogs_of(&world, &golden, Some(verdict)).await,
            want,
            "{verdict:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_that_ran_past_the_bound_and_then_failed_gets_no_dialog() {
    let (id, golden) = case_named(RUNNER_ERROR);
    let world = build_world_on_clock(
        &id,
        &golden,
        Sentinels::default(),
        None,
        std::sync::Arc::new(FixedClock::stepping(1_700_000_000_000, 20_000)),
    )
    .unwrap();
    assert_eq!(dialogs_of(&world, &golden, None).await, json!([]));
}

/// An install or update under the same abort id may have left a verdict: the launch forgets it before anything can
/// fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_left_over_verdict_does_not_silence_a_launch_that_fails_before_its_run() {
    let (id, golden) = case_named("launch--darwin--comet-runner-throws");
    let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
    note_handler_verdict(&world.ctx.launch, &world.app, HandlerVerdict::Shown);
    assert_eq!(
        dialogs_of(&world, &golden, None).await,
        json!([did_not_start()])
    );
}

/// Cyberpunk with mods launches as another app id than the app: the verdict is read under the abort id the run names.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_modded_cyberpunk_launch_reads_the_verdict_under_its_abort_id() {
    let (id, mut golden) = case_named("cyberpunk--darwin--redmod-deploy");
    golden["reply"][0]["exit"]["code"] = json!(1);
    for (verdict, want) in [(HandlerVerdict::Shown, 0), (HandlerVerdict::Nothing, 1)] {
        let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
        let dialogs = dialogs_of(&world, &golden, Some(verdict)).await;
        assert_eq!(
            dialogs.as_array().map(Vec::len),
            Some(want),
            "{verdict:?}: {dialogs}"
        );
        let calls = world.runner.calls.lock().unwrap();
        let launch = calls.last().expect("the game ran");
        assert!(launch.command_parts.contains(&"1597316373".to_string()));
        assert_eq!(launch.abort_id.as_deref(), Some(world.app.as_str()));
        assert_ne!(world.app, "1597316373");
    }
}

/// The wine half of Stop over the launch steps (98.3-10): the settings are read under the game's engine key, then the
/// shared shutdown runs the command those settings name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_ends_wine_with_the_command_the_launch_settings_name() {
    let shutdowns = [
        (
            json!({ "wineCrossoverBottle": "Bottle",
                    "wineVersion": { "type": "crossover", "wineserver": "/cx/bin/wineserver" } }),
            json!(["engine_bottle_kill_wineserver",
                   [{ "bottleName": "Bottle", "wineserverBin": "/cx/bin/wineserver" }]]),
        ),
        (
            json!({ "winePrefix": "/prefix",
                    "wineVersion": { "type": "wine", "wineserver": "/w/wineserver" } }),
            json!(["spawn_wineserver", [{ "bin": "/w/wineserver", "winePrefix": "/prefix" }]]),
        ),
        (
            json!({ "wineVersion": { "type": "proton" } }),
            json!(["run_shutdown_helper",
                   [{ "commandParts": ["wineboot", "-k"], "protonVerb": "run" }]]),
        ),
    ];
    for (settings, command) in shutdowns {
        let (id, mut golden) = case_named(TRACER);
        golden["input"]["gameSettings"] = settings.clone();
        let world = build_world(&id, &golden, Sentinels::default(), None).unwrap();
        gamelib_gog::launch::shutdown_game_wine(&world.ctx, world.steps.as_ref(), &world.app).await;
        let ran = world.records.rust.lock().unwrap().clone();
        assert_eq!(ran.len(), 2, "{ran:?}");
        assert_eq!(ran[0][0], "engine_launch_settings_get");
        assert_eq!(ran[0][1][0]["key"], format!("gog:{}", world.app));
        assert_eq!(ran[1], command);
    }
}
