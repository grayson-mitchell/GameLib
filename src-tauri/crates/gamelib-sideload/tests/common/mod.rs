//! The rig the four golden replays share (92.2-14): a disposable profile under a canonical temp root, the engine, known-fix,
//! wine and information contexts around it, recorders for everything the crate sends out (the log, the renderer, the UI) and
//! scripted ports for what the shell owns. Nothing is spawned and nothing leaves the process.
//!
//! The golden's `<HOME>` is a real directory while a case runs and the placeholder again in what is compared.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use gamelib_core::clock::SystemClock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineUi;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::{Http, HttpError, HttpFuture};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_safety::wire::{RemoveReply, Reply, Request};
use gamelib_sideload::ctx::{library_store, Platform, PortFuture, SideloadCtx, SideloadPorts};
use gamelib_sideload::testing::{host_form_value, plain_root, HOST_WINDOWS, PATH_PLACEHOLDERS};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

pub const APP: &str = "sideload-oracle-0001";

// ---------------------------------------------------------------------------------------------------------
// Roots and placeholders
// ---------------------------------------------------------------------------------------------------------

/// The profile a case runs in and the placeholder the recording writes for its home.
#[derive(Clone)]
pub struct Roots {
    pub root: PathBuf,
    pub home: PathBuf,
}

impl Roots {
    fn pairs(&self) -> Vec<String> {
        let real = self.home.to_string_lossy().into_owned();
        vec![real.replace('/', "\\"), real]
    }

    /// What the replay recorded, in the golden's words.
    pub fn normalise(&self, text: &str) -> String {
        let mut out = text.to_string();
        for real in self.pairs() {
            out = out.replace(real.as_str(), "<HOME>");
        }
        out
    }

    /// A golden's text with its placeholder made real.
    pub fn expand(&self, text: &str) -> String {
        text.replace("<HOME>", &self.home.to_string_lossy())
    }

    pub fn normalise_value(&self, value: &Value) -> Value {
        map_strings(value, &|text| self.normalise(text))
    }

    pub fn expand_value(&self, value: &Value) -> Value {
        map_strings(value, &|text| self.expand(text))
    }
}

/// `value` with every string run through `map`.
pub fn map_strings(value: &Value, map: &dyn Fn(&str) -> String) -> Value {
    match value {
        Value::String(text) => Value::String(map(text)),
        Value::Array(items) => Value::Array(items.iter().map(|v| map_strings(v, map)).collect()),
        Value::Object(members) => Value::Object(
            members
                .iter()
                .map(|(k, v)| (k.clone(), map_strings(v, map)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether the Rust side and the recording agree once both are in the host's path form (D-15): the recordings are posix
/// runs replayed on every host, and on a Windows host the crate joins with `\` where the recording has `/` after a placeholder.
/// On macOS and Linux this is the identity, so those legs stay byte-exact.
pub fn same_on_host(got: &Value, want: &Value) -> bool {
    host_form_value(got, PATH_PLACEHOLDERS, HOST_WINDOWS)
        == host_form_value(want, PATH_PLACEHOLDERS, HOST_WINDOWS)
}

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn platform_of(golden: &Value) -> Result<Platform, String> {
    match golden["platform"].as_str() {
        Some("darwin") => Ok(Platform::Mac),
        Some("win32") => Ok(Platform::Windows),
        Some("linux") => Ok(Platform::Linux),
        other => Err(format!("a platform of {other:?}")),
    }
}

fn engine_platform(platform: Platform) -> EnginePlatform {
    match platform {
        Platform::Mac => EnginePlatform::Mac,
        Platform::Windows => EnginePlatform::Windows,
        Platform::Linux => EnginePlatform::Linux,
    }
}

fn info_platform(platform: Platform) -> InfoPlatform {
    match platform {
        Platform::Mac => InfoPlatform::Mac,
        Platform::Windows => InfoPlatform::Windows,
        Platform::Linux => InfoPlatform::Linux,
    }
}

// ---------------------------------------------------------------------------------------------------------
// The recorders
// ---------------------------------------------------------------------------------------------------------

/// Everything the replay records, in the shape the TypeScript recorded it (paths still real).
#[derive(Default)]
pub struct Recorded {
    pub timeline: Mutex<Vec<String>>,
    /// The general log: `{ step, level, prefix, text }`, `step` the timeline length at the write.
    pub logs: Mutex<Vec<Value>>,
    pub writer_lines: Mutex<Vec<Value>>,
    pub status_updates: Mutex<Vec<Value>>,
    pub dialogs: Mutex<Vec<Value>>,
    /// Every frame sent to the renderer: `{ channel, args }`.
    pub emits: Mutex<Vec<Value>>,
    pub notified: Mutex<Vec<Value>>,
}

impl Recorded {
    pub fn event(&self, text: impl Into<String>) {
        self.timeline.lock().unwrap().push(text.into());
    }

    pub fn clear(&self) {
        self.timeline.lock().unwrap().clear();
        self.logs.lock().unwrap().clear();
        self.writer_lines.lock().unwrap().clear();
        self.status_updates.lock().unwrap().clear();
        self.dialogs.lock().unwrap().clear();
        self.emits.lock().unwrap().clear();
        self.notified.lock().unwrap().clear();
    }

    /// The general log as `LEVEL prefix: message` lines (`-` for no prefix), the uninstall and library goldens' shape.
    pub fn log_lines(&self) -> Vec<String> {
        self.logs
            .lock()
            .unwrap()
            .iter()
            .map(|l| {
                format!(
                    "{} {}: {}",
                    l["level"].as_str().unwrap_or_default().to_uppercase(),
                    l["prefix"].as_str().unwrap_or("-"),
                    l["text"].as_str().unwrap_or_default()
                )
            })
            .collect()
    }
}

pub fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

pub fn level_label(level: Level) -> &'static str {
    match level {
        Level::Debug => "DEBUG",
        Level::Info => "INFO",
        Level::Warning => "WARNING",
        Level::Error => "ERROR",
    }
}

fn game_target_value(target: &gamelib_core::paths::LogTarget) -> Value {
    match target {
        gamelib_core::paths::LogTarget::Game {
            app_name,
            runner,
            kind,
        } => json!({
            "kind": "game",
            "appName": app_name,
            "runner": runner.as_str(),
            "type": kind.as_str(),
        }),
        other => json!({ "kind": format!("{other:?}") }),
    }
}

impl LaunchLogSink for Recorded {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        for batch in batches {
            if !matches!(batch.target, gamelib_core::paths::LogTarget::Game { .. }) {
                continue;
            }
            let target = game_target_value(&batch.target);
            for entry in batch.entries {
                match entry {
                    Entry::Line {
                        level, prefix, msg, ..
                    } => {
                        self.writer_lines.lock().unwrap().push(json!({
                            "target": target,
                            "rotate": batch.rotate,
                            "level": level_label(level),
                            "prefix": prefix.as_str(),
                            "text": msg,
                        }));
                        self.event(format!(
                            "writer {} {}",
                            level_label(level),
                            msg.split('\n').next().unwrap_or_default()
                        ));
                    }
                    Entry::Raw(raw) => {
                        self.writer_lines.lock().unwrap().push(json!({
                            "target": target,
                            "rotate": batch.rotate,
                            "raw": raw,
                        }));
                        self.event("writer raw");
                    }
                }
            }
        }
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        let step = self.timeline.lock().unwrap().len();
        let prefix = prefix.as_str();
        self.logs.lock().unwrap().push(json!({
            "step": step,
            "level": level_name(level),
            "prefix": if prefix.is_empty() { Value::Null } else { json!(prefix) },
            "text": msg,
        }));
    }
}

impl FrontendEmitter for Recorded {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        if channel == "gameStatusUpdate" {
            let update = args.first().cloned().unwrap_or(Value::Null);
            self.event(format!(
                "frontend gameStatusUpdate {}",
                update["status"].as_str().unwrap_or_default()
            ));
            self.status_updates.lock().unwrap().push(update);
        }
        self.emits
            .lock()
            .unwrap()
            .push(json!({ "channel": channel, "args": args }));
    }
}

impl EngineUi for Recorded {
    fn notify(&self, title: &str, body: &str) {
        self.notified
            .lock()
            .unwrap()
            .push(json!({ "title": title, "body": body }));
    }

    fn show_dialog(&self, title: &str, body: &str, kind: &str, _ack_id: &str) -> bool {
        let mut dialog = json!({ "title": title, "type": kind });
        if !body.is_empty() {
            dialog["message"] = json!(body);
        }
        self.dialogs.lock().unwrap().push(dialog);
        self.event(format!("frontend showDialog {title}"));
        true
    }

    fn raise_main_window(&self) {
        self.event("appState.raiseMainWindowForInAppDialog");
    }

    fn send_shell_frame(&self, _channel: &str, _args: Vec<Value>) {}
}

// ---------------------------------------------------------------------------------------------------------
// The scripted ports
// ---------------------------------------------------------------------------------------------------------

/// The shell-owned calls of a case, answered as the case scripted them and recorded as the `rust` list the TypeScript recorded.
pub struct ScriptedPorts {
    pub case: Value,
    pub recorded: Arc<Recorded>,
    /// The Rust channels the case reached, in order: `{ channel, args }`.
    pub rust: Mutex<Vec<Value>>,
    /// Whether the library already held the game when the shortcut add started (`None`: it did not run).
    pub stored_at_shortcut_add: Mutex<Option<bool>>,
    /// Filled after the context exists: the ports read the library at a call.
    pub ctx: OnceLock<SideloadCtx>,
    /// The checks the case scripted and the cursor into them.
    checks: Mutex<usize>,
}

impl ScriptedPorts {
    pub fn new(case: Value, recorded: Arc<Recorded>) -> ScriptedPorts {
        ScriptedPorts {
            case,
            recorded,
            rust: Mutex::new(Vec::new()),
            stored_at_shortcut_add: Mutex::new(None),
            ctx: OnceLock::new(),
            checks: Mutex::new(0),
        }
    }

    fn record(&self, channel: &str, args: Value) {
        self.rust
            .lock()
            .unwrap()
            .push(json!({ "channel": channel, "args": args }));
        self.recorded.event(format!("rust {channel}"));
    }

    /// Whether the case scripted this channel to reject (`input.rejecting` names the channels).
    fn rejects(&self, channel: &str) -> bool {
        self.case["input"]["rejecting"]
            .as_array()
            .is_some_and(|list| list.iter().any(|c| c == channel))
    }

    pub fn channels(&self) -> Vec<String> {
        self.rust
            .lock()
            .unwrap()
            .iter()
            .map(|r| r["channel"].as_str().unwrap_or_default().to_string())
            .collect()
    }

    /// The scripted answer of the `index`th check: the last one repeats (`checks` of the TypeScript rig).
    fn scripted_check(&self, index: usize) -> Value {
        let checks = self.case["input"]["safety"]["checks"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        checks
            .get(index)
            .or_else(|| checks.last())
            .cloned()
            .unwrap_or_else(|| json!({ "reply": "yes", "reason": "ok" }))
    }
}

fn parse_tri(text: &str) -> gamelib_safety::tri::Tri {
    serde_json::from_value(json!(text)).expect("a verdict word")
}

/// A `Reply` the scripted check describes: `{ reply, reason, otherKey?, isLink? }`.
fn reply_of(check: &Value, targets: &[gamelib_safety::wire::Target]) -> Reply {
    let verdict = parse_tri(check["reply"].as_str().unwrap_or("yes"));
    let reason: gamelib_safety::wire::Reason =
        serde_json::from_value(check["reason"].clone()).expect("a reason word");
    Reply {
        overall: verdict,
        items: targets
            .iter()
            .map(|t| gamelib_safety::wire::Item {
                id: t.id.clone(),
                verdict,
                reason,
                other_key: check["otherKey"].as_str().map(str::to_string),
                is_link: check["isLink"].as_bool().unwrap_or(false),
                absent: false,
            })
            .collect(),
    }
}

impl SideloadPorts for ScriptedPorts {
    fn add_shortcuts<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record("shortcuts_add", json!([{ "appName": app_name }]));
            let stored = self.ctx.get().is_some_and(|ctx| {
                library_store(ctx)
                    .ok()
                    .and_then(|s| s.get("games"))
                    .is_some_and(|games| {
                        games
                            .to_value()
                            .as_array()
                            .is_some_and(|l| l.iter().any(|g| g["app_name"] == app_name))
                    })
            });
            *self.stored_at_shortcut_add.lock().unwrap() = Some(stored);
            if self.case["input"]["shortcuts"].as_str() == Some("rejects") {
                return Err("synthetic: the shortcut add failed".to_string());
            }
            if self.case["input"]["shortcuts"].as_str() == Some("hangs") {
                std::future::pending::<()>().await;
            }
            Ok(())
        })
    }

    fn remove_shortcuts<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record("shortcuts_remove", json!([{ "appName": app_name }]));
            if self.rejects("shortcuts_remove") {
                return Err("synthetic: shortcuts_remove rejected".to_string());
            }
            Ok(())
        })
    }

    fn remove_steam_shortcut<'a>(
        &'a self,
        app_name: &'a str,
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record("shortcuts_steam_remove", json!([{ "appName": app_name }]));
            if self.rejects("shortcuts_steam_remove") {
                return Err("synthetic: shortcuts_steam_remove rejected".to_string());
            }
            Ok(())
        })
    }

    fn remove_recent<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record("info_recent_remove", json!([{ "appName": app_name }]));
            if self.rejects("info_recent_remove") {
                return Err("synthetic: info_recent_remove rejected".to_string());
            }
            Ok(())
        })
    }

    fn check_removal<'a>(&'a self, request: &'a Request) -> PortFuture<'a, Result<Reply, String>> {
        Box::pin(async move {
            let index = {
                let mut at = self.checks.lock().unwrap();
                let index = *at;
                *at += 1;
                index
            };
            self.record(
                "safety_check_removal",
                json!([serde_json::to_value(request).unwrap()]),
            );
            let check = self.scripted_check(index);
            match check.as_str() {
                Some("rejects") => Err("synthetic: safety check rejected".to_string()),
                // A reply that is not one: no items for the one target.
                Some("malformed") => Ok(Reply {
                    overall: parse_tri("yes"),
                    items: Vec::new(),
                }),
                // An `overall` that is not the fold of its items.
                Some("wrong-overall") => {
                    let mut reply = reply_of(
                        &json!({ "reply": "no", "reason": "folder-looks-shared" }),
                        &request.targets,
                    );
                    reply.overall = parse_tri("yes");
                    Ok(reply)
                }
                _ => Ok(reply_of(&check, &request.targets)),
            }
        })
    }

    fn remove_tree<'a>(
        &'a self,
        request: &'a Request,
    ) -> PortFuture<'a, Result<RemoveReply, String>> {
        Box::pin(async move {
            self.record(
                "safety_remove_tree",
                json!([serde_json::to_value(request).unwrap()]),
            );
            let remove = &self.case["input"]["safety"]["remove"];
            let with = |reply: Reply, outcome| RemoveReply {
                overall: reply.overall,
                items: reply.items,
                outcome,
            };
            match remove.as_str() {
                Some("rejects") => return Err("synthetic: safety remove rejected".to_string()),
                Some("malformed") => {
                    return Ok(with(
                        Reply {
                            overall: parse_tri("yes"),
                            items: Vec::new(),
                        },
                        gamelib_safety::wire::Outcome::Removed,
                    ))
                }
                Some("removed-but-not-yes") => {
                    return Ok(with(
                        reply_of(
                            &json!({ "reply": "no", "reason": "folder-looks-shared" }),
                            &request.targets,
                        ),
                        gamelib_safety::wire::Outcome::Removed,
                    ))
                }
                _ => {}
            }
            let outcome = match remove["outcome"].as_str() {
                Some("failed") => gamelib_safety::wire::Outcome::Failed,
                Some("refused") => gamelib_safety::wire::Outcome::Refused,
                _ => gamelib_safety::wire::Outcome::Removed,
            };
            let removed = outcome == gamelib_safety::wire::Outcome::Removed;
            let verdict = remove["verdict"].as_str().unwrap_or(if removed {
                "yes"
            } else if outcome == gamelib_safety::wire::Outcome::Failed {
                "unknown"
            } else {
                "no"
            });
            let reason = remove["reason"].as_str().unwrap_or(if removed {
                "ok"
            } else {
                "folder-looks-shared"
            });
            Ok(with(
                reply_of(
                    &json!({ "reply": verdict, "reason": reason }),
                    &request.targets,
                ),
                outcome,
            ))
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------------------------------------

pub struct World {
    pub ctx: SideloadCtx,
    pub recorded: Arc<Recorded>,
    pub ports: Arc<ScriptedPorts>,
    pub roots: Roots,
    pub platform: Platform,
    pub shutdown: Shutdown,
    pub input: Value,
    pub app_folder: PathBuf,
    pub user_data: PathBuf,
    _tmp: tempfile::TempDir,
}

/// Builds the world of one case: a fake profile, the contexts around it and the recorders. Seeding is not part of the case, so
/// the recorders are cleared at the end of it.
pub fn build_world(name: &str, golden: &Value) -> Result<World, String> {
    let input = golden["input"].clone();
    let platform = platform_of(golden).map_err(|e| format!("{name}: {e}"))?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    // Canonical (the guard compares canonical paths; macOS's temp dir is behind a symlink), but never verbatim: under a
    // Windows `\\?\` prefix `/` is no separator, so a golden's `<HOME>/Games/...` made real would be one path component.
    let root = tmp.path().canonicalize().map_err(|e| e.to_string())?;
    let root = PathBuf::from(plain_root(&root.to_string_lossy()));
    let home = root.join("home");
    let app_folder = root.join("app");
    let public = root.join("public");
    let user_data = home.join("Library/Application Support/GameLib");
    let tools = root.join("tools");
    for dir in [&home, &app_folder, &public, &user_data, &tools] {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }

    // The global settings the case set.
    let mut defaults = serde_json::Map::new();
    if let Some(settings) = input["settings"].as_object() {
        defaults.extend(settings.clone());
    }
    write(
        &app_folder.join("config.json"),
        &json!({ "version": "v0", "defaultSettings": defaults }).to_string(),
    );

    let recorded = Arc::new(Recorded::default());
    let shutdown = Shutdown::new();
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform(platform),
            EnginePaths {
                app_folder: app_folder.clone(),
                user_data: user_data.clone(),
                tools_path: tools.clone(),
                user_home: home.clone(),
                temp: root.join("temp"),
            },
            shutdown.clone(),
        )
        .with_online(true)
        .with_emitter(recorded.clone())
        .with_ui(recorded.clone()),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), tools.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(platform),
        InfoPaths {
            app_folder: app_folder.clone(),
            user_data: user_data.clone(),
            temp: root.join("temp"),
            public_dir: Some(public),
        },
        "0.11.0".to_string(),
        shutdown.clone(),
        Arc::new(NoHttp),
    ));
    let launch =
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorded.clone()));

    let roots = Roots {
        root: root.clone(),
        home: home.clone(),
    };
    let ports = Arc::new(ScriptedPorts::new(golden.clone(), recorded.clone()));
    let ctx = SideloadCtx::new(launch, platform).with_ports(ports.clone());
    let _ = ports.ctx.set(ctx.clone());

    // The library the case started with.
    if let Some(library) = input.get("library") {
        let seed = roots.expand_value(library);
        library_store(&ctx)
            .map_err(|_| "the library store".to_string())?
            .set("games", Json::from(seed))
            .map_err(|e| format!("{e:?}"))?;
    }
    recorded.clear();
    Ok(World {
        ctx,
        recorded,
        ports,
        roots,
        platform,
        shutdown,
        input,
        app_folder,
        user_data,
        _tmp: tmp,
    })
}

impl World {
    /// The same world with other ports (the crate's own, to run the real `gamelib-safety`).
    pub fn with_ports(mut self, ports: Arc<dyn SideloadPorts>) -> World {
        self.ctx = self.ctx.clone().with_ports(ports);
        self
    }
}

/// The `games` the library holds now, in the golden's words.
pub fn library_now(world: &World) -> Value {
    let games = library_store(&world.ctx)
        .ok()
        .and_then(|s| s.get("games"))
        .map(|g| g.to_value())
        .unwrap_or_else(|| json!([]));
    world.roots.normalise_value(&games)
}

// ---------------------------------------------------------------------------------------------------------
// The launch rig (the `launch` and `hooks` families)
// ---------------------------------------------------------------------------------------------------------

use std::collections::BTreeMap;

use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost, SpawnClassArg};
use gamelib_sideload::launch::steps::{
    CommandOutput, GameLogWriter, GamelibLaunchSteps, LaunchError, LaunchHosts, LaunchSteps,
    PrepareResult, SeamFuture, WineGameRun, WineHelperRun, WinePrepareResult,
};
use gamelib_sideload::launch::{LaunchSource, WineScope};

/// An `Http` that fails every request: nothing a test does may leave the process.
struct NoHttp;

impl Http for NoHttp {
    fn send(&self, _request: gamelib_info::http::Request) -> HttpFuture<'_> {
        Box::pin(async { Err(HttpError::Network("no network in a test".to_string())) })
    }
}

/// Everything the scripted steps recorded, in the shape the TypeScript recorded it (paths still real).
#[derive(Default)]
pub struct StepRecords {
    pub launcher_calls: Mutex<Vec<Value>>,
    pub rust: Mutex<Vec<Value>>,
    pub wine_commands: Mutex<Vec<Value>>,
    pub spawn_async: Mutex<Vec<Value>>,
    pub window_raises: Mutex<Vec<Value>>,
    pub chmod_calls: Mutex<Vec<Value>>,
    pub runner_calls: Mutex<Vec<Value>>,
    pub delivered: Mutex<Vec<Value>>,
    pub setting_writes: Mutex<Vec<Value>>,
    /// The paths `program_missing` was asked about (98.5-36). Not part of any recording: the TS never asked.
    pub program_checks: Mutex<Vec<String>>,
    /// The paths `real_path` was asked about, and the app bundle each `run_game` was handed (quick 261224-eqy). Not part of
    /// any recording, and the bundle is deliberately outside [`call_value`].
    pub real_path_checks: Mutex<Vec<String>>,
    pub app_bundles: Mutex<Vec<Option<PathBuf>>>,
}

/// `value` without its null members (`logTargets` in the golden carry none).
pub fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(members) => Value::Object(
            members
                .into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, without_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

/// The golden's shape of one runner call (what the caller added: the runner's own log target is the call's, not compared).
pub fn call_value(args: &RunnerCallArgs) -> Value {
    let own: Vec<Value> = args
        .log_targets
        .iter()
        .filter_map(|t| serde_json::to_value(t).ok())
        .filter(|t| t["target"]["kind"] != json!("runner"))
        .map(without_nulls)
        .collect();
    let mut call = json!({
        "commandParts": args.command_parts,
        "runner": {
            "name": args.runner.name.as_str(),
            "bin": args.runner.bin,
            "dir": args.runner.dir,
            "logPrefix": args.runner.log_prefix,
        },
        "logTargets": own,
        "env": args.env.0,
        "wrappers": args.wrappers,
        "trackKey": args.track_key,
    });
    if let Some(prefix) = &args.log_message_prefix {
        call["logMessagePrefix"] = json!(prefix);
    }
    if args.spawn_class == SpawnClassArg::Game {
        call["spawnClass"] = json!("game");
    }
    call
}

/// The launcher steps of a case: they answer what the TS rig's launcher answered, record each call in the TS shape and run the
/// permission steps for real over the case's executable.
pub struct ScriptedSteps {
    real: GamelibLaunchSteps,
    input: Value,
    case: String,
    pub records: Arc<StepRecords>,
    recorded: Arc<Recorded>,
    roots: Roots,
    /// The file the rig planted and its permission bits as a POSIX host keeps them; `make_executable` sets them as `chmod`
    /// does. Asked only on a host without them (Windows, whose `access(X_OK)` is the file being there), so a darwin or linux
    /// recording replayed there sees the not-executable file the recording saw.
    posix_mode: Mutex<Option<(PathBuf, u32)>>,
}

impl ScriptedSteps {
    fn answer(&self, step: &str) -> Value {
        self.input["launcher"]
            .get(step)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// The step's recorded call, and the throw the case scripted for it.
    fn call(&self, step: &str, args: Value) -> Result<(), LaunchError> {
        self.recorded.event(format!("launcher.{step}"));
        self.records
            .launcher_calls
            .lock()
            .unwrap()
            .push(json!({ "step": step, "args": args }));
        match self.input["launcher"]["throws"][step].as_str() {
            Some(text) => Err(LaunchError::new(format!("Error: {text}"))),
            None => Ok(()),
        }
    }

    fn rust(&self, channel: &str, args: Value) {
        self.recorded.event(format!("rust {channel}"));
        self.records
            .rust
            .lock()
            .unwrap()
            .push(json!({ "channel": channel, "args": [args] }));
    }

    fn env_answer(&self, step: &str) -> Vec<(String, String)> {
        self.answer(step)
            .as_object()
            .map(|map| {
                map.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl LaunchSteps for ScriptedSteps {
    fn game_settings(&self, _app_name: &str) -> Value {
        self.input["gameSettings"].clone()
    }

    fn launch_settings(&self, key: Option<&str>, stored: &Value) -> Value {
        self.rust(
            "engine_launch_settings_get",
            json!({ "key": key, "stored": stored }),
        );
        stored.clone()
    }

    fn prepare_launch<'a>(
        &'a self,
        settings: &'a Value,
        log: &'a GameLogWriter,
        game_info: &'a Value,
    ) -> SeamFuture<'a, Result<PrepareResult, LaunchError>> {
        Box::pin(async move {
            self.call(
                "prepareLaunch",
                json!({
                    "gameSettings": settings,
                    "logWriter": log.target_value(),
                    "gameInfo": game_info,
                }),
            )?;
            let answer = self.answer("prepareLaunch");
            Ok(PrepareResult {
                success: answer["success"].as_bool().unwrap_or(true),
                failure_reason: answer["failureReason"].as_str().map(str::to_string),
                mango_hud_command: None,
                game_mode_bin: None,
                game_scope_command: None,
            })
        })
    }

    fn wrapper_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            self.call(
                "setupWrapperEnvVars",
                json!({ "wrapperEnv": { "appName": app_name, "appRunner": "sideload" } }),
            )?;
            Ok(self.env_answer("setupWrapperEnvVars"))
        })
    }

    fn env<'a>(
        &'a self,
        settings: &'a Value,
        install_path: Option<&'a str>,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            let mut args = json!({ "gameSettings": settings });
            if let Some(path) = install_path {
                args["installPath"] = json!(path);
            }
            self.call("setupEnvVars", args)?;
            Ok(self.env_answer("setupEnvVars"))
        })
    }

    fn known_fix_env<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Vec<(String, String)>, LaunchError>> {
        Box::pin(async move {
            self.call(
                "getKnownFixesEnvVariables",
                json!({ "appName": app_name, "runner": "sideload" }),
            )?;
            Ok(self.env_answer("getKnownFixesEnvVariables"))
        })
    }

    fn wrappers<'a>(
        &'a self,
        settings: &'a Value,
        _mango_hud_command: Option<&'a [String]>,
        _game_mode_bin: Option<&'a str>,
        _game_scope_command: Option<&'a [String]>,
    ) -> SeamFuture<'a, Result<Vec<String>, LaunchError>> {
        Box::pin(async move {
            self.call("setupWrappers", json!({ "gameSettings": settings }))?;
            Ok(self
                .answer("setupWrappers")
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|w| w.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default())
        })
    }

    fn prepare_wine_launch<'a>(
        &'a self,
        app_name: &'a str,
        log: &'a GameLogWriter,
    ) -> SeamFuture<'a, Result<WinePrepareResult, LaunchError>> {
        Box::pin(async move {
            self.call(
                "prepareWineLaunch",
                json!({
                    "game": { "appName": app_name, "runner": "sideload" },
                    "logWriter": log.target_value(),
                }),
            )?;
            let answer = self.answer("prepareWineLaunch");
            let known_fix_env = answer["knownFixEnv"]
                .as_object()
                .map(|map| {
                    map.iter()
                        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                        .collect()
                })
                .unwrap_or_default();
            Ok(WinePrepareResult {
                success: answer["success"].as_bool().unwrap_or(true),
                failure_reason: answer["failureReason"].as_str().map(str::to_string),
                known_fix_env,
            })
        })
    }

    fn umu_id<'a>(
        &'a self,
        app_name: &'a str,
    ) -> SeamFuture<'a, Result<Option<String>, LaunchError>> {
        Box::pin(async move {
            self.rust(
                "info_umu_get",
                json!({ "appName": app_name, "runner": "sideload" }),
            );
            let umu = &self.input["umuId"];
            if let Some(text) = umu["rejects"].as_str() {
                return Err(LaunchError::new(format!("Error: {text}")));
            }
            Ok(umu["id"].as_str().map(str::to_string))
        })
    }

    fn program_missing(&self, path: &str) -> bool {
        self.records
            .program_checks
            .lock()
            .unwrap()
            .push(path.to_string());
        // The case says whether the program file is gone (`noFile`), as the rig plants it; a recording the TS made has no such
        // answer, so the replay never sees a missing program.
        self.input["spec"]["noFile"].as_bool() == Some(true)
    }

    fn real_path(&self, path: &str) -> Option<PathBuf> {
        self.records
            .real_path_checks
            .lock()
            .unwrap()
            .push(path.to_string());
        // A case can say where the program really is (`realPath`): a test cannot plant a file under `/System`.
        match self.input["spec"]["realPath"].as_str() {
            Some(real) => Some(PathBuf::from(real)),
            None => self.real.real_path(path),
        }
    }

    fn is_executable(&self, path: &str) -> bool {
        if !cfg!(unix) {
            if let Some((planted, mode)) = self.posix_mode.lock().unwrap().as_ref() {
                if Path::new(path) == planted.as_path() && planted.exists() {
                    return mode & 0o111 != 0;
                }
            }
        }
        self.real.is_executable(path)
    }

    fn make_executable(&self, path: &str) -> Result<(), LaunchError> {
        self.records.chmod_calls.lock().unwrap().push(json!({
            "path": self.roots.normalise(path),
            "mode": "0o775",
        }));
        if let Some((planted, mode)) = self.posix_mode.lock().unwrap().as_mut() {
            if Path::new(path) == planted.as_path() {
                *mode = 0o775;
            }
        }
        self.real.make_executable(path)
    }

    fn raise_window(&self, context: &str, install_path: &str) {
        self.recorded.event("windowRaiser.raise");
        self.records
            .window_raises
            .lock()
            .unwrap()
            .push(json!({ "context": context, "installPath": install_path }));
    }

    fn run_game<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        app_bundle: Option<PathBuf>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            self.records.app_bundles.lock().unwrap().push(app_bundle);
            self.recorded.event(format!(
                "runner {}",
                args.command_parts
                    .first()
                    .map_or("undefined".to_string(), Clone::clone)
            ));
            self.records
                .runner_calls
                .lock()
                .unwrap()
                .push(call_value(&args));
            self.records.delivered.lock().unwrap().push(json!([]));
            let reply = self.input["reply"]
                .as_array()
                .and_then(|list| list.first())
                .map(|r| r["result"].clone())
                .unwrap_or(Value::Null);
            ExecResult {
                stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
                stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
                full_command: String::new(),
                error: reply["error"].as_str().map(str::to_string),
                abort: reply["abort"].as_bool(),
            }
        })
    }

    fn run_wine_game<'a>(
        &'a self,
        run: WineGameRun<'a>,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            self.recorded
                .event(format!("wine {}", run.command_parts.join(" ")));
            self.records.wine_commands.lock().unwrap().push(json!({
                "commandParts": run.command_parts,
                "gameSettings": run.settings,
                "wait": true,
                "protonVerb": "waitforexitandrun",
                "startFolder": run.start_folder,
                "options": {
                    "wrappers": run.wrappers,
                    "logWriters": [{}],
                    "logMessagePrefix": "Backend",
                    "trackKey": run.app_name,
                    "spawnClass": "game",
                },
            }));
            // A case can script the wine run: `wineRun: { spawnFailed, code }` (98.5-18).
            let run = &self.input["wineRun"];
            Ok(CommandOutput {
                spawn_failed: run["spawnFailed"].as_bool().unwrap_or(false),
                code: run["code"].as_i64().map(|code| code as i32),
                ..CommandOutput::default()
            })
        })
    }

    fn run_wine_helper<'a>(
        &'a self,
        run: WineHelperRun<'a>,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            self.recorded
                .event(format!("wine {}", run.command_parts.join(" ")));
            self.records.wine_commands.lock().unwrap().push(json!({
                "gameSettings": run.settings,
                "commandParts": run.command_parts,
                "wait": true,
                "protonVerb": run.proton_verb,
            }));
            Ok(CommandOutput::default())
        })
    }

    fn tracked_kill<'a>(
        &'a self,
        runner: &'a str,
        key: &'a str,
    ) -> SeamFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.rust(
                "launch_tracked_kill",
                json!({ "runner": runner, "key": key }),
            );
            if self.case.contains("kill-rejects") {
                Err("Error: synthetic kill failure".to_string())
            } else {
                Ok(())
            }
        })
    }

    fn spawn_wineserver<'a>(
        &'a self,
        bin: &'a str,
        wine_prefix: &'a str,
    ) -> SeamFuture<'a, Result<CommandOutput, LaunchError>> {
        Box::pin(async move {
            self.recorded.event(format!("spawnAsync {bin}"));
            self.records.spawn_async.lock().unwrap().push(json!({
                "bin": bin,
                "args": ["-k"],
                "opts": { "env": { "WINEPREFIX": wine_prefix }, "timeout": 15000 },
            }));
            Ok(CommandOutput::default())
        })
    }

    fn kill_bottle_wineserver<'a>(
        &'a self,
        _bottle: &'a str,
        wineserver: &'a str,
    ) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            self.recorded
                .event(format!("killBottleWineServerWith {wineserver}"));
            true
        })
    }
}

/// What the shell hands `SideloadHooks`, over a case's world: its context, the process hosts, the scripted steps, `isCLINoGui`,
/// and the settings sink (which records the writes, global first).
pub struct RigSource {
    pub ctx: Arc<SideloadCtx>,
    pub steps: Arc<ScriptedSteps>,
    pub cli_no_gui: bool,
    pub host: RunnerHost,
    recorded: Arc<Recorded>,
    records: Arc<StepRecords>,
}

impl LaunchSource for RigSource {
    fn ctx(&self) -> Option<Arc<SideloadCtx>> {
        Some(self.ctx.clone())
    }

    fn hosts(&self) -> LaunchHosts {
        LaunchHosts {
            runner: self.host.clone(),
            ..LaunchHosts::default()
        }
    }

    fn cli_no_gui(&self) -> bool {
        self.cli_no_gui
    }

    fn steps(&self, _ctx: &Arc<SideloadCtx>, _hosts: LaunchHosts) -> Arc<dyn LaunchSteps> {
        self.steps.clone()
    }

    fn set_wine_version(
        &self,
        scope: WineScope<'_>,
        value: &Value,
    ) -> Result<(), gamelib_launch::hooks::HookError> {
        let (label, record) = match scope {
            WineScope::Global => (
                "global",
                json!({ "scope": "global", "key": "wineVersion", "value": value }),
            ),
            WineScope::Game(app) => (
                "game",
                json!({ "scope": "game", "appName": app, "key": "wineVersion", "value": value }),
            ),
        };
        self.recorded.event(format!("setting {label} wineVersion"));
        self.records.setting_writes.lock().unwrap().push(record);
        Ok(())
    }
}

/// A launch case's world: the profile, the scripted steps and the executable the case planted.
pub struct Rig {
    pub world: World,
    pub steps: Arc<ScriptedSteps>,
    pub records: Arc<StepRecords>,
    pub executable: Option<PathBuf>,
    pub host: RunnerHost,
}

/// `0o644` for a file's permission bits (Unix hosts only).
pub fn mode_text(path: &Path) -> Value {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(path) {
            Ok(meta) => json!(format!("0o{:o}", meta.permissions().mode() & 0o777)),
            Err(_) => Value::Null,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Value::Null
    }
}

impl Rig {
    pub fn source(&self, cli_no_gui: bool) -> RigSource {
        RigSource {
            ctx: Arc::new(self.world.ctx.clone()),
            steps: self.steps.clone(),
            cli_no_gui,
            host: self.host.clone(),
            recorded: self.world.recorded.clone(),
            records: self.records.clone(),
        }
    }

    pub fn mode(&self) -> Value {
        self.executable.as_deref().map_or(Value::Null, mode_text)
    }
}

/// The library entry of a case's game, the way the oracle's `sideloadRig` seeded it, and the executable on disk.
pub fn build_rig(name: &str, golden: &Value) -> Result<Rig, String> {
    let world = build_world(name, golden)?;
    let input = &world.input;
    let spec = if input["spec"].is_object() {
        input["spec"].clone()
    } else {
        json!({ "platform": "Windows", "executable": "Games/Oracle/game.exe" })
    };
    let platform = spec["platform"].as_str().unwrap_or("Windows").to_string();
    let home = world.roots.home.clone();
    let mut install = serde_json::Map::new();
    let mut executable = None;
    let mut folder = None;
    let mut posix_mode = None;
    if let Some(relative) = spec["executable"].as_str() {
        let path = home.join(relative);
        install.insert("executable".into(), json!(path.to_string_lossy()));
        folder = path.parent().map(|p| p.to_string_lossy().into_owned());
        if spec["noFile"].as_bool() == Some(true) {
        } else if relative.ends_with(".app") {
            // An application bundle is a folder.
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            // The recorded mode, whatever this machine's umask is.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
        } else {
            write(&path, "#!/bin/sh\n");
            // The hooks rig planted an executable file; the launch rig's default is a file that is not.
            let default_mode = if input["spec"].is_object() {
                0o644
            } else {
                0o755
            };
            let mode = spec["mode"].as_u64().unwrap_or(default_mode) as u32;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
                    .map_err(|e| e.to_string())?;
            }
            posix_mode = Some((path.clone(), mode));
        }
        executable = Some(path);
    }
    install.insert("platform".into(), json!(platform));
    install.insert("is_dlc".into(), json!(false));
    let mut entry = serde_json::Map::new();
    entry.insert("runner".into(), json!("sideload"));
    entry.insert("app_name".into(), json!(APP));
    entry.insert("title".into(), json!("Oracle Sideload"));
    entry.insert("install".into(), Value::Object(install));
    if let Some(folder) = folder {
        entry.insert("folder_name".into(), json!(folder));
    }
    entry.insert(
        "art_cover".into(),
        json!("https://example.invalid/cover.png"),
    );
    entry.insert(
        "art_square".into(),
        json!("https://example.invalid/square.png"),
    );
    entry.insert(
        "is_installed".into(),
        json!(input["game"]["installed"].as_bool() != Some(false)),
    );
    entry.insert("canRunOffline".into(), json!(true));
    if let Some(url) = spec["browserUrl"].as_str() {
        entry.insert("browserUrl".into(), json!(url));
    }
    library_store(&world.ctx)
        .map_err(|_| "the library store".to_string())?
        .set("games", Json::from(json!([Value::Object(entry)])))
        .map_err(|e| format!("{e:?}"))?;

    let empty_bin = world.roots.root.join("empty-bin");
    std::fs::create_dir_all(&empty_bin).map_err(|e| e.to_string())?;
    let mut env = BTreeMap::new();
    env.insert("PATH".to_string(), empty_bin.to_string_lossy().into_owned());
    let host = RunnerHost {
        env,
        path: empty_bin.to_string_lossy().into_owned(),
    };
    let records = Arc::new(StepRecords::default());
    let steps = Arc::new(ScriptedSteps {
        real: GamelibLaunchSteps::new(world.ctx.clone(), LaunchHosts::default()),
        input: world.roots.expand_value(input),
        case: name.to_string(),
        records: records.clone(),
        recorded: world.recorded.clone(),
        roots: world.roots.clone(),
        posix_mode: Mutex::new(posix_mode),
    });
    // Seeding is not part of the case.
    world.recorded.clear();
    Ok(Rig {
        world,
        steps,
        records,
        executable,
        host,
    })
}

/// What every launch and hooks case compares besides its answer: the runner, the wine commands, the spawns, the window raises,
/// the permission changes, the executable's mode, the status frames, the dialogs, the general log (with the timeline step each
/// line was written at), the game's own log, the timeline, the settings writes and the shell calls. `flushLogForwarder` is the
/// TS log forwarder's own event (Rust has none), and the hooks recording ran without a catalogue, so its dialog title is the key.
pub fn compare_effects(
    name: &str,
    rig: &Rig,
    golden: &Value,
    mode_before: &Value,
    hooks_family: bool,
) -> Result<(), String> {
    let records = &rig.records;
    let roots = &rig.world.roots;
    let recorded = &rig.world.recorded;
    let list =
        |m: &Mutex<Vec<Value>>| roots.normalise_value(&Value::Array(m.lock().unwrap().clone()));

    let mut want_calls = golden["runnerCalls"].clone();
    if let Some(calls) = want_calls.as_array_mut() {
        for call in calls {
            if let Some(targets) = call["logTargets"].as_array_mut() {
                targets.retain(|t| t["target"]["kind"] != json!("runner"));
            }
        }
    }
    let mut want_dialogs = golden["dialogs"].clone();
    if hooks_family {
        if let Some(dialogs) = want_dialogs.as_array_mut() {
            for dialog in dialogs {
                if dialog["title"] == json!("box.error.launchAborted") {
                    dialog["title"] = json!("Launch aborted");
                }
            }
        }
    }
    let want_timeline: Vec<Value> = golden["timeline"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|event| event != "flushLogForwarder")
        .map(|event| match event.as_str() {
            Some("frontend showDialog box.error.launchAborted") if hooks_family => {
                json!("frontend showDialog Launch aborted")
            }
            _ => event,
        })
        .collect();
    let timeline: Vec<Value> = recorded
        .timeline
        .lock()
        .unwrap()
        .iter()
        // The hooks recording kept no record of the window raiser.
        .filter(|event| !(hooks_family && *event == "windowRaiser.raise"))
        .map(|event| json!(event))
        .collect();
    let timeline = roots.normalise_value(&Value::Array(timeline));

    let mut compared: Vec<(&str, Value, Value)> = vec![
        ("runnerCalls", list(&records.runner_calls), want_calls),
        (
            "delivered",
            list(&records.delivered),
            golden["delivered"].clone(),
        ),
        (
            "wineCommands",
            list(&records.wine_commands),
            golden["wineCommands"].clone(),
        ),
        (
            "spawnAsync",
            list(&records.spawn_async),
            golden["spawnAsync"].clone(),
        ),
        (
            "windowRaises",
            list(&records.window_raises),
            golden["windowRaises"].clone(),
        ),
        (
            "launcherCalls",
            list(&records.launcher_calls),
            golden["launcherCalls"].clone(),
        ),
        ("rust", list(&records.rust), golden["rust"].clone()),
        (
            "settingWrites",
            list(&records.setting_writes),
            golden["settingWrites"].clone(),
        ),
        (
            "statusUpdates",
            roots.normalise_value(&Value::Array(
                recorded.status_updates.lock().unwrap().clone(),
            )),
            golden["statusUpdates"].clone(),
        ),
        (
            "dialogs",
            roots.normalise_value(&Value::Array(recorded.dialogs.lock().unwrap().clone())),
            want_dialogs,
        ),
        (
            "logs",
            roots.normalise_value(&Value::Array(recorded.logs.lock().unwrap().clone())),
            golden["logs"].clone(),
        ),
        (
            "writerLines",
            roots.normalise_value(&Value::Array(recorded.writer_lines.lock().unwrap().clone())),
            golden["writerLines"].clone(),
        ),
        ("timeline", timeline, Value::Array(want_timeline)),
    ];
    if cfg!(unix) {
        compared.push((
            "chmodCalls",
            list(&records.chmod_calls),
            golden["chmodCalls"].clone(),
        ));
        compared.push((
            "executableMode",
            json!({ "before": mode_before, "after": rig.mode() }),
            golden["executableMode"].clone(),
        ));
    }
    for (what, got, want) in compared {
        // The hooks recording kept no record of the window raiser or the permission steps.
        if hooks_family && want.is_null() {
            continue;
        }
        if !same_on_host(&got, &want) {
            return Err(format!(
                "{name}: {what} was {got}, the recording has {want}"
            ));
        }
    }
    Ok(())
}
