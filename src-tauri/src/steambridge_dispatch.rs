//! The Steam bridge install path in the shell (Phase 95, 95-01): the production ports under
//! `gamelib-steambridge` and the `steambridge_*` rustInvoke channels.
//!
//! [`install_steambridge`] builds the one [`BridgeCtx`] at boot over the production ports and installs it
//! (`gamelib_steambridge::install`). Boot does no I/O: the user home and the two built shim paths are plain
//! facts, and the `.bridge` store reads the 89 owner on first use. A channel before the boot answers
//! `steambridge:not-ready`, never a TS path.
//!
//! Each handler runs on the rustInvoke worker thread (a plain thread, never a tokio one). A handler decodes
//! the generated Args first, then the crate decodes again, strictly (`gamelib_steambridge::ops`).
//!
//! The crate never calls TS (D-03): there is no reverse channel from here into the sidecar for bridge work.
//!
//! T-28-04: no handler logs an argument, a path or a record. A handler logs its channel and its outcome word
//! only.

use super::*;
use gamelib_core::shutdown::global;
use gamelib_steambridge::helper::ports::{
    HelperClock, HelperCtx, HelperLibrary, NoticeSeq, OfflineChoice, Slept, SteamApiPin,
    SteamWaitSchedule,
};
use gamelib_steambridge::helper::probe::TcpHelperProbe;
use gamelib_steambridge::install::ports::{FixReporter, InstallPollOps, Notifier};
use gamelib_steambridge::install::InstallCtx;
use gamelib_steambridge::maintenance::MaintenanceCtx;
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, BridgePaths};
use gamelib_steambridge::prod::{
    CatalogCopies, InProcessRedistDownload, InProcessScans, InProcessSteps, KnownFixRedistOptIn,
    OwnerBridgeStore, OwnerInstallLibrary, OwnerMaintenanceLibrary, ProcHelperSpawner,
    ProcWineRunner, SteaminstallDepot, SteaminstallMaintenance,
};
use gamelib_steambridge::redist::RedistCtx;
use gamelib_steaminstall::ports::{Frontend, HelperRun, Opener};
use gamelib_steaminstall::prod::ServicesInstallCm;
use gamelib_steamlib::owner::{KnownFixOp, KnownFixReport};
use gamelib_steampoll::host::{Notification, NotifyText};
use gamelib_steampoll::profile::SidecarProfile;
use std::path::{Path, PathBuf};

/// The `arch` directory the built shims sit under: the TS `process.arch`.
fn bridge_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        std::env::consts::ARCH
    }
}

/// A built bridge shim (`builtBridgeShimPath` / `builtBridgeShim64Path`:
/// `<public>/bin/<arch>/darwin/<file>`). No file is touched.
fn built_bridge_shim(app: &AppHandle, file: &str) -> PathBuf {
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    app_root
        .join(asset_dir)
        .join("bin")
        .join(bridge_arch())
        .join("darwin")
        .join(file)
}

/// The context over `home` and the two built shim paths. Pure: no file is touched and nothing is read.
fn bridge_ctx(home: &Path, built_shim86: PathBuf, built_shim64: PathBuf) -> BridgeCtx {
    BridgeCtx {
        store: Arc::new(OwnerBridgeStore),
        paths: BridgePaths {
            user_home: home.to_path_buf(),
            built_shim86,
            built_shim64,
        },
        // 95-07: the PE scans run in process (D-17), and the CM is the install crate's services port: both are
        // plain handles, nothing is opened or read until an op uses them, and no op opens a new logon.
        scans: Arc::new(InProcessScans),
        cm: Arc::new(ServicesInstallCm),
        // G-95-2: every op registers `steambridge` with the app-wide shutdown, so an exit drain waits for it.
        shutdown: global().clone(),
    }
}

/// The engine's string ops (the bridge session end: `engine_bottle_kill_wineserver`,
/// `engine_bottle_reap_survivors`, `engine_cx_resolve_bin_dir`) over the installed engine context. The ops run
/// on the dispatcher's worker thread, so `dispatch_sync` drives them (the `LaunchEngine` shape).
struct ShellBridgeEngine;

impl BridgeEngine for ShellBridgeEngine {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let engine = engine_dispatch::engine_ctx().ok_or_else(|| format!("{op}:not-ready"))?;
        gamelib_engine::dispatch_sync(op, &[args], engine)
    }
}

/// The shared redist cache's `steamapps` directory (`<userData>/steam_store/sharedRedist/steamapps`;
/// `steamSupportPath` is `join(userData, 'steam_store')`, appPaths.ts:155). No file is touched.
fn shared_redist_cache_dir(user_data: &Path) -> PathBuf {
    user_data
        .join("steam_store")
        .join("sharedRedist")
        .join("steamapps")
}

/// `darwin`, `linux` or `win32`, as the install crate's context names the platform.
fn bridge_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else {
        "linux"
    }
}

/// The redist runner's context over `home`, `user_data` and a frontend (95.1-03). Pure: every port is a handle
/// that does nothing until an op uses it, no file is touched and nothing is read. The wine step runs over the
/// shell's installed wine context and the host facts `wine_run_host` reads at the call, and the known-fix
/// opt-in over the shell's known-fix context.
fn redist_ctx(frontend: Arc<dyn Frontend>, home: &Path, user_data: &Path) -> RedistCtx {
    RedistCtx {
        wine: Arc::new(ProcWineRunner::new(
            || wine_dispatch::wine_ctx().cloned(),
            || serde_json::from_value(wine_dispatch::wine_run_host()).unwrap_or_default(),
        )),
        engine: Arc::new(ShellBridgeEngine),
        download: Arc::new(InProcessRedistDownload),
        opt_in: Arc::new(KnownFixRedistOptIn::new(|| {
            knownfix_dispatch::knownfix_ctx().cloned()
        })),
        frontend,
        clock: Arc::new(gamelib_core::clock::SystemClock),
        cache_steamapps_dir: shared_redist_cache_dir(user_data),
        user_home: home.to_path_buf(),
        platform: bridge_platform(),
        // The redist ops register with the app-wide shutdown, like every bridge op (G-95-2).
        shutdown: global().clone(),
    }
}

/// The steampoll ops the bridge install reaches by name (`steampoll_bridge_finalized`, `steampoll_install_stop`),
/// over `gamelib_steampoll::dispatch`. A `Null` argument is no argument.
struct ShellInstallPoll;

impl InstallPollOps for ShellInstallPoll {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let args = if args.is_null() {
            Vec::new()
        } else {
            vec![args]
        };
        gamelib_steampoll::dispatch(op, &args)
    }
}

/// The known-fix report for a CEG title. Whether it leaves the machine is `shareDetectedFixes`, read fresh by
/// `report_known_fix` at each report (T-95.2-08, T-89-17): the report carries the app id, key, op and detector
/// only, and a user who does not share detected fixes sends nothing.
struct ShellFixReporter;

impl FixReporter for ShellFixReporter {
    fn report_ceg(&self, app_id: &str) {
        steamlib_dispatch::report_known_fix(&KnownFixReport {
            app_id: app_id.to_string(),
            key: "drm",
            op: KnownFixOp::Add,
            detector: "ceg",
        });
    }
}

/// The install's one toast, rendered through the catalogue for the user's language like every other shell
/// toast (`show_translated_notification`): the title as given, the body from its key with the English default.
///
/// The TypeScript `notify()` skipped the toast on Steam Deck game mode; the shell's `show_notification` has no
/// such skip, and none is added here: the install op answers `not-macos` off macOS (95.2-06), and Steam Deck
/// game mode is a Linux gamescope session, so it never reaches this notifier (research OD-F, A7).
struct ShellInstallNotifier {
    app: AppHandle,
    profile: Option<SidecarProfile>,
    locales_dir: PathBuf,
}

impl ShellInstallNotifier {
    /// A handle: builds the profile from the environment and the locales path, reads and shows nothing.
    fn new(app: &AppHandle) -> ShellInstallNotifier {
        let (app_root, asset_dir) = app_root_and_asset_dir(app);
        ShellInstallNotifier {
            app: app.clone(),
            profile: SidecarProfile::current(),
            locales_dir: app_root.join(asset_dir).join("locales"),
        }
    }
}

impl Notifier for ShellInstallNotifier {
    fn notify(&self, title: &str, body_key: &'static str, body_default: &'static str) {
        let Some(profile) = &self.profile else {
            return;
        };
        show_translated_notification(
            &self.app,
            profile,
            &self.locales_dir,
            Notification {
                title: NotifyText::Literal(title.to_string()),
                body: NotifyText::Key {
                    key: body_key.to_string(),
                    default: body_default.to_string(),
                    params: serde_json::Map::new(),
                },
            },
        );
    }
}

/// The production depot port (95.2-17): `steaminstall_install` in process, on the same per-call context as the
/// `steaminstall_install` channel (`op_ctx`: the installed context with the profile-language catalog), so a
/// classified depot failure renders in the user's language (G-95.2-3, WR-01).
pub(crate) fn depot_port() -> SteaminstallDepot {
    SteaminstallDepot::new(
        Box::new(steaminstall_dispatch::op_ctx),
        Box::new(|| steaminstall_dispatch::op_settings().unwrap_or_default()),
    )
}

/// The production maintenance depot port (95.3-05): the update context, estimate, delta job, verify job and
/// reads in process, on the same per-call context as the `steaminstall_*` channels (`op_ctx`: the installed
/// context with the profile-language catalog, G-95.2-3 / Pitfall 2) and the settings read at the call.
pub(crate) fn maintenance_depot_port() -> SteaminstallMaintenance {
    SteaminstallMaintenance::new(
        Box::new(steaminstall_dispatch::op_ctx),
        Box::new(|| steaminstall_dispatch::op_settings().unwrap_or_default()),
    )
}

/// The maintenance context for the update, verify and uninstall ops (95.3-05). Pure: every port is a handle that
/// does nothing until an op uses it, no file is touched and nothing is read. The depot ports and the copies read
/// the shell's per-call `op_ctx` (the profile-language catalog), never the boot context, so a classified depot
/// failure and every rendered copy are in the user's language wherever the op was started.
fn maintenance_ctx() -> MaintenanceCtx {
    MaintenanceCtx {
        depot: Arc::new(maintenance_depot_port()),
        library: Arc::new(OwnerMaintenanceLibrary),
        copies: Arc::new(CatalogCopies::new(|| {
            steaminstall_dispatch::op_ctx().map(|ctx| ctx.catalog)
        })),
        clock: Arc::new(gamelib_core::clock::SystemClock),
    }
}

/// The install context over `home`, a frontend and a notifier (95.2-05). Pure: every port is a handle that does
/// nothing until the install op uses it, no file is touched and nothing is read. The depot install runs over the
/// shell's per-call install-crate context (the profile-language catalog) and its settings read at the call, the steampoll ops by name, the
/// owner's library, the bridge crate's own resolve, place and redist steps, and the engine's removal.
fn install_ctx(
    frontend: Arc<dyn Frontend>,
    notifier: Arc<dyn Notifier>,
    home: &Path,
) -> InstallCtx {
    InstallCtx {
        depot: Arc::new(depot_port()),
        poll: Arc::new(ShellInstallPoll),
        library: Arc::new(OwnerInstallLibrary),
        steps: Arc::new(InProcessSteps),
        engine: Arc::new(ShellBridgeEngine),
        fixes: Arc::new(ShellFixReporter),
        notifier,
        frontend,
        user_home: home.to_path_buf(),
        platform: bridge_platform(),
        // The install registers with the app-wide shutdown, like every bridge op (G-95-2).
        shutdown: global().clone(),
    }
}

/// The ports Task 2 of 96-13 fills with their production impls. Until then each answers "nothing": no pin, no
/// offline choice, no title, a zero sequence, and a clock that answers `ShuttingDown` at once rather than wait.
/// No op reaches the context before 96-15, so nothing runs over these.
struct BootStandIn;

impl HelperClock for BootStandIn {
    fn now_ms(&self) -> u64 {
        0
    }
    fn sleep(&self, _: u64) -> Slept {
        Slept::ShuttingDown
    }
}

impl SteamApiPin for BootStandIn {
    fn resolve(&self) -> Option<PathBuf> {
        None
    }
}

impl OfflineChoice for BootStandIn {
    fn wants_offline_mode(&self) -> Option<bool> {
        None
    }
}

impl HelperLibrary for BootStandIn {
    fn title(&self, _: &str) -> Option<String> {
        None
    }
}

impl NoticeSeq for BootStandIn {
    fn next(&self) -> f64 {
        0.0
    }
}

/// The helper context (96-13, D-02) over `frontend`, `opener` and `helper_run`. Pure: every port is a handle that
/// does nothing until an op uses it, no file is read, no process starts, no socket opens and the helper runtime
/// is not built (it is built on the first ensure). The spawner is `gamelib-proc` over the app-wide shutdown, the
/// probe a loopback socket opened per probe, the helper binary the guarded bundled path (a lexical check; a file
/// that is not there fails at the first spawn), and the state root `<user_data>/steam-bridge`.
fn helper_ctx_over(
    frontend: Arc<dyn Frontend>,
    opener: Arc<dyn Opener>,
    helper_run: Arc<dyn HelperRun>,
    bundled: Option<&Path>,
    user_data: &Path,
    _home: &Path,
) -> HelperCtx {
    HelperCtx {
        spawner: Arc::new(ProcHelperSpawner::new(global().clone())),
        probe: Arc::new(TcpHelperProbe),
        clock: Arc::new(BootStandIn),
        pin: Arc::new(BootStandIn),
        offline: Arc::new(BootStandIn),
        library: Arc::new(BootStandIn),
        notice_seq: Arc::new(BootStandIn),
        frontend,
        opener,
        helper_run,
        helper_path: steaminstall_dispatch::lexically_guarded_bundled_helper(bundled),
        state_root: user_data.join("steam-bridge"),
        platform: bridge_platform(),
        other_session_check_enabled: Arc::new(|| true),
        steam_wait: SteamWaitSchedule::DEFAULT,
        // The helper's waits and spawns hold the app-wide shutdown, so a quit ends them (D-02).
        shutdown: global().clone(),
        registry: Arc::new(gamelib_steambridge::helper::registry::Registry::new()),
    }
}

/// The helper context over the shell's production ports (96-13). Plain handles only; see [`helper_ctx_over`].
fn helper_ctx(app: &AppHandle, user_data: &Path, home: &Path) -> HelperCtx {
    let bundled = steampoll_dispatch::bundled_bridge_helper_path(app);
    helper_ctx_over(
        Arc::new(steaminstall_dispatch::ShellFrontend::new(app)),
        Arc::new(steaminstall_dispatch::ShellOpener::new(app)),
        Arc::new(steaminstall_dispatch::ShellHelperRun::new(bundled.clone())),
        bundled.as_deref(),
        user_data,
        home,
    )
}

/// Boot (95-01): builds the one bridge context, and from 95.1-03 the one redist context, over the production
/// ports and installs them. Bounded: no file is read or written, no process starts and nothing waits. Call
/// once, beside `install_steamlaunch`. `false` when the bridge context could not be built (the channels then
/// answer `steambridge:not-ready`) or was already installed.
pub(crate) fn install_steambridge(app: &AppHandle, user_data: &Path) -> bool {
    let Some(home) = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|h| !h.is_empty())
    else {
        shell_eprintln!("[shell] steambridge not installed: no home directory");
        return false;
    };
    let ctx = bridge_ctx(
        Path::new(&home),
        built_bridge_shim(app, "steam_api.dll"),
        built_bridge_shim(app, "steam_api64.dll"),
    );
    let installed = gamelib_steambridge::install(Arc::new(ctx));
    let redist = gamelib_steambridge::redist::install(Arc::new(redist_ctx(
        Arc::new(steaminstall_dispatch::ShellFrontend::new(app)),
        Path::new(&home),
        user_data,
    )));
    let install = gamelib_steambridge::install::install(Arc::new(install_ctx(
        Arc::new(steaminstall_dispatch::ShellFrontend::new(app)),
        Arc::new(ShellInstallNotifier::new(app)),
        Path::new(&home),
    )));
    let helper = gamelib_steambridge::helper::install(Arc::new(helper_ctx(
        app,
        user_data,
        Path::new(&home),
    )));
    shell_eprintln!(
        "[shell] steambridge helper: {}",
        if helper {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    let maintenance = gamelib_steambridge::maintenance::install(Arc::new(maintenance_ctx()));
    shell_eprintln!(
        "[shell] steambridge maintenance: {}",
        if maintenance {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    shell_eprintln!(
        "[shell] steambridge install: {}",
        if install {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    shell_eprintln!(
        "[shell] steambridge redist: {}",
        if redist {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    shell_eprintln!(
        "[shell] steambridge: {}",
        if installed {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    installed
}

/// Runs `channel`'s crate op over the installed context. Logs the channel and one outcome word. The crate op
/// holds the `steambridge` shutdown registrant for its duration (G-95-2); `run_op` adds none of its own.
fn run_op(channel: &str, args: &[Value]) -> Result<Value, String> {
    let ctx = gamelib_steambridge::current();
    let out = gamelib_steambridge::ops::dispatch(channel, ctx.as_deref(), args);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
}

/// Sidecar stdout ended (95.2-10, D-03, T-95.2-21): the finish an install owes is sent by the TypeScript caller
/// over `steambridge_install_finish`, and no caller remains, so every owed finish is settled here the way a quit
/// settles it: the finalized marker and one `done` frame each, no toast. Without it the tile would read "Finishing
/// install" until the next launch. A settle and no wait; 0 before the install context is installed. Logs the count
/// only.
pub(crate) fn on_sidecar_eof_settle_install_finishes() -> usize {
    let n = gamelib_steambridge::install::current().map_or(0, |ctx| {
        gamelib_steambridge::install::finish::settle_all_owed(&ctx)
    });
    shell_log(&format!(
        "bridge install finishes settled on sidecar EOF: {n}"
    ));
    n
}

/// `steambridge_helper_hosting`: whether any native bridge helper is registered, the quit dialog's bridged-session
/// question (96-13, SC3, D-07). Answers `{ hosting }`. The generated decode runs first (the tuple is empty), and the
/// crate refuses any argument at all (`steambridge_helper_hosting:bad-args`). Before the boot it answers
/// `steambridge:not-ready`.
pub(crate) fn rpc_steambridge_helper_hosting(args: &[Value]) -> Result<Value, String> {
    SteambridgeHelperHostingArgs::from_args(args)?;
    run_op("steambridge_helper_hosting", args)
}

/// `steambridge_install`: the whole bridge install of one game in its own per-game bridge bottle (95.2-06). The
/// generated decode runs first (the shape zod sent); the crate decodes strictly again, refuses any bottle other than
/// the one the numeric app id names, answers `not-macos` off macOS, registers the op for `steaminstall_cancel` and a
/// quit, and runs one install per app id at a time. Answers `{ result, drmPrefetch }`.
pub(crate) fn rpc_steambridge_install(args: &[Value]) -> Result<Value, String> {
    SteambridgeInstallArgs::from_args(args)?;
    run_op("steambridge_install", args)
}

/// `steambridge_install_finish`: settles the finish an install owes (the finalized marker, one `done` frame and one
/// toast) and answers `{ sent }`; with nothing owed it sends nothing (95.2-06).
pub(crate) fn rpc_steambridge_install_finish(args: &[Value]) -> Result<Value, String> {
    SteambridgeInstallFinishArgs::from_args(args)?;
    run_op("steambridge_install_finish", args)
}

/// `steambridge_place_shim`: places GameLib's `steam_api(64).dll` shim next to a bridge game's exe inside its
/// bridge bottle and answers the `PlaceShimResult` object (95-10). The generated decode runs first (the shape zod
/// sent); the crate decodes strictly again. The built shim paths are this shell's `BridgePaths` (set at boot), never
/// an argument (T-95-28).
pub(crate) fn rpc_steambridge_place_shim(args: &[Value]) -> Result<Value, String> {
    SteambridgePlaceShimArgs::from_args(args)?;
    run_op("steambridge_place_shim", args)
}

/// `steambridge_redist_install`: runs a game's shared redistributable pass in its own per-game bridge bottle
/// (95.1-07) and answers `{ status, installed, failed }`. The generated decode runs first (the shape zod sent);
/// the crate decodes strictly again, refuses any bottle other than the one the numeric app id names, answers
/// `skipped` off macOS, and registers the run for `steaminstall_cancel` and a quit.
pub(crate) fn rpc_steambridge_redist_install(args: &[Value]) -> Result<Value, String> {
    SteambridgeRedistInstallArgs::from_args(args)?;
    run_op("steambridge_redist_install", args)
}

/// `steambridge_resolve_launch_exe`: a bridge title's Windows launch executable, from its stored
/// `.bridge.launchTarget` under the title's bridge bottle. Answers `{ exe: string | null }`.
pub(crate) fn rpc_steambridge_resolve_launch_exe(args: &[Value]) -> Result<Value, String> {
    SteambridgeResolveLaunchExeArgs::from_args(args)?;
    run_op("steambridge_resolve_launch_exe", args)
}

/// `steambridge_uninstall`: uninstalls a bridge game (95.3-07). The generated decode runs first (the shape zod
/// sent); the crate decodes strictly again, runs the app's own per-game bottle removal through the engine's guarded
/// op (the bottle is never an argument), then, for a removed or absent bottle, the owner's observation. Answers
/// `{ outcome, reason?, otherKey?, error? }`; off macOS it answers `steambridge_uninstall:not-macos` and touches
/// nothing, and a second uninstall of the same app answers `steambridge_uninstall:busy`.
pub(crate) fn rpc_steambridge_uninstall(args: &[Value]) -> Result<Value, String> {
    SteambridgeUninstallArgs::from_args(args)?;
    run_op("steambridge_uninstall", args)
}

/// `steambridge_update`: updates a bridge game (95.3-10). The generated decode runs first (the shape zod sent); the
/// crate decodes strictly again (`deny_unknown_fields`, UTF-16 bounds, exactly one of `bottleSettings` and
/// `redistSkipped`, the opt-in DLC set's digit rule) and runs the update op over the resolved context, the estimate,
/// the disk check and the depot job, then the redist pass, all in process. The bottle is never an argument. Answers
/// `{ result, drmPrefetch }`; off macOS it answers `steambridge_update:not-macos`. The depot job is unbounded by design
/// (a download), so the channel is in `UNBOUNDED_RUST_CHANNELS`.
pub(crate) fn rpc_steambridge_update(args: &[Value]) -> Result<Value, String> {
    SteambridgeUpdateArgs::from_args(args)?;
    run_op("steambridge_update", args)
}

/// `steambridge_verify`: verifies a bridge game's files (95.3-10). Decoded twice like the update, then the verify
/// op over the resolved context and the depot verify job, then the redist pass, in process. Answers `{ outcome:
/// 'verified' | 'cancelled' | 'error', repaired?, report?, error?, drmPrefetch }`; off macOS it answers
/// `steambridge_verify:not-macos`. Unbounded like the update: the job re-reads and repairs the install.
pub(crate) fn rpc_steambridge_verify(args: &[Value]) -> Result<Value, String> {
    SteambridgeVerifyArgs::from_args(args)?;
    run_op("steambridge_verify", args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_steambridge::ports::BridgeStore;
    use serde_json::json;
    use std::sync::Mutex;

    /// G-95-2: the boot context carries the app-wide shutdown, so an exit drain sees every bridge op.
    #[test]
    fn the_boot_context_uses_the_app_wide_shutdown() {
        let src = include_str!("steambridge_dispatch.rs");
        let from = src.find("fn bridge_ctx(").expect("bridge_ctx");
        let body = &src[from..];
        let body = &body[..body.find("\n}\n").expect("its closing brace")];
        assert!(body.contains("shutdown: global().clone()"), "{body}");
    }

    /// The bridge context is process-wide: tests that touch it take turns, and each starts with none.
    static SLOT: Mutex<()> = Mutex::new(());

    fn turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        gamelib_steambridge::reset_for_test();
        turn
    }

    /// A store answering one scripted record for every app.
    struct Scripted(Value);

    impl BridgeStore for Scripted {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            Some(self.0.clone())
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    /// A CM that answers every read as down and holds no session: a test of this file must never reach the
    /// real Steam services (the anonymous PICS arm of `resolve_launch_exe` would otherwise answer from the
    /// network).
    struct DownCm;

    impl gamelib_steaminstall::ports::InstallCm for DownCm {
        fn acquire(&self, _: &str, _: Option<&str>) -> gamelib_steaminstall::ports::Acquired {
            gamelib_steaminstall::ports::Acquired::Refused {
                refusal: "not-signed-in".to_string(),
            }
        }
        fn acquire_open(&self, _: &str) -> Option<u32> {
            None
        }
        fn release(&self, _: u32) {}
        fn licenses(&self, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn product_info(
            &self,
            _: u32,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn manifest_request_code(
            &self,
            _: u32,
            _: u32,
            _: u32,
            _: String,
            _: String,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn anon_product_info(
            &self,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            Err("down".to_string())
        }
        fn ensure_client_ready(&self, _: &str) -> Value {
            json!({ "status": "needs-install", "ready": false })
        }
        fn persisted_steam_id64(&self) -> Option<String> {
            None
        }
    }

    fn scripted_ctx(home: &Path, record: Value) -> BridgeCtx {
        BridgeCtx {
            store: Arc::new(Scripted(record)),
            paths: BridgePaths {
                user_home: home.to_path_buf(),
                built_shim86: home.join("steam_api.dll"),
                built_shim64: home.join("steam_api64.dll"),
            },
            scans: Arc::new(InProcessScans),
            cm: Arc::new(DownCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        }
    }

    /// A frontend that drops every message: the boot builder is handed one, since a real one needs an app.
    struct Silent;

    impl Frontend for Silent {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    /// 95.1-03: the boot builds and installs the redist context with no I/O. The paths are fictional, so a
    /// build that touched the disk would fail here; the cache directory is `steam_store/sharedRedist/steamapps`
    /// under the user data, and every port the runner needs is filled.
    #[test]
    fn boot_installs_the_redist_context_over_a_path_that_does_not_exist() {
        let _turn = turn();
        gamelib_steambridge::redist::reset_for_test();
        let user_data = PathBuf::from("/gamelib-steambridge-test-user-data");
        let ctx = redist_ctx(Arc::new(Silent), &fictional_home(), &user_data);
        assert!(gamelib_steambridge::redist::install(Arc::new(ctx)));
        let installed = gamelib_steambridge::redist::current().expect("the redist context");
        assert!(
            installed
                .cache_steamapps_dir
                .ends_with("steam_store/sharedRedist/steamapps"),
            "{:?}",
            installed.cache_steamapps_dir
        );
        assert!(installed.cache_steamapps_dir.starts_with(&user_data));
        assert_eq!(installed.user_home, fictional_home());
        assert!(["darwin", "linux", "win32"].contains(&installed.platform));
        // Before the shell's wine and engine contexts exist (a unit test has none), the ports answer not-ready
        // or nothing, and never reach out.
        assert_eq!(
            installed.engine.op("engine_cx_resolve_bin_dir", json!({})),
            Err("engine_cx_resolve_bin_dir:not-ready".to_string())
        );
        assert_eq!(installed.opt_in.steam_shared_redists("70"), None);
        gamelib_steambridge::redist::reset_for_test();
    }

    /// A notifier that shows nothing: the boot builder is handed one, since a real one needs an app.
    struct Quiet;

    impl Notifier for Quiet {
        fn notify(&self, _: &str, _: &'static str, _: &'static str) {}
    }

    /// 95.2-05: the boot builds and installs the install context with no I/O, over a home that does not exist, and
    /// every port the op needs is filled. Before the shell's own contexts exist (a unit test has none) a port
    /// answers not-ready or an error, and never reaches out.
    #[test]
    fn boot_installs_the_install_context_over_a_path_that_does_not_exist() {
        let _turn = turn();
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::redist::reset_for_test();
        let ctx = install_ctx(Arc::new(Silent), Arc::new(Quiet), &fictional_home());
        assert!(gamelib_steambridge::install::install(Arc::new(ctx)));
        let installed = gamelib_steambridge::install::current().expect("the install context");
        assert_eq!(installed.user_home, fictional_home());
        assert!(["darwin", "linux", "win32"].contains(&installed.platform));
        assert_eq!(
            installed.engine.op("engine_cx_resolve_bin_dir", json!({})),
            Err("engine_cx_resolve_bin_dir:not-ready".to_string())
        );
        assert!(installed
            .poll
            .op("steampoll_no_such_op", json!({}))
            .is_err());
        let args = serde_json::from_value(json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "steam-70" }
        }))
        .expect("redist args");
        assert_eq!(
            installed.steps.redist(&args),
            Err("steambridge_redist_install:not-ready".to_string())
        );
        // A second install keeps the first.
        let again = install_ctx(Arc::new(Silent), Arc::new(Quiet), Path::new("/other"));
        assert!(!gamelib_steambridge::install::install(Arc::new(again)));
        gamelib_steambridge::install::reset_for_test();
    }

    /// 95.3-05: the boot builds and installs the maintenance context with no I/O, and every port it needs is
    /// filled. The unit test has no shell contexts, no owner and no catalog: a port answers not-ready, nothing
    /// or its inline default, and never reaches out. Its depot reads the install context, so the test takes that
    /// module's turn as well (bridge first, then install; no other test takes both).
    #[test]
    fn boot_installs_the_maintenance_context_over_a_path_that_does_not_exist() {
        let _turn = turn();
        let _install_turn = steaminstall_dispatch::tests::turn();
        gamelib_steambridge::maintenance::reset_for_test();
        let ctx = maintenance_ctx();
        assert!(gamelib_steambridge::maintenance::install(Arc::new(ctx)));
        let installed =
            gamelib_steambridge::maintenance::current().expect("the maintenance context");
        let not_ready = gamelib_steaminstall::ops::NOT_READY;
        assert_eq!(
            installed.depot.update_context("70"),
            json!({ "error": not_ready })
        );
        assert_eq!(
            installed
                .depot
                .installed_depots("/gamelib-steambridge-test-home/steamapps", "70"),
            None
        );
        assert_eq!(
            installed
                .depot
                .disk_free_bytes("/gamelib-steambridge-test-home"),
            None
        );
        assert_eq!(
            installed.copies.t_unescaped(
                "no.such.key",
                "Verify {{x}}",
                &serde_json::Map::from_iter([("x".to_string(), json!("a & b"))])
            ),
            "Verify a & b"
        );
        assert!(installed.clock.now_ms() > 0);
        // A second install keeps the first.
        assert!(!gamelib_steambridge::maintenance::install(Arc::new(
            maintenance_ctx()
        )));
        gamelib_steambridge::maintenance::reset_for_test();
    }

    /// 95.3-05 (G-95.2-3 / Pitfall 2, the 95.2-17 analog): the maintenance depot port runs its update job and its
    /// verify job on the per-call profile-language context, so a depot failure classified inside either renders
    /// in the user's language, not the boot context's empty catalog.
    #[test]
    fn maintenance_depot_port_classifies_in_the_profile_language() {
        use gamelib_steambridge::maintenance::ports::MaintenanceDepot;
        use gamelib_steaminstall::plan::CancelToken;
        let (_turn, _home) = steaminstall_dispatch::tests::install_de_fixture();
        let opts = json!({
            "os": "windows",
            "targetSteamappsDir": "/gamelib-steambridge-test-home/steamapps",
            "installdir": "Game",
            "oldGidByDepot": [["1970002", "111"]]
        });
        let update = json!({ "appId": "1970001", "opts": opts });
        let verify = json!({
            "appId": "1970001",
            "opts": opts,
            "installed": { "buildid": "5", "depots": [{ "depotId": "1970002", "manifest": "111" }] }
        });
        let (updated, verified) = std::thread::spawn(move || {
            let port = maintenance_depot_port();
            (
                port.download_depots(update, &CancelToken::new()),
                port.verify(verify, &CancelToken::new()),
            )
        })
        .join()
        .expect("the op thread");
        let expected = json!({
            "status": "error",
            "error": steaminstall_dispatch::tests::DE_NOT_SIGNED_IN,
            "errorAction": "signIn",
        });
        assert_eq!(updated, expected);
        assert_eq!(verified, expected);
    }

    /// A home that does not exist: the stored-target arm only probes it, so no test touches the disk.
    fn fictional_home() -> PathBuf {
        PathBuf::from("/gamelib-steambridge-test-home")
    }

    fn call() -> Vec<Value> {
        vec![json!({ "appId": "70", "offline": true })]
    }

    #[test]
    fn steambridge_dispatch_ops_equal_the_generated_and_the_ts_channels() {
        let mut generated: Vec<&str> = RustInvokeChannel::ALL
            .iter()
            .map(|c| c.as_str())
            .filter(|name| name.starts_with("steambridge_"))
            .collect();
        generated.sort_unstable();
        assert_eq!(generated, gamelib_steambridge::ops::OPS);
        // The TS constants, read from the source.
        let ts = include_str!("../../src/common/types/sidecarTransport.ts");
        let mut declared: Vec<&str> = ts
            .split('\'')
            .filter(|word| {
                word.starts_with("steambridge_")
                    && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            })
            .collect();
        declared.sort_unstable();
        declared.dedup();
        assert_eq!(declared, gamelib_steambridge::ops::OPS);
    }

    #[test]
    fn steambridge_dispatch_answers_not_ready_before_the_boot() {
        let _turn = turn();
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&call()),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
    }

    #[test]
    fn steambridge_dispatch_decodes_twice_before_it_answers() {
        let _turn = turn();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let bad = "steambridge_resolve_launch_exe:bad-args".to_string();
        // The generated decode refuses a missing member and a wrong type...
        assert_eq!(rpc_steambridge_resolve_launch_exe(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&[json!({ "appId": "70" })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&[json!({ "appId": 70, "offline": true })]),
            Err(bad.clone())
        );
        // ...and the crate's own strict decode refuses an unknown member the generated one tolerates.
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&[json!({
                "appId": "70", "offline": true, "extra": 1
            })]),
            Err(bad)
        );
    }

    #[test]
    fn steambridge_dispatch_answers_the_stored_launch_target() {
        let _turn = turn();
        let home = fictional_home();
        let record = json!({
            "launchTarget": { "executable": "Binaries\\Win32\\Game.exe", "installdir": "Game" }
        });
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), record)));
        let out = rpc_steambridge_resolve_launch_exe(&call()).expect("answered");
        let exe = PathBuf::from(out["exe"].as_str().expect("a string exe"));
        assert!(exe.starts_with(home.as_path().join("Library")));
        assert!(exe.ends_with(
            Path::new("steamapps")
                .join("common")
                .join("Game")
                .join("Binaries")
                .join("Win32")
                .join("Game.exe")
        ));
    }

    #[test]
    fn steambridge_dispatch_answers_a_null_exe_without_a_stored_target() {
        let _turn = turn();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            home.as_path(),
            json!({ "steamApi": "x86" }),
        )));
        assert_eq!(
            rpc_steambridge_resolve_launch_exe(&call()),
            Ok(json!({ "exe": null }))
        );
    }

    /// A scan port answering a plain x86 importer: the exe imports `SteamAPI_Init`, contained, not wrapped.
    struct X86Importer;

    impl gamelib_steambridge::ports::PeScans for X86Importer {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Ok(json!({
                "status": "ok", "arch": "x86", "dll": "steam_api.dll", "symbols": ["SteamAPI_Init"]
            }))
        }
        fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
            Err("unscripted".to_string())
        }
        fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
            Ok(json!({ "real": path, "reason": null }))
        }
        fn steam_drm(&self, _: &Path) -> Result<Value, String> {
            Ok(
                json!({ "parsed": true, "cegMarkers": [], "hasBindSection": false, "readError": null }),
            )
        }
        fn steamstub_section(&self, _: &Path) -> Result<Value, String> {
            Ok(json!({ "drmWrapper": "none", "readError": null }))
        }
    }

    fn place_call(exe: &Path) -> Vec<Value> {
        vec![json!({ "appId": "1000000", "gameExePath": exe })]
    }

    #[test]
    fn steambridge_place_shim_answers_not_ready_before_the_boot() {
        let _turn = turn();
        assert_eq!(
            rpc_steambridge_place_shim(&place_call(Path::new("/b/g.exe"))),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
    }

    #[test]
    fn steambridge_place_shim_decodes_twice_before_it_answers() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let bad = "steambridge_place_shim:bad-args".to_string();
        // The generated decode refuses a missing member and a wrong type...
        assert_eq!(rpc_steambridge_place_shim(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({ "appId": "1" })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({ "appId": 1, "gameExePath": "/b/g.exe" })]),
            Err(bad.clone())
        );
        // ...and the crate's strict decode refuses what the generated one tolerates: an unknown member (the
        // built shim paths are never an argument) and a persisted map of the wrong shape.
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({
                "appId": "1", "gameExePath": "/b/g.exe", "shimSourcePath": "/tmp/evil.dll"
            })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_place_shim(&[json!({
                "appId": "1", "gameExePath": "/b/g.exe", "persistedInterfaceVersions": { "a": 1 }
            })]),
            Err(bad)
        );
    }

    #[test]
    fn steambridge_place_shim_refuses_an_exe_outside_the_bottle_as_a_typed_result() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let out = rpc_steambridge_place_shim(&place_call(Path::new("/elsewhere/g.exe")))
            .expect("answered");
        assert_eq!(out["status"], "error");
        assert!(out["error"]
            .as_str()
            .unwrap_or_default()
            .contains("outside the bridge bottle"));
    }

    #[test]
    fn steambridge_place_shim_places_the_built_shim_from_the_shells_paths() {
        let _turn = turn();
        let home = gamelib_testutil::FakeHome::new("steambridge-place-");
        let game = home
            .root()
            .join("Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1000000")
            .join("drive_c/Program Files (x86)/Steam/steamapps/common/G");
        std::fs::create_dir_all(&game).expect("create the game folder");
        let exe = game.join("Game.exe");
        std::fs::write(&exe, b"MZ").expect("write the exe");
        std::fs::write(game.join("steam_api.dll"), b"game original SteamUser023")
            .expect("write the original");
        let built = home.root().join("built");
        std::fs::create_dir_all(&built).expect("create the built folder");
        std::fs::write(
            built.join("steam_api.dll"),
            b"MZ GameLibSteamBridgeShim/2 x86",
        )
        .expect("write the built shim");
        let ctx = BridgeCtx {
            store: Arc::new(Scripted(json!({}))),
            paths: BridgePaths {
                user_home: home.root().to_path_buf(),
                built_shim86: built.join("steam_api.dll"),
                built_shim64: built.join("steam_api64.dll"),
            },
            scans: Arc::new(X86Importer),
            cm: Arc::new(DownCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        };
        gamelib_steambridge::install_for_test(Arc::new(ctx));
        let out = rpc_steambridge_place_shim(&place_call(&exe)).expect("answered");
        assert_eq!(out["status"], "placed", "{out}");
        assert_eq!(out["verdict"]["status"], "clean");
        assert_eq!(out["verdict"]["arch"], "x86");
        assert_eq!(out["exeArch"], Value::Null);
        // The shim is the shell's built shim, the original is kept beside it.
        assert_eq!(
            std::fs::read(game.join("steam_api.dll")).expect("read the placed shim"),
            b"MZ GameLibSteamBridgeShim/2 x86"
        );
        assert_eq!(
            std::fs::read(game.join("steam_api.dll.gamelib-orig")).expect("read the backup"),
            b"game original SteamUser023"
        );
    }

    fn redist_call(app_id: &str) -> Vec<Value> {
        vec![json!({
            "appId": app_id,
            "bottleSettings": { "wineCrossoverBottle": format!("GameLibSteamBridge-{app_id}") }
        })]
    }

    #[test]
    fn steambridge_redist_install_answers_not_ready_before_the_boot() {
        let _turn = turn();
        gamelib_steambridge::redist::reset_for_test();
        assert_eq!(
            rpc_steambridge_redist_install(&redist_call("70")),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        // With the bridge context installed but no redist context the op still answers not-ready.
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        assert_eq!(
            rpc_steambridge_redist_install(&redist_call("70")),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
    }

    /// The refusal word of a malformed `steambridge_redist_install` payload, mirroring the place-shim test: the
    /// generated decode refuses what zod would, then the crate refuses what the generated one tolerates.
    #[test]
    fn steambridge_redist_install_decodes_twice_before_it_answers() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let bad = "steambridge_redist_install:bad-args".to_string();
        let good = json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-70" }
        });
        // The generated decode refuses a missing member and a wrong type...
        assert_eq!(rpc_steambridge_redist_install(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_redist_install(&[json!({ "appId": "70" })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_redist_install(&[json!({ "appId": 70, "bottleSettings": {} })]),
            Err(bad.clone())
        );
        // ...and the crate's strict decode and entry rules refuse what the generated one tolerates: an
        // unknown member, a relative bin dir, and a bottle other than the one the app id names.
        let mut planted = good.clone();
        planted["bottleName"] = json!("GameLibSteamBridge-71");
        assert_eq!(rpc_steambridge_redist_install(&[planted]), Err(bad.clone()));
        let mut relative = good.clone();
        relative["wineserverBinDir"] = json!("relative/bin");
        assert_eq!(
            rpc_steambridge_redist_install(&[relative]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_redist_install(&[json!({
                "appId": "70",
                "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge" }
            })]),
            Err(bad)
        );
    }

    fn install_call(app_id: &str) -> Value {
        json!({
            "appId": app_id,
            "installArgs": { "path": "/Games", "platformToInstall": "Windows" },
            "bottleSettings": { "wineCrossoverBottle": format!("GameLibSteamBridge-{app_id}") },
            "removal": {
                "knownInstalls": null,
                "selfKey": "k",
                "protectedRoots": ["/Games"],
                "protectedNames": ["Steam"]
            }
        })
    }

    /// 95.2-06: the refusal word of a malformed `steambridge_install` payload. The generated decode refuses what
    /// zod would (a missing member, a wrong type), then the crate's strict decode and entry rules refuse what the
    /// generated one tolerates: an unknown member, another bottle, both or neither of settings and skip reason.
    #[test]
    fn steambridge_install_decodes_twice_before_it_answers() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let bad = "steambridge_install:bad-args".to_string();
        assert_eq!(rpc_steambridge_install(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_install(&[json!({ "appId": "70" })]),
            Err(bad.clone())
        );
        let mut wrong_type = install_call("70");
        wrong_type["appId"] = json!(70);
        assert_eq!(rpc_steambridge_install(&[wrong_type]), Err(bad.clone()));
        let mut no_removal = install_call("70");
        no_removal.as_object_mut().unwrap().remove("removal");
        assert_eq!(rpc_steambridge_install(&[no_removal]), Err(bad.clone()));
        let mut planted = install_call("70");
        planted["bottleName"] = json!("GameLibSteamBridge-71");
        assert_eq!(rpc_steambridge_install(&[planted]), Err(bad.clone()));
        let mut other = install_call("70");
        other["bottleSettings"] = json!({ "wineCrossoverBottle": "GameLibSteamBridge" });
        assert_eq!(rpc_steambridge_install(&[other]), Err(bad.clone()));
        let mut both = install_call("70");
        both["redistSkipped"] = json!("no redists");
        assert_eq!(rpc_steambridge_install(&[both]), Err(bad.clone()));
        let mut relative = install_call("70");
        relative["wineserverBinDir"] = json!("relative/bin");
        assert_eq!(rpc_steambridge_install(&[relative]), Err(bad));
    }

    #[test]
    fn steambridge_install_answers_not_ready_before_the_install_boot() {
        let _turn = turn();
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        assert_eq!(
            rpc_steambridge_install(&[install_call("70")]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        assert_eq!(
            rpc_steambridge_install_finish(&[json!({ "appId": "70" })]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
    }

    #[test]
    fn steambridge_install_finish_decodes_twice_before_it_answers() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let bad = "steambridge_install_finish:bad-args".to_string();
        assert_eq!(rpc_steambridge_install_finish(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_install_finish(&[json!({})]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_install_finish(&[json!({ "appId": 70 })]),
            Err(bad.clone())
        );
        // The crate refuses an unknown member and an app id that is not digits.
        assert_eq!(
            rpc_steambridge_install_finish(&[json!({ "appId": "70", "extra": 1 })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_install_finish(&[json!({ "appId": "7x" })]),
            Err(bad)
        );
    }

    /// 95.2-06: over the wire with the boot context installed, a finish with nothing owed answers
    /// `{ sent: false }`. On a platform other than macOS the install op answers `not-macos` and touches nothing
    /// (on macOS it would go on to the depot, which a unit test must not reach).
    #[test]
    fn steambridge_install_ops_answer_over_the_shell_with_the_boot_context() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        gamelib_steambridge::install::install_for_test(Arc::new(install_ctx(
            Arc::new(Silent),
            Arc::new(Quiet),
            fictional_home().as_path(),
        )));
        let sent = rpc_steambridge_install_finish(&[json!({ "appId": "70" })]).expect("answered");
        assert_eq!(sent, json!({ "sent": false }));
        #[cfg(not(target_os = "macos"))]
        assert_eq!(
            rpc_steambridge_install(&[install_call("70")]),
            Err("steambridge_install:not-macos".to_string())
        );
        gamelib_steambridge::install::reset_for_test();
    }

    fn uninstall_call(app_id: &str) -> Value {
        json!({
            "appId": app_id,
            "removal": {
                "knownInstalls": null,
                "selfKey": format!("steam:{app_id}"),
                "protectedRoots": ["/gamelib-steambridge-test-home"],
                "protectedNames": []
            },
            "observe": {
                "roots": { "steamRoot": "/gamelib-steambridge-test-home/Steam" },
                "bridgeAuthoritative": false
            }
        })
    }

    /// 95.3-07: the rpc arm refuses a malformed payload with its refusal word, in both decodes.
    #[test]
    fn steambridge_uninstall_decodes_twice_before_it_answers() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let bad = "steambridge_uninstall:bad-args".to_string();
        let with = |key: &str, value: Value| {
            let mut call = uninstall_call("70");
            call[key] = value;
            call
        };
        // The generated decode refuses a missing member, a wrong type and a roots object without its steamRoot...
        assert_eq!(rpc_steambridge_uninstall(&[]), Err(bad.clone()));
        assert_eq!(rpc_steambridge_uninstall(&[json!({})]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_uninstall(&[json!({ "appId": "70" })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_uninstall(&[with("appId", json!(70))]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_uninstall(&[with("observe", json!({ "roots": {} }))]),
            Err(bad.clone())
        );
        // ...and the crate's own strict decode refuses a planted bottle, which the generated one tolerates.
        assert_eq!(
            rpc_steambridge_uninstall(&[with("bottle", json!("GameLibSteamBridge"))]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_uninstall(&[with("bottleName", json!("../x"))]),
            Err(bad)
        );
    }

    /// 95.3-07: with the boot contexts installed, an uninstall answers `not-ready` while either context is
    /// missing and `not-macos` off macOS. The install context's platform is forced off macOS, so the test never
    /// reaches the engine's removal on any host.
    #[test]
    fn steambridge_uninstall_answers_over_the_shell_with_the_boot_contexts() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::maintenance::reset_for_test();
        assert_eq!(
            rpc_steambridge_uninstall(&[uninstall_call("70")]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        let mut ictx = install_ctx(
            Arc::new(Silent),
            Arc::new(Quiet),
            fictional_home().as_path(),
        );
        ictx.platform = "linux";
        gamelib_steambridge::install::install_for_test(Arc::new(ictx));
        assert_eq!(
            rpc_steambridge_uninstall(&[uninstall_call("70")]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        gamelib_steambridge::maintenance::install_for_test(Arc::new(maintenance_ctx()));
        assert_eq!(
            rpc_steambridge_uninstall(&[uninstall_call("70")]),
            Err("steambridge_uninstall:not-macos".to_string())
        );
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::maintenance::reset_for_test();
    }

    fn update_call(app_id: &str) -> Value {
        json!({
            "appId": app_id,
            "running": false,
            "unattended": false,
            "optInDlc": null,
            "redistSkipped": "no engine"
        })
    }

    fn verify_call(app_id: &str) -> Value {
        json!({
            "appId": app_id,
            "running": false,
            "busy": false,
            "redistSkipped": "no engine"
        })
    }

    /// 95.3-10: each rpc arm refuses a malformed payload with its refusal word, in both decodes: the generated one
    /// (a missing member, a wrong type) and the crate's strict one (a planted bottle, the exactly-one-of rule, an
    /// opt-in DLC id that repeats).
    #[test]
    fn steambridge_update_and_verify_decode_twice_before_they_answer() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let with = |mut call: Value, key: &str, value: Value| {
            call[key] = value;
            vec![call]
        };
        let update_bad = "steambridge_update:bad-args".to_string();
        let update_refused: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!({})],
            vec![json!({ "appId": "70" })],
            with(update_call("70"), "appId", json!(70)),
            with(update_call("70"), "running", json!("no")),
            with(update_call("70"), "optInDlc", json!("1")),
            // The crate's own strict decode and bounds.
            with(update_call("70"), "bottle", json!("GameLibSteamBridge-70")),
            with(update_call("70"), "optInDlc", json!(["5", "5"])),
            with(
                update_call("70"),
                "bottleSettings",
                json!({ "wineCrossoverBottle": "GameLibSteamBridge-70" }),
            ),
        ];
        for args in update_refused {
            assert_eq!(
                rpc_steambridge_update(&args),
                Err(update_bad.clone()),
                "{args:?}"
            );
        }
        let verify_bad = "steambridge_verify:bad-args".to_string();
        let verify_refused: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!({})],
            vec![json!({ "appId": "70", "running": false })],
            with(verify_call("70"), "appId", json!(70)),
            with(verify_call("70"), "busy", json!(1)),
            with(verify_call("70"), "bottleName", json!("GameLibSteamBridge")),
            with(
                verify_call("70"),
                "bottleSettings",
                json!({ "wineCrossoverBottle": "GameLibSteamBridge-70" }),
            ),
        ];
        for args in verify_refused {
            assert_eq!(
                rpc_steambridge_verify(&args),
                Err(verify_bad.clone()),
                "{args:?}"
            );
        }
    }

    /// 95.3-10: with the boot contexts installed, an update or verify answers `not-ready` while either context is
    /// missing and `not-macos` off macOS; the install context's platform is forced off macOS, so no host reaches a
    /// job.
    #[test]
    fn steambridge_update_and_verify_answer_over_the_shell_with_the_boot_contexts() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::maintenance::reset_for_test();
        let not_ready = Err(gamelib_steambridge::ops::NOT_READY.to_string());
        assert_eq!(rpc_steambridge_update(&[update_call("70")]), not_ready);
        assert_eq!(rpc_steambridge_verify(&[verify_call("70")]), not_ready);
        let mut ictx = install_ctx(
            Arc::new(Silent),
            Arc::new(Quiet),
            fictional_home().as_path(),
        );
        ictx.platform = "linux";
        gamelib_steambridge::install::install_for_test(Arc::new(ictx));
        assert_eq!(rpc_steambridge_update(&[update_call("70")]), not_ready);
        assert_eq!(rpc_steambridge_verify(&[verify_call("70")]), not_ready);
        gamelib_steambridge::maintenance::install_for_test(Arc::new(maintenance_ctx()));
        assert_eq!(
            rpc_steambridge_update(&[update_call("70")]),
            Err("steambridge_update:not-macos".to_string())
        );
        assert_eq!(
            rpc_steambridge_verify(&[verify_call("70")]),
            Err("steambridge_verify:not-macos".to_string())
        );
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::maintenance::reset_for_test();
    }

    /// The real maintenance depot port for its two depot jobs, scripted for everything the flow reads before the
    /// job: a resolved context for the per-game bottle of app 1970001, a fresh-enough estimate, an installed-depots
    /// read and a roomy disk. So the one thing that fails is the job, on the shell's own per-call context.
    struct JobOnly(SteaminstallMaintenance);

    impl gamelib_steambridge::maintenance::ports::MaintenanceDepot for JobOnly {
        fn update_context(&self, _: &str) -> Value {
            json!({
                "bridgeBottleName": "GameLibSteamBridge-1970001",
                "steamappsDir": "/gamelib-steambridge-test-home/steamapps",
                "installdir": "Game",
                "branch": "public",
                "oldGidByDepot": [["1970002", "111"]]
            })
        }
        fn estimate(&self, _: Value, _: &gamelib_steaminstall::plan::CancelToken) -> Value {
            json!({
                "downloadBytes": 10.0,
                "peakBytes": 10.0,
                "targetBuild": "6",
                "oldManifestAvailable": true,
                "computedAt": 1.0
            })
        }
        fn download_depots(
            &self,
            args: Value,
            cancel: &gamelib_steaminstall::plan::CancelToken,
        ) -> Value {
            self.0.download_depots(args, cancel)
        }
        fn verify(&self, args: Value, cancel: &gamelib_steaminstall::plan::CancelToken) -> Value {
            self.0.verify(args, cancel)
        }
        fn installed_depots(&self, _: &str, _: &str) -> Option<Value> {
            Some(json!({
                "buildid": "5",
                "installedDepots": [{ "depotId": "1970002", "manifest": "111", "size": "100" }]
            }))
        }
        fn disk_free_bytes(&self, _: &str) -> Option<f64> {
            Some(1e12)
        }
        fn default_steam_path(&self) -> String {
            "/nonexistent-steam".to_string()
        }
    }

    /// 95.3-10 (G-95.2-3 through the real channel): `rpc_steambridge_update` and `rpc_steambridge_verify` run the ops
    /// over a darwin install context and a maintenance context whose depot job is the shell's own port, under the
    /// profile-language (`de`) install-crate context, whose CM refuses every lease. The failing job's answer reaches the
    /// caller in German, not in the boot context's empty catalog.
    #[test]
    fn steambridge_rpc_verify_and_update_answer_in_the_profile_language() {
        let _bridge_turn = turn();
        let (_install_turn, _home) = steaminstall_dispatch::tests::install_de_fixture();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::maintenance::reset_for_test();
        let mut ictx = install_ctx(
            Arc::new(Silent),
            Arc::new(Quiet),
            fictional_home().as_path(),
        );
        ictx.platform = "darwin";
        // Its own shutdown: the global one belongs to the process, and this test must not wait on any other holder.
        ictx.shutdown = gamelib_core::shutdown::Shutdown::new();
        gamelib_steambridge::install::install_for_test(Arc::new(ictx));
        let mut mctx = maintenance_ctx();
        mctx.depot = Arc::new(JobOnly(maintenance_depot_port()));
        gamelib_steambridge::maintenance::install_for_test(Arc::new(mctx));
        let (updated, verified) = std::thread::spawn(|| {
            (
                rpc_steambridge_update(&[update_call("1970001")]),
                rpc_steambridge_verify(&[verify_call("1970001")]),
            )
        })
        .join()
        .expect("the op thread");
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::maintenance::reset_for_test();
        let updated = updated.expect("an update answer");
        let verified = verified.expect("a verify answer");
        let update_error = updated["result"]["error"].as_str().unwrap_or_default();
        assert!(
            update_error.contains(steaminstall_dispatch::tests::DE_NOT_SIGNED_IN),
            "{updated}"
        );
        assert_eq!(updated["result"]["status"], json!("error"), "{updated}");
        assert_eq!(verified["outcome"], json!("error"), "{verified}");
        let verify_error = verified["error"].as_str().unwrap_or_default();
        assert!(
            verify_error.contains(steaminstall_dispatch::tests::DE_NOT_SIGNED_IN),
            "{verified}"
        );
    }

    /// A frontend and a notifier that record what they were sent.
    struct Recording {
        emits: Mutex<Vec<(String, Value)>>,
        toasts: std::sync::atomic::AtomicUsize,
    }

    impl Frontend for Recording {
        fn emit(&self, channel: &str, payload: Value) {
            self.emits
                .lock()
                .unwrap()
                .push((channel.to_string(), payload));
        }
        fn bus(&self, _: &str, _: Value) {}
    }

    impl Notifier for Recording {
        fn notify(&self, _: &str, _: &'static str, _: &'static str) {
            self.toasts
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// 95.2-10 (T-95.2-21): when the sidecar's stdout ends, no caller remains to send the finish an install owes, so
    /// the EOF hook settles it: one `done` frame for the app and no toast, the count answered, and a later finish
    /// finds nothing owed. With no install context installed the hook settles nothing. It runs after the install
    /// cancel in the EOF path, as the other teardown calls are ordered by source position.
    #[test]
    fn steambridge_sidecar_eof_settles_an_owed_install_finish() {
        let _turn = turn();
        gamelib_steambridge::install::reset_for_test();
        assert_eq!(on_sidecar_eof_settle_install_finishes(), 0);
        let rec = Arc::new(Recording {
            emits: Mutex::new(Vec::new()),
            toasts: std::sync::atomic::AtomicUsize::new(0),
        });
        let ctx = Arc::new(install_ctx(
            rec.clone(),
            rec.clone(),
            fictional_home().as_path(),
        ));
        gamelib_steambridge::install::install_for_test(ctx.clone());
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        gamelib_steambridge::install::finish::owe(
            &ctx,
            "700201",
            gamelib_steambridge::install::finish::OwedKind::Install,
        );
        assert_eq!(on_sidecar_eof_settle_install_finishes(), 1);
        let dones = |app: &str| {
            rec.emits
                .lock()
                .unwrap()
                .iter()
                .filter(|(channel, payload)| {
                    channel == "gameStatusUpdate"
                        && payload[0]["appName"] == json!(app)
                        && payload[0]["status"] == json!("done")
                })
                .count()
        };
        assert_eq!(dones("700201"), 1);
        assert_eq!(rec.toasts.load(std::sync::atomic::Ordering::SeqCst), 0);
        // Nothing is owed now: a second EOF and a late finish send nothing more.
        assert_eq!(on_sidecar_eof_settle_install_finishes(), 0);
        assert_eq!(
            rpc_steambridge_install_finish(&[json!({ "appId": "700201" })]),
            Ok(json!({ "sent": false }))
        );
        assert_eq!(dones("700201"), 1);
        assert_eq!(rec.toasts.load(std::sync::atomic::Ordering::SeqCst), 0);
        gamelib_steambridge::install::reset_for_test();

        let source = include_str!("sidecar.rs");
        let cancel = source
            .find("on_sidecar_eof_cancel_installs();")
            .expect("the EOF path cancels the install runs");
        let settle = source
            .find("on_sidecar_eof_settle_install_finishes();")
            .expect("the EOF path settles the owed install finishes");
        assert!(
            cancel < settle,
            "settled after the install runs are cancelled"
        );
    }

    /// 95.1-07: over the wire from the shell's handler, a settled ledger answers `settled` on macOS with no
    /// download and no installer, and every other platform answers `skipped` and touches nothing.
    #[test]
    fn steambridge_redist_install_answers_the_settled_fast_path_over_the_shell() {
        let _turn = turn();
        let home = gamelib_testutil::FakeHome::new("steambridge-redist-");
        let bottle = home
            .root()
            .join("Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1000000");
        std::fs::create_dir_all(&bottle).expect("create the bottle");
        let ledger = br#"{"version":1,"done":{},"timedOut":{},"failures":{},"rejected":{},"markPending":{},"settled":{"optIn":[],"depotIds":[],"skipped":[],"at":"2026-11-29T12:00:00.000Z"}}"#;
        std::fs::write(bottle.join("gamelib-shared-redists.json"), ledger).expect("seed");
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.root(), json!({}))));
        gamelib_steambridge::redist::install_for_test(Arc::new(redist_ctx(
            Arc::new(Silent),
            home.root(),
            home.root(),
        )));
        let out = rpc_steambridge_redist_install(&redist_call("1000000")).expect("answered");
        gamelib_steambridge::redist::reset_for_test();
        let status = if cfg!(target_os = "macos") {
            "settled"
        } else {
            "skipped"
        };
        assert_eq!(
            out,
            json!({ "status": status, "installed": [], "failed": [] })
        );
        assert_eq!(
            std::fs::read(bottle.join("gamelib-shared-redists.json")).expect("read"),
            ledger
        );
    }

    #[test]
    fn the_production_context_names_the_home_and_the_built_shims() {
        let ctx = bridge_ctx(
            Path::new("/home/u"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api.dll"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api64.dll"),
        );
        assert_eq!(ctx.paths.user_home, PathBuf::from("/home/u"));
        assert!(ctx.paths.built_shim86.ends_with("steam_api.dll"));
        assert!(ctx.paths.built_shim64.ends_with("steam_api64.dll"));
    }

    #[test]
    fn the_production_context_scans_in_process_and_opens_nothing_at_build() {
        // Building the context reads nothing: the home here does not exist, and the scans answer from
        // `gamelib-scan` in this process (a missing exe is a read error inside the answer, not a hop).
        let ctx = bridge_ctx(
            Path::new("/gamelib-steambridge-test-home"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api.dll"),
            PathBuf::from("/app/bin/arm64/darwin/steam_api64.dll"),
        );
        let answer = ctx
            .scans
            .steamstub_section(Path::new("/gamelib-steambridge-test-home/none.exe"))
            .expect("the scan answers in process");
        assert!(answer.get("drmWrapper").is_some(), "{answer}");
    }

    /// An opener and a helper runner that do nothing: the boot builder is handed them, since real ones need an app.
    struct Inert;

    impl Opener for Inert {
        fn open(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    impl HelperRun for Inert {
        fn run(
            &self,
            _: Vec<String>,
            _: std::time::Duration,
        ) -> gamelib_steaminstall::ports::HelperOutput {
            gamelib_steaminstall::ports::HelperOutput::default()
        }
    }

    fn inert_helper_ctx(bundled: Option<&Path>, user_data: &Path) -> HelperCtx {
        helper_ctx_over(
            Arc::new(Silent),
            Arc::new(Inert),
            Arc::new(Inert),
            bundled,
            user_data,
            &fictional_home(),
        )
    }

    /// 96-13 (T-96-29): the boot builds the helper context from plain handles over a path that does not exist, and
    /// spawns nothing: the registry is empty, the state root is `<user_data>/steam-bridge` and the bundled path
    /// is the lexically guarded one.
    #[test]
    fn boot_builds_the_helper_context_over_a_path_that_does_not_exist_and_spawns_nothing() {
        let user_data = PathBuf::from("/gamelib-steambridge-test-user-data");
        let bundled =
            PathBuf::from("/gamelib-steambridge-test-app/bin/arm64/darwin/steam-bridge-helper");
        let ctx = inert_helper_ctx(Some(&bundled), &user_data);
        assert_eq!(ctx.state_root, user_data.join("steam-bridge"));
        assert_eq!(ctx.helper_path.as_deref(), Some(bundled.as_path()));
        assert!(!ctx.registry.has_live(), "nothing was spawned");
        assert!(["darwin", "linux", "win32"].contains(&ctx.platform));
        // A relative, climbing or wrongly named path is no helper.
        for bad in [
            "steam-bridge-helper",
            "/a/../steam-bridge-helper",
            "/a/other",
        ] {
            let ctx = inert_helper_ctx(Some(Path::new(bad)), &user_data);
            assert_eq!(ctx.helper_path, None, "{bad}");
        }
        assert_eq!(inert_helper_ctx(None, &user_data).helper_path, None);
    }

    /// 96-13 (SC3): over the wire from the shell's handler the hosting question answers `not-ready` before the
    /// helper context is installed, refuses any argument, and answers `{ hosting: false }` after it.
    #[test]
    fn steambridge_helper_hosting_answers_over_the_installed_helper_context() {
        let _turn = turn();
        gamelib_steambridge::helper::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        assert_eq!(
            rpc_steambridge_helper_hosting(&[]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        let ctx = Arc::new(inert_helper_ctx(
            None,
            Path::new("/gamelib-steambridge-test"),
        ));
        assert!(gamelib_steambridge::helper::install(ctx));
        assert_eq!(
            rpc_steambridge_helper_hosting(&[]),
            Ok(json!({ "hosting": false }))
        );
        assert_eq!(
            rpc_steambridge_helper_hosting(&[json!({})]),
            Err("steambridge_helper_hosting:bad-args".to_string())
        );
        gamelib_steambridge::helper::reset_for_test();
    }
}
