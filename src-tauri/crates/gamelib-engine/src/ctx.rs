//! What every op is handed. The crate reads no environment variable and no profile path of its own:
//! the shell (or the CLI) builds one `EngineCtx` and every op takes `&EngineCtx`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::process::{BoxFuture, SpecRunner};
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::{Catalog, LiveCatalog};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_store::host::StoreHost;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::bottles::cut_short::CutShortWine;
use crate::bottles::ledger::Ledger;
use crate::bottles::per_game::PerGameFlights;
use crate::bottles::registry::Registry;
use crate::bottles::switch::InFlightSwitches;
use crate::config::SettingsFacts;
use crate::crossover::locate::{CrossoverDiscovery, CrossoverLocator, NoCrossoverDiscovery};
use crate::dxvk::{DxvkInstaller, NoDxvk};
use crate::fallback::Flights;
use crate::fetch::{Fetch, ReqwestFetch};
use crate::launch::dialogs::DisplayAcks;
use crate::launch::settings::LaunchSettingsRegistry;
use crate::launch::LaunchState;
use crate::sinks::{EngineLog, EngineUi, NullEmitter};
use crate::state::engine_state::EngineStateOwner;
use crate::state::notices::Notices;

/// The version a context reports (the `User-Agent` of its requests) until the shell sets the app's.
pub const DEFAULT_APP_VERSION: &str = "0.0.0";

/// The platform the app runs on, as the shell reports it (the crate never asks the OS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Linux,
    Windows,
}

/// Directories the shell resolves. Store files live under `user_data` (`store_cache/<name>.json`);
/// `app_folder` holds the settings documents; `tools_path` is `<appFolder>/tools`, where engines,
/// runtimes and helper tools are installed; `user_home` is the operator's home directory as the
/// shell reads it (never the process environment of this crate).
#[derive(Debug, Clone)]
pub struct EnginePaths {
    pub app_folder: PathBuf,
    pub user_data: PathBuf,
    pub tools_path: PathBuf,
    pub user_home: PathBuf,
    pub temp: PathBuf,
}

/// A Wine installation as the shell's discovery reports it (the TS `WineInstallation`): the default
/// Wine a fresh profile's global settings name. `kind` is `wine`, `proton`, `crossover` or `toolkit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WineInstallationView {
    pub bin: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lib: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lib32: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wineserver: Option<String>,
}

/// The default Wine (D-25 (b), D-04): the shell fills it from `gamelib-wine`'s
/// `default_wine_from_path`, so this crate never depends on that one. `None` is "no Wine on PATH
/// that the shell found", which is also what a headless context reports.
pub type DefaultWineHook = Arc<dyn Fn() -> Option<WineInstallationView> + Send + Sync>;

/// The CrossOver `bin` directory (D-25, same direction as the default Wine): the shell fills it from
/// `gamelib-wine`'s CrossOver discovery. `None` is "CrossOver is not installed".
pub type CrossoverBinDirHook = Arc<dyn Fn() -> BoxFuture<Option<String>> + Send + Sync>;

/// The in-flight runs a caller can cancel by id (D-17, Pitfall 10: an `AbortSignal` cannot cross
/// `rustInvoke`). A run registers its id, races the token and ends the registration when it finishes;
/// op `engine_cancel` cancels the token. In memory only.
#[derive(Debug, Default)]
pub struct Cancels {
    next: std::sync::atomic::AtomicU64,
    runs: std::sync::Mutex<std::collections::HashMap<String, (u64, CancellationToken)>>,
}

/// Ends a run's registration when it finishes, but only if the entry is still its own.
#[derive(Debug)]
pub struct CancelGuard<'a> {
    cancels: &'a Cancels,
    id: String,
    generation: u64,
}

impl Drop for CancelGuard<'_> {
    fn drop(&mut self) {
        let mut runs = self.cancels.runs.lock().unwrap_or_else(|e| e.into_inner());
        if runs
            .get(&self.id)
            .is_some_and(|(g, _)| *g == self.generation)
        {
            runs.remove(&self.id);
        }
    }
}

impl Cancels {
    /// A cancel id the caller makes: 1 to 64 of `[A-Za-z0-9_-]`.
    pub fn is_valid_id(id: &str) -> bool {
        (1..=64).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    }

    /// Registers `id` (a newer run of the same id replaces the older registration); `None` for an id
    /// that is not valid. The token cancels when [`Cancels::cancel`] names the id.
    pub fn register(&self, id: &str) -> Option<(CancellationToken, CancelGuard<'_>)> {
        if !Cancels::is_valid_id(id) {
            return None;
        }
        let generation = self.next.fetch_add(1, Ordering::Relaxed);
        let token = CancellationToken::new();
        self.runs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_string(), (generation, token.clone()));
        Some((
            token,
            CancelGuard {
                cancels: self,
                id: id.to_string(),
                generation,
            },
        ))
    }

    /// Cancels the run that registered `id`; `true` when one was in flight.
    pub fn cancel(&self, id: &str) -> bool {
        let token = self
            .runs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .map(|(_, token)| token.clone());
        token.map(|t| t.cancel()).is_some()
    }
}

/// Everything an op needs from outside the crate. Fields are public so the shell can fill the ones
/// a later slice adds; [`EngineCtx::new`] gives each a neutral default, and the `with_*` methods
/// replace one (the shell's real sinks, a test's scripted fakes).
pub struct EngineCtx {
    /// The one owner of every store file (Phase 85). A store is opened through it, never by file
    /// I/O of this crate's own.
    pub host: Arc<StoreHost>,
    pub clock: Arc<dyn Clock>,
    pub platform: Platform,
    pub paths: EnginePaths,
    /// In-flight ops hold a registrant of this and race its token.
    pub shutdown: Shutdown,
    /// The one spawn seam (D-17): every child an op starts goes through it, so it is registered and
    /// reaped with GameLib. `SpecProcRunner` in the app, a scripted runner in the tests.
    pub proc: Arc<dyn SpecRunner>,
    /// The one network seam (D-08): JSON GETs and streamed downloads. `ReqwestFetch` in the app, a
    /// `Replay` of a recorded TS run in the golden tests.
    pub fetch: Arc<dyn Fetch>,
    /// The renderer push (`gameStatusUpdate`, the progress channels), the same payload the sidecar
    /// relay sends. A null emitter until the shell's is installed.
    pub emitter: Arc<dyn FrontendEmitter>,
    /// The window-facing sinks (notify, dialog, raise, send to the sidecar). `None` headless: a CLI
    /// run never opens a window or notifies anyone.
    pub ui: Option<Arc<dyn EngineUi>>,
    /// The engine's log. `None` headless.
    pub log: Option<Arc<dyn EngineLog>>,
    /// The catalog the notice and dialog texts resolve through. A fixed empty one until the shell
    /// hands its own, so a headless context answers each inline default.
    pub i18n: LiveCatalog,
    /// DXVK, DXVK-NVAPI and vkd3d installs (D-25 (a)): `gamelib-wine` implements it and the shell
    /// injects it, so this crate never depends on that one. [`NoDxvk`] until then.
    pub dxvk: Arc<dyn DxvkInstaller>,
    /// The app's version, the `User-Agent` of every request (`fetch::user_agent`).
    pub app_version: String,
    /// What the factory defaults read from the process (Flatpak, the Windows program files base), for every settings
    /// read an op makes. The shell fills it once at build; the empty default is a process that is not a Flatpak. The Steam
    /// root is not in it: a caller that needs `defaultSteamPath` discovers it and passes its own facts.
    pub settings_facts: SettingsFacts,
    /// The default Wine for the global settings (D-25 (b)). Reports none until the shell's is set.
    pub default_wine: DefaultWineHook,
    /// The CrossOver bin directory (D-25). Reports none until the shell's is set.
    pub crossover_bin_dir: CrossoverBinDirHook,
    /// Whether the app is online (the TS `onlineMonitor.isOnline()`): the shell sets it through op
    /// `engine_set_online` as its monitor changes. It starts `false`, the monitor's own first reading
    /// (`check-online`, not yet probed, behaves as not online). The DXMT fetch reads it; offline, a
    /// tool is not looked up.
    pub online: Arc<AtomicBool>,
    /// The monitor's last definite word (`OnlineStatus`, a `u8`): `Offline` only when it said offline, `Unknown`
    /// otherwise. `online` stays the one flag every existing reader loads; [`EngineCtx::connectivity`] derives the
    /// tri-state from the two.
    connectivity: Arc<AtomicU8>,
    /// When the online monitor first reported (`clock` ms; 0 until it has). Its first report is the
    /// `check-online` it starts in, sent before its first probe round has answered, so for
    /// [`MONITOR_FIRST_ROUND_MS`] after it "not online" means "not known yet", not "offline"
    /// ([`EngineCtx::known_offline`], 91.2-32).
    monitor_first_report_ms: Arc<AtomicU64>,
    /// The per-game bridge bottles whose wine work a quit may cut short, for the quit's `wineserver -k` (97.3 gate G2).
    /// In memory only: empty at construction.
    pub cut_short: CutShortWine,
    /// The running games of every bottle (D-16). In memory only: empty at construction.
    pub ledger: Ledger,
    /// The engine each running title launched with (D-07). In memory only: empty at construction.
    pub registry: Registry,
    /// The per-game bottle creations in flight, by bottle name (the single flight of `ensureGameBottle`).
    /// In memory only: empty at construction.
    pub flights: PerGameFlights,
    /// The bottle switches running or waiting, by bottle name (the TS `inFlightSwitches`, WR-02): one
    /// switch per bottle at a time. In memory only: empty at construction.
    pub in_flight: InFlightSwitches,
    /// The CrossOver search (D-22): `gamelib-wine`'s discovery, implemented and injected by the shell.
    /// Finds nothing until then.
    pub crossover_discovery: Arc<dyn CrossoverDiscovery>,
    /// The CrossOver bin directory resolver and its memo (D-04). In memory only.
    pub crossover_locator: CrossoverLocator,
    /// The cancellable runs in flight, by cancel id (`run_tool`). In memory only.
    pub cancels: Cancels,
    /// The fallback engine downloads in flight, by pin id (the single flight of `ensurePinnedEngine`),
    /// and the installs holding a temp directory. In memory only: empty at construction.
    pub fallback: Flights,
    /// The engine notices store (D-07): opened on first use, never at construction (D-17).
    pub notices: Notices,
    /// The engine-state caches, the page pre-flight single flight and the notice sequence (D-05). In
    /// memory only: empty at construction.
    pub engine_state: EngineStateOwner,
    /// The per-launch settings overlay contexts (59 D-07): which prefix a running launch is on. In memory
    /// only: empty at construction.
    pub launch_settings: LaunchSettingsRegistry,
    /// The bottle each running launch was marked running in, for the end of the launch. In memory only:
    /// empty at construction.
    pub launch_state: LaunchState,
    /// The engine dialogs waiting for the renderer's acknowledgement (`engine:<n>` ids). In memory only:
    /// empty at construction.
    pub display_acks: DisplayAcks,
    /// A weak handle to this context once it is shared ([`EngineCtx::share`]): what a task that outlives
    /// the op that started it (the launch deadline, the process watch) holds, so it can reach the context
    /// when it fires without keeping it alive while it sleeps.
    me: OnceLock<Weak<EngineCtx>>,
}

impl EngineCtx {
    pub fn new(
        host: Arc<StoreHost>,
        clock: Arc<dyn Clock>,
        platform: Platform,
        paths: EnginePaths,
        shutdown: Shutdown,
    ) -> EngineCtx {
        EngineCtx {
            // Built lazily: nothing here spawns, connects or waits.
            fetch: Arc::new(ReqwestFetch::with_clock(clock.clone())),
            proc: Arc::new(SpecProcRunner),
            emitter: Arc::new(NullEmitter),
            ui: None,
            log: None,
            i18n: LiveCatalog::default(),
            dxvk: Arc::new(NoDxvk),
            app_version: DEFAULT_APP_VERSION.to_string(),
            settings_facts: SettingsFacts::default(),
            default_wine: Arc::new(|| None),
            crossover_bin_dir: Arc::new(|| Box::pin(async { None })),
            online: Arc::new(AtomicBool::new(false)),
            connectivity: Arc::new(AtomicU8::new(OnlineStatus::Unknown as u8)),
            monitor_first_report_ms: Arc::new(AtomicU64::new(0)),
            cut_short: CutShortWine::default(),
            ledger: Ledger::new(),
            registry: Registry::new(),
            flights: PerGameFlights::new(),
            in_flight: InFlightSwitches::new(),
            crossover_discovery: Arc::new(NoCrossoverDiscovery),
            crossover_locator: CrossoverLocator::new(),
            cancels: Cancels::default(),
            fallback: Flights::new(),
            notices: Notices::new(),
            engine_state: EngineStateOwner::new(),
            launch_settings: LaunchSettingsRegistry::new(),
            launch_state: LaunchState::new(),
            display_acks: DisplayAcks::new(),
            me: OnceLock::new(),
            host,
            clock,
            platform,
            paths,
            shutdown,
        }
    }

    pub fn with_proc(mut self, proc: Arc<dyn SpecRunner>) -> EngineCtx {
        self.proc = proc;
        self
    }

    pub fn with_fetch(mut self, fetch: Arc<dyn Fetch>) -> EngineCtx {
        self.fetch = fetch;
        self
    }

    pub fn with_emitter(mut self, emitter: Arc<dyn FrontendEmitter>) -> EngineCtx {
        self.emitter = emitter;
        self
    }

    pub fn with_ui(mut self, ui: Arc<dyn EngineUi>) -> EngineCtx {
        self.ui = Some(ui);
        self
    }

    pub fn with_log(mut self, log: Arc<dyn EngineLog>) -> EngineCtx {
        self.log = Some(log);
        self
    }

    /// One loaded catalog, in one language.
    pub fn with_i18n(mut self, i18n: Arc<Catalog>) -> EngineCtx {
        self.i18n = LiveCatalog::fixed(i18n);
        self
    }

    /// The catalog the texts follow, such as the shell's over the user's UI language.
    pub fn with_i18n_source(mut self, i18n: LiveCatalog) -> EngineCtx {
        self.i18n = i18n;
        self
    }

    pub fn with_dxvk(mut self, dxvk: Arc<dyn DxvkInstaller>) -> EngineCtx {
        self.dxvk = dxvk;
        self
    }

    pub fn with_app_version(mut self, app_version: impl Into<String>) -> EngineCtx {
        self.app_version = app_version.into();
        self
    }

    pub fn with_settings_facts(mut self, settings_facts: SettingsFacts) -> EngineCtx {
        self.settings_facts = settings_facts;
        self
    }

    pub fn with_default_wine(mut self, default_wine: DefaultWineHook) -> EngineCtx {
        self.default_wine = default_wine;
        self
    }

    pub fn with_crossover_bin_dir(mut self, crossover_bin_dir: CrossoverBinDirHook) -> EngineCtx {
        self.crossover_bin_dir = crossover_bin_dir;
        self
    }

    pub fn with_crossover_discovery(
        mut self,
        crossover_discovery: Arc<dyn CrossoverDiscovery>,
    ) -> EngineCtx {
        self.crossover_discovery = crossover_discovery;
        self
    }

    /// Puts the context behind its `Arc` and records the weak handle a long-lived task of the launch
    /// (the deadline, the process watch) reaches it through. The shell calls this once where it builds the
    /// `Arc<EngineCtx>`; a context that was never shared answers `None` from [`EngineCtx::weak`], and the
    /// ops that start such a task refuse (`<op>:not-shared`) rather than start one that cannot fire.
    pub fn share(self) -> Arc<EngineCtx> {
        let shared = Arc::new(self);
        // A fresh context has no handle yet, so this always stores.
        let _ = shared.me.set(Arc::downgrade(&shared));
        shared
    }

    /// The weak handle of a shared context ([`EngineCtx::share`]).
    pub fn weak(&self) -> Option<Weak<EngineCtx>> {
        self.me.get().cloned()
    }

    /// Sets the online answer this context starts with (a CLI run, a test). It is a known answer, not a
    /// monitor report: no first-round window opens ([`EngineCtx::known_offline`]).
    pub fn with_online(self, online: bool) -> EngineCtx {
        self.online.store(online, Ordering::Release);
        self.connectivity.store(
            if online {
                OnlineStatus::Online
            } else {
                OnlineStatus::Offline
            } as u8,
            Ordering::Release,
        );
        self
    }

    /// The online monitor's answer, as the shell last reported it.
    pub fn is_online(&self) -> bool {
        self.online.load(Ordering::Acquire)
    }

    /// The monitor's three-state word: online when the flag is up, offline only when the monitor said offline,
    /// unknown otherwise (not yet probed, or checking).
    pub fn connectivity(&self) -> OnlineStatus {
        if self.is_online() {
            OnlineStatus::Online
        } else if self.connectivity.load(Ordering::Acquire) == OnlineStatus::Offline as u8 {
            OnlineStatus::Offline
        } else {
            OnlineStatus::Unknown
        }
    }

    /// Records the online monitor's word (op `engine_set_online`). The first one opens the monitor's
    /// first-round window ([`MONITOR_FIRST_ROUND_MS`]). `is_online()` is true only for `Online`.
    pub fn set_connectivity(&self, status: OnlineStatus) {
        let now = self.clock.now_ms().max(1);
        let _ = self.monitor_first_report_ms.compare_exchange(
            0,
            now,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        self.connectivity.store(status as u8, Ordering::Release);
        self.online
            .store(status == OnlineStatus::Online, Ordering::Release);
    }

    /// The two-state report (a CLI run, a test): `true` is `Online`, `false` is `Unknown` (the monitor's
    /// `check-online`), never a definite offline.
    pub fn set_online(&self, online: bool) {
        self.set_connectivity(if online {
            OnlineStatus::Online
        } else {
            OnlineStatus::Unknown
        });
    }

    /// Whether the app is known to be offline: not online, and not inside the online monitor's first
    /// round. The monitor starts in `check-online` and reports it before its first probe has answered
    /// (the probe answered 225 ms later on the v0.15.4 gate), so a check made in that window (the
    /// library refresh the renderer asks for as it mounts) would read "offline" on every boot of an
    /// online machine. Inside the window the answer is unknown, and a check that can ask the network
    /// itself (the Epic status page) should (91.2-32). A context the monitor never reported to (a CLI
    /// run, a test, [`EngineCtx::with_online`]) has no window.
    pub fn known_offline(&self) -> bool {
        match self.connectivity() {
            OnlineStatus::Online => return false,
            // The monitor said offline: no first-round window applies.
            OnlineStatus::Offline => return true,
            OnlineStatus::Unknown => {}
        }
        let first = self.monitor_first_report_ms.load(Ordering::Acquire);
        if first == 0 {
            return true;
        }
        self.clock.now_ms().saturating_sub(first) >= MONITOR_FIRST_ROUND_MS
    }
}

/// The online monitor's word over `engine_set_online`: online, offline, or not known (checking, not yet probed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum OnlineStatus {
    Unknown = 0,
    Online = 1,
    Offline = 2,
}

/// How long the online monitor's first probe round may take after its first report: the TS monitor's own
/// per-request bound (`online_monitor.ts`, `timeout: 10000`). After it, a `check-online` that has not
/// turned `online` means the round failed and the app is offline.
pub const MONITOR_FIRST_ROUND_MS: u64 = 10_000;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxvk::{DxvkAction, DxvkRequest, DxvkTool};
    use crate::fetch::FetchRequest;
    use crate::testing::{FixedClock, RecordingEmitter, RecordingLog, RecordingUi, ScriptedDxvk};
    use gamelib_core::process::{ProcSpec, SpecOutput};
    use gamelib_testutil::FakeHome;

    fn paths(home: &FakeHome) -> EnginePaths {
        let root = home.root().to_path_buf();
        EnginePaths {
            app_folder: root.clone(),
            user_data: root.clone(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        }
    }

    fn ctx(home: &FakeHome) -> EngineCtx {
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(FixedClock::new(1)),
            Platform::Linux,
            paths(home),
            Shutdown::new(),
        )
    }

    fn request() -> DxvkRequest {
        DxvkRequest {
            settings: serde_json::json!({}),
            tool: DxvkTool::Dxvk,
            action: DxvkAction::Backup,
            source: None,
        }
    }

    /// 91.2-32: the monitor reports `check-online` before its first probe has answered, and a check made then
    /// (the library refresh the renderer asks for as it mounts) read "offline" on every boot of an online machine.
    #[test]
    fn not_online_is_unknown_inside_the_monitors_first_round_and_offline_after_it() {
        let home = FakeHome::new("engine-ctx-");
        let clock = Arc::new(FixedClock::new(5_000));
        let ctx = EngineCtx::new(
            Arc::new(StoreHost::new()),
            clock.clone(),
            Platform::Linux,
            paths(&home),
            Shutdown::new(),
        );
        // Never reported to: not online is offline.
        assert!(ctx.known_offline());
        // The monitor's first report (`check-online`) opens its first round: not known yet.
        ctx.set_online(false);
        assert!(!ctx.is_online());
        assert!(!ctx.known_offline());
        clock.advance(MONITOR_FIRST_ROUND_MS - 1);
        assert!(!ctx.known_offline());
        // A second report does not move the window's start.
        ctx.set_online(false);
        clock.advance(1);
        assert!(
            ctx.known_offline(),
            "the round is over and it never answered online"
        );
        // Online, then back to `check-online` long after the first round: offline at once.
        ctx.set_online(true);
        assert!(!ctx.known_offline());
        ctx.set_online(false);
        assert!(ctx.known_offline());

        // The round answers online inside the window: online.
        let fresh = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(FixedClock::new(5_000)),
            Platform::Linux,
            paths(&home),
            Shutdown::new(),
        );
        fresh.set_online(false);
        fresh.set_online(true);
        assert!(fresh.is_online() && !fresh.known_offline());

        // A starting answer is a known one, not a monitor report: no window.
        let cli = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(FixedClock::new(5_000)),
            Platform::Linux,
            paths(&home),
            Shutdown::new(),
        )
        .with_online(false);
        assert!(cli.known_offline());
    }

    #[tokio::test]
    async fn new_fills_neutral_defaults() {
        let home = FakeHome::new("engine-ctx-");
        let ctx = ctx(&home);
        assert!(ctx.ui.is_none() && ctx.log.is_none());
        assert_eq!(ctx.app_version, DEFAULT_APP_VERSION);
        assert!((ctx.default_wine)().is_none());
        assert!((ctx.crossover_bin_dir)().await.is_none());
        // The monitor's first reading is "not yet probed", which behaves as not online.
        assert!(!ctx.is_online());
        // A context the monitor never reported to is offline when not online: no window.
        assert!(ctx.known_offline());
        ctx.set_online(true);
        assert!(ctx.is_online());
        assert!(!ctx.known_offline());
        // NoDxvk installs nothing; the null emitter swallows a push; the empty catalog answers the
        // inline default.
        assert!(!ctx.dxvk.install_remove(request()).await);
        ctx.emitter.emit("gameStatusUpdate", Vec::new());
        assert_eq!(
            ctx.i18n
                .t("none.such", "inline default", &serde_json::Map::new()),
            "inline default"
        );
    }

    #[tokio::test]
    async fn a_context_hands_out_its_weak_handle_only_once_shared() {
        let home = FakeHome::new("engine-ctx-");
        let ctx = ctx(&home);
        assert!(ctx.weak().is_none());
        let shared = ctx.share();
        let weak = shared.weak().unwrap();
        assert!(Arc::ptr_eq(&weak.upgrade().unwrap(), &shared));
        // The handle is weak: it does not keep the context alive.
        drop(shared);
        assert!(weak.upgrade().is_none());
    }

    #[tokio::test]
    async fn the_with_methods_swap_in_the_scripted_seams() {
        let home = FakeHome::new("engine-ctx-");
        let emitter = Arc::new(RecordingEmitter::new());
        let ui = Arc::new(RecordingUi::new());
        let log = Arc::new(RecordingLog::new());
        let dxvk = Arc::new(ScriptedDxvk::new(&[true]));
        let runner = Arc::new(
            crate::testing::ScriptedSpecRunner::new(Vec::new()).on_program(
                "wine",
                SpecOutput {
                    code: Some(0),
                    ..SpecOutput::default()
                },
            ),
        );
        let ctx = ctx(&home)
            .with_emitter(emitter.clone())
            .with_ui(ui.clone())
            .with_log(log.clone())
            .with_dxvk(dxvk.clone())
            .with_proc(runner.clone())
            .with_app_version("0.11.0");

        ctx.emitter.emit("c", vec![serde_json::json!(1)]);
        ctx.ui.as_ref().unwrap().raise_main_window();
        ctx.log.as_ref().unwrap().info("line");
        assert!(ctx.dxvk.install_remove(request()).await);
        let run = ctx.proc.run(ProcSpec::new("t", "wine"), None).await;

        assert_eq!(emitter.pushed().len(), 1);
        assert_eq!(ui.events().len(), 1);
        assert_eq!(log.lines().len(), 1);
        assert_eq!(dxvk.requests().len(), 1);
        assert_eq!(run.code, Some(0));
        assert_eq!(ctx.app_version, "0.11.0");
    }

    #[tokio::test]
    async fn the_wine_and_crossover_hooks_are_replaced_by_the_shells() {
        let home = FakeHome::new("engine-ctx-");
        let ctx = ctx(&home)
            .with_default_wine(Arc::new(|| {
                Some(WineInstallationView {
                    bin: "/usr/bin/wine".to_string(),
                    name: "wine".to_string(),
                    kind: "wine".to_string(),
                    lib: None,
                    lib32: None,
                    wineserver: Some("/usr/bin/wineserver".to_string()),
                })
            }))
            .with_crossover_bin_dir(Arc::new(|| Box::pin(async { Some("/cx/bin".to_string()) })));
        let wine = (ctx.default_wine)().unwrap();
        assert_eq!(
            serde_json::to_value(&wine).unwrap(),
            serde_json::json!({
                "bin": "/usr/bin/wine",
                "name": "wine",
                "type": "wine",
                "wineserver": "/usr/bin/wineserver"
            })
        );
        assert_eq!((ctx.crossover_bin_dir)().await.as_deref(), Some("/cx/bin"));
    }

    #[tokio::test]
    async fn the_default_fetch_is_built_lazily_and_a_replay_can_replace_it() {
        let home = FakeHome::new("engine-ctx-");
        // Building a context made no client and no request: a bad scheme only fails when used.
        let ctx = ctx(&home);
        let error = ctx
            .fetch
            .get(FetchRequest::get("not a url"))
            .await
            .unwrap_err();
        assert_eq!(error, crate::fetch::FetchError::Network);
    }
}
