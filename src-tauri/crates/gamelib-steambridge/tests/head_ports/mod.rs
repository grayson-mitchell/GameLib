//! The scripted ports of the bridge launch head (97-07 to 97-09; 97-10 adds the rest), answering each call from a
//! recording and recording what Rust asked.
//!
//! [`ReplayEngine`] (97-09) answers the engine ops the recording holds (`engine_decide_launch`, `engine_bottle_prepare`,
//! `engine_state_record_decision`, `engine_selection_clear`, `engine_is_crossover_missing`, `steambridge_session_phase`)
//! through [`Scripted`], and runs every local read (the stored override, the marker and pin facts, the engine state
//! facts, the registry) as the production fill does, over a real engine context on the case's fake HOME. [`ReplaySettings`]
//! composes the bridge bottle settings from the recorded global settings and the production registry and fallback builder.
//!
//! [`ReplayKnownFixPorts`] is the `KnownFixPorts` fill a `known_fixes` replay runs the applier over. Every call across
//! the TypeScript-to-Rust boundary (`wine_winetricks_install`, `knownfix_apply_registry`, `knownfix_resolve_overlay_env`,
//! `scan_pe_imported_dlls`) is asserted against the step's next recorded `rust` entry through [`Scripted`] (channel and
//! arguments, in order) and answered with its recorded reply or rejection; a call the recording lacks is a problem that
//! [`Scripted::finish`] reports by channel. The status frames go to the same [`Scripted`] as `emits` and `bus`.
//!
//! The wine commands the applier runs itself (the `runInPrefix` entries, the DLL-override `reg add`) are not `rust`
//! entries in a recording: they are `result.wineCommands`, with the settings they ran under in the rig's reduced form (the
//! wine installation, the bottle, the prefix as `null` when empty, the user's env). The port records each in that shape,
//! and a recording holds no reply for them, so the replay answers from [`WineScript`], which mirrors the `wine:` member
//! of each TypeScript case (the exit code a case scripted; `0` for the rest).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::clock::SystemClock;
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_engine::sinks::EngineLog;
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::notices::{ack_line, notify_line};
use gamelib_steambridge::head::ports::{
    AckResult, EnginePorts, EnsureOutcome, KnownFixPorts, NoticePorts, PinFacts, SettingsSource,
    WineRun,
};
use gamelib_steambridge::head::prod::{ProdEnginePorts, ProdSettingsSource};
use gamelib_steambridge::ports::BridgeStore;
use gamelib_steaminstall::ports::Frontend;
use gamelib_store::host::StoreHost;
use serde_json::{json, Map, Value};

use crate::common::Scripted;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// An [`EngineLog`] that keeps every line as `(level, line)`, in order.
#[derive(Default)]
pub struct ReplayLog {
    lines: Mutex<Vec<(String, String)>>,
}

impl ReplayLog {
    pub fn new() -> Arc<ReplayLog> {
        Arc::new(ReplayLog::default())
    }

    /// The lines logged since the last take, oldest first.
    pub fn take(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *locked(&self.lines))
    }

    fn push(&self, level: &str, line: &str) {
        locked(&self.lines).push((level.to_string(), line.to_string()));
    }
}

impl EngineLog for ReplayLog {
    fn info(&self, line: &str) {
        self.push("info", line);
    }

    fn warn(&self, line: &str) {
        self.push("warn", line);
    }

    fn error(&self, line: &str) {
        self.push("error", line);
    }
}

/// What a case scripted a wine command to answer (the `wine:` member of the TypeScript case): by the command's parts.
pub type WineScript = Box<dyn Fn(&[String]) -> WineRun + Send + Sync>;

/// A wine command that exits 0 with nothing on stderr.
pub fn wine_ok(_parts: &[String]) -> WineRun {
    WineRun {
        code: Some(0),
        stderr: String::new(),
    }
}

/// The scripted [`KnownFixPorts`] a `known_fixes` replay runs over.
pub struct ReplayKnownFixPorts {
    scripted: Arc<Scripted>,
    wine: WineScript,
    commands: Mutex<Vec<Value>>,
}

impl ReplayKnownFixPorts {
    pub fn new(scripted: Arc<Scripted>, wine: WineScript) -> ReplayKnownFixPorts {
        ReplayKnownFixPorts {
            scripted,
            wine,
            commands: Mutex::new(Vec::new()),
        }
    }

    /// The wine commands run since the last take, in the recording's shape (`<HOME>` is the caller's to normalise).
    pub fn take_wine_commands(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.commands))
    }
}

/// The rig's `reducedSettings`: the wine installation, the bottle, the prefix (`null` when empty) and the user's env.
fn reduced_settings(settings: &Value) -> Value {
    json!({
        "wineVersion": settings["wineVersion"],
        "wineCrossoverBottle": settings["wineCrossoverBottle"],
        "winePrefix": match settings.get("winePrefix").and_then(Value::as_str) {
            Some(prefix) if !prefix.is_empty() => json!(prefix),
            _ => Value::Null,
        },
        "env": settings.get("enviromentOptions").cloned().unwrap_or_else(|| json!([])),
    })
}

impl KnownFixPorts for ReplayKnownFixPorts {
    fn run_wine(
        &self,
        settings: Value,
        command_parts: Vec<String>,
        wait: bool,
    ) -> BoxFuture<Result<WineRun, String>> {
        let run = (self.wine)(&command_parts);
        locked(&self.commands).push(json!({
            "commandParts": command_parts,
            "startFolder": Value::Null,
            "wait": wait,
            "protonVerb": "run",
            "skipPrefixCheckIKnowWhatImDoing": true,
            "gameSettings": reduced_settings(&settings),
        }));
        Box::pin(async move { Ok(run) })
    }

    fn winetricks_install(
        &self,
        settings: Value,
        app_id: String,
        verbs: Vec<String>,
    ) -> BoxFuture<Result<Vec<String>, String>> {
        let reply = self.scripted.take(
            "wine_winetricks_install",
            vec![
                json!({ "runner": "steam", "appName": app_id, "settings": settings }),
                json!(verbs),
            ],
        );
        Box::pin(async move {
            let reply = reply?;
            reply
                .as_array()
                .map(|words| {
                    words
                        .iter()
                        .filter_map(|w| w.as_str().map(str::to_string))
                        .collect()
                })
                .ok_or_else(|| "scripted:wine_winetricks_install:reply-not-a-list".to_string())
        })
    }

    fn apply_registry(
        &self,
        app_id: String,
        label: String,
        settings: Value,
        bottle_dir: Option<PathBuf>,
    ) -> BoxFuture<Result<(), String>> {
        let reply = self.scripted.take(
            "knownfix_apply_registry",
            vec![json!({
                "appId": app_id,
                "label": label,
                "gameSettings": settings,
                "bottleDir": bottle_dir.map(|p| p.to_string_lossy().into_owned()),
            })],
        );
        Box::pin(async move { reply.map(|_| ()) })
    }

    fn resolve_overlay_env(
        &self,
        app_id: String,
        label: String,
        wine_type: Option<String>,
        base_values: BTreeMap<String, String>,
    ) -> BoxFuture<Result<Value, String>> {
        let reply = self.scripted.take(
            "knownfix_resolve_overlay_env",
            vec![json!({
                "appId": app_id,
                "label": label,
                "wineType": wine_type,
                "baseValues": base_values,
            })],
        );
        Box::pin(async move { reply })
    }

    fn pe_imported_dlls(&self, exe: PathBuf) -> BoxFuture<Result<Value, String>> {
        let reply = self.scripted.take(
            "scan_pe_imported_dlls",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        );
        Box::pin(async move { reply })
    }

    fn send_status(&self, payload: Value) {
        Frontend::emit(&*self.scripted, "gameStatusUpdate", payload.clone());
        Frontend::bus(&*self.scripted, "gameStatusUpdate", payload);
    }

    fn process_env(&self, _key: &str) -> Option<String> {
        // The recorder cleared the overlay base keys from its own env: a developer's shell never reaches a recording.
        None
    }
}

/// The scripted [`NoticePorts`] a `notices` replay runs the head's notices over (97-08).
///
/// The copy is the catalogue the replay hands in (the shipped English one, or the empty one whose answer is the inline
/// default); every toast goes to [`Scripted::record_notify`], so its `finish` holds the toasts to the recording, and
/// every line goes to one ordered list, `(level, line)`, the replay holds to `result.logs`.
///
/// The display ack table is the replay's: `new_ack_id` counts `ack-1`, `ack-2`, ... across the case (the recorder's own
/// spelling), `track_ack` holds the id and its log prefix, and [`ReplayNoticePorts::settle_pending`] settles what the
/// case settled, after the step, as the recorder did. The `drmNotice` latch is one set per case, the notice counter's
/// highest value one number, and the library's title the one the case's recorded frame names.
pub struct ReplayNoticePorts {
    scripted: Arc<Scripted>,
    catalog: Catalog,
    library_title: String,
    lines: Mutex<Vec<(String, String)>>,
    raises: Mutex<u32>,
    acks_issued: Mutex<u32>,
    pending: Mutex<Vec<(String, String)>>,
    claimed: Mutex<Vec<String>>,
    seq_last: Mutex<f64>,
    echo_keys: bool,
}

impl ReplayNoticePorts {
    pub fn new(
        scripted: Arc<Scripted>,
        catalog: Catalog,
        library_title: String,
    ) -> ReplayNoticePorts {
        ReplayNoticePorts {
            scripted,
            catalog,
            library_title,
            lines: Mutex::new(Vec::new()),
            raises: Mutex::new(0),
            acks_issued: Mutex::new(0),
            pending: Mutex::new(Vec::new()),
            claimed: Mutex::new(Vec::new()),
            seq_last: Mutex::new(0.0),
            echo_keys: false,
        }
    }

    /// Answers every copy as its catalogue key. The `launch_head` rig ran with no catalogue loaded, so its recorded
    /// toasts and dialogs carry the keys (`gamelib:steam.engine.sharedBottle`), not English text.
    pub fn echoing_keys(mut self) -> ReplayNoticePorts {
        self.echo_keys = true;
        self
    }

    /// The lines logged since the last take, oldest first.
    pub fn take_logs(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *locked(&self.lines))
    }

    /// The main-window raises since the last take.
    pub fn take_raises(&self) -> u32 {
        std::mem::take(&mut *locked(&self.raises))
    }

    /// The acks tracked since the last settle, `(ack id, log prefix)`, in the order they were tracked.
    pub fn pending_acks(&self) -> Vec<(String, String)> {
        locked(&self.pending).clone()
    }

    /// Settles the pending ack `ack_id` with `result`, logging the line a settle logs. `false` when none is pending
    /// under that id.
    pub fn settle(&self, ack_id: &str, result: AckResult) -> bool {
        let mut pending = locked(&self.pending);
        let Some(at) = pending.iter().position(|(id, _)| id == ack_id) else {
            return false;
        };
        let (_, prefix) = pending.remove(at);
        drop(pending);
        self.push("info", &ack_line(&prefix, &result));
        true
    }

    /// Forgets the acks the case left pending (a recorded `pending` outcome: the 15 s timer never ran).
    pub fn drop_pending(&self) {
        locked(&self.pending).clear();
    }

    fn push(&self, level: &str, line: &str) {
        locked(&self.lines).push((level.to_string(), line.to_string()));
    }
}

impl NoticePorts for ReplayNoticePorts {
    fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        if self.echo_keys {
            return key.to_string();
        }
        self.catalog.t_unescaped(key, default, params)
    }

    fn info(&self, line: &str) {
        self.push("info", line);
    }

    fn warn(&self, line: &str) {
        self.push("warn", line);
    }

    fn notify(&self, title: &str, body: &str) {
        self.scripted.record_notify(title, body);
        self.push("info", &notify_line(title));
    }

    fn raise_main_window(&self) {
        *locked(&self.raises) += 1;
    }

    fn new_ack_id(&self) -> String {
        let mut issued = locked(&self.acks_issued);
        *issued += 1;
        format!("ack-{issued}")
    }

    fn track_ack(&self, ack_id: &str, line_prefix: &str) {
        locked(&self.pending).push((ack_id.to_string(), line_prefix.to_string()));
    }

    fn show_dialog(&self, title: &str, message: &str, ack_id: &str) -> bool {
        Frontend::emit(
            &*self.scripted,
            "showDialog",
            json!([title, message, "MESSAGE", Value::Null, ack_id]),
        );
        true
    }

    fn claim_drm_notice(&self, key: &str) -> bool {
        let mut claimed = locked(&self.claimed);
        if claimed.iter().any(|k| k == key) {
            return false;
        }
        claimed.push(key.to_string());
        true
    }

    fn send_frame(&self, channel: &str, payload: Value) {
        Frontend::emit(&*self.scripted, channel, payload);
    }

    fn send_status(&self, payload: Value) {
        Frontend::emit(&*self.scripted, "gameStatusUpdate", payload.clone());
        Frontend::bus(&*self.scripted, "gameStatusUpdate", payload);
    }

    fn library_title(&self, _app_id: &str) -> String {
        self.library_title.clone()
    }

    fn next_notice_seq(&self) -> Result<Value, String> {
        self.scripted.take("steampoll_next_notice_seq", Vec::new())
    }

    fn notice_seq_last(&self) -> f64 {
        *locked(&self.seq_last)
    }

    fn set_notice_seq_last(&self, last: f64) {
        *locked(&self.seq_last) = last;
    }
}

/// A real engine context on `home`, the way the shell fills one: the paths of a macOS profile, the system clock and a
/// shutdown of its own. The recordings were made on macOS (`Library/Application Support/...`).
pub fn engine_ctx(home: &std::path::Path) -> Arc<EngineCtx> {
    let app_folder = home.join("Library/Application Support/GameLib");
    Arc::new(EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Mac,
        EnginePaths {
            tools_path: app_folder.join("tools"),
            user_data: app_folder.clone(),
            app_folder,
            user_home: home.to_path_buf(),
            temp: home.join("tmp"),
        },
        Shutdown::new(),
    ))
}

/// The scripted [`EnginePorts`] an engine replay runs [`select_launch_engine`] over (97-09).
///
/// Every engine op the recording holds is asserted against the step's next recorded `rust` entry (channel and arguments,
/// in order) and answered with its recorded reply or rejection. Everything the TypeScript read locally (the stored
/// override, the marker and the pins, the engine state facts, the path check, the registry) runs as the production fill
/// does, over a real engine context on the case's fake HOME: the seeded files are what those reads see.
pub struct ReplayEngine {
    scripted: Arc<Scripted>,
    ctx: Arc<EngineCtx>,
    local: ProdEnginePorts,
}

impl ReplayEngine {
    pub fn new(scripted: Arc<Scripted>, ctx: Arc<EngineCtx>) -> ReplayEngine {
        let store: Arc<dyn BridgeStore> = scripted.clone();
        let for_prod = Arc::clone(&ctx);
        ReplayEngine {
            scripted,
            local: ProdEnginePorts::new(move || Some(Arc::clone(&for_prod)), store),
            ctx,
        }
    }
}

impl EnginePorts for ReplayEngine {
    fn stored_override(&self, app_id: &str) -> Value {
        self.local.stored_override(app_id)
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        self.local.wine_bin_hints()
    }

    fn monitor_phase(&self, app_id: &str) -> BoxFuture<Option<String>> {
        let reply = self.scripted.take(
            "steambridge_session_phase",
            vec![json!({ "appId": app_id })],
        );
        Box::pin(async move {
            // A rejected read is the fail-closed `running` of `guardedMonitorPhase`.
            match reply {
                Ok(reply) => reply["phase"].as_str().map(str::to_string),
                Err(_) => Some("running".to_string()),
            }
        })
    }

    fn is_crossover_missing(&self, hint_wine_bins: Vec<String>) -> BoxFuture<Result<bool, String>> {
        let reply = self.scripted.take(
            "engine_is_crossover_missing",
            vec![json!({ "hintWineBins": hint_wine_bins })],
        );
        Box::pin(async move { reply.map(|v| v == Value::Bool(true)) })
    }

    fn pin_facts(&self, bottle: &str) -> PinFacts {
        self.local.pin_facts(bottle)
    }

    fn decide_launch(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        let reply = self.scripted.take("engine_decide_launch", vec![request]);
        Box::pin(async move { reply })
    }

    fn ensure_pinned_engine(&self, pin_id: &str, app_id: &str) -> BoxFuture<EnsureOutcome> {
        let reply = self.scripted.take(
            "engine_fallback_ensure",
            vec![json!({ "pinId": pin_id, "appName": app_id, "runner": "steam" })],
        );
        Box::pin(async move {
            match reply {
                Ok(reply) if reply["ok"] == json!(true) => EnsureOutcome::Ready,
                Ok(reply) if reply["aborted"] == json!(true) => EnsureOutcome::Aborted,
                Ok(reply) => EnsureOutcome::Failed {
                    reason: reply["reason"]
                        .as_str()
                        .unwrap_or("download-failed")
                        .to_string(),
                    error: reply["error"].as_str().unwrap_or_default().to_string(),
                    close_status: false,
                },
                Err(error) => EnsureOutcome::Failed {
                    reason: "download-failed".to_string(),
                    error,
                    close_status: true,
                },
            }
        })
    }

    fn path_exists(&self, path: &str) -> bool {
        self.local.path_exists(path)
    }

    fn register_selection(&self, app_id: &str, selection: &EngineSelection) {
        self.local.register_selection(app_id, selection);
    }

    fn prepare_bottle(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        let reply = self.scripted.take("engine_bottle_prepare", vec![request]);
        Box::pin(async move { reply })
    }

    fn restore_pin_id(&self, bottle: &str) -> String {
        self.local.restore_pin_id(bottle)
    }

    fn record_decision(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        let reply = self
            .scripted
            .take("engine_state_record_decision", vec![request]);
        Box::pin(async move { reply })
    }

    fn state_facts(&self, app_id: &str) -> Value {
        self.local.state_facts(app_id)
    }

    fn clear_selection(&self, app_id: &str) -> BoxFuture<Result<(), String>> {
        let reply = self
            .scripted
            .take("engine_selection_clear", vec![json!({ "key": app_id })]);
        self.ctx.registry.clear_engine_selection_quiet(None, app_id);
        Box::pin(async move { reply.map(|_| ()) })
    }
}

/// A [`SettingsSource`] over the recorded global settings and CrossOver wine, and the production registry and fallback
/// builder on the case's engine context. The global settings are not a seeded file in a recording (the rig held them in
/// memory), so they are the recorded `fallbackSettings` of the case's bottle prepare.
pub struct ReplaySettings {
    local: ProdSettingsSource,
    global: Value,
    crossover: Option<Value>,
}

impl ReplaySettings {
    pub fn new(ctx: Arc<EngineCtx>, global: Value, crossover: Option<Value>) -> ReplaySettings {
        ReplaySettings {
            local: ProdSettingsSource::new(move || Some(Arc::clone(&ctx))),
            global,
            crossover,
        }
    }
}

impl SettingsSource for ReplaySettings {
    fn global_settings(&self) -> Value {
        self.global.clone()
    }

    fn crossover_wine(&self, label: &str) -> Option<Value> {
        self.crossover.clone().map(|mut wine| {
            wine["name"] = json!(label);
            wine
        })
    }

    fn engine_selection(&self, app_id: &str) -> Option<NonCrossoverEngine> {
        self.local.engine_selection(app_id)
    }

    fn fallback_settings(&self, bottle: &str, engine: &NonCrossoverEngine, base: &Value) -> Value {
        self.local.fallback_settings(bottle, engine, base)
    }
}
