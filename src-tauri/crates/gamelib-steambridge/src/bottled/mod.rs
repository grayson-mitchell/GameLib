//! Bottled Steam, in Rust (Phase 96.3, STM-04): the narrow, CEG-only fallback of D-04.
//!
//! Bottled Steam is the Windows Steam client running in the one shared `GameLibSteam` CrossOver bottle, which a game that
//! the bridge cannot run (a CEG title) is launched through (`steam.exe -silent -applaunch <appId>`). **The shared bottle
//! hosts the Windows Steam client and other games' processes, so nothing in this module ever stops the bottle**: the 96.1
//! stop family (`wineserver -k`) is never called for a bottled session (T-96.2-11, Pitfall 7, and the Stop of 96.3).
//!
//! This module reuses the 96.2 session machinery instead of building a second one: a bottled Play is a
//! [`crate::session::registry::Kind::Bottled`] record in the session registry, watched by the 96.2 process monitor and
//! spawned through the session's [`crate::session::ports::WineLaunch`] port, all reached through
//! [`crate::session::current`]. This module adds only what is bottled-specific: the facts a Play reads ([`facts`]), the
//! Play itself ([`launch`]), the setup ([`provision`]), the window raise ([`raise`]), the waiting-for-Steam classifier
//! ([`waiting`]) and the ports below, each with a no-op default in [`BottledCtx::new`], which stand for the stores, engine
//! lookups and fetches the TypeScript `getSteamBottleSettings` / `isBottleReady` / `provisionBottle` reached.
//!
//! **Pure reads, no write-through (Pitfall 2).** The TypeScript `isBottleReady` set `provisioned: true` on a first ready
//! check, and `getSteamBottleSettings` persisted a corrected CrossOver `wineVersion` on read. Neither happens on a read
//! here: [`facts::is_ready`] writes nothing, and [`facts::settings`] hands the correction back
//! ([`facts::Composed::corrected_wine`]) for the one caller that persists it, the Play. GameLib stores no readiness flag: the
//! setup ([`provision`]), the Play and the setup screen's `steamBottleStatus` poll all ask [`facts::is_ready`] (96.3 review
//! IN-10).
//!
//! The context is a slot like the session context's ([`crate::session::install`]): [`BottledCtx::new`] and [`install`] do
//! no I/O, start no task and build no runtime. It derives no `Debug` (T-28-04): its ports reach settings and paths.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use serde_json::Value;

/// The facts a bottled Play reads: the Steam bottle's name, its `steam.exe`, its readiness and the settings the wine
/// launch runs with (96.3-02).
pub mod facts;
/// The first run of the bottled Steam client: its self-update and sign-in, followed for the setup (quick 261230-bsh).
pub mod first_run;
/// The bottled Play and its refusals (96.3-02, 96.3-04).
pub mod launch;
/// The bottled-Steam setup: the bottle's creation, the installer's fetch and its start (96.3-08).
pub mod provision;
/// The window raise loop and its two AppleScript constants (96.3-04).
pub mod raise;
/// The waiting-for-Steam state of the bottled monitor: the log tails, their classifier and the zone the stamps are in
/// (96.3-06).
pub mod waiting;

pub use first_run::FirstRun;
pub use waiting::LocalZone;

/// The Steam bottle's config row (`steamBottleConfigStore`): `bottleName`, `wineCrossoverBottle`, `wineVersion`.
/// A missing key is `None`, as the TypeScript `get_nodefault` was.
pub trait BottleConfig: Send + Sync + 'static {
    /// The value stored under `key`, `None` when there is none.
    fn get(&self, key: &str) -> Option<Value>;
    /// Stores `value` under `key`. `Err` carries a fixed word (never a path).
    fn set(&self, key: &str, value: Value) -> Result<(), String>;
}

/// What the library knows of a game.
pub trait BottledLibrary: Send + Sync + 'static {
    /// The game's `install_path` (a host path inside the Steam bottle), `None` when none is known.
    fn install_path(&self, app_id: &str) -> Option<String>;
}

/// GameLib's global settings (the TypeScript `GlobalConfig.getSettings()`).
pub trait GlobalSettings: Send + Sync + 'static {
    /// The global settings object. `Value::Null` when there are none.
    fn settings(&self) -> Value;
}

/// The located CrossOver install (the TypeScript `resolveCrossoverWine`).
pub trait CrossoverLocator: Send + Sync + 'static {
    /// A `WineInstallation` JSON for the located CrossOver, `None` when none is found. `hints` are the wine binaries the
    /// Steam bottle row already names, which the locator may use to find CrossOver.
    fn wine(&self, hints: &[String]) -> Option<Value>;
}

/// The AppleScript run of the bottled raise loop (the TypeScript's `spawnAsync('osascript', ['-e', script])`). The shell
/// fills it with `osascript`; a test fills it with a script.
pub trait ScriptRaiser: Send + Sync + 'static {
    /// Runs `script` and answers its trimmed-or-not stdout. `Err` carries a fixed word, never a path or the script.
    /// Only a constant of [`raise`] ever reaches this port (T-96.3-09).
    fn run(&self, script: &str) -> BoxFuture<Result<String, String>>;
}

/// The installer fetch of the setup (the TypeScript `setupPayload.fetchWhole` over `downloadSetupPayload`, kind
/// `steam-bottle`): makes sure `dest` holds an installer this run downloaded whole, sending the `steamSetupDownloadProgress`
/// frames itself. The shell fills it with a `gamelib-steamsvc` `PayloadFetcher` of kind `steam-bottle`, so the whole-download
/// memory is the one implementation's. `url` is the caller's (the setup's constant); the port refuses anything not `https`.
pub trait SetupPayload: Send + Sync + 'static {
    /// `Err` carries the failure's text, which the setup shows after `Failed to download SteamSetup.exe: `.
    fn fetch(&self, url: &str, dest: &Path) -> BoxFuture<Result<(), String>>;
}

/// What the Wine check of the setup answered (the TypeScript `checkWineBeforeLaunch`'s boolean and the engine it left in the
/// settings).
#[derive(Debug, Clone, PartialEq)]
pub struct WineCheckAnswer {
    /// Whether the check let the launch go on.
    pub ok: bool,
    /// The settings' `wineVersion` after the check: the corrected engine, or the one the check was given. `None` when the
    /// settings had none.
    pub wine_version: Option<Value>,
}

/// The Wine check the setup runs before it starts the installer (`checkWineBeforeLaunch` for the reserved synthetic app
/// `__gamelib_steam_bottle__`, Pitfall 6). It writes no game config of the synthetic app: the engine it settles on is
/// handed back for the setup to store in the Steam bottle's row.
pub trait BottleWineCheck: Send + Sync + 'static {
    /// `settings` is the composed Steam bottle settings. `Err` carries a fixed word (never a path).
    fn check(&self, app_name: &str, settings: Value) -> BoxFuture<Result<WineCheckAnswer, String>>;
}

/// The Wine engines GameLib detects (the TypeScript `config.getAlternativeWine()`): what a renderer-supplied `wineVersion`
/// is checked against before it is stored or spawned (PD-10, the `persistBottleWineVersion` provenance rule).
pub trait DetectedEngines: Send + Sync + 'static {
    /// Every detected engine as its own `WineInstallation` record (the known members only: `bin`, `name`, `type`, `lib`,
    /// `lib32`, `wineserver`). The setup matches a renderer's `bin` against these and stores the detected record, never the
    /// renderer's copy (96.3 review IN-03). May block on discovery: the setup calls it off the runtime.
    fn detected(&self) -> Vec<Value>;
}

/// The payload fetch of a context nobody filled: fetches nothing and fails by name.
pub(crate) struct NoSetupPayload;

impl SetupPayload for NoSetupPayload {
    fn fetch(&self, _url: &str, _dest: &Path) -> BoxFuture<Result<(), String>> {
        Box::pin(async { Err("no-setup-payload-port".to_string()) })
    }
}

/// The Wine check of a context nobody filled: fails by name.
pub(crate) struct NoBottleWineCheck;

impl BottleWineCheck for NoBottleWineCheck {
    fn check(
        &self,
        _app_name: &str,
        _settings: Value,
    ) -> BoxFuture<Result<WineCheckAnswer, String>> {
        Box::pin(async { Err("no-wine-check-port".to_string()) })
    }
}

/// The detected engines of a context nobody filled: none.
pub(crate) struct NoDetectedEngines;

impl DetectedEngines for NoDetectedEngines {
    fn detected(&self) -> Vec<Value> {
        Vec::new()
    }
}

/// The raiser of a context nobody filled: runs no script, so a raise loop reads every round as a miss.
pub(crate) struct NoScriptRaiser;

impl ScriptRaiser for NoScriptRaiser {
    fn run(&self, _script: &str) -> BoxFuture<Result<String, String>> {
        Box::pin(async { Err("no-script-raiser-port".to_string()) })
    }
}

/// The config of a context nobody filled: holds nothing and refuses every write.
pub(crate) struct NoBottleConfig;

impl BottleConfig for NoBottleConfig {
    fn get(&self, _key: &str) -> Option<Value> {
        None
    }
    fn set(&self, _key: &str, _value: Value) -> Result<(), String> {
        Err("no-bottle-config-port".to_string())
    }
}

/// The library of a context nobody filled: knows no game.
pub(crate) struct NoBottledLibrary;

impl BottledLibrary for NoBottledLibrary {
    fn install_path(&self, _app_id: &str) -> Option<String> {
        None
    }
}

/// The global settings of a context nobody filled: none.
pub(crate) struct NoGlobalSettings;

impl GlobalSettings for NoGlobalSettings {
    fn settings(&self) -> Value {
        Value::Null
    }
}

/// The CrossOver locator of a context nobody filled: finds none.
pub(crate) struct NoCrossoverLocator;

impl CrossoverLocator for NoCrossoverLocator {
    fn wine(&self, _hints: &[String]) -> Option<Value> {
        None
    }
}

/// What a bottled Play runs against. Built through [`BottledCtx::new`], never as a literal: later plans add ports. It
/// derives no `Debug` (T-28-04).
#[derive(Clone)]
pub struct BottledCtx {
    /// The app-wide shutdown, as [`crate::session::SessionCtx::shutdown`].
    pub shutdown: Shutdown,
    /// The user's home, from which the Steam bottle's folder is derived. Empty in a context nobody filled.
    pub user_home: PathBuf,
    /// The Steam bottle's config row.
    pub config: Arc<dyn BottleConfig>,
    /// What the library knows of a game.
    pub library: Arc<dyn BottledLibrary>,
    /// GameLib's global settings.
    pub global: Arc<dyn GlobalSettings>,
    /// The CrossOver locator.
    pub crossover: Arc<dyn CrossoverLocator>,
    /// The window raise loop's `osascript` (96.3-04).
    pub script_raiser: Arc<dyn ScriptRaiser>,
    /// The zone the Steam client's log stamps are written in (96.3-06). UTC in a context nobody filled.
    pub zone: Arc<dyn LocalZone>,
    /// The Steam support directory (`steam_store`): the installer lands under `<it>/redist` (96.3-08). Empty in a context
    /// nobody filled.
    pub steam_support_path: PathBuf,
    /// The setup's installer fetch (96.3-08).
    pub payload: Arc<dyn SetupPayload>,
    /// The setup's Wine check (96.3-08).
    pub wine_check: Arc<dyn BottleWineCheck>,
    /// The engines GameLib detects, which a supplied `wineVersion` must be one of (96.3-08, PD-10).
    pub engines: Arc<dyn DetectedEngines>,
    /// The one in-flight bottled setup of this context (WR-04): one Steam bottle row and one installer per context, so a
    /// second setup answers busy whatever bottle it names. The shell installs one context, so in production this is
    /// process-wide; each test rig has its own, so parallel tests never answer each other busy.
    pub(crate) setup_in_flight: Arc<AtomicBool>,
    /// Where the running or last setup of this context stands, `None` before the first (quick 261230-bsh). In memory only:
    /// after a restart the bottle's readiness on disk is the whole answer.
    pub(crate) first_run: Arc<Mutex<Option<FirstRun>>>,
}

/// The state in `slot`.
pub(crate) fn read_first_run(slot: &Mutex<Option<FirstRun>>) -> Option<FirstRun> {
    *slot.lock().unwrap_or_else(|e| e.into_inner())
}

impl BottledCtx {
    /// A context over no-op ports. Does no I/O.
    pub fn new(shutdown: Shutdown, user_home: PathBuf) -> BottledCtx {
        BottledCtx {
            shutdown,
            user_home,
            config: Arc::new(NoBottleConfig),
            library: Arc::new(NoBottledLibrary),
            global: Arc::new(NoGlobalSettings),
            crossover: Arc::new(NoCrossoverLocator),
            script_raiser: Arc::new(NoScriptRaiser),
            zone: Arc::new(waiting::NoLocalZone),
            steam_support_path: PathBuf::new(),
            payload: Arc::new(NoSetupPayload),
            wine_check: Arc::new(NoBottleWineCheck),
            engines: Arc::new(NoDetectedEngines),
            setup_in_flight: Arc::new(AtomicBool::new(false)),
            first_run: Arc::new(Mutex::new(None)),
        }
    }

    /// Where the running or last setup stands (`steamBottleStatus`'s `firstRun`).
    pub fn first_run(&self) -> Option<FirstRun> {
        read_first_run(&self.first_run)
    }

    /// Publishes where the setup stands.
    pub fn set_first_run(&self, state: Option<FirstRun>) {
        *self.first_run.lock().unwrap_or_else(|e| e.into_inner()) = state;
    }

    /// The Steam support directory the installer lands under.
    pub fn with_steam_support_path(mut self, steam_support_path: PathBuf) -> BottledCtx {
        self.steam_support_path = steam_support_path;
        self
    }

    /// The setup's installer `payload` fetch.
    pub fn with_payload(mut self, payload: Arc<dyn SetupPayload>) -> BottledCtx {
        self.payload = payload;
        self
    }

    /// The setup's Wine check.
    pub fn with_wine_check(mut self, wine_check: Arc<dyn BottleWineCheck>) -> BottledCtx {
        self.wine_check = wine_check;
        self
    }

    /// The detected `engines`.
    pub fn with_engines(mut self, engines: Arc<dyn DetectedEngines>) -> BottledCtx {
        self.engines = engines;
        self
    }

    /// The Steam bottle's `config` row.
    pub fn with_config(mut self, config: Arc<dyn BottleConfig>) -> BottledCtx {
        self.config = config;
        self
    }

    /// The `library` a Play reads.
    pub fn with_library(mut self, library: Arc<dyn BottledLibrary>) -> BottledCtx {
        self.library = library;
        self
    }

    /// The `global` settings.
    pub fn with_global(mut self, global: Arc<dyn GlobalSettings>) -> BottledCtx {
        self.global = global;
        self
    }

    /// The CrossOver `crossover` locator.
    pub fn with_crossover(mut self, crossover: Arc<dyn CrossoverLocator>) -> BottledCtx {
        self.crossover = crossover;
        self
    }

    /// The window `script_raiser` of the raise loop.
    pub fn with_script_raiser(mut self, script_raiser: Arc<dyn ScriptRaiser>) -> BottledCtx {
        self.script_raiser = script_raiser;
        self
    }

    /// The `zone` the Steam client's log stamps are in.
    pub fn with_zone(mut self, zone: Arc<dyn LocalZone>) -> BottledCtx {
        self.zone = zone;
        self
    }
}

static SLOT: RwLock<Option<Arc<BottledCtx>>> = RwLock::new(None);

/// Installs the process's one bottled context. Installing does no I/O. `false` when one is already installed (the first
/// stays).
pub fn install(ctx: Arc<BottledCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<BottledCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<BottledCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The slot is process-wide: a unit test that installs, resets or reads it takes this turn first and holds it.
#[cfg(test)]
pub(crate) fn slot_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slot is process-wide, so every slot assertion lives in this one test.
    #[test]
    fn install_keeps_the_first_and_the_default_ports_hold_nothing() {
        let _turn = slot_turn();
        reset_for_test();
        assert!(current().is_none(), "before install there is no context");

        let first = Arc::new(BottledCtx::new(Shutdown::new(), PathBuf::from("/home")));
        assert!(install(first.clone()));
        assert!(!install(Arc::new(BottledCtx::new(
            Shutdown::new(),
            PathBuf::new()
        ))));
        assert!(Arc::ptr_eq(&current().expect("installed"), &first));

        assert_eq!(first.config.get("bottleName"), None);
        assert!(first.config.set("bottleName", Value::Null).is_err());
        assert_eq!(first.library.install_path("200510"), None);
        assert_eq!(first.global.settings(), Value::Null);
        assert_eq!(first.crossover.wine(&[]), None);

        let replacement = Arc::new(BottledCtx::new(Shutdown::new(), PathBuf::new()));
        install_for_test(replacement.clone());
        assert!(Arc::ptr_eq(&current().expect("replaced"), &replacement));
        reset_for_test();
        assert!(current().is_none());
    }
}
