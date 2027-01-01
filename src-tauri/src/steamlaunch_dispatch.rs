//! The Steam launch, Mac Steam adoption and route ops (Phase 90.2, 90.2-20): the shell's half of
//! `gamelib-steamlaunch`. [`install_steamlaunch`] builds the crate's one context and its per-boot hosts over
//! the production ports at boot; each `steamlaunch_*` `rustInvoke` arm decodes its generated Args and runs
//! the crate's op through the one op registry.
//!
//! The shell's own ports (the crate defines the trait, this module answers it): the frontend frame, the
//! vetted `steam://` opener, the OS notification, the Steam window raise, the online monitor, the engine's
//! ops, the bottle monitors and the authenticated-session lease. Two are stated limits, not stubs that pass:
//!
//! - **The bottle monitors** ([`SessionBottleMonitors`]) answer an app's phase from the Rust session registry
//!   (96.2-10, the 96.1 carry-forward e; bottled sessions since 96.3-02): `starting` while the session's game is being
//!   started and `running` once it is, `None` before its monitor starts and for any app the registry does not hold.
//!   A bottled-Steam session is a registry record like a bridged one, so a second Play of a bottled game that is
//!   starting or running reaches the route's `BottleMonitorLive` guard and dispatches nothing (96.3-03, Pitfall 6).
//!   The TS router (90.2-24) checks its own monitor phase before it asks (carry-forward).
//! - **The app-runtime bus** ([`LaunchFrontend::bus`]) is dropped: no listener of the bus's
//!   `gameStatusUpdate` exists in the sidecar, and the frame half reaches the renderer.
//!
//! Lifetime (D-19): the op registry tracks every op on the app's shutdown and runs it against the current
//! sidecar session ([`gamelib_steamlaunch::ctx`]). [`steamlaunch_exit_drain`] closes the registry and joins what is left inside the
//! drain bound `handle_exit` hands it.
//!
//! Secret hygiene (T-28-04): nothing here logs an argument, a path or a token; errors are fixed codes.

use super::*;
use crate::inprocess_args::SteamlaunchUninstallArgs;
use gamelib_app::steam_actions::{self, Shaped, SteamActionsPort};
use gamelib_core::shutdown::global;
use gamelib_steambridge::bottled::provision::{
    provision, ProvisionAnswer, ProvisionArgs, UNKNOWN_BIN,
};
use gamelib_steambridge::ops::{
    NOT_READY as BRIDGE_NOT_READY, SHUTTING_DOWN as BRIDGE_SHUTTING_DOWN,
};
use gamelib_steaminstall::bridge_contents::{scan_bridge_bottle, BottleContents};
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steamlaunch::ctx::{Installed, Production, ShellContexts, ShellPorts, ShellReaders};
use gamelib_steamlaunch::ops::OpRegistry;
use gamelib_steamlaunch::ports::{
    EngineOps, Frontend as LaunchFrontendPort, LaunchCtx, LaunchPaths, NetworkState, Notifier,
    Opener as LaunchOpenerPort, SteamWindow, NOT_READY,
};
use gamelib_steamlaunch::route::{AuthLease, BottleMonitors, LeaseRelease};
use gamelib_steamlaunch::uninstall_route::{
    native_rule, NativeCopyEnd, NativeRule, RemovalFacts, SteamInstall,
};
use serde_json::{json, Map};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The Steam account document, which holds the Steam bottle's row.
const STEAM_CONFIG_ROW: &str = "steam_store/config";
/// The Steam metadata cache the enricher writes (`store_cache/steam_metadata.json`).
const STEAM_METADATA_ROW: &str = "store_cache/steam_metadata";
/// The refusal a lease answers while the Steam services are not installed (`CLIENT_NOT_READY`).
const LEASE_NOT_READY: &str = "client-not-ready";

/// The `platform` an op branches on: the TS `process.platform`.
const fn launch_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else {
        "linux"
    }
}

/// The `arch` an op reads: the TS `process.arch`.
fn launch_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        std::env::consts::ARCH
    }
}

// ---------------------------------------------------------------------------------------------
// The shell's ports
// ---------------------------------------------------------------------------------------------

/// A frontend payload as the emitter's argument list: an array is the rest arguments, anything else one.
fn launch_frontend_args(payload: Value) -> Vec<Value> {
    match payload {
        Value::Array(items) => items,
        other => vec![other],
    }
}

/// The renderer frame. The app-runtime bus event is dropped (module doc).
struct LaunchFrontend {
    emitter: TauriFrontendEmitter,
}

impl LaunchFrontendPort for LaunchFrontend {
    fn emit(&self, channel: &str, payload: Value) {
        gamelib_core::emitter::FrontendEmitter::emit(
            &self.emitter,
            channel,
            launch_frontend_args(payload),
        );
    }

    fn bus(&self, _event: &str, _payload: Value) {}

    /// The renderer cannot raise its own window (the `main` capability grants no `set-focus`), so the
    /// launch crate asks the shell, through the raise the bridge-notice dialogs use (90.5-17, D-12).
    fn raise_main_window(&self) {
        if let Err(e) = crate::app_lifecycle::rpc_main_window_raise(&self.emitter.0) {
            shell_eprintln!("[shell] steamlaunch: raising the main window failed: {e}");
        }
    }
}

/// Opens a `steam://` URL through the vetted opener (`open_external`'s scheme allowlist). The opener's own
/// error text is not carried: it can name the URL.
struct LaunchOpener {
    app: AppHandle,
}

impl LaunchOpenerPort for LaunchOpener {
    fn open(&self, url: &str) -> Result<(), String> {
        open_external(url.to_string(), self.app.clone())
            .map_err(|_| "steamlaunch:open-failed".to_string())
    }
}

/// The OS notification, through the one delivery path (`show_notification`).
struct LaunchNotifier {
    app: AppHandle,
}

impl Notifier for LaunchNotifier {
    fn show(&self, title: &str, body: &str) -> Result<Value, String> {
        show_notification(&self.app, Some(title), Some(body)).map(Value::String)
    }
}

/// `steam_window_raise` (Open Steam).
struct LaunchSteamWindow;

impl SteamWindow for LaunchSteamWindow {
    fn raise(&self) -> Result<Value, String> {
        rpc_steam_window_raise(&[])
    }
}

/// The online monitor's last answer, as the engine holds it. Offline only once the monitor said so.
struct LaunchNetwork;

impl NetworkState for LaunchNetwork {
    fn offline(&self) -> bool {
        engine_dispatch::engine_ctx().is_some_and(|engine| !engine.is_online())
    }
}

/// The engine's ops (`engine_cx_resolve_bin_dir`, the CrossOver preflight) over the installed engine
/// context. The crate's ops run on the dispatcher's worker thread, so `dispatch_sync` drives them.
struct LaunchEngine;

impl EngineOps for LaunchEngine {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let engine = engine_dispatch::engine_ctx().ok_or_else(|| format!("{op}:not-ready"))?;
        gamelib_engine::dispatch_sync(op, &[args], engine)
    }
}

/// Where [`SessionBottleMonitors`] finds the session context at every question.
type SessionLookup =
    Box<dyn Fn() -> Option<Arc<gamelib_steambridge::session::SessionCtx>> + Send + Sync>;

/// The sessions' monitors, answered from the Rust session registry (96.2-10, the 96.1 carry-forward e): an app with a
/// live session whose monitor has started answers its phase (`starting`, `running`), bridged or bottled alike (a bottled
/// session answers from the same registry since 96.3-02); one still launching, one the registry does not hold and a
/// question before the session context is installed all answer none. It first waits, at most 5 s, for the boot's look for games a
/// crashed GameLib left open (`session::adopt`), so ask it from a thread that may block; after that it is a lookup and a lock.
struct SessionBottleMonitors {
    session: SessionLookup,
}

impl SessionBottleMonitors {
    /// The production monitors: the session context the boot installed.
    fn production() -> SessionBottleMonitors {
        SessionBottleMonitors {
            session: Box::new(|| {
                gamelib_steambridge::session::adopt::wait_for_boot_scan();
                gamelib_steambridge::session::current()
            }),
        }
    }
}

impl BottleMonitors for SessionBottleMonitors {
    fn phase(&self, app_id: &str) -> Option<String> {
        (self.session)()?
            .registry
            .monitor_phase(app_id)
            .map(str::to_string)
    }
}

/// `steamUser.acquireAuthenticated`: a lease from the installed Steam services' session policy, released
/// through it. The refusal is the policy's own word.
struct ServicesAuthLease;

impl AuthLease for ServicesAuthLease {
    fn acquire(&self, reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
        use gamelib_steamsvc::session::AcquireReply;
        let svc =
            gamelib_steamsvc::services::current().ok_or_else(|| LEASE_NOT_READY.to_string())?;
        let reason = reason.to_string();
        let policy = svc.clone();
        let reply = gamelib_steamcm::asyncapi::call_blocking(async move {
            policy.policy.acquire(&reason).await
        });
        match reply {
            Ok(AcquireReply::Granted(grant)) => {
                let lease_id = grant.lease_id;
                Ok(Box::new(move || {
                    if gamelib_steamcm::asyncapi::call_blocking(async move {
                        svc.policy.release(lease_id).await
                    })
                    .is_err()
                    {
                        shell_log("Steam launch: the lease release did not complete");
                    }
                }))
            }
            Ok(AcquireReply::Refused(refusal)) => Err(refusal.as_str().to_string()),
            Err(_) => {
                shell_log("Steam launch: the session acquire did not complete");
                Err(LEASE_NOT_READY.to_string())
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------------------------

/// The op registry, one per process, its ops holding registrants on the app's shutdown.
fn registry() -> &'static OpRegistry {
    static REGISTRY: OnceLock<OpRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| OpRegistry::new(global().clone()))
}

/// The `steam_store/config` document as one object, `None` when it cannot be opened.
fn steam_config(user_data: &Path) -> Option<Value> {
    let store = open_steam_store(user_data, STEAM_CONFIG_ROW)?;
    Some(Value::Object(
        store
            .snapshot()
            .into_iter()
            .map(|(key, value)| (key, value.to_value()))
            .collect(),
    ))
}

/// The Steam bottle's stored `wineCrossoverBottle`, raw (the TS `stored_name`).
fn stored_steam_bottle(user_data: &Path) -> Option<String> {
    open_steam_store(user_data, STEAM_CONFIG_ROW)?
        .get("wineCrossoverBottle")?
        .as_str()
        .map(str::to_string)
}

/// The built 64-bit bridge shim (`builtBridgeShim64Path`: `<public>/bin/<arch>/darwin/steam_api64.dll`).
fn built_bridge_shim64(app: &AppHandle) -> PathBuf {
    let (app_root, asset_dir) = app_root_and_asset_dir(app);
    app_root
        .join(asset_dir)
        .join("bin")
        .join(launch_arch())
        .join("darwin")
        .join("steam_api64.dll")
}

/// Boot (D-19): builds the one launch context and every per-boot host over the production ports, and
/// installs them. Bounded: it opens the Steam metadata store and nothing else; no process starts and
/// nothing waits. Call once, after `install_steaminstall` (it reads the install path's settings and
/// catalog) and after the launch funnel, the known-fix and info contexts. `false` when one of those is
/// missing (every `steamlaunch_*` channel then answers `steamlaunch:not-ready`) or it was already
/// installed.
pub(crate) fn install_steamlaunch(app: &AppHandle, user_data: &Path) -> bool {
    let missing = |what: &str| {
        shell_eprintln!("[shell] steamlaunch not installed: no {what}");
        false
    };
    let Some(home) = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|h| !h.is_empty())
    else {
        return missing("home directory");
    };
    let Some(funnel) = launch_dispatch::launch_ctx() else {
        return missing("launch funnel");
    };
    let Some(known_fix) = knownfix_dispatch::knownfix_ctx() else {
        return missing("known-fix context");
    };
    let Some(info) = info_dispatch::info_ctx() else {
        return missing("info context");
    };
    let Some(metadata) = open_steam_store(user_data, STEAM_METADATA_ROW) else {
        return missing("Steam metadata store");
    };
    let known_fix = (**known_fix).clone();
    let paths = LaunchPaths {
        home: PathBuf::from(home),
        // `user_data` is both the user-data directory and the app folder (store_boot).
        app_folder: user_data.to_path_buf(),
        user_data: user_data.to_path_buf(),
        fixes: known_fix.paths.fixes.clone(),
        bundled_fixes: known_fix.paths.bundled.clone().unwrap_or_default(),
        local_fixes: known_fix.paths.local.clone(),
        built_bridge_shim64: built_bridge_shim64(app),
    };
    let config_dir = user_data.to_path_buf();
    let bottle_dir = user_data.to_path_buf();
    let mut installed = gamelib_steamlaunch::ctx::production(Production {
        ports: ShellPorts {
            frontend: Arc::new(LaunchFrontend {
                emitter: TauriFrontendEmitter(app.clone()),
            }),
            opener: Arc::new(LaunchOpener { app: app.clone() }),
            notifier: Arc::new(LaunchNotifier { app: app.clone() }),
            steam_window: Arc::new(LaunchSteamWindow),
            network: Arc::new(LaunchNetwork),
            engine: Arc::new(LaunchEngine),
            monitors: Arc::new(SessionBottleMonitors::production()),
            lease: Arc::new(ServicesAuthLease),
        },
        contexts: ShellContexts {
            funnel: Arc::clone(funnel),
            info: Arc::clone(info),
            known_fix,
            scripts: steam_scripts(),
            store_host: Arc::clone(store_boot::host()),
            metadata,
        },
        readers: ShellReaders {
            install_settings: Box::new(|| op_settings().unwrap_or_default()),
            default_steam_path: Box::new(|| op_settings().map(|s| s.default_steam_path)),
            steam_bottle_name: Arc::new(move || stored_steam_bottle(&bottle_dir)),
            steam_config: Box::new(move || steam_config(&config_dir)),
            // The env the TS game inherited: the sidecar's, which is the shell's own plus GameLib's
            // `GAMELIB_*` sidecar handshake variables (none of them a game's concern). Read per launch.
            // Cleaned of an AppImage's variables (`gamelib_core::child_env`) BEFORE the game's own settings are
            // merged on top, so a user's own `GDK_BACKEND` is not mistaken for the image's.
            game_env: Box::new(gamelib_core::child_env::vars),
            system_root: std::env::var("SystemRoot").ok().filter(|s| !s.is_empty()),
        },
        paths,
        catalog: op_catalog().unwrap_or_default(),
        platform: launch_platform(),
        arch: launch_arch(),
        // The shell's own pid. The sidecar runs from the app bundle, never from a game folder, so a
        // folder scan cannot match it.
        self_pids: vec![std::process::id()],
        app_shutdown: global().clone(),
    });
    // Each op reads the catalog in the profile's language now, as the install ops do.
    let bind = Arc::clone(&installed.bind);
    installed.bind = Arc::new(move |base, session| {
        let mut ctx = bind(base, session);
        if let Some(catalog) = op_catalog() {
            ctx.catalog = catalog;
        }
        ctx
    });
    let done = gamelib_steamlaunch::ctx::install(Arc::new(installed));
    shell_eprintln!(
        "[shell] steamlaunch: {}",
        if done {
            "context installed"
        } else {
            "context was already installed"
        }
    );
    done
}

/// The before and after scripts of a Steam game GameLib starts itself (quick 261229-txd): the one instance the direct
/// launch and the bridge session share. Reads nothing until a script runs.
pub(crate) fn steam_scripts() -> Arc<dyn gamelib_steambridge::session::ports::GameScripts> {
    the_steam_scripts()
}

fn the_steam_scripts() -> Arc<gamelib_steamlaunch::scripts::SteamScripts> {
    use gamelib_steamlaunch::ports::LaunchOwner;
    use gamelib_steamlaunch::scripts::{ScriptReaders, SteamScripts};
    static SCRIPTS: std::sync::OnceLock<Arc<SteamScripts>> = std::sync::OnceLock::new();
    SCRIPTS
        .get_or_init(|| {
            Arc::new(SteamScripts::new(ScriptReaders {
                funnel: Box::new(|| crate::launch_dispatch::launch_ctx().cloned()),
                host: Box::new(|| {
                    serde_json::from_value(crate::launch_dispatch::runner_host())
                        .unwrap_or_default()
                }),
                game_info: Box::new(|app_id| {
                    gamelib_steamlaunch::prod::SteamlibOwner.entry(app_id)
                }),
                quitting: Box::new(|| {
                    global().token().is_cancelled() || crate::downloads_dispatch::is_quitting()
                }),
            }))
        })
        .clone()
}

/// What the registry calls the run that waits for the games of [`settle_left_over_scripts`].
const LEFT_OVER_OP: &str = "steamlaunch_owed_scripts";

/// Runs the after scripts that an earlier start of GameLib left owed, each once its game is gone. What is owed is read here, on
/// the setup thread and before a game can be launched (one small directory listing). The wait is a thread of its own, tracked as
/// an op is, so an exit ends it at once; there is none when nothing is owed.
pub(crate) fn settle_left_over_scripts() {
    use gamelib_steamlaunch::scripts::{game_is_gone, settle_left_over};
    let Some(installed) = gamelib_steamlaunch::ctx::current() else {
        return;
    };
    let scripts = the_steam_scripts();
    let left = scripts.left_over();
    if left.is_empty() {
        return;
    }
    shell_log(&format!(
        "steamlaunch boot: {} after script(s) owed from an earlier run",
        left.len()
    ));
    let spawned = std::thread::Builder::new()
        .name("steamlaunch-owed".into())
        .spawn(move || {
            let Ok(tracked) = registry().begin(LEFT_OVER_OP) else {
                return;
            };
            let ctx = installed.bind(tracked.session());
            settle_left_over(&scripts, left, ctx.clock.as_ref(), &|one| {
                game_is_gone(&ctx, &installed.hosts.stop, one)
            });
        });
    if spawned.is_err() {
        shell_log("steamlaunch boot: the owed after scripts wait for the next start");
    }
}

/// What the registry calls the looks at a game's play time after it ended.
const PLAY_TIME_OP: &str = "steamlaunch_play_time";

/// The Steam games shown as playing and their ends, by the frames to the renderer.
static ENDS: std::sync::LazyLock<gamelib_steamlaunch::play_time::GameEnds> =
    std::sync::LazyLock::new(Default::default);

/// Whether the renderer shows the Steam game `app_id` as playing.
pub(crate) fn is_shown_playing(app_id: &str) -> bool {
    ENDS.is_playing(app_id)
}

/// Hears every frame to the renderer. When it says that a Steam game ended, its play time is read again from the Steam client's
/// own file and shown (`play_time`). The looks are a thread of their own, tracked as an op is, so an exit ends them at once.
pub(crate) fn note_game_status(channel: &str, args: &[Value]) {
    use gamelib_steamlaunch::play_time::{local_config, read_after_end};
    let Some(end) = ENDS.note(channel, args) else {
        return;
    };
    let Some(installed) = gamelib_steamlaunch::ctx::current() else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("steamlaunch-playtime".into())
        .spawn(move || {
            let Ok(tracked) = registry().begin(PLAY_TIME_OP) else {
                return;
            };
            let ctx = installed.bind(tracked.session());
            let own_id = gamelib_steamlaunch::prod::persisted_steam_id64();
            let Some(file) = local_config(&ctx, own_id) else {
                return;
            };
            read_after_end(
                ctx.clock.as_ref(),
                &file,
                end.app_id,
                &|| ENDS.is_latest(end),
                &|time| {
                    if let Some(owner) = gamelib_steamlib::dispatch::facade::current() {
                        owner.play_time_set(
                            &end.app_id.to_string(),
                            time.playtime_minutes,
                            time.last_played,
                        );
                    }
                },
            );
        });
    if spawned.is_err() {
        shell_log("steamlaunch: the play time after a game's end is not read");
    }
}

/// The one bounded boot pass (D-19, D-12): re-watches the stored pending adoptions on a thread of its own,
/// so boot never waits on it. The pass never waits on Steam, holds a registrant while it runs and logs a
/// count only. A no-op before [`install_steamlaunch`].
pub(crate) fn start_steamlaunch_boot_pass() {
    let Some(installed) = gamelib_steamlaunch::ctx::current() else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("steamlaunch-boot".into())
        .spawn(
            move || match gamelib_steamlaunch::ops::boot(&installed, registry()) {
                Ok(n) => shell_log(&format!("steamlaunch boot: {n} pending adoptions watched")),
                Err(_) => shell_log("steamlaunch boot: skipped (shutting down)"),
            },
        );
    if spawned.is_err() {
        shell_log("steamlaunch boot: the boot pass did not start");
    }
}

/// The steampoll adoption watch's event (`{appId, adopted, signedIn, steamRunning}`), handled in process over the boot's
/// one `AdoptionHost` (`adoption::on_adoption_state`). The steamlib owner's sink queues it as its adoption frame
/// (`gamelib_steamlib::sink::ADOPTION_STATE_FRAME`), and the shell's owner host hands it here instead of to the
/// sidecar (90.2-25 retired the TS `steamAdoptionState` listener in the same change, so every reading is handled
/// exactly once).
pub(crate) fn on_steamlaunch_adoption_event(payload: &Value) {
    let Some(installed) = gamelib_steamlaunch::ctx::current() else {
        return;
    };
    if gamelib_steamlaunch::ops::adoption_event(&installed, registry(), payload).is_err() {
        shell_log("steamlaunch adoption event: skipped (shutting down)");
    }
}

// ---------------------------------------------------------------------------------------------
// Sidecar EOF and exit (D-19)
// ---------------------------------------------------------------------------------------------

/// Exit: closes the registry, cancels the session and joins the ops, watches and adoption waits inside
/// `bound`. `true` when something was still running at the bound, so the drain holds itself open and the
/// deadline line names it.
pub(crate) fn steamlaunch_exit_drain(bound: Duration) -> bool {
    !registry().exit_drain(bound).is_empty()
}

// ---------------------------------------------------------------------------------------------
// The handlers
// ---------------------------------------------------------------------------------------------

/// Runs `channel`'s crate op over `installed` through `registry`. Logs the channel and one outcome word.
fn run_launch_op(
    channel: &str,
    installed: Option<&Installed>,
    registry: &OpRegistry,
    args: &[Value],
) -> Result<Value, String> {
    let out = gamelib_steamlaunch::ops::dispatch(channel, installed, registry, args);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
}

/// Runs `channel`'s crate op over the installed context and the process's registry.
fn run_installed(channel: &str, args: &[Value]) -> Result<Value, String> {
    let installed = gamelib_steamlaunch::ctx::current();
    run_launch_op(channel, installed.as_deref(), registry(), args)
}

/// Runs `work` over the installed launch path for a caller in this process (the download manager's Steam
/// adapter), on a thread of its own. It is tracked as a `steamlaunch_*` op is, so the exit
/// reaches it, and `app_id` is held to the ops' own rule before it can reach a path.
pub(crate) async fn run_in_process<T, F>(
    op: &'static str,
    app_id: String,
    work: F,
) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&LaunchCtx, &Installed, &str) -> T + Send + 'static,
{
    if !gamelib_steamlaunch::ops::valid_app_id(&app_id) {
        return Err(format!("{op}:bad-args"));
    }
    native_router::on_plain_thread(op, move || {
        let installed = gamelib_steamlaunch::ctx::current().ok_or_else(|| NOT_READY.to_string())?;
        let tracked = registry().begin(op)?;
        let ctx = installed.bind(tracked.session());
        let out = work(&ctx, &installed, &app_id);
        drop(tracked);
        Ok(out)
    })
    .await?
}

/// The Steam poll roots of `app_id` for the uninstall body's observe step, whose caller is already on a plain thread.
/// `None` for an id the ops refuse, before the launch path is installed, once exit has begun, or with no Steam root set.
pub(crate) fn poll_roots_in_process(app_id: &str) -> Option<Value> {
    if !gamelib_steamlaunch::ops::valid_app_id(app_id) {
        return None;
    }
    let installed = gamelib_steamlaunch::ctx::current()?;
    let tracked = registry().begin("uninstall-poll-roots").ok()?;
    let ctx = installed.bind(tracked.session());
    gamelib_steamlaunch::route::poll_roots(&ctx, &installed.hosts.route, app_id)
}

/// Whether the running Steam has yet to load the install GameLib made of `app_id`, for Verify, whose caller is already
/// on a plain thread. `None` when nothing is pending, and when it cannot be told: Verify then asks Steam as before.
pub(crate) fn pending_decision_in_process(
    app_id: &str,
) -> Option<gamelib_steamlaunch::adoption::PlayDecision> {
    if !gamelib_steamlaunch::ops::valid_app_id(app_id) {
        return None;
    }
    let installed = gamelib_steamlaunch::ctx::current()?;
    let tracked = registry().begin("verify-adoption").ok()?;
    let ctx = installed.bind(tracked.session());
    gamelib_steamlaunch::adoption::pending_decision(&ctx, &installed.hosts.adoption, app_id)
}

/// Every Steam install of `app_id` for the removal of all of them, whose caller is already on a plain thread. The
/// same list as `getSteamInstallCopies`; `None` when it cannot be read.
pub(crate) fn steam_installs_in_process(app_id: &str) -> Option<Vec<SteamInstall>> {
    if !gamelib_steamlaunch::ops::valid_app_id(app_id) {
        return None;
    }
    let installed = gamelib_steamlaunch::ctx::current()?;
    let tracked = registry().begin("remove-all-installs").ok()?;
    let ctx = installed.bind(tracked.session());
    gamelib_steamlaunch::uninstall_route::steam_installs(&ctx, &installed.hosts.install, app_id)
}

/// The native leg of the removal of all installs, on a plain thread. Anything that stops it before the call is
/// refused, never a removal.
pub(crate) fn uninstall_native_copy_in_process(
    app_id: &str,
    facts: &RemovalFacts,
    expected_path: &str,
) -> NativeCopyEnd {
    if !gamelib_steamlaunch::ops::valid_app_id(app_id) {
        return NativeCopyEnd::Refused;
    }
    let Some(installed) = gamelib_steamlaunch::ctx::current() else {
        return NativeCopyEnd::Refused;
    };
    let Ok(tracked) = registry().begin("uninstall-native-copy") else {
        return NativeCopyEnd::Refused;
    };
    let ctx = installed.bind(tracked.session());
    gamelib_steamlaunch::uninstall_route::uninstall_native_copy(
        &ctx,
        &installed.hosts.install,
        app_id,
        facts,
        expected_path,
    )
}

/// `steamlaunch_play`: one Play of a Steam game (the whole `dispatchSteamLaunch`); the flight is Rust's own. A bridged
/// game's update check runs first ([`downloads_launch_gate`]), and a Play it stops answers not launched.
pub(crate) fn rpc_steamlaunch_play(args: &[Value]) -> Result<Value, String> {
    SteamlaunchPlayArgs::from_args(args)?;
    downloads_launch_gate::play_behind_gate(
        args,
        |app_id| downloads_launch_gate::gate_bridge_launch(registry(), app_id),
        || run_installed("steamlaunch_play", args),
    )
}

/// `steamlaunch_uninstall`: the uninstall route over the removal facts the router gathered.
pub(crate) fn rpc_steamlaunch_uninstall(args: &[Value]) -> Result<Value, String> {
    SteamlaunchUninstallArgs::from_args(args)?;
    run_installed("steamlaunch_uninstall", args)
}

/// `steamlaunch_enrich`: `fetchMetadataIfNeeded` for one game.
pub(crate) fn rpc_steamlaunch_enrich(args: &[Value]) -> Result<Value, String> {
    SteamlaunchEnrichArgs::from_args(args)?;
    run_installed("steamlaunch_enrich", args)
}

// ---------------------------------------------------------------------------------------------
// The renderer's native invokes (90.2-22, D-06): the `steamlaunch` slice
// ---------------------------------------------------------------------------------------------

/// A refused renderer argument: the zod path and code the sidecar's tuple answered, never the value.
type ArgRejection = (&'static str, &'static str);

/// `z.string().regex(/^\d{1,10}$/)` (`steamAppIdArg`) at `path`.
fn digit_app_id(value: &Value, path: &'static str) -> Result<String, ArgRejection> {
    match value {
        Value::String(text) if gamelib_steamlaunch::adoption::is_steam_app_id_arg(text) => {
            Ok(text.clone())
        }
        Value::String(_) => Err((path, "invalid_format")),
        _ => Err((path, "invalid_type")),
    }
}

/// The adoption channels' tuple, `[steamAppIdArg()]`: exactly one digit-string appId.
fn decode_adoption_app_id(args: &[Value]) -> Result<String, ArgRejection> {
    match args {
        [] => Err(("(args)", "too_small")),
        [app_id] => digit_app_id(app_id, "0"),
        _ => Err(("(args)", "too_big")),
    }
}

/// Runs one native read over `installed` (`None` before the boot: [`NOT_READY`]), tracked by `registry` like
/// an op (it holds the app's registrant for as long as it runs) and bound to its session.
fn run_native_core<F>(
    channel: &'static str,
    installed: Option<&Installed>,
    registry: &OpRegistry,
    read: F,
) -> Result<Value, String>
where
    F: FnOnce(&LaunchCtx, &Installed) -> Value,
{
    let installed = installed.ok_or_else(|| NOT_READY.to_string())?;
    let tracked = registry.begin(channel)?;
    let ctx = installed.bind(tracked.session());
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(&ctx, installed)))
        .map_err(|_| format!("{channel}:panic"));
    drop(tracked);
    out
}

/// Runs one native read on a plain thread (the crate blocks on its ports, and `ProcSpawner` and
/// `FunnelFlights::wait` refuse inside a tokio runtime context, which every blocking-pool worker carries:
/// `steamlaunch:nested-runtime`) over the installed launch path and the process's registry. There is no
/// sidecar fallback (D-06). Logs the channel and one outcome word.
async fn run_native<F>(channel: &'static str, read: F) -> Result<Value, String>
where
    F: FnOnce(&LaunchCtx, &Installed) -> Value + Send + 'static,
{
    let out = crate::native_router::on_plain_thread("steamlaunch-native", move || {
        let installed = gamelib_steamlaunch::ctx::current();
        run_native_core(channel, installed.as_deref(), registry(), read)
    })
    .await
    .and_then(|answer| answer);
    shell_eprintln!(
        "[shell] {channel}: {}",
        if out.is_ok() { "answered" } else { "refused" }
    );
    out
}

/// The TS handler's fail-closed catch: any failure (not ready, shutting down, a panic) answers `closed`.
fn or_closed(out: Result<Value, String>, closed: Value) -> Value {
    out.unwrap_or(closed)
}

// ---------------------------------------------------------------------------------------------
// The game page's Steam actions (98.2-04): `gamelib_app::steam_actions` over the crate ops
// ---------------------------------------------------------------------------------------------

/// The three crate calls, made in this process the way their retired `rustInvoke` arms made them: the launch ops through
/// [`run_installed`] (tracked by the registry, the appId held to a u32) and the kick through the bridge's dispatch.
/// Each blocks, so it runs on a plain thread.
struct CrateSteamActions;

impl SteamActionsPort for CrateSteamActions {
    fn direct_launch_verdict(&self, app_id: &str) -> Result<Value, String> {
        run_installed(
            "steamlaunch_direct_launch_verdict",
            &[json!({ "appId": app_id })],
        )
    }

    fn launch_without_steam_once(&self, app_id: &str) -> Result<Value, String> {
        run_installed(
            "steamlaunch_launch_without_steam_once",
            &[json!({ "appId": app_id })],
        )
    }

    fn play_here(&self, app_id: &str) -> Result<Value, String> {
        crate::steambridge_dispatch::play_here(app_id)
    }
}

/// The three actions' tuple: exactly one string. A string that is not 1 to 10 digits passes here and is answered closed
/// by `steam_actions`, with no crate call.
fn decode_action_app_id(args: &[Value]) -> Result<Value, ArgRejection> {
    match args {
        [] => Err(("(args)", "too_small")),
        [app_id @ Value::String(_)] => Ok(app_id.clone()),
        [_] => Err(("0", "invalid_type")),
        _ => Err(("(args)", "too_big")),
    }
}

/// Decodes, runs one action on a plain thread and answers its shaped reply; `closed` answers a thread that could not
/// run. A failed call is logged under the Steam prefix with the appId (digits only by then) and the crate's fixed code.
async fn steam_action(
    channel: &'static str,
    args: Vec<Value>,
    action: fn(Option<&Value>, &CrateSteamActions) -> Shaped,
    closed: Value,
) -> Result<Value, String> {
    let app_id = decode_action_app_id(&args)
        .map_err(|(path, code)| invalid_args(channel, &[path], &[code]))?;
    drop(args);
    let shaped = crate::native_router::on_plain_thread("steamlaunch-native", move || {
        action(Some(&app_id), &CrateSteamActions)
    })
    .await;
    Ok(match shaped {
        Ok(shaped) => {
            if let Some((app_id, error)) = shaped.failure {
                warn_steam_action(&format!("{channel} failed appId={app_id}: {error}"));
            }
            shaped.answer
        }
        Err(error) => {
            warn_steam_action(&format!("{channel} failed: {error}"));
            closed
        }
    })
}

fn warn_steam_action(line: &str) {
    gamelib_log::log(
        gamelib_log::Prefix::Steam,
        gamelib_log::Level::Warning,
        line,
    );
}

/// The native `steamDirectLaunchVerdict` handler (the "Launch without Steam" toggle): whether this game may launch
/// without Steam, without the launch plan. Any failure answers `{ applies: false, reason: 'error' }` (toggle hidden).
pub(crate) fn steam_direct_launch_verdict(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(steam_action(
        "steamDirectLaunchVerdict",
        args,
        steam_actions::verdict_view,
        steam_actions::verdict_error_view(),
    ))
}

/// The native `steamLaunchWithoutSteamOnce` handler (the refused-restart notice's one-shot "Launch without Steam",
/// Phase 81 D-05): the launch's boolean. The crate takes the one Steam flight and re-derives the verdict at click time
/// (T-81-24), so this passes only the guarded appId. Any failure answers `false`.
pub(crate) fn steam_launch_without_steam_once(
    _ctx: Arc<NativeCtx>,
    args: Vec<Value>,
) -> NativeFuture {
    Box::pin(steam_action(
        "steamLaunchWithoutSteamOnce",
        args,
        steam_actions::once_reply,
        Value::Bool(false),
    ))
}

/// The native `steamPlayHere` handler (the "Playing on another device" dialog's "Play here", 96-17): the kick of the
/// other device's Steam session. `true` means its play claim is gone and the renderer may press Play again. It never
/// launches anything, and any failure answers `false`.
pub(crate) fn steam_play_here(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(steam_action(
        "steamPlayHere",
        args,
        steam_actions::play_here_reply,
        Value::Bool(false),
    ))
}

/// The native `steamAdoptionStatus` handler (the game page's pending-adoption note): `adoption_status` over
/// the boot's one `AdoptionHost`, `{ pending, steamSignedIn, steamRunning }` (G-90.4-2), byte-equal to `answerSteamAdoptionStatus`.
/// Like it, any failure answers "not pending".
pub(crate) fn steam_adoption_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "steamAdoptionStatus";
        let app_id = decode_adoption_app_id(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let out = run_native(CHANNEL, move |ctx, installed| {
            adoption_status_reply(ctx, installed, &app_id)
        })
        .await;
        Ok(or_closed(
            out,
            gamelib_steamlaunch::adoption::AdoptionStatus::NOT_PENDING.to_json(),
        ))
    })
}

fn adoption_status_reply(ctx: &LaunchCtx, installed: &Installed, app_id: &str) -> Value {
    gamelib_steamlaunch::adoption::adoption_status(ctx, &installed.hosts.adoption, app_id).to_json()
}

/// The native `steamAdoptionRestartNow` handler (the note's "Restart Steam now", D-02): `adoption::restart_now`
/// over the boot's `AdoptionHost`, serialised with Play through the shared Steam flight. The crate decides
/// (a bridged game running or a bridged launch in flight is refused, replayed as the TS did) and its spawns
/// are Helper-class with fixed argv. Answers the `SteamAdoptionRestartOutcome` word; any failure answers
/// `error`, as `answerSteamAdoptionRestartNow`'s catch did.
pub(crate) fn steam_adoption_restart_now(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "steamAdoptionRestartNow";
        let app_id = decode_adoption_app_id(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let out = run_native(CHANNEL, move |ctx, installed| {
            restart_now_reply(ctx, installed, &app_id)
        })
        .await;
        Ok(or_closed(out, json!("error")))
    })
}

fn restart_now_reply(ctx: &LaunchCtx, installed: &Installed, app_id: &str) -> Value {
    json!(
        gamelib_steamlaunch::adoption::restart_now(ctx, &installed.hosts.adoption, app_id).as_str()
    )
}

/// The native `steamAdoptionOpenSteam` handler (the note's "Open Steam", D-03): `adoption::open_steam`, which
/// raises Steam's window on Windows and Linux and opens `steam://open/main` through the vetted opener. It never
/// rejects and answers nothing, as `answerSteamAdoptionOpenSteam` did.
pub(crate) fn steam_adoption_open_steam(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "steamAdoptionOpenSteam";
        let app_id = decode_adoption_app_id(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let out = run_native(CHANNEL, move |ctx, _installed| {
            gamelib_steamlaunch::adoption::open_steam(ctx, &app_id);
            Value::Null
        })
        .await;
        Ok(or_closed(out, Value::Null))
    })
}

/// zod's string length: UTF-16 code units.
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The `isSteamBottleEligible` tuple, `[nonEmptyString(64)]`: one string of 1 to 64 UTF-16 units. Whether it
/// is a numeric id is the read's own question (a non-numeric one answers the closed verdict).
fn decode_eligibility_app_name(args: &[Value]) -> Result<String, ArgRejection> {
    match args {
        [] => Err(("(args)", "too_small")),
        [Value::String(text)] if text.is_empty() => Err(("0", "too_small")),
        [Value::String(text)] if utf16_len(text) > 64 => Err(("0", "too_big")),
        [Value::String(text)] => Ok(text.clone()),
        [_] => Err(("0", "invalid_type")),
        _ => Err(("(args)", "too_big")),
    }
}

/// The `getSteamBridgeRoute` tuple, `[steamAppIdArg(), optionalArg(z.boolean())]`: the appId and the choice
/// as given (`None` absent, else `null` or a boolean), because only an absent choice lets a forced-Windows copy
/// route by its location, as the TS `windowsBuildChosen === undefined` read it.
fn decode_bridge_route(args: &[Value]) -> Result<(String, Option<Value>), ArgRejection> {
    match args {
        [] => Err(("(args)", "too_small")),
        [_, _, _, ..] => Err(("(args)", "too_big")),
        [app_id, rest @ ..] => {
            let app_id = digit_app_id(app_id, "0")?;
            let choice = match rest.first() {
                None => None,
                Some(value @ (Value::Null | Value::Bool(_))) => Some(value.clone()),
                Some(_) => return Err(("1", "invalid_type")),
            };
            Ok((app_id, choice))
        }
    }
}

/// `getSteamBottleEligibilityVerdict`'s closed verdict for a non-numeric appName: a rejected request, not an
/// unknown depot state (no depot facts, no bottle name), and nothing read.
fn closed_eligibility_verdict() -> Value {
    json!({
        "eligible": false,
        "hasWindowsDepot": false,
        "hasMacDepot": false,
        "platformsCaptured": false,
    })
}

/// The native `isSteamBottleEligible` handler (the install form's verdict): `route::bottle_eligibility_verdict`
/// over the boot's route host and enricher (the platforms captured first), `{ eligible, hasWindowsDepot,
/// hasMacDepot, platformsCaptured, wineVersion?, bottleName, bridgeRoute? }`, byte-equal to the TS. A non-numeric
/// appName answers the closed verdict and reads nothing.
pub(crate) fn is_steam_bottle_eligible(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "isSteamBottleEligible";
        let app_name = decode_eligibility_app_name(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        if !gamelib_steamlaunch::route::numeric_app_id(&app_name) {
            shell_log(
                "getSteamBottleEligibilityVerdict: rejected non-numeric appName (T-34.13-07-01)",
            );
            return Ok(closed_eligibility_verdict());
        }
        run_native(CHANNEL, move |ctx, installed| {
            eligibility_reply(ctx, installed, &app_name)
        })
        .await
    })
}

fn eligibility_reply(ctx: &LaunchCtx, installed: &Installed, app_name: &str) -> Value {
    gamelib_steamlaunch::route::bottle_eligibility_verdict(
        ctx,
        &installed.hosts.route,
        &installed.hosts.enricher,
        &json!(app_name),
    )
}

/// The native `getSteamBridgeRoute` handler (the install dialog's bridge-vs-bottle verdict):
/// `route::bridge_route_verdict` with the optional Windows-build choice kept, byte-equal to the TS
/// `getBridgeRouteVerdict`'s `SteamBridgeRouteVerdict`. `setSteamBridgeUserRoute` (a bridge write) stays on the
/// sidecar.
pub(crate) fn get_steam_bridge_route(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "getSteamBridgeRoute";
        let (app_id, choice) = decode_bridge_route(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        run_native(CHANNEL, move |ctx, installed| {
            bridge_route_reply(ctx, installed, &app_id, choice.as_ref())
        })
        .await
    })
}

fn bridge_route_reply(
    ctx: &LaunchCtx,
    installed: &Installed,
    app_id: &str,
    choice: Option<&Value>,
) -> Value {
    gamelib_steamlaunch::route::bridge_route_verdict(
        ctx,
        &installed.hosts.route,
        &installed.hosts.enricher,
        &json!(app_id),
        choice,
    )
    .to_json()
}

// ---------------------------------------------------------------------------------------------
// The bottled-Steam setup channels (96.3-09, STM-04): `steamBottleProvision`, `steamBottleStatus` and
// `persistBottleWineVersion`, answered by the Rust bottled context alone (the sidecar registers none of them).
// ---------------------------------------------------------------------------------------------

/// The `WineInstallation` types (`WINE_INSTALLATION_TYPES`).
const WINE_INSTALLATION_TYPES: [&str; 4] = ["wine", "proton", "crossover", "toolkit"];
/// `nonEmptyString(256)`: a bottle name's cap, in UTF-16 units.
const BOTTLE_NAME_MAX_UTF16: usize = 256;
/// `z.string().max(1024)`: an engine's display name.
const WINE_NAME_MAX_UTF16: usize = 1024;
/// `nonEmptyString()` and `z.string().max(4096)`: an engine's `bin`, `lib`, `lib32` and `wineserver`.
const WINE_PATH_MAX_UTF16: usize = 4096;
/// The word of a persist the Steam bottle's row refused (the TypeScript's `set` never answered a failure).
const PERSIST_FAILED: &str = "persist-failed";

/// Where a `WineInstallation` sits in a tuple, which names the path a refusal reports.
#[derive(Clone, Copy)]
enum WineAt {
    /// The `wineVersion` member of the `steamBottleProvision` object.
    ProvisionMember,
    /// The first argument of `persistBottleWineVersion`.
    PersistArg,
}

impl WineAt {
    fn path(self, field: &str) -> &'static str {
        match (self, field) {
            (WineAt::ProvisionMember, "bin") => "0.wineVersion.bin",
            (WineAt::ProvisionMember, "name") => "0.wineVersion.name",
            (WineAt::ProvisionMember, "type") => "0.wineVersion.type",
            (WineAt::ProvisionMember, "lib") => "0.wineVersion.lib",
            (WineAt::ProvisionMember, "lib32") => "0.wineVersion.lib32",
            (WineAt::ProvisionMember, "wineserver") => "0.wineVersion.wineserver",
            (WineAt::ProvisionMember, _) => "0.wineVersion",
            (WineAt::PersistArg, "bin") => "0.bin",
            (WineAt::PersistArg, "name") => "0.name",
            (WineAt::PersistArg, "type") => "0.type",
            (WineAt::PersistArg, "lib") => "0.lib",
            (WineAt::PersistArg, "lib32") => "0.lib32",
            (WineAt::PersistArg, "wineserver") => "0.wineserver",
            (WineAt::PersistArg, _) => "0",
        }
    }
}

/// A fresh `WineInstallation` of the known members only, each only when it holds text (a `null` `lib` is dropped), so an
/// unknown member of the renderer's object never rides along into the row or the engine hints. Called after validation.
/// The bottled setup's engine detector (`ShellDetectedEngines`) rebuilds each detected engine with it too.
pub(crate) fn rebuilt_wine(map: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    for key in ["bin", "name", "type", "lib", "lib32", "wineserver"] {
        if let Some(Value::String(text)) = map.get(key) {
            out.insert(key.to_string(), Value::String(text.clone()));
        }
    }
    Value::Object(out)
}

/// `wineInstallationArg()` (the zod the sidecar ran on the provision's `wineVersion`): `bin` 1 to 4096 units, `name` up
/// to 1024, `type` one of the four, and `lib`, `lib32` and `wineserver` text of up to 4096 units, `null` or absent. The
/// zod was a loose object, so an unknown member passes the check; the rebuilt value drops it.
pub(crate) fn decode_provision_wine(value: &Value) -> Result<Value, ArgRejection> {
    let at = WineAt::ProvisionMember;
    let Value::Object(map) = value else {
        return Err((at.path(""), "invalid_type"));
    };
    match map.get("bin") {
        Some(Value::String(text)) if text.is_empty() => return Err((at.path("bin"), "too_small")),
        Some(Value::String(text)) if utf16_len(text) > WINE_PATH_MAX_UTF16 => {
            return Err((at.path("bin"), "too_big"))
        }
        Some(Value::String(_)) => {}
        _ => return Err((at.path("bin"), "invalid_type")),
    }
    match map.get("name") {
        Some(Value::String(text)) if utf16_len(text) > WINE_NAME_MAX_UTF16 => {
            return Err((at.path("name"), "too_big"))
        }
        Some(Value::String(_)) => {}
        _ => return Err((at.path("name"), "invalid_type")),
    }
    match map.get("type") {
        Some(Value::String(text)) if WINE_INSTALLATION_TYPES.contains(&text.as_str()) => {}
        _ => return Err((at.path("type"), "invalid_value")),
    }
    for field in ["lib", "lib32", "wineserver"] {
        match map.get(field) {
            None | Some(Value::Null) => {}
            Some(Value::String(text)) if utf16_len(text) > WINE_PATH_MAX_UTF16 => {
                return Err((at.path(field), "too_big"))
            }
            Some(Value::String(_)) => {}
            Some(_) => return Err((at.path(field), "invalid_type")),
        }
    }
    Ok(rebuilt_wine(map))
}

/// The `steamBottleProvision` tuple, `[optionalArg(strictObject({ bottleName: nonEmptyString(256).optional(),
/// wineVersion: wineInstallationArg().optional() }))]`: an absent or `null` argument is `{}`, an unknown member is
/// refused, and the engine arrives rebuilt of its known members.
fn decode_bottle_provision(args: &[Value]) -> Result<ProvisionArgs, ArgRejection> {
    let first = match args {
        [] | [Value::Null] => return Ok(ProvisionArgs::default()),
        [first] => first,
        _ => return Err(("(args)", "too_big")),
    };
    let Value::Object(map) = first else {
        return Err(("0", "invalid_type"));
    };
    if map
        .keys()
        .any(|key| key != "bottleName" && key != "wineVersion")
    {
        return Err(("0", "unrecognized_keys"));
    }
    let bottle_name = match map.get("bottleName") {
        None => None,
        Some(Value::String(text)) if text.is_empty() => return Err(("0.bottleName", "too_small")),
        Some(Value::String(text)) if utf16_len(text) > BOTTLE_NAME_MAX_UTF16 => {
            return Err(("0.bottleName", "too_big"))
        }
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => return Err(("0.bottleName", "invalid_type")),
    };
    let wine_version = match map.get("wineVersion") {
        None => None,
        Some(wine) => Some(decode_provision_wine(wine)?),
    };
    Ok(ProvisionArgs {
        bottle_name,
        wine_version,
    })
}

/// A refusal word as the provision answers one: `{ status: 'error', error }`.
fn bottled_error_answer(word: &str) -> ProvisionAnswer {
    ProvisionAnswer {
        done: false,
        error: Some(word.to_string()),
        error_code: None,
    }
}

/// Runs the setup as a task of the session runtime (all drivers: the installer fetch uses reqwest) and awaits it. Not
/// `block_on` and not `spawn_blocking`: the setup's engine ops go to plain threads of their own inside it. A runtime that
/// would not build or a task that panicked is a fixed word.
async fn provision_on_session_runtime(args: ProvisionArgs) -> ProvisionAnswer {
    let runtime = match gamelib_steambridge::session::runtime::runtime() {
        Ok(runtime) => runtime,
        Err(_) => return bottled_error_answer("steambridge:runtime-unavailable"),
    };
    match runtime.spawn(provision(args)).await {
        Ok(answer) => answer,
        Err(_) => bottled_error_answer("steambridge:provision-failed"),
    }
}

/// The native `steamBottleProvision` handler (the setup screen's "Fall back to bottled Steam" and the Setup dialog):
/// `bottled::provision::provision` over the installed contexts, `{ status, error?, errorCode? }`, the TypeScript's
/// `ProvisionBottleResult` less `createdHere`. It answers `steambridge:not-ready` before the boot installed the contexts
/// and `steambridge:shutting-down` once the quit began. A setup can run for minutes (the installer fetch, the engine's
/// create); this channel has no ceiling of its own, and the registrant the setup holds bounds it at exit.
pub(crate) fn steam_bottle_provision(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "steamBottleProvision";
        let provision_args = decode_bottle_provision(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let answer = provision_on_session_runtime(provision_args).await;
        shell_eprintln!(
            "[shell] {CHANNEL}: {}",
            if answer.done { "done" } else { "error" }
        );
        Ok(answer.to_json())
    })
}

/// `steamBottleStatus`'s tuple, `[]`: no arguments.
fn decode_no_bottle_args(args: &[Value]) -> Result<(), ArgRejection> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(("(args)", "too_big"))
    }
}

/// The Steam bottle's status as the setup screen polls it: `{ provisioned, bottleName }`.
///
/// `provisioned` is the bottle's readiness on disk alone (`facts::is_ready`: `cxbottle.conf` and the bottled
/// `steam.exe`), and nothing is stored or written: no reader of a stored flag remains (96.3 review IN-10), so the
/// provision answering while SteamSetup.exe still runs is no problem, because this poll is the first thing to see it
/// finish, and a removed or repointed bottle answers `false` at once (G-96.3-4 / WR-07). The facts reads stay pure
/// (Pitfall 2). `bottleName` is `facts::steam_bottle_name`. No `loggedIn` member (17-17/WR-02: bottled-Steam auth stays
/// opaque). `firstRun` is where a setup of this run stands (quick 261230-bsh), absent when none ran: `provisioned` turns
/// true while Steam still updates itself, so the setup screen waits for `done` or `skipped`.
fn bottle_status_reply(bottled: &gamelib_steambridge::bottled::BottledCtx) -> Value {
    let name = gamelib_steambridge::bottled::facts::steam_bottle_name(&*bottled.config);
    let ready = gamelib_steambridge::bottled::facts::is_ready(&bottled.user_home, &name);
    let mut reply = json!({ "provisioned": ready, "bottleName": name });
    if let Some(state) = bottled.first_run() {
        reply["firstRun"] = state.to_json();
    }
    reply
}

/// The native `steamBottleStatus` handler (the setup screen's progress poll): answers [`bottle_status_reply`]. Before the
/// boot installed the bottled context it answers `steambridge:not-ready`, which the screen's finite error budget treats
/// as a failed poll.
pub(crate) fn steam_bottle_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "steamBottleStatus";
        decode_no_bottle_args(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let bottled =
            gamelib_steambridge::bottled::current().ok_or_else(|| BRIDGE_NOT_READY.to_string())?;
        // The row's store is opened on first use, and the reply stats the disk: a plain thread, as
        // every native read of this slice.
        crate::native_router::on_plain_thread("steambridge-bottle-status", move || {
            bottle_status_reply(&bottled)
        })
        .await
    })
}

/// What `persistBottleWineVersion`'s decode makes of the payload: a refusal word, or the engine rebuilt of its known
/// members.
#[derive(Debug, PartialEq)]
enum PersistPayload {
    Refused(&'static str),
    Engine(Value),
}

/// The `persistBottleWineVersion` tuple, `[wineInstallationArg()]`, with the TypeScript seam's own checks and words
/// (`persistInstallFormWineVersion`): a non-object is `invalid-payload`, then `invalid-bin`, `invalid-name`,
/// `invalid-type`, `invalid-lib`, `invalid-lib32`, `invalid-wineserver` in that order. `lib`, `lib32` and `wineserver`
/// are text, absent or `null` (the zod's `nullish`, whose own vectors call a `null` one valid: the TypeScript seam's
/// `!== undefined` read it as `invalid-lib`, which contradicted that contract); a `null` one is dropped from the rebuilt
/// engine. The zod caps (4096 units for the paths, 1024 for the name) are argument refusals. The provenance check is the
/// handler's.
fn decode_persist_wine(args: &[Value]) -> Result<PersistPayload, ArgRejection> {
    let at = WineAt::PersistArg;
    let first = match args {
        [] => return Err(("(args)", "too_small")),
        [first] => first,
        _ => return Err(("(args)", "too_big")),
    };
    let map = match first {
        Value::Object(map) => map,
        // An array is an object to the TypeScript, whose members are all `undefined`.
        Value::Array(_) => return Ok(PersistPayload::Refused("invalid-bin")),
        _ => return Ok(PersistPayload::Refused("invalid-payload")),
    };
    if !matches!(map.get("bin"), Some(Value::String(text)) if !text.is_empty()) {
        return Ok(PersistPayload::Refused("invalid-bin"));
    }
    if !matches!(map.get("name"), Some(Value::String(text)) if !text.is_empty()) {
        return Ok(PersistPayload::Refused("invalid-name"));
    }
    if !matches!(map.get("type"), Some(Value::String(text)) if WINE_INSTALLATION_TYPES.contains(&text.as_str()))
    {
        return Ok(PersistPayload::Refused("invalid-type"));
    }
    for (field, word) in [
        ("lib", "invalid-lib"),
        ("lib32", "invalid-lib32"),
        ("wineserver", "invalid-wineserver"),
    ] {
        if !matches!(
            map.get(field),
            None | Some(Value::Null) | Some(Value::String(_))
        ) {
            return Ok(PersistPayload::Refused(word));
        }
    }
    for (field, cap) in [
        ("bin", WINE_PATH_MAX_UTF16),
        ("name", WINE_NAME_MAX_UTF16),
        ("lib", WINE_PATH_MAX_UTF16),
        ("lib32", WINE_PATH_MAX_UTF16),
        ("wineserver", WINE_PATH_MAX_UTF16),
    ] {
        if matches!(map.get(field), Some(Value::String(text)) if utf16_len(text) > cap) {
            return Err((at.path(field), "too_big"));
        }
    }
    Ok(PersistPayload::Engine(rebuilt_wine(map)))
}

/// `persistInstallFormWineVersion`'s answer.
fn persist_answer(error: Option<&str>) -> Value {
    match error {
        None => json!({ "status": "done" }),
        Some(word) => json!({ "status": "error", "error": word }),
    }
}

/// PROVENANCE (34.13 review A-04/A-15, T-96.3-23): the engine's `bin` must be one GameLib itself detected, or nothing is
/// written, and the detected engine's own record (its known members) is what is stored, never the renderer's copy (96.3
/// review IN-03). The detection may block on discovery, so it runs on a plain thread; a detection that could not run cannot
/// vouch for anything and fails closed, as the TypeScript's rejecting detector did. A non-CrossOver engine is accepted and
/// warned about, as the seam stayed permissive: the settings read corrects it.
async fn persist_engine_with(
    bottled: Arc<gamelib_steambridge::bottled::BottledCtx>,
    engine: Value,
) -> Value {
    if bottled.shutdown.token().is_cancelled() {
        return persist_answer(Some(BRIDGE_SHUTTING_DOWN));
    }
    let bin = engine
        .get("bin")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let engines = Arc::clone(&bottled.engines);
    let detected = crate::native_router::on_plain_thread("steambridge-detect-engines", move || {
        engines.detected()
    })
    .await;
    let vouched = detected.ok().and_then(|records| {
        records
            .into_iter()
            .find(|record| record.get("bin").and_then(Value::as_str) == Some(bin.as_str()))
    });
    let Some(engine) = vouched else {
        shell_log(
            "Steam bottled: persist: rejected an engine that was not detected (T-34.13-07-02 provenance half)",
        );
        return persist_answer(Some(UNKNOWN_BIN));
    };
    if engine.get("type").and_then(Value::as_str) != Some("crossover") {
        shell_log(
            "Steam bottled: persist: storing a non-CrossOver engine for the Steam bottle; the settings read corrects it",
        );
    }
    let stored = crate::native_router::on_plain_thread("steambridge-persist-wine", move || {
        bottled.config.set("wineVersion", engine)
    })
    .await;
    match stored {
        Ok(Ok(())) => persist_answer(None),
        _ => persist_answer(Some(PERSIST_FAILED)),
    }
}

/// The native `persistBottleWineVersion` handler (the install form's chosen engine, D-14): the TypeScript seam's shape
/// checks and words, the provenance check against the detected engines, then the detected engine's own record stored as
/// the Steam bottle row's `wineVersion`; `{ status, error? }`.
pub(crate) fn persist_bottle_wine_version(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "persistBottleWineVersion";
        let payload = decode_persist_wine(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let answer = match payload {
            PersistPayload::Refused(word) => {
                shell_log(&format!(
                    "Steam bottled: persist: rejected a malformed engine ({word}, T-34.13-07-02)"
                ));
                persist_answer(Some(word))
            }
            PersistPayload::Engine(engine) => match gamelib_steambridge::bottled::current() {
                Some(bottled) => persist_engine_with(bottled, engine).await,
                None => persist_answer(Some(BRIDGE_NOT_READY)),
            },
        };
        shell_eprintln!(
            "[shell] {CHANNEL}: {}",
            if answer["status"] == "done" {
                "done"
            } else {
                "error"
            }
        );
        Ok(answer)
    })
}

/// The install form's and the delete route's tuple, `[optionalArg(z.string().max(64))]`: absent or `null` is
/// `None`, else a string of at most 64 UTF-16 units. Whether it is a numeric id is each read's own question.
fn decode_optional_app_name(args: &[Value]) -> Result<Option<String>, ArgRejection> {
    match args {
        [] | [Value::Null] => Ok(None),
        [Value::String(text)] if utf16_len(text) > 64 => Err(("0", "too_big")),
        [Value::String(text)] => Ok(Some(text.clone())),
        [_] => Err(("0", "invalid_type")),
        _ => Err(("(args)", "too_big")),
    }
}

/// `app_name` when it is a numeric Steam appId (`/^\d+$/`), the TS handlers' shape check.
fn numeric_app_name(app_name: Option<&str>) -> Option<&str> {
    app_name.filter(|name| gamelib_steamlaunch::route::numeric_app_id(name))
}

/// The registered Steam libraries an install can target (`steaminstall`'s `list_steam_library_targets` over
/// the install path's `defaultSteamPath`, the discovered root when none is stored): `[{ path, steamappsDir,
/// isPrimary }]`, primary first. No install context, or a path that does not encode, is no targets, as the TS
/// read's rejection was.
fn registered_library_targets() -> Value {
    op_settings()
        .and_then(|settings| {
            serde_json::to_value(gamelib_steaminstall::location::list_steam_library_targets(
                &settings.default_steam_path,
            ))
            .ok()
        })
        .unwrap_or_else(|| json!([]))
}

/// `listSteamLibraryTargets`'s decision (quick 261030-o77): with the native-install opt-in ON every caller gets
/// the targets; otherwise only a numeric appName whose copy is bottle-eligible does (a bottle-routed title always
/// uses GameLib's depot installer), and anything else is `[]`, the frontend's one OFF signal. The verdict is asked
/// only for a numeric appName.
fn library_targets_answer(
    native_install: bool,
    app_name: Option<&str>,
    eligible: impl FnOnce(&str) -> bool,
    list: impl FnOnce() -> Value,
) -> Value {
    if native_install {
        return list();
    }
    match numeric_app_name(app_name) {
        Some(app_id) if eligible(app_id) => list(),
        _ => json!([]),
    }
}

/// `getSteamInstallAppTargets`'s closed reply: not the InstallApp route.
fn closed_install_app_targets() -> Value {
    json!({ "installAppRoute": false, "libraries": [] })
}

/// `getSteamInstallAppTargets`'s decision (quick 261105-upw): the InstallApp route only with the experimental
/// setting on (macOS), the native-install opt-in OFF, a numeric appName and a copy that is NOT bottle-eligible
/// (a Mac-native title); then the registered libraries. Every other case is the closed reply.
fn install_app_targets_answer(
    experimental_install_app: bool,
    native_install: bool,
    app_name: Option<&str>,
    eligible: impl FnOnce(&str) -> bool,
    list: impl FnOnce() -> Value,
) -> Value {
    if !experimental_install_app || native_install {
        return closed_install_app_targets();
    }
    match numeric_app_name(app_name) {
        Some(app_id) if !eligible(app_id) => {
            json!({ "installAppRoute": true, "libraries": list() })
        }
        _ => closed_install_app_targets(),
    }
}

/// The native `listSteamLibraryTargets` handler (the install dialog's library picker): the native-install
/// setting, the Rust eligibility verdict (`route::check_bottle_eligibility`, the platforms captured first) and
/// the registered libraries, byte-equal to the TS. Every failure is `[]` (the TS fail-closed catch).
pub(crate) fn list_steam_library_targets(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "listSteamLibraryTargets";
        let app_name = decode_optional_app_name(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let out = run_native(CHANNEL, move |ctx, installed| {
            library_targets_reply(ctx, installed, app_name.as_deref())
        })
        .await;
        Ok(or_closed(out, json!([])))
    })
}

fn library_targets_reply(ctx: &LaunchCtx, installed: &Installed, app_name: Option<&str>) -> Value {
    library_targets_answer(
        gamelib_steamlaunch::route::native_install_enabled(ctx),
        app_name,
        |app_id| {
            gamelib_steamlaunch::route::check_bottle_eligibility(
                ctx,
                &installed.hosts.enricher,
                app_id,
            )
        },
        registered_library_targets,
    )
}

/// The native `getSteamInstallAppTargets` handler (the install modal's InstallApp discriminator): the experimental
/// InstallApp and native-install settings, the Rust eligibility verdict and the registered libraries, byte-equal
/// to the TS. Every failure is the closed reply.
pub(crate) fn get_steam_install_app_targets(
    _ctx: Arc<NativeCtx>,
    args: Vec<Value>,
) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "getSteamInstallAppTargets";
        let app_name = decode_optional_app_name(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let out = run_native(CHANNEL, move |ctx, installed| {
            install_app_targets_reply(ctx, installed, app_name.as_deref())
        })
        .await;
        Ok(or_closed(out, closed_install_app_targets()))
    })
}

fn install_app_targets_reply(
    ctx: &LaunchCtx,
    installed: &Installed,
    app_name: Option<&str>,
) -> Value {
    install_app_targets_answer(
        gamelib_steamlaunch::route::experimental_install_app(ctx),
        gamelib_steamlaunch::route::native_install_enabled(ctx),
        app_name,
        |app_id| {
            gamelib_steamlaunch::route::check_bottle_eligibility(
                ctx,
                &installed.hosts.enricher,
                app_id,
            )
        },
        registered_library_targets,
    )
}

/// A bridge bottle in `getSteamDeleteRoute`'s reply (quick 261231-cdj): `{ name, contents }`, or `null` for none.
fn bridge_bottle_value(bottle: Option<(String, BottleContents)>) -> Value {
    bottle.map_or(
        Value::Null,
        |(name, contents)| json!({ "name": name, "contents": contents }),
    )
}

/// `getSteamDeleteRoute`'s closed reply: neither the direct delete of a native install nor Steam's own dialog.
/// `bridge_bottle` is what the renderer's modal says about the game's bridge bottle.
fn closed_delete_route(bridge_bottle: Value) -> Value {
    json!({ "gamelibDelete": false, "delegated": false, "bridgeBottle": bridge_bottle })
}

/// The reply of a route query that failed or did not run. On macOS a numeric app id may have a bridge bottle that
/// nobody looked into, so the reply names it and says it was not checked, never that nothing was found (T-cdj-05).
fn failed_delete_route(platform: &str, app_id: &str) -> Value {
    let unchecked = (platform == "darwin")
        .then(|| bridge_bottle_name_for(app_id))
        .flatten()
        .map(|name| (name, BottleContents::unchecked()));
    closed_delete_route(bridge_bottle_value(unchecked))
}

/// `getSteamDeleteRoute`'s decision (quick 261106-s3n + 261112-90h), each fact read only when the earlier ones let
/// it through: a bridge-bottle copy, or one whose install path is not in a native library (the Steam bottle, or
/// no known root), is closed, the bridge one with its bottle and what that bottle holds. A native copy goes by
/// `rule`, which the uninstall asks too (`uninstall_route::native_rule`): `GameLib` is `gamelibDelete`; a pending
/// adoption record is closed (GameLib may remove it itself); otherwise only Steam's own `steam://uninstall` dialog
/// confirms (`delegated`).
fn delete_route_answer(
    bridge_bottle: impl FnOnce() -> Option<(String, BottleContents)>,
    install_root: impl FnOnce() -> Option<&'static str>,
    rule: impl FnOnce() -> NativeRule,
) -> Value {
    if let Some(bottle) = bridge_bottle() {
        return closed_delete_route(bridge_bottle_value(Some(bottle)));
    }
    if install_root() != Some("native") {
        return closed_delete_route(Value::Null);
    }
    match rule() {
        NativeRule::GameLib => {
            json!({ "gamelibDelete": true, "delegated": false, "bridgeBottle": null })
        }
        NativeRule::UnadoptedOrSteam => closed_delete_route(Value::Null),
        NativeRule::Steam => {
            json!({ "gamelibDelete": false, "delegated": true, "bridgeBottle": null })
        }
    }
}

/// The native `getSteamDeleteRoute` handler (how will this Steam uninstall run?): the bridge install bottle, the
/// install root the library entry's `install_path` resolves inside (`route::install_root_of`), the native-delete
/// setting, the Steam client probe and the pending adoption record. A read-only route query with no platforms
/// capture. On Windows and Linux, with the setting on, it probes for the Steam client, bounded by the probe's 5 s
/// (the handler runs on a plain thread, which the process spawner needs); macOS makes no probe. For a bridge
/// install it also scans the bottle (`scan_bridge_bottle`: read only, bounded, no process). A non-numeric appName
/// answers the closed reply, and every failure [`failed_delete_route`].
pub(crate) fn get_steam_delete_route(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "getSteamDeleteRoute";
        let app_name = decode_optional_app_name(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let Some(app_id) = numeric_app_name(app_name.as_deref()).map(str::to_string) else {
            return Ok(closed_delete_route(Value::Null));
        };
        let failed = failed_delete_route(launch_platform(), &app_id);
        let out = run_native(CHANNEL, move |ctx, installed| {
            delete_route_reply(ctx, installed, &app_id)
        })
        .await;
        Ok(or_closed(out, failed))
    })
}

/// `getSteamInstallCopies`'s closed reply: no install, so the button that needs two is not shown.
fn closed_install_copies() -> Value {
    json!({ "copies": [] })
}

/// `getSteamInstallCopies`'s tuple: exactly one string of at most 64 UTF-16 units.
fn decode_install_copies_app_name(args: &[Value]) -> Result<String, ArgRejection> {
    match args {
        [] => Err(("(args)", "too_small")),
        [Value::String(text)] if utf16_len(text) > 64 => Err(("0", "too_big")),
        [Value::String(text)] => Ok(text.clone()),
        [_] => Err(("0", "invalid_type")),
        _ => Err(("(args)", "too_big")),
    }
}

/// The native `getSteamInstallCopies` handler: the Steam installs of a title
/// (`uninstall_route::steam_installs`, the one list), for the "Remove all Steam installs" button and its
/// confirmation. Read only, and no process is started on macOS. A name that is not a numeric app id, any other
/// platform and every failure answer the closed reply.
pub(crate) fn get_steam_install_copies(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        const CHANNEL: &str = "getSteamInstallCopies";
        let app_name = decode_install_copies_app_name(&args)
            .map_err(|(path, code)| invalid_args(CHANNEL, &[path], &[code]))?;
        drop(args);
        let Some(app_id) = numeric_app_name(Some(&app_name)).map(str::to_string) else {
            return Ok(closed_install_copies());
        };
        let out = run_native(CHANNEL, move |ctx, installed| {
            install_copies_reply(ctx, installed, &app_id)
        })
        .await;
        Ok(or_closed(out, closed_install_copies()))
    })
}

fn install_copies_reply(ctx: &LaunchCtx, installed: &Installed, app_id: &str) -> Value {
    gamelib_steamlaunch::uninstall_route::steam_installs(ctx, &installed.hosts.install, app_id)
        .map_or_else(closed_install_copies, |copies| json!({ "copies": copies }))
}

fn delete_route_reply(ctx: &LaunchCtx, installed: &Installed, app_id: &str) -> Value {
    delete_route_answer(
        || {
            // Exactly when this answers a bottle, the uninstall takes the bridge route and deletes it.
            gamelib_steaminstall::bridge_facts::find_bridge_install_bottle(&ctx.paths.home, app_id)
                .map(|name| (name, scan_bridge_bottle(&ctx.paths.home, app_id)))
        },
        || gamelib_steamlaunch::route::install_root_of(ctx, &installed.hosts.route, app_id),
        || {
            native_rule(
                ctx,
                &installed.hosts.install.adoption,
                app_id,
                gamelib_steamlaunch::route::native_delete_enabled(ctx),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steamlaunch::adoption::AcfParse;
    use gamelib_steamlaunch::ctx::{bind_shutdown_only, HostParts, Hosts};
    use gamelib_steamlaunch::direct::{
        DirectGames, DirectHost, DirectRun, KnownFixDrm, LaunchPics, NoticeSeq, OnDirectExit,
        SteamBottle,
    };
    use gamelib_steamlaunch::enrich::{Enricher, KnownFixMacArch, MetadataWrite};
    use gamelib_steamlaunch::ports::{
        AuthTrigger, FlightBegin, Flights, GameSpawn, GameStarted, InstallOps, LaunchCtx,
        LaunchOwner, LaunchStore, LaunchStoreName, OnGameExit, PollOps, ProcSpawn, Recent, Signal,
        Signalled, SpawnOutput, SpawnRequest, StampedKill, StoreEnrich, NOT_READY,
    };
    use gamelib_steamlaunch::procscan::ProcFacts;
    use gamelib_steamlaunch::prod::{StdFiles, SystemClock};
    use gamelib_steamlaunch::route::{RouteHost, SteamBottleFacts};
    use gamelib_steamlaunch::stop::{SteamLibraries, StopHost, TrackedRuns};
    use gamelib_steamlaunch::watch::{WatchOptions, WatchRegistry};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Instant;

    /// How a scripted flight answers a join.
    #[derive(Clone, Copy)]
    enum Join {
        /// The leader settled `true`.
        Launched,
        /// The leader never settles: the wait ends only when the session is cancelled.
        Forever,
    }

    /// Every port answered in memory. The flights always join (so Play answers without leading a launch),
    /// and a `Forever` wait parks until the session token it was bound to is cancelled.
    struct Fake {
        join: Join,
        session: Option<Shutdown>,
        waiting: Option<mpsc::Sender<()>>,
        /// `store_cache/steam_pending_adoption`, appId -> record (a golden case's seed).
        pending: Option<Value>,
        /// The `steam_metadata` entry every appId reads.
        meta: Option<Value>,
        /// The library entry's `install.install_path` every appId reads.
        install_path: Option<String>,
        /// The global settings.
        settings: Option<Value>,
        /// What every helper spawn answers: the Steam client probe of the delete route.
        probe: SpawnOutput,
        /// How many helpers were spawned.
        spawns: Arc<AtomicUsize>,
        /// What the copy enumeration answers; `None`: every poll op fails.
        copies: Option<Value>,
    }

    impl Fake {
        fn new(join: Join) -> Fake {
            Fake {
                join,
                session: None,
                waiting: None,
                pending: None,
                meta: None,
                install_path: None,
                settings: None,
                probe: SpawnOutput::default(),
                spawns: Arc::default(),
                copies: None,
            }
        }
    }

    impl LaunchOwner for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:owner".to_string())
        }
        fn entry(&self, app_id: &str) -> Option<Value> {
            let mut entry = json!({ "app_name": app_id, "runner": "steam", "title": "A Game" });
            if let Some(path) = &self.install_path {
                entry["install"] = json!({ "install_path": path });
            }
            Some(entry)
        }
        fn metadata(&self, _app_id: &str) -> Option<Value> {
            self.meta.clone()
        }
        fn bridge_failed(&self, _app_id: &str) -> bool {
            false
        }
        fn running_bridged_app_id(&self) -> Result<u32, String> {
            Ok(0)
        }
    }
    impl PollOps for Fake {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            match (op, &self.copies) {
                ("steampoll_acf_enumerate_copies", Some(copies)) => Ok(copies.clone()),
                ("steampoll_acf_find_other_manifests", Some(_)) => Ok(json!([])),
                _ => Err("fake:poll".to_string()),
            }
        }
    }
    impl InstallOps for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:install".to_string())
        }
    }
    impl StoreEnrich for Fake {
        fn enrich(&self, _args: Value, _bound: Duration) -> Result<Value, String> {
            Err("fake:enrich".to_string())
        }
    }
    impl AuthTrigger for Fake {
        fn note(&self, _trigger: &str) -> Result<(), String> {
            Ok(())
        }
    }
    impl EngineOps for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:engine".to_string())
        }
    }
    impl Flights for Fake {
        fn begin(&self, _runner: &str, _app_name: &str) -> Result<FlightBegin, String> {
            Ok(FlightBegin::Join(
                "0123456789abcdef0123456789abcdef".to_string(),
            ))
        }
        fn wait(&self, _join_id: &str) -> Result<Value, String> {
            match self.join {
                Join::Launched => Ok(Value::Bool(true)),
                Join::Forever => {
                    let token = self.session.as_ref().expect("a bound session").token();
                    if let Some(waiting) = &self.waiting {
                        let _ = waiting.send(());
                    }
                    while !token.is_cancelled() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err("launch single flight: shutdown".to_string())
                }
            }
        }
        fn end(&self, _flight_id: &str, _result: Value) -> bool {
            false
        }
    }
    impl Recent for Fake {
        fn add(&self, _args: Value) -> Result<(), String> {
            Ok(())
        }
    }
    impl Notifier for Fake {
        fn show(&self, _title: &str, _body: &str) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }
    impl SteamWindow for Fake {
        fn raise(&self) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }
    impl LaunchFrontendPort for Fake {
        fn emit(&self, _channel: &str, _payload: Value) {}
        fn bus(&self, _event: &str, _payload: Value) {}
    }
    impl LaunchOpenerPort for Fake {
        fn open(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
    }
    impl NetworkState for Fake {
        fn offline(&self) -> bool {
            false
        }
    }
    impl ProcSpawn for Fake {
        fn spawn(&self, _req: SpawnRequest) -> SpawnOutput {
            self.spawns.fetch_add(1, Ordering::SeqCst);
            self.probe.clone()
        }
        fn spawn_game(
            &self,
            _game: GameSpawn,
            _on_exit: OnGameExit,
        ) -> Result<GameStarted, String> {
            Err("fake:spawn".to_string())
        }
    }
    impl StampedKill for Fake {
        fn stamp_of(&self, _pid: u32) -> Option<u64> {
            None
        }
        fn signal(&self, _pid: u32, _stamp: u64, _sig: Signal) -> Result<Signalled, String> {
            Ok(Signalled::Gone)
        }
    }
    impl LaunchStore for Fake {
        fn get(&self, store: LaunchStoreName, key: &str) -> Option<Value> {
            match store {
                LaunchStoreName::PendingAdoption => self.pending.as_ref()?.get(key).cloned(),
                LaunchStoreName::DirectLaunchVerdict => None,
            }
        }
        fn set(&self, _store: LaunchStoreName, _key: &str, _value: Value) -> Result<(), String> {
            Ok(())
        }
        fn remove(&self, _store: LaunchStoreName, _key: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn keys(&self, _store: LaunchStoreName) -> Vec<String> {
            Vec::new()
        }
        fn global_settings(&self) -> Option<Value> {
            self.settings.clone()
        }
        fn game_settings(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(
            &self,
            _app_id: &str,
            _record: Option<Value>,
        ) -> Result<bool, String> {
            Ok(false)
        }
        fn set_metadata_subkey(&self, _: &str, _: &str, _: Value) -> Result<bool, String> {
            Ok(false)
        }
    }
    impl MetadataWrite for Fake {
        fn set_if_unchanged(
            &self,
            _app_id: &str,
            _expected: Option<&Value>,
            _entry: Value,
            _now_ms: u64,
        ) -> Result<bool, String> {
            Ok(false)
        }
    }
    impl KnownFixMacArch for Fake {
        fn mac_arch(&self, _app_id: &str) -> Result<Option<Value>, String> {
            Ok(None)
        }
    }
    impl SteamLibraries for Fake {
        fn steam_libraries(&self) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
    }
    impl ProcFacts for Fake {
        fn read_exe(&self, _pid: u32) -> Option<String> {
            None
        }
        fn realpath(&self, path: &str) -> String {
            path.to_string()
        }
        fn system_root(&self) -> Option<String> {
            None
        }
    }
    impl TrackedRuns for Fake {
        fn kill_tracked(&self, _runner: &str, _key: &str) -> Result<usize, String> {
            Ok(0)
        }
    }
    impl LaunchPics for Fake {
        fn launch_product_info(&self, _app_id: u32) -> Result<Option<Value>, String> {
            Ok(None)
        }
    }
    impl KnownFixDrm for Fake {
        fn drm(&self, _app_id: &str) -> Result<Option<Value>, String> {
            Ok(None)
        }
    }
    impl SteamBottle for Fake {
        fn stored_name(&self) -> Option<String> {
            None
        }
    }
    impl DirectGames for Fake {
        fn start(
            &self,
            _ctx: &LaunchCtx,
            _run: DirectRun,
            _on_exit: OnDirectExit,
        ) -> Result<GameStarted, String> {
            Err("fake:direct".to_string())
        }
    }
    impl SteamBottleFacts for Fake {
        fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
            false
        }
        fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
            false
        }
        fn wine_bin_hints(&self) -> Vec<String> {
            Vec::new()
        }
        fn wine_version(&self) -> Option<Value> {
            None
        }
    }
    impl BottleMonitors for Fake {
        fn phase(&self, _app_id: &str) -> Option<String> {
            None
        }
    }
    impl AuthLease for Fake {
        fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
            Err("signed-out".to_string())
        }
    }
    impl AcfParse for Fake {
        fn parse(&self, _content: &[u8]) -> Result<(Option<u32>, String), String> {
            Err("fake:acf".to_string())
        }
    }

    /// A macOS arm64 ctx over `fake` and its own [`Shutdown`] (never the process-wide token).
    fn scripted_ctx(fake: &Arc<Fake>) -> LaunchCtx {
        let shutdown = Shutdown::new();
        LaunchCtx {
            owner: fake.clone(),
            poll: fake.clone(),
            install: fake.clone(),
            enrich: fake.clone(),
            auth: fake.clone(),
            engine: fake.clone(),
            flights: fake.clone(),
            recent: fake.clone(),
            notifier: fake.clone(),
            steam_window: fake.clone(),
            frontend: fake.clone(),
            opener: fake.clone(),
            network: fake.clone(),
            spawner: fake.clone(),
            kill: fake.clone(),
            store: fake.clone(),
            clock: Arc::new(SystemClock::new(shutdown.clone())),
            files: Arc::new(StdFiles),
            paths: LaunchPaths {
                home: PathBuf::from("/nonexistent-home"),
                app_folder: PathBuf::from("/nonexistent-app"),
                user_data: PathBuf::from("/nonexistent-app"),
                fixes: PathBuf::from("/nonexistent-app/fixes"),
                bundled_fixes: PathBuf::from("/nonexistent-public/fixes"),
                local_fixes: PathBuf::from("/nonexistent-app/fixes/local"),
                built_bridge_shim64: PathBuf::from("/nonexistent-public/steam_api64.dll"),
            },
            catalog: Arc::new(gamelib_i18n::Catalog::default()),
            platform: "darwin",
            arch: "arm64",
            self_pids: Vec::new(),
            shutdown,
        }
    }

    /// The hosts over `fake`, wired by the same [`Hosts::assemble`] the production boot uses.
    fn scripted_hosts(fake: &Arc<Fake>) -> Hosts {
        let stop = StopHost {
            libraries: fake.clone(),
            procs: fake.clone(),
            tracked: fake.clone(),
            watches: Arc::new(WatchRegistry::new()),
        };
        Hosts::assemble(HostParts {
            enricher: Enricher::new(fake.clone(), fake.clone()),
            stop,
            direct: DirectHost {
                pics: fake.clone(),
                known_fix: fake.clone(),
                steam_bottle: fake.clone(),
                games: fake.clone(),
                notice_seq: Arc::new(NoticeSeq::new()),
                follow: None,
                bridge: None,
                scripts: Arc::new(gamelib_steambridge::session::ports::NoGameScripts),
                pe_scans: Arc::new(gamelib_steambridge::prod::InProcessScans),
                libraries: fake.clone(),
            },
            route: RouteHost {
                known_fix_drm: fake.clone(),
                steam_bottle: fake.clone(),
                bottle: fake.clone(),
                monitors: fake.clone(),
                lease: fake.clone(),
                shim64_path: PathBuf::from("/nonexistent-public/steam_api64.dll"),
            },
            acf: fake.clone(),
            system_root: None,
            watch_options: WatchOptions::default(),
        })
    }

    /// A launch path over one scripted [`Fake`], bound by swapping the shutdown only.
    fn scripted(join: Join) -> Installed {
        scripted_over(Fake::new(join))
    }

    /// A launch path over `fake`, bound by swapping the shutdown only.
    fn scripted_over(fake: Fake) -> Installed {
        let fake = Arc::new(fake);
        Installed {
            base: scripted_ctx(&fake),
            hosts: scripted_hosts(&fake),
            bind: Arc::new(bind_shutdown_only),
        }
    }

    #[test]
    fn steamlaunch_play_answers_not_ready_before_the_boot() {
        let registry = OpRegistry::new(Shutdown::new());
        let args = [json!({ "appId": "70" })];
        assert_eq!(
            run_launch_op("steamlaunch_play", None, &registry, &args).unwrap_err(),
            NOT_READY
        );
        // The production arm too: nothing installs the launch path in the shell's test binary.
        assert_eq!(rpc_steamlaunch_play(&args).unwrap_err(), NOT_READY);
    }

    #[test]
    fn steamlaunch_play_refuses_a_bad_app_id_at_the_generated_decode_or_the_crate() {
        for bad in [
            json!({ "appId": 70 }),
            json!({ "appId": "70", "flightId": 7 }),
            json!({ "appId": "70", "flightId": "0123456789abcdef0123456789abcdef" }),
            json!({ "nope": true }),
        ] {
            assert!(rpc_steamlaunch_play(&[bad]).is_err());
        }
        let registry = OpRegistry::new(Shutdown::new());
        let installed = scripted(Join::Launched);
        for bad in ["7x", "99999999999", ""] {
            assert_eq!(
                run_launch_op(
                    "steamlaunch_play",
                    Some(&installed),
                    &registry,
                    &[json!({ "appId": bad })]
                )
                .unwrap_err(),
                "steamlaunch_play:bad-args"
            );
        }
    }

    #[test]
    fn steamlaunch_play_answers_a_boolean_over_the_scripted_hosts() {
        let registry = OpRegistry::new(Shutdown::new());
        let installed = scripted(Join::Launched);
        let answer = run_launch_op(
            "steamlaunch_play",
            Some(&installed),
            &registry,
            &[json!({ "appId": "70" })],
        )
        .expect("a Play answer");
        // A joiner answers the leader's settled boolean.
        assert_eq!(answer, json!(true));
        assert_eq!(registry.in_flight(), 0);
    }

    #[test]
    fn the_hosts_share_what_the_boot_says_they_share() {
        let installed = scripted(Join::Launched);
        let hosts = &installed.hosts;
        // The watch and the adoption host share the stop host's registry and libraries, the adoption host the
        // direct host's notice seq, and install, route and play one enricher and one route host.
        assert!(Arc::ptr_eq(&hosts.watch.stop.watches, &hosts.stop.watches));
        assert!(Arc::ptr_eq(
            &hosts.adoption.libraries,
            &hosts.stop.libraries
        ));
        assert!(Arc::ptr_eq(
            &hosts.adoption.notice_seq,
            &hosts.direct.notice_seq
        ));
        assert!(Arc::ptr_eq(&hosts.install.enricher, &hosts.enricher));
        assert!(Arc::ptr_eq(&hosts.play.enricher, &hosts.enricher));
        assert!(Arc::ptr_eq(&hosts.install.route, &hosts.route));
        assert!(Arc::ptr_eq(&hosts.play.route, &hosts.route));
        assert!(Arc::ptr_eq(
            &hosts.install.adoption.state,
            &hosts.adoption.state
        ));
    }

    type Rpc = fn(&[Value]) -> Result<Value, String>;

    /// Every arm with a payload its generated decode accepts.
    fn every_channel() -> Vec<(&'static str, Rpc, Vec<Value>)> {
        vec![
            (
                "steamlaunch_enrich",
                rpc_steamlaunch_enrich,
                vec![json!({ "appId": "70" })],
            ),
            (
                "steamlaunch_play",
                rpc_steamlaunch_play,
                vec![json!({ "appId": "70" })],
            ),
        ]
    }

    /// 98.2-04: ops whose `rustInvoke` channel is retired because only this process calls them (the native
    /// `steamDirectLaunchVerdict` and `steamLaunchWithoutSteamOnce` handlers, through [`CrateSteamActions`]; 98.2-11:
    /// `uninstall_native`, through [`rpc_steamlaunch_uninstall`]; 98.3-15: `steamlaunch_route`, whose reads the shell makes
    /// through the route functions in process; also 98.3-15: `steamlaunch_install`, `steamlaunch_stop` and `steamlaunch_update`, whose
    /// routes the shell runs in process (the download queue, the orchestrator and the native Stop); 98.4-12: `steamlaunch_play` and
    /// `steamlaunch_enrich`, the last two, whose one TypeScript sender (the Steam router) is deleted: the link launch and the Play
    /// call the first in process, the game page the second, so no `steamlaunch_*` channel is left).
    const IN_PROCESS_ONLY_OPS: [&str; 9] = [
        "steamlaunch_direct_launch_verdict",
        "steamlaunch_enrich",
        "steamlaunch_install",
        "steamlaunch_launch_without_steam_once",
        "steamlaunch_play",
        "steamlaunch_route",
        "steamlaunch_stop",
        "steamlaunch_uninstall",
        "steamlaunch_update",
    ];

    #[test]
    fn steamlaunch_in_process_actions_answer_not_ready_before_the_boot() {
        for name in IN_PROCESS_ONLY_OPS {
            assert!(gamelib_steamlaunch::ops::OPS.contains(&name), "{name}");
        }
        let not_ready = Err(NOT_READY.to_string());
        let facts = json!({
            "roots": { "steamRoot": "/s" },
            "bridgeAuthoritative": false,
            "knownInstalls": null,
            "protectedRoots": []
        });
        assert_eq!(
            rpc_steamlaunch_uninstall(&[json!({ "appId": "70", "facts": facts })]),
            not_ready
        );
        assert_eq!(
            rpc_steamlaunch_uninstall(&[json!({ "appId": "70" })]),
            Err("steamlaunch_uninstall:bad-args".to_string())
        );
        assert_eq!(CrateSteamActions.direct_launch_verdict("70"), not_ready);
        assert_eq!(CrateSteamActions.launch_without_steam_once("70"), not_ready);
    }

    /// The three actions' tuple: one string. Its digits are `steam_actions`' rule, so any string passes here.
    #[test]
    fn steamlaunch_action_args_are_exactly_one_string() {
        for text in ["570", "abc", "", "12345678901"] {
            assert_eq!(decode_action_app_id(&[json!(text)]), Ok(json!(text)));
        }
        assert_eq!(decode_action_app_id(&[]), Err(("(args)", "too_small")));
        assert_eq!(
            decode_action_app_id(&[json!("570"), Value::Null]),
            Err(("(args)", "too_big"))
        );
        for bad in [json!(570), Value::Null] {
            assert_eq!(decode_action_app_id(&[bad]), Err(("0", "invalid_type")));
        }
    }

    /// The two in-process functions the shell still calls are the ones the tables below drive.
    #[test]
    fn steamlaunch_table_drives_the_two_in_process_functions() {
        let mut names: Vec<&str> = every_channel().iter().map(|(n, _, _)| *n).collect();
        names.sort_unstable();
        assert_eq!(names, ["steamlaunch_enrich", "steamlaunch_play"]);
    }

    #[test]
    fn every_steamlaunch_arm_answers_not_ready_before_the_boot() {
        for (name, rpc, args) in every_channel() {
            assert_eq!(rpc(&args), Err(NOT_READY.to_string()), "{name}");
        }
    }

    #[test]
    fn every_steamlaunch_arm_refuses_drift_at_its_generated_decode() {
        for (name, rpc, _) in every_channel() {
            for bad in [vec![], vec![json!({})], vec![json!({ "appId": 70 })]] {
                assert!(rpc(&bad).is_err(), "{name}");
                assert_ne!(rpc(&bad), Err(NOT_READY.to_string()), "{name}");
            }
        }
    }

    #[test]
    fn every_steamlaunch_op_is_decoded_strictly_by_the_crate_after_the_generated_decode() {
        let registry = OpRegistry::new(Shutdown::new());
        let installed = scripted(Join::Launched);
        // Each passes the generated decode's shape but not the crate's: an appId that is not a u32, an unknown
        // phase, `windowsBuildChosen` on a read that does not take it.
        let drift = [
            ("steamlaunch_enrich", json!({ "appId": "4294967296" })),
            (
                "steamlaunch_direct_launch_verdict",
                json!({ "appId": "4294967296" }),
            ),
            (
                "steamlaunch_stop",
                json!({ "appId": "70", "phase": "during" }),
            ),
            (
                "steamlaunch_route",
                json!({ "appId": "70", "op": "launch", "windowsBuildChosen": true }),
            ),
            (
                "steamlaunch_uninstall",
                json!({ "appId": "70", "facts": { "roots": {} } }),
            ),
        ];
        for (name, args) in drift {
            assert_eq!(
                run_launch_op(name, Some(&installed), &registry, &[args]).unwrap_err(),
                format!("{name}:bad-args")
            );
        }
    }

    #[test]
    fn the_route_reads_answer_over_the_scripted_hosts() {
        let registry = OpRegistry::new(Shutdown::new());
        let installed = scripted(Join::Launched);
        let route = |op: &str| {
            run_launch_op(
                "steamlaunch_route",
                Some(&installed),
                &registry,
                &[json!({ "appId": "70", "op": op })],
            )
        };
        // No metadata entry on a Mac host: native, not bottle-eligible.
        assert_eq!(route("is-native"), Ok(json!(true)));
        // No bridge bottle holds appId 70 under the scripted home: the native update, repair and move.
        for op in ["update", "repair", "move"] {
            assert_eq!(route(op), Ok(json!({ "kind": "native" })), "{op}");
        }
        assert_eq!(registry.in_flight(), 0);
    }

    /// A launch path whose flights wait until the session they were bound to is cancelled, and say when they
    /// started waiting.
    fn parked() -> (Installed, mpsc::Receiver<()>) {
        let (tx, rx) = mpsc::channel();
        let fake = Arc::new(Fake::new(Join::Forever));
        let base = scripted_ctx(&fake);
        let hosts = scripted_hosts(&fake);
        let tx = Mutex::new(tx);
        let bind: gamelib_steamlaunch::ctx::Bind = Arc::new(move |base, session| {
            let mut ctx = bind_shutdown_only(base, session);
            ctx.flights = Arc::new(Fake {
                join: Join::Forever,
                session: Some(session.clone()),
                waiting: Some(tx.lock().unwrap_or_else(|e| e.into_inner()).clone()),
                pending: None,
                meta: None,
                install_path: None,
                settings: None,
                probe: SpawnOutput::default(),
                spawns: Arc::default(),
                copies: None,
            });
            ctx
        });
        (Installed { base, hosts, bind }, rx)
    }

    fn time(start: Instant) -> Duration {
        start.elapsed()
    }

    #[test]
    fn the_exit_drain_ends_a_parked_play_inside_the_drain_budget() {
        let registry = Arc::new(OpRegistry::new(Shutdown::new()));
        let (installed, started) = parked();
        let installed = Arc::new(installed);
        let worker = {
            let registry = Arc::clone(&registry);
            let installed = Arc::clone(&installed);
            std::thread::spawn(move || {
                run_launch_op(
                    "steamlaunch_play",
                    Some(&installed),
                    &registry,
                    &[json!({ "appId": "70" })],
                )
            })
        };
        started
            .recv_timeout(Duration::from_secs(5))
            .expect("the play parked");
        // The drain stage's share of `ExitBudget::DEFAULT` (5 s less the 1.5 s child grace).
        let bound = Duration::from_millis(3_500);
        let t0 = Instant::now();
        assert!(registry.exit_drain(bound).is_empty());
        assert!(time(t0) < bound, "{:?}", time(t0));
        assert!(worker.join().expect("the play thread").is_err());
        // Closed: no op begins once exit began.
        assert_eq!(
            run_launch_op(
                "steamlaunch_play",
                Some(&installed),
                &registry,
                &[json!({ "appId": "70" })],
            )
            .unwrap_err(),
            gamelib_steamlaunch::ops::SHUTTING_DOWN
        );
    }

    #[test]
    fn the_shell_hooks_are_no_ops_before_the_boot() {
        // Nothing installs the launch path in the shell's test binary: the boot pass and the adoption event return at
        // once.
        start_steamlaunch_boot_pass();
        on_steamlaunch_adoption_event(&json!({
            "appId": "70", "adopted": true, "signedIn": true, "steamRunning": true
        }));
    }

    // -----------------------------------------------------------------------------------------
    // The renderer's native invokes (90.2-22)
    // -----------------------------------------------------------------------------------------

    /// Drives a native handler to its answer, as the router's `sidecar_invoke` awaits it.
    fn native(
        handler: fn(Arc<NativeCtx>, Vec<Value>) -> NativeFuture,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        struct NoHost;
        impl crate::native_router::NativeHost for NoHost {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let ctx = Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None));
        tauri::async_runtime::block_on(handler(ctx, args))
    }

    /// The invalid-args marker naming `channel`, `path` and `code`, never the value.
    fn assert_refused(out: Result<Value, String>, channel: &str, path: &str, code: &str) {
        let err = out.expect_err("refused");
        assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
        let payload: Value =
            serde_json::from_str(err[IPC_INVALID_ARGS_MARKER.len()..].trim()).expect("payload");
        assert_eq!(payload["channel"], channel, "{err}");
        assert_eq!(payload["paths"], json!([path]), "{err}");
        assert_eq!(payload["codes"], json!([code]), "{err}");
    }

    /// One recorded golden case of the crate's adoption family.
    fn golden_adoption(case: &str) -> Value {
        let path = format!(
            "{}/crates/gamelib-steamlaunch/tests/fixtures/golden/adoption/adoption--{case}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_str(&std::fs::read_to_string(&path).expect("golden case"))
            .expect("golden json")
    }

    /// The zod tuple the sidecar's `steamAdoption*` channels took, `[z.string().regex(/^\d{1,10}$/)]`.
    #[test]
    fn steamlaunch_dispatch_adoption_app_id_decodes_as_the_zod_tuple_did() {
        assert_eq!(decode_adoption_app_id(&[json!("570")]), Ok("570".into()));
        assert_eq!(
            decode_adoption_app_id(&[json!("4294967296")]),
            Ok("4294967296".into())
        );
        assert_eq!(decode_adoption_app_id(&[]), Err(("(args)", "too_small")));
        assert_eq!(
            decode_adoption_app_id(&[json!("570"), Value::Null]),
            Err(("(args)", "too_big"))
        );
        for bad in ["", "57a", "-1", "12345678901", " 570"] {
            assert_eq!(
                decode_adoption_app_id(&[json!(bad)]),
                Err(("0", "invalid_format")),
                "{bad:?}"
            );
        }
        for bad in [json!(570), Value::Null, json!(true)] {
            assert_eq!(decode_adoption_app_id(&[bad]), Err(("0", "invalid_type")));
        }
    }

    /// The recorded `steamAdoptionStatus` cases (`golden/adoption`, the TS `answerSteamAdoptionStatus`)
    /// replayed through the native handler's read: the stored record and the signed-in note seeded as the
    /// crate's golden runner seeds them, the reply compared with the recorded answer.
    #[test]
    fn steamlaunch_dispatch_adoption_status_replays_the_recorded_cases() {
        for case in [
            "status-pending-signed-out",
            "status-pending-signed-in-unknown",
            "status-no-record",
            "status-malformed-record",
        ] {
            let golden = golden_adoption(case);
            let step = &golden["steps"][0];
            assert_eq!(step["op"], "status", "{case}");
            let app_id = step["input"]["appId"].as_str().expect("appId").to_string();
            let mut fake = Fake::new(Join::Launched);
            fake.pending = Some(golden["seed"]["stores"]["steamPendingAdoption"].clone());
            let installed = scripted_over(fake);
            if let Some(signed_in) = golden["seed"]["bridge"]["signedIn"].as_bool() {
                installed
                    .hosts
                    .adoption
                    .state
                    .set_signed_in(&app_id, Some(signed_in));
            }
            let registry = OpRegistry::new(Shutdown::new());
            let reply = run_native_core(
                "steamAdoptionStatus",
                Some(&installed),
                &registry,
                |ctx, i| adoption_status_reply(ctx, i, &app_id),
            );
            assert_eq!(reply, Ok(step["result"]["answer"].clone()), "{case}");
            assert_eq!(registry.in_flight(), 0, "{case}");
        }
    }

    #[test]
    fn steamlaunch_dispatch_adoption_status_refuses_a_bad_id_and_answers_not_pending_before_boot() {
        // The recorded bad-appid case is an eleven-digit id: the zod regex refused it before the TS handler, and
        // so does the native decode, naming the path and the code only.
        let golden = golden_adoption("status-bad-appid");
        let bad = golden["steps"][0]["input"]["appId"].clone();
        let out = native(steam_adoption_status, vec![bad]);
        let err = out.clone().unwrap_err();
        assert!(!err.contains("12345678901"), "{err}");
        assert_refused(out, "steamAdoptionStatus", "0", "invalid_format");
        assert_refused(
            native(steam_adoption_status, vec![]),
            "steamAdoptionStatus",
            "(args)",
            "too_small",
        );
        // Nothing installs the launch path in the shell's test binary: the TS catch's "not pending".
        assert_eq!(
            native(steam_adoption_status, vec![json!("570")]),
            Ok(json!({ "pending": false, "steamSignedIn": null, "steamRunning": null }))
        );
        // A registry closed for exit refuses the read too; the handler maps that to the closed reply.
        let registry = OpRegistry::new(Shutdown::new());
        registry.exit_drain(Duration::ZERO);
        let installed = scripted(Join::Launched);
        assert!(run_native_core(
            "steamAdoptionStatus",
            Some(&installed),
            &registry,
            |_, _| { Value::Null }
        )
        .is_err());
    }

    /// The two adoption actions answer their TS closed replies before the boot (the TS catches), refuse a bad id
    /// at the decode, and run the crate's action over the scripted hosts: the restart joins the shared Steam flight
    /// the scripted flights always lead elsewhere (`in-progress`), and Open Steam answers nothing.
    #[test]
    fn steamlaunch_dispatch_adoption_actions_answer_as_the_ts_handlers_did() {
        assert_eq!(
            native(steam_adoption_restart_now, vec![json!("570")]),
            Ok(json!("error"))
        );
        assert_eq!(
            native(steam_adoption_open_steam, vec![json!("570")]),
            Ok(Value::Null)
        );
        for (channel, handler) in [
            (
                "steamAdoptionRestartNow",
                steam_adoption_restart_now as fn(Arc<NativeCtx>, Vec<Value>) -> NativeFuture,
            ),
            ("steamAdoptionOpenSteam", steam_adoption_open_steam),
        ] {
            assert_refused(
                native(handler, vec![json!("abc")]),
                channel,
                "0",
                "invalid_format",
            );
            assert_refused(
                native(handler, vec![json!(570)]),
                channel,
                "0",
                "invalid_type",
            );
            assert_refused(native(handler, vec![]), channel, "(args)", "too_small");
        }
        let registry = OpRegistry::new(Shutdown::new());
        let installed = scripted(Join::Launched);
        assert_eq!(
            run_native_core(
                "steamAdoptionRestartNow",
                Some(&installed),
                &registry,
                |ctx, i| { restart_now_reply(ctx, i, "570") }
            ),
            Ok(json!("in-progress"))
        );
        assert_eq!(
            run_native_core(
                "steamAdoptionOpenSteam",
                Some(&installed),
                &registry,
                |ctx, _| {
                    gamelib_steamlaunch::adoption::open_steam(ctx, "570");
                    Value::Null
                }
            ),
            Ok(Value::Null)
        );
        assert_eq!(registry.in_flight(), 0);
    }

    /// The zod tuples the sidecar took: `isSteamBottleEligible` `[nonEmptyString(64)]` and `getSteamBridgeRoute`
    /// `[steamAppIdArg(), optionalArg(z.boolean())]` (the ipcSchemas/steamAuth vectors).
    #[test]
    fn steamlaunch_dispatch_verdict_reads_decode_as_the_zod_tuples_did() {
        assert_eq!(
            decode_eligibility_app_name(&[json!("570")]),
            Ok("570".into())
        );
        // Not numeric, but a valid argument: the read answers the closed verdict.
        assert_eq!(
            decode_eligibility_app_name(&[json!("abc")]),
            Ok("abc".into())
        );
        assert_eq!(
            decode_eligibility_app_name(&[json!("")]),
            Err(("0", "too_small"))
        );
        assert_eq!(
            decode_eligibility_app_name(&[json!("1".repeat(65))]),
            Err(("0", "too_big"))
        );
        assert_eq!(
            decode_eligibility_app_name(&[json!(570)]),
            Err(("0", "invalid_type"))
        );
        assert_eq!(
            decode_eligibility_app_name(&[]),
            Err(("(args)", "too_small"))
        );
        assert_eq!(
            decode_eligibility_app_name(&[json!("570"), json!("x")]),
            Err(("(args)", "too_big"))
        );

        assert_eq!(
            decode_bridge_route(&[json!("570")]),
            Ok(("570".into(), None))
        );
        assert_eq!(
            decode_bridge_route(&[json!("570"), json!(true)]),
            Ok(("570".into(), Some(json!(true))))
        );
        assert_eq!(
            decode_bridge_route(&[json!("570"), json!(false)]),
            Ok(("570".into(), Some(json!(false))))
        );
        assert_eq!(
            decode_bridge_route(&[json!("570"), Value::Null]),
            Ok(("570".into(), Some(Value::Null)))
        );
        assert_eq!(
            decode_bridge_route(&[json!("abc")]),
            Err(("0", "invalid_format"))
        );
        assert_eq!(
            decode_bridge_route(&[json!(570)]),
            Err(("0", "invalid_type"))
        );
        assert_eq!(
            decode_bridge_route(&[json!("570"), json!("yes")]),
            Err(("1", "invalid_type"))
        );
        assert_eq!(decode_bridge_route(&[]), Err(("(args)", "too_small")));
        assert_eq!(
            decode_bridge_route(&[json!("570"), Value::Null, Value::Null]),
            Err(("(args)", "too_big"))
        );
    }

    /// Moved from steamAuthFlows.test.ts (34.13-07): `isSteamBottleEligible` with the bare appName `570` answers
    /// the verdict object. Over a captured Windows-only entry the copy is bottle-eligible, the bottle name is the
    /// default, and the bridge route rides along; a non-numeric appName answers the closed verdict before the
    /// boot (nothing read), and a numeric one before the boot rejects as the TS read did.
    #[test]
    fn steamlaunch_dispatch_is_steam_bottle_eligible_answers_the_verdict_object() {
        let mut fake = Fake::new(Join::Launched);
        fake.meta = Some(json!({
            "platformsCaptured": true,
            "is_mac_native": false,
            "is_windows_native": true
        }));
        let installed = scripted_over(fake);
        let registry = OpRegistry::new(Shutdown::new());
        let verdict = run_native_core(
            "isSteamBottleEligible",
            Some(&installed),
            &registry,
            |ctx, i| eligibility_reply(ctx, i, "570"),
        )
        .expect("a verdict");
        assert_eq!(verdict["eligible"], true, "{verdict}");
        assert_eq!(verdict["bottleName"], "GameLibSteam", "{verdict}");
        assert_eq!(verdict["hasWindowsDepot"], true, "{verdict}");
        assert_eq!(verdict["hasMacDepot"], false, "{verdict}");
        assert_eq!(verdict["platformsCaptured"], true, "{verdict}");
        let route = run_native_core(
            "getSteamBridgeRoute",
            Some(&installed),
            &registry,
            |ctx, i| bridge_route_reply(ctx, i, "570", None),
        )
        .expect("a route");
        assert_eq!(verdict["bridgeRoute"], route, "{verdict}");
        assert_eq!(registry.in_flight(), 0);

        assert_eq!(
            native(is_steam_bottle_eligible, vec![json!("abc")]),
            Ok(closed_eligibility_verdict())
        );
        assert_eq!(
            native(is_steam_bottle_eligible, vec![json!("570")]),
            Err(NOT_READY.to_string())
        );
        assert_refused(
            native(is_steam_bottle_eligible, vec![json!("")]),
            "isSteamBottleEligible",
            "0",
            "too_small",
        );
    }

    /// `getSteamBridgeRoute` over the scripted hosts: no entry on a Mac host is not eligible for a bottle, so the
    /// verdict is the TS `not-eligible` with no reason; the choice is passed as given.
    #[test]
    fn steamlaunch_dispatch_get_steam_bridge_route_answers_the_verdict() {
        let installed = scripted(Join::Launched);
        let registry = OpRegistry::new(Shutdown::new());
        for choice in [
            None,
            Some(Value::Null),
            Some(json!(true)),
            Some(json!(false)),
        ] {
            let verdict = run_native_core(
                "getSteamBridgeRoute",
                Some(&installed),
                &registry,
                |ctx, i| bridge_route_reply(ctx, i, "570", choice.as_ref()),
            )
            .expect("a verdict");
            assert_eq!(verdict["route"], "not-eligible", "{verdict}");
            assert_eq!(verdict["installedIn"], Value::Null, "{verdict}");
        }
        assert_eq!(
            native(get_steam_bridge_route, vec![json!("570"), json!(true)]),
            Err(NOT_READY.to_string())
        );
        assert_refused(
            native(get_steam_bridge_route, vec![json!("570"), json!("yes")]),
            "getSteamBridgeRoute",
            "1",
            "invalid_type",
        );
    }

    /// The tuple the three install-form and delete-route channels took, `[optionalArg(z.string().max(64))]` (the
    /// ipcSchemas/install vectors).
    #[test]
    fn steamlaunch_dispatch_optional_app_name_decodes_as_the_zod_tuple_did() {
        assert_eq!(decode_optional_app_name(&[]), Ok(None));
        assert_eq!(decode_optional_app_name(&[Value::Null]), Ok(None));
        assert_eq!(
            decode_optional_app_name(&[json!("570")]),
            Ok(Some("570".into()))
        );
        assert_eq!(
            decode_optional_app_name(&[json!("")]),
            Ok(Some(String::new()))
        );
        assert_eq!(
            decode_optional_app_name(&[json!("abc")]),
            Ok(Some("abc".into()))
        );
        assert_eq!(
            decode_optional_app_name(&[json!("1".repeat(65))]),
            Err(("0", "too_big"))
        );
        assert_eq!(
            decode_optional_app_name(&[json!(570)]),
            Err(("0", "invalid_type"))
        );
        assert_eq!(
            decode_optional_app_name(&[json!("570"), Value::Null]),
            Err(("(args)", "too_big"))
        );
    }

    fn fake_target() -> Value {
        json!([{
            "path": "/fake/steam/library",
            "steamappsDir": "/fake/steam/library/steamapps",
            "isPrimary": true
        }])
    }

    /// Moved from installFlows.test.ts (Test 1, 1b and quick 261030-o77): `listSteamLibraryTargets`.
    #[test]
    fn steamlaunch_dispatch_library_targets_answer_as_the_ts_handler_did() {
        let asked = std::cell::Cell::new(false);
        let ask = |eligible: bool| {
            let asked = &asked;
            move |app_id: &str| {
                assert_eq!(app_id, "570");
                asked.set(true);
                eligible
            }
        };
        // Test 1: the opt-in OFF with no appName is [].
        assert_eq!(
            library_targets_answer(false, None, ask(true), fake_target),
            json!([])
        );
        assert!(!asked.get());
        // Test 1b / toggle ON: the registered libraries for any caller, the verdict never asked.
        for app_name in [None, Some("570"), Some("abc")] {
            assert_eq!(
                library_targets_answer(true, app_name, ask(false), fake_target),
                fake_target()
            );
        }
        assert!(!asked.get());
        // A bottle-eligible appName gets the targets; a Mac-native one gets [].
        assert_eq!(
            library_targets_answer(false, Some("570"), ask(true), fake_target),
            fake_target()
        );
        assert!(asked.replace(false));
        assert_eq!(
            library_targets_answer(false, Some("570"), ask(false), fake_target),
            json!([])
        );
        assert!(asked.replace(false));
        // A malformed appName gets [] without asking the verdict.
        for bad in ["", "12; rm -rf /", "abc"] {
            assert_eq!(
                library_targets_answer(false, Some(bad), ask(true), fake_target),
                json!([])
            );
        }
        assert!(!asked.get());
        // A non-string appName is refused at the decode; every failure (a panicking verdict, not ready) is [].
        assert_refused(
            native(list_steam_library_targets, vec![json!(123)]),
            "listSteamLibraryTargets",
            "0",
            "invalid_type",
        );
        assert_eq!(
            native(list_steam_library_targets, vec![json!("570")]),
            Ok(json!([]))
        );
        let installed = scripted(Join::Launched);
        let registry = OpRegistry::new(Shutdown::new());
        let out = run_native_core(
            "listSteamLibraryTargets",
            Some(&installed),
            &registry,
            |_, _| library_targets_answer(false, Some("570"), |_| panic!("boom"), fake_target),
        );
        assert_eq!(or_closed(out, json!([])), json!([]));
        // Over the scripted hosts with the opt-in OFF: no metadata entry on a Mac host is not bottle-eligible.
        let mut fake = Fake::new(Join::Launched);
        fake.settings = Some(json!({ "enableSteamNativeInstall": false }));
        let installed = scripted_over(fake);
        assert_eq!(
            run_native_core(
                "listSteamLibraryTargets",
                Some(&installed),
                &registry,
                |ctx, i| { library_targets_reply(ctx, i, Some("570")) }
            ),
            Ok(json!([]))
        );
        assert_eq!(registry.in_flight(), 0);
    }

    /// Moved from installFlows.test.ts (quick 261105-upw): `getSteamInstallAppTargets`.
    #[test]
    fn steamlaunch_dispatch_install_app_targets_answer_as_the_ts_handler_did() {
        let closed = closed_install_app_targets();
        let asked = std::cell::Cell::new(false);
        let ask = |eligible: bool| {
            let asked = &asked;
            move |_: &str| {
                asked.set(true);
                eligible
            }
        };
        // Feature ON, native OFF, a Mac-native title: the InstallApp route with the libraries.
        assert_eq!(
            install_app_targets_answer(true, false, Some("570"), ask(false), fake_target),
            json!({ "installAppRoute": true, "libraries": fake_target() })
        );
        assert!(asked.replace(false));
        // No registered libraries: the route with an empty list.
        assert_eq!(
            install_app_targets_answer(true, false, Some("570"), ask(false), || json!([])),
            json!({ "installAppRoute": true, "libraries": [] })
        );
        assert!(asked.replace(false));
        // Feature OFF, or native ON: closed, the verdict not asked.
        assert_eq!(
            install_app_targets_answer(false, false, Some("570"), ask(false), fake_target),
            closed
        );
        assert_eq!(
            install_app_targets_answer(true, true, Some("570"), ask(false), fake_target),
            closed
        );
        assert!(!asked.get());
        // A bottle-eligible title: closed.
        assert_eq!(
            install_app_targets_answer(true, false, Some("570"), ask(true), fake_target),
            closed
        );
        assert!(asked.replace(false));
        // No appName or a malformed one: closed without asking.
        for bad in [None, Some(""), Some("12; rm -rf /"), Some("abc")] {
            assert_eq!(
                install_app_targets_answer(true, false, bad, ask(false), fake_target),
                closed
            );
        }
        assert!(!asked.get());
        assert_refused(
            native(get_steam_install_app_targets, vec![json!(123)]),
            "getSteamInstallAppTargets",
            "0",
            "invalid_type",
        );
        // Not ready (and any other failure): closed.
        assert_eq!(
            native(get_steam_install_app_targets, vec![json!("570")]),
            Ok(closed.clone())
        );
        // Over the scripted hosts: the experimental setting on a Mac host, native OFF, no metadata (Mac native).
        let mut fake = Fake::new(Join::Launched);
        fake.settings = Some(json!({
            "enableSteamNativeInstall": false,
            "steamExperimentalInstallApp": true
        }));
        let installed = scripted_over(fake);
        let registry = OpRegistry::new(Shutdown::new());
        let reply = run_native_core(
            "getSteamInstallAppTargets",
            Some(&installed),
            &registry,
            |ctx, i| install_app_targets_reply(ctx, i, Some("570")),
        )
        .expect("a reply");
        assert_eq!(reply["installAppRoute"], true, "{reply}");
        assert!(reply["libraries"].is_array(), "{reply}");
        // The experimental setting unset: closed.
        let installed = scripted(Join::Launched);
        assert_eq!(
            run_native_core(
                "getSteamInstallAppTargets",
                Some(&installed),
                &registry,
                |ctx, i| { install_app_targets_reply(ctx, i, Some("570")) }
            ),
            Ok(closed)
        );
    }

    /// Moved from installFlows.test.ts (quick 261106-s3n): `getSteamDeleteRoute`'s decision, each fact read only
    /// when the earlier ones let it through.
    #[test]
    fn steamlaunch_dispatch_delete_route_answers_as_the_ts_handler_did() {
        let closed = closed_delete_route(Value::Null);
        let delegated = json!({ "gamelibDelete": false, "delegated": true, "bridgeBottle": null });
        let gamelib = json!({ "gamelibDelete": true, "delegated": false, "bridgeBottle": null });
        // A native root and no bridge bottle: the rule decides.
        for (rule, reply) in [
            (NativeRule::GameLib, &gamelib),
            (NativeRule::UnadoptedOrSteam, &closed),
            (NativeRule::Steam, &delegated),
        ] {
            assert_eq!(
                &delete_route_answer(|| None, || Some("native"), || rule),
                reply,
                "{rule:?}"
            );
        }
        // A bridge bottle copy: closed whatever the setting, nothing else read.
        let report = BottleContents {
            found: vec!["drive_c/Games".to_string()],
            complete: true,
        };
        assert_eq!(
            delete_route_answer(
                || Some(("GameLibSteamBridge-570".to_string(), report)),
                || panic!(),
                || panic!()
            ),
            json!({ "gamelibDelete": false, "delegated": false, "bridgeBottle": {
                "name": "GameLibSteamBridge-570",
                "contents": { "found": ["drive_c/Games"], "complete": true },
            } })
        );
        // The bottle root or no known root: closed.
        for root in [Some("bottle"), None] {
            assert_eq!(delete_route_answer(|| None, || root, || panic!()), closed);
        }
        // A bad appName, or none: closed before anything is read (no boot needed).
        for args in [
            vec![json!("abc")],
            vec![],
            vec![json!("5;70")],
            vec![Value::Null],
        ] {
            assert_eq!(native(get_steam_delete_route, args), Ok(closed.clone()));
        }
        assert_refused(
            native(get_steam_delete_route, vec![json!(570)]),
            "getSteamDeleteRoute",
            "0",
            "invalid_type",
        );
        // Never rejects: not ready is the failed query's reply.
        assert_eq!(
            native(get_steam_delete_route, vec![json!("570")]),
            Ok(failed_delete_route(launch_platform(), "570"))
        );
    }

    /// quick 261231-cdj (T-cdj-05): a failed query never reads as "nothing found". On macOS a numeric id answers
    /// its bridge bottle as unchecked; another platform, or a name that names no bottle, answers none.
    #[test]
    fn steamlaunch_dispatch_delete_route_that_failed_says_the_bottle_was_not_checked() {
        assert_eq!(
            failed_delete_route("darwin", "570"),
            json!({ "gamelibDelete": false, "delegated": false, "bridgeBottle": {
                "name": "GameLibSteamBridge-570",
                "contents": { "found": [], "complete": false },
            } })
        );
        for (platform, app) in [("linux", "570"), ("win32", "570"), ("darwin", "5;70")] {
            assert_eq!(
                failed_delete_route(platform, app),
                closed_delete_route(Value::Null),
                "{platform} {app}"
            );
        }
    }

    /// quick 261230-l5r: `getSteamInstallCopies` decodes exactly one string and fails closed to no install.
    #[test]
    fn steamlaunch_dispatch_install_copies_refuses_and_fails_closed() {
        let closed = json!({ "copies": [] });
        // Not a numeric app id: closed before anything is read (no boot needed).
        for name in ["abc", "", "5;70"] {
            assert_eq!(
                native(get_steam_install_copies, vec![json!(name)]),
                Ok(closed.clone()),
                "{name}"
            );
        }
        for (args, path, code) in [
            (vec![json!(570)], "0", "invalid_type"),
            (vec![Value::Null], "0", "invalid_type"),
            (vec![], "(args)", "too_small"),
            (vec![json!("570"), json!("570")], "(args)", "too_big"),
            (vec![json!("1".repeat(65))], "0", "too_big"),
        ] {
            assert_refused(
                native(get_steam_install_copies, args),
                "getSteamInstallCopies",
                path,
                code,
            );
        }
        // Never rejects: not ready is the closed reply.
        assert_eq!(
            native(get_steam_install_copies, vec![json!("570")]),
            Ok(closed)
        );
    }

    /// `getSteamInstallCopies` over the scripted hosts answers the crate's one list.
    #[test]
    fn steamlaunch_dispatch_install_copies_answers_the_list() {
        let registry = OpRegistry::new(Shutdown::new());
        let run = |platform: &'static str, copies: Option<Value>| {
            let mut fake = Fake::new(Join::Launched);
            fake.copies = copies;
            fake.settings = Some(json!({
                "defaultSteamPath": "/lib/Steam",
                "enableSteamNativeDelete": true,
            }));
            let mut installed = scripted_over(fake);
            installed.base.platform = platform;
            run_native_core(
                "getSteamInstallCopies",
                Some(&installed),
                &registry,
                |ctx, i| install_copies_reply(ctx, i, "570"),
            )
            .expect("a reply")
        };
        let path = "/lib/Steam/steamapps/common/Dota";
        let copies = json!([{ "source": "native", "installPath": path, "sizeOnDisk": "0" }]);
        assert_eq!(
            run("darwin", Some(copies.clone())),
            json!({ "copies": [{
                "source": "native",
                "installPath": path,
                "bottle": null,
                "bottleContents": null,
                "folderShared": false,
                "steamAsks": false,
            }] })
        );
        assert_eq!(run("darwin", None), json!({ "copies": [] }));
        assert_eq!(run("linux", Some(copies)), json!({ "copies": [] }));
    }

    /// `getSteamDeleteRoute` over the scripted hosts: the library entry's install path in a library that the
    /// `libraryfolders.vdf` under `defaultSteamPath` lists resolves native, so the settings, the Steam client
    /// probe and the pending record decide; a path outside every root, or none, is closed.
    #[test]
    fn steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record() {
        let registry = OpRegistry::new(Shutdown::new());
        let run_on = |platform: &'static str, fake: Fake| {
            let mut installed = scripted_over(fake);
            installed.base.platform = platform;
            run_native_core(
                "getSteamDeleteRoute",
                Some(&installed),
                &registry,
                |ctx, i| delete_route_reply(ctx, i, "570"),
            )
            .expect("a reply")
        };
        let run = |fake: Fake| run_on("darwin", fake);
        // A Steam root in a temporary home: the system library exists on Linux only.
        let home = gamelib_testutil::FakeHome::new("steam-delete-route-");
        let steam = home.root().join("Steam");
        std::fs::create_dir_all(steam.join("steamapps")).expect("a steamapps folder");
        let steam_path = steam.to_string_lossy().into_owned();
        std::fs::write(
            steam.join("steamapps").join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                steam_path.replace('\\', "\\\\")
            ),
        )
        .expect("a libraryfolders.vdf");
        let install_path = steam
            .join("steamapps")
            .join("common")
            .join("Dota")
            .to_string_lossy()
            .into_owned();
        let native_copy = |mut settings: Value| {
            let mut fake = Fake::new(Join::Launched);
            fake.install_path = Some(install_path.clone());
            settings["defaultSteamPath"] = json!(steam_path);
            fake.settings = Some(settings);
            fake
        };
        assert_eq!(
            run(native_copy(json!({ "enableSteamNativeDelete": true }))),
            json!({ "gamelibDelete": true, "delegated": false, "bridgeBottle": null })
        );
        // Unset follows enableSteamNativeInstall.
        assert_eq!(
            run(native_copy(json!({ "enableSteamNativeInstall": true }))),
            json!({ "gamelibDelete": true, "delegated": false, "bridgeBottle": null })
        );
        assert_eq!(
            run(native_copy(json!({ "enableSteamNativeInstall": false }))),
            json!({ "gamelibDelete": false, "delegated": true, "bridgeBottle": null })
        );
        let pending_record = || {
            json!({ "570": {
                "steamPid": 4242,
                "manifestPath": "/fake/steamapps/appmanifest_570.acf",
                "baseline": { "content": "", "mtimeMs": 1, "stateFlags": 1026, "buildid": "0" }
            }})
        };
        let mut pending = native_copy(json!({ "enableSteamNativeDelete": false }));
        pending.pending = Some(pending_record());
        assert_eq!(run(pending), closed_delete_route(Value::Null));
        let gamelib = json!({ "gamelibDelete": true, "delegated": false, "bridgeBottle": null });
        let delegated = json!({ "gamelibDelete": false, "delegated": true, "bridgeBottle": null });
        // macOS makes no probe, whatever the setting.
        let fake = native_copy(json!({ "enableSteamNativeDelete": true }));
        let spawns = Arc::clone(&fake.spawns);
        assert_eq!(run_on("darwin", fake), gamelib);
        assert_eq!(spawns.load(Ordering::SeqCst), 0);

        // Windows with the setting on: GameLib deletes only while Steam is closed. Unknown is running.
        let exited = |stdout: &str| SpawnOutput {
            code: Some(0),
            stdout: stdout.to_string(),
            ..SpawnOutput::default()
        };
        let closed_steam =
            || exited("INFO: No tasks are running which match the specified criteria.");
        let running = || exited("\"steam.exe\",\"4242\",\"Console\",\"1\",\"100 K\"");
        let unknown = || SpawnOutput {
            timed_out: true,
            ..SpawnOutput::default()
        };
        let windows = |setting: bool, probe: SpawnOutput, record: bool| {
            let mut fake = native_copy(json!({ "enableSteamNativeDelete": setting }));
            fake.probe = probe;
            fake.pending = record.then(pending_record);
            let spawns = Arc::clone(&fake.spawns);
            let reply = run_on("win32", fake);
            (reply, spawns.load(Ordering::SeqCst))
        };
        assert_eq!(windows(true, closed_steam(), false), (gamelib, 1));
        assert_eq!(windows(true, running(), false), (delegated.clone(), 1));
        assert_eq!(windows(true, unknown(), false), (delegated.clone(), 1));
        assert_eq!(
            windows(true, running(), true),
            (closed_delete_route(Value::Null), 1)
        );
        // The setting off: no probe.
        assert_eq!(windows(false, running(), false), (delegated, 0));
        assert_eq!(
            windows(false, closed_steam(), true),
            (closed_delete_route(Value::Null), 0)
        );
        let mut elsewhere = native_copy(json!({ "enableSteamNativeDelete": true }));
        elsewhere.install_path = Some("/somewhere/else/Dota".into());
        assert_eq!(run(elsewhere), closed_delete_route(Value::Null));
        let mut no_path = Fake::new(Join::Launched);
        no_path.settings = Some(json!({ "enableSteamNativeDelete": true }));
        assert_eq!(run(no_path), closed_delete_route(Value::Null));

        // quick 261231-cdj: a bridge bottle holding the manifest answers its name and what else it holds.
        let drive_c =
            gamelib_steaminstall::bridge_facts::bottle_dir(home.root(), "GameLibSteamBridge-570")
                .join("drive_c");
        let steamapps = drive_c.join("Program Files (x86)/Steam/steamapps");
        std::fs::create_dir_all(&steamapps).expect("a bottle");
        std::fs::write(drive_c.join("../cxbottle.conf"), "").expect("a cxbottle.conf");
        std::fs::write(
            steamapps.join("appmanifest_570.acf"),
            "\"AppState\"\n{\n\t\"installdir\"\t\t\"Dota\"\n}\n",
        )
        .expect("a manifest");
        std::fs::create_dir_all(drive_c.join("Games")).expect("a folder");
        std::fs::write(drive_c.join("Games/a"), "x").expect("a file");
        let mut installed = scripted_over(native_copy(json!({ "enableSteamNativeDelete": true })));
        installed.base.paths.home = home.root().to_path_buf();
        assert_eq!(
            run_native_core(
                "getSteamDeleteRoute",
                Some(&installed),
                &registry,
                |ctx, i| delete_route_reply(ctx, i, "570"),
            ),
            Ok(
                json!({ "gamelibDelete": false, "delegated": false, "bridgeBottle": {
                    "name": "GameLibSteamBridge-570",
                    "contents": { "found": ["drive_c/Games"], "complete": true },
                } })
            )
        );
        assert_eq!(registry.in_flight(), 0);
    }

    /// 96.3-03 (T-96.3-07, Pitfall 6): a bottled session whose monitor started answers `starting` through the installed
    /// session context, and the launch route then answers `BottleMonitorLive`, so a second Play of a starting bottled
    /// game dispatches nothing.
    #[test]
    fn a_starting_bottled_session_makes_the_route_answer_live() {
        use gamelib_steambridge::session::registry::Phase;
        use gamelib_steambridge::session::SessionCtx;
        use gamelib_steamlaunch::route::{self, LaunchRoute};

        let _turn = crate::steambridge_dispatch::slot_turn();
        let session = Arc::new(SessionCtx::new(Shutdown::new()));
        gamelib_steambridge::session::install_for_test(session.clone());

        let mut fake = Fake::new(Join::Launched);
        fake.meta = Some(json!({ "platformsCaptured": true, "is_mac_native": false }));
        let fake = Arc::new(fake);
        let ctx = scripted_ctx(&fake);
        let host = RouteHost {
            known_fix_drm: fake.clone(),
            steam_bottle: fake.clone(),
            bottle: fake.clone(),
            monitors: Arc::new(SessionBottleMonitors::production()),
            lease: fake.clone(),
            shim64_path: PathBuf::from("/nonexistent-public/steam_api64.dll"),
        };
        let monitors = SessionBottleMonitors::production();

        let generation = session
            .registry
            .begin_bottled(&session.shutdown, "200510", "GameLibSteam")
            .generation;
        assert_eq!(monitors.phase("200510"), None, "launching: no monitor yet");
        assert!(session
            .registry
            .set_phase("200510", generation, Phase::Starting));
        assert_eq!(monitors.phase("200510").as_deref(), Some("starting"));
        assert_eq!(
            route::launch_route(&ctx, &host, "200510"),
            Ok(LaunchRoute::BottleMonitorLive {
                phase: "starting".to_string()
            })
        );
        assert!(session
            .registry
            .end_if_current("200510", generation)
            .is_some());
        gamelib_steambridge::session::reset_for_test();
    }

    /// 96.2-10 (the 96.1 carry-forward e): the route's bottle monitors answer a bridged app's phase from the session
    /// registry instead of "none live". `starting` while the session's game is being started, `running` once it is, none
    /// while it is only launching, none for an app the registry does not hold and none before the session context is
    /// installed.
    #[test]
    fn the_route_monitors_answer_a_bridged_apps_phase_from_the_session_registry() {
        use gamelib_steambridge::bottle::BottleFacts;
        use gamelib_steambridge::session::registry::Phase;
        use gamelib_steambridge::session::SessionCtx;

        let ctx = Arc::new(SessionCtx::new(Shutdown::new()));
        let monitors = SessionBottleMonitors {
            session: Box::new({
                let ctx = Arc::clone(&ctx);
                move || Some(Arc::clone(&ctx))
            }),
        };
        assert_eq!(monitors.phase("206060"), None, "no session yet");

        let generation = ctx
            .registry
            .begin(
                &ctx.shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation;
        assert_eq!(monitors.phase("206060"), None, "launching: no monitor yet");
        assert!(ctx
            .registry
            .set_phase("206060", generation, Phase::Starting));
        assert_eq!(monitors.phase("206060").as_deref(), Some("starting"));
        assert!(ctx.registry.set_phase("206060", generation, Phase::Running));
        assert_eq!(monitors.phase("206060").as_deref(), Some("running"));
        assert_eq!(
            monitors.phase("300"),
            None,
            "an app the registry does not hold answers none"
        );

        let before_boot = SessionBottleMonitors {
            session: Box::new(|| None),
        };
        assert_eq!(before_boot.phase("206060"), None);
        assert!(ctx.registry.end_if_current("206060", generation).is_some());
        assert_eq!(monitors.phase("206060"), None, "an ended session is gone");
    }

    // ---- 96.3-09: the bottled-Steam setup's renderer channels ----

    /// `steamBottleProvision`'s tuple: an absent or `null` argument is `{}`, a valid object keeps its name and its engine
    /// rebuilt of the known members only, and every member the zod refused is refused with its path and code.
    #[test]
    fn steam_bottle_provision_decodes_the_zod_tuple_strictly() {
        for args in [vec![], vec![Value::Null], vec![json!({})]] {
            let decoded = decode_bottle_provision(&args).expect("an empty setup request");
            assert_eq!(decoded.bottle_name, None);
            assert!(decoded.wine_version.is_none());
        }

        let decoded = decode_bottle_provision(&[json!({
            "bottleName": "MySteam",
            "wineVersion": {
                "bin": "/opt/cx/bin/wine",
                "name": "CrossOver 24",
                "type": "crossover",
                "lib": null,
                "wineserver": "/opt/cx/bin/wineserver",
                "polluted": "yes"
            }
        })])
        .expect("a valid request");
        assert_eq!(decoded.bottle_name.as_deref(), Some("MySteam"));
        assert_eq!(
            decoded.wine_version,
            Some(json!({
                "bin": "/opt/cx/bin/wine",
                "name": "CrossOver 24",
                "type": "crossover",
                "wineserver": "/opt/cx/bin/wineserver"
            })),
            "an unknown member and a null one do not ride along"
        );

        let refused = |args: Vec<Value>| decode_bottle_provision(&args).err();
        assert_eq!(refused(vec![json!("x")]), Some(("0", "invalid_type")));
        assert_eq!(refused(vec![json!([])]), Some(("0", "invalid_type")));
        assert_eq!(
            refused(vec![json!({ "bottleName": "a", "extra": 1 })]),
            Some(("0", "unrecognized_keys"))
        );
        assert_eq!(
            refused(vec![json!({ "bottleName": "" })]),
            Some(("0.bottleName", "too_small"))
        );
        assert_eq!(
            refused(vec![json!({ "bottleName": "n".repeat(257) })]),
            Some(("0.bottleName", "too_big"))
        );
        assert!(refused(vec![json!({ "bottleName": "n".repeat(256) })]).is_none());
        assert_eq!(
            refused(vec![json!({ "bottleName": 7 })]),
            Some(("0.bottleName", "invalid_type"))
        );
        assert_eq!(
            refused(vec![json!({ "bottleName": null })]),
            Some(("0.bottleName", "invalid_type"))
        );
        assert_eq!(
            refused(vec![json!({ "wineVersion": null })]),
            Some(("0.wineVersion", "invalid_type"))
        );
        assert_eq!(
            refused(vec![json!({ "wineVersion": "crossover" })]),
            Some(("0.wineVersion", "invalid_type"))
        );
        let wine = |extra: Value| {
            let mut engine = json!({ "bin": "/x", "name": "X", "type": "crossover" });
            for (key, value) in extra.as_object().expect("an object") {
                engine[key] = value.clone();
            }
            vec![json!({ "wineVersion": engine })]
        };
        assert_eq!(
            refused(vec![
                json!({ "wineVersion": { "name": "X", "type": "crossover" } })
            ]),
            Some(("0.wineVersion.bin", "invalid_type"))
        );
        assert_eq!(
            refused(wine(json!({ "bin": "" }))),
            Some(("0.wineVersion.bin", "too_small"))
        );
        assert_eq!(
            refused(wine(json!({ "bin": "b".repeat(4097) }))),
            Some(("0.wineVersion.bin", "too_big"))
        );
        assert_eq!(
            refused(wine(json!({ "name": "n".repeat(1025) }))),
            Some(("0.wineVersion.name", "too_big"))
        );
        assert_eq!(
            refused(wine(json!({ "type": "evil" }))),
            Some(("0.wineVersion.type", "invalid_value"))
        );
        assert_eq!(
            refused(wine(json!({ "lib32": 7 }))),
            Some(("0.wineVersion.lib32", "invalid_type"))
        );
        assert_eq!(
            refused(wine(json!({ "wineserver": "w".repeat(4097) }))),
            Some(("0.wineVersion.wineserver", "too_big"))
        );
        assert_eq!(
            refused(vec![json!({}), json!({})]),
            Some(("(args)", "too_big"))
        );
    }

    /// A refused argument never reaches the setup: the router's refusal names the channel, the path and the code.
    #[test]
    fn steam_bottle_provision_refuses_a_bad_argument_with_the_invalid_args_marker() {
        assert_refused(
            native(
                steam_bottle_provision,
                vec![json!({ "bottleName": "a", "extra": 1 })],
            ),
            "steamBottleProvision",
            "0",
            "unrecognized_keys",
        );
        assert_refused(
            native(steam_bottle_provision, vec![json!({ "bottleName": "" })]),
            "steamBottleProvision",
            "0.bottleName",
            "too_small",
        );
    }

    /// Before the boot installed the contexts the setup answers `steambridge:not-ready`; installed over scripted no-op ports
    /// a valid call reaches the setup and answers its JSON (an unsafe name is refused by the setup's own guard; the default
    /// name with no CrossOver anywhere answers the `crossover-missing` code); once the quit began it answers
    /// `steambridge:shutting-down`.
    #[test]
    fn steam_bottle_provision_answers_the_setups_json_over_the_installed_contexts() {
        use gamelib_steambridge::bottled::BottledCtx;
        use gamelib_steambridge::session::SessionCtx;

        let _turn = crate::steambridge_dispatch::slot_turn();
        gamelib_steambridge::session::reset_for_test();
        gamelib_steambridge::bottled::reset_for_test();

        assert_eq!(
            native(steam_bottle_provision, vec![]),
            Ok(json!({ "status": "error", "error": "steambridge:not-ready" })),
            "before the boot"
        );

        let shutdown = Shutdown::new();
        gamelib_steambridge::session::install_for_test(Arc::new(SessionCtx::new(shutdown.clone())));
        gamelib_steambridge::bottled::install_for_test(Arc::new(BottledCtx::new(
            shutdown.clone(),
            PathBuf::from("/nonexistent-home"),
        )));

        let unsafe_name = native(steam_bottle_provision, vec![json!({ "bottleName": "a/b" })])
            .expect("the setup answers");
        assert_eq!(unsafe_name["status"], "error", "{unsafe_name}");
        assert_eq!(
            unsafe_name["error"], "Invalid bottle name: \"a/b\"",
            "{unsafe_name}"
        );

        let no_crossover =
            native(steam_bottle_provision, vec![json!({})]).expect("the setup answers");
        assert_eq!(no_crossover["status"], "error", "{no_crossover}");
        assert_eq!(
            no_crossover["errorCode"], "crossover-missing",
            "{no_crossover}"
        );

        shutdown.token().cancel();
        assert_eq!(
            native(steam_bottle_provision, vec![json!({})]),
            Ok(json!({ "status": "error", "error": "steambridge:shutting-down" })),
            "after the quit began"
        );

        gamelib_steambridge::session::reset_for_test();
        gamelib_steambridge::bottled::reset_for_test();
    }

    /// The Steam bottle's row held in memory, counting every accepted write, so a test can prove which polls heal the row.
    #[derive(Default)]
    struct MapConfig {
        row: std::sync::Mutex<std::collections::HashMap<String, Value>>,
        writes: std::sync::atomic::AtomicUsize,
        refuse_writes: bool,
    }

    impl MapConfig {
        fn with(entries: &[(&str, Value)]) -> Arc<MapConfig> {
            let config = MapConfig::default();
            for (key, value) in entries {
                config
                    .row
                    .lock()
                    .unwrap()
                    .insert((*key).to_string(), value.clone());
            }
            Arc::new(config)
        }

        fn writes(&self) -> usize {
            self.writes.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    impl gamelib_steambridge::bottled::BottleConfig for MapConfig {
        fn get(&self, key: &str) -> Option<Value> {
            self.row.lock().unwrap().get(key).cloned()
        }

        fn set(&self, key: &str, value: Value) -> Result<(), String> {
            if self.refuse_writes {
                return Err("refused".to_string());
            }
            self.writes
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.row.lock().unwrap().insert(key.to_string(), value);
            Ok(())
        }
    }

    /// The engines GameLib "detects", scripted.
    struct ScriptedEngines(Vec<Value>);

    impl gamelib_steambridge::bottled::DetectedEngines for ScriptedEngines {
        fn detected(&self) -> Vec<Value> {
            self.0.clone()
        }
    }

    /// A detection that blows up: it cannot vouch for anything.
    struct FailingEngines;

    impl gamelib_steambridge::bottled::DetectedEngines for FailingEngines {
        fn detected(&self) -> Vec<Value> {
            panic!("the detection failed")
        }
    }

    /// Installs a bottled context over `config` and `engines` (the caller holds the slot turn and resets after).
    fn install_bottled(
        shutdown: &Shutdown,
        config: &Arc<MapConfig>,
        engines: Arc<dyn gamelib_steambridge::bottled::DetectedEngines>,
    ) {
        install_bottled_at(shutdown, Path::new("/nonexistent-home"), config, engines);
    }

    /// [`install_bottled`] over a given user home (a real on-disk bottle for the readiness reads).
    fn install_bottled_at(
        shutdown: &Shutdown,
        home: &Path,
        config: &Arc<MapConfig>,
        engines: Arc<dyn gamelib_steambridge::bottled::DetectedEngines>,
    ) {
        gamelib_steambridge::bottled::install_for_test(Arc::new(
            gamelib_steambridge::bottled::BottledCtx::new(shutdown.clone(), home.to_path_buf())
                .with_config(config.clone())
                .with_engines(engines),
        ));
    }

    /// While the bottle is not ready `steamBottleStatus` answers `provisioned: false` whatever the row stores
    /// (G-96.3-4 / WR-07), the row's `bottleName` or the default, and no `loggedIn`; it writes nothing, takes no
    /// argument, and answers `steambridge:not-ready` before the boot.
    #[test]
    fn steam_bottle_status_answers_not_provisioned_and_writes_nothing_while_the_bottle_is_not_ready(
    ) {
        let _turn = crate::steambridge_dispatch::slot_turn();
        gamelib_steambridge::bottled::reset_for_test();
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Err("steambridge:not-ready".to_string())
        );

        let empty = MapConfig::with(&[]);
        install_bottled(&Shutdown::new(), &empty, Arc::new(ScriptedEngines(vec![])));
        let reply = native(steam_bottle_status, vec![]).expect("the row");
        assert_eq!(
            reply,
            json!({ "provisioned": false, "bottleName": "GameLibSteam" })
        );
        assert!(reply.get("loggedIn").is_none(), "{reply}");
        assert_eq!(
            empty.writes(),
            0,
            "a poll of a bottle that is not ready writes nothing"
        );

        let stored = MapConfig::with(&[
            ("provisioned", json!(true)),
            ("bottleName", json!("MySteam")),
        ]);
        install_bottled(&Shutdown::new(), &stored, Arc::new(ScriptedEngines(vec![])));
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "MySteam" })),
            "a stored true is not the answer while the bottle is not ready (G-96.3-4)"
        );
        // A stored `null` reads as missing, as the TypeScript's `??` did.
        let nulls = MapConfig::with(&[("provisioned", Value::Null), ("bottleName", Value::Null)]);
        install_bottled(&Shutdown::new(), &nulls, Arc::new(ScriptedEngines(vec![])));
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "GameLibSteam" }))
        );
        assert_eq!(stored.writes() + nulls.writes(), 0);

        assert_refused(
            native(steam_bottle_status, vec![json!("x")]),
            "steamBottleStatus",
            "(args)",
            "too_big",
        );
        gamelib_steambridge::bottled::reset_for_test();
    }

    /// A bottle on disk the way the setup leaves it: `cxbottle.conf`, and the bottled `steam.exe` only when asked.
    fn make_bottle(home: &Path, name: &str, with_steam_exe: bool) {
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(home, name);
        std::fs::create_dir_all(dir.join("drive_c/Program Files (x86)/Steam")).unwrap();
        std::fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        if with_steam_exe {
            std::fs::write(
                dir.join("drive_c/Program Files (x86)/Steam/steam.exe"),
                "MZ",
            )
            .unwrap();
        }
    }

    /// G-96.3-1 / WR-03, 96.3 review IN-10: `provisioned` is the bottle's readiness on disk and the poll answers it and
    /// writes nothing, so the setup screen's poll completes once SteamSetup.exe has finished without any stored flag.
    #[test]
    fn steam_bottle_status_derives_provisioned_from_readiness_and_writes_nothing() {
        let _turn = crate::steambridge_dispatch::slot_turn();
        gamelib_steambridge::bottled::reset_for_test();
        let home = gamelib_testutil::FakeHome::new("steam-bottle-status-");
        let engines = || -> Arc<dyn gamelib_steambridge::bottled::DetectedEngines> {
            Arc::new(ScriptedEngines(vec![]))
        };
        let stored = |config: &MapConfig| {
            gamelib_steambridge::bottled::BottleConfig::get(config, "provisioned")
        };

        // The installer is still running: `cxbottle.conf` but no `steam.exe`, so not ready and nothing written.
        make_bottle(home.root(), "GameLibSteam", false);
        let row = MapConfig::with(&[]);
        install_bottled_at(&Shutdown::new(), home.root(), &row, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "GameLibSteam" }))
        );
        assert_eq!(row.writes(), 0, "a half-made bottle writes nothing");

        // The installer finished: ready, and the empty row is left empty (IN-10).
        make_bottle(home.root(), "GameLibSteam", true);
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": true, "bottleName": "GameLibSteam" }))
        );
        assert_eq!(row.writes(), 0, "a ready poll writes nothing");
        assert_eq!(stored(&row), None);
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": true, "bottleName": "GameLibSteam" }))
        );
        assert_eq!(row.writes(), 0, "no write on the next poll either");

        // A stored `false` and a custom name: ready on disk by that name, the stored value left alone.
        make_bottle(home.root(), "MySteam", true);
        let custom = MapConfig::with(&[
            ("provisioned", json!(false)),
            ("bottleName", json!("MySteam")),
        ]);
        install_bottled_at(&Shutdown::new(), home.root(), &custom, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": true, "bottleName": "MySteam" }))
        );
        assert_eq!(custom.writes(), 0);
        assert_eq!(stored(&custom), Some(json!(false)));

        // A row that refuses writes answers the same, and nothing is attempted.
        let refusing = Arc::new(MapConfig {
            refuse_writes: true,
            ..MapConfig::default()
        });
        install_bottled_at(&Shutdown::new(), home.root(), &refusing, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": true, "bottleName": "GameLibSteam" }))
        );
        assert_eq!(refusing.writes(), 0, "a poll never attempts a write");
        assert_eq!(stored(&refusing), None);

        // An unsafe stored name is never ready (T-96.3-05).
        let unsafe_name = MapConfig::with(&[("bottleName", json!("a/b"))]);
        install_bottled_at(&Shutdown::new(), home.root(), &unsafe_name, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "a/b" }))
        );
        assert_eq!(unsafe_name.writes(), 0);

        gamelib_steambridge::bottled::reset_for_test();
    }

    /// Quick 261230-bsh: the reply carries `firstRun` while and after a setup ran, beside the unchanged `provisioned`.
    #[test]
    fn steam_bottle_status_carries_where_a_setup_stands() {
        use gamelib_steambridge::bottled::FirstRun;
        let _turn = crate::steambridge_dispatch::slot_turn();
        gamelib_steambridge::bottled::reset_for_test();
        let row = MapConfig::with(&[]);
        install_bottled(&Shutdown::new(), &row, Arc::new(ScriptedEngines(vec![])));
        let bottled = gamelib_steambridge::bottled::current().expect("installed");
        bottled.set_first_run(Some(FirstRun::Updating(Some(45))));
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({
                "provisioned": false,
                "bottleName": "GameLibSteam",
                "firstRun": { "phase": "updating", "percent": 45 }
            }))
        );
        assert_eq!(row.writes(), 0, "nothing is stored");
        gamelib_steambridge::bottled::reset_for_test();
    }

    /// 96.3 review IN-08 / IN-10: whatever the row stores under `provisioned` (a number, a string, `false`, `null` or
    /// nothing), a ready bottle answers `true` and the poll writes nothing; a stored `true` with the bottle absent
    /// answers `false` (WR-07).
    #[test]
    fn steam_bottle_status_ignores_any_stored_flag_and_writes_nothing() {
        let _turn = crate::steambridge_dispatch::slot_turn();
        gamelib_steambridge::bottled::reset_for_test();
        let home = gamelib_testutil::FakeHome::new("steam-bottle-ignores-");
        let engines = || -> Arc<dyn gamelib_steambridge::bottled::DetectedEngines> {
            Arc::new(ScriptedEngines(vec![]))
        };
        make_bottle(home.root(), "GameLibSteam", true);

        let vectors: [Option<Value>; 5] = [
            Some(json!(1)),
            Some(json!("true")),
            Some(json!(false)),
            Some(Value::Null),
            None,
        ];
        for vector in vectors {
            let row = match &vector {
                Some(v) => MapConfig::with(&[("provisioned", v.clone())]),
                None => MapConfig::with(&[]),
            };
            install_bottled_at(&Shutdown::new(), home.root(), &row, engines());
            assert_eq!(
                native(steam_bottle_status, vec![]),
                Ok(json!({ "provisioned": true, "bottleName": "GameLibSteam" })),
                "a ready bottle answers true whatever the row stores: {vector:?}"
            );
            assert_eq!(row.writes(), 0, "the poll writes nothing: {vector:?}");
        }

        // The bottle is gone: a stored `true` is not the answer, and nothing is written.
        std::fs::remove_dir_all(gamelib_steaminstall::bridge_facts::bottle_dir(
            home.root(),
            "GameLibSteam",
        ))
        .unwrap();
        let gone = MapConfig::with(&[("provisioned", json!(true))]);
        install_bottled_at(&Shutdown::new(), home.root(), &gone, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "GameLibSteam" }))
        );
        assert_eq!(gone.writes(), 0);

        gamelib_steambridge::bottled::reset_for_test();
    }

    /// G-96.3-4 / WR-07: a stored `true` is never the answer, so a removed, half-rebuilt or repointed bottle answers
    /// `false`, and (96.3 review IN-10) no poll writes the row at any step.
    #[test]
    fn steam_bottle_status_answers_false_once_the_bottle_is_gone_whatever_the_row_stores() {
        let _turn = crate::steambridge_dispatch::slot_turn();
        gamelib_steambridge::bottled::reset_for_test();
        let home = gamelib_testutil::FakeHome::new("steam-bottle-gone-");
        let engines = || -> Arc<dyn gamelib_steambridge::bottled::DetectedEngines> {
            Arc::new(ScriptedEngines(vec![]))
        };
        let stored = |config: &MapConfig| {
            gamelib_steambridge::bottled::BottleConfig::get(config, "provisioned")
        };

        // A completed setup: ready on disk, and the empty row stays empty.
        make_bottle(home.root(), "GameLibSteam", true);
        let row = MapConfig::with(&[]);
        install_bottled_at(&Shutdown::new(), home.root(), &row, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": true, "bottleName": "GameLibSteam" })),
            "the completed setup answers true"
        );
        assert_eq!(row.writes(), 0, "the completed setup writes nothing");
        assert_eq!(stored(&row), None);

        // The bottle is removed: the answer follows the disk.
        std::fs::remove_dir_all(gamelib_steaminstall::bridge_facts::bottle_dir(
            home.root(),
            "GameLibSteam",
        ))
        .unwrap();
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "GameLibSteam" })),
            "the removed bottle answers false"
        );
        assert_eq!(row.writes(), 0, "the removed bottle writes nothing");

        // A re-setup's first poll: the bottle is back with `cxbottle.conf` but no `steam.exe` yet.
        make_bottle(home.root(), "GameLibSteam", false);
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "GameLibSteam" })),
            "a re-setup's first poll answers false"
        );
        assert_eq!(row.writes(), 0, "a re-setup's first poll writes nothing");

        // The re-setup finished: ready again, still nothing written.
        make_bottle(home.root(), "GameLibSteam", true);
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": true, "bottleName": "GameLibSteam" })),
            "the finished re-setup answers true"
        );
        assert_eq!(row.writes(), 0, "the finished re-setup writes nothing");
        assert_eq!(stored(&row), None, "the flag is never written");

        // Repointed at a bottle that is not built: the stored true is not the answer.
        let repointed = MapConfig::with(&[
            ("provisioned", json!(true)),
            ("bottleName", json!("NotBuiltYet")),
        ]);
        install_bottled_at(&Shutdown::new(), home.root(), &repointed, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "NotBuiltYet" })),
            "a repointed, unbuilt bottle answers false"
        );
        assert_eq!(repointed.writes(), 0, "the repointed row writes nothing");

        // An unsafe stored name with a stored true is never ready (T-96.3-54).
        let unsafe_name =
            MapConfig::with(&[("provisioned", json!(true)), ("bottleName", json!("a/b"))]);
        install_bottled_at(&Shutdown::new(), home.root(), &unsafe_name, engines());
        assert_eq!(
            native(steam_bottle_status, vec![]),
            Ok(json!({ "provisioned": false, "bottleName": "a/b" })),
            "an unsafe name with a stored true answers false"
        );
        assert_eq!(unsafe_name.writes(), 0, "the unsafe row writes nothing");

        gamelib_steambridge::bottled::reset_for_test();
    }

    /// The TypeScript seam's shape checks and their error words, one case per row of `bridgeInstallForm.test.ts`'s persist
    /// block (a `null`, an absent argument aside, which the tuple refuses), then the zod's caps as argument refusals.
    #[test]
    fn persist_bottle_wine_version_decodes_with_the_typescript_words() {
        let word = |args: Vec<Value>| match decode_persist_wine(&args) {
            Ok(PersistPayload::Refused(word)) => word,
            other => panic!("expected a refusal word, got {other:?}"),
        };
        for payload in [Value::Null, json!("crossover"), json!(42), json!(true)] {
            assert_eq!(word(vec![payload]), "invalid-payload");
        }
        // An array is an object to the TypeScript, whose members are all `undefined`.
        assert_eq!(word(vec![json!([])]), "invalid-bin");
        assert_eq!(word(vec![json!({})]), "invalid-bin");
        let base = || json!({ "bin": "/x", "name": "X", "type": "crossover" });
        let with = |key: &str, value: Value| {
            let mut engine = base();
            engine[key] = value;
            vec![engine]
        };
        assert_eq!(word(with("bin", json!(""))), "invalid-bin");
        assert_eq!(word(with("bin", json!(7))), "invalid-bin");
        assert_eq!(word(with("name", json!(""))), "invalid-name");
        assert_eq!(word(with("name", Value::Null)), "invalid-name");
        assert_eq!(word(with("type", json!("evil"))), "invalid-type");
        assert_eq!(word(with("type", json!(1))), "invalid-type");
        assert_eq!(word(with("lib", json!(7))), "invalid-lib");
        assert_eq!(word(with("lib32", json!(7))), "invalid-lib32");
        assert_eq!(word(with("wineserver", json!(7))), "invalid-wineserver");

        // The order: bin before name before type before the paths.
        assert_eq!(
            word(vec![
                json!({ "bin": "", "name": "", "type": "evil", "lib": 1 })
            ]),
            "invalid-bin"
        );
        assert_eq!(
            word(vec![
                json!({ "bin": "/x", "name": "", "type": "evil", "lib": 1 })
            ]),
            "invalid-name"
        );

        // Every type the TypeScript knew, a toolkit engine included, and the null paths of the zod's `nullish`.
        for kind in ["wine", "proton", "crossover", "toolkit"] {
            assert!(matches!(
                decode_persist_wine(&with("type", json!(kind))),
                Ok(PersistPayload::Engine(_))
            ));
        }
        assert_eq!(
            decode_persist_wine(&[json!({
                "bin": "/x", "name": "X", "type": "crossover",
                "lib": null, "lib32": "/l32", "wineserver": null, "polluted": 1
            })]),
            Ok(PersistPayload::Engine(
                json!({ "bin": "/x", "name": "X", "type": "crossover", "lib32": "/l32" })
            )),
            "unknown and null members do not ride along"
        );

        assert_eq!(
            decode_persist_wine(&[]),
            Err(("(args)", "too_small")),
            "the tuple needs its engine"
        );
        assert_eq!(
            decode_persist_wine(&[base(), base()]),
            Err(("(args)", "too_big"))
        );
        assert_eq!(
            decode_persist_wine(&with("bin", json!("b".repeat(4097)))),
            Err(("0.bin", "too_big"))
        );
        assert_eq!(
            decode_persist_wine(&with("name", json!("n".repeat(1025)))),
            Err(("0.name", "too_big"))
        );
        assert_eq!(
            decode_persist_wine(&with("lib32", json!("l".repeat(4097)))),
            Err(("0.lib32", "too_big"))
        );
        assert!(decode_persist_wine(&with("name", json!("n".repeat(1024)))).is_ok());
    }

    /// The handler: a malformed engine answers its word and writes nothing; a well-formed one whose `bin` is not detected
    /// (an empty list, a detection that failed, the attacker's own literal) answers `unknown-bin` and writes nothing; a
    /// detected one stores the detected engine's own record, never the renderer's copy (96.3 review IN-03), and answers
    /// `done` (a toolkit engine included, the seam stays permissive); a refused write is a word; and before the boot and
    /// after the quit it answers their words.
    #[test]
    fn persist_bottle_wine_version_stores_the_detected_engines_own_record() {
        let _turn = crate::steambridge_dispatch::slot_turn();
        gamelib_steambridge::bottled::reset_for_test();
        let cx = json!({ "bin": "/opt/cx/bin/wine", "name": "CrossOver 24", "type": "crossover" });
        let gptk = json!({ "bin": "/gptk/wine", "name": "GPTK", "type": "toolkit" });
        let attacker =
            json!({ "bin": "/Users/x/Downloads/anything", "name": "X", "type": "crossover" });
        let persist = |engine: &Value| native(persist_bottle_wine_version, vec![engine.clone()]);
        let done = Ok(json!({ "status": "done" }));
        let error = |word: &str| Ok(json!({ "status": "error", "error": word }));

        assert_eq!(
            persist(&cx),
            error("steambridge:not-ready"),
            "before the boot"
        );

        let row = MapConfig::with(&[]);
        let shutdown = Shutdown::new();
        install_bottled(
            &shutdown,
            &row,
            Arc::new(ScriptedEngines(vec![cx.clone(), gptk.clone()])),
        );

        // Malformed: the word, and nothing written.
        assert_eq!(persist(&json!({})), error("invalid-bin"));
        assert_eq!(persist(&json!("crossover")), error("invalid-payload"));
        assert_eq!(
            persist(&json!({ "bin": "/x", "name": "", "type": "crossover" })),
            error("invalid-name")
        );
        assert_eq!(row.writes(), 0);

        // Well-shaped but not detected: provenance refuses it, declaring `crossover` buys no bypass.
        assert_eq!(persist(&attacker), error("unknown-bin"));
        assert_eq!(row.writes(), 0);

        // Detected: the detected record is stored; a renamed copy or an added `lib` never rides along (IN-03).
        let renamed = json!({
            "bin": "/opt/cx/bin/wine", "name": "Renamed", "type": "crossover", "lib": "/evil/lib"
        });
        assert_eq!(persist(&renamed), done);
        assert_eq!(
            gamelib_steambridge::bottled::BottleConfig::get(&*row, "wineVersion"),
            Some(cx.clone())
        );
        let polluted = json!({
            "bin": "/opt/cx/bin/wine", "name": "CrossOver 24", "type": "crossover",
            "lib": null, "polluted": "yes"
        });
        assert_eq!(persist(&polluted), done);
        assert_eq!(row.writes(), 2);
        assert_eq!(
            gamelib_steambridge::bottled::BottleConfig::get(&*row, "wineVersion"),
            Some(cx.clone())
        );
        assert_eq!(persist(&gptk), done, "a toolkit engine is accepted");
        assert_eq!(
            gamelib_steambridge::bottled::BottleConfig::get(&*row, "wineVersion"),
            Some(gptk)
        );

        // An empty detection list and a failing one vouch for nothing.
        let none = MapConfig::with(&[]);
        install_bottled(&shutdown, &none, Arc::new(ScriptedEngines(vec![])));
        assert_eq!(persist(&cx), error("unknown-bin"));
        install_bottled(&shutdown, &none, Arc::new(FailingEngines));
        assert_eq!(persist(&cx), error("unknown-bin"), "fails closed");
        assert_eq!(none.writes(), 0);

        // A row that refuses the write.
        let refusing = Arc::new(MapConfig {
            refuse_writes: true,
            ..MapConfig::default()
        });
        install_bottled(
            &shutdown,
            &refusing,
            Arc::new(ScriptedEngines(vec![cx.clone()])),
        );
        assert_eq!(persist(&cx), error("persist-failed"));

        // The quit began.
        shutdown.token().cancel();
        assert_eq!(persist(&cx), error("steambridge:shutting-down"));

        assert_refused(
            native(persist_bottle_wine_version, vec![]),
            "persistBottleWineVersion",
            "(args)",
            "too_small",
        );
        gamelib_steambridge::bottled::reset_for_test();
    }
}
