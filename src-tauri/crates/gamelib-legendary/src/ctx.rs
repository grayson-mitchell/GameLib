//! What every legendary op is handed: the launch context (and through it the engine, wine, known-fix and
//! information contexts), the on-disk layout of legendary's config directory and the platform. The crate reads
//! no environment variable and no profile path of its own: the shell or the CLI hands the roots and the snap
//! fact in, and building a context spawns nothing and waits on nothing (D-17).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::login_window::{LoginWindow, NoLoginWindow};
use gamelib_engine::fetch::FetchRequest;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::move_install::{LaunchMover, MoveSpawner};
use gamelib_launch::runner::spawn_async::{spawn_async, SpawnAsyncArgs};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use indexmap::{IndexMap, IndexSet};
use tokio::sync::watch;

use crate::game::save_path::{LaunchSavePathWine, SavePathWine};
use crate::mirror::MirrorShared;
use crate::parse::progress::ProgressState;
use crate::runner::{CallRunnerSeam, EpicStatus, LaunchEpicStatus, LegendaryRunner, SeamFuture};

/// The host operating system, handed in by the caller (no `cfg!` of this crate's own decides behaviour).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Linux,
}

/// The Legendary on-disk locations, derived from the boot's roots exactly as the TypeScript
/// `deriveLegendaryPaths` and the EOS overlay module do (`legendary/constants.ts`, `eos_overlay/eos_overlay.ts`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendaryPaths {
    /// `<appFolder>/legendaryConfig/legendary`, or `<XDG_CONFIG_HOME>/legendary` under snap.
    pub config_dir: PathBuf,
    /// `<config>/user.json`: its existence is the signed-in test.
    pub user_json: PathBuf,
    /// `<config>/installed.json`.
    pub installed_json: PathBuf,
    /// `<config>/third-party-installed.json`.
    pub third_party_installed_json: PathBuf,
    /// `<config>/metadata`.
    pub metadata_dir: PathBuf,
    /// `<config>/assets.json`.
    pub assets_json: PathBuf,
    /// `<config>/overlay_version.json`.
    pub overlay_version_json: PathBuf,
    /// `<config>/overlay_install.json`.
    pub overlay_install_json: PathBuf,
    /// `<toolsPath>/redist/legendary`.
    pub redist_dir: PathBuf,
    /// The default EOS overlay install path, `<toolsPath>/eos_overlay`.
    pub default_eos_overlay_dir: PathBuf,
    /// The Epic Games Launcher's manifests folder, `C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests`: the
    /// EGL sync creates it on Windows when it is absent. A fixed place on Windows, never read on another host; a
    /// test points it into the profile.
    pub egl_manifests_dir: PathBuf,
}

impl LegendaryPaths {
    /// Derives the layout. `snap_config_home` is `Some(<XDG_CONFIG_HOME>)` when the shell says it runs under
    /// snap (the config directory then lives under it), `None` otherwise.
    pub fn derive(
        app_folder: &Path,
        tools_path: &Path,
        snap_config_home: Option<PathBuf>,
    ) -> LegendaryPaths {
        let config_dir = match snap_config_home {
            Some(home) => home.join("legendary"),
            None => app_folder.join("legendaryConfig").join("legendary"),
        };
        LegendaryPaths {
            user_json: config_dir.join("user.json"),
            installed_json: config_dir.join("installed.json"),
            third_party_installed_json: config_dir.join("third-party-installed.json"),
            metadata_dir: config_dir.join("metadata"),
            assets_json: config_dir.join("assets.json"),
            overlay_version_json: config_dir.join("overlay_version.json"),
            overlay_install_json: config_dir.join("overlay_install.json"),
            redist_dir: tools_path.join("redist").join("legendary"),
            default_eos_overlay_dir: tools_path.join("eos_overlay"),
            egl_manifests_dir: PathBuf::from(
                "C:\\ProgramData\\Epic\\EpicGamesLauncher\\Data\\Manifests",
            ),
            config_dir,
        }
    }
}

/// The in-memory library, the TypeScript `legendaryRuntime.libraryState`: the account set, the loaded library
/// and the installed map, each in insertion order like the JavaScript `Set` and `Map` they copy (a re-insert
/// keeps the first position and takes the new value, a delete closes the gap).
///
/// The values are the store crate's ordered [`Json`], so a `LegendaryGameInfo` keeps the key order of the TS
/// object literal and a number keeps its JS text. An `undefined` field of the TS is an absent key here.
#[derive(Debug, Default)]
pub struct LibraryState {
    /// `allGames`: the app names of `metadata/*.json`, in the order `loadGamesInAccount` read them.
    pub all_games: IndexSet<String>,
    /// `library`: the `LegendaryGameInfo` of every game `loadFile` loaded, by app name.
    pub library: IndexMap<String, Json>,
    /// `installedGames`: `installed.json` entries in file order, then the third-party entries.
    pub installed_games: IndexMap<String, Json>,
    /// The owner revision: every write that changed the state moves it by one, in [`crate::mirror::commit`], the
    /// one place a writer ends (91.1-14). The mirror's frames and the snapshot carry it.
    pub rev: u64,
}

/// What installing an EA or Ubisoft title needs from outside: fetching the launcher's installer, checking who signed
/// it and running it.
/// The production seam is [`LaunchInstaller`] (the engine's one `Fetch` download and `gamelib-launch`'s spawn-async
/// port, a `Helper` child); a test replaces it with a scripted one. A failure is a fixed category, never an OS text,
/// a URL or a path.
pub trait ThirdPartyInstaller: Send + Sync {
    /// Downloads `url` to `dest` (its folder exists). The engine's `Fetch::download` writes `<dest>.part` and
    /// renames it over `dest` only when complete, so `dest` never holds a half file.
    fn download<'a>(&'a self, url: &'a str, dest: &'a Path) -> SeamFuture<'a, Result<(), String>>;

    /// The Authenticode signer of `program` once Windows has verified its signature and chain, as the leaf
    /// certificate's simple display name. `Err` is a fixed category: `unsigned` (no signature, a broken one, or a
    /// chain Windows does not trust) or `unchecked` (the check could not run, which is every host but Windows).
    fn signer<'a>(&'a self, program: &'a Path) -> SeamFuture<'a, Result<String, String>>;

    /// Runs the installer to its end and answers its exit code (`None` for a run a signal, a timeout or a
    /// cancellation ended). `Err` when the program could not be started.
    fn run<'a>(
        &'a self,
        program: &'a Path,
        args: &'a [String],
    ) -> SeamFuture<'a, Result<Option<i32>, String>>;
}

/// The production installer seam.
pub struct LaunchInstaller {
    launch: Arc<LaunchCtx>,
}

impl LaunchInstaller {
    pub fn new(launch: Arc<LaunchCtx>) -> LaunchInstaller {
        LaunchInstaller { launch }
    }
}

impl ThirdPartyInstaller for LaunchInstaller {
    fn download<'a>(&'a self, url: &'a str, dest: &'a Path) -> SeamFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let engine = &self.launch.engine;
            // Ended by the app shutdown like every other helper of the crate.
            let cancel = engine.shutdown.token().child_token();
            engine
                .fetch
                .download(FetchRequest::get(url), dest, &|_| {}, cancel)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }

    #[cfg(windows)]
    fn signer<'a>(&'a self, program: &'a Path) -> SeamFuture<'a, Result<String, String>> {
        let program = program.to_path_buf();
        Box::pin(async move {
            // It hashes the whole file (Ubisoft's is about 263 MB). No `Registrant`, on purpose: bounded work the op
            // awaits, with no child process (Rust shutdown contract, rule 2).
            let checked = tokio::task::spawn_blocking(move || {
                crate::game::signature::authenticode_signer(&program)
            });
            match checked.await {
                Ok(signer) => signer.map_err(str::to_string),
                Err(_) => Err("unchecked".to_string()),
            }
        })
    }

    #[cfg(not(windows))]
    fn signer<'a>(&'a self, _program: &'a Path) -> SeamFuture<'a, Result<String, String>> {
        // Fails closed: nothing is verified here, so nothing is run on the strength of it.
        Box::pin(async { Err("unchecked".to_string()) })
    }

    fn run<'a>(
        &'a self,
        program: &'a Path,
        args: &'a [String],
    ) -> SeamFuture<'a, Result<Option<i32>, String>> {
        Box::pin(async move {
            let call = SpawnAsyncArgs {
                stream_id: String::new(),
                command: program.to_string_lossy().into_owned(),
                args: args.to_vec(),
                cwd: None,
                env: None,
                timeout_ms: None,
                windows_hide: false,
                observe: false,
            };
            match spawn_async(&self.launch, call, Arc::new(NullSink)).await {
                Ok(result) => Ok(result.code),
                // The spawn seam's text is the OS's, and can name the installer's path.
                Err(_) => Err("could-not-start".to_string()),
            }
        })
    }
}

/// What the EOS overlay's Wine prefix lookup reads from one game's settings (`getGame(app).getSettings()`:
/// `winePrefix` and `wineVersion.type`). The settings merge is the shell's (91.1, D-24); the crate asks through
/// [`GameSettingsSource`] and holds no settings reader of its own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GameWineSettings {
    /// `winePrefix`, when the game has one (a setting that is not a string is none).
    pub wine_prefix: Option<String>,
    /// Whether `wineVersion.type === 'proton'` (a proton prefix is the `pfx` folder under `winePrefix`). `None` when
    /// the game has no `wineVersion` at all: the TS reads `.type` of `undefined` there and throws.
    pub proton: Option<bool>,
}

/// The per-game settings a Linux prefix lookup needs, without Tauri (D-07). The default, [`NoGameSettings`], answers
/// unavailable, which the Linux path reports as the fixed `<op>:settings-unavailable`; the shell fills the seam over
/// the 91.1 settings merge with no architectural change.
pub trait GameSettingsSource: Send + Sync {
    /// The wine facts of `app_name`'s settings, `None` when the settings cannot be read here.
    fn wine_settings(&self, app_name: &str) -> Option<GameWineSettings>;

    /// Whether the default Wine (what a game with no `wineVersion` of its own runs under) is a Proton. The TS threw on such a game; the
    /// lookup asks here instead (91.2 D-54). The default answer is a plain Wine, which is what the factory default is; the shell reads
    /// the global setting. `None` when the seam cannot say.
    fn default_wine_is_proton(&self) -> Option<bool> {
        Some(false)
    }
}

/// The default settings seam: no settings are available.
pub struct NoGameSettings;

impl GameSettingsSource for NoGameSettings {
    fn wine_settings(&self, _app_name: &str) -> Option<GameWineSettings> {
        None
    }
}

/// A native Mac build's architecture verdict (`'32' | '64'` of `backend/macArch/recovery.ts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacArchVerdict {
    /// An i386-only binary: unrunnable on a current macOS.
    Bits32,
    /// A binary with an x86_64 or arm64 slice.
    Bits64,
}

impl MacArchVerdict {
    /// The text the stores and the renderer carry.
    pub fn as_str(self) -> &'static str {
        match self {
            MacArchVerdict::Bits32 => "32",
            MacArchVerdict::Bits64 => "64",
        }
    }

    /// The verdict a text names, none for anything but `"32"` and `"64"`.
    pub fn parse(text: &str) -> Option<MacArchVerdict> {
        match text {
            "32" => Some(MacArchVerdict::Bits32),
            "64" => Some(MacArchVerdict::Bits64),
            _ => None,
        }
    }
}

/// What the Mac arch sweep asks of the machine: the verdict of one installed native build. The TypeScript did it in
/// `checkInstalledMacArch` (find the Mach-O binaries under the install path, `lipo -archs` each, `file` as the
/// fallback, `verdictFromArchs`); the production probe belongs to the shell (it runs the tools through `gamelib-proc`,
/// each bounded) and is not in this crate. The default, [`NoMacArchProbe`], is never asked: the sweep does nothing
/// until the shell installs one, as a login window's calls answer `no-window` until it installs its own.
///
/// A probe is total: it answers `None` for an inconclusive run (no binary found, a tool that failed or timed out), and
/// never a `32` verdict on a failure (T-18-03-03, the false-flag-safe rule of the TS).
pub trait MacArchProbe: Send + Sync {
    /// The verdict of `app_name`'s build installed at `install_path` with launch `executable`.
    fn verdict<'a>(
        &'a self,
        app_name: &'a str,
        install_path: &'a str,
        executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>>;
}

/// The default probe seam: no probe is installed.
pub struct NoMacArchProbe;

impl MacArchProbe for NoMacArchProbe {
    fn verdict<'a>(
        &'a self,
        _app_name: &'a str,
        _install_path: &'a str,
        _executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>> {
        Box::pin(async { None })
    }
}

/// The parser state of each title's install or update progress, by app name: the TS game instance holds it, so it
/// outlives a run (the quirks 91-07 filed: a run that stopped part way leaves its pending fields for the next).
pub type ProgressStates = Arc<Mutex<HashMap<String, ProgressState>>>;

/// The `legendary info` reads in flight (quick 261220-gss): the single flight of
/// [`crate::library::get_install_info_bounded`].
#[derive(Default)]
pub(crate) struct InstallInfoFlights {
    /// The serial of the next flight, so a leader removes only its own entry.
    pub(crate) next_serial: u64,
    /// By (app name, install platform).
    pub(crate) by_key: HashMap<(String, String), InstallInfoFlight>,
}

/// One flight: who leads it and where its answer arrives. A channel that closes with no value means the leader was
/// dropped.
pub(crate) struct InstallInfoFlight {
    pub(crate) serial: u64,
    pub(crate) result: watch::Receiver<Option<Result<Json, String>>>,
}

/// The shell (or the CLI) builds one `LegendaryCtx` and every op takes `&LegendaryCtx`.
#[derive(Clone)]
pub struct LegendaryCtx {
    /// The one launch context: runner calls through it share its abort table and shutdown token.
    pub launch: Arc<LaunchCtx>,
    /// Where legendary's files live.
    pub paths: LegendaryPaths,
    /// The host operating system.
    pub platform: Platform,
    /// Whether the shell runs under snap (the config directory then comes from `XDG_CONFIG_HOME`).
    pub snap: bool,
    /// The in-memory library, shared by every clone of this context (one library per boot, like the TS
    /// runtime state). Reach it through [`LegendaryCtx::library`].
    library: Arc<Mutex<LibraryState>>,
    /// The frame queue behind the library's writes (91.1-14), shared by every clone like the library it serves.
    mirror: Arc<MirrorShared>,
    /// The one seam every legendary run goes through (D-17): [`CallRunnerSeam`] over the shared runner unless a
    /// test replaces it. Reach it through [`LegendaryCtx::runner`].
    runner: Arc<dyn LegendaryRunner>,
    /// The Epic status check the runner-backed reads ask: the launch crate's one check unless a test replaces it.
    epic: Arc<dyn EpicStatus>,
    /// The EA and Ubisoft installer seam: [`LaunchInstaller`] unless a test replaces it.
    installer: Arc<dyn ThirdPartyInstaller>,
    /// The install mover's seam (rsync, mv, robocopy and the guarded delete of the old folder):
    /// [`LaunchMover`] unless a test replaces it.
    mover: Arc<dyn MoveSpawner>,
    /// The Wine facts of the default save path run (the prefix check and the Wine environment of a title that is not
    /// native): [`LaunchSavePathWine`] unless a test replaces it.
    save_path_wine: Arc<dyn SavePathWine>,
    /// The per-title progress parser state, shared by every clone of this context.
    progress: ProgressStates,
    /// The per-game settings the Linux EOS prefix lookup asks: [`NoGameSettings`] until the shell fills it (D-24).
    game_settings: Arc<dyn GameSettingsSource>,
    /// The shell's login window seam (cookie and storage ops on Epic's origins): [`NoLoginWindow`] until the shell
    /// installs its own (91.1-09), which makes every window call answer `no-window`.
    login_window: Arc<dyn LoginWindow>,
    /// Whether a window was installed (`getLoginWindowSeamOrThrow` throws when none is): a wipe step fails at its start
    /// when it was not, before any window call.
    login_window_installed: bool,
    /// The Mac arch sweep's probe: [`NoMacArchProbe`] until the shell installs its own (91.1-14).
    mac_arch_probe: Arc<dyn MacArchProbe>,
    /// Whether a probe was installed: the sweep does not even list candidates when none was.
    mac_arch_probe_installed: bool,
    /// The app names of the 32-bit verdict frames held until the sidecar's READY (91.2-36, WR-30), shared by every clone like
    /// the library. `None` sends a frame at once (the default: tests, the CLI, the install-time check after READY);
    /// `Some(list)` is the shell's boot-to-READY window, in which [`LegendaryCtx::with_sidecar_frames_held`] has the frames
    /// wait for [`crate::library::release_held_sidecar_frames`].
    held_sidecar_frames: Arc<Mutex<Option<Vec<String>>>>,
    /// The install-info reads in flight, shared by every clone like the library: callers for one (app name,
    /// install platform) share one run, and a waiter whose leader was dropped runs itself (quick 261220-gss).
    install_info_flights: Arc<Mutex<InstallInfoFlights>>,
    /// The runtime's own user agent string (`appInfo.userAgentFallback`), from which the plain Chrome user agent a
    /// login window is given is derived.
    user_agent_fallback: String,
}

/// The runtime user agent a context holds until the shell hands the real one in: the platform token of the host and a
/// Chrome token, no `Electron/x.y.z`.
fn default_user_agent_fallback(platform: Platform) -> String {
    let token = match platform {
        Platform::Mac => "Macintosh; Intel Mac OS X 10_15_7",
        Platform::Windows => "Windows NT 10.0; Win64; x64",
        Platform::Linux => "X11; Linux x86_64",
    };
    format!("Mozilla/5.0 ({token}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.7444.52 Safari/537.36")
}

impl LegendaryCtx {
    /// Holds what it is given. Spawns no process and waits on nothing (D-17).
    pub fn new(
        launch: Arc<LaunchCtx>,
        paths: LegendaryPaths,
        platform: Platform,
        snap: bool,
    ) -> LegendaryCtx {
        let runner: Arc<dyn LegendaryRunner> = Arc::new(CallRunnerSeam::new(launch.clone()));
        let epic: Arc<dyn EpicStatus> = Arc::new(LaunchEpicStatus::new(launch.clone()));
        let installer: Arc<dyn ThirdPartyInstaller> =
            Arc::new(LaunchInstaller::new(launch.clone()));
        let mover: Arc<dyn MoveSpawner> = Arc::new(LaunchMover::new(launch.clone()));
        let save_path_wine: Arc<dyn SavePathWine> =
            Arc::new(LaunchSavePathWine::new(launch.clone()));
        let library = Arc::new(Mutex::new(LibraryState::default()));
        LegendaryCtx {
            launch,
            paths,
            platform,
            snap,
            mirror: Arc::new(MirrorShared::new(library.clone())),
            library,
            runner,
            epic,
            installer,
            mover,
            save_path_wine,
            progress: Arc::new(Mutex::new(HashMap::new())),
            game_settings: Arc::new(NoGameSettings),
            login_window: Arc::new(NoLoginWindow),
            login_window_installed: false,
            mac_arch_probe: Arc::new(NoMacArchProbe),
            mac_arch_probe_installed: false,
            held_sidecar_frames: Arc::new(Mutex::new(None)),
            install_info_flights: Arc::default(),
            user_agent_fallback: default_user_agent_fallback(platform),
        }
    }

    /// The runner seam: every legendary command is run through it.
    pub fn runner(&self) -> &dyn LegendaryRunner {
        self.runner.as_ref()
    }

    /// The Epic status check (`isEpicServiceOffline` for the Epic Games Store).
    pub fn epic(&self) -> &dyn EpicStatus {
        self.epic.as_ref()
    }

    /// The EA and Ubisoft installer seam.
    pub fn installer(&self) -> &dyn ThirdPartyInstaller {
        self.installer.as_ref()
    }

    /// The install mover's seam.
    pub fn mover(&self) -> &dyn MoveSpawner {
        self.mover.as_ref()
    }

    /// The Wine seam of the default save path run.
    pub fn save_path_wine(&self) -> &dyn SavePathWine {
        self.save_path_wine.as_ref()
    }

    /// The per-game settings seam (the Linux EOS prefix lookup).
    pub fn game_settings(&self) -> &dyn GameSettingsSource {
        self.game_settings.as_ref()
    }

    /// Fills the per-game settings seam (the shell, over the 91.1 settings merge; a scripted source in a test).
    pub fn with_game_settings(mut self, settings: Arc<dyn GameSettingsSource>) -> LegendaryCtx {
        self.game_settings = settings;
        self
    }

    /// The shell's login window seam (the sign-out wipe).
    pub fn login_window(&self) -> &dyn LoginWindow {
        self.login_window.as_ref()
    }

    /// Whether the shell (or a test) installed a login window.
    pub fn has_login_window(&self) -> bool {
        self.login_window_installed
    }

    /// Fills the login window seam (the shell, over its Rust-owned login windows; a recording window in a test).
    pub fn with_login_window(mut self, window: Arc<dyn LoginWindow>) -> LegendaryCtx {
        self.login_window = window;
        self.login_window_installed = true;
        self
    }

    /// The Mac arch sweep's probe.
    pub fn mac_arch_probe(&self) -> &dyn MacArchProbe {
        self.mac_arch_probe.as_ref()
    }

    /// Whether the shell (or a test) installed a probe.
    pub fn has_mac_arch_probe(&self) -> bool {
        self.mac_arch_probe_installed
    }

    /// Fills the Mac arch probe seam (the shell, over `gamelib-proc`; a scripted probe in a test).
    pub fn with_mac_arch_probe(mut self, probe: Arc<dyn MacArchProbe>) -> LegendaryCtx {
        self.mac_arch_probe = probe;
        self.mac_arch_probe_installed = true;
        self
    }

    /// Holds the one-way sidecar frames this context produces (today the 32-bit Mac arch verdict frame) until
    /// [`crate::library::release_held_sidecar_frames`] runs at the sidecar's READY (91.2-36, WR-30): the shell starts the boot
    /// sweep before it spawns the sidecar, so a frame sent in that gap goes nowhere. Build the context held only in the
    /// shell, before it is cloned: a context built without this sends at once.
    pub fn with_sidecar_frames_held(mut self) -> LegendaryCtx {
        self.held_sidecar_frames = Arc::new(Mutex::new(Some(Vec::new())));
        self
    }

    /// The held-frames list (see [`LegendaryCtx::with_sidecar_frames_held`]); a poisoned lock is read through.
    pub(crate) fn held_sidecar_frames(&self) -> MutexGuard<'_, Option<Vec<String>>> {
        self.held_sidecar_frames
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// The install-info flight table; a poisoned lock is read through. Never hold the guard across an await.
    pub(crate) fn install_info_flights(&self) -> MutexGuard<'_, InstallInfoFlights> {
        self.install_info_flights
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// The runtime's user agent string.
    pub fn user_agent_fallback(&self) -> &str {
        &self.user_agent_fallback
    }

    /// Hands in the runtime's own user agent string (`appInfo.userAgentFallback`).
    pub fn with_user_agent_fallback(mut self, user_agent: String) -> LegendaryCtx {
        self.user_agent_fallback = user_agent;
        self
    }

    /// The progress parser states, by app name.
    pub fn progress(&self) -> &ProgressStates {
        &self.progress
    }

    /// Replaces the installer seam (a scripted installer).
    #[cfg(feature = "testing")]
    pub fn with_installer(mut self, installer: Arc<dyn ThirdPartyInstaller>) -> LegendaryCtx {
        self.installer = installer;
        self
    }

    /// Replaces the install mover's seam (a scripted mover).
    #[cfg(feature = "testing")]
    pub fn with_mover(mut self, mover: Arc<dyn MoveSpawner>) -> LegendaryCtx {
        self.mover = mover;
        self
    }

    /// Replaces the default save path run's Wine seam (a scripted prefix check and environment).
    #[cfg(feature = "testing")]
    pub fn with_save_path_wine(mut self, wine: Arc<dyn SavePathWine>) -> LegendaryCtx {
        self.save_path_wine = wine;
        self
    }

    /// Replaces the runner seam (a scripted replay of a recorded transcript).
    #[cfg(feature = "testing")]
    pub fn with_runner(mut self, runner: Arc<dyn LegendaryRunner>) -> LegendaryCtx {
        self.runner = runner;
        self
    }

    /// Replaces the Epic status check (a scripted answer).
    #[cfg(feature = "testing")]
    pub fn with_epic_status(mut self, epic: Arc<dyn EpicStatus>) -> LegendaryCtx {
        self.epic = epic;
        self
    }

    /// The in-memory library, locked. A panic while it was held does not make it unreadable (the data is
    /// plain maps, so a half-finished update is still a coherent library).
    pub fn library(&self) -> MutexGuard<'_, LibraryState> {
        self.library.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The mirror's frame queue (see [`crate::mirror`]).
    pub(crate) fn mirror(&self) -> &Arc<MirrorShared> {
        &self.mirror
    }

    /// A line for `gamelib.log` under the `Legendary` prefix. The text is fixed: an op name, an app name or a
    /// failure category, never a path, a URL or a JavaScript error text (Prohibition 1).
    pub fn log(&self, level: Level, message: &str) {
        self.log_as(Prefix::Legendary, level, message);
    }

    /// [`LegendaryCtx::log`] under another prefix, where the TypeScript logged under one (`Backend` for the Epic
    /// status warnings, none for the install info retry).
    pub fn log_as(&self, prefix: Prefix, level: Level, message: &str) {
        self.launch.log_sink.general(prefix, level, message);
    }
}
