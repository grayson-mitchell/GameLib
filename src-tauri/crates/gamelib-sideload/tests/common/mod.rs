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
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_log::{Entry, Level, Prefix, TargetBatch};
use gamelib_safety::wire::{RemoveReply, Reply, Request};
use gamelib_sideload::ctx::{library_store, Platform, PortFuture, SideloadCtx, SideloadPorts};
use gamelib_sideload::testing::{host_form_value, HOST_WINDOWS, PATH_PLACEHOLDERS};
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

    fn send_to_sidecar(&self, _channel: &str, _args: Vec<Value>) {}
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
    let root = tmp.path().canonicalize().map_err(|e| e.to_string())?;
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
        Arc::new(ReqwestHttp::new()),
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
