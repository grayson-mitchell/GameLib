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
use gamelib_core::process::{ProcSpec, SpecRunner};
use gamelib_core::shutdown::global;
use gamelib_engine::launch::deadline::CancelReason;
use gamelib_steambridge::bottle::BottleCtx;
use gamelib_steambridge::helper::ports::{
    HelperCtx, HelperLibrary, NoticeSeq, OfflineChoice, SteamApiPin, SteamWaitSchedule,
};
use gamelib_steambridge::helper::probe::TcpHelperProbe;
use gamelib_steambridge::install::ports::{FixReporter, InstallPollOps, Notifier};
use gamelib_steambridge::install::InstallCtx;
use gamelib_steambridge::maintenance::MaintenanceCtx;
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, BridgePaths};
use gamelib_steambridge::prod::{
    BoundedWineLog, CatalogCopies, InProcessRedistDownload, InProcessScans, InProcessSteps,
    KnownFixRedistOptIn, OwnerBridgeStore, OwnerInstallLibrary, OwnerMaintenanceLibrary,
    OwnerSessionLibrary, ProcHelperSpawner, ProcWineRunner, ProdBottleControl, ProdHelperControl,
    ProdRedistRun, ShimLineForwarder, SteaminstallDepot, SteaminstallMaintenance,
    SystemHelperClock,
};
use gamelib_steambridge::redist::RedistCtx;
use gamelib_steambridge::session::ports::{
    PlaySessions, ProcessLister, RaiseTarget, SessionDeadline, SessionDialogs, SidecarFrames,
    WindowRaiser, WineChild, WineExit, WineLaunch, WineLaunchSpec, WineSpawnClass,
};
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::{Frontend, HelperRun, Opener};
use gamelib_steaminstall::prod::{SafetyWire, ServicesInstallCm};
use gamelib_steamlib::owner::{KnownFixOp, KnownFixReport};
use gamelib_steampoll::host::{Notification, NotifyText};
use gamelib_steampoll::profile::SidecarProfile;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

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

/// The maintenance context for the update, verify and uninstall ops (95.3-05) and the remove-all-copies sweep (96.3-12). Pure: every port is a handle that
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
        // 96.3-12: the remove-all-copies sweep asks gamelib-safety about each copy before removing it, in process
        // (the install crate's wire, which refuses an `app-data` removal the shell's store wrap would have held).
        safety: Arc::new(SafetyWire),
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

/// The longest a bridged launch waits for the pinned `libsteam_api.dylib` to resolve (`STEAM_API_PIN_WAIT_MS`).
/// A slower fetch finishes on its own thread and is cached for the next launch.
const STEAM_API_PIN_WAIT: Duration = Duration::from_millis(10_000);

/// The most a pin or clock wait sleeps before it looks at the shutdown token again.
const PIN_WAIT_SLICE: Duration = Duration::from_millis(50);

/// The suffix a pinned dylib path must end in.
const PIN_DYLIB_SUFFIX: &str = "/libsteam_api.dylib";

/// One parsed `steam_api_pin_resolve` reply.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PinReply {
    Pinned { source: String, path: String },
    Unpinned { detail: String },
}

/// The strict parse of `steamApiPin.ts`'s `parseReply`: a path is accepted only from a `cached`, `snapshot` or
/// `fetched` source, and only when it is absolute, ends in `/libsteam_api.dylib` and holds no NUL, newline or
/// carriage return. The helper re-validates the file by content regardless (T-96-31).
fn parse_pin_reply(reply: &Value) -> PinReply {
    if !(reply.is_object() || reply.is_array()) {
        return PinReply::Unpinned {
            detail: "malformed reply".to_string(),
        };
    }
    let source = reply.get("source").and_then(Value::as_str);
    let pinned_source = matches!(source, Some("cached" | "snapshot" | "fetched"));
    let Some(source) = source.filter(|_| pinned_source) else {
        let detail = reply
            .get("detail")
            .and_then(Value::as_str)
            .filter(|d| !d.is_empty())
            .map_or_else(
                || {
                    format!(
                        "source={}",
                        reply
                            .get("source")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown")
                    )
                },
                str::to_string,
            );
        return PinReply::Unpinned { detail };
    };
    match reply.get("path").and_then(Value::as_str) {
        Some(path)
            if path.starts_with('/')
                && path.ends_with(PIN_DYLIB_SUFFIX)
                && !path.contains(['\0', '\n', '\r']) =>
        {
            PinReply::Pinned {
                source: source.to_string(),
                path: path.to_string(),
            }
        }
        _ => PinReply::Unpinned {
            detail: "rejected path in reply".to_string(),
        },
    }
}

/// One resolve in flight: its reply once it has one, and how many launches gave up waiting for it.
#[derive(Default)]
struct PinFlight {
    state: Mutex<PinFlightState>,
    done: Condvar,
}

#[derive(Default)]
struct PinFlightState {
    reply: Option<PinReply>,
    late_waiters: usize,
}

/// The core of [`ShellSteamApiPin`], `steamApiPin.ts` in process: the pinned dylib the macOS helper loads. One resolve is in flight at a time, shared
/// by concurrent callers and by a launch that follows a timed-out one; a launch waits at most `wait`, then goes
/// UNPINNED (`None`) while the resolve finishes on its own thread and caches the file for the next launch. Off
/// macOS it answers `None` and resolves nothing.
///
/// The resolve thread holds no `Registrant` (the Rust shutdown contract, rule 2): a cache fetch need not finish
/// before exit, and `gamelib_depot` writes the cache atomically (a temp file renamed into place), so an exit
/// mid-fetch leaves no partial file. A launch's wait itself is taken in slices and ends as soon as shutdown begins.
struct PinCore {
    resolve_reply: Arc<dyn Fn() -> Result<Value, String> + Send + Sync>,
    mac: bool,
    wait: Duration,
    shutdown: gamelib_core::shutdown::Shutdown,
    flight: Mutex<Option<Arc<PinFlight>>>,
}

impl PinCore {
    fn new(
        resolve_reply: Arc<dyn Fn() -> Result<Value, String> + Send + Sync>,
        mac: bool,
        wait: Duration,
        shutdown: gamelib_core::shutdown::Shutdown,
    ) -> PinCore {
        PinCore {
            resolve_reply,
            mac,
            wait,
            shutdown,
            flight: Mutex::new(None),
        }
    }

    /// The flight in progress, or a new one started on a thread of its own.
    fn flight(self_: &Arc<PinCore>) -> Arc<PinFlight> {
        let mut slot = self_.flight.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(flight) = slot.as_ref() {
            return flight.clone();
        }
        let flight = Arc::new(PinFlight::default());
        *slot = Some(flight.clone());
        let (run, mine, port) = (self_.resolve_reply.clone(), flight.clone(), self_.clone());
        let spawned = std::thread::Builder::new()
            .name("steambridge-pin".to_string())
            .spawn(move || {
                let reply = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run())) {
                    Ok(Ok(value)) => parse_pin_reply(&value),
                    Ok(Err(e)) => PinReply::Unpinned {
                        detail: format!("resolve failed: {e}"),
                    },
                    Err(_) => PinReply::Unpinned {
                        detail: "resolve failed: panic".to_string(),
                    },
                };
                port.finish(&mine, reply);
            });
        if spawned.is_err() {
            let mut state = flight.state.lock().unwrap_or_else(|e| e.into_inner());
            state.reply = Some(PinReply::Unpinned {
                detail: "resolve failed: thread".to_string(),
            });
            drop(state);
            *slot = None;
        }
        flight
    }

    /// Records the reply, wakes every waiter, frees the slot and logs the late line once for each launch that
    /// gave up before it arrived.
    fn finish(&self, flight: &Arc<PinFlight>, reply: PinReply) {
        let late = {
            let mut state = flight.state.lock().unwrap_or_else(|e| e.into_inner());
            state.reply = Some(reply.clone());
            state.late_waiters
        };
        {
            let mut slot = self.flight.lock().unwrap_or_else(|e| e.into_inner());
            if slot.as_ref().is_some_and(|f| Arc::ptr_eq(f, flight)) {
                *slot = None;
            }
        }
        flight.done.notify_all();
        for _ in 0..late {
            match &reply {
                PinReply::Pinned { source, .. } => shell_log(&format!(
                    "steam api pin: finished after the wait: source={source}; the next launch is pinned"
                )),
                PinReply::Unpinned { detail } => shell_log(&format!(
                    "steam api pin: finished after the wait, still UNPINNED ({detail})"
                )),
            }
        }
    }

    /// Waits for `flight`'s reply for at most `wait`, in slices that look at the shutdown token. `None` when the
    /// wait ran out (this launch is registered as late) or shutdown began.
    fn await_reply(&self, flight: &Arc<PinFlight>) -> Option<PinReply> {
        let token = self.shutdown.token();
        let deadline = Instant::now() + self.wait;
        let mut state = flight.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(reply) = &state.reply {
                return Some(reply.clone());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || token.is_cancelled() {
                state.late_waiters += 1;
                return None;
            }
            state = flight
                .done
                .wait_timeout(state, left.min(PIN_WAIT_SLICE))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

/// The port the helper context holds: [`PinCore`] behind the `Arc` its resolve thread needs.
struct ShellSteamApiPin(Arc<PinCore>);

impl SteamApiPin for ShellSteamApiPin {
    fn resolve(&self) -> Option<PathBuf> {
        let pin = &self.0;
        if !pin.mac {
            return None;
        }
        let started = Instant::now();
        let flight = PinCore::flight(pin);
        match pin.await_reply(&flight) {
            None => {
                shell_log(&format!(
                    "steam api pin: UNPINNED (still resolving after {}ms) -- this launch uses the Steam client's copy; the shell keeps fetching and caches it for the next launch",
                    pin.wait.as_millis()
                ));
                None
            }
            Some(PinReply::Pinned { source, path }) => {
                shell_log(&format!(
                    "steam api pin: source={source} path={path} elapsedMs={}",
                    started.elapsed().as_millis()
                ));
                Some(PathBuf::from(path))
            }
            Some(PinReply::Unpinned { detail }) => {
                shell_log(&format!(
                    "steam api pin: UNPINNED ({detail}) -- the bridge helper will load the Steam client's own libsteam_api.dylib"
                ));
                None
            }
        }
    }
}

/// The user's offline-mode choice (`steamOfflineMode.ts`): `WantsOfflineMode` of the most recent user in
/// `<steam root>/config/loginusers.vdf`, read through `gamelib_steamfiles` at each call. `None` on any failure.
struct ShellOfflineChoice {
    steam_root: Box<dyn Fn() -> PathBuf + Send + Sync>,
}

impl OfflineChoice for ShellOfflineChoice {
    fn wants_offline_mode(&self) -> Option<bool> {
        let path = (self.steam_root)().join("config").join("loginusers.vdf");
        let path = path.to_str()?.to_string();
        match gamelib_steamfiles::dispatch(
            "steamfiles_read_loginusers_offline_mode",
            &[json!({ "path": path })],
        ) {
            Ok(reply) => reply.get("wantsOfflineMode").and_then(Value::as_bool),
            Err(_) => {
                shell_log("readSteamWantsOfflineMode: loginusers.vdf read failed");
                None
            }
        }
    }
}

/// The notice sequence (`noticeSeq.ts`): the next number from `steampoll_next_notice_seq`. It never fails: when
/// the counter cannot be read it answers the midpoint between the highest seq seen and the next integer, newer
/// than every seq handed out here and never equal to the next one Rust issues (80-REVIEW C-WR-03).
struct ShellNoticeSeq {
    read: Box<dyn Fn() -> Result<Value, String> + Send + Sync>,
    last: Mutex<f64>,
}

impl NoticeSeq for ShellNoticeSeq {
    fn next(&self) -> f64 {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        match (self.read)() {
            Ok(Value::Number(n)) if n.as_f64().is_some_and(f64::is_finite) => {
                let seq = n.as_f64().unwrap_or(0.0);
                *last = last.max(seq);
                seq
            }
            other => {
                let fallback = (*last + last.floor() + 1.0) / 2.0;
                let why = match other {
                    Ok(v) => format!("non-numeric notice seq {v}"),
                    Err(e) => e,
                };
                shell_log(&format!(
                    "SteamGame: notice seq read failed, using local seq {fallback}: {why}"
                ));
                *last = fallback;
                fallback
            }
        }
    }
}

/// The library entry's title, from the Steam library owner, the way the install ports read it.
struct ShellHelperLibrary;

impl HelperLibrary for ShellHelperLibrary {
    fn title(&self, app_id: &str) -> Option<String> {
        use gamelib_steambridge::install::ports::InstallLibrary;
        OwnerInstallLibrary.title(app_id)
    }
}

/// The macOS program that hands a URL to Launch Services.
const MAC_OPEN: &str = "/usr/bin/open";

/// What a background open waits for: `open` returns as soon as Launch Services has the URL.
const OPEN_BOUND: Duration = Duration::from_secs(5);

/// The spec of one background open: `<program> -g <url>`. `-g` does not bring the app forward.
fn background_open_spec(program: &str, url: &str) -> ProcSpec {
    let mut spec = ProcSpec::new("steambridge-open", program);
    spec.argv = vec!["-g".to_string(), url.to_string()];
    spec.timeout = Some(OPEN_BOUND);
    spec.hide_window = true;
    spec
}

/// Opens Steam in the background on macOS (`openExternal(.., { activate: false })`): `/usr/bin/open -g <url>`
/// through `gamelib-proc`, as `gamelib-steamlaunch` opens `rungameid`, so Steam's window is never raised. Only
/// `steam://` URLs. Everywhere else it hands the URL to the vetted opener. No process starts until `open` is called.
struct BackgroundSteamOpener {
    fallback: Arc<dyn Opener>,
    mac: bool,
    program: &'static str,
}

impl BackgroundSteamOpener {
    fn new(fallback: Arc<dyn Opener>) -> BackgroundSteamOpener {
        BackgroundSteamOpener {
            fallback,
            mac: bridge_platform() == "darwin",
            program: MAC_OPEN,
        }
    }
}

impl Opener for BackgroundSteamOpener {
    fn open(&self, url: &str) -> Result<(), String> {
        if !url.starts_with("steam://") {
            return Err("steambridge:open-refused".to_string());
        }
        if !self.mac {
            return self.fallback.open(url);
        }
        let spec = background_open_spec(self.program, url);
        match gamelib_steamcm::asyncapi::call_blocking(async move {
            gamelib_proc::spec::SpecProcRunner.run(spec, None).await
        }) {
            Ok(out) if out.code == Some(0) && !out.timed_out => Ok(()),
            _ => Err("steambridge:open-failed".to_string()),
        }
    }
}

/// The `steambridge` exit drain (96.2-13, D-07, SC3): a quit stops every running bridged game with it. Runs
/// `session::stop::exit_stop` over the installed session context inside `bound`, and answers `true` when it overran, so the
/// drain holds itself open and the deadline line names `steambridge`. `false` at once before the boot installed the
/// context and with no live session. **The drain body spawns nothing itself**: the global token is already cancelled
/// when a drain runs, so a `ProcSpec` spawn would never start (a source gate pins this body free of any spawn, command,
/// sleep, timed receive or engine op). `exit_stop` runs the quit's per-bottle `wineserver -k` through the session
/// context's quit port ([`ShellQuitWineserver`], `gamelib_proc::spawn::run_exit_helpers`, D-964-07), then signals the
/// stamped pids.
pub(crate) fn steambridge_exit_drain(bound: Duration) -> bool {
    match gamelib_steambridge::session::current() {
        Some(ctx) => gamelib_steambridge::session::stop::exit_stop(&ctx, bound),
        None => false,
    }
}

/// Stops every helper when the sidecar's stdout ends (96-13, T-96-30), and nothing else: **it never ends a running
/// bridged session** (96.2 plan-time decision Q5, 96.2-13).
///
/// The reason: the game is the player's, and a dead sidecar is no reason to end it. Rust's own session monitor still
/// ends each session normally when its game exits (its record, its monitor and the owner's session set all live on
/// the Rust side, and the owner's TypeScript set is the only one a sidecar EOF empties, `on_sidecar_eof_steamlib`). What
/// the dead sidecar does take away is the one caller who could press Stop, so the helpers' playing claims, which would
/// otherwise be held with nobody to release them, are released here. Quitting GameLib is the other case and is the
/// `steambridge` exit drain's ([`steambridge_exit_drain`]), which does end the games with GameLib (D-07).
///
/// A stop and no wait (each helper's end runs through `gamelib-proc`); 0 before the helper context is installed. Logs
/// the count only.
pub(crate) fn on_sidecar_eof_stop_helpers() -> usize {
    let n = gamelib_steambridge::helper::current().map_or(0, |ctx| ctx.registry.stop_all());
    shell_log(&format!("bridge helpers stopped on sidecar EOF: {n}"));
    n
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
    home: &Path,
) -> HelperCtx {
    let shutdown = global().clone();
    let home = home.to_path_buf();
    HelperCtx {
        spawner: Arc::new(ProcHelperSpawner::new(shutdown.clone())),
        probe: Arc::new(TcpHelperProbe),
        clock: Arc::new(SystemHelperClock::new(shutdown.clone())),
        pin: Arc::new(ShellSteamApiPin(Arc::new(PinCore::new(
            Arc::new(depot_dispatch::resolve_steam_api_pin),
            cfg!(target_os = "macos"),
            STEAM_API_PIN_WAIT,
            shutdown.clone(),
        )))),
        offline: Arc::new(ShellOfflineChoice {
            steam_root: Box::new(move || {
                let found = gamelib_steamfiles::discover::discover_default().path;
                if found.is_empty() {
                    home.join("Library/Application Support/Steam")
                } else {
                    PathBuf::from(found)
                }
            }),
        }),
        library: Arc::new(ShellHelperLibrary),
        notice_seq: Arc::new(ShellNoticeSeq {
            read: Box::new(|| gamelib_steampoll::dispatch("steampoll_next_notice_seq", &[])),
            last: Mutex::new(0.0),
        }),
        frontend,
        opener,
        helper_run,
        helper_path: steaminstall_dispatch::lexically_guarded_bundled_helper(bundled),
        state_root: user_data.join("steam-bridge"),
        platform: bridge_platform(),
        other_session_check_enabled: Arc::new(|| {
            std::env::var("GAMELIB_STEAM_OTHER_SESSION_CHECK").map_or(true, |v| v != "off")
        }),
        steam_wait: SteamWaitSchedule::DEFAULT,
        // The helper's waits and spawns hold the app-wide shutdown, so a quit ends them (D-02).
        shutdown,
        registry: Arc::new(gamelib_steambridge::helper::registry::Registry::new()),
    }
}

/// The bottle lifecycle's context over `home` (96.1-06): the engine's in-process ops behind [`ShellBridgeEngine`] and the
/// app-wide shutdown (G-95-2), so a quit drains a running settle reap and drops a pending one. Pure: nothing is read,
/// written or started; the settle timer's runtime is built on the first schedule.
fn bottle_ctx(home: &Path) -> BottleCtx {
    BottleCtx::new(
        Arc::new(ShellBridgeEngine),
        home.to_path_buf(),
        global().clone(),
    )
}

/// The helper context over the shell's production ports (96-13). Plain handles only; see [`helper_ctx_over`].
fn helper_ctx(app: &AppHandle, user_data: &Path, home: &Path) -> HelperCtx {
    let bundled = steampoll_dispatch::bundled_bridge_helper_path(app);
    helper_ctx_over(
        Arc::new(steaminstall_dispatch::ShellFrontend::new(app)),
        Arc::new(BackgroundSteamOpener::new(Arc::new(
            steaminstall_dispatch::ShellOpener::new(app),
        ))),
        Arc::new(steaminstall_dispatch::ShellHelperRun::new(bundled.clone())),
        bundled.as_deref(),
        user_data,
        home,
    )
}

/// What a spawn answers when the launch context is not installed yet (a launch before the boot).
const WINE_LAUNCH_NOT_READY: &str = "steambridge:wine-not-ready";

/// What the wine launcher's exit answers when the wine command was refused (an invalid wine) and so ran nothing.
const WINE_NOT_RUN: &str = "wine-not-run";

/// What the wine launcher's exit answers when its task ended without an answer (a panic, a runtime that went away).
const WINE_TASK_ENDED: &str = "wine-task-ended";

/// Where [`ShellWineLaunch`] finds the launch context at every spawn.
type LaunchLookup = Box<dyn Fn() -> Option<Arc<gamelib_launch::ctx::LaunchCtx>> + Send + Sync>;

/// The wine host facts of one spawn: the process environment and the Darwin release.
type WineHostFacts = Box<dyn Fn() -> gamelib_wine::wine_cmd::WineHost + Send + Sync>;

/// The wine launcher's output as the bridge handles it (96.2-10, T-96.2-23): the whole of it goes to the bounded
/// per-launch wine log when the launch named one, and, when the launch is an overlay one, the shim's own trace lines go
/// to the shell log by the TypeScript rule ([`ShimLineForwarder`]: at most 50 lines of at most 512 characters, control
/// characters stripped). Nothing else is logged: the game's output is not the log's to keep.
struct WineOutput {
    log: Mutex<Option<BoundedWineLog>>,
    shim: Option<Mutex<ShimLineForwarder>>,
    launch: Arc<gamelib_launch::ctx::LaunchCtx>,
    app_id: String,
    /// Where the launcher's stamped pid goes once the child has started (96.2-13).
    pid_sink: gamelib_steambridge::session::ports::PidSink,
}

impl gamelib_launch::runner::stream::OutputSink for WineOutput {
    /// The launcher's pid, read the moment it started: stamped with its start time (`probe::start_time`) so a later
    /// signal can never land on a reused pid, and handed to the session. A pid whose stamp cannot be read (already gone)
    /// is not handed over.
    fn helper_spawned(&self, pid: u32) {
        if let Some(stamp) = gamelib_proc::probe::start_time(pid) {
            (self.pid_sink)(gamelib_proc::kill_tree::StampedPid { pid, stamp });
        }
    }

    fn chunk(&self, _pipe: gamelib_core::process::Pipe, text: &str) {
        if let Some(log) = self.log.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            log.append(text);
        }
        if let Some(shim) = &self.shim {
            shim.lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(text, |line| {
                    self.launch.log_sink.general(
                        gamelib_log::Prefix::Steam,
                        gamelib_log::Level::Info,
                        &format!("SteamGame: appId {} {line}", self.app_id),
                    );
                });
        }
    }
}

/// [`WineLaunch`] over `gamelib-launch`'s launch variant of the wine command (96.2-10, D-06, D-07): the bridged wine
/// launcher is started from data as a `SpawnClass::Helper` child (its own process group, a `ChildSet` entry and a reaper,
/// so it stops with GameLib, D-07), the bottled one as a `SpawnClass::Game` child (PD-02, decided 2026-12-12 in 96.4-02:
/// a bottled game outlives a GameLib quit), on the session runtime, and never waited for by the launch: the future the
/// spawn returns is the exit. The command is the input's parts exactly (T-96.2-16): no
/// shell, no argv built from anything else. The prefix check is skipped (the bottle is the app's own) and the run does not
/// wait for the wineserver (`wait` is false).
///
/// The launch context and the host facts are read at every spawn, so a launch before the boot answers
/// [`WINE_LAUNCH_NOT_READY`] and a changed environment is seen. A refused wine command answers `error:
/// "wine-not-run"`, so the session takes its rejected-launch arm instead of waiting out the 180 s deadline; a child a
/// signal ended answers no code and no error. The launcher's pid is not known when the spawn answers (the child starts on
/// a task), so it comes through the spec's `pid_sink` instead of the answer: the variant's helper path hands it to the
/// output sink the moment the child has started, and [`WineOutput::helper_spawned`] stamps it and passes it on (96.2-13).
struct ShellWineLaunch {
    launch: LaunchLookup,
    host: WineHostFacts,
}

impl ShellWineLaunch {
    /// The production port: the shell's installed launch context and the process's wine host facts.
    fn production() -> ShellWineLaunch {
        ShellWineLaunch::over(
            Box::new(|| launch_dispatch::launch_ctx().cloned()),
            Box::new(|| serde_json::from_value(wine_dispatch::wine_run_host()).unwrap_or_default()),
        )
    }

    fn over(launch: LaunchLookup, host: WineHostFacts) -> ShellWineLaunch {
        ShellWineLaunch { launch, host }
    }
}

/// The launch variant's spawn class of a session's [`WineSpawnClass`] (96.3-03, D-07, PD-02): the bridged launcher is
/// a `Helper` (stops with GameLib, D-07), the bottled one a `Game` (outlives it; PD-02, decided 2026-12-12 in 96.4-02).
fn spawn_class_arg(class: WineSpawnClass) -> gamelib_launch::runner::call_runner::SpawnClassArg {
    use gamelib_launch::runner::call_runner::SpawnClassArg;
    match class {
        WineSpawnClass::Helper => SpawnClassArg::Helper,
        WineSpawnClass::Game => SpawnClassArg::Game,
    }
}

impl WineLaunch for ShellWineLaunch {
    fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
        use gamelib_launch::runner::wine_command::{launch_wine_command, LaunchWineCommandArgs};
        use gamelib_wine::wine_cmd::command::WineCommandOptions;

        let launch = (self.launch)().ok_or_else(|| WINE_LAUNCH_NOT_READY.to_string())?;
        let host = (self.host)();
        let app_id = spec.app_id.clone();
        let wine_log = spec.wine_log.clone();
        let shim_lines = spec.forward_shim_trace;
        let pid_sink = spec.pid_sink.clone();
        let spawn_class = spawn_class_arg(spec.spawn_class);
        let args = LaunchWineCommandArgs {
            stream_id: String::new(),
            game_settings: Some(spec.settings),
            command_parts: spec.command_parts,
            wait: spec.wait,
            proton_verb: Some(spec.proton_verb.to_string()),
            install_folder_name: None,
            game_install_path: None,
            // A key of its own, so a tracked kill of this launch cannot name another game's run (the prefix, the
            // default key, is empty for a CrossOver bottle).
            options: Some(WineCommandOptions {
                track_key: Some(format!("steambridge-{app_id}")),
                ..WineCommandOptions::default()
            }),
            // The bottled launch has no start folder (the TypeScript passed none): an empty one is none, not "".
            start_folder: Some(spec.start_folder).filter(|folder| !folder.is_empty()),
            skip_prefix_check: spec.skip_prefix_check,
            ignore_logging: false,
            resolve_on_exit: false,
            log_targets: Vec::new(),
            log_message_prefix: None,
            observe: false,
            spawn_class,
        };
        let exit = gamelib_steambridge::session::runtime::spawn_joined(async move {
            let sink = Arc::new(WineOutput {
                log: Mutex::new(
                    wine_log
                        .as_deref()
                        .and_then(|path| BoundedWineLog::open(Path::new(path))),
                ),
                shim: shim_lines.then(|| Mutex::new(ShimLineForwarder::new())),
                launch: Arc::clone(&launch),
                app_id,
                pid_sink,
            });
            let result = launch_wine_command(&launch, args, &host, sink).await;
            if result.ran {
                WineExit {
                    code: result.code,
                    error: None,
                }
            } else {
                WineExit {
                    code: None,
                    error: Some(WINE_NOT_RUN.to_string()),
                }
            }
        })?;
        Ok(WineChild {
            exit: Box::pin(async move {
                exit.await.unwrap_or_else(|| WineExit {
                    code: None,
                    error: Some(WINE_TASK_ENDED.to_string()),
                })
            }),
        })
    }
}

/// [`SidecarFrames`] over the shell's sidecar frame writer (`engine_dispatch::send_frame_to_sidecar`, the one the
/// engine's UI uses): one `send` frame, the payload as its one argument. Best effort: no sidecar, or a dead pipe, is the
/// sidecar being gone, which its EOF handling owns.
struct ShellSidecarFrames;

impl SidecarFrames for ShellSidecarFrames {
    fn send(&self, channel: &str, payload: Value) {
        engine_dispatch::send_frame_to_sidecar(channel, vec![payload]);
    }
}

/// Where the session ports below find the engine context at every call (the boot order never matters, and a test hands
/// its own).
type EngineLookup = Box<dyn Fn() -> Option<Arc<gamelib_engine::ctx::EngineCtx>> + Send + Sync>;

/// [`SessionDeadline`] over the engine's launch deadline timer (96.2-10): arms `DeadlineKind::Effect` on the engine
/// context for the engine's 180 s, so the session's own callback runs when the timer fires and nothing goes to the
/// sidecar. The engine keeps one deadline per appId, so arming again supersedes the earlier one. `Err` carries the
/// engine's own fixed word (`bad-args` for a key that is not an engine key, `not-shared`, `no-runtime`) or
/// `engine:not-ready` before the engine context exists; the launch then goes on without a deadline.
struct ShellSessionDeadline {
    engine: EngineLookup,
    delay: Duration,
}

impl ShellSessionDeadline {
    fn production() -> ShellSessionDeadline {
        ShellSessionDeadline {
            engine: Box::new(|| engine_dispatch::engine_ctx().cloned()),
            delay: Duration::from_millis(gamelib_engine::launch::deadline::LAUNCH_DEADLINE_MS),
        }
    }
}

impl SessionDeadline for ShellSessionDeadline {
    fn arm(&self, app_id: &str, effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
        use gamelib_engine::launch::deadline::{arm_for, DeadlineEffect, DeadlineKind};
        let engine = (self.engine)().ok_or_else(|| "engine:not-ready".to_string())?;
        arm_for(
            &engine,
            app_id,
            DeadlineKind::Effect(DeadlineEffect::from_boxed(effect)),
            self.delay,
        )
        .map_err(|e| e.as_str().to_string())
    }

    fn cancel(&self, app_id: &str, reason: CancelReason) -> bool {
        (self.engine)()
            .is_some_and(|engine| gamelib_engine::launch::deadline::cancel(&engine, app_id, reason))
    }

    fn stand_down(&self, app_id: &str) -> bool {
        (self.engine)().is_some_and(|engine| {
            gamelib_engine::launch::deadline::stand_down_without_monitor(&engine, app_id)
        })
    }
}

/// [`SessionDialogs`] over the engine's refused-launch dialog (96.2-10): the catalogue copy rendered as plain text in the
/// profile's language (the install context's catalogue, the one every bridge copy uses, G-95.2-3: the engine context's own
/// catalogue is empty), then `show_engine_dialog` for the OS notification, the window raise and the in-app dialog. A
/// copy the catalogue lacks falls back to its inline English default. Nothing is shown before the engine context exists.
/// The dialog's ack task needs a runtime, so the caller is a session task.
struct ShellSessionDialogs {
    engine: EngineLookup,
    catalog: Box<dyn Fn() -> Option<Arc<gamelib_i18n::Catalog>> + Send + Sync>,
}

impl ShellSessionDialogs {
    fn production() -> ShellSessionDialogs {
        ShellSessionDialogs {
            engine: Box::new(|| engine_dispatch::engine_ctx().cloned()),
            catalog: Box::new(|| steaminstall_dispatch::op_ctx().map(|ctx| ctx.catalog)),
        }
    }
}

/// The inline English default of a session copy key: what the catalogue answers when it lacks the key.
fn session_copy_default(key: &str) -> &str {
    use gamelib_steambridge::bottled::launch::{
        CROSSOVER_REQUIRED_BODY_DEFAULT, CROSSOVER_REQUIRED_BODY_KEY, REASON_BROKEN_DEFAULT,
        REASON_BROKEN_KEY, REASON_EXPIRED_DEFAULT, REASON_EXPIRED_KEY, REASON_MISSING_DEFAULT,
        REASON_MISSING_KEY,
    };
    use gamelib_steambridge::session::effects::{
        DIDNT_START_BODY_DEFAULT, DIDNT_START_BODY_KEY, DIDNT_START_TITLE_DEFAULT,
        DIDNT_START_TITLE_KEY, EXITED_BEFORE_START_BODY_DEFAULT, EXITED_BEFORE_START_BODY_KEY,
    };
    match key {
        DIDNT_START_TITLE_KEY => DIDNT_START_TITLE_DEFAULT,
        DIDNT_START_BODY_KEY => DIDNT_START_BODY_DEFAULT,
        EXITED_BEFORE_START_BODY_KEY => EXITED_BEFORE_START_BODY_DEFAULT,
        CROSSOVER_REQUIRED_BODY_KEY => CROSSOVER_REQUIRED_BODY_DEFAULT,
        REASON_EXPIRED_KEY => REASON_EXPIRED_DEFAULT,
        REASON_BROKEN_KEY => REASON_BROKEN_DEFAULT,
        REASON_MISSING_KEY => REASON_MISSING_DEFAULT,
        other => other,
    }
}

impl SessionDialogs for ShellSessionDialogs {
    fn show(
        &self,
        app_id: &str,
        kind: &str,
        title_key: &str,
        body_key: &str,
        params: &serde_json::Map<String, Value>,
    ) {
        use gamelib_engine::launch::dialogs::{show_engine_dialog, Notice};
        let Some(engine) = (self.engine)() else {
            return;
        };
        let catalog = (self.catalog)().unwrap_or_default();
        let none = serde_json::Map::new();
        let title = catalog.t_unescaped(title_key, session_copy_default(title_key), &none);
        let body = catalog.t_unescaped(body_key, session_copy_default(body_key), params);
        show_engine_dialog(
            &engine,
            &Notice {
                key: app_id,
                title: &title,
                body: &body,
                tag: kind,
            },
        );
    }

    /// The titled dialog of 96.3-03: `title` is the game's own title text, and the body is rendered with `reason` the
    /// catalogue copy of `reason_key` (rendered first, plain text, params verbatim).
    fn show_titled(
        &self,
        app_id: &str,
        kind: &str,
        title: &str,
        body_key: &str,
        reason_key: &str,
        params: &serde_json::Map<String, Value>,
    ) {
        use gamelib_engine::launch::dialogs::{show_engine_dialog, Notice};
        let Some(engine) = (self.engine)() else {
            return;
        };
        let catalog = (self.catalog)().unwrap_or_default();
        let none = serde_json::Map::new();
        let reason = catalog.t_unescaped(reason_key, session_copy_default(reason_key), &none);
        let mut with_reason = params.clone();
        with_reason.insert("reason".to_string(), Value::String(reason));
        let body = catalog.t_unescaped(body_key, session_copy_default(body_key), &with_reason);
        show_engine_dialog(
            &engine,
            &Notice {
                key: app_id,
                title,
                body: &body,
                tag: kind,
            },
        );
    }
}

/// [`WindowRaiser`] over `gamelib-launch`'s `raise_wine_window` (96.2-10): the raise (up to twelve attempts, then a
/// settle re-raise) runs as a task of its own on the session runtime, holding the launch context's `wine-window-raise`
/// registrant and ending on the shutdown token. Nothing happens before the launch context exists. Best effort: it never
/// fails and never blocks the monitor.
struct ShellWindowRaiser {
    launch: LaunchLookup,
}

impl WindowRaiser for ShellWindowRaiser {
    fn raise(&self, _app_id: &str, target: &RaiseTarget) {
        use gamelib_launch::raise::{raise_wine_window, RaiseArgs};
        let Some(launch) = (self.launch)() else {
            return;
        };
        let args = RaiseArgs {
            context: target.context.clone(),
            pids: Some(target.pids.clone()),
            process_names: Some(target.process_names.clone()),
        };
        // The answer (a future of the task's end) is not read: the raise is fire and forget.
        let _ = gamelib_steambridge::session::runtime::spawn_joined(async move {
            raise_wine_window(&launch, args).await;
        });
    }
}

/// [`PlaySessions`] over `gamelib-launch`'s runs-for-me record (96.2-10): a session of at least the monitor's threshold
/// makes an unset game `auto` and pushes `runsForMeChanged`; a game the user chose is never changed. macOS only (the
/// record's own rule). Nothing happens before the launch context exists, and a store that refuses is the record's own
/// fixed warning, never a failed stop.
struct ShellPlaySessions {
    launch: LaunchLookup,
}

impl PlaySessions for ShellPlaySessions {
    fn record(&self, app_id: &str, duration_ms: u64) {
        use gamelib_launch::funnel::playtime::record_play_session;
        use gamelib_launch::runner::RunnerName;
        let Some(launch) = (self.launch)() else {
            return;
        };
        let elapsed = i64::try_from(duration_ms).unwrap_or(i64::MAX);
        record_play_session(
            &launch,
            app_id,
            RunnerName::Steam,
            elapsed,
            launch.engine.platform,
        );
    }
}

/// [`ProcessLister`] over the engine's `ps` listing with its `pgrep` fallback (96.2-10), through the engine context's
/// spawn seam (`SpecProcRunner` in the shell, so each listing is a registered, reaped child). The listing is polled by
/// the monitor's task on the session runtime. A failure of both is the fixed `listing-unavailable` word; the text of the
/// failure is dropped (a listing is every process's command line, T-28-04).
struct ShellProcessLister {
    engine: EngineLookup,
}

impl ProcessLister for ShellProcessLister {
    fn list(&self) -> gamelib_core::process::BoxFuture<Result<String, &'static str>> {
        let engine = (self.engine)();
        Box::pin(async move {
            let Some(engine) = engine else {
                return Err(gamelib_steambridge::session::ports::LISTING_UNAVAILABLE);
            };
            gamelib_engine::launch::process_listing::list_processes(&engine)
                .await
                .map_err(|_| gamelib_steambridge::session::ports::LISTING_UNAVAILABLE)
        })
    }
}

/// The row of the Steam account document, which also holds the Steam bottle's config (`bottleName`,
/// `wineCrossoverBottle`, `wineVersion`, `provisioned`).
const BOTTLE_CONFIG_ROW: &str = "steam_store/config";

/// Where the bottled ports find the Steam config document at every call (opened on first use, never at boot).
type BottleStoreLookup = Box<dyn Fn() -> Option<Arc<gamelib_store::host::Store>> + Send + Sync>;

/// [`gamelib_steambridge::bottled::BottleConfig`] over the `steam_store/config` row (96.3-03), the shape of the steamsvc
/// `ShellConfigPort`: a change applies with origin Rust, so the sidecar's mirror and the renderer hear it. The error
/// words carry the store's error kind and never a path.
struct ShellBottleConfig {
    store: BottleStoreLookup,
}

impl gamelib_steambridge::bottled::BottleConfig for ShellBottleConfig {
    fn get(&self, key: &str) -> Option<Value> {
        (self.store)()?.get(key).map(|value| value.to_value())
    }

    fn set(&self, key: &str, value: Value) -> Result<(), String> {
        let store =
            (self.store)().ok_or_else(|| "steambridge:bottle-config-unavailable".to_string())?;
        store
            .set(key, gamelib_store::json::Json::from(value))
            .map_err(|e| format!("steambridge:bottle-config-set:{}", e.kind()))
    }
}

/// A shell handler: one argument list in, the op's answer or its refusal word out.
#[cfg(test)]
type RpcHandler = fn(&[Value]) -> Result<Value, String>;

/// Reads one library entry (by app id) as JSON.
type BottledEntryFn = Box<dyn Fn(&str) -> Option<Value> + Send + Sync>;

/// [`gamelib_steambridge::bottled::BottledLibrary`] over the owner's library entry: `install.install_path`, the way
/// [`gamelib_steambridge::prod::OwnerSessionLibrary`] reads the title. `entry` answers the entry as JSON.
struct ShellBottledLibrary {
    entry: BottledEntryFn,
}

impl ShellBottledLibrary {
    fn production() -> ShellBottledLibrary {
        ShellBottledLibrary {
            entry: Box::new(|app_id| {
                gamelib_steamlib::dispatch::facade::current()?
                    .get(app_id)
                    .map(|entry| entry.to_value())
            }),
        }
    }
}

impl gamelib_steambridge::bottled::BottledLibrary for ShellBottledLibrary {
    fn install_path(&self, app_id: &str) -> Option<String> {
        (self.entry)(app_id)?
            .get("install")?
            .get("install_path")?
            .as_str()
            .map(str::to_string)
            .filter(|path| !path.is_empty())
    }
}

/// What `getFactoryDefaults()` reads from process state the engine context does not carry (the same facts the Epic
/// path reads). The Steam root is left unset: the bottle's wine launch reads `winePrefix`, `wineVersion` and the
/// launch settings, none of which depends on it, and discovering it would be boot work for nothing.
fn bottled_settings_facts() -> gamelib_engine::config::SettingsFacts {
    gamelib_engine::config::SettingsFacts {
        is_flatpak: std::env::var("FLATPAK_ID").is_ok_and(|value| !value.is_empty()),
        steam_root_default: None,
        program_files_x86: std::env::var("PROGRAMFILES(X86)").ok(),
    }
}

/// The protected bottle names the head's per-game bottle guard sees, as the TypeScript passed them
/// (`protectedBottleNames`): the stored Phase 17 `bottleName` (the `steam_store/config` row), then the merged global
/// `wineCrossoverBottle`. [`install_bridge_head`] hands it to `ProdHeadOps`.
fn bridge_protected_names(user_data: &Path) -> Vec<String> {
    use gamelib_steambridge::bottled::BottleConfig;
    let config = ShellBottleConfig {
        store: {
            let user_data = user_data.to_path_buf();
            Box::new(move || open_steam_store(&user_data, BOTTLE_CONFIG_ROW))
        },
    };
    let stored = config.get("bottleName");
    let merged = engine_dispatch::engine_ctx().map(|engine| {
        gamelib_engine::config::global_settings_merged(engine, &bottled_settings_facts())
    });
    let crossover = merged
        .as_ref()
        .and_then(|settings| settings.get("wineCrossoverBottle"))
        .and_then(Value::as_str);
    gamelib_steambridge::head::prod::protected_bottle_names(
        stored.as_ref().and_then(Value::as_str),
        crossover,
    )
}

/// [`gamelib_steambridge::bottled::GlobalSettings`] over the engine context's merged global settings
/// (`GlobalConfig.getSettings()`). `Null` before the engine context exists.
struct ShellGlobalSettings {
    engine: EngineLookup,
}

impl gamelib_steambridge::bottled::GlobalSettings for ShellGlobalSettings {
    fn settings(&self) -> Value {
        match (self.engine)() {
            Some(engine) => Value::Object(gamelib_engine::config::global_settings_merged(
                &engine,
                &bottled_settings_facts(),
            )),
            None => Value::Null,
        }
    }
}

/// [`gamelib_steambridge::bottled::CrossoverLocator`] over `engine_cx_resolve_bin_dir` with the hints (96.3-03), as the
/// TypeScript `resolveCrossoverWine` built it: the `WineInstallation` of the located CrossOver, only when its `wine`
/// exists. The engine op blocks on the engine's own runtime, so it runs on a plain OS thread (it answers
/// `wrong-thread` inside a tokio runtime); the caller joins it, and the op is bounded by the engine.
struct ShellCrossoverLocator {
    resolve: Arc<dyn Fn(Vec<String>) -> Option<String> + Send + Sync>,
}

impl ShellCrossoverLocator {
    fn production() -> ShellCrossoverLocator {
        ShellCrossoverLocator {
            resolve: Arc::new(|hints| {
                let engine = engine_dispatch::engine_ctx().cloned()?;
                match gamelib_engine::dispatch_sync(
                    "engine_cx_resolve_bin_dir",
                    &[json!({ "hintWineBins": hints })],
                    &engine,
                ) {
                    Ok(Value::String(dir)) if !dir.is_empty() => Some(dir),
                    _ => None,
                }
            }),
        }
    }
}

impl gamelib_steambridge::bottled::CrossoverLocator for ShellCrossoverLocator {
    fn wine(&self, hints: &[String]) -> Option<Value> {
        let resolve = Arc::clone(&self.resolve);
        let hints = hints.to_vec();
        let dir = std::thread::Builder::new()
            .name("steambridge-cx-locate".to_string())
            .spawn(move || resolve(hints))
            .ok()?
            .join()
            .ok()??;
        let bin = Path::new(&dir).join("wine");
        if !bin.exists() {
            return None;
        }
        Some(json!({
            "bin": bin.to_string_lossy(),
            "name": "CrossOver (Steam bottle runtime)",
            "type": "crossover",
            "wineserver": Path::new(&dir).join("wineserver").to_string_lossy(),
        }))
    }
}

use gamelib_steambridge::bottled::ScriptRaiser;

/// What the shell does to hide GameLib (its app hide, macOS only).
type HideApp = Arc<dyn Fn() + Send + Sync>;

/// The one answer of a plain OS thread to an async caller: set once, read once, woken on set.
struct ThreadAnswer {
    slot: Arc<AnswerSlot>,
}

/// The answer and the waker of the task that is waiting for it.
type AnswerSlot = Mutex<(Option<Result<String, String>>, Option<std::task::Waker>)>;

impl std::future::Future for ThreadAnswer {
    type Output = Result<String, String>;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(answer) = slot.0.take() {
            return std::task::Poll::Ready(answer);
        }
        slot.1 = Some(cx.waker().clone());
        std::task::Poll::Pending
    }
}

/// [`gamelib_steambridge::bottled::ScriptRaiser`] (96.3-04): `osascript -e <script>` through `Command::output()` on a plain
/// OS thread (a short probe, Rust shutdown contract rule 1; the raise loop races the shutdown token, so a run that is
/// still waiting on the Automation consent prompt never holds the exit), stdout as the answer. The app hide is the
/// shell's own, over a closure. Only a constant of the crate's `bottled::raise` reaches `run` (T-96.3-09). The error
/// words are fixed and carry neither the script nor osascript's own text.
struct ShellScriptRaiser {
    program: String,
    hide: HideApp,
}

impl ShellScriptRaiser {
    fn production(hide: HideApp) -> ShellScriptRaiser {
        ShellScriptRaiser {
            program: "osascript".to_string(),
            hide,
        }
    }
}

impl ScriptRaiser for ShellScriptRaiser {
    fn run(&self, script: &str) -> gamelib_core::process::BoxFuture<Result<String, String>> {
        let program = self.program.clone();
        let script = script.to_string();
        let slot: Arc<AnswerSlot> = Arc::new(Mutex::new((None, None)));
        let answer = Arc::clone(&slot);
        let started = std::thread::Builder::new()
            .name("steambridge-osascript".to_string())
            .spawn(move || {
                let result = std::panic::catch_unwind(|| {
                    match std::process::Command::new(&program)
                        .arg("-e")
                        .arg(&script)
                        .output()
                    {
                        Ok(out) if out.status.success() => {
                            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
                        }
                        Ok(_) => Err("osascript-failed".to_string()),
                        Err(_) => Err("osascript-not-started".to_string()),
                    }
                })
                .unwrap_or_else(|_| Err("osascript-panicked".to_string()));
                let mut slot = answer.lock().unwrap_or_else(|e| e.into_inner());
                slot.0 = Some(result);
                if let Some(waker) = slot.1.take() {
                    waker.wake();
                }
            });
        if started.is_err() {
            return Box::pin(async { Err("osascript-thread-not-started".to_string()) });
        }
        Box::pin(ThreadAnswer { slot })
    }

    fn hide_app(&self) {
        (self.hide)();
    }
}

/// [`gamelib_steambridge::bottled::LocalZone`] (96.3-06): the host's local-time offset at a Unix time, `localtime_r`'s
/// `tm_gmtoff`, as `steamcm_dispatch`'s `WrapHost::local_utc_offset_secs` answers it. The Steam client stamps its logs in
/// local time, so the waiting check reads them in this zone. Windows answers UTC (bottled Steam is macOS only).
struct ShellLocalZone;

impl gamelib_steambridge::bottled::LocalZone for ShellLocalZone {
    fn offset_secs(&self, unix_secs: i64) -> i64 {
        #[cfg(unix)]
        {
            let t: libc::time_t = unix_secs as libc::time_t;
            // SAFETY: `localtime_r` writes only into the zeroed `tm` we own.
            let mut tm: libc::tm = unsafe { std::mem::zeroed() };
            let p = unsafe { libc::localtime_r(&t, &mut tm) };
            if p.is_null() {
                0
            } else {
                tm.tm_gmtoff
            }
        }
        #[cfg(not(unix))]
        {
            let _ = unix_secs;
            0
        }
    }
}

/// How long a bottled Stop waits for a game's processes to leave after the polite request before it forces them (OD-B).
const GAME_KILL_GRACE: Duration = Duration::from_secs(2);

/// [`gamelib_steambridge::session::ports::GameKiller`] (96.3-06, OD-B): ends exactly the stamped game pids a bottled Stop
/// hands it, through `gamelib_proc::kill_tree::terminate_stamped_pids` on a plain OS thread of its own (the call waits up
/// to [`GAME_KILL_GRACE`]). Each pid is signalled alone and only while its start-time stamp is the recorded one, so a pid
/// another process took is `NotOurs` and untouched, and pid 0 and 1 are refused. The grace ends early on the shutdown
/// token, so a quit never waits on it, and the thread holds a registrant for as long as it runs (Rust shutdown contract
/// rule 2). No process group, no tree walk, no `wineserver`: the shared Steam bottle is never reached from here.
struct ProcGameKiller {
    shutdown: gamelib_core::shutdown::Shutdown,
    grace: Duration,
}

impl ProcGameKiller {
    fn production() -> ProcGameKiller {
        ProcGameKiller {
            shutdown: global().clone(),
            grace: GAME_KILL_GRACE,
        }
    }
}

impl gamelib_steambridge::session::ports::GameKiller for ProcGameKiller {
    fn terminate(
        &self,
        pids: Vec<gamelib_proc::kill_tree::StampedPid>,
    ) -> gamelib_core::process::BoxFuture<usize> {
        let registrant = self.shutdown.register("steambridge-game-kill");
        let token = self.shutdown.token().clone();
        let grace = self.grace;
        let slot: Arc<CountSlot> = Arc::new(Mutex::new((None, None)));
        let answer = Arc::clone(&slot);
        let started = std::thread::Builder::new()
            .name("steambridge-game-kill".to_string())
            .spawn(move || {
                let outcomes =
                    gamelib_proc::kill_tree::terminate_stamped_pids(&pids, grace, &|| {
                        token.is_cancelled()
                    });
                let signalled = outcomes
                    .iter()
                    .filter(|(_, outcome)| {
                        matches!(
                            outcome,
                            gamelib_proc::kill_tree::StampedOutcome::Terminated
                                | gamelib_proc::kill_tree::StampedOutcome::Killed
                        )
                    })
                    .count();
                // The registrant goes before the answer, so a caller that has the answer sees no registrant of this call.
                drop(registrant);
                let mut slot = answer.lock().unwrap_or_else(|e| e.into_inner());
                slot.0 = Some(signalled);
                if let Some(waker) = slot.1.take() {
                    waker.wake();
                }
            });
        if started.is_err() {
            return Box::pin(async { 0 });
        }
        Box::pin(ThreadCount { slot })
    }
}

/// The shell's [`gamelib_steambridge::session::ports::QuitWineserver`] (96.4-16, D-964-07): the quit's per-bottle
/// `wineserver -k` in each bridged per-game bottle.
///
/// Called only from the exit drain, through `session::stop::exit_stop` (`ctx.quit_wineserver`). Every kill is one plain
/// `std::process::Command` handed to `gamelib_proc::spawn::run_exit_helpers` (label `steambridge-quit-wineserver`),
/// which runs them concurrently as `SpawnClass::Helper` children inside `bound`, holds a shutdown registrant for the
/// call and never reads the token. It is deliberately not a `ProcSpec` run (refused once the token is cancelled, which
/// it is when a drain runs) and not a bare child spawn.
///
/// The child inherits GameLib's environment (the declared real-profile arm of the two-profile rule, as the engine's
/// `kill_bottle_wineserver` does); only the kill's extra environment and `WINEPREFIX` are set. `WINEPREFIX` is set last
/// from the kill's `prefix`, replacing any `WINEPREFIX` in the extra environment, so the kill can only reach the bottle
/// the session's record names (T-96.4-47). No path is logged.
struct ShellQuitWineserver;

impl gamelib_steambridge::session::ports::QuitWineserver for ShellQuitWineserver {
    fn kill_all(
        &self,
        kills: Vec<gamelib_steambridge::session::ports::QuitKill>,
        bound: Duration,
    ) -> usize {
        let cmds: Vec<std::process::Command> = kills
            .iter()
            .map(|kill| {
                let mut cmd = std::process::Command::new(&kill.wineserver);
                cmd.arg("-k");
                for (key, value) in kill.env.iter().filter(|(key, _)| key != "WINEPREFIX") {
                    cmd.env(key, value);
                }
                cmd.env("WINEPREFIX", &kill.prefix);
                cmd
            })
            .collect();
        gamelib_proc::spawn::run_exit_helpers(cmds, "steambridge-quit-wineserver", bound)
            .iter()
            .filter(|run| matches!(run.end, gamelib_proc::spawn::ExitHelperEnd::Exited(_)))
            .count()
    }
}

/// The count and the waker of the task waiting for a plain OS thread's count.
type CountSlot = Mutex<(Option<usize>, Option<std::task::Waker>)>;

/// The one count a plain OS thread answers an async caller: set once, read once, woken on set.
struct ThreadCount {
    slot: Arc<CountSlot>,
}

impl std::future::Future for ThreadCount {
    type Output = usize;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = slot.0.take() {
            return std::task::Poll::Ready(count);
        }
        slot.1 = Some(cx.waker().clone());
        std::task::Poll::Pending
    }
}

/// The answer and the waker of the task that is waiting for it (a `None` answer: the work panicked).
type ThreadSlot<T> = Mutex<(Option<Option<T>>, Option<std::task::Waker>)>;

/// The one answer of a plain OS thread to an async caller (a generic [`ThreadAnswer`]): set once, read once, woken on set.
/// `None` when the work panicked.
struct ThreadResult<T> {
    slot: Arc<ThreadSlot<T>>,
}

impl<T> std::future::Future for ThreadResult<T> {
    type Output = Option<T>;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(answer) = slot.0.take() {
            return std::task::Poll::Ready(answer);
        }
        slot.1 = Some(cx.waker().clone());
        std::task::Poll::Pending
    }
}

/// Runs `work` on a plain OS thread of its own and answers a future of its result (`None` when it panicked or the thread
/// did not start). The setup's two blocking port calls (the Wine check and the engine listing) run through it: both reach
/// ops that build or block on a runtime of their own, which is illegal on a runtime thread. The work is bounded by what
/// bounds the op (the check's dialog and download hold their own registrants and end on the shutdown token).
fn on_own_thread<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> gamelib_core::process::BoxFuture<Option<T>> {
    let slot: Arc<ThreadSlot<T>> = Arc::new(Mutex::new((None, None)));
    let answer = Arc::clone(&slot);
    let started = std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok();
            let mut slot = answer.lock().unwrap_or_else(|e| e.into_inner());
            slot.0 = Some(result);
            if let Some(waker) = slot.1.take() {
                waker.wake();
            }
        });
    if started.is_err() {
        return Box::pin(std::future::ready(None));
    }
    Box::pin(ThreadResult { slot })
}

/// The download half of the services' spawn port, for the bottled setup's installer fetch (96.3-08): the same https-only,
/// `.part`-then-rename download the guided client install uses ([`steamsvc_dispatch::download_to`]). It opens no URL and
/// starts no helper: the setup's installer is started through the session's wine launch, never from here.
struct ShellDownloadPort;

impl gamelib_steamsvc::ports::SpawnPort for ShellDownloadPort {
    fn open_url(&self, _url: &str) -> Result<(), String> {
        Err("not-supported".to_string())
    }

    fn spawn_helper<'a>(
        &'a self,
        _program: &'a str,
        _argv: &'a [String],
    ) -> gamelib_steamsvc::ports::PortFuture<'a, Result<gamelib_steamsvc::ports::HelperExit, String>>
    {
        Box::pin(async { Err("not-supported".to_string()) })
    }

    fn download<'a>(
        &'a self,
        url: &'a str,
        dest: &'a Path,
        progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> gamelib_steamsvc::ports::PortFuture<'a, Result<(), String>> {
        Box::pin(steamsvc_dispatch::download_to(url, dest, progress))
    }
}

/// [`gamelib_steambridge::bottled::SetupPayload`] (96.3-08) over the one `gamelib-steamsvc` payload fetch, of kind
/// `steam-bottle`: built once at boot, so its whole-download memory is the run's. Its progress frames go to the renderer as
/// `steamSetupDownloadProgress`.
struct ShellSetupPayload {
    fetcher: Arc<gamelib_steamsvc::client_setup::PayloadFetcher>,
}

impl ShellSetupPayload {
    fn production(app: &AppHandle) -> ShellSetupPayload {
        ShellSetupPayload {
            fetcher: Arc::new(gamelib_steamsvc::client_setup::PayloadFetcher::new(
                gamelib_steamsvc::client_setup::STEAM_BOTTLE_KIND,
                Arc::new(ShellDownloadPort),
                Arc::new(steampoll_dispatch::TauriFrontendEmitter(app.clone())),
            )),
        }
    }
}

impl gamelib_steambridge::bottled::SetupPayload for ShellSetupPayload {
    fn fetch(
        &self,
        url: &str,
        dest: &Path,
    ) -> gamelib_core::process::BoxFuture<Result<(), String>> {
        let fetcher = Arc::clone(&self.fetcher);
        let (url, dest) = (url.to_string(), dest.to_path_buf());
        Box::pin(async move { fetcher.fetch(&url, &dest).await })
    }
}

/// [`gamelib_steambridge::bottled::BottleWineCheck`] (96.3-08) over `launch_check_wine_before_launch` (the crate's
/// `checkWineBeforeLaunch`): the Wine self-heal for the reserved synthetic app, run on a plain thread (the op blocks on the
/// launch runtime). It answers whether the setup goes on and the engine the check settled on. The crate's answer also holds
/// writes for the TypeScript adapter to make (the synthetic app's game config and a freshly downloaded global default wine):
/// the setup makes neither (nothing reads the synthetic app's config, and the Steam bottle never takes a global default's
/// engine), so they are dropped here and the engine is stored only if it is a CrossOver one.
struct ShellBottleWineCheck;

impl gamelib_steambridge::bottled::BottleWineCheck for ShellBottleWineCheck {
    fn check(
        &self,
        app_name: &str,
        settings: Value,
    ) -> gamelib_core::process::BoxFuture<
        Result<gamelib_steambridge::bottled::WineCheckAnswer, String>,
    > {
        let flag = |key: &str| settings.get(key).and_then(Value::as_bool).unwrap_or(false);
        let args = json!({
            "appName": app_name,
            "runner": "steam",
            "wineVersion": settings.get("wineVersion").cloned().unwrap_or(Value::Null),
            "verboseLogs": flag("verboseLogs"),
            "disableLogs": flag("disableLogs"),
        });
        let given = settings.get("wineVersion").cloned();
        let reply = on_own_thread("steambridge-wine-check", move || {
            launch_dispatch::rpc_launch_check_wine_before_launch(&[args])
        });
        Box::pin(async move {
            match reply.await {
                Some(Ok(reply)) => Ok(gamelib_steambridge::bottled::WineCheckAnswer {
                    ok: reply["ok"].as_bool().unwrap_or(false),
                    wine_version: reply
                        .get("wineVersion")
                        .filter(|wine| !wine.is_null())
                        .cloned()
                        .or(given),
                }),
                Some(Err(word)) => Err(word),
                None => Err("wine-check-unavailable".to_string()),
            }
        })
    }
}

/// [`gamelib_steambridge::bottled::DetectedEngines`] (96.3-08, PD-10) over the `getAlternativeWine` discovery of
/// `wine_dispatch`: the `bin` of every engine GameLib finds on this machine. Called by the setup on a plain thread; the
/// discovery's own runtime is entered here. No engine context yet is no engine detected.
struct ShellDetectedEngines;

impl gamelib_steambridge::bottled::DetectedEngines for ShellDetectedEngines {
    fn bins(&self) -> Vec<String> {
        let found = tauri::async_runtime::block_on(wine_dispatch::get_alternative_wine_channel(
            wine_dispatch::wine_ctx().cloned(),
            Vec::new(),
            std::env::var("PATH").ok(),
        ));
        match found {
            Ok(Value::Array(engines)) => engines
                .iter()
                .filter_map(|engine| engine.get("bin").and_then(Value::as_str))
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// The bottled context (96.3-03) over the production ports. Pure: the config document is opened on first use, no file
/// is read, no task starts and no runtime is built (the engine op's runtime is the engine's own, on first use). `hide` is
/// the shell's app hide, which the window raise loop falls back to (96.3-04). `payload` is the setup's installer fetch
/// (96.3-08), built once at boot so its whole-download memory is the run's.
fn bottled_ctx(
    home: &Path,
    user_data: &Path,
    hide: HideApp,
    payload: Arc<dyn gamelib_steambridge::bottled::SetupPayload>,
) -> gamelib_steambridge::bottled::BottledCtx {
    let steam_support_path = user_data.join("steam_store");
    let user_data = user_data.to_path_buf();
    gamelib_steambridge::bottled::BottledCtx::new(global().clone(), home.to_path_buf())
        .with_steam_support_path(steam_support_path)
        .with_payload(payload)
        .with_wine_check(Arc::new(ShellBottleWineCheck))
        .with_engines(Arc::new(ShellDetectedEngines))
        .with_config(Arc::new(ShellBottleConfig {
            store: Box::new(move || open_steam_store(&user_data, BOTTLE_CONFIG_ROW)),
        }))
        .with_library(Arc::new(ShellBottledLibrary::production()))
        .with_global(Arc::new(ShellGlobalSettings {
            engine: Box::new(|| engine_dispatch::engine_ctx().cloned()),
        }))
        .with_crossover(Arc::new(ShellCrossoverLocator::production()))
        .with_script_raiser(Arc::new(ShellScriptRaiser::production(hide)))
        .with_zone(Arc::new(ShellLocalZone))
}

/// The session context (96.2-10) over `frontend` and the user's `home`. Pure: every port is a handle that does nothing
/// until a launch uses it, no file is read, no task starts, no runtime is built (the session runtime is built on the
/// first session task, never at boot) and nothing is spawned. The contexts the ports need (launch, engine, helper,
/// bottle, redist, steamlib owner) are looked up at the call, so the install order at boot does not matter.
fn session_ctx_over(
    frontend: Arc<dyn Frontend>,
    home: &Path,
    reactions: Arc<dyn gamelib_steambridge::session::reactions::ReactionEffects>,
) -> SessionCtx {
    SessionCtx::new(global().clone())
        .with_reaction_effects(reactions)
        .with_frontend(frontend)
        .with_user_home(home.to_path_buf())
        .with_engine(Arc::new(ShellBridgeEngine))
        // The crate's own helper, bottle, redist and steamlib-owner code, in process (no rustInvoke hop).
        .with_library(Arc::new(OwnerSessionLibrary::new(|| {
            engine_dispatch::engine_ctx().cloned()
        })))
        .with_helper(Arc::new(ProdHelperControl::new(global().clone())))
        .with_bottle(Arc::new(ProdBottleControl::new(global().clone())))
        .with_redist(Arc::new(ProdRedistRun))
        .with_deadline(Arc::new(ShellSessionDeadline::production()))
        .with_dialogs(Arc::new(ShellSessionDialogs::production()))
        .with_raiser(Arc::new(ShellWindowRaiser {
            launch: Box::new(|| launch_dispatch::launch_ctx().cloned()),
        }))
        .with_plays(Arc::new(ShellPlaySessions {
            launch: Box::new(|| launch_dispatch::launch_ctx().cloned()),
        }))
        .with_lister(Arc::new(ShellProcessLister {
            engine: Box::new(|| engine_dispatch::engine_ctx().cloned()),
        }))
        .with_wine(Arc::new(ShellWineLaunch::production()))
        .with_sidecar(Arc::new(ShellSidecarFrames))
        .with_killer(Arc::new(ProcGameKiller::production()))
        .with_quit_wineserver(Arc::new(ShellQuitWineserver))
}

/// The session context over the shell's production ports. Plain handles only; see [`session_ctx_over`]. `app_folder`
/// is the engine's `EnginePaths::app_folder` (the userData folder): the launch op confines the wine log to the trace
/// roots under it (97-05, D-11).
fn session_ctx(
    app: &AppHandle,
    home: &Path,
    app_folder: &Path,
    reactions: Arc<dyn gamelib_steambridge::session::reactions::ReactionEffects>,
) -> SessionCtx {
    session_ctx_over(
        Arc::new(steaminstall_dispatch::ShellFrontend::new(app)),
        home,
        reactions,
    )
    .with_app_folder(app_folder.to_path_buf())
}

/// The DRM sub-steps over the shell's production ports (97.1-11): the engine context's tool runner, component fetch and Valve
/// network, the wine context's `reg add`, the bottle processes and the depot select of the stage, and the settings source. The
/// prefetch calls only the four download steps; the stage ports are the real ones so the 97.3 launch seam shares this one value
/// (and with it the per-process flight tables). The bottle facts are empty here: only a wineserver end reads them, and 97.3 wires
/// them with the head's registries.
fn build_drm_steps(
    engine: Arc<gamelib_engine::ctx::EngineCtx>,
    home: &Path,
    shutdown: gamelib_core::shutdown::Shutdown,
) -> Arc<dyn gamelib_steambridge::drm::steps::DrmSteps> {
    use gamelib_steambridge::bottle::BottleFacts;
    use gamelib_steambridge::clone::ports::{ProdRunTool, RunToolPort};
    use gamelib_steambridge::drm::ports::{ProdBottleProc, ProdDepotSelect, ProdWineReg};
    use gamelib_steambridge::drm::steps::{ProdDrmParts, ProdDrmSteps};
    use gamelib_steambridge::head::prod::ProdSettingsSource;

    let tools: Arc<dyn RunToolPort> = Arc::new(ProdRunTool::new(Arc::clone(&engine)));
    let bottle = bottle_ctx(home);
    let wine = Arc::new(ProdWineReg::new(
        || wine_dispatch::wine_ctx().cloned(),
        || serde_json::from_value(wine_dispatch::wine_run_host()).unwrap_or_default(),
        shutdown.clone(),
    ));
    let procs = Arc::new(ProdBottleProc::new(
        tools,
        bottle.clone(),
        BottleFacts::default,
    ));
    let depot = Arc::new(ProdDepotSelect::new(
        steaminstall_dispatch::op_ctx,
        shutdown.clone(),
    ));
    let settings = Arc::new(ProdSettingsSource::new(
        || engine_dispatch::engine_ctx().cloned(),
        bottled_settings_facts,
    ));
    Arc::new(ProdDrmSteps::new(ProdDrmParts::over_engine(
        engine,
        wine,
        procs,
        depot,
        bottle,
        BottleFacts::default,
        settings,
        home.to_path_buf(),
        shutdown,
    )))
}

/// The DRM prefetch's host over `frontend`: the progress frames' way out, the app folder (the userData folder) and the shutdown,
/// with the production sub-steps built on first use over the engine context (`None`, so `steambridge:not-ready`, until the engine
/// exists) and kept, so every call shares one set of flight tables. Pure at install: nothing is read, built or started.
fn prefetch_host_over(
    frontend: Arc<dyn Frontend>,
    user_data: &Path,
    home: &Path,
    engine: impl Fn() -> Option<Arc<gamelib_engine::ctx::EngineCtx>> + Send + Sync + 'static,
    shutdown: gamelib_core::shutdown::Shutdown,
) -> gamelib_steambridge::drm::prefetch::PrefetchHost {
    use gamelib_steambridge::drm::steps::DrmSteps;
    let cell: std::sync::OnceLock<Arc<dyn DrmSteps>> = std::sync::OnceLock::new();
    let home = home.to_path_buf();
    let built_with = shutdown.clone();
    gamelib_steambridge::drm::prefetch::PrefetchHost {
        steps: Box::new(move || {
            if let Some(steps) = cell.get() {
                return Some(Arc::clone(steps));
            }
            let engine = engine()?;
            let steps = build_drm_steps(engine, &home, built_with.clone());
            Some(Arc::clone(cell.get_or_init(|| steps)))
        }),
        frontend,
        app_folder: user_data.to_path_buf(),
        shutdown,
    }
}

/// What only the shell owns of the head's world, as plain handles (97.3-07): the renderer's frontend, the OS toast, the main
/// window raise, the profile-language copies and the built dylib folder. [`bridge_head_parts_over`] takes it, so a test builds the
/// whole graph without an `AppHandle`.
struct HeadShell {
    frontend: Arc<dyn Frontend>,
    toast: Box<dyn Fn(&str, &str) + Send + Sync>,
    raise: Arc<dyn Fn() + Send + Sync>,
    copies: Arc<dyn gamelib_steambridge::maintenance::ports::Copies>,
    /// `<public>/bin/<arch>/darwin`: the built shims and overlay dylibs.
    built_dir: PathBuf,
}

/// The head's shared port graph (97.3-07): one notice-port set, one overlay seam and one runner registry, which the head, the
/// DRM seam, the overlay seam and the session's reactions all hold, so the DRM-notice latch and the notice counter are one.
struct BridgeHeadParts {
    notices: Arc<gamelib_steambridge::head::prod::ProdNoticePorts>,
    overlay: Arc<gamelib_steambridge::overlay::seam::ProdOverlaySeam>,
    drm: Arc<gamelib_steambridge::drm::seam::ProdDrmSeam>,
    runners: Arc<gamelib_steambridge::head::settings::RunnerRegistry>,
    settings: Arc<gamelib_steambridge::head::prod::ProdSettingsSource>,
    engine_ports: Arc<gamelib_steambridge::head::prod::ProdEnginePorts>,
    known_fix_ports: Arc<gamelib_steambridge::head::prod::ProdKnownFixPorts>,
    reactions: Arc<gamelib_steambridge::session::reactions::LazyReactionEffects>,
    bridge: BridgeCtx,
    known_fix: Arc<gamelib_knownfix::ctx::KnownFixCtx>,
    app_folder: PathBuf,
}

/// The shell's own effects over `app`: no file is read and nothing starts until a notice uses them.
fn head_shell(app: &AppHandle) -> HeadShell {
    let toast_app = app.clone();
    let raise_app = app.clone();
    HeadShell {
        frontend: Arc::new(steaminstall_dispatch::ShellFrontend::new(app)),
        toast: Box::new(move |title, body| {
            if let Err(e) =
                crate::notification_show::show_notification(&toast_app, Some(title), Some(body))
            {
                shell_eprintln!("[shell] steambridge head toast failed: {e}");
            }
        }),
        raise: Arc::new(move || {
            let _ = crate::app_lifecycle::rpc_main_window_raise(&raise_app);
        }),
        copies: Arc::new(CatalogCopies::new(|| {
            steaminstall_dispatch::op_ctx().map(|ctx| ctx.catalog)
        })),
        built_dir: built_bridge_shim(app, "steam_api.dll")
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default(),
    }
}

/// [`bridge_head_parts_over`] over the installed engine and known-fix contexts; `None` when either is missing (the boot order
/// installs both before the bridge). Pure at install, like everything it builds.
fn bridge_head_parts(app: &AppHandle, home: &Path, user_data: &Path) -> Option<BridgeHeadParts> {
    let engine = Arc::clone(engine_dispatch::engine_ctx()?);
    let known_fix = Arc::clone(knownfix_dispatch::knownfix_ctx()?);
    let built = built_bridge_shim(app, "steam_api.dll");
    let built64 = built_bridge_shim(app, "steam_api64.dll");
    Some(bridge_head_parts_over(
        head_shell(app),
        engine,
        known_fix,
        bridge_ctx(home, built, built64),
        home,
        user_data,
    ))
}

/// Builds the head's shared graph in this order: the runner registry; the notice host (set as `HEAD_NOTICE_HOST`, its ack timer
/// the shell's registered task) and the one notice-port set; the overlay steps and state port and the one overlay seam; the DRM
/// seam over the same notices and the same overlay `Arc`; the engine, settings and known-fix ports; the lazy reactions over the
/// same notices and state port. Pure: nothing is read, started or built (the providers stay lazy closures).
fn bridge_head_parts_over(
    shell: HeadShell,
    engine: Arc<gamelib_engine::ctx::EngineCtx>,
    known_fix: Arc<gamelib_knownfix::ctx::KnownFixCtx>,
    bridge: BridgeCtx,
    home: &Path,
    user_data: &Path,
) -> BridgeHeadParts {
    use gamelib_steambridge::clone::flights::RunnerFlights;
    use gamelib_steambridge::clone::ports::{ProdRunTool, RunToolPort};
    use gamelib_steambridge::drm::seam::{ProdDrmLaunchPorts, ProdDrmSeam, ProdDrmSeamParts};
    use gamelib_steambridge::head::prod::{
        HeadNoticeHost, HostEffects, ProdEnginePorts, ProdKnownFixPorts, ProdNoticePorts,
        ProdSettingsSource,
    };
    use gamelib_steambridge::head::settings::RunnerRegistry;
    use gamelib_steambridge::overlay::attach_watch::ProdAttachWatchPorts;
    use gamelib_steambridge::overlay::prepare::{OverlayContext, OverlayEnv};
    use gamelib_steambridge::overlay::seam::{
        OverlayDylibs, ProdOverlaySeam, ProdOverlaySeamParts,
    };
    use gamelib_steambridge::overlay::steps::{
        OverlayStepsParts, ProdOverlayStatePort, ProdOverlaySteps,
    };
    use gamelib_steambridge::session::reactions::LazyReactionEffects;

    let shutdown = global().clone();
    let runners = Arc::new(RunnerRegistry::new());
    let raise_main = Arc::clone(&shell.raise);
    let raise_dialog = Arc::clone(&shell.raise);
    let host = Arc::new(HeadNoticeHost::new(HostEffects {
        toast: shell.toast,
        raise_main_window: Box::new(move || raise_main()),
        raise_for_in_app_dialog: Box::new(move || raise_dialog()),
        library_title: Box::new(|app_id| {
            use gamelib_steambridge::install::ports::InstallLibrary;
            OwnerInstallLibrary.title(app_id).unwrap_or_default()
        }),
        next_notice_seq: Box::new(|| gamelib_steampoll::dispatch("steampoll_next_notice_seq", &[])),
        start_ack_timer: Arc::new(start_head_ack_timer),
    }));
    // The first host stays: a second install in one process (a test) answers `false` and keeps the first.
    let _ = set_head_notice_host(Arc::clone(&host));
    let notices = Arc::new(ProdNoticePorts::new(
        shell.copies,
        Arc::clone(&shell.frontend),
        host,
    ));

    let engine_lookup = {
        let engine = Arc::clone(&engine);
        move || Some(Arc::clone(&engine))
    };
    let settings = Arc::new(ProdSettingsSource::new(
        engine_lookup.clone(),
        bottled_settings_facts,
    ));
    let bottle = bottle_ctx(home);
    let state = Arc::new(ProdOverlayStatePort::new(Arc::clone(&engine)));
    let dylibs = OverlayDylibs::under(&shell.built_dir);
    let app_folder = user_data.to_path_buf();
    let overlay = Arc::new(ProdOverlaySeam::new(ProdOverlaySeamParts {
        context: OverlayContext {
            platform: bridge_platform().to_string(),
            app_folder: app_folder.clone(),
            user_home: home.to_path_buf(),
            shim: dylibs.shim,
            input_dylib: dylibs.input,
            probe_dylib: dylibs.input_probe,
            env: OverlayEnv::from_process(),
        },
        steps: Arc::new(ProdOverlaySteps::new(OverlayStepsParts {
            engine: Arc::clone(&engine),
            known_fix: Arc::clone(&known_fix),
            settings: settings.clone(),
            runners: Arc::clone(&runners),
            bottle,
        })),
        state: state.clone(),
        notices: notices.clone(),
        settings: settings.clone(),
        runners: Arc::clone(&runners),
        tools: {
            let tools: Arc<dyn RunToolPort> = Arc::new(ProdRunTool::new(Arc::clone(&engine)));
            tools
        },
        flights: Arc::new(RunnerFlights::new()),
        shutdown: shutdown.clone(),
        clock_ms: Arc::new(|| {
            use gamelib_core::clock::Clock;
            gamelib_core::clock::SystemClock.now_ms()
        }),
        partial_suffix: None,
    }));

    let engine_ports = Arc::new(ProdEnginePorts::new(
        engine_lookup,
        Arc::new(OwnerBridgeStore),
    ));
    let known_fix_ports = Arc::new(ProdKnownFixPorts::new(
        {
            let known_fix = Arc::clone(&known_fix);
            move || Some(Arc::clone(&known_fix))
        },
        Arc::new(InProcessScans),
        Arc::clone(&shell.frontend),
    ));
    let drm = Arc::new(ProdDrmSeam::new(ProdDrmSeamParts {
        steps: build_drm_steps(Arc::clone(&engine), home, shutdown.clone()),
        engine: engine_ports.clone(),
        settings: settings.clone(),
        notices: notices.clone(),
        runners: Arc::clone(&runners),
        launch: Arc::new(ProdDrmLaunchPorts::new(home.to_path_buf())),
        shutdown: shutdown.clone(),
        overlay: overlay.clone(),
    }));
    let reactions = Arc::new(LazyReactionEffects::new(
        notices.clone(),
        state,
        Arc::new(ProdAttachWatchPorts::new(Arc::new(ShellLocalZone))),
        home.to_path_buf(),
        shutdown,
    ));
    BridgeHeadParts {
        notices,
        overlay,
        drm,
        runners,
        settings,
        engine_ports,
        known_fix_ports,
        reactions,
        bridge,
        known_fix,
        app_folder,
    }
}

/// Installs the head over `parts` and the installed `session` (97.3-07): the launch ops (`ProdHeadOps`, with the protected-names
/// provider and the settings facts), the connectivity reading and the shared ports. Pure: the head builds no runtime and starts no
/// task until a Play reaches it. `false` when a head was already installed (the first stays).
fn install_bridge_head(parts: BridgeHeadParts, session: Arc<SessionCtx>, user_data: &Path) -> bool {
    gamelib_steambridge::head::install(head_ctx_over(parts, session, user_data))
}

/// The head context over `parts` (the part of [`install_bridge_head`] that owns no process-wide slot).
fn head_ctx_over(
    parts: BridgeHeadParts,
    session: Arc<SessionCtx>,
    user_data: &Path,
) -> Arc<gamelib_steambridge::head::run::HeadCtx> {
    use gamelib_steambridge::head::prod::{ProdConnectivity, ProdHeadOps};
    use gamelib_steambridge::head::run::{HeadCtx, InFlight};

    let engine = || engine_dispatch::engine_ctx().cloned();
    let protected: gamelib_steambridge::head::prod::ProtectedNamesProvider = {
        let user_data = user_data.to_path_buf();
        Arc::new(move || bridge_protected_names(&user_data))
    };
    let ops = Arc::new(ProdHeadOps::new(
        parts.bridge.clone(),
        session,
        engine,
        Arc::clone(&parts.runners),
        Arc::new(ShellFixReporter),
        protected,
    ));
    Arc::new(HeadCtx {
        ops,
        engine: parts.engine_ports,
        settings: parts.settings,
        notices: parts.notices,
        connectivity: Arc::new(ProdConnectivity::new(engine)),
        known_fix_ports: parts.known_fix_ports,
        known_fix: (*parts.known_fix).clone(),
        bridge: parts.bridge,
        runners: parts.runners,
        drm: parts.drm,
        overlay: parts.overlay,
        app_folder: parts.app_folder,
        in_flight: InFlight::new(),
    })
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
    // 97.1-11: the DRM prefetch's host over the same frontend and the app-wide shutdown. Pure: the steps are built on first use.
    let prefetch = gamelib_steambridge::drm::prefetch::install(Arc::new(prefetch_host_over(
        Arc::new(steaminstall_dispatch::ShellFrontend::new(app)),
        user_data,
        Path::new(&home),
        || engine_dispatch::engine_ctx().cloned(),
        global().clone(),
    )));
    shell_eprintln!(
        "[shell] steambridge drm prefetch: {}",
        if prefetch {
            "context installed"
        } else {
            "context was already installed"
        }
    );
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
    // 96.1-06: the bottle lifecycle's context over the engine's in-process ops and the app-wide shutdown. Pure: no file is
    // read, no task starts and no runtime is built (the settle's runtime is built on its first schedule, never at boot).
    let bottle = gamelib_steambridge::bottle::install(Arc::new(bottle_ctx(Path::new(&home))));
    shell_eprintln!(
        "[shell] steambridge bottle: {}",
        if bottle {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    // 96.2-10: the session context over the shell's production ports. Pure: no file is read, no task starts, no runtime is
    // built (the session runtime is built on the first session task) and nothing is spawned.
    // 97.3-07: the head's port graph first (one notice-port set, one overlay seam), so the session's reactions run over
    // the head's own ports. `None` when the engine or known-fix context is not installed: the head then stays uninstalled.
    let head_parts = bridge_head_parts(app, Path::new(&home), user_data);
    let reactions: Arc<dyn gamelib_steambridge::session::reactions::ReactionEffects> =
        match &head_parts {
            Some(parts) => parts.reactions.clone(),
            None => Arc::new(gamelib_steambridge::session::reactions::NoReactionEffects),
        };
    let session_ctx = Arc::new(session_ctx(app, Path::new(&home), user_data, reactions));
    let session = gamelib_steambridge::session::install(Arc::clone(&session_ctx));
    shell_eprintln!(
        "[shell] steambridge session: {}",
        if session {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    // 96.3-03: the bottled-Steam context over the production ports. Pure: nothing is read, started or built at install.
    let hide_app = app.clone();
    let bottled = gamelib_steambridge::bottled::install(Arc::new(bottled_ctx(
        Path::new(&home),
        user_data,
        Arc::new(move || {
            // The shell's own app hide (macOS only); a failure is the raise loop's best-effort miss.
            let _ = rpc_app_hide(&hide_app);
        }),
        Arc::new(ShellSetupPayload::production(app)),
    )));
    shell_eprintln!(
        "[shell] steambridge bottled: {}",
        if bottled {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    match head_parts {
        Some(parts) => {
            let head = install_bridge_head(parts, session_ctx, user_data);
            shell_eprintln!(
                "[shell] steambridge head: {}",
                if head {
                    "context installed"
                } else {
                    "context was already installed"
                }
            );
        }
        None => shell_eprintln!(
            "[shell] steambridge head: not installed (the engine or known-fix context is missing)"
        ),
    }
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

/// `steambridge_bottle_provision`: the create of one app's own per-game bridge bottle on the wire (96.1-07, D-05, STM-04).
/// It answers the TypeScript's `ProvisionBottleResult` `{ status, errorCode?, error?, createdHere? }`. The generated decode
/// runs first (the shape zod sent, `fallbackEngine` and `fallbackSettings` opaque); the crate decodes strictly again and
/// refuses a half-named fallback, a non-object engine or settings, a bad cancel id and a name that is not exactly
/// `GameLibSteamBridge-<digits>` (answered, never used to build a path). A create may run to the engine's 120 s cap and the
/// built-in engine's wineboot longer, so the TS side puts the channel on the long ceiling; Rust bounds every step. Before the
/// boot it answers `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`.
pub(crate) fn rpc_steambridge_bottle_provision(args: &[Value]) -> Result<Value, String> {
    SteambridgeBottleProvisionArgs::from_args(args)?;
    run_op("steambridge_bottle_provision", args)
}

/// `steambridge_bottle_provision_cancel`: ends the creation that registered a cancel id (96.1-07, OD-3). Answers
/// `{ cancelled }`. The generated decode runs first; the crate checks the id against the engine's rule.
pub(crate) fn rpc_steambridge_bottle_provision_cancel(args: &[Value]) -> Result<Value, String> {
    SteambridgeBottleProvisionCancelArgs::from_args(args)?;
    run_op("steambridge_bottle_provision_cancel", args)
}

/// `steambridge_bottle_discard`: removes a per-game bottle a provision in this process created (96.1-07, T-96.1-19).
/// Answers `{ removed }`; any other name, or a bottle no provision here created, answers `false` with nothing touched.
pub(crate) fn rpc_steambridge_bottle_discard(args: &[Value]) -> Result<Value, String> {
    SteambridgeBottleDiscardArgs::from_args(args)?;
    run_op("steambridge_bottle_discard", args)
}

/// `steambridge_bottle_settle`: the exit settle on the wire (96.1-06, D-05): `schedule` arms the 6 s settle of one app's own
/// per-game bridge bottle (answers `{ scheduled }`, `false` for any other bottle's name), `cancel` drops a pending one and
/// waits for a running reap (answers `{ cancelled }`, `true` when nothing is left running, `false` after a reap overran
/// the 10 s wait). The generated decode runs first; the crate decodes strictly again. The wait is a blocking one on this
/// worker thread, and the default 60 s ceiling covers it. Before the boot it answers `steambridge:not-ready`; once
/// shutdown began `steambridge:shutting-down`.
pub(crate) fn rpc_steambridge_bottle_settle(args: &[Value]) -> Result<Value, String> {
    SteambridgeBottleSettleArgs::from_args(args)?;
    run_op("steambridge_bottle_settle", args)
}

/// `steambridge_bottle_stop`: the stop family on the wire (96.1-06, D-05): the user's Stop, the deadline kill and the two
/// end-of-session kills of one app's own per-game bridge bottle. The generated decode runs first (the shape zod sent); the
/// crate decodes strictly again (`deny_unknown_fields`, UTF-16 bounds, the members each mode takes), derives the bottle from
/// the numeric app id (a `bottleName` is only checked against it) and runs the Rust stop over the facts the caller sent.
/// Answers `{ status, error? }` for `stop` and `{ killed }` for the other modes. Before the boot it answers
/// `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`. The facts carry paths, so only the channel and
/// one outcome word are logged (`run_op`).
pub(crate) fn rpc_steambridge_bottle_stop(args: &[Value]) -> Result<Value, String> {
    SteambridgeBottleStopArgs::from_args(args)?;
    run_op("steambridge_bottle_stop", args)
}

/// `steambridge_helper_hosting`: whether any native bridge helper is registered, the quit dialog's bridged-session
/// question (96-13, SC3, D-07). Answers `{ hosting }`. The generated decode runs first (the tuple is empty), and the
/// crate refuses any argument at all (`steambridge_helper_hosting:bad-args`). Before the boot it answers
/// `steambridge:not-ready`.
pub(crate) fn rpc_steambridge_helper_hosting(args: &[Value]) -> Result<Value, String> {
    SteambridgeHelperHostingArgs::from_args(args)?;
    run_op("steambridge_helper_hosting", args)
}

/// `steambridge_other_session`: one fresh other-session guard reading for the DRM-mode launch's check (96-15, the
/// correction to D-02). Answers `{ kind: 'playing', otherAppId } | { kind: 'clear' } | { kind: 'unknown', reason }`.
/// The generated decode runs first and the crate decodes strictly again. Before the boot it answers
/// `steambridge:not-ready`.
pub(crate) fn rpc_steambridge_other_session(args: &[Value]) -> Result<Value, String> {
    SteambridgeOtherSessionArgs::from_args(args)?;
    run_op("steambridge_other_session", args)
}

/// `steambridge_drm_prefetch`: the install-time warm-up of the DRM mode's downloads (97.1-11, D-15), separate from
/// `steambridge_install` and `steambridge_update`: the CrossOver allowlist, the `lsteamclient` component, the runner clone and
/// the Valve client, with no Mac Steam check, no bottle touched and no runner registered. Answers `{ status: 'ok' |
/// 'not-applicable' | 'error', step?, cause? }`; it never rejects on work failure. The generated decode runs first (the shape zod
/// sent) and the crate decodes strictly again; the app folder is this shell's own, never an argument. Before the boot it answers
/// `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`. Unbounded on the TS side: Rust bounds each step and the
/// op holds a `steambridge-drm` registrant, so a quit ends it.
pub(crate) fn rpc_steambridge_drm_prefetch(args: &[Value]) -> Result<Value, String> {
    SteambridgeDrmPrefetchArgs::from_args(args)?;
    run_op("steambridge_drm_prefetch", args)
}

/// `steambridge_play_here`: the "Play here" kick of the other device's Steam session (96-15, T-96-35, T-96-36).
/// The appId is renderer input: the generated decode refuses anything but 1 to 10 digits, and the crate checks the
/// digits again before any run. Answers `{ ok: true, outcome }` or `{ ok: false, reason }`. This channel is the only
/// path to the kick.
pub(crate) fn rpc_steambridge_play_here(args: &[Value]) -> Result<Value, String> {
    SteambridgePlayHereArgs::from_args(args)?;
    run_op("steambridge_play_here", args)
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

/// `steambridge_resolve_launch_exe`: a bridge title's Windows launch executable, from its stored
/// `.bridge.launchTarget` under the title's bridge bottle. Answers `{ exe: string | null }`.
pub(crate) fn rpc_steambridge_resolve_launch_exe(args: &[Value]) -> Result<Value, String> {
    SteambridgeResolveLaunchExeArgs::from_args(args)?;
    run_op("steambridge_resolve_launch_exe", args)
}

/// `steambridge_launch`: a bridged Play from the inputs the TypeScript head prepared (96.2-11, STM-04, D-06). The generated
/// decode runs first (the shape zod sent; `settings` and `redistSettings` opaque), the crate decodes strictly again
/// (`deny_unknown_fields`, every cap and UTF-16 bound) and runs the session launch on its session runtime: the helper ensure,
/// the `gamelib_bridge.cfg` write, the deadline, the shared redist pass, the monitor and the wine child's spawn. Answers
/// `{ started, generation?, helper? }` once the child is spawned, never when the game ends. The payload carries paths and
/// settings, so only the channel and one outcome word are logged (`run_op`), never an argument or the answer. Before the boot
/// it answers `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`. The helper's Steam wait and the redist
/// installers run inside, so the TS side puts the channel in `UNBOUNDED_RUST_CHANNELS`; Rust bounds every step.
pub(crate) fn rpc_steambridge_launch(args: &[Value]) -> Result<Value, String> {
    SteambridgeLaunchArgs::from_args(args)?;
    run_op("steambridge_launch", args)
}

/// `steambridge_session_stop`: the user's Stop of one app's bridged session (96.2-11): the own-bottle stop, the helper stop,
/// the bridge-running flag and the monitor's end. Answers `{ stopped }`, `false` when nothing of the bridge's was running. The
/// generated decode runs first and the crate decodes strictly again (a digits-only appId of at most ten). Before the boot it
/// answers `steambridge:not-ready`; once shutdown began `steambridge:shutting-down`.
pub(crate) fn rpc_steambridge_session_stop(args: &[Value]) -> Result<Value, String> {
    SteambridgeSessionStopArgs::from_args(args)?;
    run_op("steambridge_session_stop", args)
}

/// The one head notice host (97.3-05): set once by the shell's bridge-head install (97.3-07), read by the renderer's ack echo
/// and by the 15 s expiry task. Until it is set both find nothing and answer `false`.
static HEAD_NOTICE_HOST: std::sync::OnceLock<Arc<gamelib_steambridge::head::prod::HeadNoticeHost>> =
    std::sync::OnceLock::new();

/// Installs the head's notice host; `false` when one was already installed (the first stays).
pub(crate) fn set_head_notice_host(
    host: Arc<gamelib_steambridge::head::prod::HeadNoticeHost>,
) -> bool {
    HEAD_NOTICE_HOST.set(host).is_ok()
}

/// The longest ack id the op takes (the zod bound).
const HEAD_ACK_ID_MAX: usize = 64;

/// The registrant name of one head ack's expiry task.
const HEAD_ACK_REGISTRANT: &str = "steambridge-head-ack";

/// How long the renderer has to echo a head dialog before it is logged as unconfirmed (`displayAcks.ts`).
const HEAD_ACK_TIMEOUT: Duration = Duration::from_millis(15_000);

/// `HostEffects.start_ack_timer` in production: the 15 s expiry of `ack_id` on the shell runtime over the installed host and
/// the app-wide shutdown. Nothing starts before the host is installed.
pub(crate) fn start_head_ack_timer(ack_id: String) {
    let Some(host) = HEAD_NOTICE_HOST.get() else {
        return;
    };
    start_head_ack_timer_on(
        tauri::async_runtime::handle().inner(),
        Arc::clone(host),
        ack_id,
        global(),
    );
}

/// The expiry task over an explicit runtime and shutdown (the tests' seam). The registrant is taken before the token is read, so
/// a quit that begins after the read still waits for it; a quit already begun starts no task. The task races the token: a quit
/// ends it with no `expire`, and it holds the name only while it sleeps, so the exit path has nothing to wait on.
pub(crate) fn start_head_ack_timer_on(
    handle: &tokio::runtime::Handle,
    host: Arc<gamelib_steambridge::head::prod::HeadNoticeHost>,
    ack_id: String,
    shutdown: &gamelib_core::shutdown::Shutdown,
) {
    let registrant = shutdown.register(HEAD_ACK_REGISTRANT);
    let token = shutdown.token();
    if token.is_cancelled() {
        return;
    }
    handle.spawn(async move {
        let _registrant = registrant;
        tokio::select! {
            biased;
            () = token.cancelled() => {}
            () = tokio::time::sleep(HEAD_ACK_TIMEOUT) => {
                host.expire(&ack_id, u64::try_from(HEAD_ACK_TIMEOUT.as_millis()).unwrap_or(u64::MAX));
            }
        }
    });
}

/// `steambridge_dialog_displayed`: the renderer's echo of a `head:` ack id (97.3-05). The generated decode runs first (one
/// strict `{ackId}` of at most 64 characters), then the head's host settles the ack it issued under that id. Answers
/// `{ confirmed }`: `true` once, `false` for a repeated or unknown id or before the host is installed; never an error for those.
pub(crate) fn rpc_steambridge_dialog_displayed(args: &[Value]) -> Result<Value, String> {
    let bad = || "steambridge_dialog_displayed:bad-args".to_string();
    // The generated decode ignores unknown members and bounds; this op is strict: exactly one object holding only `ackId`.
    let [Value::Object(object)] = args else {
        return Err(bad());
    };
    if object.len() != 1 {
        return Err(bad());
    }
    let request = SteambridgeDialogDisplayedArgs::from_args(args)?;
    if request.ack_id.chars().count() > HEAD_ACK_ID_MAX {
        return Err(bad());
    }
    let confirmed = HEAD_NOTICE_HOST
        .get()
        .is_some_and(|host| host.confirm_now(&request.ack_id));
    Ok(json!({ "confirmed": confirmed }))
}

/// `steambridge_bridge_bottle_settings`: the composed bridge bottle settings of one Steam app (97.3-12), what the TypeScript
/// `getBridgeBottleSettings` and `hasLiveRunner` composed from registries the old head filled. The generated decode runs
/// first (one `{appId}`), then the app id must be one to ten digits (`bad-args`). Answers `{ live, settings }`: the runner
/// registered for the app, else the registered non-CrossOver engine, else stock CrossOver; `live` is true for the first
/// two. Before the head is installed it answers `steambridge:not-ready`; a settings read that cannot answer returns its fixed
/// word. The reply holds paths and goes to the sidecar only; nothing of it is logged.
pub(crate) fn rpc_steambridge_bridge_bottle_settings(args: &[Value]) -> Result<Value, String> {
    let bad = || "steambridge_bridge_bottle_settings:bad-args".to_string();
    let [Value::Object(object)] = args else {
        return Err(bad());
    };
    if object.len() != 1 {
        return Err(bad());
    }
    let request = SteambridgeBridgeBottleSettingsArgs::from_args(args)?;
    let app_id = request.app_id;
    if app_id.is_empty() || app_id.len() > 10 || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let (live, settings) = gamelib_steambridge::head::bridge_settings_for(&app_id)?;
    Ok(json!({ "live": live, "settings": settings }))
}

/// `steambridge_session_phase`: the phase of one app's live bridged launch session (96.2-11, Pitfall 8: what the TypeScript
/// sync readers of the monitor phase await once the bridge monitor is Rust's). Answers `{ phase: 'starting' | 'running' |
/// null }`, `null` for an app with no session. The generated decode runs first (the shape zod sent); the crate decodes
/// strictly again and refuses anything but a one to ten digit appId. Before the boot it answers `steambridge:not-ready`;
/// once shutdown began `steambridge:shutting-down`.
pub(crate) fn rpc_steambridge_session_phase(args: &[Value]) -> Result<Value, String> {
    SteambridgeSessionPhaseArgs::from_args(args)?;
    run_op("steambridge_session_phase", args)
}

/// `steambridge_remove_all_copies`: the remove-all-copies sweep of one Steam title (96.3-12). The generated decode runs
/// first (the shape zod sent); the crate decodes strictly again, then sweeps every install copy in turn (the safety
/// pre-check over the TS-gathered facts, the copy's removal, the app's own per-game bridge bottle through the engine's
/// guarded op) and makes the owner's one closing observe. The bottle is never an argument. Answers `{ removed, refused,
/// error? }`; not macOS-only (a native copy is swept on every platform); a second sweep or uninstall of the same app
/// answers `steambridge_uninstall:busy`.
pub(crate) fn rpc_steambridge_remove_all_copies(args: &[Value]) -> Result<Value, String> {
    SteambridgeRemoveAllCopiesArgs::from_args(args)?;
    run_op("steambridge_remove_all_copies", args)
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

/// The turn every shell test that installs into a process-wide `gamelib-steambridge` slot (the bridge or the session
/// context) takes first, so the tests of other modules (96.3-03: the route's monitors) never race the ones here.
#[cfg(test)]
pub(crate) fn slot_turn() -> std::sync::MutexGuard<'static, ()> {
    tests::turn()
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

    pub(super) fn turn() -> std::sync::MutexGuard<'static, ()> {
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
    fn steambridge_dispatch_channels_are_the_ts_channels_and_name_crate_ops() {
        let mut generated: Vec<&str> = RustInvokeChannel::ALL
            .iter()
            .map(|c| c.as_str())
            .filter(|name| name.starts_with("steambridge_"))
            .collect();
        generated.sort_unstable();
        // 96.4-06: a channel may be retired while its op stays for Rust's in-process callers, so the generated
        // channels are a subset of the crate's ops, not equal to them.
        assert!(
            generated
                .iter()
                .all(|name| gamelib_steambridge::ops::OPS.contains(name)),
            "a generated steambridge channel names no crate op"
        );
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
        assert_eq!(declared, generated);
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

    /// 96.4-06: the redist pass's wire channel is retired; the op still runs in process (the bridge install and launch
    /// call it), so these tests reach it through the crate's own dispatch, the entry the shell's handlers used.
    fn redist_op(args: &[Value]) -> Result<Value, String> {
        run_op("steambridge_redist_install", args)
    }

    /// 96.4-06: as [`redist_op`], for the helper readiness (the launch op ensures the helper in process).
    fn helper_ensure_op(args: &[Value]) -> Result<Value, String> {
        run_op("steambridge_helper_ensure", args)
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
            redist_op(&redist_call("70")),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        // With the bridge context installed but no redist context the op still answers not-ready.
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        assert_eq!(
            redist_op(&redist_call("70")),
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
        assert_eq!(redist_op(&[]), Err(bad.clone()));
        assert_eq!(redist_op(&[json!({ "appId": "70" })]), Err(bad.clone()));
        assert_eq!(
            redist_op(&[json!({ "appId": 70, "bottleSettings": {} })]),
            Err(bad.clone())
        );
        // ...and the crate's strict decode and entry rules refuse what the generated one tolerates: an
        // unknown member, a relative bin dir, and a bottle other than the one the app id names.
        let mut planted = good.clone();
        planted["bottleName"] = json!("GameLibSteamBridge-71");
        assert_eq!(redist_op(&[planted]), Err(bad.clone()));
        let mut relative = good.clone();
        relative["wineserverBinDir"] = json!("relative/bin");
        assert_eq!(redist_op(&[relative]), Err(bad.clone()));
        assert_eq!(
            redist_op(&[json!({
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

    fn remove_all_call(app_name: &str) -> Value {
        json!({
            "appName": app_name,
            "removal": {
                "knownInstalls": null,
                "selfKey": format!("steam:{app_name}"),
                "protectedRoots": ["/gamelib-steambridge-test-home"],
                "protectedNames": []
            },
            "observe": {
                "roots": { "steamRoot": "/gamelib-steambridge-test-home/Steam" },
                "bridgeAuthoritative": false
            }
        })
    }

    /// 96.3-12: the rpc arm refuses a malformed payload with its refusal word, in both decodes.
    #[test]
    fn steambridge_remove_all_copies_decodes_twice_before_it_answers() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        let bad = "steambridge_remove_all_copies:bad-args".to_string();
        let with = |key: &str, value: Value| {
            let mut call = remove_all_call("70");
            call[key] = value;
            call
        };
        // The generated decode refuses a missing member, a wrong type and a roots object without its steamRoot...
        assert_eq!(rpc_steambridge_remove_all_copies(&[]), Err(bad.clone()));
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[json!({})]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[json!({ "appName": "70" })]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[with("appName", json!(70))]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[with("observe", json!({ "roots": {} }))]),
            Err(bad.clone())
        );
        // ...and the crate's own strict decode refuses a planted bottle, which the generated one tolerates.
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[with("bottle", json!("GameLibSteamBridge"))]),
            Err(bad.clone())
        );
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[with("bottleName", json!("../x"))]),
            Err(bad)
        );
    }

    /// 96.3-12: with the boot contexts installed, the sweep answers `not-ready` while either context is missing, and a
    /// non-numeric `appName` answers `invalid appId` with nothing called. The sweep is not macOS-only, so the platform
    /// plays no part: the test never reaches a steampoll op on any host.
    #[test]
    fn steambridge_remove_all_copies_answers_over_the_shell_with_the_boot_contexts() {
        let _turn = turn();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(
            fictional_home().as_path(),
            json!({}),
        )));
        gamelib_steambridge::install::reset_for_test();
        gamelib_steambridge::maintenance::reset_for_test();
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[remove_all_call("70")]),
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
            rpc_steambridge_remove_all_copies(&[remove_all_call("70")]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        gamelib_steambridge::maintenance::install_for_test(Arc::new(maintenance_ctx()));
        assert_eq!(
            rpc_steambridge_remove_all_copies(&[remove_all_call("../70")]),
            Ok(json!({ "removed": 0, "refused": 0, "error": "invalid appId" }))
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
        let out = redist_op(&redist_call("1000000")).expect("answered");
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

    /// 96-15 (D-02, SC1): `steambridge_helper_ensure` over the wire refuses a malformed payload before the crate,
    /// answers `not-ready` before the helper context is installed, and off macOS answers its own word with nothing
    /// spawned.
    #[test]
    fn steambridge_helper_ensure_refuses_malformed_waits_for_the_boot_and_is_not_macos_off_mac() {
        let _turn = turn();
        gamelib_steambridge::helper::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let not_ready = Err(gamelib_steambridge::ops::NOT_READY.to_string());
        for args in [
            vec![],
            vec![json!({ "appId": "1" })],
            vec![json!({ "appId": "1", "offline": "no" })],
            vec![json!({ "appId": 7, "offline": false })],
            vec![json!({ "appId": "1", "offline": false, "extra": true })],
        ] {
            let refused = helper_ensure_op(&args);
            assert!(refused.is_err(), "{args:?}");
            assert_ne!(
                refused, not_ready,
                "{args:?} was refused before the crate, not by the missing context"
            );
        }
        assert_eq!(
            helper_ensure_op(&[json!({ "appId": "206060", "offline": false })]),
            not_ready,
            "before the helper context is installed"
        );
        let mut ctx = inert_helper_ctx(None, Path::new("/gamelib-steambridge-test"));
        ctx.platform = "linux";
        assert!(gamelib_steambridge::helper::install(Arc::new(ctx)));
        assert_eq!(
            helper_ensure_op(&[json!({ "appId": "206060", "offline": false })]),
            Err("steambridge_helper_ensure:not-macos".to_string())
        );
        gamelib_steambridge::helper::reset_for_test();
    }

    /// 96-15 (T-96-35): `steambridge_other_session` and `steambridge_play_here` over the wire refuse a malformed payload
    /// before the crate, answer `not-ready` before the helper context is installed, and Play here answers `bad-app-id`
    /// for any appId that is not 1 to 10 digits.
    #[test]
    fn steambridge_other_session_and_play_here_refuse_malformed_and_wait_for_the_boot() {
        let _turn = turn();
        gamelib_steambridge::helper::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let not_ready = Err(gamelib_steambridge::ops::NOT_READY.to_string());
        let handlers: [(&str, RpcHandler); 2] = [
            ("steambridge_other_session", rpc_steambridge_other_session),
            ("steambridge_play_here", rpc_steambridge_play_here),
        ];
        for (op, handler) in handlers {
            for args in [
                vec![],
                vec![json!({})],
                vec![json!({ "appId": 7 })],
                vec![json!({ "appId": "1", "extra": true })],
            ] {
                let refused = handler(&args);
                assert!(refused.is_err(), "{op} {args:?}");
                assert_ne!(
                    refused, not_ready,
                    "{op} {args:?}: refused before the crate"
                );
            }
            assert_eq!(
                handler(&[json!({ "appId": "206060" })]),
                not_ready,
                "{op} before the helper context is installed"
            );
        }
        // The generator supports no pattern, so the digit rule is zod's at the sidecar and the crate's again here: a
        // bad appId is a named refusal with nothing run, even before the helper context exists.
        for bad in ["12345678901", "", "12a", "-1"] {
            assert_eq!(
                rpc_steambridge_play_here(&[json!({ "appId": bad })]),
                Ok(json!({ "ok": false, "reason": "bad-app-id" })),
                "{bad:?}"
            );
        }
        gamelib_steambridge::helper::reset_for_test();
    }

    // ---- 97.1-11: the DRM prefetch on the wire ----

    /// A frontend that says nothing.
    struct QuietFrontend;

    impl Frontend for QuietFrontend {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    fn prefetch_call(app_id: &str, wrapper: &str) -> Vec<Value> {
        vec![json!({ "appId": app_id, "drmWrapper": wrapper, "cegMarkers": [] })]
    }

    /// 97.1-11 (T-97.1-40, D-15): `steambridge_drm_prefetch` over the wire refuses a malformed payload before the crate (the
    /// generated decode) and again inside it (the strict decode and the bounds), and answers `not-ready`, never a download, before
    /// the prefetch host is installed. The bad-args answer is never `not-ready`.
    #[test]
    fn steambridge_drm_prefetch_refuses_malformed_and_waits_for_the_boot() {
        let _turn = turn();
        gamelib_steambridge::drm::prefetch::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let not_ready = Err(gamelib_steambridge::ops::NOT_READY.to_string());
        let bad_args = Err("steambridge_drm_prefetch:bad-args".to_string());
        for args in [
            vec![],
            vec![json!({})],
            vec![json!([])],
            vec![json!({ "appId": "1" })],
            vec![json!({ "appId": 7, "cegMarkers": [] })],
            vec![json!({ "appId": "1", "cegMarkers": [], "appFolder": "folder" })],
            vec![json!({ "appId": "1", "cegMarkers": [1] })],
            vec![json!({ "appId": "1", "drmWrapper": "other", "cegMarkers": [] })],
        ] {
            let refused = rpc_steambridge_drm_prefetch(&args);
            assert_eq!(refused, bad_args, "{args:?}");
            assert_ne!(refused, not_ready, "{args:?}: refused before any context");
        }
        // The crate's own bounds, past the generated decode (which bounds the text at the sidecar, not here).
        let too_many: Vec<String> = (0..65).map(|_| "m".to_string()).collect();
        assert_eq!(
            rpc_steambridge_drm_prefetch(&[json!({
                "appId": "1", "drmWrapper": "steamstub", "cegMarkers": too_many
            })]),
            bad_args
        );
        assert_eq!(
            rpc_steambridge_drm_prefetch(&prefetch_call("219990", "none")),
            not_ready,
            "before the prefetch host is installed"
        );
    }

    /// 97.1-11 (D-15): the real channel, the shell's handler, the crate op and the production steps (built over a real engine
    /// context) answer `not-applicable` for a title with no steamstub wrapper, and download and run nothing.
    #[test]
    fn steambridge_drm_prefetch_answers_not_applicable_through_the_channel_and_builds_the_production_steps(
    ) {
        let _turn = turn();
        gamelib_steambridge::drm::prefetch::reset_for_test();
        let root = gamelib_testutil::FakeHome::new("steambridge-prefetch-");
        let home = root.root().join("home");
        let engine =
            session_tests::engine_on(root.root(), gamelib_engine::ctx::Platform::Linux, |e| e);
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        assert!(gamelib_steambridge::drm::prefetch::install(Arc::new(
            prefetch_host_over(
                Arc::new(QuietFrontend),
                root.root(),
                &home,
                move || Some(Arc::clone(&engine)),
                gamelib_core::shutdown::Shutdown::new(),
            )
        )));
        assert_eq!(
            rpc_steambridge_drm_prefetch(&prefetch_call("219990", "none")),
            Ok(json!({ "status": "not-applicable" }))
        );
        // A steamstub title with CEG markers is not the layer mode either.
        assert_eq!(
            rpc_steambridge_drm_prefetch(&[json!({
                "appId": "219990", "drmWrapper": "steamstub", "cegMarkers": ["CEG"]
            })]),
            Ok(json!({ "status": "not-applicable" }))
        );
        // The channel the renderer-side name maps to is this handler's.
        assert!(include_str!("rust_dispatch.rs").contains(
            "RustInvokeChannel::SteambridgeDrmPrefetch => rpc_steambridge_drm_prefetch(args),"
        ));
        assert_eq!(
            crate::ipc_contract::RustInvokeChannel::from_name("steambridge_drm_prefetch"),
            Some(crate::ipc_contract::RustInvokeChannel::SteambridgeDrmPrefetch)
        );
        gamelib_steambridge::drm::prefetch::reset_for_test();
    }

    /// 97.1-11: the host builds no steps until the engine context exists, so a call before it answers `not-ready`.
    #[test]
    fn steambridge_drm_prefetch_waits_for_the_engine_before_building_the_steps() {
        let _turn = turn();
        gamelib_steambridge::drm::prefetch::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        assert!(gamelib_steambridge::drm::prefetch::install(Arc::new(
            prefetch_host_over(
                Arc::new(QuietFrontend),
                Path::new("app-folder"),
                &home,
                || None,
                gamelib_core::shutdown::Shutdown::new(),
            )
        )));
        assert_eq!(
            rpc_steambridge_drm_prefetch(&prefetch_call("219990", "steamstub")),
            Err(gamelib_steambridge::ops::NOT_READY.to_string())
        );
        gamelib_steambridge::drm::prefetch::reset_for_test();
    }

    // ---- 96-13 Task 2: the production helper ports ----

    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    fn pin_reply(source: &str, path: &str) -> Value {
        json!({ "source": source, "path": path, "pinSha256": "x", "steamUser": "u", "detail": null })
    }

    /// The strict reply parse of `steamApiPin.ts`: a path only from a pinned source, absolute, ending in
    /// `/libsteam_api.dylib`, with no NUL, newline or carriage return.
    #[test]
    fn the_pin_reply_parse_is_the_ts_parse() {
        let good = "/Users/u/Library/Application Support/GameLib/pin/libsteam_api.dylib";
        for source in ["cached", "snapshot", "fetched"] {
            assert_eq!(
                parse_pin_reply(&pin_reply(source, good)),
                PinReply::Pinned {
                    source: source.to_string(),
                    path: good.to_string()
                }
            );
        }
        let rejected = PinReply::Unpinned {
            detail: "rejected path in reply".to_string(),
        };
        for bad in [
            "relative/libsteam_api.dylib",
            "/a/libsteam_api.dylib\n",
            "/a/libsteam_api.dylib\r",
            "/a/lib\nsteam_api.dylib",
            "/a/lib\0steam_api.dylib",
            "/a/libsteam_api.so",
            "/a/xlibsteam_api.dylib2",
        ] {
            assert_eq!(
                parse_pin_reply(&pin_reply("cached", bad)),
                rejected,
                "{bad:?}"
            );
        }
        assert_eq!(
            parse_pin_reply(&json!({ "source": "cached" })),
            rejected,
            "no path"
        );
        assert_eq!(
            parse_pin_reply(&json!({ "source": "unpinned", "detail": "cache=miss" })),
            PinReply::Unpinned {
                detail: "cache=miss".to_string()
            }
        );
        assert_eq!(
            parse_pin_reply(&json!({ "source": "unsupported", "detail": "" })),
            PinReply::Unpinned {
                detail: "source=unsupported".to_string()
            }
        );
        assert_eq!(
            parse_pin_reply(&json!({})),
            PinReply::Unpinned {
                detail: "source=unknown".to_string()
            }
        );
        assert_eq!(
            parse_pin_reply(&json!("text")),
            PinReply::Unpinned {
                detail: "malformed reply".to_string()
            }
        );
    }

    /// A pin port over `resolve_reply` that waits `wait`, as macOS.
    fn pin_port(
        resolve_reply: impl Fn() -> Result<Value, String> + Send + Sync + 'static,
        mac: bool,
        wait: Duration,
    ) -> ShellSteamApiPin {
        ShellSteamApiPin(Arc::new(PinCore::new(
            Arc::new(resolve_reply),
            mac,
            wait,
            gamelib_core::shutdown::Shutdown::new(),
        )))
    }

    #[test]
    fn two_concurrent_resolves_share_one_in_flight_resolve() {
        let calls = Arc::new(AtomicUsize::new(0));
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let counted = calls.clone();
        let good = "/pin/libsteam_api.dylib";
        let port = Arc::new(pin_port(
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                let _ = gate.lock().unwrap().recv_timeout(Duration::from_secs(10));
                Ok(pin_reply("cached", good))
            },
            true,
            Duration::from_secs(10),
        ));
        let (a, b) = (port.clone(), port.clone());
        let first = std::thread::spawn(move || a.resolve());
        let second = std::thread::spawn(move || b.resolve());
        std::thread::sleep(Duration::from_millis(150));
        release.send(()).expect("release the resolve");
        assert_eq!(first.join().unwrap(), Some(PathBuf::from(good)));
        assert_eq!(second.join().unwrap(), Some(PathBuf::from(good)));
        assert_eq!(calls.load(Ordering::SeqCst), 1, "one resolve for both");
        // The slot is free again: the next launch resolves anew.
        release.send(()).expect("let the next resolve through");
        assert_eq!(port.resolve(), Some(PathBuf::from(good)));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight() {
        let calls = Arc::new(AtomicUsize::new(0));
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let counted = calls.clone();
        let good = "/pin/libsteam_api.dylib";
        let port = pin_port(
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                let _ = gate.lock().unwrap().recv_timeout(Duration::from_secs(10));
                Ok(pin_reply("fetched", good))
            },
            true,
            Duration::from_millis(60),
        );
        assert_eq!(port.resolve(), None, "this launch goes UNPINNED");
        assert_eq!(port.resolve(), None, "so does the next one still in flight");
        // 96-26: under a loaded full run the 60 ms wait can end before the resolve thread was first scheduled, so
        // the count is read only once that thread has started (it counts before it blocks on the gate).
        for _ in 0..200 {
            if calls.load(Ordering::SeqCst) >= 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "one resolve, not two");
        release.send(()).expect("release the resolve");
        // The resolve finished on its own thread: the next launch is pinned.
        let mut pinned = None;
        for _ in 0..100 {
            pinned = port.resolve();
            if pinned.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(pinned, Some(PathBuf::from(good)));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_relative_or_multiline_reply_path_and_a_failed_resolve_go_unpinned() {
        for reply in [
            Ok(pin_reply("cached", "relative/libsteam_api.dylib")),
            Ok(pin_reply("cached", "/a/libsteam_api.dylib\n")),
            Ok(json!({ "source": "unpinned", "detail": "cache=miss" })),
            Err("steam_api_pin_resolve:panic".to_string()),
        ] {
            let port = pin_port(move || reply.clone(), true, Duration::from_secs(5));
            assert_eq!(port.resolve(), None);
        }
    }

    #[test]
    fn off_macos_the_pin_answers_none_and_resolves_nothing() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = calls.clone();
        let port = pin_port(
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                Ok(pin_reply("cached", "/pin/libsteam_api.dylib"))
            },
            false,
            Duration::from_secs(5),
        );
        assert_eq!(port.resolve(), None);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_pin_wait_ends_when_shutdown_begins() {
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        let port = ShellSteamApiPin(Arc::new(PinCore::new(
            Arc::new(|| {
                std::thread::sleep(Duration::from_secs(3));
                Ok(json!({}))
            }),
            true,
            Duration::from_secs(10),
            shutdown.clone(),
        )));
        let token = shutdown.token();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            token.cancel();
        });
        let started = Instant::now();
        assert_eq!(port.resolve(), None);
        assert!(started.elapsed() < Duration::from_secs(2));
        waker.join().unwrap();
    }

    #[test]
    fn the_notice_seq_reads_the_counter_and_falls_back_to_the_midpoint() {
        let reads = Mutex::new(vec![
            Ok(json!(5)),
            Err("steampoll:down".to_string()),
            Ok(json!("seven")),
            Ok(json!(9)),
        ]);
        let seq = ShellNoticeSeq {
            read: Box::new(move || reads.lock().unwrap().remove(0)),
            last: Mutex::new(0.0),
        };
        assert_eq!(seq.next(), 5.0);
        // (5 + 5 + 1) / 2: newer than 5, never equal to the next integer Rust issues.
        assert_eq!(seq.next(), 5.5);
        // The fallback is held as the highest seen: (5.5 + 5 + 1) / 2.
        assert_eq!(seq.next(), 5.75);
        assert_eq!(seq.next(), 9.0);
    }

    #[test]
    fn the_offline_choice_reads_loginusers_under_the_steam_root() {
        let root = gamelib_testutil::FakeHome::new("steambridge-offline-");
        std::fs::create_dir_all(root.root().join("config")).expect("config dir");
        let vdf = "\"users\"\n{\n\t\"76561190000000001\"\n\t{\n\t\t\"MostRecent\"\t\"1\"\n\t\t\"WantsOfflineMode\"\t\"1\"\n\t}\n}\n";
        std::fs::write(root.root().join("config/loginusers.vdf"), vdf).expect("write");
        let at = root.root().to_path_buf();
        let port = ShellOfflineChoice {
            steam_root: Box::new(move || at.clone()),
        };
        assert_eq!(port.wants_offline_mode(), Some(true));
        let empty = gamelib_testutil::FakeHome::new("steambridge-offline-none-");
        let at = empty.root().to_path_buf();
        let port = ShellOfflineChoice {
            steam_root: Box::new(move || at.clone()),
        };
        assert_eq!(port.wants_offline_mode(), None, "no file");
    }

    #[test]
    fn the_title_port_answers_none_before_the_owner() {
        assert_eq!(ShellHelperLibrary.title("70"), None);
    }

    /// An opener that records what it was asked to open.
    #[derive(Default)]
    struct Recorded(Mutex<Vec<String>>);

    impl Opener for Recorded {
        fn open(&self, url: &str) -> Result<(), String> {
            self.0.lock().unwrap().push(url.to_string());
            Ok(())
        }
    }

    #[test]
    fn the_background_open_runs_open_dash_g_and_only_for_steam_urls() {
        let spec = background_open_spec("/usr/bin/open", "steam://open/main");
        assert_eq!(spec.program, "/usr/bin/open");
        assert_eq!(
            spec.argv,
            vec!["-g".to_string(), "steam://open/main".to_string()]
        );
        assert_eq!(spec.timeout, Some(OPEN_BOUND));
        let recorded = Arc::new(Recorded::default());
        let opener = BackgroundSteamOpener {
            fallback: recorded.clone(),
            mac: true,
            program: "/gamelib-test/not-open",
        };
        for refused in ["https://example.com", "file:///etc/passwd", "-g", ""] {
            assert_eq!(
                opener.open(refused),
                Err("steambridge:open-refused".to_string()),
                "{refused:?}"
            );
        }
        // macOS goes through the program, never the fallback; a program that cannot start fails the open.
        assert_eq!(
            opener.open("steam://open/main"),
            Err("steambridge:open-failed".to_string())
        );
        assert!(recorded.0.lock().unwrap().is_empty());
        // Off macOS the vetted opener takes the URL.
        let other = BackgroundSteamOpener {
            fallback: recorded.clone(),
            mac: false,
            program: MAC_OPEN,
        };
        assert_eq!(other.open("steam://open/main"), Ok(()));
        assert_eq!(
            *recorded.0.lock().unwrap(),
            vec!["steam://open/main".to_string()]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_background_open_that_exits_zero_succeeds() {
        let opener = BackgroundSteamOpener {
            fallback: Arc::new(Recorded::default()),
            mac: true,
            program: "/usr/bin/true",
        };
        assert_eq!(opener.open("steam://open/main"), Ok(()));
    }

    #[test]
    fn the_helper_context_reads_its_two_facts_the_way_the_ts_does() {
        // The state root is the TS `steamBridgeHelperStateDir`: `join(appFolder, 'steam-bridge')`, and the shell's
        // `user_data` is `appFolder` (`GamesConfig`'s folder).
        let ts = include_str!("../../src/backend/process/appPaths.ts");
        assert!(
            ts.contains("steamBridgeHelperStateDir: join(appFolder, 'steam-bridge')"),
            "the TS formula moved"
        );
        let ctx = inert_helper_ctx(None, Path::new("/gamelib-steambridge-test-user-data"));
        assert_eq!(
            ctx.state_root,
            PathBuf::from("/gamelib-steambridge-test-user-data/steam-bridge")
        );
        // The other-session switch (`GAMELIB_STEAM_OTHER_SESSION_CHECK`, `off` turns it off, anything else leaves it
        // on) has no TS twin to compare with since 96-24 deleted `otherSessionPlaying.ts`; the closure in
        // `helper_ctx_over` is its only reader, and `golden_other_session.rs` holds the recorded cases.
    }

    fn registered(
        ctx: &HelperCtx,
        app_id: &str,
    ) -> Arc<gamelib_steambridge::helper::registry::Entry> {
        let secret = gamelib_steambridge::helper::secret::new_secret().expect("secret");
        let (entry, _) = ctx.registry.insert_if_absent(app_id, || {
            Arc::new(gamelib_steambridge::helper::registry::Entry::new(
                app_id, false, secret,
            ))
        });
        entry
    }

    /// 96-13 (T-96-30): the sidecar's stdout ending stops every registered helper, in the order they started, and
    /// answers the count; 0 before the boot. `sidecar.rs`'s EOF branch calls it after the install-finish settle.
    #[test]
    fn the_sidecar_eof_stops_every_helper() {
        let _turn = turn();
        gamelib_steambridge::helper::reset_for_test();
        assert_eq!(on_sidecar_eof_stop_helpers(), 0, "before the boot");
        let ctx = Arc::new(inert_helper_ctx(
            None,
            Path::new("/gamelib-steambridge-test"),
        ));
        assert!(gamelib_steambridge::helper::install(ctx.clone()));
        assert_eq!(on_sidecar_eof_stop_helpers(), 0, "none registered");
        let a = registered(&ctx, "206060");
        let b = registered(&ctx, "70");
        assert_eq!(on_sidecar_eof_stop_helpers(), 2);
        assert!(a.stop.is_cancelled() && b.stop.is_cancelled());
        assert!(!ctx.registry.has_live());
        gamelib_steambridge::helper::reset_for_test();

        let source = include_str!("sidecar.rs");
        let settle = source
            .find("on_sidecar_eof_settle_install_finishes();")
            .expect("the EOF path settles the owed install finishes");
        let stop = source
            .find("on_sidecar_eof_stop_helpers();")
            .expect("the EOF path stops the helpers");
        assert!(settle < stop, "stopped after the install finishes settle");
    }

    /// 96.2-13 (96.2 plan-time decision Q5, D-07): a sidecar EOF with a live bridged session stops the helper and ONLY the
    /// helper. The game is the player's, so its session record, its launch record, the pids it recorded and the registrant
    /// it holds on the shutdown all stay where they were; Rust's own monitor ends the session when the game exits. (The
    /// owner's session set is the owner's; `on_sidecar_eof_steamlib` empties only the TypeScript set, proven in
    /// `gamelib-steamlib`'s `bridge_running` tests.)
    #[test]
    fn the_sidecar_eof_stops_the_helper_and_leaves_a_running_bridged_session_alone() {
        use gamelib_steambridge::session::registry::{PidKind, SessionPid};

        let _turn = turn();
        gamelib_steambridge::helper::reset_for_test();
        gamelib_steambridge::session::reset_for_test();
        let helper_ctx = Arc::new(inert_helper_ctx(
            None,
            Path::new("/gamelib-steambridge-test"),
        ));
        assert!(gamelib_steambridge::helper::install(helper_ctx.clone()));
        let helper = registered(&helper_ctx, "206060");

        let session_shutdown = gamelib_core::shutdown::Shutdown::new();
        let session = Arc::new(gamelib_steambridge::session::SessionCtx::new(
            session_shutdown.clone(),
        ));
        gamelib_steambridge::session::install_for_test(session.clone());
        let generation = session
            .registry
            .begin(
                &session_shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                gamelib_steambridge::bottle::BottleFacts::default(),
            )
            .generation;
        assert!(session.registry.hold_launch_record("206060", generation));
        let game = gamelib_proc::kill_tree::StampedPid {
            pid: 4242,
            stamp: 7,
        };
        assert!(session.registry.record_pid(
            "206060",
            generation,
            SessionPid {
                kind: PidKind::Game,
                pid: game
            }
        ));

        assert_eq!(on_sidecar_eof_stop_helpers(), 1, "the helper is stopped");
        assert!(helper.stop.is_cancelled());
        assert!(!helper_ctx.registry.has_live());

        assert!(
            session.registry.is_current("206060", generation),
            "the running session is still the live one"
        );
        assert_eq!(
            session.registry.launch_bottle("206060").as_deref(),
            Some("GameLibSteamBridge-206060"),
            "its launch record is still held"
        );
        assert_eq!(session.registry.exit_targets(), vec![game]);
        assert!(
            !session_shutdown.token().is_cancelled(),
            "a sidecar EOF is not a quit"
        );
        assert_eq!(
            session_shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"],
            "the session still holds its registrant"
        );

        gamelib_steambridge::session::reset_for_test();
        gamelib_steambridge::helper::reset_for_test();
    }

    /// 96.2-11: `steambridge_session_phase` over the wire from the shell's handler. The generated decode refuses a
    /// malformed payload before the crate, the handler answers `not-ready` until the session context is installed, and
    /// then answers the registry's phase: `null` with no session, `starting` and `running` as the session advances.
    #[test]
    fn steambridge_session_phase_refuses_malformed_waits_for_the_boot_and_answers_the_phase() {
        use gamelib_steambridge::bottle::BottleFacts;
        use gamelib_steambridge::session::registry::Phase;
        let _turn = turn();
        gamelib_steambridge::session::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        // The generated decode alone refuses a shape zod would not have sent.
        for args in [
            vec![],
            vec![json!({})],
            vec![json!({ "appId": 7 })],
            vec![Value::Null],
        ] {
            assert!(
                SteambridgeSessionPhaseArgs::from_args(&args).is_err(),
                "{args:?}"
            );
            assert_eq!(
                rpc_steambridge_session_phase(&args),
                Err("steambridge_session_phase:bad-args".to_string()),
                "{args:?}"
            );
        }
        // A member the generated struct ignores is the crate's strict decode.
        assert_eq!(
            rpc_steambridge_session_phase(&[json!({ "appId": "1", "extra": true })]),
            Err("steambridge_session_phase:bad-args".to_string())
        );
        let ask = || rpc_steambridge_session_phase(&[json!({ "appId": "206060" })]);
        assert_eq!(
            ask(),
            Err(gamelib_steambridge::ops::NOT_READY.to_string()),
            "before the session context is installed"
        );

        let session = Arc::new(SessionCtx::new(gamelib_core::shutdown::Shutdown::new()));
        gamelib_steambridge::session::install_for_test(session.clone());
        assert_eq!(ask(), Ok(json!({ "phase": null })), "no session");
        let generation = session
            .registry
            .begin(
                &session.shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation;
        assert!(session
            .registry
            .set_phase("206060", generation, Phase::Starting));
        assert_eq!(ask(), Ok(json!({ "phase": "starting" })));
        assert!(session
            .registry
            .set_phase("206060", generation, Phase::Running));
        assert_eq!(ask(), Ok(json!({ "phase": "running" })));
        gamelib_steambridge::session::reset_for_test();
    }

    /// A well-formed `steambridge_launch` payload: no helper, no install root, nothing the crate would refuse.
    fn launch_payload() -> Value {
        json!({
            "appId": "206060",
            "offline": false,
            "title": "Launch Fixture",
            "exePath": "/bottle/drive_c/Game/Fixture.exe",
            "installRoot": null,
            "helper": null,
            "settings": {
                "wineVersion": {
                    "bin": "/cx/bin/wine",
                    "name": "CrossOver",
                    "type": "crossover",
                    "wineserver": "/cx/bin/wineserver"
                },
                "enviromentOptions": [],
                "wineCrossoverBottle": "GameLibSteamBridge-206060"
            },
            "redistSettings": {},
            "commandParts": ["/bottle/drive_c/Game/Fixture.exe"],
            "startFolder": "/bottle/drive_c/Game",
            "facts": {
                "protectedNames": [],
                "drmRunnerBinDir": null,
                "registeredWineserverBin": null,
                "hintWineBins": []
            },
            "arms": { "withoutSteam": false, "drm": false, "overlay": false },
            "wineLog": null,
            "overlayShimLines": []
        })
    }

    /// 96.2-11: `steambridge_launch` over the wire from the shell's handler. The generated decode refuses a malformed
    /// payload before the crate, the crate's strict decode refuses what the generated one ignores, the handler answers
    /// `not-ready` until the session context is installed, and then a launch whose spawn is refused (this context's wine port
    /// is the inert default) answers `{ started: false, generation }` with nothing else.
    #[test]
    fn steambridge_launch_refuses_malformed_waits_for_the_boot_and_answers_the_launch() {
        let _turn = turn();
        gamelib_steambridge::session::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let bad = Err("steambridge_launch:bad-args".to_string());
        for args in [
            vec![],
            vec![json!({})],
            vec![Value::Null],
            vec![{
                let mut p = launch_payload();
                p["appId"] = json!(206060);
                p
            }],
            vec![{
                let mut p = launch_payload();
                p.as_object_mut().unwrap().remove("arms");
                p
            }],
        ] {
            assert!(SteambridgeLaunchArgs::from_args(&args).is_err(), "{args:?}");
            assert_eq!(rpc_steambridge_launch(&args), bad, "{args:?}");
        }
        // Members the generated struct ignores, or a bound it does not know, are the crate's strict decode.
        for edit in [
            |p: &mut Value| p["extra"] = json!(1),
            |p: &mut Value| p["appId"] = json!("20606x"),
            |p: &mut Value| p["title"] = json!("t".repeat(513)),
            |p: &mut Value| p["commandParts"] = json!(vec!["a"; 257]),
        ] {
            let mut payload = launch_payload();
            edit(&mut payload);
            assert!(SteambridgeLaunchArgs::from_args(&[payload.clone()]).is_ok());
            assert_eq!(rpc_steambridge_launch(&[payload]), bad);
        }
        assert_eq!(
            rpc_steambridge_launch(&[launch_payload()]),
            Err(gamelib_steambridge::ops::NOT_READY.to_string()),
            "before the session context is installed"
        );

        let shutdown = gamelib_core::shutdown::Shutdown::new();
        gamelib_steambridge::session::install_for_test(Arc::new(SessionCtx::new(shutdown.clone())));
        assert_eq!(
            rpc_steambridge_launch(&[launch_payload()]),
            Ok(json!({ "started": false, "generation": 1 }))
        );
        shutdown.token().cancel();
        gamelib_steambridge::session::reset_for_test();
    }

    /// CR-01 (97-12): the TypeScript stock shape with the stored global `winePrefix` (the factory shared prefix
    /// `config.getSettings()` carries) crosses the wire on the CrossOver arm and passes the D-11 prefix check (the prefix is
    /// inert there; the answer is the inert wine port's `started: false`). The same payload on a prefix-reading wine (type
    /// `wine`) is still `bad-args`: its prefix is not the game's own bottle folder.
    #[test]
    fn steambridge_launch_accepts_the_stock_crossover_shape_with_a_stored_global_wine_prefix() {
        let _turn = turn();
        gamelib_steambridge::session::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        gamelib_steambridge::session::install_for_test(Arc::new(
            SessionCtx::new(shutdown.clone()).with_user_home(home.clone()),
        ));
        let global_prefix = home.join("Games/GameLib/Prefixes/shared");
        let mut payload = launch_payload();
        payload["settings"]["winePrefix"] = json!(global_prefix.to_string_lossy());
        assert_eq!(
            rpc_steambridge_launch(&[payload.clone()]),
            Ok(json!({ "started": false, "generation": 1 }))
        );
        payload["settings"]["wineVersion"]["type"] = json!("wine");
        assert_eq!(
            rpc_steambridge_launch(&[payload]),
            Err("steambridge_launch:bad-args".to_string())
        );
        shutdown.token().cancel();
        gamelib_steambridge::session::reset_for_test();
    }

    /// 96.2-11: `steambridge_session_stop` over the wire from the shell's handler: it refuses a malformed payload, waits for
    /// the boot, and answers `{ stopped: false }` for an app with nothing running.
    #[test]
    fn steambridge_session_stop_refuses_malformed_waits_for_the_boot_and_answers_nothing_running() {
        let _turn = turn();
        gamelib_steambridge::session::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let bad = Err("steambridge_session_stop:bad-args".to_string());
        for args in [vec![], vec![json!({})], vec![json!({ "appId": 7 })]] {
            assert!(
                SteambridgeSessionStopArgs::from_args(&args).is_err(),
                "{args:?}"
            );
            assert_eq!(rpc_steambridge_session_stop(&args), bad, "{args:?}");
        }
        for args in [
            vec![json!({ "appId": "206060", "extra": true })],
            vec![json!({ "appId": "20606x" })],
        ] {
            assert_eq!(rpc_steambridge_session_stop(&args), bad, "{args:?}");
        }
        let ask = || rpc_steambridge_session_stop(&[json!({ "appId": "206060" })]);
        assert_eq!(
            ask(),
            Err(gamelib_steambridge::ops::NOT_READY.to_string()),
            "before the session context is installed"
        );
        gamelib_steambridge::session::install_for_test(Arc::new(SessionCtx::new(
            gamelib_core::shutdown::Shutdown::new(),
        )));
        assert_eq!(ask(), Ok(json!({ "stopped": false })));
        gamelib_steambridge::session::reset_for_test();
    }

    /// An engine that records its ops and answers a CrossOver bin dir and a successful kill.
    struct RecordingEngine(Mutex<Vec<String>>);

    impl BridgeEngine for RecordingEngine {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            self.0.lock().unwrap().push(op.to_string());
            match op {
                "engine_cx_resolve_bin_dir" => Ok(json!("/cx/bin")),
                "engine_bottle_kill_wineserver" => Ok(json!(true)),
                "engine_bottle_create_crossover" | "engine_bottle_create_fallback" => {
                    Ok(json!({ "status": "done", "createdHere": true }))
                }
                "engine_bottle_record_crossover"
                | "engine_bottle_record_pinned"
                | "engine_bottle_remove_created" => Ok(json!(true)),
                "engine_bottle_cancel_create" => Ok(json!(false)),
                _ => Ok(json!(null)),
            }
        }
    }

    fn bottle_facts() -> Value {
        json!({
            "protectedNames": [],
            "drmRunnerBinDir": null,
            "registeredWineserverBin": null,
            "hintWineBins": []
        })
    }

    /// 96.1-06 (T-96.1-16, T-96.1-17): `steambridge_bottle_stop` over the wire from the shell's handler. It answers
    /// `not-ready` before the bottle context is installed, runs the Rust stop family over the installed one (a stop of a
    /// bottle with no directory touches no engine; the deadline kill reaches the engine), and refuses a malformed
    /// payload in the generated decode or the crate's strict decode before any engine call.
    #[test]
    fn steambridge_bottle_stop_runs_the_stop_family_and_refuses_a_bad_payload() {
        let _turn = turn();
        gamelib_steambridge::bottle::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let stop = json!({ "appId": "206060", "mode": "stop", "facts": bottle_facts() });
        assert_eq!(
            rpc_steambridge_bottle_stop(std::slice::from_ref(&stop)),
            Err("steambridge:not-ready".to_string()),
            "before the bottle context is installed"
        );
        let engine = Arc::new(RecordingEngine(Mutex::new(Vec::new())));
        assert!(gamelib_steambridge::bottle::install(Arc::new(
            BottleCtx::new(
                engine.clone(),
                home.clone(),
                gamelib_core::shutdown::Shutdown::new(),
            )
        )));
        assert_eq!(
            rpc_steambridge_bottle_stop(std::slice::from_ref(&stop)),
            Ok(json!({ "status": "absent" }))
        );
        assert!(engine.0.lock().unwrap().is_empty(), "an absent bottle");
        assert_eq!(
            rpc_steambridge_bottle_stop(&[
                json!({ "appId": "abc", "mode": "stop", "facts": bottle_facts() })
            ]),
            Ok(json!({ "status": "refused", "error": "Invalid appId: \"abc\"" }))
        );
        assert_eq!(
            rpc_steambridge_bottle_stop(&[json!({ "appId": "206060", "mode": "kill",
                "timeoutMs": 15000, "facts": bottle_facts() })]),
            Ok(json!({ "killed": true }))
        );
        assert!(engine
            .0
            .lock()
            .unwrap()
            .contains(&"engine_bottle_kill_wineserver".to_string()));
        let calls = engine.0.lock().unwrap().len();
        let bad = Err("steambridge_bottle_stop:bad-args".to_string());
        let with = |extra: Value| {
            let mut v = json!({ "appId": "206060", "mode": "stop", "facts": bottle_facts() });
            for (k, val) in extra.as_object().unwrap() {
                v[k] = val.clone();
            }
            rpc_steambridge_bottle_stop(&[v])
        };
        // The generated decode: a wrong type, a wrong mode word, a missing facts, no payload.
        assert_eq!(with(json!({ "appId": 7 })), bad);
        assert_eq!(with(json!({ "mode": "delete" })), bad);
        assert_eq!(
            rpc_steambridge_bottle_stop(&[json!({ "appId": "1", "mode": "stop" })]),
            bad
        );
        assert_eq!(rpc_steambridge_bottle_stop(&[]), bad);
        // The crate's strict decode: the bound a mode needs, a member the mode does not take, a ninth protected name.
        assert_eq!(with(json!({ "mode": "kill" })), bad);
        assert_eq!(with(json!({ "engineHint": "/x/wineserver" })), bad);
        let mut nine = bottle_facts();
        nine["protectedNames"] = json!(vec!["GameLibSteam"; 9]);
        assert_eq!(with(json!({ "facts": nine })), bad);
        assert_eq!(
            engine.0.lock().unwrap().len(),
            calls,
            "a refused payload touches nothing"
        );
        gamelib_steambridge::bottle::reset_for_test();
    }

    /// A settle timer that never fires: a scheduled settle stays pending until it is cancelled.
    struct NeverTimer;

    struct NeverHandle;

    impl gamelib_steambridge::bottle::settle::TimerHandle for NeverHandle {
        fn cancel(&self) {}
    }

    impl gamelib_steambridge::bottle::settle::SettleTimer for NeverTimer {
        fn after(
            &self,
            _delay_ms: u64,
            _fire: Box<dyn FnOnce() + Send>,
        ) -> Box<dyn gamelib_steambridge::bottle::settle::TimerHandle> {
            Box::new(NeverHandle)
        }
    }

    /// 96.1-06 (T-96.1-16): `steambridge_bottle_settle` over the wire from the shell's handler. It answers `not-ready`
    /// before the bottle context is installed, schedules only the app's own bottle, answers a cancel, and refuses a
    /// payload the action does not take in the generated decode or the crate's strict decode.
    #[test]
    fn steambridge_bottle_settle_schedules_cancels_and_refuses_a_bad_payload() {
        let _turn = turn();
        gamelib_steambridge::bottle::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let schedule = json!({ "action": "schedule", "appId": "206060",
            "bottleName": "GameLibSteamBridge-206060", "delayMs": 6000 });
        assert_eq!(
            rpc_steambridge_bottle_settle(std::slice::from_ref(&schedule)),
            Err("steambridge:not-ready".to_string()),
            "before the bottle context is installed"
        );
        let engine = Arc::new(RecordingEngine(Mutex::new(Vec::new())));
        let ctx = BottleCtx::new(
            engine.clone(),
            home.clone(),
            gamelib_core::shutdown::Shutdown::new(),
        )
        .with_settle_timer(Arc::new(NeverTimer));
        assert!(gamelib_steambridge::bottle::install(Arc::new(ctx)));
        assert_eq!(
            rpc_steambridge_bottle_settle(std::slice::from_ref(&schedule)),
            Ok(json!({ "scheduled": true }))
        );
        assert_eq!(
            rpc_steambridge_bottle_settle(&[json!({ "action": "schedule", "appId": "206060",
                "bottleName": "GameLibSteamBridge-1284190" })]),
            Ok(json!({ "scheduled": false })),
            "another app's bottle"
        );
        assert_eq!(
            rpc_steambridge_bottle_settle(&[json!({ "action": "cancel", "appId": "206060" })]),
            Ok(json!({ "cancelled": true }))
        );
        let bad = Err("steambridge_bottle_settle:bad-args".to_string());
        // The generated decode: a wrong action word, a wrong type, no payload.
        assert_eq!(
            rpc_steambridge_bottle_settle(&[json!({ "action": "fire", "appId": "206060" })]),
            bad
        );
        assert_eq!(
            rpc_steambridge_bottle_settle(&[json!({ "action": "cancel", "appId": 7 })]),
            bad
        );
        assert_eq!(rpc_steambridge_bottle_settle(&[]), bad);
        // The crate's strict decode: a member the action does not take, a missing name, a delay over its ceiling.
        assert_eq!(
            rpc_steambridge_bottle_settle(&[json!({ "action": "cancel", "appId": "206060",
                "delayMs": 1000 })]),
            bad
        );
        assert_eq!(
            rpc_steambridge_bottle_settle(&[json!({ "action": "schedule", "appId": "206060" })]),
            bad
        );
        assert_eq!(
            rpc_steambridge_bottle_settle(&[json!({ "action": "schedule", "appId": "206060",
                "bottleName": "GameLibSteamBridge-206060", "delayMs": 600001 })]),
            bad
        );
        assert!(engine.0.lock().unwrap().is_empty(), "no reap ran");
        gamelib_steambridge::bottle::reset_for_test();
    }

    /// 96.1-07 (T-96.1-19, T-96.1-21): `steambridge_bottle_provision`, `_provision_cancel` and `steambridge_bottle_discard`
    /// over the wire from the shell's handlers. Each answers `not-ready` before the bottle context is installed; a
    /// provision creates only the per-game bottle, a discard removes only a bottle that provision created, and a payload the
    /// generated decode or the crate's strict decode refuses is `bad-args` with nothing reaching the engine.
    #[test]
    fn steambridge_bottle_provision_cancel_and_discard_run_over_the_wire_and_refuse_a_bad_payload()
    {
        let _turn = turn();
        gamelib_steambridge::bottle::reset_for_test();
        let home = fictional_home();
        gamelib_steambridge::install_for_test(Arc::new(scripted_ctx(home.as_path(), json!({}))));
        let provision = json!({ "bottleName": "GameLibSteamBridge-206060",
            "hintWineBins": [], "cancelId": "c-1" });
        let cancel = json!({ "cancelId": "c-1" });
        let discard = json!({ "bottleName": "GameLibSteamBridge-206060" });
        let not_ready = Err("steambridge:not-ready".to_string());
        assert_eq!(
            rpc_steambridge_bottle_provision(std::slice::from_ref(&provision)),
            not_ready
        );
        assert_eq!(
            rpc_steambridge_bottle_provision_cancel(std::slice::from_ref(&cancel)),
            not_ready
        );
        assert_eq!(
            rpc_steambridge_bottle_discard(std::slice::from_ref(&discard)),
            not_ready
        );
        let engine = Arc::new(RecordingEngine(Mutex::new(Vec::new())));
        let ctx = BottleCtx::new(
            engine.clone(),
            home.clone(),
            gamelib_core::shutdown::Shutdown::new(),
        );
        assert!(gamelib_steambridge::bottle::install(Arc::new(ctx)));
        // A name that is not this app's per-game bottle is answered, and nothing is created or removed for it.
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "bottleName": "a/../b",
                "hintWineBins": [] })]),
            Ok(json!({ "status": "error", "error": "Invalid bottle name: \"a/../b\"" }))
        );
        assert_eq!(
            rpc_steambridge_bottle_discard(&[json!({ "bottleName": "GameLibSteamBridge-206060" })]),
            Ok(json!({ "removed": false })),
            "nothing created it yet"
        );
        assert!(engine.0.lock().unwrap().is_empty(), "no engine call yet");
        assert_eq!(
            rpc_steambridge_bottle_provision(std::slice::from_ref(&provision)),
            Ok(json!({ "status": "done", "createdHere": true }))
        );
        assert_eq!(
            rpc_steambridge_bottle_provision_cancel(std::slice::from_ref(&cancel)),
            Ok(json!({ "cancelled": false })),
            "that creation already finished"
        );
        assert_eq!(
            rpc_steambridge_bottle_discard(std::slice::from_ref(&discard)),
            Ok(json!({ "removed": true }))
        );
        let before = engine.0.lock().unwrap().len();
        let bad = |op: &str| Err(format!("{op}:bad-args"));
        let provision_op = "steambridge_bottle_provision";
        // The generated decode: no payload, a wrong type, a settings array; then the crate's: a half-named fallback.
        assert_eq!(rpc_steambridge_bottle_provision(&[]), bad(provision_op));
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "bottleName": 7,
                "hintWineBins": [] })]),
            bad(provision_op)
        );
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "bottleName": "GameLibSteamBridge-206060",
                "fallbackEngine": {}, "fallbackPinId": "p", "fallbackSettings": [], "hintWineBins": [] })]),
            bad(provision_op)
        );
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "bottleName": "GameLibSteamBridge-206060",
                "fallbackEngine": {}, "fallbackSettings": {}, "hintWineBins": [] })]),
            bad(provision_op)
        );
        // 96.1 IN-04: settings belong to the built-in arm alone, and are bounded.
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "bottleName": "GameLibSteamBridge-206060",
                "fallbackSettings": {}, "hintWineBins": [] })]),
            bad(provision_op)
        );
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "bottleName": "GameLibSteamBridge-206060",
                "fallbackEngine": {}, "fallbackPinId": "p",
                "fallbackSettings": { "blob": "x".repeat(70_000) }, "hintWineBins": [] })]),
            bad(provision_op)
        );
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "bottleName": "GameLibSteamBridge-206060",
                "hintWineBins": [], "cancelId": "bad id" })]),
            bad(provision_op)
        );
        assert_eq!(
            rpc_steambridge_bottle_provision(&[json!({ "path": "/tmp/x",
                "hintWineBins": [] })]),
            bad(provision_op)
        );
        assert_eq!(
            rpc_steambridge_bottle_provision_cancel(&[json!({ "cancelId": "bad id" })]),
            bad("steambridge_bottle_provision_cancel")
        );
        assert_eq!(
            rpc_steambridge_bottle_discard(&[json!({ "bottleName": "x", "extra": 1 })]),
            bad("steambridge_bottle_discard")
        );
        assert_eq!(
            engine.0.lock().unwrap().len(),
            before,
            "a refused payload reaches no engine op"
        );
        gamelib_steambridge::bottle::reset_for_test();
    }
}

/// The session context's production ports (96.2-10).
#[cfg(test)]
mod session_tests {
    use super::*;
    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_launch::ctx::LaunchCtx;
    use gamelib_launch::runner::stream::LaunchLogSink;
    use gamelib_log::{Level, Prefix, TargetBatch};
    use gamelib_steambridge::bottle::BottleFacts;
    use gamelib_steambridge::session::registry::Registry;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use gamelib_wine::ctx::WineCtx;
    use gamelib_wine::wine_cmd::env::GameSettingsView;
    use serde_json::json;
    use std::time::{Duration, Instant};

    struct Silent;

    impl Frontend for Silent {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    /// Keeps each general-log line it is given.
    #[derive(Default)]
    pub(super) struct Recorded(pub(super) Mutex<Vec<String>>);

    impl LaunchLogSink for Recorded {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _: Vec<TargetBatch>) {}
        fn general(&self, _: Prefix, _: Level, msg: &str) {
            self.0.lock().unwrap().push(msg.to_string());
        }
    }

    /// A shared engine context over `root` on `platform`, with the sinks a test hands it.
    pub(super) fn engine_on(
        root: &Path,
        platform: Platform,
        configure: impl FnOnce(EngineCtx) -> EngineCtx,
    ) -> Arc<EngineCtx> {
        configure(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            platform,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        ))
        .share()
    }

    /// A launch context over `engine`, its log sink `log`.
    pub(super) fn launch_over_engine(
        root: &Path,
        engine: Arc<EngineCtx>,
        log: Arc<Recorded>,
    ) -> Arc<LaunchCtx> {
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "0.0.0",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                temp: root.join("temp"),
                public_dir: None,
            },
            "0.0.0".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(log))
    }

    /// A launch context over `root` on Linux, its log sink `log`.
    pub(super) fn launch_over(root: &Path, log: Arc<Recorded>) -> Arc<LaunchCtx> {
        launch_over_engine(root, engine_on(root, Platform::Linux, |e| e), log)
    }

    #[cfg(unix)]
    fn script(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, format!("#!/bin/sh\n{body}")).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn a_generation() -> gamelib_steambridge::session::registry::Generation {
        Registry::new()
            .begin(
                &Shutdown::new(),
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation
    }

    /// A kill whose wineserver is a stand-in script running `body`, in a bottle directory under `root`.
    #[cfg(unix)]
    fn quit_kill(
        root: &Path,
        name: &str,
        env: Vec<(String, String)>,
        body: &str,
    ) -> gamelib_steambridge::session::ports::QuitKill {
        let wineserver = root.join(format!("wineserver-{name}"));
        script(&wineserver, body);
        gamelib_steambridge::session::ports::QuitKill {
            wineserver: wineserver.to_string_lossy().into_owned(),
            env,
            prefix: root.join("Bottles").join(name),
        }
    }

    /// 96.4-16 (D-964-07, T-96.4-47): the quit's kill runs `<wineserver> -k` in the bottle's own prefix, the
    /// session's extra environment kept and a `WINEPREFIX` in it replaced by the bottle's directory.
    #[cfg(unix)]
    #[test]
    fn steambridge_quit_wineserver_runs_k_with_the_bottle_prefix() {
        use gamelib_steambridge::session::ports::QuitWineserver;
        let home = FakeHome::new("steambridge-quit-k-");
        let root = home.root().to_path_buf();
        let out = root.join("seen.txt");
        let kill = quit_kill(
            &root,
            "GameLibSteamBridge-206060",
            vec![
                ("CX_ROOT".to_string(), "/x".to_string()),
                ("WINEPREFIX".to_string(), "/wrong".to_string()),
            ],
            &format!(
                "echo \"$*\" > '{o}'\necho \"WINEPREFIX=$WINEPREFIX\" >> '{o}'\necho \"CX_ROOT=$CX_ROOT\" >> '{o}'\n",
                o = out.display()
            ),
        );
        let prefix = kill.prefix.clone();
        let ran = ShellQuitWineserver.kill_all(vec![kill], Duration::from_secs(2));
        assert_eq!(ran, 1, "the kill ran to an exit");
        let seen = std::fs::read_to_string(&out).expect("the stand-in wrote its facts");
        let lines: Vec<&str> = seen.lines().collect();
        assert_eq!(lines[0], "-k", "the argv is exactly -k");
        assert_eq!(lines[1], format!("WINEPREFIX={}", prefix.display()));
        assert_eq!(lines[2], "CX_ROOT=/x");
    }

    /// 96.4-16: two bottles' kills run at once, not one after the other.
    #[cfg(unix)]
    #[test]
    fn steambridge_quit_wineserver_runs_every_bottle_at_once() {
        use gamelib_steambridge::session::ports::QuitWineserver;
        let home = FakeHome::new("steambridge-quit-par-");
        let root = home.root().to_path_buf();
        let kills = vec![
            quit_kill(&root, "GameLibSteamBridge-1", vec![], "sleep 0.4\n"),
            quit_kill(&root, "GameLibSteamBridge-2", vec![], "sleep 0.4\n"),
        ];
        let started = Instant::now();
        let ran = ShellQuitWineserver.kill_all(kills, Duration::from_secs(2));
        let took = started.elapsed();
        assert_eq!(ran, 2, "both kills ran to an exit");
        assert!(
            took < Duration::from_millis(1000),
            "the kills ran at once, took {took:?}"
        );
    }

    /// 96.4-16: a wineserver that never ends is abandoned at the bound, and the call answers what ended.
    #[cfg(unix)]
    #[test]
    fn steambridge_quit_wineserver_stays_inside_its_bound() {
        use gamelib_steambridge::session::ports::QuitWineserver;
        let home = FakeHome::new("steambridge-quit-bound-");
        let root = home.root().to_path_buf();
        let kills = vec![quit_kill(
            &root,
            "GameLibSteamBridge-3",
            vec![],
            "sleep 30\n",
        )];
        let started = Instant::now();
        let ran = ShellQuitWineserver.kill_all(kills, Duration::from_millis(400));
        let took = started.elapsed();
        assert_eq!(ran, 0, "an overrun is not a run to an exit");
        assert!(
            took < Duration::from_millis(650),
            "the call stayed inside its bound, took {took:?}"
        );
    }

    /// 96.4-16: the production session context carries this port, not the do-nothing default: a kill handed to the
    /// context's own `quit_wineserver` reaches a real spawn.
    #[cfg(unix)]
    #[test]
    fn steambridge_quit_wineserver_is_installed_in_the_session_context() {
        let home = FakeHome::new("steambridge-quit-wired-");
        let root = home.root().to_path_buf();
        let out = root.join("wired.txt");
        let kill = quit_kill(
            &root,
            "GameLibSteamBridge-4",
            vec![],
            &format!("echo ran > '{}'\n", out.display()),
        );
        let ctx = session_ctx_over(
            Arc::new(Silent),
            Path::new("/gamelib-steambridge-test-no-such-home"),
            Arc::new(gamelib_steambridge::session::reactions::NoReactionEffects),
        );
        let ran = ctx
            .quit_wineserver
            .kill_all(vec![kill], Duration::from_secs(2));
        assert_eq!(ran, 1, "the context's port ran the kill");
        assert!(out.exists(), "the stand-in wineserver was spawned");
    }

    /// 96.2-10 (D-07, T-96.2-22, T-96.2-23): the boot builds the session context over a home that does not exist
    /// with no file read, no task, no runtime and no child, and the production spawn runs a stand-in launcher as a
    /// Helper child: its group is in the `ChildSet` while it runs, the exit answers code 0, the named wine log holds
    /// the output and one `overlay_shim` line reaches the log.
    #[test]
    fn the_boot_builds_the_session_context_and_the_production_spawn_runs_a_helper_child() {
        let ctx = session_ctx_over(
            Arc::new(Silent),
            Path::new("/gamelib-steambridge-test-no-such-home"),
            Arc::new(gamelib_steambridge::session::reactions::NoReactionEffects),
        );
        assert_eq!(
            ctx.user_home,
            PathBuf::from("/gamelib-steambridge-test-no-such-home")
        );
        assert!(
            !ctx.shutdown.token().is_cancelled(),
            "building never begins a shutdown"
        );
        assert!(
            ctx.registry.phase("206060").is_none(),
            "no session exists after the boot"
        );
        assert!(ctx.task_handle.is_none(), "no runtime was handed over");
        assert!(
            !gamelib_proc::children::global()
                .labels()
                .contains(&"wine-command"),
            "no child was spawned"
        );

        #[cfg(unix)]
        {
            let home = FakeHome::new("steambridge-wine-");
            let root = home.root().to_path_buf();
            std::fs::create_dir_all(&root).unwrap();
            let wine = root.join("wine");
            let wineserver = root.join("wineserver");
            script(&wine, "echo 'overlay_shim: hello'\nsleep 0.2\n");
            script(&wineserver, "exit 0\n");
            let log = Arc::new(Recorded::default());
            let launch = launch_over(&root, log.clone());
            let port = ShellWineLaunch::over(
                Box::new({
                    let launch = launch.clone();
                    move || Some(launch.clone())
                }),
                Box::new(|| {
                    serde_json::from_value(json!({ "env": { "PATH": "/usr/bin:/bin" } })).unwrap()
                }),
            );
            let settings: GameSettingsView = serde_json::from_value(json!({
                "winePrefix": root.join("prefix"),
                "wineVersion": { "bin": wine, "name": "stand-in", "type": "wine", "wineserver": wineserver }
            }))
            .unwrap();
            let wine_log = root.join("206060-1.overlay.wine.log");
            let child = port
                .spawn(WineLaunchSpec {
                    app_id: "206060".to_string(),
                    generation: a_generation(),
                    settings,
                    command_parts: vec!["C:\\game\\game.exe".to_string()],
                    start_folder: root.to_string_lossy().into_owned(),
                    wait: false,
                    proton_verb: "run",
                    skip_prefix_check: true,
                    wine_log: Some(wine_log.to_string_lossy().into_owned()),
                    forward_shim_trace: true,
                    pid_sink: Arc::new(|_| {}),
                    spawn_class: WineSpawnClass::Helper,
                })
                .unwrap_or_else(|word| panic!("the spawn is refused: {word}"));

            let until = Instant::now() + Duration::from_secs(5);
            while !gamelib_proc::children::global()
                .labels()
                .contains(&"wine-command")
            {
                assert!(
                    Instant::now() < until,
                    "the child is never registered as a helper"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            let exit = gamelib_steambridge::session::runtime::runtime()
                .expect("the session runtime builds")
                .block_on(child.exit);
            assert_eq!(
                exit,
                WineExit {
                    code: Some(0),
                    error: None
                }
            );
            assert_eq!(
                std::fs::read_to_string(&wine_log).unwrap().trim_end(),
                "overlay_shim: hello"
            );
            let lines = log.0.lock().unwrap();
            let shim: Vec<_> = lines
                .iter()
                .filter(|l| l.contains("overlay_shim"))
                .collect();
            assert_eq!(
                shim,
                ["SteamGame: appId 206060 overlay_shim: hello"],
                "one shim line reaches the log, and nothing of the command's own output does"
            );
        }
    }

    /// 96.2-13 (T-96.2-28, the carry-forward from 96.2-10): the PRODUCTION wine launch surfaces the Helper child's pid with
    /// its start-time stamp through the spec's `pid_sink`, so a session records a launcher pid and the quit drain can end
    /// it. A test port that hands a pid back from `spawn` would pass whether or not production ever learned one: this
    /// runs the real `ShellWineLaunch` over a real child (a stand-in `wine` that sleeps), takes the pid it reported, proves
    /// it is the live stand-in with the stamp `probe::start_time` reads, then ends exactly that pid through
    /// `terminate_stamped_pids` and watches the production exit future resolve.
    #[cfg(unix)]
    #[test]
    fn the_production_spawn_reports_the_helper_childs_stamped_pid_and_a_stamped_kill_ends_it() {
        use gamelib_proc::kill_tree::{terminate_stamped_pids, StampedOutcome, StampedPid};

        let home = FakeHome::new("steambridge-wine-pid-");
        let root = home.root().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        let wine = root.join("wine");
        let wineserver = root.join("wineserver");
        script(&wine, "exec sleep 30\n");
        script(&wineserver, "exit 0\n");
        let launch = launch_over(&root, Arc::new(Recorded::default()));
        let port = ShellWineLaunch::over(
            Box::new(move || Some(launch.clone())),
            Box::new(|| {
                serde_json::from_value(json!({ "env": { "PATH": "/usr/bin:/bin" } })).unwrap()
            }),
        );
        let settings: GameSettingsView = serde_json::from_value(json!({
            "winePrefix": root.join("prefix"),
            "wineVersion": { "bin": wine, "name": "stand-in", "type": "wine", "wineserver": wineserver }
        }))
        .unwrap();
        let reported: Arc<Mutex<Vec<StampedPid>>> = Arc::default();
        let sink = {
            let reported = reported.clone();
            Arc::new(move |pid: StampedPid| reported.lock().unwrap().push(pid))
        };
        let child = port
            .spawn(WineLaunchSpec {
                app_id: "206060".to_string(),
                generation: a_generation(),
                settings,
                command_parts: vec!["C:\\game\\game.exe".to_string()],
                start_folder: root.to_string_lossy().into_owned(),
                wait: false,
                proton_verb: "run",
                skip_prefix_check: true,
                wine_log: None,
                forward_shim_trace: false,
                pid_sink: sink,
                spawn_class: WineSpawnClass::Helper,
            })
            .unwrap_or_else(|word| panic!("the spawn is refused: {word}"));
        let until = Instant::now() + Duration::from_secs(10);
        let target = loop {
            if let Some(pid) = reported.lock().unwrap().first().copied() {
                break pid;
            }
            assert!(
                Instant::now() < until,
                "production never reported the launcher's pid"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(reported.lock().unwrap().len(), 1, "reported exactly once");
        assert!(target.pid > 1, "a real pid");
        assert!(
            gamelib_proc::probe::is_alive(target.pid),
            "the reported pid is the live launcher"
        );
        assert_eq!(
            gamelib_proc::probe::start_time(target.pid),
            Some(target.stamp),
            "the stamp is the live process's own start time"
        );

        // The quit drain's call, on the pid the session would have recorded: the launcher ends and the run resolves.
        let outcomes = terminate_stamped_pids(&[target], Duration::from_secs(2), &|| false);
        assert_eq!(outcomes.len(), 1);
        assert!(
            matches!(
                outcomes[0].1,
                StampedOutcome::Terminated | StampedOutcome::Killed
            ),
            "{:?}",
            outcomes[0]
        );
        let exit = gamelib_steambridge::session::runtime::runtime()
            .expect("the session runtime builds")
            .block_on(child.exit);
        assert_eq!(exit.error, None, "{exit:?}");
        assert!(
            !gamelib_proc::probe::is_alive(target.pid),
            "the launcher is gone"
        );
    }

    /// 96.2-10: before the boot installed the launch context the spawn is refused by name, and a refused wine
    /// command (no usable wine) answers an exit that carries an error word, so the session rejects the launch at once.
    #[test]
    fn the_production_spawn_is_refused_before_the_launch_context_and_a_refused_wine_exits_with_an_error(
    ) {
        let home = FakeHome::new("steambridge-wine-refused-");
        let root = home.root().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        let spec = || WineLaunchSpec {
            app_id: "206060".to_string(),
            generation: a_generation(),
            settings: serde_json::from_value(json!({
                "winePrefix": root.join("prefix"),
                "wineVersion": { "bin": root.join("no-such-wine"), "name": "none", "type": "wine" }
            }))
            .unwrap(),
            command_parts: vec!["C:\\game.exe".to_string()],
            start_folder: root.to_string_lossy().into_owned(),
            wait: false,
            proton_verb: "run",
            skip_prefix_check: true,
            wine_log: None,
            forward_shim_trace: false,
            pid_sink: Arc::new(|_| {}),
            spawn_class: WineSpawnClass::Helper,
        };
        let before = ShellWineLaunch::over(Box::new(|| None), Box::new(Default::default));
        assert_eq!(
            before.spawn(spec()).err(),
            Some(WINE_LAUNCH_NOT_READY.to_string())
        );

        let launch = launch_over(&root, Arc::new(Recorded::default()));
        let port = ShellWineLaunch::over(
            Box::new(move || Some(launch.clone())),
            Box::new(Default::default),
        );
        let child = port.spawn(spec()).expect("starts");
        let exit = gamelib_steambridge::session::runtime::runtime()
            .expect("the session runtime builds")
            .block_on(child.exit);
        assert_eq!(
            exit,
            WineExit {
                code: None,
                error: Some(WINE_NOT_RUN.to_string())
            }
        );
    }

    /// The boot installs the context once, beside the others, and a second install keeps the first.
    #[test]
    fn the_session_context_installs_once() {
        // The session slot is process-wide: the wire-op tests of the `tests` module install into it under this turn.
        let _turn = super::tests::turn();
        gamelib_steambridge::session::reset_for_test();
        let ctx = || {
            Arc::new(session_ctx_over(
                Arc::new(Silent),
                Path::new("/h"),
                Arc::new(gamelib_steambridge::session::reactions::NoReactionEffects),
            ))
        };
        assert!(gamelib_steambridge::session::install(ctx()));
        assert!(!gamelib_steambridge::session::install(ctx()));
        gamelib_steambridge::session::reset_for_test();
    }

    /// The boot installs the bottled context once (96.3-03); installing reads nothing, so a home that does not exist is fine,
    /// and a second install keeps the first.
    /// PD-02 (96.3-03): the bridged launcher is a Helper spawn (D-07) and the bottled one a Game spawn.
    #[test]
    fn steambridge_the_spawn_class_maps_helper_and_game() {
        use gamelib_launch::runner::call_runner::SpawnClassArg;
        assert!(matches!(
            spawn_class_arg(WineSpawnClass::Helper),
            SpawnClassArg::Helper
        ));
        assert!(matches!(
            spawn_class_arg(WineSpawnClass::Game),
            SpawnClassArg::Game
        ));
    }

    /// The copy defaults of the CrossOver-required dialog: the bottled body, which carries `{{reason}}`, and the three
    /// reasons, each its TypeScript inline default.
    #[test]
    fn steambridge_the_crossover_required_copy_has_its_typescript_defaults() {
        use gamelib_steambridge::bottled::launch::{
            CROSSOVER_REQUIRED_BODY_KEY, REASON_BROKEN_KEY, REASON_EXPIRED_KEY, REASON_MISSING_KEY,
        };
        assert_eq!(
            session_copy_default(REASON_EXPIRED_KEY),
            "CrossOver trial expired"
        );
        assert_eq!(
            session_copy_default(REASON_BROKEN_KEY),
            "CrossOver isn't working"
        );
        assert_eq!(
            session_copy_default(REASON_MISSING_KEY),
            "CrossOver not found"
        );
        let catalog = gamelib_i18n::Catalog::default();
        let mut params = serde_json::Map::new();
        params.insert("reason".to_string(), json!("CrossOver trial expired"));
        assert_eq!(
            catalog.t_unescaped(
                CROSSOVER_REQUIRED_BODY_KEY,
                session_copy_default(CROSSOVER_REQUIRED_BODY_KEY),
                &params
            ),
            "This game runs through Windows Steam, which needs CrossOver (CrossOver trial expired). Install or renew CrossOver, then try again."
        );
    }

    /// A setup payload that fetches nothing (the boot's own needs an app handle).
    struct RefusingPayload;

    impl gamelib_steambridge::bottled::SetupPayload for RefusingPayload {
        fn fetch(
            &self,
            _url: &str,
            _dest: &Path,
        ) -> gamelib_core::process::BoxFuture<Result<(), String>> {
            Box::pin(async { Err("refused".to_string()) })
        }
    }

    /// The setup's context carries the Steam support folder the installer lands under and the three ports of 96.3-08.
    #[test]
    fn steambridge_bottled_context_carries_the_setup_ports() {
        let ctx = bottled_ctx(
            Path::new("/nonexistent-home"),
            Path::new("/nonexistent-user-data"),
            Arc::new(|| {}),
            Arc::new(RefusingPayload),
        );
        assert_eq!(
            ctx.steam_support_path,
            Path::new("/nonexistent-user-data/steam_store")
        );
        let refused = gamelib_steambridge::session::runtime::runtime()
            .expect("the session runtime builds")
            .block_on(
                ctx.payload
                    .fetch("https://x/y", Path::new("/nonexistent/y")),
            );
        assert_eq!(refused, Err("refused".to_string()));
    }

    /// The setup's installer URL is the one the guided client install downloads (one Valve CDN path, two crates).
    #[test]
    fn steambridge_bottled_setup_url_is_the_guided_install_url() {
        assert_eq!(
            gamelib_steambridge::bottled::provision::STEAM_SETUP_EXE_URL,
            gamelib_steamsvc::client_setup::STEAM_SETUP_EXE_URL
        );
    }

    /// The setup's download port downloads and nothing else: it opens no URL and starts no helper, and a URL that is not
    /// https is refused before any request (T-96.3-21).
    #[test]
    fn steambridge_bottled_download_port_is_https_only_and_does_nothing_else() {
        use gamelib_steamsvc::ports::SpawnPort;
        let port = ShellDownloadPort;
        assert!(port.open_url("https://x").is_err());
        let runtime = gamelib_steambridge::session::runtime::runtime().expect("the runtime builds");
        assert!(runtime
            .block_on(port.spawn_helper("echo", &["hi".to_string()]))
            .is_err());
        let refused = runtime.block_on(port.download(
            "http://example.invalid/SteamSetup.exe",
            Path::new("/nonexistent/SteamSetup.exe"),
            &|_, _| {},
        ));
        assert_eq!(
            refused,
            Err("refused: the installer URL is not https".to_string())
        );
    }

    /// The Wine check hands a bad call (no engine in the settings) back as the op's fixed word, never a panic, and answers
    /// on its own thread.
    #[test]
    fn steambridge_bottled_wine_check_answers_the_ops_fixed_word_for_a_bad_call() {
        use gamelib_steambridge::bottled::BottleWineCheck;
        let answer = gamelib_steambridge::session::runtime::runtime()
            .expect("the session runtime builds")
            .block_on(ShellBottleWineCheck.check("__gamelib_steam_bottle__", json!({})));
        assert_eq!(
            answer,
            Err("launch_check_wine_before_launch:bad-args".to_string())
        );
    }

    /// With no wine context nothing is detected, so a supplied engine is never one GameLib knows (PD-10).
    #[test]
    fn steambridge_bottled_detected_engines_are_empty_before_the_wine_context() {
        use gamelib_steambridge::bottled::DetectedEngines;
        if wine_dispatch::wine_ctx().is_none() {
            assert!(ShellDetectedEngines.bins().is_empty());
        }
    }

    /// The runtime-thread rule: the setup's own-thread helper answers from a thread of its own, named for its work, never
    /// the runtime worker that awaits it.
    #[test]
    fn steambridge_bottled_own_thread_work_runs_on_a_thread_of_its_own() {
        let caller = std::thread::current().id();
        let ran_on = gamelib_steambridge::session::runtime::runtime()
            .expect("the session runtime builds")
            .block_on(async {
                on_own_thread("steambridge-test-thread", || {
                    let me = std::thread::current();
                    (me.id(), me.name().map(str::to_string))
                })
                .await
            })
            .expect("the work ran");
        assert_ne!(ran_on.0, caller);
        assert_eq!(ran_on.1.as_deref(), Some("steambridge-test-thread"));
        let panicked = gamelib_steambridge::session::runtime::runtime()
            .expect("the session runtime builds")
            .block_on(on_own_thread("steambridge-test-panic", || -> u32 {
                panic!("work that fails")
            }));
        assert_eq!(panicked, None);
    }

    #[test]
    fn steambridge_bottled_context_installs_once() {
        let _turn = super::tests::turn();
        gamelib_steambridge::bottled::reset_for_test();
        let ctx = || {
            Arc::new(bottled_ctx(
                Path::new("/nonexistent-home"),
                Path::new("/nonexistent-user-data"),
                Arc::new(|| {}),
                Arc::new(RefusingPayload),
            ))
        };
        assert!(gamelib_steambridge::bottled::install(ctx()));
        assert!(!gamelib_steambridge::bottled::install(ctx()));
        gamelib_steambridge::bottled::reset_for_test();
    }

    /// The raise loop's `osascript` port runs the program with `-e <script>` on a plain thread and answers its trimmed stdout;
    /// a failing or missing program is a fixed word, never the script or the program's own text (96.3-04).
    #[test]
    fn steambridge_bottled_script_raiser_answers_stdout_and_fixed_words() {
        let hidden = Arc::new(Mutex::new(0_u32));
        let hide: HideApp = {
            let hidden = Arc::clone(&hidden);
            Arc::new(move || *hidden.lock().unwrap() += 1)
        };
        let raiser = |program: &str| ShellScriptRaiser {
            program: program.to_string(),
            hide: Arc::clone(&hide),
        };
        let run = |program: &str, script: &str| {
            let future = raiser(program).run(script);
            gamelib_steambridge::session::runtime::runtime()
                .expect("the session runtime builds")
                .block_on(future)
        };
        assert_eq!(
            run("/bin/echo", "return \"Game.exe pid=4242\""),
            Ok("-e return \"Game.exe pid=4242\"".to_string()),
            "the argv is -e then the script, stdout trimmed"
        );
        assert_eq!(
            run("/usr/bin/false", "x"),
            Err("osascript-failed".to_string())
        );
        assert_eq!(
            run("/nonexistent-dir/osascript", "secret script text"),
            Err("osascript-not-started".to_string()),
            "no script text, no path in the word"
        );
        raiser("/bin/echo").hide_app();
        assert_eq!(
            *hidden.lock().unwrap(),
            1,
            "hide_app calls the shell's hide"
        );
    }

    /// The Steam bottle row is read from, and written through, the `steam_store/config` document (96.3-03).
    #[test]
    fn steambridge_bottled_config_reads_and_writes_the_steam_store_row() {
        use gamelib_steambridge::bottled::BottleConfig;
        let home = FakeHome::new("gamelib-bottled-config-");
        let user_data = home.root().join("userData");
        std::fs::create_dir_all(user_data.join("steam_store")).expect("dir");
        std::fs::write(
            user_data.join("steam_store").join("config.json"),
            br#"{"bottleName":"MyBottle","wineCrossoverBottle":"MyBottle"}"#,
        )
        .expect("config");
        let host = Arc::new(StoreHost::new());
        let lookup_host = Arc::clone(&host);
        let lookup_dir = user_data.clone();
        let port = ShellBottleConfig {
            store: Box::new(move || {
                let row = gamelib_store::table::row_for_key(BOTTLE_CONFIG_ROW)?;
                let name = row.name.as_deref()?;
                let path = lookup_dir.join(&row.dir).join(format!("{name}.json"));
                lookup_host.open_row(row, path).ok()
            }),
        };
        assert_eq!(port.get("bottleName"), Some(json!("MyBottle")));
        assert_eq!(port.get("wineVersion"), None);
        let wine = json!({ "bin": "/cx/wine", "name": "CX", "type": "crossover" });
        port.set("wineVersion", wine.clone()).expect("set");
        assert_eq!(port.get("wineVersion"), Some(wine));
        // A row that cannot be opened reads as none and refuses a write with a fixed word.
        let none = ShellBottleConfig {
            store: Box::new(|| None),
        };
        assert_eq!(none.get("bottleName"), None);
        assert_eq!(
            none.set("wineVersion", json!(1)),
            Err("steambridge:bottle-config-unavailable".to_string())
        );
    }

    /// The install path comes from the owner's library entry (`install.install_path`), and an entry without one is none.
    #[test]
    fn steambridge_bottled_library_resolves_the_install_path_from_the_owner_entry() {
        use gamelib_steambridge::bottled::BottledLibrary;
        let library = ShellBottledLibrary {
            entry: Box::new(|app_id| match app_id {
                "200510" => Some(json!({ "install": { "install_path": "/steam/XCOM" } })),
                "200511" => Some(json!({ "install": { "install_path": "" } })),
                "200512" => Some(json!({ "install": {} })),
                _ => None,
            }),
        };
        assert_eq!(
            library.install_path("200510").as_deref(),
            Some("/steam/XCOM")
        );
        assert_eq!(library.install_path("200511"), None);
        assert_eq!(library.install_path("200512"), None);
        assert_eq!(library.install_path("999"), None);
        // No owner installed in a unit test: the production library knows no game.
        assert_eq!(
            ShellBottledLibrary::production().install_path("200510"),
            None
        );
    }

    /// The located CrossOver is a `WineInstallation` only when its `wine` exists, and the hints reach the lookup.
    #[test]
    fn steambridge_bottled_crossover_locator_builds_the_installation_only_for_an_existing_wine() {
        use gamelib_steambridge::bottled::CrossoverLocator;
        let home = FakeHome::new("gamelib-bottled-cx-");
        let bin_dir = home.root().join("cx").join("bin");
        std::fs::create_dir_all(&bin_dir).expect("dir");
        let dir = bin_dir.to_string_lossy().into_owned();
        let seen: Arc<Mutex<Vec<String>>> = Arc::default();
        let recorded = Arc::clone(&seen);
        let locator = ShellCrossoverLocator {
            resolve: Arc::new(move |hints| {
                recorded.lock().unwrap().extend(hints);
                Some(dir.clone())
            }),
        };
        // `wine` is not there yet.
        assert_eq!(locator.wine(&["/hint/wine".to_string()]), None);
        assert_eq!(*seen.lock().unwrap(), vec!["/hint/wine".to_string()]);
        std::fs::write(bin_dir.join("wine"), b"").expect("wine");
        let found = locator.wine(&[]).expect("found");
        assert_eq!(found["type"], "crossover");
        assert_eq!(found["name"], "CrossOver (Steam bottle runtime)");
        assert_eq!(found["bin"], json!(bin_dir.join("wine").to_string_lossy()));
        assert_eq!(
            found["wineserver"],
            json!(bin_dir.join("wineserver").to_string_lossy())
        );
        // An op that answers nothing locates nothing.
        let nothing = ShellCrossoverLocator {
            resolve: Arc::new(|_| None),
        };
        assert_eq!(nothing.wine(&[]), None);
    }

    /// With no engine context the global settings are none (never a panic).
    #[test]
    fn steambridge_bottled_global_settings_are_null_before_the_engine() {
        use gamelib_steambridge::bottled::GlobalSettings;
        let port = ShellGlobalSettings {
            engine: Box::new(|| None),
        };
        assert_eq!(port.settings(), Value::Null);
    }

    /// Records what the engine's UI is asked for, in order.
    #[derive(Default)]
    struct RecordedUi(Mutex<Vec<String>>);

    impl gamelib_engine::sinks::EngineUi for RecordedUi {
        fn notify(&self, title: &str, body: &str) {
            self.0
                .lock()
                .unwrap()
                .push(format!("notify {title}|{body}"));
        }
        fn show_dialog(&self, title: &str, body: &str, kind: &str, _ack_id: &str) -> bool {
            self.0
                .lock()
                .unwrap()
                .push(format!("dialog {kind} {title}|{body}"));
            true
        }
        fn raise_main_window(&self) {
            self.0.lock().unwrap().push("raise".to_string());
        }
        fn send_to_sidecar(&self, channel: &str, _args: Vec<Value>) {
            self.0.lock().unwrap().push(format!("sidecar {channel}"));
        }
    }

    /// A spawn seam that answers `ps` with `listing` (when it has one) and fails every other program.
    struct ScriptedPs(Option<&'static str>);

    impl gamelib_core::process::SpecRunner for ScriptedPs {
        fn run(
            &self,
            spec: gamelib_core::process::ProcSpec,
            _on_line: Option<gamelib_core::process::LineSink>,
        ) -> gamelib_core::process::BoxFuture<gamelib_core::process::SpecOutput> {
            let out = match (spec.program.as_str(), self.0) {
                ("ps", Some(listing)) => gamelib_core::process::SpecOutput {
                    code: Some(0),
                    stdout: listing.to_string(),
                    ..Default::default()
                },
                _ => gamelib_core::process::SpecOutput::default(),
            };
            Box::pin(async move { out })
        }
    }

    fn engine_lookup(engine: &Arc<EngineCtx>) -> EngineLookup {
        let engine = Arc::clone(engine);
        Box::new(move || Some(Arc::clone(&engine)))
    }

    /// Runs `work` on the session runtime from a plain test thread, as a session task would be.
    fn on_session<T>(work: impl std::future::Future<Output = T>) -> T {
        gamelib_steambridge::session::runtime::runtime()
            .expect("the session runtime builds")
            .block_on(work)
    }

    /// Waits up to five seconds for `done`.
    fn wait_for(what: &str, done: impl Fn() -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < until, "never happened: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// 96.2-10: the production deadline arms an `Effect` deadline on the engine context for the engine's 180 s. A test
    /// shortens the delay: the effect runs once when the timer fires and never after a cancel or a stand-down, and a key
    /// the engine refuses or a missing engine context is a fixed word.
    #[test]
    fn the_production_deadline_arms_an_effect_on_the_engine_and_a_cancel_stops_it() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        assert_eq!(
            ShellSessionDeadline::production().delay,
            Duration::from_secs(180)
        );

        let home = FakeHome::new("steambridge-deadline-");
        let engine = engine_on(home.root(), Platform::Linux, |e| e);
        let port = ShellSessionDeadline {
            engine: engine_lookup(&engine),
            delay: Duration::from_millis(60),
        };
        let fired = Arc::new(AtomicUsize::new(0));
        let effect = || -> Box<dyn Fn() + Send + Sync> {
            let fired = Arc::clone(&fired);
            Box::new(move || {
                fired.fetch_add(1, Ordering::SeqCst);
            })
        };

        on_session(async { port.arm("206060", effect()).expect("armed") });
        wait_for("the effect", || fired.load(Ordering::SeqCst) == 1);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(fired.load(Ordering::SeqCst), 1, "the effect runs once");
        assert!(
            !port.cancel("206060", CancelReason::FirstMatch),
            "none left"
        );

        let long = ShellSessionDeadline {
            engine: engine_lookup(&engine),
            delay: Duration::from_millis(250),
        };
        on_session(async { long.arm("206060", effect()).expect("armed") });
        assert!(long.cancel("206060", CancelReason::FirstMatch));
        assert!(!long.cancel("206060", CancelReason::FirstMatch));
        on_session(async { long.arm("206060", effect()).expect("armed") });
        assert!(long.stand_down("206060"));
        std::thread::sleep(Duration::from_millis(450));
        assert_eq!(
            fired.load(Ordering::SeqCst),
            1,
            "a cancelled or stood-down deadline never fires"
        );

        assert_eq!(
            on_session(async { port.arm("not an engine key", effect()) }),
            Err("bad-args".to_string())
        );
        let none = ShellSessionDeadline {
            engine: Box::new(|| None),
            delay: Duration::from_millis(60),
        };
        assert_eq!(
            none.arm("206060", effect()),
            Err("engine:not-ready".to_string())
        );
        assert!(!none.cancel("206060", CancelReason::Superseded));
        assert!(!none.stand_down("206060"));
    }

    /// 96.2-10: the production dialog renders `didntStart` with `{ title, seconds: 180 }` in the profile language through
    /// `show_engine_dialog` (a notification, a raise and the in-app dialog), falls back to the inline English when the
    /// catalogue lacks the copy, and shows nothing before the engine context exists.
    #[test]
    fn the_production_dialog_renders_the_profile_language_copy_through_the_engine_dialog() {
        use gamelib_steambridge::session::effects::{
            DIDNT_START_BODY_KEY, DIDNT_START_KIND, DIDNT_START_TITLE_KEY,
        };
        let home = FakeHome::new("steambridge-dialog-");
        let root = home.root().to_path_buf();
        std::fs::create_dir_all(root.join("locales").join("fr")).unwrap();
        std::fs::write(
            root.join("locales").join("fr").join("gamelib.json"),
            r#"{"steam":{"engine":{"didntStart":{"title":"Jeu non demarre","body":"{{title}} n'a pas demarre en {{seconds}} secondes."}}}}"#,
        )
        .unwrap();
        let french = Arc::new(gamelib_i18n::Catalog::load(&root.join("locales"), "fr"));
        let mut params = serde_json::Map::new();
        params.insert("title".to_string(), json!("Half-Life"));
        params.insert("seconds".to_string(), json!(180));

        let show = |catalog: Option<Arc<gamelib_i18n::Catalog>>| -> Vec<String> {
            let ui = Arc::new(RecordedUi::default());
            let engine = engine_on(&root, Platform::Linux, |e| e.with_ui(ui.clone()));
            let port = ShellSessionDialogs {
                engine: engine_lookup(&engine),
                catalog: Box::new(move || catalog.clone()),
            };
            on_session(async {
                port.show(
                    "206060",
                    DIDNT_START_KIND,
                    DIDNT_START_TITLE_KEY,
                    DIDNT_START_BODY_KEY,
                    &params,
                )
            });
            let events = ui.0.lock().unwrap().clone();
            events
        };
        assert_eq!(
            show(Some(french)),
            [
                "notify Jeu non demarre|Half-Life n'a pas demarre en 180 secondes.",
                "raise",
                "dialog MESSAGE Jeu non demarre|Half-Life n'a pas demarre en 180 secondes."
            ]
        );
        let english = show(None);
        assert_eq!(
            english[0],
            "notify Game didn't start|Half-Life did not start within 180 seconds, so GameLib stopped it. Check the launch log (Settings > Logs) and this game's known fixes."
        );
        assert_eq!(
            english.len(),
            3,
            "the notification, the raise and the dialog"
        );

        let before_engine = ShellSessionDialogs {
            engine: Box::new(|| None),
            catalog: Box::new(|| None),
        };
        before_engine.show("206060", "didnt-start", "k", "k", &params);
    }

    /// 96.2-10: the production play-session port records a long session as `auto` for an unset game (macOS only, the
    /// record's rule) and a short one not at all, and the raiser and the record do nothing before the launch context.
    #[test]
    fn the_production_play_sessions_record_a_long_session_and_the_ports_wait_for_the_launch_context(
    ) {
        use gamelib_launch::funnel::playtime::{CtxRunsForMe, RunsForMeIo};
        let home = FakeHome::new("steambridge-plays-");
        let root = home.root().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        let launch = launch_over_engine(
            &root,
            engine_on(&root, Platform::Mac, |e| e),
            Arc::new(Recorded::default()),
        );
        let plays = ShellPlaySessions {
            launch: Box::new({
                let launch = Arc::clone(&launch);
                move || Some(Arc::clone(&launch))
            }),
        };
        let games = || CtxRunsForMe::new(&launch).read_games().unwrap();
        plays.record("206060", 59_999);
        assert_eq!(games(), json!({}), "a short session records nothing");
        plays.record("206060", 90_000);
        assert_eq!(games(), json!({ "206060_steam": "auto" }));

        let raiser = ShellWindowRaiser {
            launch: Box::new({
                let launch = Arc::clone(&launch);
                move || Some(Arc::clone(&launch))
            }),
        };
        let target = RaiseTarget {
            context: "bridge:206060".to_string(),
            pids: Vec::new(),
            process_names: Vec::new(),
        };
        // No pid and no name: the raise ends at once, whatever the platform.
        raiser.raise("206060", &target);

        let waiting = ShellWindowRaiser {
            launch: Box::new(|| None),
        };
        waiting.raise("206060", &target);
        ShellPlaySessions {
            launch: Box::new(|| None),
        }
        .record("206060", 90_000);
    }

    /// 96.2-10: the production lister answers the engine's `ps` listing through the engine context's spawn seam, and a
    /// failure of both listings (or no engine context) is the fixed `listing-unavailable` word.
    #[test]
    fn the_production_lister_answers_the_engines_ps_listing_and_a_fixed_word_on_failure() {
        use gamelib_steambridge::session::ports::LISTING_UNAVAILABLE;
        let home = FakeHome::new("steambridge-lister-");
        let root = home.root().to_path_buf();
        let lister_over = |runner: ScriptedPs| -> ShellProcessLister {
            let engine = engine_on(&root, Platform::Linux, |e| e.with_proc(Arc::new(runner)));
            ShellProcessLister {
                engine: engine_lookup(&engine),
            }
        };
        let listing = "  41 /games/x.exe\n";
        assert_eq!(
            on_session(lister_over(ScriptedPs(Some(listing))).list()),
            Ok(listing.to_string())
        );
        assert_eq!(
            on_session(lister_over(ScriptedPs(None)).list()),
            Err(LISTING_UNAVAILABLE)
        );
        let none = ShellProcessLister {
            engine: Box::new(|| None),
        };
        assert_eq!(on_session(none.list()), Err(LISTING_UNAVAILABLE));
    }

    /// 96.3-06 (OD-B): the production game killer ends the stamped pid it is handed and no other.
    #[cfg(unix)]
    #[test]
    fn the_game_killer_ends_a_pid_with_its_own_stamp_and_never_one_whose_stamp_no_longer_matches() {
        use gamelib_proc::kill_tree::StampedPid;
        use gamelib_steambridge::session::ports::GameKiller;
        use std::os::unix::process::ExitStatusExt;

        let killer = ProcGameKiller {
            shutdown: Shutdown::new(),
            grace: Duration::from_millis(300),
        };
        let on_session = |future| {
            gamelib_steambridge::session::runtime::runtime()
                .expect("the session runtime builds")
                .block_on(future)
        };
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("a sleep to end");
        let pid = child.id();
        let stamp = gamelib_proc::probe::start_time(pid).expect("the child's start time");

        // A stamp that is not the process's own is a reused pid: nothing is signalled.
        let reused = StampedPid {
            pid,
            stamp: stamp + 1,
        };
        assert_eq!(on_session(killer.terminate(vec![reused])), 0);
        assert!(
            child.try_wait().expect("try_wait").is_none(),
            "the process is still running"
        );
        // pid 0 and 1 are never signalled, whatever the stamp.
        let refused = vec![
            StampedPid { pid: 0, stamp: 1 },
            StampedPid { pid: 1, stamp: 1 },
        ];
        assert_eq!(on_session(killer.terminate(refused)), 0);

        // Its own stamp: ended.
        let ours = StampedPid { pid, stamp };
        assert_eq!(on_session(killer.terminate(vec![ours])), 1);
        let status = child.wait().expect("wait");
        assert!(status.signal().is_some(), "ended by a signal: {status:?}");
        assert!(
            killer.shutdown.drain(Duration::ZERO).is_empty(),
            "the call holds no registrant once it answered"
        );
    }

    fn head_host_with_timer_log() -> (
        Arc<gamelib_steambridge::head::prod::HeadNoticeHost>,
        Arc<Mutex<Vec<String>>>,
    ) {
        use gamelib_steambridge::head::prod::{HeadNoticeHost, HostEffects};
        let log = Arc::new(Mutex::new(Vec::new()));
        let host = Arc::new(HeadNoticeHost::new(HostEffects {
            toast: Box::new(|_, _| {}),
            raise_main_window: Box::new(|| {}),
            raise_for_in_app_dialog: Box::new(|| {}),
            library_title: Box::new(|_| String::new()),
            next_notice_seq: Box::new(|| Ok(json!(1))),
            start_ack_timer: Arc::new(|_| {}),
        }));
        (host, log)
    }

    /// Tracks `id` on `host` with a settle that records `confirmed:<ms>` or `unconfirmed:<ms>` into `log`.
    fn track(
        host: &gamelib_steambridge::head::prod::HeadNoticeHost,
        id: &str,
        log: &Arc<Mutex<Vec<String>>>,
    ) {
        use gamelib_steambridge::head::ports::{AckResult, NoticeHost};
        let log = log.clone();
        host.track_ack(
            id,
            Box::new(move |r| {
                let word = match r {
                    AckResult::Confirmed { elapsed_ms } => format!("confirmed:{elapsed_ms}"),
                    AckResult::Unconfirmed { timeout_ms } => format!("unconfirmed:{timeout_ms}"),
                };
                log.lock().unwrap().push(word);
            }),
        );
    }

    #[test]
    fn steambridge_bridge_bottle_settings_decodes_strictly_and_waits_for_the_head() {
        let bad = Err("steambridge_bridge_bottle_settings:bad-args".to_string());
        for args in [
            vec![],
            vec![json!({})],
            vec![json!({"appId": "x"})],
            vec![json!({"appId": ""})],
            vec![json!({"appId": "12345678901"})],
            vec![json!({"appId": "219990", "extra": 1})],
            vec![json!({"appId": "219990"}), json!(1)],
        ] {
            assert_eq!(
                rpc_steambridge_bridge_bottle_settings(&args),
                bad,
                "{args:?}"
            );
        }
        // A well-formed ask before a head is installed in this test binary answers a word, never a value.
        if gamelib_steambridge::head::current().is_none() {
            assert_eq!(
                rpc_steambridge_bridge_bottle_settings(&[json!({"appId": "219990"})]),
                Err("steambridge:not-ready".to_string())
            );
        }
    }

    #[test]
    fn steambridge_dialog_displayed_decodes_strictly_and_answers_false_for_nothing_tracked() {
        let bad = Err("steambridge_dialog_displayed:bad-args".to_string());
        for args in [
            vec![],
            vec![json!("head:ack-1")],
            vec![json!({})],
            vec![json!({"ackId": 1})],
            vec![json!({"ackId": "head:ack-1", "extra": 1})],
            vec![json!({"ackId": "h".repeat(65)})],
            vec![json!({"ackId": "head:ack-1"}), json!(1)],
        ] {
            assert_eq!(rpc_steambridge_dialog_displayed(&args), bad, "{args:?}");
        }
        // A host not yet installed, or an id nobody issued, is `false`, never an error.
        assert_eq!(
            rpc_steambridge_dialog_displayed(&[json!({"ackId": "head:ack-404"})]),
            Ok(json!({"confirmed": false}))
        );
    }

    #[test]
    fn steambridge_dialog_displayed_confirms_a_tracked_head_ack_once() {
        let (host, log) = head_host_with_timer_log();
        let _ = set_head_notice_host(host.clone());
        // Another test may have installed its own host first; drive the one that is installed.
        let installed = HEAD_NOTICE_HOST.get().unwrap().clone();
        track(&installed, "head:ack-7001", &log);
        let args = [json!({"ackId": "head:ack-7001"})];
        assert_eq!(
            rpc_steambridge_dialog_displayed(&args),
            Ok(json!({"confirmed": true}))
        );
        assert_eq!(
            rpc_steambridge_dialog_displayed(&args),
            Ok(json!({"confirmed": false}))
        );
        let log = log.lock().unwrap();
        assert_eq!(log.len(), 1);
        assert!(log[0].starts_with("confirmed:"), "{log:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn head_ack_timer_expires_an_unconfirmed_ack_at_15_s() {
        let (host, log) = head_host_with_timer_log();
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        track(&host, "head:ack-1", &log);
        start_head_ack_timer_on(
            &tokio::runtime::Handle::current(),
            host.clone(),
            "head:ack-1".into(),
            &shutdown,
        );
        tokio::time::sleep(Duration::from_millis(14_999)).await;
        assert!(log.lock().unwrap().is_empty(), "not before 15 s");
        tokio::time::sleep(Duration::from_millis(2)).await;
        for _ in 0..4 {
            tokio::task::yield_now().await;
        }
        assert_eq!(*log.lock().unwrap(), vec!["unconfirmed:15000".to_string()]);
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "the name is released"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn head_ack_timer_leaves_a_confirmed_ack() {
        let (host, log) = head_host_with_timer_log();
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        track(&host, "head:ack-2", &log);
        start_head_ack_timer_on(
            &tokio::runtime::Handle::current(),
            host.clone(),
            "head:ack-2".into(),
            &shutdown,
        );
        tokio::time::sleep(Duration::from_millis(2_000)).await;
        assert!(host.confirm_now("head:ack-2"));
        tokio::time::sleep(Duration::from_millis(20_000)).await;
        let log = log.lock().unwrap();
        assert_eq!(log.len(), 1, "settled once: {log:?}");
        assert!(log[0].starts_with("confirmed:"));
    }

    #[tokio::test(start_paused = true)]
    async fn head_ack_timer_ends_on_quit_with_no_expire() {
        let (host, log) = head_host_with_timer_log();
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        track(&host, "head:ack-3", &log);
        start_head_ack_timer_on(
            &tokio::runtime::Handle::current(),
            host.clone(),
            "head:ack-3".into(),
            &shutdown,
        );
        tokio::time::sleep(Duration::from_millis(5_000)).await;
        shutdown.token().cancel();
        tokio::time::sleep(Duration::from_millis(20_000)).await;
        assert!(log.lock().unwrap().is_empty(), "no expire after the cancel");
        assert_eq!(host.pending(), 1, "the ack is left unsettled");
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "the registrant is released"
        );
        // A shutdown already begun starts no task.
        start_head_ack_timer_on(
            &tokio::runtime::Handle::current(),
            host.clone(),
            "head:ack-3".into(),
            &shutdown,
        );
        tokio::time::sleep(Duration::from_millis(20_000)).await;
        assert!(log.lock().unwrap().is_empty());
        assert!(shutdown.drain(Duration::ZERO).is_empty());
    }
}

/// 97.3-07: the head's shared port graph and its install at boot, over temp roots (no `AppHandle`).
#[cfg(test)]
mod head_install_tests {
    use super::session_tests::engine_on;
    use super::*;
    use gamelib_engine::ctx::Platform;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_steambridge::head::run::{bridge_play, HeadOptions, HeadOutcome};
    use gamelib_steambridge::session::runtime;
    use std::sync::Mutex as StdMutex;

    /// The session runtime is process-wide: the test that plays builds it, the purity test reads whether a build happened, so
    /// the two never overlap.
    static RUNTIME_USE: StdMutex<()> = StdMutex::new(());

    struct Silent;

    impl Frontend for Silent {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    struct EnglishCopies;

    impl gamelib_steambridge::maintenance::ports::Copies for EnglishCopies {
        fn t(&self, _: &str, default: &str, _: &serde_json::Map<String, Value>) -> String {
            default.to_string()
        }
        fn t_unescaped(
            &self,
            _: &str,
            default: &str,
            _: &serde_json::Map<String, Value>,
        ) -> String {
            default.to_string()
        }
    }

    fn shell() -> HeadShell {
        HeadShell {
            frontend: Arc::new(Silent),
            toast: Box::new(|_, _| {}),
            raise: Arc::new(|| {}),
            copies: Arc::new(EnglishCopies),
            built_dir: PathBuf::from("/gamelib-head-test/built"),
        }
    }

    fn parts_over(root: &Path) -> BridgeHeadParts {
        let home = root.join("home");
        let engine = engine_on(root, Platform::Linux, |ctx| ctx);
        let known_fix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "0.0.0",
        ));
        bridge_head_parts_over(
            shell(),
            engine,
            known_fix,
            bridge_ctx(
                &home,
                root.join("built/steam_api.dll"),
                root.join("built/steam_api64.dll"),
            ),
            &home,
            root,
        )
    }

    fn session_over(parts: &BridgeHeadParts, root: &Path) -> Arc<SessionCtx> {
        Arc::new(
            session_ctx_over(
                Arc::new(Silent),
                &root.join("home"),
                parts.reactions.clone(),
            )
            .with_app_folder(root.to_path_buf()),
        )
    }

    fn address<T: ?Sized>(arc: &Arc<T>) -> *const () {
        Arc::as_ptr(arc).cast()
    }

    fn files_under(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    found.push(path);
                }
            }
        }
        found
    }

    #[test]
    fn install_steambridge_installs_the_bridge_head() {
        let _serial = RUNTIME_USE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = gamelib_testutil::FakeHome::new("steambridge-head-");
        let parts = parts_over(dir.root());
        let session = session_over(&parts, dir.root());
        assert!(gamelib_steambridge::head::current().is_none());
        assert!(install_bridge_head(parts, Arc::clone(&session), dir.root()));
        assert!(gamelib_steambridge::head::current().is_some());
        // A second install answers "was already installed" and replaces nothing.
        let first = gamelib_steambridge::head::current().expect("the installed head");
        let again = parts_over(dir.root());
        assert!(!install_bridge_head(again, session, dir.root()));
        let still = gamelib_steambridge::head::current().expect("the installed head");
        assert!(Arc::ptr_eq(&first, &still));
        // A Play from a plain thread for an app with no install reaches the head and ends without a launch.
        let outcome = std::thread::spawn(|| bridge_play("206060", HeadOptions::default()))
            .join()
            .expect("the play thread");
        assert_eq!(outcome, Ok(HeadOutcome::NotStarted));
        assert!(first.in_flight.is_empty());
    }

    #[test]
    fn install_bridge_head_is_pure_at_boot() {
        let _serial = RUNTIME_USE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = gamelib_testutil::FakeHome::new("steambridge-head-");
        let built_before = runtime::is_built();
        let parts = parts_over(dir.root());
        let session = session_over(&parts, dir.root());
        // The reactions are the lazy ones: the graph above built no runtime, read no file and started no task.
        assert_eq!(
            runtime::is_built(),
            built_before,
            "the build made a runtime"
        );
        assert!(
            files_under(dir.root()).is_empty(),
            "the build wrote a file: {:?}",
            files_under(dir.root())
        );
        drop((parts, session));
    }

    #[test]
    fn bridge_head_parts_share_one_notice_ports_and_one_overlay_seam() {
        let dir = gamelib_testutil::FakeHome::new("steambridge-head-");
        let parts = parts_over(dir.root());
        let session = session_over(&parts, dir.root());
        let installed = install_bridge_head_for_ctx(&parts, &session, dir.root());
        // The head's notices and overlay are the parts' own `Arc`s; the DRM seam and the reactions were built from those
        // same `Arc`s by `bridge_head_parts_over` (one construction site each).
        assert_eq!(address(&installed.notices), address(&parts.notices));
        assert_eq!(address(&installed.overlay), address(&parts.overlay));
        assert_eq!(address(&installed.drm), address(&parts.drm));
        assert_eq!(address(&installed.runners), address(&parts.runners));
        assert_eq!(
            address(&session.reaction_effects),
            address(&parts.reactions),
            "the session runs the parts' reactions"
        );
    }

    /// The head context `install_bridge_head` would install over `parts`, without touching the process-wide slot.
    fn install_bridge_head_for_ctx(
        parts: &BridgeHeadParts,
        session: &Arc<SessionCtx>,
        user_data: &Path,
    ) -> Arc<gamelib_steambridge::head::run::HeadCtx> {
        head_ctx_over(
            BridgeHeadParts {
                notices: parts.notices.clone(),
                overlay: parts.overlay.clone(),
                drm: parts.drm.clone(),
                runners: parts.runners.clone(),
                settings: parts.settings.clone(),
                engine_ports: parts.engine_ports.clone(),
                known_fix_ports: parts.known_fix_ports.clone(),
                reactions: parts.reactions.clone(),
                bridge: parts.bridge.clone(),
                known_fix: parts.known_fix.clone(),
                app_folder: parts.app_folder.clone(),
            },
            Arc::clone(session),
            user_data,
        )
    }

    #[test]
    fn dialog_displayed_reaches_the_installed_host() {
        let dir = gamelib_testutil::FakeHome::new("steambridge-head-");
        let _parts = parts_over(dir.root());
        assert!(HEAD_NOTICE_HOST.get().is_some(), "the parts set the host");
        assert_eq!(
            rpc_steambridge_dialog_displayed(&[json!({"ackId": "head:ack-unknown-97307"})]),
            Ok(json!({"confirmed": false}))
        );
    }
}
