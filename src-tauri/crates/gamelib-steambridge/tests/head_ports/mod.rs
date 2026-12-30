//! The scripted ports of the bridge launch head (97-07 to 97-10), answering each call from a recording and recording what
//! Rust asked.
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
//!
//! **97-10's ports.** [`ReplayHeadOps`] answers the head's own calls (the settle cancel, the running flag, the exe resolve, the
//! placement, the failed mark, the launch op, the CEG report) from the recording, and runs every local read (the bottle's
//! readiness, the DRM read over the scripted PE scans, the working dir, the per-game env) as the production fill does, over
//! the case's fake HOME. The launch op's input is held to the recorded payload by [`launch_input_problems`]: both go through
//! `decode_launch_input`, and the recording's `false` flags are dropped on both sides (the view omits a flag that is off).
//! [`ReplayDrmSeam`] and [`ReplayOverlaySeam`] stand in for 97.1 and 97.2: each takes what the head hands it, holds it to the
//! recording, and performs the recorded effects of the arm it replaces.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_engine::sinks::EngineLog;
use gamelib_i18n::Catalog;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::drm_stamp::{
    detect_exe_steam_drm, detect_launch_drm_wrapper, DrmSignal, Wrapper,
};
use gamelib_steambridge::head::connectivity::{IfaceFamily, IfaceInfo, MonitorStatus};
use gamelib_steambridge::head::input::LaunchParts;
use gamelib_steambridge::head::notices::{ack_line, notify_line};
use gamelib_steambridge::head::ports::{
    AckResult, ConnectivityPort, DrmOverlayRequest, DrmPrepared, DrmSeam, DrmSetupArgs,
    EnginePorts, EnsureOutcome, HeadOps, KnownFixPorts, LaunchDrm, NoticePorts,
    OverlayMergeRequest, OverlayMerged, OverlaySeam, PinFacts, SettingsSource, TcpOverlay,
    TcpOverlayRequest, WineRun,
};
use gamelib_steambridge::head::prod::{bottle_facts_of, ProdEnginePorts, ProdSettingsSource};
use gamelib_steambridge::head::settings::{bridge_bottle_settings, RunnerRegistry};
use gamelib_steambridge::helper::cloud_sync::CloudVerdict;
use gamelib_steambridge::launch_exe::{resolve_launch_arguments, resolve_launch_working_dir};
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::steps::{OverlayStatePort, OverlaySteps, PushRefused};
use gamelib_steambridge::place::PlaceArgs;
use gamelib_steambridge::ports::{BridgeCtx, BridgeStore};
use gamelib_steambridge::session::launch::{decode_launch_input, LaunchAnswer};
use gamelib_steaminstall::bridge_facts::{bottle_dir, is_bridge_bottle_ready};
use gamelib_steaminstall::ports::Frontend;
use gamelib_store::host::StoreHost;
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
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
    bus: bool,
}

impl ReplayKnownFixPorts {
    pub fn new(scripted: Arc<Scripted>, wine: WineScript) -> ReplayKnownFixPorts {
        ReplayKnownFixPorts {
            scripted,
            wine,
            commands: Mutex::new(Vec::new()),
            bus: true,
        }
    }

    /// Sends the status frames to the renderer only: the `launch_head` recorder's bus held none (97-10).
    pub fn renderer_only(mut self) -> ReplayKnownFixPorts {
        self.bus = false;
        self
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

    // The recordings hold no `system.reg`, so no replayed launch may ask for a registry write.
    fn reg_add(&self, _: Value, parts: Vec<String>) -> BoxFuture<Result<WineRun, String>> {
        panic!("a replay asked for a registry write: {parts:?}")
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
        if self.bus {
            Frontend::bus(&*self.scripted, "gameStatusUpdate", payload);
        }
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
    bus: bool,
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
            bus: true,
        }
    }

    /// Sends the status frames to the renderer only: the `launch_head` recorder's bus held none (97-10).
    pub fn renderer_only(mut self) -> ReplayNoticePorts {
        self.bus = false;
        self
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
        if self.bus {
            Frontend::bus(&*self.scripted, "gameStatusUpdate", payload);
        }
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
    /// How many page-probe holds are alive (97.3 gate G1). Not a recorded call: the TypeScript had none.
    pub page_probe_holds: Arc<std::sync::atomic::AtomicUsize>,
}

/// One alive page-probe hold of a [`ReplayEngine`].
struct ReplayPageProbeHold(Arc<std::sync::atomic::AtomicUsize>);

impl Drop for ReplayPageProbeHold {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl ReplayEngine {
    pub fn new(scripted: Arc<Scripted>, ctx: Arc<EngineCtx>) -> ReplayEngine {
        let store: Arc<dyn BridgeStore> = scripted.clone();
        let for_prod = Arc::clone(&ctx);
        ReplayEngine {
            scripted,
            local: ProdEnginePorts::new(move || Some(Arc::clone(&for_prod)), store),
            ctx,
            page_probe_holds: Arc::default(),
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

    fn reconcile_marker(&self, bottle: &str) -> BoxFuture<Result<Value, String>> {
        let reply = self.scripted.take(
            "engine_bottle_reconcile_marker",
            vec![json!({ "bottleName": bottle })],
        );
        Box::pin(async move { reply })
    }

    fn hold_page_probes(&self, _bottle: &str) -> BoxFuture<Box<dyn std::any::Any + Send>> {
        let holds = Arc::clone(&self.page_probe_holds);
        Box::pin(async move {
            holds.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Box::new(ReplayPageProbeHold(holds)) as Box<dyn std::any::Any + Send>
        })
    }

    fn preflight_crossover(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        let reply = self
            .scripted
            .take("engine_preflight_crossover", vec![request]);
        Box::pin(async move { reply })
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
            local: ProdSettingsSource::new(
                move || Some(Arc::clone(&ctx)),
                gamelib_engine::config::SettingsFacts::default,
            ),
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

// ---------------------------------------------------------------------------------------------
// 97-10: the launch head's own ports
// ---------------------------------------------------------------------------------------------

/// `settings` without the members that are `false`: the view omits a flag that is off, a recording keeps it.
pub fn without_off_flags(settings: &Value) -> Value {
    let mut out = settings.as_object().cloned().unwrap_or_default();
    out.retain(|_, v| *v != json!(false));
    Value::Object(out)
}

/// A launch input with its two settings members reduced as [`without_off_flags`] reduces them.
fn comparable_input(input: &Value) -> Value {
    let mut out = input.clone();
    for member in ["settings", "redistSettings"] {
        if out.get(member).is_some() {
            out[member] = without_off_flags(&out[member]);
        }
    }
    out
}

/// Every difference between the launch input the head built (`got`) and the one the TypeScript recorded (`want`): both must
/// decode through the op's own strict decode and stay within the places GameLib owns (T-97-23), and they must be equal once
/// the off flags of the two settings are dropped. Empty when the head handed the op what the TypeScript did.
pub fn launch_input_problems(
    want: &Value,
    got: &Value,
    home: &Path,
    app_folder: &Path,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, input) in [("recorded", want), ("built", got)] {
        match decode_launch_input(std::slice::from_ref(input)) {
            Ok(decoded) => {
                if !decoded.within_paths(home, app_folder) {
                    problems.push(format!(
                        "the {name} launch input is outside GameLib's own paths"
                    ));
                }
            }
            Err(word) => problems.push(format!("the {name} launch input does not decode: {word}")),
        }
    }
    let (want, got) = (comparable_input(want), comparable_input(got));
    if want != got {
        problems.push(format!("launch input: recorded {want}, built {got}"));
    }
    problems
}

/// Hears each running-flag write.
pub type OnSetRunning = Box<dyn Fn(bool) + Send + Sync>;

/// What a head replay's flags say: whether the settle's first wait yields (to hold a run in flight), and whether the
/// bottle's facts cannot be read (the recorded `head-step-throws`).
#[derive(Default)]
pub struct HeadSwitches {
    pub yield_in_settle: AtomicBool,
    pub facts_unreadable: AtomicBool,
    /// The launch op never answers (97-11): the head's quit test holds a run in the op's place.
    pub hang_in_launch: AtomicBool,
    /// How many times the head reached the launch op.
    pub launch_calls: std::sync::atomic::AtomicU32,
    /// Called with each running-flag write (97 WR-04).
    pub on_set_running: Mutex<Option<OnSetRunning>>,
    /// The Steam Cloud verdict the launch op answers with (261230-vn4); `None` is no download.
    pub cloud: Mutex<Option<CloudVerdict>>,
    /// The launch op answers that the game did not start.
    pub refuse_launch: AtomicBool,
}

/// The scripted [`HeadOps`].
pub struct ReplayHeadOps {
    scripted: Arc<Scripted>,
    bridge: BridgeCtx,
    engine: Arc<EngineCtx>,
    runners: Arc<RunnerRegistry>,
    home: PathBuf,
    app_folder: PathBuf,
    pub switches: HeadSwitches,
    launched: Mutex<Vec<Value>>,
    /// The `drm_trace` each launch input carried (head-internal: it is not on the wire).
    drm_traces: Mutex<Vec<Option<PathBuf>>>,
    problems: Mutex<Vec<String>>,
    /// The script calls in order, with how many launch ops had been made by then.
    pub scripts: Mutex<Vec<(&'static str, usize)>>,
    /// The before script cannot be started.
    pub before_fails: std::sync::atomic::AtomicBool,
}

impl ReplayHeadOps {
    pub fn new(
        scripted: Arc<Scripted>,
        bridge: BridgeCtx,
        engine: Arc<EngineCtx>,
        runners: Arc<RunnerRegistry>,
        home: PathBuf,
        app_folder: PathBuf,
    ) -> ReplayHeadOps {
        ReplayHeadOps {
            scripted,
            bridge,
            engine,
            runners,
            home,
            app_folder,
            switches: HeadSwitches::default(),
            launched: Mutex::new(Vec::new()),
            drm_traces: Mutex::new(Vec::new()),
            problems: Mutex::new(Vec::new()),
            scripts: Mutex::new(Vec::new()),
            before_fails: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// The `drm_trace` of each launch input the head handed the op since the last take.
    pub fn take_drm_traces(&self) -> Vec<Option<PathBuf>> {
        std::mem::take(&mut *locked(&self.drm_traces))
    }

    /// The launch inputs the head handed the op since the last take, as built.
    pub fn take_launched(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.launched))
    }

    /// The differences the launch input check found since the last take.
    pub fn take_problems(&self) -> Vec<String> {
        std::mem::take(&mut *locked(&self.problems))
    }
}

impl HeadOps for ReplayHeadOps {
    fn before_script(&self, _app_id: &str, _bottle: &str) -> BoxFuture<bool> {
        let launches = locked(&self.launched).len();
        locked(&self.scripts).push(("before", launches));
        let works = !self.before_fails.load(Ordering::SeqCst);
        Box::pin(async move { works })
    }

    fn after_script(&self, _app_id: &str) {
        let launches = locked(&self.launched).len();
        locked(&self.scripts).push(("after", launches));
    }

    fn settle_cancel(&self, app_id: &str) -> BoxFuture<()> {
        let hold = self.switches.yield_in_settle.swap(false, Ordering::SeqCst);
        let reply = self.scripted.take(
            "steambridge_bottle_settle",
            vec![json!({ "action": "cancel", "appId": app_id })],
        );
        Box::pin(async move {
            let _ = reply;
            if hold {
                tokio::task::yield_now().await;
            }
        })
    }

    fn set_running(&self, app_id: &str, running: bool) {
        if let Some(on_set) = locked(&self.switches.on_set_running).as_ref() {
            on_set(running);
        }
        let op = if running { "set" } else { "clear" };
        let _ = self.scripted.take(
            "steamlib_bridge_running",
            vec![json!({ "appId": app_id, "op": op })],
        );
    }

    fn session_live(&self, _app_id: &str) -> bool {
        // The recorder's op was scripted: it began no session.
        false
    }

    fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
        let _ = self.scripted.take(
            "steamlib_bridge_failed",
            vec![json!({ "appId": app_id, "op": "mark" })],
        );
        Box::pin(async {})
    }

    fn resolve_launch_exe(&self, app_id: &str, offline: bool) -> BoxFuture<Option<PathBuf>> {
        let reply = self.scripted.take(
            "steambridge_resolve_launch_exe",
            vec![json!({ "appId": app_id, "offline": offline })],
        );
        Box::pin(async move {
            reply
                .ok()
                .and_then(|r| r["exe"].as_str().map(PathBuf::from))
        })
    }

    fn bottle_ready(&self, bottle: &str) -> bool {
        is_bridge_bottle_ready(&self.home, bottle)
    }

    fn file_exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn detect_launch_drm(&self, bottle: &str, exe: &Path) -> LaunchDrm {
        let found = detect_launch_drm_wrapper(&self.bridge, &bottle_dir(&self.home, bottle), exe);
        let ceg_markers = if found.drm_wrapper == Some(Wrapper::Steamstub) {
            match detect_exe_steam_drm(&self.bridge, &found.drm_exe) {
                DrmSignal::Ceg(markers) => markers,
                DrmSignal::Absent | DrmSignal::Clean => Vec::new(),
            }
        } else {
            Vec::new()
        };
        LaunchDrm {
            wrapper: found.drm_wrapper,
            exe: found.drm_exe,
            ceg_markers,
        }
    }

    fn place_shim(&self, args: PlaceArgs) -> BoxFuture<Result<Value, String>> {
        let mut wire = json!({ "appId": args.app_id, "gameExePath": args.game_exe_path });
        if let Some(bottle) = &args.bottle_name {
            wire["bottleName"] = json!(bottle);
        }
        if let Some(versions) = &args.persisted_interface_versions {
            wire["persistedInterfaceVersions"] = json!(versions);
        }
        if let Some(prints) = &args.persisted_original_fingerprints {
            wire["persistedOriginalFingerprints"] = Value::Object(
                prints
                    .iter()
                    .map(|(k, f)| (k.clone(), json!({ "size": f.size, "sha1": f.sha1 })))
                    .collect(),
            );
        }
        if let Some(root) = &args.game_install_root {
            wire["gameInstallRoot"] = json!(root);
        }
        let reply = self.scripted.take("steambridge_place_shim", vec![wire]);
        Box::pin(async move { reply })
    }

    fn launch_working_dir(&self, app_id: &str) -> Option<PathBuf> {
        resolve_launch_working_dir(&self.bridge, app_id)
    }

    fn launch_arguments(&self, app_id: &str) -> Vec<String> {
        resolve_launch_arguments(&self.bridge, app_id)
    }

    fn bottle_facts(&self, app_id: &str) -> Result<BottleFacts, String> {
        if self.switches.facts_unreadable.load(Ordering::SeqCst) {
            return Err("scripted:the-bottle-facts-could-not-be-read".to_string());
        }
        // The production fill's own rule over the case's registries.
        Ok(bottle_facts_of(
            Some(&self.engine),
            &self.runners,
            app_id,
            Vec::new(),
        ))
    }

    fn user_game_env(&self, app_id: &str) -> Result<Vec<EnvEntry>, String> {
        let path = self.home.join(format!(
            "Library/Application Support/GameLib/GamesConfig/{app_id}.json"
        ));
        let Ok(text) = std::fs::read_to_string(path) else {
            return Ok(Vec::new());
        };
        let doc: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(serde_json::from_value(doc[app_id]["enviromentOptions"].clone()).unwrap_or_default())
    }

    fn report_ceg(&self, app_id: &str) {
        let _ = self.scripted.take(
            "knownfix_report_detected",
            vec![json!({ "appId": app_id, "key": "drm", "op": "add", "detector": "ceg", "enabled": false })],
        );
    }

    fn launch(&self, parts: LaunchParts) -> BoxFuture<LaunchAnswer> {
        let built = parts.to_value();
        locked(&self.launched).push(built.clone());
        locked(&self.drm_traces).push(parts.drm_trace.clone());
        self.switches.launch_calls.fetch_add(1, Ordering::SeqCst);
        if self.switches.hang_in_launch.load(Ordering::SeqCst) {
            return Box::pin(std::future::pending());
        }
        let cloud = locked(&self.switches.cloud).unwrap_or(CloudVerdict::NOT_ASKED);
        let refuse = self.switches.refuse_launch.load(Ordering::SeqCst);
        // The recorded payload is held by the replay's own rule (the recording keeps the `false` flags the view omits), and
        // the entry is then taken with its own arguments, which answers the recorded reply.
        let reply = match self.scripted.next_args() {
            Some(want) if want.as_array().is_some_and(|a| a.len() == 1) => {
                let problems =
                    launch_input_problems(&want[0], &built, &self.home, &self.app_folder);
                locked(&self.problems).extend(problems);
                self.scripted
                    .take("steambridge_launch", vec![want[0].clone()])
            }
            _ => self.scripted.take("steambridge_launch", vec![built]),
        };
        Box::pin(async move {
            match reply {
                Ok(reply) => LaunchAnswer {
                    cloud,
                    started: !refuse && reply["started"] == json!(true),
                    generation: None,
                    helper: match reply["helper"].as_str() {
                        Some("ready") => Some("ready"),
                        Some("fallback-identity") => Some("fallback-identity"),
                        _ => None,
                    },
                },
                // A rejected op reads as a launch that did not start.
                Err(_) => LaunchAnswer {
                    cloud: CloudVerdict::NOT_ASKED,
                    started: false,
                    generation: None,
                    helper: None,
                },
            }
        })
    }
}

/// The scripted [`ConnectivityPort`]: the monitor says what the case's `offline` says, every interface is routable and every
/// lookup resolves.
pub struct ReplayConnectivity {
    pub offline: bool,
}

impl ConnectivityPort for ReplayConnectivity {
    fn status(&self) -> MonitorStatus {
        if self.offline {
            MonitorStatus::Offline
        } else {
            MonitorStatus::Online
        }
    }

    fn interfaces(&self) -> Result<Vec<IfaceInfo>, String> {
        Ok(vec![IfaceInfo {
            address: "192.168.1.20".to_string(),
            internal: false,
            family: IfaceFamily::V4,
        }])
    }

    fn lookup(&self, _host: &str) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn on_fresh_offline(&self, _reason: &str, _source: &str) -> Result<(), String> {
        Ok(())
    }

    fn hosts(&self) -> Vec<String> {
        vec!["github.com".to_string()]
    }

    fn timeout(&self) -> Duration {
        Duration::from_millis(1500)
    }

    fn info(&self, _line: &str) {}

    fn warn(&self, _line: &str) {}
}

/// The recorded calls a DRM arm makes behind the seam, which the head replay skips.
pub const DRM_SEAM_CHANNELS: [&str; 4] = [
    "engine_bottle_reconcile_marker",
    "engine_preflight_crossover",
    "steambridge_session_phase",
    "engine_bottle_prepare",
];

/// The scripted [`DrmSeam`] (97.1's arm). It takes the arguments the head hands it, hands back a launch that did not start,
/// and performs the arm's recorded effects in its place: the recorded calls the arm made behind the seam
/// ([`DRM_SEAM_CHANNELS`]) are taken out of the recording without being held to, and the recorded frames and toasts are sent.
/// What this replay therefore does not hold is 97.1's.
pub struct ReplayDrmSeam {
    scripted: Arc<Scripted>,
    emits: Vec<Value>,
    notifies: Vec<Value>,
    seen: Mutex<Vec<Value>>,
}

impl ReplayDrmSeam {
    pub fn new(scripted: Arc<Scripted>, emits: Vec<Value>, notifies: Vec<Value>) -> ReplayDrmSeam {
        ReplayDrmSeam {
            scripted,
            emits,
            notifies,
            seen: Mutex::new(Vec::new()),
        }
    }

    /// The setups the head handed the seam, in `drmLaunchSetup`'s input shape.
    pub fn take_seen(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.seen))
    }
}

impl DrmSeam for ReplayDrmSeam {
    fn prepare(&self, args: DrmSetupArgs) -> BoxFuture<DrmPrepared> {
        let text = |p: &Path| json!(p.to_string_lossy());
        locked(&self.seen).push(json!({
            "appId": args.app_id,
            "appFolder": text(&args.app_folder),
            "bottleName": args.bottle_name,
            "exePath": text(&args.exe_path),
            "installRoot": text(&args.install_root),
            "installdir": args.installdir,
            "drmWrapper": args.drm_wrapper.map_or("none", Wrapper::as_str),
            "cegMarkers": args.ceg_markers,
            "drmExe": text(&args.drm_exe),
        }));
        for channel in DRM_SEAM_CHANNELS {
            self.scripted.take_internal(channel);
        }
        for frame in &self.emits {
            let channel = frame["channel"].as_str().unwrap_or_default();
            let payload = match frame["args"].as_array() {
                Some(list) if list.len() == 1 => list[0].clone(),
                _ => frame["args"].clone(),
            };
            Frontend::emit(&*self.scripted, channel, payload);
        }
        for toast in &self.notifies {
            self.scripted.record_notify(
                toast["title"].as_str().unwrap_or_default(),
                toast["body"].as_str().unwrap_or_default(),
            );
        }
        Box::pin(async { DrmPrepared::NotStarted })
    }
}

/// The scripted [`OverlaySeam`] (97.2's arm) of the cases that had the overlay off (every case but the `overlay-on-*` ones, which
/// run the production seam over [`HeadOverlaySteps`] and [`HeadOverlayState`]), so it answers the settings unchanged
/// and no overlay. The one recorded call the TypeScript's overlay preparation made, the end of the old wineserver of the
/// bottle (`steambridge_bottle_stop`, only when the run's engine is CrossOver), is held to the arguments the head's
/// request implies.
pub struct ReplayOverlaySeam {
    scripted: Arc<Scripted>,
}

impl ReplayOverlaySeam {
    pub fn new(scripted: Arc<Scripted>) -> ReplayOverlaySeam {
        ReplayOverlaySeam { scripted }
    }
}

impl OverlaySeam for ReplayOverlaySeam {
    fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay> {
        if self.scripted.next_channel().as_deref() == Some("steambridge_bottle_stop") {
            let facts = request.facts.clone().unwrap_or_default();
            let _ = self.scripted.take(
                "steambridge_bottle_stop",
                vec![json!({
                    "mode": "end-with",
                    "bottleName": request.settings.wine_crossover_bottle,
                    "timeoutMs": 15000,
                    "appId": request.app_id,
                    "facts": {
                        "protectedNames": facts.protected_names,
                        "drmRunnerBinDir": facts.drm_runner_bin_dir,
                        "registeredWineserverBin": facts.registered_wineserver_bin,
                        "hintWineBins": facts.hint_wine_bins,
                    },
                })],
            );
        }
        Box::pin(async move {
            TcpOverlay {
                settings: request.settings,
                overlay: None,
            }
        })
    }

    fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged> {
        Box::pin(async move {
            OverlayMerged {
                settings: request.settings,
                injected: false,
                wine_log: None,
                shim_lines: Vec::new(),
            }
        })
    }

    fn prepare_drm_tokens(&self, _request: DrmOverlayRequest) -> BoxFuture<Vec<String>> {
        Box::pin(async { Vec::new() })
    }
}

// ---------------------------------------------------------------------------------------------
// 97.2-05: the overlay's ports in a head replay
// ---------------------------------------------------------------------------------------------

/// The channels the overlay's preparation makes of the engine and the bottle, as a head recording holds them.
pub const OVERLAY_CX_RESOLVE: &str = "engine_cx_resolve_bin_dir";
pub const OVERLAY_BOTTLE_STOP: &str = "steambridge_bottle_stop";
pub const OVERLAY_PUBLISH_NOTICE: &str = "engine_state_publish_overlay_notice";

/// [`OverlaySteps`] for a head replay of an `overlay-on-*` case: the CrossOver locator, the wineserver end and the push are
/// the recording's `rust` entries (taken in order through [`Scripted`], so the order against the head's own calls is held),
/// and the three reads the TypeScript made locally run as production does, over the case's fake HOME: the stored overlay choice
/// and the known fix through their readers, the bridge settings through the head's own composition over the registry.
pub struct HeadOverlaySteps {
    scripted: Arc<Scripted>,
    engine: Arc<EngineCtx>,
    known_fix: gamelib_knownfix::ctx::KnownFixCtx,
    settings: Arc<dyn SettingsSource>,
    runners: Arc<RunnerRegistry>,
}

impl HeadOverlaySteps {
    pub fn new(
        scripted: Arc<Scripted>,
        engine: Arc<EngineCtx>,
        known_fix: gamelib_knownfix::ctx::KnownFixCtx,
        settings: Arc<dyn SettingsSource>,
        runners: Arc<RunnerRegistry>,
    ) -> HeadOverlaySteps {
        HeadOverlaySteps {
            scripted,
            engine,
            known_fix,
            settings,
            runners,
        }
    }
}

impl OverlaySteps for HeadOverlaySteps {
    fn stored_override(&self, app_id: &str) -> Result<Option<Value>, &'static str> {
        Ok(
            gamelib_engine::config::read_stored_game_config(&self.engine, app_id)
                .and_then(|entry| entry.get("steamOverlayOverride").cloned()),
        )
    }

    fn known_fix_overlay_off(&self, app_id: &str) -> Result<bool, &'static str> {
        Ok(gamelib_knownfix::reader::read_known_fixes(
            &self.known_fix,
            app_id,
            gamelib_knownfix::types::Runner::Steam,
        )
        .is_some_and(|fixes| fixes.steam_game_overlay == Some(json!("off"))))
    }

    fn crossover_bin_dir(&self) -> BoxFuture<Option<String>> {
        let answer = self
            .scripted
            .take(OVERLAY_CX_RESOLVE, vec![json!({ "hintWineBins": [] })])
            .ok()
            .and_then(|reply| reply.as_str().map(str::to_string));
        Box::pin(async move { answer })
    }

    fn bridge_bottle_settings(&self, app_id: &str) -> Result<GameSettingsView, &'static str> {
        bridge_bottle_settings(&*self.settings, &self.runners, app_id)
    }

    fn end_session_with(
        &self,
        app_id: String,
        bottle: Option<String>,
        facts: Option<BottleFacts>,
        runner_bin_dir: Option<PathBuf>,
        timeout_ms: u64,
    ) -> BoxFuture<()> {
        let facts = facts.unwrap_or_default();
        let mut request = Map::new();
        request.insert("mode".into(), json!("end-with"));
        if let Some(bottle) = bottle {
            request.insert("bottleName".into(), json!(bottle));
        }
        if let Some(dir) = runner_bin_dir {
            request.insert("runnerBinDir".into(), json!(dir.to_string_lossy()));
        }
        request.insert("timeoutMs".into(), json!(timeout_ms));
        request.insert("appId".into(), json!(app_id));
        request.insert(
            "facts".into(),
            json!({
                "protectedNames": facts.protected_names,
                "drmRunnerBinDir": facts.drm_runner_bin_dir,
                "registeredWineserverBin": facts.registered_wineserver_bin,
                "hintWineBins": facts.hint_wine_bins,
            }),
        );
        let _ = self
            .scripted
            .take(OVERLAY_BOTTLE_STOP, vec![Value::Object(request)]);
        Box::pin(async {})
    }
}

/// [`OverlayStatePort`] for a head replay: each push is the recording's next `rust` entry, answered with its reply (a
/// boolean, or a rejection the engine refused the push with).
pub struct HeadOverlayState {
    scripted: Arc<Scripted>,
}

impl HeadOverlayState {
    pub fn new(scripted: Arc<Scripted>) -> HeadOverlayState {
        HeadOverlayState { scripted }
    }
}

impl OverlayStatePort for HeadOverlayState {
    fn publish_overlay_notice(
        &self,
        app_id: String,
        step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        let answer = self
            .scripted
            .take(
                OVERLAY_PUBLISH_NOTICE,
                vec![json!({ "runner": "steam", "appName": app_id, "step": step.as_str() })],
            )
            .map_err(|_| PushRefused)
            .map(|reply| reply.as_bool().unwrap_or(false));
        Box::pin(async move { answer })
    }

    fn publish_overlay_exit_notice(&self, _app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        Box::pin(async { Err(PushRefused) })
    }
}

/// Whether the case is one of the overlay-on recordings (97.2-05): the overlay's TCP preparation runs for real, through the
/// production seam, instead of the seam that answers "no overlay".
///
/// The `drm_launch` family is held to the production seam in every case (97.2-06): each seeds the user's `off`, so the TypeScript
/// logged `overlay=off source=user` and the Rust's DRM route logs it the same way.
pub fn is_overlay_case(case: &crate::common::Case) -> bool {
    case.id.contains("--overlay-on-") || case.id.starts_with("drm_launch--")
}

/// What the production overlay seam is built over in a head replay: the head's own ports and registry.
pub struct OverlayRigParts {
    pub engine: Arc<gamelib_engine::ctx::EngineCtx>,
    pub settings: Arc<dyn SettingsSource>,
    pub runners: Arc<RunnerRegistry>,
    pub notices: Arc<ReplayNoticePorts>,
    pub known_fix: gamelib_knownfix::ctx::KnownFixCtx,
}

/// The production overlay seam over a head replay's ports, and the recorder its tool runs are held through.
pub fn overlay_seam(
    case: &crate::common::Case,
    step: &crate::common::Step,
    home: &crate::common::FakeHome,
    scripted: &Arc<Scripted>,
    app_folder: &Path,
    parts: OverlayRigParts,
) -> (
    Arc<dyn OverlaySeam>,
    Option<Arc<crate::common::overlay_steps::Recorder>>,
) {
    if !is_overlay_case(case) {
        return (Arc::new(ReplayOverlaySeam::new(scripted.clone())), None);
    }
    let OverlayRigParts {
        engine,
        settings,
        runners,
        notices,
        known_fix,
    } = parts;
    let recorder = crate::common::overlay_steps::Recorder::new();
    // The recorded tool runs of the clone core, each as the `tool` call whose reply the scripted tool port answers.
    let recorded: Vec<Value> = step.result()["overlayTools"]
        .as_array()
        .map(|runs| {
            runs.iter()
                .map(|run| json!({ "kind": "tool", "reply": run["reply"] }))
                .collect()
        })
        .unwrap_or_default();
    let tools = crate::common::overlay_steps::ScriptedTools::new(recorder.clone(), &recorded, home);
    let at = |rel: &str| home.path().join(rel);
    let seam = gamelib_steambridge::overlay::seam::ProdOverlaySeam::new(
        gamelib_steambridge::overlay::seam::ProdOverlaySeamParts {
            context: gamelib_steambridge::overlay::prepare::OverlayContext {
                platform: "darwin".to_string(),
                app_folder: app_folder.to_path_buf(),
                user_home: home.path().to_path_buf(),
                shim: at("gamelib-built/overlay_shim.dylib"),
                input_dylib: at("gamelib-built/overlay_input.dylib"),
                probe_dylib: at("gamelib-built/overlay_input_probe.dylib"),
                // A recording that armed one of the overlay's process variables (the dev probe) carries it in its seed config.
                env: {
                    let env = case.seed_config().map(|config| &config["overlayEnv"]);
                    let word = |key: &str| env.and_then(|e| e[key].as_str()).map(str::to_string);
                    gamelib_steambridge::overlay::prepare::OverlayEnv {
                        input_fix: word("inputFix"),
                        input_probe: word("probe"),
                        release_experiment: word("experiment"),
                    }
                },
            },
            steps: Arc::new(HeadOverlaySteps::new(
                scripted.clone(),
                engine,
                known_fix,
                settings.clone(),
                runners.clone(),
            )),
            state: Arc::new(HeadOverlayState::new(scripted.clone())),
            notices,
            settings,
            runners,
            tools,
            flights: Arc::new(gamelib_steambridge::clone::flights::RunnerFlights::new()),
            shutdown: Shutdown::new(),
            clock_ms: Arc::new(|| crate::common::BASE_MS),
            partial_suffix: None,
        },
    );
    (Arc::new(seam), Some(recorder))
}

/// CrossOver's wine, as the recorded cases that hold none of it (a launch refused before the engine) were run on.
pub fn crossover_wine_fixture() -> Value {
    json!({
        "bin": "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine",
        "name": "CrossOver (bridge bottle runtime)",
        "type": "crossover",
        "wineserver": "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver",
    })
}
