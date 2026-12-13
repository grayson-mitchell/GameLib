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

use gamelib_core::process::BoxFuture;
use serde_json::{Map, Value};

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

/// What only the shell owns of the notices' world: the OS toast. [`super::prod::ProdNoticePorts`] adds the catalogue,
/// the frames and the log around it; 97-10 fills this from the app's own notification service.
pub trait NoticeHost: Send + Sync {
    /// Hands the toast `title` and `body` to the OS notification service. Best effort: a failure is the host's to log
    /// (the TypeScript's `notify()` logged `was not delivered`), and never reaches the launch.
    fn toast(&self, title: &str, body: &str);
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
}
