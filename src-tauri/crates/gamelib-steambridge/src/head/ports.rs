//! The head's effect ports (97-07 and 97-08; 97-09 and 97-10 extend this file).
//!
//! A port is what the head reaches the world through: a wine command, a winetricks install, a known-fix op, a PE scan, a
//! frame for the renderer. The head's decisions sit in plain functions over a port, so a golden replay answers each call
//! from a recording and a production fill reaches the real crate (D-13: built dark, nothing calls it live until 97.3).
//!
//! Every method takes owned arguments and answers a [`BoxFuture`] (`gamelib_core::process`), so a port is usable as a
//! trait object and a production fill can hand the work to the wine core without borrowing across an await. A port
//! never fails the launch: an `Err` is a fixed word (never a path, T-28-04) that the head's caller logs and goes on from.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use serde_json::{Map, Value};

use super::connectivity::{IfaceInfo, MonitorStatus};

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
