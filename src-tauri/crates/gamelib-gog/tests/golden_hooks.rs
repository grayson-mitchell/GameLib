//! The Rust replay of `golden/hooks` (92-10 recorded it from the real `answerFunnelHook` over the GOG manager, D-13): every case,
//! through `GogHooks` (92-26, D-16), the `ManagerHooks` implementation the shell installs for gog in 92.1.
//!
//! A case names the funnel's op and its payload, the game's install seed, the settings, the stored user and the gogdl and HTTP
//! answers the TS rig scripted. The replay builds the same world `golden_launch.rs` does (`launch_golden`: a disposable profile,
//! a scripted runner that spawns nothing, scripted launcher steps, recorders for the renderer, the UI and the logs), gives the
//! context a `Replay` over the case's recorded exchanges (presence and playtime post to GOG), hands the hooks a [`RigSource`] and
//! calls the one hook the op names. What it compares, each against the recording and named in the failure: the answer, what
//! each gogdl call settled with and was handed, every request (a `Replay` pins each one, its body and headers, and fails on a
//! left-over exchange), the launcher calls, the Rust channels, the status pushes, the dialogs, the general and per-game log
//! lines, the store writes and the order of all of them.
//!
//! **The answer.** The TS funnel answered a hook with its value, or `false` for a hook that threw or that the store does not
//! define. `GogHooks` answers `Ok(value)` or a fixed `HookError` word (`failed`, `unavailable`); the funnel treats any `Err` as a
//! failed hook, so every `Err` is replayed as the TS `false` and the test of the word is its own (`words_are_fixed`).
//!
//! **Two stores have no event.** `syncStore` (the save timestamps) and `playtimeSyncQueue` are written without a callback the
//! rig can hear, so the replay reads them back after the op (what the op changed) and compares those as the store writes. The
//! queue's one write is last on the timeline, where the TS recorded it; a timestamp's is put on the timeline by the scripted
//! runner where the `save-sync` run that earned it ends (`launch_golden`), so the log lines between runs keep their step.
//!
//! **Deltas.** `golden/hooks/deltas.json` names every deliberate difference (D-13). Each is a case whose expected answer the
//! replay rewrites in one named place ([`apply_deltas`]); the tests that read the file prove the two agree.
//!
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod launch_golden;

use std::sync::Arc;
use std::time::Duration;

use gamelib_gog::ctx::GogCtx;
use gamelib_gog::launch::GogHooks;
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use gamelib_info::http::Replay;
use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_launch::hooks::{
    HookError, LaunchHookArgs, ManagerHooks, SyncDirection, SyncSavesArgs, WineSettingsWrite,
};
use gamelib_launch::runner::RunnerName;
use gamelib_store::json::Json;
use launch_golden::{
    build_world, call_value, map_strings, same_on_host, RigSource, Sentinels, World,
};
use serde_json::{json, Value};

const SLICE: &str = "hooks";
/// The cases the oracle records (`HOOKS_FLOOR` of `hooks.oracle.test.ts`): the committed MANIFEST says no fewer.
const HOOKS_FLOOR: usize = 29;
/// The tracer case: the funnel's `launch` entry over the native mac game.
const TRACER: &str = "launch--darwin--launched";
/// The differences `deltas.json` names; the file holds exactly these.
const DELTAS: [&str; 4] = [
    "gog-hooks-wire-refusals-are-the-funnels",
    "gog-hooks-sync-saves-failure-line-has-a-fixed-word",
    "gog-hooks-force-uninstall-pushes-the-removed-game",
    "gog-launch-failure-says-the-game-did-not-start",
];
/// The recorded wire refusals: the funnel's decode, not a hook (`gog-hooks-wire-refusals-are-the-funnels`).
const REFUSALS: [&str; 2] = [
    "refusal--darwin--forged-payload",
    "refusal--darwin--unknown-op",
];
/// The save-sync cases whose call rejected in the TS (`gog-hooks-sync-saves-failure-line-has-a-fixed-word`).
const SYNC_THROWS: [&str; 2] = [
    "sync_saves--darwin--throws-download",
    "sync_saves--darwin--throws-upload",
];
/// The fixed word of a failed sync (`gamelib_gog::saves::sync_saves::FAILED`), which the failure line carries in place of the JS
/// error text (T-92-145).
const SYNC_FAILED_WORD: &str = "gog_sync_saves:failed";

// ---------------------------------------------------------------------------------------------------------
// Deltas
// ---------------------------------------------------------------------------------------------------------

/// What the golden expects after the named differences: each rewrite is one case's, documented in `deltas.json`.
fn apply_deltas(id: &str, expected: &mut Value) {
    delta_wire_refusals(id, expected);
    delta_sync_failure_line(id, expected);
    delta_force_uninstall_push(id, expected);
    delta_did_not_start(id, expected);
}

/// G-92.2-2: a launch that threw before the game ran says so in one dialog. The TS only logged it.
fn delta_did_not_start(id: &str, expected: &mut Value) {
    if id != "launch--darwin--exception" {
        return;
    }
    expected["dialogs"] = json!([{
        "title": "Launch aborted",
        "message": format!(
            "{} didn't start. Check the launch log (Settings > Logs).",
            launch_golden::TITLE
        ),
        "type": "ERROR",
    }]);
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

/// The recorded `pushGameToLibrary` of a force-uninstall carried the entry as installed (the install seeded, `is_installed`
/// true) although the record had just left `installed.json`, so the renderer's tile stayed installed until the next library
/// frame. The push is the game as the library holds it after the removal, as `golden/install`'s uninstall cases record theirs
/// (`is_installed` false, no install).
fn delta_force_uninstall_push(id: &str, expected: &mut Value) {
    if id != "force_uninstall--darwin--installed" {
        return;
    }
    let game = &mut expected["bus"][0]["args"][0];
    game["install"] = json!({});
    game["is_installed"] = json!(false);
}

/// The TS funnel decoded the wire frame itself and threw on an unknown op and on a payload with a member it does not know. In
/// Rust that decode is the funnel's (and the shell channel's): `GogHooks` has a typed method per hook and nothing that can be
/// sent an op it does not define or a payload with an extra member. The hook is never called, so nothing is thrown by it.
fn delta_wire_refusals(id: &str, expected: &mut Value) {
    if REFUSALS.contains(&id) {
        expected["threw"] = Value::Null;
    }
}

/// The TS wrote the JavaScript error a rejected save sync threw (`Error: synthetic save-sync rejection`); the line carries the
/// op's fixed failure word instead (T-92-145: no path or error text), under the same title and the same two frames.
fn delta_sync_failure_line(id: &str, expected: &mut Value) {
    if !SYNC_THROWS.contains(&id) {
        return;
    }
    let text = if id.ends_with("download") {
        format!("Error while downloading saves for Oracle Quest. {SYNC_FAILED_WORD}")
    } else {
        format!("Error uploading saves for Oracle Quest. Error: {SYNC_FAILED_WORD}")
    };
    expected["logs"][1]["text"] = json!(text);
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

/// The exchanges of a case as a `Replay` reads them: each recorded body in a file beside the list. The recorded user is the
/// world's sentinel (the placeholders `<USER_ID>` and `<GALAXY_USER_ID>` are the same account in this world), and the oracle's
/// `appInfo.version` (`0.0.0-test`) is Rust's one version.
fn replay_of(
    name: &str,
    case: &Value,
    tokens: &Sentinels,
    dir: &std::path::Path,
) -> Result<Arc<Replay>, String> {
    let mut exchanges = Vec::new();
    for exchange in case["http"].as_array().ok_or("http")? {
        let mut item = exchange.clone();
        let id = exchange["id"].as_str().ok_or("an exchange id")?;
        if let Some(url) = exchange["request"]["url"].as_str() {
            item["request"]["url"] = json!(url
                .replace("%3CUSER_ID%3E", &tokens.user_id)
                .replace("%3CGALAXY_USER_ID%3E", &tokens.user_id));
        }
        if let Some(body) = exchange["request"]["body"].as_str() {
            item["request"]["body"] = json!(body.replace("0.0.0-test", "0.11.0"));
        }
        if let Some(body) = exchange["response"]["body"].as_str() {
            let file = format!("{id}.body");
            std::fs::write(dir.join(&file), body).map_err(|e| e.to_string())?;
            item["response"]["bodyFile"] = json!(file);
            item["response"]
                .as_object_mut()
                .ok_or("response")?
                .remove("body");
        }
        exchanges.push(item);
    }
    std::fs::write(
        dir.join("exchanges.json"),
        serde_json::to_vec(&exchanges).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Replay::from_case(dir)
        .map(Arc::new)
        .map_err(|e| format!("{name}: http: {e}"))
}

/// The funnel's `launch` frame of a case's payload.
fn launch_args(payload: &Value, app: &str) -> LaunchHookArgs {
    LaunchHookArgs {
        launch_arguments: payload.get("launchArguments").cloned(),
        args: payload["args"].as_array().map(|args| {
            args.iter()
                .filter_map(|a| a.as_str().map(str::to_string))
                .collect()
        }),
        skip_version_check: payload["skipVersionCheck"].as_bool(),
        log: LogHandOffWire {
            target: LogTargetWire {
                kind: "game",
                app_name: app.to_string(),
                runner: "gog",
                log_type: "launch",
            },
            disabled: payload["log"]["disabled"].as_bool().unwrap_or(false),
            rotate: payload["log"]["rotate"].as_bool().unwrap_or(true),
        },
    }
}

/// What a hook answered: its value, or the word of the `HookError`.
type Answer = Result<Value, HookError>;

/// The hook the case's op names, called the way the funnel calls it.
async fn call_hook(hooks: &GogHooks, op: &str, payload: &Value) -> Answer {
    let app = payload["appName"].as_str().unwrap_or_default();
    let runner = RunnerName::Gog;
    match op {
        "game_title" => hooks.game_title(runner, app).await.map(|t| json!(t)),
        "force_uninstall" => hooks
            .force_uninstall(runner, app)
            .await
            .map(|()| json!(true)),
        "launch_facts" => hooks.launch_facts(runner, app).await.map(|facts| {
            json!({
                "gameInfo": facts.game_info,
                "settings": facts.settings,
                "isNative": facts.is_native,
                "global": {
                    "minimizeOnLaunch": facts.global.minimize_on_launch,
                    "noTrayIcon": facts.global.no_tray_icon,
                    "disableLogs": facts.global.disable_logs,
                    "disablePlaytimeSync": facts.global.disable_playtime_sync,
                },
                "cliNoGui": facts.cli_no_gui,
            })
        }),
        "launch" => hooks
            .launch(runner, app, launch_args(payload, app))
            .await
            .map(|reply| json!({ "launched": reply.launched, "rotated": reply.rotated })),
        "sync_saves" => {
            let direction = if payload["direction"] == json!("--skip-upload") {
                SyncDirection::SkipUpload
            } else {
                SyncDirection::SkipDownload
            };
            hooks
                .sync_saves(
                    runner,
                    app,
                    SyncSavesArgs {
                        direction,
                        saves_path: payload["savesPath"].clone(),
                        gog_saves: payload["gogSaves"].clone(),
                    },
                )
                .await
                .map(|()| json!(true))
        }
        "set_presence" => hooks.set_presence(runner, app).await.map(|()| json!(true)),
        "clear_presence" => hooks.clear_presence(runner).await.map(|()| json!(true)),
        "update_gog_playtime" => hooks
            .update_gog_playtime(
                app,
                payload["start"].as_str().unwrap_or_default(),
                payload["end"].as_str().unwrap_or_default(),
            )
            .await
            .map(|()| json!(true)),
        "persist_bottle_wine_version" => hooks
            .persist_bottle_wine_version(runner, app, payload["wine"].clone())
            .await
            .map(|()| json!(true)),
        _ => Err(HookError("unrouted")),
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
    map_strings(value, &text)
}

/// T-92-131: a token is allowed in the runner calls' argv and env and in what gogdl's `auth` printed, and nowhere else.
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
    json!({
        "spawn": spawn,
        "lines": world.recorded.comet_lines.lock().unwrap().clone(),
        "unregister": *world.runner.comet_unregistered.lock().unwrap(),
        "kill": *world.runner.comet_killed.lock().unwrap(),
        "writer": if expected_has_writer { json!({ "runner": "comet" }) } else { Value::Null },
    })
}

/// The two stores the op may have written and no callback tells of: `syncStore`'s entries of the game and the playtime queue's,
/// read back as the TS recorded a `set` (`{store, op, key, value}`). The save timestamps' timeline words come from the runner
/// (where the run that earned each ends); the queue's is one write, last, which is where the TS recorded it. The timestamps
/// are a dot-path store: `<app>.<name>` is stored as `<name>` under `<app>`.
fn read_back_writes(ctx: &GogCtx, app: &str, tokens: &Sentinels) -> (Vec<Value>, Vec<String>) {
    let mut writes = Vec::new();
    let mut events = Vec::new();
    if let Ok(timestamps) = store(ctx, GogStore::SaveTimestamps) {
        for (key, value) in timestamps.snapshot() {
            let value = value.to_value();
            if key == app {
                for (name, stamp) in value.as_object().into_iter().flatten() {
                    writes.push(json!({
                        "store": "syncStore", "op": "set", "key": format!("{app}.{name}"), "value": stamp,
                    }));
                }
            } else if key.starts_with(&format!("{app}.")) {
                writes.push(json!({
                    "store": "syncStore", "op": "set", "key": key, "value": value,
                }));
            }
        }
    }
    if let Ok(queue) = cache(ctx, GogCache::PlaytimeSyncQueue) {
        for (key, value) in queue.entries() {
            if key == "lock" {
                continue;
            }
            let key = key.replace(&tokens.user_id, "<GALAXY_USER_ID>");
            events.push(format!("store.playtimeSyncQueue.set {key}"));
            writes.push(json!({
                "store": "playtimeSyncQueue", "op": "set", "key": key, "value": value.to_value(),
            }));
        }
    }
    (writes, events)
}

/// A hook that answered `Err` is the TS `false`.
fn returned_of(answer: &Answer) -> Value {
    match answer {
        Ok(value) => value.clone(),
        Err(_) => json!(false),
    }
}

/// The world's context with the case's recorded HTTP in the seam, the stored user signed in, the presence state the case names,
/// and the hooks over it. `replay` is kept to prove every exchange was asked for.
struct Run {
    world: World,
    ctx: GogCtx,
    hooks: GogHooks,
    replay: Arc<Replay>,
    _http: tempfile::TempDir,
}

fn run_of(id: &str, golden: &Value, tokens: Sentinels) -> Result<Run, String> {
    let world = build_world(id, golden, tokens, None)?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let replay = replay_of(id, golden, &world.tokens, dir.path())?;
    let ctx = world.ctx.clone().with_http(replay.clone());
    let input = &golden["input"];
    if input["user"] == json!(true) {
        store(&ctx, GogStore::Config)
            .map_err(|_| "the config store")?
            .set("isLoggedIn", Json::Bool(true))
            .map_err(|e| e.to_string())?;
    }
    if let Some(app) = input["presenceCurrentGame"].as_str() {
        ctx.presence().set_current_game(app);
    }
    let source = RigSource::new(&world, ctx.clone(), input["cliNoGui"] == json!(true));
    Ok(Run {
        world,
        ctx,
        hooks: GogHooks::new(Arc::new(source)),
        replay,
        _http: dir,
    })
}

/// One golden case against the Rust hooks.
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
    let run = run_of(id, golden, Sentinels::default())?;
    let world = &run.world;
    let input = &golden["input"];
    let op = input["op"].as_str().ok_or("input.op")?;
    let entry = format!("launchManagerCall {op}");
    check(golden["entry"] == json!(entry), || {
        format!("the entry is {}, not {entry}", golden["entry"])
    })?;

    // A refusal is the funnel's wire decode: the hook is never called (`gog-hooks-wire-refusals-are-the-funnels`).
    let answer: Answer = if REFUSALS.contains(&id) {
        Ok(Value::Null)
    } else {
        call_hook(&run.hooks, op, &input["payload"]).await
    };

    let mut expected = golden.clone();
    apply_deltas(id, &mut expected);

    // The answer and what each gogdl call settled with.
    let got_answer = words(world, &returned_of(&answer));
    check(
        same_on_host(&got_answer, &expected["result"]["returned"]),
        || {
            format!(
                "the answer is {got_answer}, golden {}",
                expected["result"]["returned"]
            )
        },
    )?;
    check(expected["threw"].is_null(), || {
        format!("the golden threw {}", expected["threw"])
    })?;
    let exec = Value::Array(world.runner.exec_results.lock().unwrap().clone());
    let got_exec = words(world, &exec);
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
    let got_calls = words(world, &Value::Array(calls));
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
    let got_delivered = words(world, &delivered);
    check(same_on_host(&got_delivered, &expected["delivered"]), || {
        format!(
            "delivered output differs.\nRust:   {got_delivered}\ngolden: {}",
            expected["delivered"]
        )
    })?;

    // Every request, in the order and shape the TS sent it: a `Replay` fails on a request it did not record and on one it did
    // that was never made.
    run.replay
        .finish()
        .map_err(|e| format!("the requests differ: {e}"))?;

    // The two stores no callback tells of, read back.
    let (read_back, read_back_events) = read_back_writes(&run.ctx, &world.app, &world.tokens);
    let mut store_writes = world.recorded.store_writes.lock().unwrap().clone();
    store_writes.extend(read_back);

    let played = world
        .recorded
        .status_updates
        .lock()
        .unwrap()
        .iter()
        .any(|update| update["status"] == json!("playing"));
    let comet = comet_facet(world, played);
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
            Value::Array(store_writes),
            expected["storeWrites"].clone(),
        ),
        ("comet", comet.clone(), expected["comet"].clone()),
    ];
    let guarded: Vec<(&str, Value)> = facets
        .iter()
        .filter(|(name, _, _)| *name != "comet")
        .map(|(name, got, _)| (*name, got.clone()))
        .collect();
    guard(world, &guarded)?;
    guard(world, &[("comet.lines", comet["lines"].clone())])?;
    for (name, got, want) in facets.iter_mut() {
        let got = words(world, got);
        check(same_on_host(&got, want), || {
            format!("{name} differ.\nRust:   {got}\ngolden: {want}")
        })?;
    }

    // The order of everything. The TS-only forwarder flush has no counterpart; the two stores' writes are last.
    let mut got_order: Vec<String> = world
        .recorded
        .timeline
        .lock()
        .unwrap()
        .iter()
        .map(|entry| {
            words(world, &json!(entry))
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    got_order.extend(read_back_events);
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
async fn tracer_replays_the_funnels_launch_entry() {
    let (id, golden) = case_named(TRACER);
    replay_case(&id, &golden)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_hooks_golden_replays() {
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
    assert_eq!(floor, HOOKS_FLOOR, "MANIFEST floor");
    assert_floor("hooks", all.len(), floor);
}

/// The vacuous-pass guard: the manifest counts the files on disk and the floor is the one 92-10 recorded.
#[test]
fn the_manifest_counts_the_case_files_and_the_floor_holds() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, cases().len(), "MANIFEST count");
    assert_eq!(floor, HOOKS_FLOOR, "MANIFEST floor");
    assert!(count >= 28);
}

/// A named edit of a golden case.
type Edit<'a> = (&'a str, &'a dyn Fn(&mut Value));

/// Each comparison can fail: a case, edited, is refused, and the failure names the field.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_case_fails_each_comparison() {
    let (id, golden) = case_named(TRACER);
    let edits: [Edit; 10] = [
        ("answer", &|g| {
            g["result"]["returned"]["launched"] = json!(false)
        }),
        ("run result", &|g| {
            g["result"]["execResults"][0]["stderr"] = json!("x")
        }),
        ("runner argv", &|g| {
            g["runnerCalls"][0]["commandParts"][3] = json!("Other")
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
    // The families the tracer does not exercise: a request, a store write, a log line and an answer of the hooks that make them.
    let (id, golden) = case_named("sync_saves--darwin--download");
    let mut edited = golden.clone();
    edited["storeWrites"][0]["value"] = json!("1");
    assert!(
        replay_case(&id, &edited).await.is_err(),
        "an edited store write still replayed"
    );
    let (id, golden) = case_named("set_presence--darwin--posted");
    let mut edited = golden.clone();
    edited["http"][0]["request"]["body"] = json!("{\"presence\":\"away\"}");
    assert!(
        replay_case(&id, &edited).await.is_err(),
        "an edited request still replayed"
    );
    let (id, golden) = case_named("game_title--darwin--installed");
    let mut edited = golden.clone();
    edited["result"]["returned"] = json!("Other");
    assert!(
        replay_case(&id, &edited).await.is_err(),
        "an edited answer still replayed"
    );
}

/// Each named difference is applied to the cases it names, and to no other: the rewrite changes the golden.
#[test]
fn every_delta_changes_the_cases_it_names_and_only_those() {
    for (id, golden) in cases() {
        let mut expected = golden.clone();
        apply_deltas(&id, &mut expected);
        assert_eq!(
            expected != golden,
            REFUSALS.contains(&id.as_str())
                || SYNC_THROWS.contains(&id.as_str())
                || id == "force_uninstall--darwin--installed"
                || id == "launch--darwin--exception",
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

/// T-92-137, T-92-145, T-88.2-14: another runner is `unavailable`, a failed hook is the fixed `failed` and carries no error text,
/// and the two hooks gog does not define keep the trait default.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn words_are_fixed() {
    let (id, golden) = case_named("sync_saves--darwin--throws-upload");
    let run = run_of(&id, &golden, Sentinels::default()).unwrap();
    let failed = call_hook(&run.hooks, "sync_saves", &golden["input"]["payload"]).await;
    assert_eq!(failed, Err(HookError("failed")));
    let logs = values(&run.world.recorded.logs).to_string();
    assert!(
        logs.contains(SYNC_FAILED_WORD) && !logs.contains("rejection"),
        "{logs}"
    );

    let (id, golden) = case_named("launch--darwin--launched");
    let run = run_of(&id, &golden, Sentinels::default()).unwrap();
    for runner in [
        RunnerName::Legendary,
        RunnerName::Nile,
        RunnerName::Sideload,
        RunnerName::Steam,
    ] {
        assert_eq!(
            run.hooks.game_title(runner, "1000000001").await,
            Err(HookError("unavailable"))
        );
        assert_eq!(
            run.hooks.force_uninstall(runner, "1000000001").await,
            Err(HookError("unavailable"))
        );
        assert_eq!(
            run.hooks
                .launch(runner, "1000000001", launch_args(&json!({}), "1000000001"))
                .await
                .map(|_| ()),
            Err(HookError("unavailable"))
        );
        assert_eq!(
            run.hooks.set_presence(runner, "1000000001").await,
            Err(HookError("unavailable"))
        );
        assert_eq!(
            run.hooks.clear_presence(runner).await,
            Err(HookError("unavailable"))
        );
    }
    assert!(
        run.world.runner.calls.lock().unwrap().is_empty(),
        "another runner's hook ran gogdl"
    );
    assert_eq!(
        run.hooks
            .persist_bottle_wine_version(RunnerName::Gog, "1000000001", json!({}))
            .await,
        Err(HookError("unavailable"))
    );
    assert_eq!(
        run.hooks
            .wine_settings_write("1000000001", WineSettingsWrite::default())
            .await,
        Err(HookError("unavailable"))
    );
}

/// T-92-144: a `-`-leading app name is refused by the hook before any launch step runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dash_app_name_is_failed_before_any_launch_step() {
    let (id, golden) = case_named("launch--darwin--launched");
    let run = run_of(&id, &golden, Sentinels::default()).unwrap();
    let answer = run
        .hooks
        .launch(RunnerName::Gog, "--version", launch_args(&json!({}), "x"))
        .await
        .map(|_| ());
    assert_eq!(answer, Err(HookError("failed")));
    assert!(run.world.runner.calls.lock().unwrap().is_empty());
    assert!(run.world.records.launcher_calls.lock().unwrap().is_empty());
    assert!(run.world.records.rust.lock().unwrap().is_empty());
    assert!(values(&run.world.recorded.logs)
        .as_array()
        .unwrap()
        .is_empty());
}
