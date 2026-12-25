//! The seams every 90.2 Rust plan fills against, and the [`LaunchCtx`] that bundles them (90.2-05).
//!
//! Every method is synchronous: an op runs on a plain thread, never inside an async task. The ports map
//! onto what a 90.2 golden records (90.2-01's case shape), so a scripted port (`tests/common`) answers a
//! call 1:1:
//!
//! | Recorded | Port |
//! | --- | --- |
//! | `rust` `steamlib_*` | [`LaunchOwner::op`] |
//! | `rust` `steampoll_*` | [`PollOps::op`] |
//! | `rust` `steaminstall_*` | [`InstallOps::op`] (and its named helpers) |
//! | `rust` `steamcm_store_enrich` | [`StoreEnrich::enrich`] |
//! | `rust` `steamsvc_note_auth_trigger` | [`AuthTrigger::note`] |
//! | `rust` `engine_*` (`engine_preflight_crossover`) | [`EngineOps::op`] |
//! | `rust` `launch_flight_begin` / `_wait` / `_end` | [`Flights`] |
//! | `rust` `info_recent_add` | [`Recent::add`] |
//! | `rust` `notification_show` | [`Notifier::show`] |
//! | `rust` `steam_window_raise` | [`SteamWindow::raise`] |
//! | `spawns` | [`ProcSpawn`] (each with its [`SpawnClass`]) |
//! | `kills` | [`StampedKill::signal`] |
//! | `opens` | [`Opener::open`] |
//! | `emits`, `bus` | [`Frontend`] |
//! | `atMs` | [`Clock`] |
//!
//! Reads that no golden records as a channel (a library entry, a metadata entry, a store record, a
//! setting, a file) are plain methods here; a scripted port answers them from the case's `seed`.
//!
//! What implements them: `prod.rs` holds the Tauri-free production impls; the shell (90.2-20) implements
//! [`Frontend`], [`Opener`], [`Notifier`], [`SteamWindow`], [`NetworkState`] and [`EngineOps`] and fills
//! [`LaunchPaths`]. A port a later plan finds missing is a narrow trait in that module's own file, never
//! an edit here.
//!
//! D-19, processes: [`ProcSpawn`] is the only way the crate runs a process (`ps`, PowerShell, `reg`,
//! `taskkill`, `lsof`, `pgrep`, `open -g`, the Steam relaunch, the Mac-native direct launch), and every
//! request names its `gamelib_proc` [`SpawnClass`]: `Helper` for everything GameLib runs for itself,
//! `Game` only for the direct launch, which must outlive GameLib. [`StampedKill`] signals one pid with the
//! start stamp it was found with; no port exposes a raw kill, a process group or a parent-death signal.
//! A long op holds a [`Registrant`] from [`LaunchCtx::register`] and sleeps through [`Clock::sleep`],
//! which races the ctx's shutdown token.
//!
//! Secret hygiene (T-28-04): no trait here derives `Debug`, and no argument or reply (a refresh token,
//! an account name) is ever formatted into a log line or an error.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::shutdown::{Registrant, Shutdown};
use gamelib_i18n::Catalog;
pub use gamelib_proc::SpawnClass;
use serde_json::Value;

/// The `Err` a bounded call answers when its bound passes (the TS `withTimeout` rejection).
pub const TIMEOUT: &str = "timeout";

/// The `Err` a production port answers for a method whose backing function a later 90.2 plan wires
/// (`StampedKill::signal`: 90.2-11), or whose shell hook is not
/// installed yet.
pub const NOT_READY: &str = "steamlaunch:not-ready";

// ---------------------------------------------------------------------------------------------
// The owner, the poll crate, the install crate, the CM client and the services
// ---------------------------------------------------------------------------------------------

/// The 89 owner (`gamelib-steamlib`): the library entry, the `steam_metadata` entry, the session flags
/// and every field-group write the owner exposes (`steamlib_*`, D-17: the owner is the only writer).
pub trait LaunchOwner: Send + Sync + 'static {
    /// Run `op` (a `steamlib_*` channel) with its one argument object; `Value::Null` sends no
    /// argument (the wire `[]`). The same rule holds for every `op` port below.
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
    /// The library entry for `app_id`, or `None`.
    fn entry(&self, app_id: &str) -> Option<Value>;
    /// The `steam_metadata` entry for `app_id`, or `None`.
    fn metadata(&self, app_id: &str) -> Option<Value>;
    /// Whether `app_id` is in the owner's bridge-failed set this session.
    fn bridge_failed(&self, app_id: &str) -> bool;
    /// The bridged game running now: the lowest appId in the owner's per-boot bridge-session set,
    /// or 0 when none runs (`runningBridgedAppId`, 90.2-07). An `Err` when the owner cannot say.
    fn running_bridged_app_id(&self) -> Result<u32, String>;

    /// `steamlib_mac_arch`: the Mac arch group (`seedKnownFix`, the Mach-O verdict).
    fn mac_arch(&self, args: Value) -> Result<Value, String> {
        self.op("steamlib_mac_arch", args)
    }
    /// `steamlib_apply_enrichment`: one enriched game.
    fn apply_enrichment(&self, args: Value) -> Result<Value, String> {
        self.op("steamlib_apply_enrichment", args)
    }
    /// `steamlib_session_native`: a native install's session register (`begin`, `end`, `aborted`).
    fn session_native(&self, args: Value) -> Result<Value, String> {
        self.op("steamlib_session_native", args)
    }
    /// `steamlib_bridge_failed`: mark or clear the bridge-failed flag.
    fn set_bridge_failed(&self, args: Value) -> Result<Value, String> {
        self.op("steamlib_bridge_failed", args)
    }
}

/// The poll crate (`steampoll_*`): ACF reads, the running-app poll and its holds, the delegated
/// install poll, adoption watches and the notice sequence.
pub trait PollOps: Send + Sync + 'static {
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
}

/// The install crate's in-process ops (`steaminstall_*`, D-17: called in process, never through
/// rustInvoke). Every named helper is [`InstallOps::op`] with its channel.
pub trait InstallOps: Send + Sync + 'static {
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;

    /// `steaminstall_install`.
    fn install(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_install", args)
    }
    /// `steaminstall_handoff`: the hand-off to Mac Steam.
    fn handoff(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_handoff", args)
    }
    /// `steaminstall_uninstall_native`.
    fn uninstall_native(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_uninstall_native", args)
    }
    /// `steaminstall_update_native`.
    fn update_native(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_update_native", args)
    }
    /// `steaminstall_helper_request`: InstallApp and friends through the bridge helper.
    fn helper_request(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_helper_request", args)
    }
    /// `steaminstall_update_prompt_plan`: the pre-launch update prompt decision.
    fn update_prompt_plan(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_update_prompt_plan", args)
    }
    /// `steaminstall_resume`.
    fn resume(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_resume", args)
    }
    /// `steaminstall_cancel`: abort a native install in flight.
    fn cancel(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_cancel", args)
    }
    /// `steaminstall_read_acf_installdir`.
    fn read_acf_installdir(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_read_acf_installdir", args)
    }
    /// `steaminstall_prescreen`: the bridge bitness prescreen.
    fn prescreen(&self, args: Value) -> Result<Value, String> {
        self.op("steaminstall_prescreen", args)
    }
}

/// `steamcm_store_enrich`: one app's public store metadata, bounded by `bound` ([`TIMEOUT`] when it
/// passes). `args` is the wire object (`{appId, cached, current, knownFixMac32}`).
pub trait StoreEnrich: Send + Sync + 'static {
    fn enrich(&self, args: Value, bound: Duration) -> Result<Value, String>;
}

/// The engine ops the route reads (`engine_preflight_crossover`), over the engine context the shell owns.
pub trait EngineOps: Send + Sync + 'static {
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
}

/// `steamsvc_note_auth_trigger`: notes a deliberate Steam auth trigger (`user-play`, `user-install`,
/// ...). An unknown label is an `Err`, never a silent default.
pub trait AuthTrigger: Send + Sync + 'static {
    fn note(&self, trigger: &str) -> Result<(), String>;
}

// ---------------------------------------------------------------------------------------------
// The launch funnel, recents, notices and the frontend
// ---------------------------------------------------------------------------------------------

/// What [`Flights::begin`] decided.
#[derive(Clone, PartialEq, Eq)]
pub enum FlightBegin {
    /// Nothing was in flight for the key: the caller leads and settles the flight with this id
    /// through [`Flights::end`].
    Lead(String),
    /// A launch is in flight: the caller waits for its result with this id ([`Flights::wait`]).
    Join(String),
}

/// The one launch single flight (`gamelib_launch` `LaunchFlights`, D-16), shared with the TS leaders
/// that still begin flights through the `launch_flight_*` shims.
pub trait Flights: Send + Sync + 'static {
    /// `launch_flight_begin`: lead or join under one lock.
    fn begin(&self, runner: &str, app_name: &str) -> Result<FlightBegin, String>;
    /// `launch_flight_wait`: the leader's result, `abandoned` when it ended without one, or `shutdown`
    /// when the app is going down (the wait races the shutdown token).
    fn wait(&self, join_id: &str) -> Result<Value, String>;
    /// `launch_flight_end`: settles a flight this caller leads. `false` for an id it does not hold.
    fn end(&self, flight_id: &str, result: Value) -> bool;
}

/// Settles a flight this caller leads when it goes out of scope without having ended it
/// (WR-01, Phase 90.2 code review). `ops::dispatch` runs every op under `catch_unwind`, so a panic in a
/// leader skips its explicit [`Flights::end`]; the lead's guard stays in the funnel's `leads` map, its
/// `Drop` never runs, and every later Play joins a flight that never settles. This guard settles the
/// flight with `value` on every way out, an unwind included. Call [`EndOnDrop::disarm`] after the
/// explicit `end` on each normal path.
pub struct EndOnDrop<'a> {
    flights: &'a dyn Flights,
    flight_id: &'a str,
    value: Option<Value>,
}

impl<'a> EndOnDrop<'a> {
    /// A guard that ends `flight_id` with `value` on drop.
    pub fn new(flights: &'a dyn Flights, flight_id: &'a str, value: Value) -> EndOnDrop<'a> {
        EndOnDrop {
            flights,
            flight_id,
            value: Some(value),
        }
    }

    /// The flight was ended by the caller: drop does nothing.
    pub fn disarm(&mut self) {
        self.value = None;
    }
}

impl Drop for EndOnDrop<'_> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            self.flights.end(self.flight_id, value);
        }
    }
}

/// `info_recent_add` (`gamelib_info::recent::add`): puts the game first in the recent list. `args` is
/// the wire object `{appName, title, runner}`; a game the library does not hold sends `{}` (the TS
/// spread of an absent entry), which the info crate refuses as bad arguments.
pub trait Recent: Send + Sync + 'static {
    fn add(&self, args: Value) -> Result<(), String>;
}

/// `notification_show`: an OS notification. Answers what the shell answered (the backend that showed
/// it, e.g. `"plugin"`).
pub trait Notifier: Send + Sync + 'static {
    fn show(&self, title: &str, body: &str) -> Result<Value, String>;
}

/// `steam_window_raise`: brings the Steam client's window forward (Open Steam).
pub trait SteamWindow: Send + Sync + 'static {
    fn raise(&self) -> Result<Value, String>;
}

/// What the renderer and the rest of the app see: the sidecar frame (D-15 names and payloads) and
/// the `appRuntime.events` bus.
pub trait Frontend: Send + Sync + 'static {
    /// A frontend message on `channel`; `payload` is the rest arguments as a JSON array, and a
    /// non-array value is one argument.
    fn emit(&self, channel: &str, payload: Value);
    /// An app-runtime event.
    fn bus(&self, event: &str, payload: Value);
    /// Brings GameLib's main window to the front and focuses it, for a dialog the user must see
    /// (90.5-17, D-12). The shell's implementation calls the same raise the bridge-notice dialogs use;
    /// the default does nothing, which is what every test world and golden replay wants.
    fn raise_main_window(&self) {}
}

/// Opens a `steam://` URL with the OS handler.
pub trait Opener: Send + Sync + 'static {
    fn open(&self, url: &str) -> Result<(), String>;
}

/// Whether GameLib is offline now (the online monitor the shell owns).
pub trait NetworkState: Send + Sync + 'static {
    fn offline(&self) -> bool;
}

// ---------------------------------------------------------------------------------------------
// Processes (D-19)
// ---------------------------------------------------------------------------------------------

/// How a [`SpawnRequest`] is waited on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SpawnWait {
    /// Run to completion within the bound and capture stdout and stderr (`ps`, PowerShell, `pgrep`,
    /// `lsof`, `taskkill`, `reg`). A run past the bound is killed and answers `timed_out`.
    Output(Duration),
    /// Start it and do not wait (`open -g steam://...`, the Steam relaunch): no timeout, no output.
    Detached,
}

/// One process to run. `argv[0]` is the program. A `Helper` is GameLib's (own process group or own
/// kill-on-close Job, reaped at exit); [`SpawnClass::Game`] is refused here (see
/// [`ProcSpawn::spawn_game`]).
#[derive(Clone, PartialEq, Eq)]
pub struct SpawnRequest {
    pub class: SpawnClass,
    /// The `ChildSet` label the helper is registered under (shown in the exit report).
    pub label: &'static str,
    pub argv: Vec<String>,
    pub wait: SpawnWait,
}

impl SpawnRequest {
    /// A `Helper` run to completion within `bound`.
    pub fn helper_output(label: &'static str, argv: Vec<String>, bound: Duration) -> SpawnRequest {
        SpawnRequest {
            class: SpawnClass::Helper,
            label,
            argv,
            wait: SpawnWait::Output(bound),
        }
    }

    /// A `Helper` started and not waited on.
    pub fn helper_detached(label: &'static str, argv: Vec<String>) -> SpawnRequest {
        SpawnRequest {
            class: SpawnClass::Helper,
            label,
            argv,
            wait: SpawnWait::Detached,
        }
    }
}

/// What a spawn answered. `code` is `None` for a spawn failure, a kill, a timeout or a detached
/// start; `timed_out` is set only when the bound passed.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct SpawnOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// A Mac-native game to start without Steam (`SpawnClass::Game`: own session, no Job, never
/// registered, never killed with GameLib).
#[derive(Clone, PartialEq, Eq)]
pub struct GameSpawn {
    /// `argv[0]` is the game binary.
    pub argv: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// The whole environment of the game: it replaces the inherited one (the caller builds it, so the
    /// crate reads no environment of its own).
    pub env: Vec<(String, String)>,
    /// The 0600 capture file both of the game's streams are written to.
    pub capture: PathBuf,
}

/// A started game: its leader's pid and the start stamp read right after the spawn (`None` when it
/// had already gone).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GameStarted {
    pub pid: u32,
    pub stamp: Option<u64>,
}

/// How a started game ended: the leader's exit code, `None` for a signal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GameExit {
    pub code: Option<i32>,
}

/// Called once when a started game's leader exits, from a thread the port owns.
pub type OnGameExit = Box<dyn FnOnce(GameExit) + Send + 'static>;

/// The only way the crate runs a process (D-19).
pub trait ProcSpawn: Send + Sync + 'static {
    /// Runs `req`. `req.class` must be [`SpawnClass::Helper`]: a `Game` request answers a spawn
    /// failure (`stderr` names it), since a game starts only through [`ProcSpawn::spawn_game`].
    fn spawn(&self, req: SpawnRequest) -> SpawnOutput;
    /// Starts a game as [`SpawnClass::Game`] and calls `on_exit` when its leader exits. An `Err`
    /// is a spawn failure (its text is the OS error, never an argument).
    fn spawn_game(&self, game: GameSpawn, on_exit: OnGameExit) -> Result<GameStarted, String>;
}

/// The signal [`StampedKill::signal`] sends. On Windows `Term` is the close request (`taskkill /PID`
/// without `/F`, which callers run through [`ProcSpawn`]) and `Kill` is `TerminateProcess`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

impl Signal {
    /// The name a golden records (`SIGTERM`, `SIGKILL`).
    pub fn as_str(self) -> &'static str {
        match self {
            Signal::Term => "SIGTERM",
            Signal::Kill => "SIGKILL",
        }
    }
}

/// What [`StampedKill::signal`] did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Signalled {
    /// The pid's start stamp matched and the signal was sent to that one pid.
    Sent,
    /// The pid was left alone: it is alive with another start stamp (a recycled pid), or the OS refused
    /// the signal (EPERM, access denied).
    NotOurs,
    /// The pid is gone.
    Gone,
}

/// One pid at a time, against the start stamp it was found with (D-19, Pitfall 2): never a group,
/// never a pid whose stamp moved.
pub trait StampedKill: Send + Sync + 'static {
    /// The pid's start stamp (`gamelib_proc::probe::start_time`), `None` when it has exited or is unreadable. A process
    /// that has exited but is still held (a zombie, or an open handle on Windows) counts as exited.
    fn stamp_of(&self, pid: u32) -> Option<u64>;
    /// Signals `pid` with `sig` if its start stamp still equals `stamp`.
    fn signal(&self, pid: u32, stamp: u64, sig: Signal) -> Result<Signalled, String>;
}

// ---------------------------------------------------------------------------------------------
// Stores, settings, time and files
// ---------------------------------------------------------------------------------------------

/// The stores the launch path keeps its own records in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LaunchStoreName {
    /// `store_cache/steam_pending_adoption`: appId -> the pending Mac Steam adoption record.
    PendingAdoption,
    /// `store_cache/steam_direct_launch_verdict`: appId -> the v4 direct-launch verdict cache.
    DirectLaunchVerdict,
}

impl LaunchStoreName {
    /// The store table key (`src/common/types/ipc/storeTable.json`).
    pub fn table_key(self) -> &'static str {
        match self {
            LaunchStoreName::PendingAdoption => "store_cache/steam_pending_adoption",
            LaunchStoreName::DirectLaunchVerdict => "store_cache/steam_direct_launch_verdict",
        }
    }
}

/// The persisted records and settings the launch path reads and writes (through the gamelib-store host
/// in production, so a change reaches the sidecar's mirror).
pub trait LaunchStore: Send + Sync + 'static {
    /// One record, `None` when absent.
    fn get(&self, store: LaunchStoreName, key: &str) -> Option<Value>;
    /// Writes one record.
    fn set(&self, store: LaunchStoreName, key: &str, value: Value) -> Result<(), String>;
    /// Removes one record; `Ok(false)` when it was absent.
    fn remove(&self, store: LaunchStoreName, key: &str) -> Result<bool, String>;
    /// Removes one record only when it still equals `expected` (90.5 WR-02: undo only what was read).
    /// `Ok(true)` when it was removed, `Ok(false)` when it was absent or a writer changed it since.
    /// The default compares and removes in two steps; the production store overrides it with one atomic
    /// step under the store's lock.
    fn remove_if_unchanged(
        &self,
        store: LaunchStoreName,
        key: &str,
        expected: &Value,
    ) -> Result<bool, String> {
        if self.get(store, key).as_ref() != Some(expected) {
            return Ok(false);
        }
        self.remove(store, key)
    }
    /// Every key the store holds (the boot pass over pending adoptions).
    fn keys(&self, store: LaunchStoreName) -> Vec<String>;
    /// The global settings (`config.json`'s `defaultSettings`), `None` when unreadable.
    fn global_settings(&self) -> Option<Value>;
    /// One game's settings (`GamesConfig/<appId>.json`'s `<appId>` member), `None` when absent.
    fn game_settings(&self, app_id: &str) -> Option<Value>;
    /// The `.bridge` member of the app's `steam_metadata` entry (the scan verdict record).
    fn bridge_record(&self, app_id: &str) -> Option<Value>;
    /// Replaces the `.bridge` member of an existing `steam_metadata` entry, or drops it on `None`.
    /// `Ok(false)` when the app has no entry (nothing is written).
    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String>;
    /// Sets one plain key of an existing `steam_metadata` entry (the owner's one-sub-key write, never a
    /// whole-entry replace). `Ok(false)` when the app has no entry: nothing is written, nothing is made up.
    fn set_metadata_subkey(&self, app_id: &str, key: &str, value: Value) -> Result<bool, String>;

    /// `markForcedWindowsViaBottle`: `forcedWindowsViaBottle: true` onto the app's existing metadata entry,
    /// so launch and `isNative` follow the forced verdict. `Ok(false)` and no write when there is no entry
    /// (the TS refused to fabricate one: the entry it would make carries no `platformsCaptured`).
    fn mark_forced_windows_via_bottle(&self, app_id: &str) -> Result<bool, String> {
        self.set_metadata_subkey(app_id, "forcedWindowsViaBottle", Value::Bool(true))
    }

    /// The pending Mac Steam adoption record of `app_id`.
    fn pending_adoption(&self, app_id: &str) -> Option<Value> {
        self.get(LaunchStoreName::PendingAdoption, app_id)
    }
    /// Records a pending Mac Steam adoption.
    fn record_pending_adoption(&self, app_id: &str, record: Value) -> Result<(), String> {
        self.set(LaunchStoreName::PendingAdoption, app_id, record)
    }
    /// Clears a pending Mac Steam adoption only while it is still `expected` (a malformed record read
    /// earlier), so a valid record written since is never deleted.
    fn clear_pending_adoption_if_unchanged(
        &self,
        app_id: &str,
        expected: &Value,
    ) -> Result<bool, String> {
        self.remove_if_unchanged(LaunchStoreName::PendingAdoption, app_id, expected)
    }
    /// Clears a pending Mac Steam adoption.
    fn clear_pending_adoption(&self, app_id: &str) -> Result<bool, String> {
        self.remove(LaunchStoreName::PendingAdoption, app_id)
    }
    /// The cached direct-launch verdict of `app_id`.
    fn direct_launch_verdict(&self, app_id: &str) -> Option<Value> {
        self.get(LaunchStoreName::DirectLaunchVerdict, app_id)
    }
    /// Caches a direct-launch verdict.
    fn set_direct_launch_verdict(&self, app_id: &str, verdict: Value) -> Result<(), String> {
        self.set(LaunchStoreName::DirectLaunchVerdict, app_id, verdict)
    }
    /// The per-game `launchWithoutSteam` setting: `true` only for a JSON `true`.
    fn launch_without_steam(&self, app_id: &str) -> bool {
        self.game_settings(app_id)
            .and_then(|s| s.get("launchWithoutSteam").cloned())
            == Some(Value::Bool(true))
    }
}

/// Time. Production reads the wall clock and sleeps the calling thread; a scripted clock advances the
/// recorded `atMs` and never waits.
pub trait Clock: Send + Sync + 'static {
    /// Milliseconds since the Unix epoch.
    fn now_ms(&self) -> u64;
    /// Sleeps `duration`, waking early when the ctx's shutdown token is cancelled. `false` when it
    /// was cancelled (the caller stops), `true` when the whole duration passed.
    fn sleep(&self, duration: Duration) -> bool;
}

/// What [`Files::stat`] answers.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct FileStat {
    pub is_file: bool,
    pub is_dir: bool,
    pub len: u64,
    /// Modification time in ms since the epoch, `None` when unreadable.
    pub mtime_ms: Option<u64>,
}

/// Bounded filesystem reads (the Mach-O probes, ACFs, the direct-launch walk). Nothing here writes.
pub trait Files: Send + Sync + 'static {
    /// `None` when the path does not exist or cannot be read. Follows links.
    fn stat(&self, path: &Path) -> Option<FileStat>;
    /// The whole file, refused (`Err`) when it is longer than `max_len`.
    fn read(&self, path: &Path, max_len: u64) -> Result<Vec<u8>, String>;
    /// Up to `len` bytes from `offset` (fewer at the end of the file).
    fn read_range(&self, path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String>;
    /// The entry names of a directory, sorted, refused (`Err`) when it holds more than `max_entries`.
    fn list_dir(&self, path: &Path, max_entries: usize) -> Result<Vec<String>, String>;
}

// ---------------------------------------------------------------------------------------------
// The context
// ---------------------------------------------------------------------------------------------

/// The paths an op needs. Plain data the shell fills (90.2-20); a test fills it from its fake HOME.
#[derive(Clone, PartialEq, Eq)]
pub struct LaunchPaths {
    /// The user's home (`userHome`).
    pub home: PathBuf,
    /// GameLib's settings folder (`appFolder`: `config.json`, `GamesConfig/`).
    pub app_folder: PathBuf,
    /// GameLib's data folder (`store_cache/`).
    pub user_data: PathBuf,
    /// `fixesPath`, `bundledFixesPath`, `localFixesPath`.
    pub fixes: PathBuf,
    pub bundled_fixes: PathBuf,
    pub local_fixes: PathBuf,
    /// The built 64-bit bridge shim (`builtBridgeShim64Path`).
    pub built_bridge_shim64: PathBuf,
}

/// Everything one op runs against. The shell builds one with the production impls and
/// `gamelib_core::shutdown::global().clone()`; a test builds one per case with its own [`Shutdown`], so
/// a test cancelling never cancels the process-wide token.
#[derive(Clone)]
pub struct LaunchCtx {
    pub owner: Arc<dyn LaunchOwner>,
    pub poll: Arc<dyn PollOps>,
    pub install: Arc<dyn InstallOps>,
    pub enrich: Arc<dyn StoreEnrich>,
    pub auth: Arc<dyn AuthTrigger>,
    pub engine: Arc<dyn EngineOps>,
    pub flights: Arc<dyn Flights>,
    pub recent: Arc<dyn Recent>,
    pub notifier: Arc<dyn Notifier>,
    pub steam_window: Arc<dyn SteamWindow>,
    pub frontend: Arc<dyn Frontend>,
    pub opener: Arc<dyn Opener>,
    pub network: Arc<dyn NetworkState>,
    pub spawner: Arc<dyn ProcSpawn>,
    pub kill: Arc<dyn StampedKill>,
    pub store: Arc<dyn LaunchStore>,
    pub clock: Arc<dyn Clock>,
    pub files: Arc<dyn Files>,
    pub paths: LaunchPaths,
    pub catalog: Arc<Catalog>,
    /// `darwin`, `linux` or `win32`: the TS `process.platform` the op branches on.
    pub platform: &'static str,
    /// `arm64` or `x64`: the TS `process.arch` (the Mach-O runnable check).
    pub arch: &'static str,
    /// GameLib's own pids (the shell and the sidecar): a process scan never signals them.
    pub self_pids: Vec<u32>,
    pub shutdown: Shutdown,
}

impl LaunchCtx {
    /// A [`Registrant`] on this ctx's [`Shutdown`] for work in flight: hold it exactly as long as the
    /// work runs, so exit waits for it within `ExitBudget::DEFAULT` and no longer.
    pub fn register(&self, name: &'static str) -> Registrant {
        self.shutdown.register(name)
    }

    /// Whether the ctx's shutdown token is cancelled (exit has begun).
    pub fn shutting_down(&self) -> bool {
        self.shutdown.token().is_cancelled()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    /// A [`Flights`] that only records `end` calls.
    #[derive(Default)]
    struct Recording {
        ended: Mutex<Vec<(String, Value)>>,
    }

    impl Flights for Recording {
        fn begin(&self, _runner: &str, _app_name: &str) -> Result<FlightBegin, String> {
            Err("unused".to_string())
        }
        fn wait(&self, _join_id: &str) -> Result<Value, String> {
            Err("unused".to_string())
        }
        fn end(&self, flight_id: &str, result: Value) -> bool {
            self.ended
                .lock()
                .unwrap()
                .push((flight_id.to_string(), result));
            true
        }
    }

    #[test]
    fn end_on_drop_settles_the_flight_on_an_unwind() {
        let flights = Recording::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = EndOnDrop::new(&flights, "lead-1", json!("rejected"));
            panic!("a leader body panicked");
        }));
        assert!(result.is_err());
        assert_eq!(
            *flights.ended.lock().unwrap(),
            vec![("lead-1".to_string(), json!("rejected"))]
        );
    }

    #[test]
    fn end_on_drop_settles_on_an_early_return_and_not_after_a_disarm() {
        let flights = Recording::default();
        drop(EndOnDrop::new(&flights, "lead-2", json!(false)));
        assert_eq!(flights.ended.lock().unwrap().len(), 1);
        let mut guard = EndOnDrop::new(&flights, "lead-3", json!(false));
        guard.disarm();
        drop(guard);
        assert_eq!(
            flights.ended.lock().unwrap().len(),
            1,
            "a disarmed guard ends nothing"
        );
    }
}
