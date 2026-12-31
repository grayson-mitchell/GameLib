//! The head's effect ports (97-07 to 97-10).
//!
//! A port is what the head reaches the world through: a wine command, a winetricks install, a known-fix op, a PE scan, a
//! frame for the renderer. The head's decisions sit in plain functions over a port, so a golden replay answers each call
//! from a recording and a production fill reaches the real crate (D-13: built dark, nothing calls it live until 97.3).
//!
//! Every method takes owned arguments and answers a [`BoxFuture`] (`gamelib_core::process`), so a port is usable as a
//! trait object and a production fill can hand the work to the wine core without borrowing across an await. A port
//! never fails the launch: an `Err` is a fixed word (never a path, T-28-04) that the head's caller logs and goes on from.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_engine::offline::MarkerKind;
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use serde_json::{Map, Value};

use super::connectivity::{IfaceInfo, MonitorStatus};
use super::input::LaunchParts;
use super::settings::RunnerEntry;
use crate::bottle::BottleFacts;
use crate::drm_stamp::Wrapper;
use crate::helper::cloud_sync::CloudVerdict;
use crate::place::PlaceArgs;
use crate::session::launch::LaunchAnswer;

/// What one wine command answered: the exit code (`None` when the command did not run, or a signal ended it) and the
/// stderr it wrote, capped by the wine crate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WineRun {
    pub code: Option<i32>,
    pub stderr: String,
}

/// The known-fix applier's effects (`bridgeKnownFixes.ts`, `bottleDllOverrides.ts`, `gameMakerRunner.ts`).
///
/// Every `settings` argument is the TypeScript-shaped settings object (`wineVersion`, `wineCrossoverBottle`,
/// `enviromentOptions`, and `winePrefix` where the caller sets one), which [`super::known_fixes::settings_value`] builds
/// from the view the head holds.
pub trait KnownFixPorts: Send + Sync {
    /// `commandRunner.runWineCommand` for one bridge-bottle step: `commandParts` run in the bottle `settings` name, the
    /// `run` verb, the prefix check skipped (a non-CrossOver fallback can never verify the global prefix), and `wait`
    /// as given. Production is gamelib-wine's `run_wine_command`, a `SpawnClass::Helper` spawn. `Err` is the wine
    /// core's own fixed word (the TypeScript's `runWineCommand` threw).
    fn run_wine(
        &self,
        settings: Value,
        command_parts: Vec<String>,
        wait: bool,
    ) -> BoxFuture<Result<WineRun, String>>;

    /// One wine `reg add` in the bottle `settings` name, bounded at 15 s and answered when `reg.exe` exits, not when the
    /// wine session it started does. A command that ran out of time answers no code, like one that did not run.
    fn reg_add(
        &self,
        settings: Value,
        command_parts: Vec<String>,
    ) -> BoxFuture<Result<WineRun, String>>;

    /// `winetricksInstallVerbs` (the `wine_winetricks_install` channel): one outcome word per verb, one after another,
    /// in the bottle `settings` name (its `winePrefix` is the bottle's own directory). `Err` is a rejected call.
    fn winetricks_install(
        &self,
        settings: Value,
        app_id: String,
        verbs: Vec<String>,
    ) -> BoxFuture<Result<Vec<String>, String>>;

    /// `applyRegistryFixes` (the `knownfix_apply_registry` channel): the app's Steam tier-2 profile `registry` then
    /// `dllOverrides` into the bottle at `bottle_dir` (`None` when the settings name no bottle). Rust reads the profile
    /// itself, bundled and local only. `Err` is a rejected call (the wine core is not installed yet).
    fn apply_registry(
        &self,
        app_id: String,
        label: String,
        settings: Value,
        bottle_dir: Option<PathBuf>,
    ) -> BoxFuture<Result<(), String>>;

    /// `resolveKnownFixOverlayEnv` (the `knownfix_resolve_overlay_env` channel): the GStreamer overlay env of the
    /// app's tier-2 profile against `base_values`. The reply is handed back as the value it is, so the caller holds the
    /// shape check (a reply that is not a map of strings is ignored with a warning).
    fn resolve_overlay_env(
        &self,
        app_id: String,
        label: String,
        wine_type: Option<String>,
        base_values: BTreeMap<String, String>,
    ) -> BoxFuture<Result<Value, String>>;

    /// `scan_pe_imported_dlls`: the imported DLL names of the PE at `exe`, as the scan answers them
    /// (`{ names, readError }`). `Err` is a failed scan.
    fn pe_imported_dlls(&self, exe: PathBuf) -> BoxFuture<Result<Value, String>>;

    /// `sendGameStatusUpdate`: the `gameStatusUpdate` frame, to the renderer and the in-process bus.
    fn send_status(&self, payload: Value);

    /// `process.env[key]`, for the overlay base values only (T-88-33: never the whole environment).
    fn process_env(&self, key: &str) -> Option<String>;
}

/// What the fresh connectivity check reaches the world through (`connectivityNow.ts`, 97-08): the monitor's last word,
/// the machine's interfaces, one DNS lookup, the monitor's recheck hook and the log. [`super::connectivity::check_now`]
/// holds the rules and the bound; this port only answers.
pub trait ConnectivityPort: Send + Sync {
    /// The online monitor's last word (`getConnectivityStatus`).
    fn status(&self) -> MonitorStatus;

    /// The machine's network interfaces (`os.networkInterfaces`). `Err` is a failed read, which the check answers as
    /// "not offline" (fail open).
    fn interfaces(&self) -> Result<Vec<IfaceInfo>, String>;

    /// One DNS lookup of `host`: `Ok` when it resolved, `Err` the failure's code or text. The check bounds the wait, so
    /// a lookup that never answers is abandoned, not cancelled (an abandoned lookup ends when the OS resolver gives up).
    fn lookup(&self, host: &str) -> BoxFuture<Result<(), String>>;

    /// The fresh-offline hook (`recheckConnectivity(reason, source)`), called only when the monitor said online. `Err` is
    /// a hook that failed; the check logs it and keeps its answer.
    fn on_fresh_offline(&self, reason: &str, source: &str) -> Result<(), String>;

    /// The hosts to probe, in order.
    fn hosts(&self) -> Vec<String>;

    /// How long the lookups may take before the check calls the answer unknown.
    fn timeout(&self) -> Duration;

    /// One info line of the log.
    fn info(&self, line: &str);

    /// One warning line of the log.
    fn warn(&self, line: &str);
}

/// How a dialog's display ack settled (`displayAck.ts`): the renderer confirmed the dialog was shown, or the table's
/// timer ran out first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckResult {
    /// The renderer echoed the ack id back after `elapsed_ms`.
    Confirmed { elapsed_ms: u64 },
    /// Nothing came back within `timeout_ms`.
    Unconfirmed { timeout_ms: u64 },
}

/// What only the shell owns of the notices' world: the OS toast, the main window, the display-ack table, the DRM notice
/// latch, the library's titles and the notice counter. [`super::prod::ProdNoticePorts`] adds the catalogue, the frames
/// and the log around it; 97-10 fills this from the app's own services.
pub trait NoticeHost: Send + Sync {
    /// Hands the toast `title` and `body` to the OS notification service. Best effort: a failure is the host's to log
    /// (the TypeScript's `notify()` logged `was not delivered`), and never reaches the launch.
    fn toast(&self, title: &str, body: &str);

    /// `appState.raiseMainWindow()`: brings GameLib up before a dialog that usually lands while a game is in front.
    fn raise_main_window(&self);

    /// `appState.raiseMainWindowForInAppDialog()`: re-shows a window GameLib itself hid for a game launch.
    fn raise_for_in_app_dialog(&self);

    /// `displayAcks.newId()`.
    fn new_ack_id(&self) -> String;

    /// `displayAcks.track(ackId, settle)`: `on_settle` runs once, when the renderer confirms or the timer runs out.
    fn track_ack(&self, ack_id: &str, on_settle: Box<dyn FnOnce(AckResult) + Send>);

    /// `steamLaunchRuntime.drmNotice.claim(key)`: `true` the first time `key` is claimed this session.
    fn claim_drm_notice(&self, key: &str) -> bool;

    /// The library's title of `app_id`; empty when the library does not hold it.
    fn library_title(&self, app_id: &str) -> String;

    /// `steampoll_next_notice_seq`: the Rust counter's next value, as the op answers it. `Err` is its refusal word.
    fn next_notice_seq(&self) -> Result<Value, String>;
}

/// The notices the head sends (`bridgeLaunchNotices.ts`, `gameEngineDialogs.ts`, `bridgeDirectLaunchOutcome.ts`, 97-08).
///
/// A notice is copy a player reads, so the functions in [`super::notices`] build the text and the order of the side
/// effects, and this port is only what reaches the world: the catalogue, the log, the OS toast. Every method answers
/// at once and never fails a launch; the production fill is [`super::prod::ProdNoticePorts`].
pub trait NoticePorts: Send + Sync {
    /// The catalogue copy `key` as plain text, in the profile's language, with `default` (the inline English) when no
    /// catalogue holds it. `params` are placed verbatim (`interpolation: { escapeValue: false }`): every head notice
    /// is an OS toast, a `MESSAGE` frame or a log line, none of which decodes entities (quick 261204-bjt).
    fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String;

    /// One info line of the bridge's log.
    fn info(&self, line: &str);

    /// One warning line of the bridge's log.
    fn warn(&self, line: &str);

    /// The OS toast (`notify`), and the `notify(): "<title>" handed to ...` line it logs.
    fn notify(&self, title: &str, body: &str);

    /// `appState.raiseMainWindow()` (see [`NoticeHost::raise_main_window`]).
    fn raise_main_window(&self);

    /// `displayAcks.newId()`.
    fn new_ack_id(&self) -> String;

    /// `displayAcks.track(ackId, ...)`: when the ack settles the port logs
    /// [`super::notices::ack_line`]`(line_prefix, result)`, at info. A pending ack logs nothing.
    fn track_ack(&self, ack_id: &str, line_prefix: &str);

    /// `showDialogBoxModalAuto` for a `MESSAGE` dialog: re-shows a hidden window, then sends the `showDialog` frame
    /// `[title, message, "MESSAGE", null, ack_id]`. Answers whether the frame was handed to the transport (it is not
    /// proof of display, which is what the ack is for).
    fn show_dialog(&self, title: &str, message: &str, ack_id: &str) -> bool;

    /// The DRM notice latch (`drmNotice.claim`): `true` the first time `key` is claimed this session.
    fn claim_drm_notice(&self, key: &str) -> bool;

    /// A frame to the renderer on `channel`, carrying the one object `payload` (`sendFrontendMessage`).
    fn send_frame(&self, channel: &str, payload: Value);

    /// `sendGameStatusUpdate`: the `gameStatusUpdate` frame, to the renderer and the in-process bus.
    fn send_status(&self, payload: Value);

    /// The library's title of `app_id`; empty when the library does not hold it.
    fn library_title(&self, app_id: &str) -> String;

    /// `steampoll_next_notice_seq`, as the op answers it (`Err` is its refusal word).
    fn next_notice_seq(&self) -> Result<Value, String>;

    /// The highest notice seq handed out this boot (`steamInstallRuntime.noticeSeq.last`), for the fallback.
    fn notice_seq_last(&self) -> f64;

    /// Records the highest notice seq handed out this boot.
    fn set_notice_seq_last(&self, last: f64);
}

/// What the offline refusal reads off the disk about a bottle and the pins (`readBottleEngineMarkerKind`,
/// `isPinnedEngineInstalled(ENGINE_PINS.current)` and `restoreNeedsAbsentPin`, the twin's pure reads, 97-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinFacts {
    /// The bottle's engine marker kind; `None` for an absent or unreadable marker.
    pub marker_kind: Option<MarkerKind>,
    /// The current pin's id (`ENGINE_PINS.current.id`), named in the refusal's log line.
    pub current_pin_id: String,
    /// Whether the current pin's wine and DXVK are on disk and carry the pin's sha256.
    pub current_pin_installed: bool,
    /// Whether returning the bottle to CrossOver would have to download a pin that is absent.
    pub restore_needs_absent_pin: bool,
}

/// How a first-need built-in engine download ended (`ensureBuiltInEngineForInstall`, 97-09). The engine itself is not
/// carried: the head only needs to know it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnsureOutcome {
    /// The pinned engine is installed and verified.
    Ready,
    /// A cancel or a quit ended the download (59-REVIEW WR-01): not a failure, and the head says nothing.
    Aborted,
    /// The download failed. `reason` is the engine's own word (`download-failed`, ...) and `error` its text.
    /// `close_status` is `true` when the engine never sent its closing `done` status (the request never reached it), so
    /// the head sends it (`clearStatus` of the TypeScript wrapper).
    Failed {
        reason: String,
        error: String,
        close_status: bool,
    },
}

/// The engine services a Steam launch reaches (97-09): the decision, the built-in engine download, the bottle switch, the
/// recorded decision and the selection registry, plus the facts only the Steam side knows.
///
/// The engine ops (`decide_launch`, `prepare_bottle`, `record_decision`, `is_crossover_missing`) take and answer the
/// op's own wire value, exactly as `rustInvoke` carried it: the production fill dispatches the `gamelib-engine` op in
/// process, a replay holds the same arguments to its recording, and the head narrows the reply itself
/// (`launchDecisionFrom`). A rejected call is an `Err` of the op's fixed word, never a path (T-28-04).
pub trait EnginePorts: Send + Sync {
    /// `readSteamEngineOverride`: the title's stored override, unvalidated (`Value::Null` when it has none).
    fn stored_override(&self, app_id: &str) -> Value;

    /// `steamWineBinHints`: the wine binaries the bottled Steam config persisted, which the CrossOver lookup starts from.
    fn wine_bin_hints(&self) -> Vec<String>;

    /// `guardedMonitorPhase`: the live launch phase of `app_id` (`starting` or `running`), else `None`. A reading Rust
    /// could not answer is `running`, never `None`: the switch refuses and spares a kill (96.2 WR-02, fail closed).
    fn monitor_phase(&self, app_id: &str) -> BoxFuture<Option<String>>;

    /// `isCrossoverMissing` (`engine_is_crossover_missing`): `Ok(true)` when CrossOver is not installed. `Err` is a
    /// rejected lookup, which is "unknown" and never refuses (G25).
    fn is_crossover_missing(&self, hint_wine_bins: Vec<String>) -> BoxFuture<Result<bool, String>>;

    /// The twin's pure reads of a bottle's marker and the pins (see [`PinFacts`]).
    fn pin_facts(&self, bottle: &str) -> PinFacts;

    /// `decideLaunchEngine` (`engine_decide_launch`): the launch decision for `request`
    /// (`{ key, bottleName, override?, monitorPhase, hintWineBins }`).
    fn decide_launch(&self, request: Value) -> BoxFuture<Result<Value, String>>;

    /// `ensureBuiltInEngineForInstall` (`engine_fallback_ensure`): makes the pinned engine `pin_id` available for
    /// `app_id`. The engine sends the `engine-download` progress statuses itself.
    fn ensure_pinned_engine(&self, pin_id: &str, app_id: &str) -> BoxFuture<EnsureOutcome>;

    /// Whether `path` exists (the selection check's `existsSync`).
    fn path_exists(&self, path: &str) -> bool;

    /// The registry write of `setSteamEngineSelection` (the TypeScript's write-through view): the selection a launch is
    /// about to use, so [`SettingsSource::engine_selection`] sees it. The head has already checked it
    /// ([`super::engine::validate_selection`]) and logged `Engine: <key> uses <label>`, so the fill logs nothing.
    fn register_selection(&self, app_id: &str, selection: &EngineSelection);

    /// `prepareBottleForEngine` (`engine_bottle_prepare`): makes the bottle's engine the requested one. The reply is
    /// `{ ok: true, changed }` or `{ ok: false, reason, detail }`.
    fn prepare_bottle(&self, request: Value) -> BoxFuture<Result<Value, String>>;

    /// The pin a restore to CrossOver needs: the bottle marker's pin id, else the current pin's.
    fn restore_pin_id(&self, bottle: &str) -> String;

    /// `recordLaunchDecision` (`engine_state_record_decision`): what the launch used, cached and pushed to the page.
    fn record_decision(&self, request: Value) -> BoxFuture<Result<Value, String>>;

    /// `steamEngineStateFacts`: the title's engine-state facts, as the `facts` value of the record call.
    fn state_facts(&self, app_id: &str) -> Value;

    /// `dropEngineSelection` (`engine_selection_clear`): the registry's selection for `app_id`, gone.
    fn clear_selection(&self, app_id: &str) -> BoxFuture<Result<(), String>>;

    /// `reconcileBottleEngineMarker` (`engine_bottle_reconcile_marker`, 97.1-10): persists the bottle's engine marker before
    /// CrossOver's demo-status probe adds a timestamp to `cxbottle.conf`, so a Staging bottle is never read as CrossOver.
    /// Only the DRM arm's preflight calls it. The reply (`crossover`, `pinned` or null) is not read.
    fn reconcile_marker(&self, bottle: &str) -> BoxFuture<Result<Value, String>>;

    /// Keeps the game page's CrossOver probe out of `bottle` for as long as the answer is held, ending one in flight
    /// (97.3 gate G1, `state::engine_state::hold_page_probes`). The head holds it for the whole of a launch's body.
    fn hold_page_probes(&self, bottle: &str) -> BoxFuture<Box<dyn std::any::Any + Send>>;

    /// `preflightCrossover` (`engine_preflight_crossover`, 97.1-10): CrossOver's health for `request`
    /// (`{ bottleName, hintWineBins }`). The reply is `{ kind: 'healthy' | 'expired' | 'broken' | 'missing', .. }`. Only the DRM
    /// arm's preflight calls it (the TCP arm's decision carries its own).
    fn preflight_crossover(&self, request: Value) -> BoxFuture<Result<Value, String>>;
}

/// What the bridge bottle settings are composed from (`getBridgeBottleSettings`, 97-09).
///
/// Every answer is the TypeScript-shaped value the settings were built from, so the composition in
/// [`super::settings::bridge_bottle_settings`] is plain data and a replay can hold it to the recording.
pub trait SettingsSource: Send + Sync {
    /// `config.getSettings()`: the global game settings, as the TypeScript `GameSettings` object.
    fn global_settings(&self) -> Value;

    /// `steamBottle.resolveCrossoverWine(label)`: CrossOver's wine installation under `label`
    /// (`{ bin, name, type: 'crossover', wineserver }`), or `None` when CrossOver's `wine` is not on disk.
    fn crossover_wine(&self, label: &str) -> Option<Value>;

    /// The non-CrossOver engine the registry holds for `app_id` (`engineSelectionView.get` and `isNonCrossover`).
    fn engine_selection(&self, app_id: &str) -> Option<NonCrossoverEngine>;

    /// Whether the registry holds a selection of any kind for `app_id`, CrossOver included: a title running on CrossOver is
    /// live for Wine tools and has no [`Self::engine_selection`] (97.3 review WR-64). The default is for a source that
    /// holds only non-CrossOver selections.
    fn has_selection(&self, app_id: &str) -> bool {
        self.engine_selection(app_id).is_some()
    }

    /// `buildFallbackGameSettings`: `base` run on `engine` in the bottle `bottle` (its prefix is the bottle's directory,
    /// DXVK is the switch's, and the engine's own environment is appended).
    fn fallback_settings(&self, bottle: &str, engine: &NonCrossoverEngine, base: &Value) -> Value;
}

// ---------------------------------------------------------------------------------------------
// The launch head's own ports (97-10)
// ---------------------------------------------------------------------------------------------

/// What the launch's DRM read found (`detectLaunchDrmWrapper` and `readLaunchExeCegMarkers`): the wrapper of the exe that
/// carries it, that exe, and the CEG markers read off it (empty for an exe that did not read, did not parse or has none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchDrm {
    /// `None` is "nothing was read".
    pub wrapper: Option<Wrapper>,
    /// The exe the wrapper was found on (the launch exe, or an Unreal title's Shipping exe).
    pub exe: PathBuf,
    /// The CEG markers; read only for a SteamStub exe.
    pub ceg_markers: Vec<String>,
}

/// What the launch head reaches the world through, apart from the engine, the notices and the known fixes (97-10): the
/// session's state, the launch exe, the shim placement, the DRM read, the bottle's facts, the game's own env and the launch
/// op itself.
///
/// Every method that waits answers a [`BoxFuture`] of owned data; a method that only reads the disk answers at once. A port
/// never panics and never carries a path in a failure (T-28-04): an `Err` is a fixed word.
pub trait HeadOps: Send + Sync {
    /// Cancels `app_id`'s pending exit settle and waits for a running one (`bottleSettles.cancel`): the previous run's settle
    /// must finish, or never fire, before this launch starts a session in the bottle.
    fn settle_cancel(&self, app_id: &str) -> BoxFuture<()>;

    /// Sets or clears the bridge-running flag of `app_id` (the owner's bridge-session set).
    fn set_running(&self, app_id: &str, running: bool);

    /// Whether a live bridged session of `app_id` stands now: what the running flag is settled to when a run ends
    /// (`syncBridgeRunning`).
    fn session_live(&self, app_id: &str) -> bool;

    /// Marks `app_id`'s bridge failed for this session (`markBridgeFailedThisSession`).
    fn mark_failed(&self, app_id: &str) -> BoxFuture<()>;

    /// `steambridge_resolve_launch_exe`: the game's Windows launch exe, `None` when it cannot be resolved (a rejected
    /// call included, which the TypeScript narrowed the same way).
    fn resolve_launch_exe(&self, app_id: &str, offline: bool) -> BoxFuture<Option<PathBuf>>;

    /// `isBridgeBottleReady`: whether `bottle` is provisioned.
    fn bottle_ready(&self, bottle: &str) -> bool;

    /// `existsSync`.
    fn file_exists(&self, path: &Path) -> bool;

    /// `detectLaunchDrmWrapper` and, for a SteamStub exe, `readLaunchExeCegMarkers`: read-only stamps of the exe (the DRM
    /// boundary), never a write to it.
    fn detect_launch_drm(&self, bottle: &str, exe: &Path) -> LaunchDrm;

    /// `steambridge_place_shim`: the placement's wire answer (`PlaceResult::to_json`), or an `Err` word for a rejected call.
    /// The head narrows the reply itself (`parsePlaceShimReply`).
    fn place_shim(&self, args: PlaceArgs) -> BoxFuture<Result<Value, String>>;

    /// `resolveBridgeLaunchWorkingDir`: the directory the game starts in, from the stored launch target.
    fn launch_working_dir(&self, app_id: &str) -> Option<PathBuf>;

    /// The arguments Steam starts the game's exe with, from the stored launch target.
    fn launch_arguments(&self, _app_id: &str) -> Vec<String> {
        Vec::new()
    }

    /// `bridgeBottleFacts`: the 96.1 facts of the app's bottle. `Err` is a read that failed (a head step that throws).
    fn bottle_facts(&self, app_id: &str) -> Result<BottleFacts, String>;

    /// The game's own per-game env (`readUserGameEnv`). `Err` is a read that failed, which the head logs and goes on from.
    fn user_game_env(&self, app_id: &str) -> Result<Vec<EnvEntry>, String>;

    /// The known-fix report for a detected CEG title (`reportDetectedFix`), fire and forget.
    fn report_ceg(&self, app_id: &str);

    /// Runs the game's before script (quick 261229-txd), `bottle` being the one it runs in. `false` ends the launch.
    fn before_script(&self, _app_id: &str, _bottle: &str) -> BoxFuture<bool> {
        Box::pin(async { true })
    }

    /// The launch did not start after its before script ran: its after script is due.
    fn after_script(&self, _app_id: &str) {}

    /// The launch op (`steambridge_launch`): builds the strictly decoded input from `parts` and runs it in process. A refused
    /// input or a refused launch answers `started: false`.
    fn launch(&self, parts: LaunchParts) -> BoxFuture<LaunchAnswer>;
}

/// What the DRM arm hands the seam: the input of the TypeScript's `drmLaunchSetup` (97.1 implements the arm behind it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmSetupArgs {
    pub app_id: String,
    /// GameLib's app folder.
    pub app_folder: PathBuf,
    /// The title's own bridge bottle.
    pub bottle_name: String,
    pub exe_path: PathBuf,
    /// The game's install root (the arm refuses before the seam when it did not resolve).
    pub install_root: PathBuf,
    /// The install root's folder name.
    pub installdir: String,
    /// The wrapper the DRM read found (`steamstub` for this arm).
    pub drm_wrapper: Option<Wrapper>,
    pub ceg_markers: Vec<String>,
    /// The exe that carries `.bind`.
    pub drm_exe: PathBuf,
    /// The Play's own connectivity reading (G25), which the seam's offline pre-check reads (`drmOfflinePrecheck`).
    pub offline: bool,
}

/// What a DRM launch needs once the seam has made it ready: everything the fire step builds the launch op's input from
/// that only the setup knows (`DrmLaunchReady` and `launchDrmModeGame`'s own results).
///
/// It derives no `Debug` (T-28-04): it holds paths.
#[derive(Clone)]
pub struct DrmReady {
    /// The settings the launch must run under: the registered clone runner's, never settings computed before the setup.
    pub settings: GameSettingsView,
    /// The `[bridge-drm]` anchor line the head logs before the op (`formatBridgeDrmAnchor`).
    pub anchor_line: String,
    /// The trace file the patched `lsteamclient` writes (`GAMELIB_DRM_TRACE_FILE`). Not on the op's wire: 97.2's session
    /// reactions relog it.
    pub trace_file: PathBuf,
    /// The launch id the trace file's name carries: the wine log is built from the same stamp (Pitfall 3).
    pub launch_id: u64,
    /// The helper's `C:\` path (`DRM_HELPER_WIN`), the first thing the wine command runs after the wrapper arguments.
    pub helper_win_path: String,
    /// The game's `C:\` path (`drmBottleWinPath`), handed to the helper.
    pub game_win_path: String,
    /// Mac Steam's `Contents/MacOS` directory (`STEAM_COMPAT_CLIENT_INSTALL_PATH`).
    pub mac_steam_client_dir: PathBuf,
    /// The launch form (`bin/wine+CX_BOTTLE`).
    pub launch_form: String,
    /// The bottle's `drive_c/Program Files (x86)/Steam` host directory.
    pub steam_dir_host: PathBuf,
    /// The runner clone's `lib/wine/x86_64-windows` directory.
    pub windows_dll_dir: String,
    /// The runner clone's `lib/wine/x86_64-unix` directory.
    pub unix_dll_dir: String,
    /// The `crossover=` value of the anchor (named in the launch line).
    pub crossover: String,
    /// The `client=` value of the anchor (named in the launch line).
    pub client: String,
    /// The overlay's `CX_ENV` tokens for the DRM clone (`prepareOverlayTokens`), which the fire step merges into the launch's
    /// environment. Empty when the overlay is off or its route failed open (97.2-06): the launch then goes without it.
    pub overlay_tokens: Vec<String>,
    /// What the Steam Cloud download before this launch said (261230-vn4). A DRM game reaches Steam itself, so this
    /// gates nothing: it only decides the head's notice.
    pub cloud: CloudVerdict,
}

/// What the DRM seam answers.
#[derive(Clone)]
pub enum DrmPrepared {
    /// The launch did not become ready. The seam has already sent every notice and the terminal `done` status, so the head
    /// sends none.
    NotStarted,
    /// The launch is ready: the head's one fire step starts it.
    Ready(Box<DrmReady>),
}

/// The DRM arm (97.1, two-phase: Open Question 1). The head decides the arm (the mode verdict, the install root) and hands
/// the seam the rest of the preparation: the offline pre-check, the CrossOver-only preflight, the bottle switch, the clone
/// runner and the bottle stage, the other-session guard, the trace file and the anchor. The seam owns everything up to a
/// ready launch and sends every notice and the terminal `done` of a launch that does not become ready.
///
/// The launch itself is the head's: its fire step (the user's env, the known fixes, the DLL overrides, the install root, the
/// wine log and the op's input) has one copy, and runs a [`DrmReady`] as the TCP arms run theirs.
pub trait DrmSeam: Send + Sync {
    fn prepare(&self, args: DrmSetupArgs) -> BoxFuture<DrmPrepared>;
}

/// The overlay the TCP arm applies to the launch (`OverlayLaunchPayload`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayLaunch {
    /// A fallback engine takes the overlay through its environment (D-07).
    Env { vars: Vec<EnvEntry> },
    /// CrossOver takes it through `CX_ENV` tokens on its own clone runner.
    CxEnv {
        tokens: Vec<String>,
        runner_bin: String,
    },
}

/// What the overlay's TCP preparation asks (`prepareTcpOverlay`'s arguments).
#[derive(Debug, Clone)]
pub struct TcpOverlayRequest {
    pub app_id: String,
    /// The bottle settings the engine choice produced.
    pub settings: GameSettingsView,
    /// The runner the app held before this launch (`previousRunner`), whole: the runner-change stop needs its runner
    /// directory and CrossOver root, which its kind alone does not carry (97.2-05, Open Question 4).
    pub previous_runner: Option<RunnerEntry>,
    /// The reason word of the engine selection this run registered (`engineSelectionView.get(appId).reason`: `cx-healthy`,
    /// `cx-expired`, `override`, ...), `None` when it registered none. The preparation reads it to know whether the engine
    /// pre-flight's probe left a stock wineserver up (97.2-05, Open Question 4).
    pub selection_reason: Option<String>,
    /// The overlay is off for this launch (the without-Steam arm).
    pub overlay_off: bool,
    /// The bottle's facts, for the wineserver end a runner change needs. `None` when they could not be read: the arm then
    /// ends no wineserver and logs why, as the TypeScript's did.
    pub facts: Option<BottleFacts>,
}

/// What the overlay's DRM route asks (`launchDrmModeGame`'s overlay block): what only the DRM seam knows. The policy, the
/// paths, the dylibs and the notices are the overlay seam's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmOverlayRequest {
    pub app_id: String,
    /// The DRM runner clone's `wineloaderResigned === true`: tokens ride the clone only when its wineloader is re-signed
    /// (Phase 60, D-05/D-08).
    pub wineloader_resigned: bool,
    /// Mac Steam's `Contents/MacOS` directory (`macSteamClientDir`), which the overlay's inputs and tokens name.
    pub mac_steam_client_dir: PathBuf,
}

/// What the overlay's TCP preparation answers (`{ settings, overlayLaunch }`).
#[derive(Debug, Clone)]
pub struct TcpOverlay {
    pub settings: GameSettingsView,
    pub overlay: Option<OverlayLaunch>,
}

/// What the fire step hands the overlay's merge (the `overlay` block of `fireBridgeWineLaunch`).
#[derive(Debug, Clone)]
pub struct OverlayMergeRequest {
    pub app_id: String,
    /// The settings after the known fixes and the DLL overrides.
    pub settings: GameSettingsView,
    pub overlay: Option<OverlayLaunch>,
}

/// What the overlay's merge answers: the settings, whether overlay tokens were actually applied to this launch, the wine log
/// the arm opened (its path) and the shim lines the launch log holds.
#[derive(Debug, Clone)]
pub struct OverlayMerged {
    pub settings: GameSettingsView,
    pub injected: bool,
    pub wine_log: Option<String>,
    pub shim_lines: Vec<String>,
}

/// The overlay arm of a TCP launch (97.2 implements it): the Steam overlay in bridged games, on by default for macOS TCP
/// launches (D-13: no live caller before the 97.3 cutover).
pub trait OverlaySeam: Send + Sync {
    /// `prepareTcpOverlay`: runs on every TCP launch, so a runner change always ends the old wineserver. With the overlay off
    /// the settings come back as they went in and there is no overlay.
    fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay>;

    /// The fire step's overlay merge (`mergeOverlayEnvVars` and `appendCxEnvTokens`), and the arm's wine log. With no overlay
    /// the settings come back as they went in, nothing is injected and there is no wine log.
    fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged>;

    /// The DRM clone's overlay route (`launchDrmModeGame`: the policy, the re-sign gate, `prepareOverlayTokens`): the tokens
    /// the DRM launch's `CX_ENV` carries. Empty when the overlay is off, the clone's wineloader is not re-signed, or a step
    /// failed (fail open: a notice, and the DRM launch goes on without the overlay).
    fn prepare_drm_tokens(&self, request: DrmOverlayRequest) -> BoxFuture<Vec<String>>;
}
