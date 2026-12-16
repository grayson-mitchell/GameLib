//! The shell's side of the Epic Games services (Phase 91, STO-01, D-12): the one [`LegendaryCtx`] and the
//! `rustInvoke` arms, `legendary_install` and `legendary_update` (91-19) and, from 91.1-12, the sign-in ones
//! (`legendary_login`, `legendary_logout`, `legendary_probe`, `legendary_is_logged_in`), over the Tauri-free
//! `gamelib-legendary` crate.
//!
//! D-12 (shell half): the TS download manager reaches the Rust install and update through two sidecar-only
//! `rustInvoke` channels (the D-12 shims, 91-20, are one typed `requestRustInvoke` call each), and the sign-in
//! handlers reach theirs the same way (91.1-12, D-10, D-11, D-25). The renderer never reaches them, and no native
//! channel is registered here (the Epic native channels are 91.1, D-22).
//!
//! The context holds the shell's real login window ([`humble_login::ShellLoginWindow`], installed by [`install`]), so the
//! Rust sign-out wipes the same cookies and storage the TS did. A unit test builds a context without one
//! ([`build_ctx`]), because a window needs an `AppHandle`.
//!
//! One `Arc<LegendaryCtx>` is built in `run_setup` right after the launch context is installed, over that same
//! `Arc<LaunchCtx>`: a runner call shares the launch context's abort table and shutdown token, so the TS abort
//! registry's forward to `launch_runner_abort` ends a Rust legendary run. Building it spawns nothing and waits on
//! nothing; [`install`] then starts one bounded boot task (91.1-15, [`boot`]: the `installed.json` watcher, the library
//! init and the Mac arch sweep) and returns at once. An op before [`install`] answers `<op>:not-ready`.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`), the app folder and tools path
//! (the launch context's engine paths, which are the ones `appPaths.ts` derives), the snap fact (`SNAP`, and under snap
//! `XDG_CONFIG_HOME`, both read once here in [`snap_config_home`]) and, per call, the runner host (the environment a
//! child inherits and the `PATH`, [`launch_dispatch::runner_host`]), which the sidecar must not send (T-88.1-14).
//!
//! T-28-04 / T-91-43: nothing here formats an argument into a log line or an error. A rejected call answers the fixed
//! `<op>:bad-args` literal, before and after the install, and the crate decodes the object strictly again.

use super::*;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use gamelib_engine::config::{self as engine_config, SettingsFacts};
use gamelib_engine::ctx::EngineCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_legendary::ctx::{
    GameSettingsSource, GameWineSettings, LegendaryCtx, LegendaryPaths, MacArchProbe,
    MacArchVerdict, Platform,
};
use gamelib_legendary::library as legendary_library;
use gamelib_legendary::runner::SeamFuture;
use gamelib_legendary::watch as legendary_watch;

use crate::ipc_contract::{
    LegendaryApplyMacArchArgs, LegendaryChangeInstallPathArgs, LegendaryClearCacheArgs,
    LegendaryExtraInfoArgs, LegendaryForceUninstallArgs, LegendaryGameInfoArgs,
    LegendaryGamesListArgs, LegendaryGetInstallInfoArgs, LegendaryImportArgs, LegendaryInstallArgs,
    LegendaryIsLoggedInArgs, LegendaryLaunchOptionsArgs, LegendaryLibraryInitArgs,
    LegendaryLibrarySnapshotArgs, LegendaryListUpdateableArgs, LegendaryLoginArgs,
    LegendaryLogoutArgs, LegendaryMoveInstallArgs, LegendaryProbeArgs, LegendaryRefreshArgs,
    LegendaryRefreshInstalledArgs, LegendaryRepairArgs, LegendarySyncSavesArgs,
    LegendaryUninstallArgs, LegendaryUpdateArgs,
};

/// The one context, set once by [`install`].
static LEGENDARY_CTX: OnceLock<Arc<LegendaryCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn legendary_ctx() -> Option<&'static Arc<LegendaryCtx>> {
    LEGENDARY_CTX.get()
}

/// The platform the crate is told about (it never asks the OS itself).
fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(target_os = "windows") {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

/// Where legendary's config lives under snap: `Some(<XDG_CONFIG_HOME>)` when `SNAP` is set and not empty (the TS
/// `Boolean(env.SNAP)`) and `XDG_CONFIG_HOME` names a folder, `None` otherwise. A snap with no `XDG_CONFIG_HOME` is
/// treated as no snap at all, so the layout and the crate's `LEGENDARY_CONFIG_PATH` rule agree (the TS threw on the
/// missing variable). The two values are read by [`install`]; this takes them so a test drives it.
fn snap_config_home(snap: Option<OsString>, xdg_config_home: Option<OsString>) -> Option<PathBuf> {
    let under_snap = snap.is_some_and(|value| !value.is_empty());
    xdg_config_home
        .filter(|home| under_snap && !home.is_empty())
        .map(PathBuf::from)
}

/// The per-game settings the Linux EOS prefix lookup reads (`getGame(app).getSettings()`: `winePrefix` and
/// `wineVersion.type`), answered by the engine crate's settings merge over the stored documents (91.1-07, D-24), so the
/// lookup reads real settings instead of `<op>:settings-unavailable`. A read is a few small file reads through the
/// StoreHost; nothing is cached, so a setting written a moment ago is seen.
struct EngineGameSettings {
    engine: Arc<EngineCtx>,
    facts: SettingsFacts,
}

impl GameSettingsSource for EngineGameSettings {
    fn wine_settings(&self, app_name: &str) -> Option<GameWineSettings> {
        let settings = engine_config::game_settings(&self.engine, &self.facts, app_name);
        Some(GameWineSettings {
            // `winePrefix` that is not a string is none.
            wine_prefix: settings
                .get("winePrefix")
                .and_then(Value::as_str)
                .map(str::to_string),
            // No `wineVersion` (or a null one): the TS reads `.type` of `undefined` and throws, so none.
            proton: match settings.get("wineVersion") {
                None | Some(Value::Null) => None,
                Some(wine) => Some(wine.get("type").and_then(Value::as_str) == Some("proton")),
            },
        })
    }

    /// The default Wine is the global `wineVersion` (the factory default when nothing is stored; `{}` on Windows, which is no proton).
    fn default_wine_is_proton(&self) -> Option<bool> {
        let global = engine_config::global_settings_merged(&self.engine, &self.facts);
        Some(
            global
                .get("wineVersion")
                .and_then(|wine| wine.get("type"))
                .and_then(Value::as_str)
                == Some("proton"),
        )
    }
}

/// What `getFactoryDefaults()` reads from process state the engine context does not carry: `isFlatpak` (the TS
/// `Boolean(env.FLATPAK_ID)`) and the Windows Steam fallback's base. `GAMELIB_STEAM_ROOT_DEFAULT` is left unset on
/// purpose: `wine_settings` reads only `winePrefix` and `wineVersion`, neither of which depends on the Steam root, and
/// discovering it here would be boot work for nothing.
pub(crate) fn settings_facts(env: &dyn Fn(&str) -> Option<String>) -> SettingsFacts {
    SettingsFacts {
        is_flatpak: env("FLATPAK_ID").is_some_and(|value| !value.is_empty()),
        steam_root_default: None,
        program_files_x86: env("PROGRAMFILES(X86)"),
    }
}

/// The Mac arch sweep's probe (91.1-15, carried from 91.1-14): the verdict of one installed native build, over
/// `lipo -archs` and then `file` on the build's Mach-O files, each tool spawned through `gamelib-proc` as a
/// `SpawnClass::Helper` and bounded by `gamelib_steampoll::mac_arch::PROBE_TIMEOUT` (5 s, the TS `PROBE_TIMEOUT_MS`).
/// The locator, the tools and the verdict table are the Steam path's (`gamelib_steampoll::mac_arch`), which is the same
/// code the TS `utils/macArch.ts` ran for both stores, so the two stores cannot disagree about a binary.
///
/// Total: a build with no Mach-O file, a tool that failed or timed out and a verdict table that cannot tell are all
/// `None`, and a failure is never a `32` (T-18-03-03). At most eight files are probed per title (the locator's cap), so a
/// title costs at most sixteen bounded spawns; the boot task wraps the whole sweep in [`BOOT_INIT_TIMEOUT`], and a
/// timed-out sweep drops the future, which kills the child in flight (`kill_on_drop`).
struct ShellMacArchProbe {
    runner: gamelib_proc::runner::ProcRunner,
}

impl ShellMacArchProbe {
    fn new() -> ShellMacArchProbe {
        ShellMacArchProbe {
            runner: gamelib_proc::runner::ProcRunner::helper("legendary-mac-arch"),
        }
    }
}

impl MacArchProbe for ShellMacArchProbe {
    fn verdict<'a>(
        &'a self,
        _app_name: &'a str,
        install_path: &'a str,
        executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>> {
        Box::pin(async move {
            let candidates = gamelib_steampoll::mac_arch::locate_macho_candidates(
                Path::new(install_path),
                executable,
            );
            // The union over the candidates, as `checkInstalledMacArch` takes it: any 64-bit slice wins.
            let mut archs: Vec<String> = Vec::new();
            for candidate in &candidates {
                archs.extend(
                    gamelib_steampoll::mac_arch::macho_archs(&self.runner, candidate).await,
                );
            }
            gamelib_steampoll::mac_arch::verdict_from_archs(&archs)
                .and_then(|verdict| MacArchVerdict::parse(verdict.as_str()))
        })
    }
}

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake home. Nothing
/// here spawns, connects or waits. The paths are the launch context's engine paths: `app_folder` and
/// `<app_folder>/tools`, as `deriveLegendaryPaths` takes them.
pub(crate) fn build_ctx(
    launch: Arc<LaunchCtx>,
    platform: Platform,
    snap_config_home: Option<PathBuf>,
) -> LegendaryCtx {
    let snap = snap_config_home.is_some();
    let paths = LegendaryPaths::derive(
        &launch.engine.paths.app_folder,
        &launch.engine.paths.tools_path,
        snap_config_home,
    );
    let settings = EngineGameSettings {
        engine: Arc::clone(&launch.engine),
        facts: settings_facts(&|key| std::env::var(key).ok()),
    };
    let ctx =
        LegendaryCtx::new(launch, paths, platform, snap).with_game_settings(Arc::new(settings));
    // Only a Mac has a native build to measure; elsewhere the sweep returns before it asks.
    if platform == Platform::Mac {
        ctx.with_mac_arch_probe(Arc::new(ShellMacArchProbe::new()))
    } else {
        ctx
    }
}

/// The whole boot init and Mac arch sweep must end inside this (shutdown contract rule 4: boot work is bounded). It is the
/// crate's one bound, [`legendary_library::LIBRARY_INIT_TIMEOUT`], shared with the sidecar-reachable
/// `legendary_library_init` op so the two routes cannot drift (G-91.1-4), and it sits under the sidecar's 60 s cap. Both
/// halves read files; the sweep spawns `lipo` and `file` one at a time. It covers a library of twenty titles probed at
/// their usual few milliseconds with room to spare, and a slower disk or a hung tool loses only the sweep, which starts
/// over next boot (a title without a recorded verdict is probed again).
const BOOT_INIT_TIMEOUT: Duration = legendary_library::LIBRARY_INIT_TIMEOUT;

/// The registrant the boot task holds while it runs.
const BOOT_REGISTRANT: &str = "legendary-boot-init";

/// The boot work: arm the `installed.json` watcher, then run `library::init_and_sweep` under [`BOOT_INIT_TIMEOUT`] and
/// the shutdown token. The watcher is armed first so that a change legendary makes while the init runs is still seen
/// (it costs one idempotent refresh at worst); it holds its own registrant and ends on the token. A signed-out user
/// costs two directory reads: the init spawns no legendary process (the runner is never asked), and the sweep only
/// asks the probe, which spawns only for an installed native Mac title.
///
/// The TS watcher keeps running until 91.2 deletes it, so a change in 91.1 may refresh twice; a refresh of an
/// unchanged state sends no frame.
async fn boot(ctx: Arc<LegendaryCtx>, shutdown: gamelib_core::shutdown::Shutdown) {
    let _registrant = shutdown.register(BOOT_REGISTRANT);
    let _watcher = legendary_watch::start(Arc::clone(&ctx), shutdown.clone());
    if !legendary_library::init_and_sweep_bounded(&ctx, BOOT_INIT_TIMEOUT).await {
        shell_eprintln!(
            "[shell] legendary: the boot library init and Mac arch sweep did not finish in {}s; the rest waits for the next boot",
            BOOT_INIT_TIMEOUT.as_secs()
        );
    }
}

/// Starts [`boot`] on the shell's async runtime and returns at once. The handle ends when the init does (the watcher
/// it armed keeps running until the token is cancelled).
fn start_boot(
    ctx: Arc<LegendaryCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
) -> tauri::async_runtime::JoinHandle<()> {
    tauri::async_runtime::spawn(boot(ctx, shutdown))
}

/// Builds the one context and stores it. Called from `run_setup` after the launch context is installed; without one
/// there is nothing to build over and every legendary channel keeps answering not-ready. A second call is ignored (the
/// first context stays). The context carries the shell's login window (91.1-12, D-10): the sign-out's storage and cookie
/// steps drive it, and without one a wipe step fails at its start.
pub(crate) fn install(app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    let ctx = build_ctx(
        Arc::clone(launch),
        platform(),
        snap_config_home(
            std::env::var_os("SNAP"),
            std::env::var_os("XDG_CONFIG_HOME"),
        ),
    )
    .with_login_window(Arc::new(humble_login::ShellLoginWindow::new(app.clone())))
    // 91.2-36 (WR-30): the boot sweep runs before the sidecar exists, so its 32-bit verdict frames wait for READY.
    .with_sidecar_frames_held();
    let ctx = Arc::new(ctx);
    if LEGENDARY_CTX.set(Arc::clone(&ctx)).is_err() {
        // A second call keeps the first context, and its boot task.
        return;
    }
    // 91.1-15 (D-17): the Rust library follows legendary's files from boot on. Returns at once; the work is bounded.
    drop(start_boot(ctx, gamelib_core::shutdown::global().clone()));
}

/// The ops that change the Epic library state, so queue a mirror frame when they do (91.2-05, research Pitfall 1). Each replies
/// only after the mirror writer has handed its frames to the sidecar ([`wait_for_mirror_frames`]), so a reader that awaits one of
/// these and then reads the mirror sees the library after the op, never before it.
const LIBRARY_CHANGING_OPS: &[&str] = &[
    "legendary_install",
    "legendary_update",
    "legendary_uninstall",
    "legendary_force_uninstall",
    "legendary_import",
    "legendary_move_install",
    "legendary_change_install_path",
    "legendary_repair",
    "legendary_refresh",
    "legendary_refresh_installed",
    "legendary_apply_mac_arch",
    "legendary_default_save_path",
];

/// The longest a reply waits for the mirror writer to go idle. The writer sends to the sidecar's stdin; a stalled pipe must not
/// withhold an op's own result, so past this the reply goes out and one fixed warning line says so.
const MIRROR_REPLY_BOUND: Duration = Duration::from_secs(2);

/// Before a library-changing op replies, waits (bounded by [`MIRROR_REPLY_BOUND`]) until every frame queued so far is out, so the
/// frame reaches the sidecar ahead of the reply on the one ordered pipe. Reads and every other op do not wait. When the writer
/// does not go idle in time the reply is still sent, with a fixed line: no title, path or argument.
pub(crate) fn wait_for_mirror_frames(ctx: &LegendaryCtx, op: &str) {
    if !LIBRARY_CHANGING_OPS.contains(&op) {
        return;
    }
    if !gamelib_legendary::mirror::wait_idle(ctx, MIRROR_REPLY_BOUND) {
        ctx.log(
            gamelib_log::Level::Warning,
            "legendary library mirror: reply sent before the writer went idle",
        );
    }
}

/// Runs one op over `[...leading, host]`: `leading` is the call object the sidecar sent (and the shell completed), none for
/// an op that takes only the host. These arms run on the dispatcher's worker thread for this one request, never inside a
/// runtime (every `rustInvoke` runs on its own spawned thread, so a long install never holds the reader or another call),
/// so the crate's own `dispatch_sync` drives the op there. `host` is the shell's own facts, taken only once the context
/// is there.
fn dispatch_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    op: &'static str,
    not_ready: &'static str,
    leading: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    dispatch_over_with(ctx, op, not_ready, || leading.to_vec(), host)
}

/// [`dispatch_over`] for an op whose leading values the shell completes with facts of its own (the OS user): `leading` runs only
/// once the context is there, as `host` does.
fn dispatch_over_with(
    ctx: Option<&Arc<LegendaryCtx>>,
    op: &'static str,
    not_ready: &'static str,
    leading: impl FnOnce() -> Vec<Value>,
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    let ctx = ctx.ok_or_else(|| not_ready.to_string())?;
    let mut args = leading();
    args.push(host());
    let answer = gamelib_legendary::dispatch_sync(op, &args, ctx);
    wait_for_mirror_frames(ctx, op);
    answer
}

/// The body of the `legendary_install` arm over a given context and host: the generated decode (one object with the
/// four fields) and an arity check first, so a bad call is rejected with the same fixed literal before and after the
/// install and never echoes the sidecar's value, then the crate over `[call, host]`, which decodes the object strictly
/// again and holds the values to what legendary may be handed.
pub(crate) fn rpc_legendary_install_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    LegendaryInstallArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("legendary_install:bad-args".to_string());
    }
    dispatch_over(
        ctx,
        "legendary_install",
        "legendary_install:not-ready",
        &args[..1],
        host,
    )
}

/// The body of the `legendary_update` arm over a given context and host, as [`rpc_legendary_install_over`].
pub(crate) fn rpc_legendary_update_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    LegendaryUpdateArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("legendary_update:bad-args".to_string());
    }
    dispatch_over(
        ctx,
        "legendary_update",
        "legendary_update:not-ready",
        &args[..1],
        host,
    )
}

/// The `legendary_install` `rustInvoke` arm (91-19, D-12): `legendary install` for one Epic title, run to its end and
/// answered as `{ status: 'done' | 'error' | 'abort', error? }`. Progress reaches the renderer as `progressUpdate` and
/// the sidecar as a `legendaryProgress` frame, written to the sidecar's stdin from this thread before the arm returns, so
/// it arrives ahead of the reply on the one ordered pipe. The shell appends the runner host. An install runs as long as
/// its download, so the sidecar lists the channel as unbounded (`UNBOUNDED_RUST_CHANNELS`); the app name's abort id,
/// `launch_runner_abort`, the crate's `guarded` registrant and the shutdown token end it.
pub(crate) fn rpc_legendary_install(args: &[Value]) -> Result<Value, String> {
    rpc_legendary_install_over(legendary_ctx(), args, launch_dispatch::runner_host)
}

/// The `legendary_update` `rustInvoke` arm (91-19, D-12): `legendary update` for one installed Epic title, answered as
/// `{ status: 'done' | 'error' }`. Unbounded, ended and appended to as [`rpc_legendary_install`].
pub(crate) fn rpc_legendary_update(args: &[Value]) -> Result<Value, String> {
    rpc_legendary_update_over(legendary_ctx(), args, launch_dispatch::runner_host)
}

/// The body of the `legendary_logout` arm over a given context and host: no argument (the generated decode and an arity check,
/// so a stray argument is the fixed `legendary_logout:bad-args`), then the crate over `[host]`. Answers `null` on a clean
/// sign-out, and the crate's fixed text when credentials or session cookies may remain (`credentials-remain`, a cookie step's
/// word, `cancelled`): the sidecar's handler rethrows it, so sign-out never reports success with Epic data left (T-91.1-26).
pub(crate) fn rpc_legendary_logout_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    LegendaryLogoutArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("legendary_logout:bad-args".to_string());
    }
    dispatch_over(
        ctx,
        "legendary_logout",
        "legendary_logout:not-ready",
        &[],
        host,
    )
}

/// The `legendary_logout` `rustInvoke` arm (91.1-12, D-10): `legendary auth --delete`, the storage and cookie wipe through the
/// shell's login window, and the credential cleanup, answered as `null` or an error text. The wipe waits on the login window
/// and the network, so the sidecar lists the channel as unbounded (`UNBOUNDED_RUST_CHANNELS`); the app shutdown ends it (the
/// crate holds its own `legendary-logout` registrant). The shell appends the runner host.
pub(crate) fn rpc_legendary_logout(args: &[Value]) -> Result<Value, String> {
    rpc_legendary_logout_over(legendary_ctx(), args, launch_dispatch::runner_host)
}

/// The OS user name the stored Epic account carries (`os.userInfo().username`, which the TS read in `getUserInfo`): on Unix the
/// passwd entry of the effective user (libuv's `uv_os_get_passwd` does the same), falling back to `USER` and `LOGNAME`; on Windows
/// `USERNAME`. Empty when none can be found: the account is still stored, only its `user` field is empty. Read once per login,
/// never logged.
pub(crate) fn os_user_name() -> String {
    #[cfg(unix)]
    {
        if let Some(name) = passwd_user_name() {
            return name;
        }
        ["USER", "LOGNAME"]
            .iter()
            .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
            .unwrap_or_default()
    }
    #[cfg(not(unix))]
    {
        std::env::var("USERNAME").unwrap_or_default()
    }
}

/// The login name of the effective user from the passwd database, `None` when the lookup fails.
#[cfg(unix)]
fn passwd_user_name() -> Option<String> {
    // SAFETY: `getpwuid_r` fills `pwd` from `buf`; `pw_name` points into `buf`, which outlives the copy made below, and `result`
    // is checked for null before `pwd` is read.
    unsafe {
        let uid = libc::geteuid();
        let mut size = 1024usize;
        loop {
            let mut pwd: libc::passwd = std::mem::zeroed();
            let mut result: *mut libc::passwd = std::ptr::null_mut();
            let mut buf: Vec<libc::c_char> = vec![0; size];
            let status = libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut result);
            if status == libc::ERANGE && size < 64 * 1024 {
                size *= 2;
                continue;
            }
            if status != 0 || result.is_null() || pwd.pw_name.is_null() {
                return None;
            }
            let name = std::ffi::CStr::from_ptr(pwd.pw_name)
                .to_string_lossy()
                .into_owned();
            return if name.is_empty() { None } else { Some(name) };
        }
    }
}

/// The longest exchange code the arm hands legendary (T-91.1-25): Epic issues 32 hex characters, so 512 bytes is generous and a
/// value beyond it is not a code. The generated contract carries no string bounds, so the cap is held here.
const LOGIN_CODE_MAX_BYTES: usize = 512;

/// The body of the `legendary_login` arm over a given context, OS user and host: the generated decode (one string, the exchange
/// code) and an arity check first, so a bad call is the fixed `legendary_login:bad-args` and never echoes the code, then the crate
/// over `[{ code, osUser }, host]`. The OS user and the host are the shell's own facts, read only once the context is there.
/// Answers `{ status: "done" | "failed", data }`, `data` the account or `null` (where the TS answered `undefined`). An empty code
/// answers `failed` without a runner call; the code never reaches a log line, an answer or an error.
pub(crate) fn rpc_legendary_login_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    args: &[Value],
    os_user: impl FnOnce() -> String,
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    let decoded = LegendaryLoginArgs::from_args(args)?;
    if args.len() != 1 || decoded.code.len() > LOGIN_CODE_MAX_BYTES {
        return Err("legendary_login:bad-args".to_string());
    }
    dispatch_over_with(
        ctx,
        "legendary_login",
        "legendary_login:not-ready",
        || vec![serde_json::json!({ "code": decoded.code, "osUser": os_user() })],
        host,
    )
}

/// The body of the `legendary_probe` arm: no argument, then the crate over `[host]`. Answers `"healthy"`, `"expired"` or
/// `"unknown"` (never an error: a run that could not start is `"unknown"`).
pub(crate) fn rpc_legendary_probe_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    LegendaryProbeArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("legendary_probe:bad-args".to_string());
    }
    dispatch_over(
        ctx,
        "legendary_probe",
        "legendary_probe:not-ready",
        &[],
        host,
    )
}

/// The body of the `legendary_is_logged_in` arm: no argument and, unlike the runner ops, no host (the answer is whether legendary's
/// `user.json` exists). Answers a boolean.
pub(crate) fn rpc_legendary_is_logged_in_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    args: &[Value],
) -> Result<Value, String> {
    LegendaryIsLoggedInArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("legendary_is_logged_in:bad-args".to_string());
    }
    let ctx = ctx.ok_or_else(|| "legendary_is_logged_in:not-ready".to_string())?;
    gamelib_legendary::dispatch_sync("legendary_is_logged_in", &[], ctx)
}

/// The `legendary_login` `rustInvoke` arm (91.1-12, D-11): `legendary auth --code <code>`, then the expiry flag cleared and the
/// account read and stored, answered as `{ status, data }`. The sidecar's handler notes the sign-in (D-25). The call can run as long
/// as legendary's own network exchange, which the TS it replaces did not bound either, so the sidecar lists the channel as unbounded
/// (`UNBOUNDED_RUST_CHANNELS`): a 60 s cut-off would report a failed sign-in for an account that then signs in. The abort id
/// `legendary-login` and the shutdown token end it. The shell appends the OS user and the runner host.
pub(crate) fn rpc_legendary_login(args: &[Value]) -> Result<Value, String> {
    rpc_legendary_login_over(
        legendary_ctx(),
        args,
        os_user_name,
        launch_dispatch::runner_host,
    )
}

/// The `legendary_probe` `rustInvoke` arm (91.1-12): `legendary status --json` under the abort id `signin-probe-legendary`,
/// classified in Rust. Bounded: the sidecar's probe bound (45 s) ends the run by its abort id before the generic 60 s cap.
pub(crate) fn rpc_legendary_probe(args: &[Value]) -> Result<Value, String> {
    rpc_legendary_probe_over(legendary_ctx(), args, launch_dispatch::runner_host)
}

/// The `legendary_is_logged_in` `rustInvoke` arm (91.1-12): whether legendary's `user.json` exists. One file existence check, so
/// bounded.
pub(crate) fn rpc_legendary_is_logged_in(args: &[Value]) -> Result<Value, String> {
    rpc_legendary_is_logged_in_over(legendary_ctx(), args)
}

/// The body of the `legendary_library_snapshot` arm: no argument (the generated decode and an arity check, so a stray argument is
/// the fixed `legendary_library_snapshot:bad-args`, never echoed), then the crate. Answers `{ rev, allGames, games, installed }`, the
/// whole Rust library state at one `rev`. A read of memory under the library lock: no runner, no network, no host.
pub(crate) fn rpc_legendary_library_snapshot_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    args: &[Value],
) -> Result<Value, String> {
    LegendaryLibrarySnapshotArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("legendary_library_snapshot:bad-args".to_string());
    }
    let ctx = ctx.ok_or_else(|| "legendary_library_snapshot:not-ready".to_string())?;
    gamelib_legendary::dispatch_sync("legendary_library_snapshot", &[], ctx)
}

/// The `legendary_library_snapshot` `rustInvoke` arm (91.1-17, D-23): the sidecar's boot pull of its read-only Epic library mirror.
/// Bounded (it reads memory), and the sidecar races it against its own 5 s bound besides.
pub(crate) fn rpc_legendary_library_snapshot(args: &[Value]) -> Result<Value, String> {
    rpc_legendary_library_snapshot_over(legendary_ctx(), args)
}

/// The generated decode of the generic arms' own channels (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no generated
/// decode here is not a generic arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "legendary_games_list" => LegendaryGamesListArgs::from_args(args).map(|_| ()),
        "legendary_repair" => LegendaryRepairArgs::from_args(args).map(|_| ()),
        "legendary_uninstall" => LegendaryUninstallArgs::from_args(args).map(|_| ()),
        "legendary_move_install" => LegendaryMoveInstallArgs::from_args(args).map(|_| ()),
        "legendary_import" => LegendaryImportArgs::from_args(args).map(|_| ()),
        "legendary_sync_saves" => LegendarySyncSavesArgs::from_args(args).map(|_| ()),
        "legendary_clear_cache" => LegendaryClearCacheArgs::from_args(args).map(|_| ()),
        "legendary_cleanup" => LegendaryCleanupArgs::from_args(args).map(|_| ()),
        "legendary_change_install_path" => {
            LegendaryChangeInstallPathArgs::from_args(args).map(|_| ())
        }
        "legendary_apply_mac_arch" => LegendaryApplyMacArchArgs::from_args(args).map(|_| ()),
        "legendary_force_uninstall" => LegendaryForceUninstallArgs::from_args(args).map(|_| ()),
        "legendary_library_init" => LegendaryLibraryInitArgs::from_args(args).map(|_| ()),
        "legendary_refresh" => LegendaryRefreshArgs::from_args(args).map(|_| ()),
        "legendary_refresh_installed" => LegendaryRefreshInstalledArgs::from_args(args).map(|_| ()),
        "legendary_game_info" => LegendaryGameInfoArgs::from_args(args).map(|_| ()),
        "legendary_get_install_info" => LegendaryGetInstallInfoArgs::from_args(args).map(|_| ()),
        "legendary_list_updateable" => LegendaryListUpdateableArgs::from_args(args).map(|_| ()),
        "legendary_launch_options" => LegendaryLaunchOptionsArgs::from_args(args).map(|_| ()),
        "legendary_extra_info" => LegendaryExtraInfoArgs::from_args(args).map(|_| ()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The body of the generic legendary arms over a given context and host: `op` is the op the arm names (a string literal the
/// parity test holds equal to the arm's own name), `args` are what the sidecar sent. The generated decode runs first, then the
/// shell appends the runner host (the environment and `PATH`, its own facts, T-88.1-14) only for the ops in the crate's
/// `RUNNER_HOST_OPS`, and only once the context is there; a sidecar that sends a host of its own makes the argument list one too
/// long, so the crate's strict decode answers the fixed `<op>:bad-args` (never echoing the value).
pub(crate) fn rpc_legendary_op_over(
    ctx: Option<&Arc<LegendaryCtx>>,
    op: &'static str,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    let mut call = args.to_vec();
    if gamelib_legendary::RUNNER_HOST_OPS.contains(&op) {
        call.push(host());
    }
    let answer = gamelib_legendary::dispatch_sync(op, &call, ctx);
    wait_for_mirror_frames(ctx, op);
    answer
}

/// The generic legendary `rustInvoke` arms (91.1-23, RESEARCH Pattern 5): one shared body for every op the 91.2 thin stub calls,
/// each arm of the router naming its own op. The ops that run legendary to its end (repair, uninstall, move_install, import,
/// sync_saves, change_install_path) are unbounded on the sidecar (`UNBOUNDED_RUST_CHANNELS`).
pub(crate) fn rpc_legendary_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_legendary_op_over(legendary_ctx(), op, args, launch_dispatch::runner_host)
}

/// Sidecar READY (91.1-17, carry-forward from 91.1-14): queues one full mirror frame at the library's current `rev`, because every
/// frame sent before the sidecar existed was dropped. Does nothing without a context. Never blocks: the mirror's writer thread sends
/// it, through the context's `EngineUi` (the shell's `ShellEngineUi`, whose `send_to_sidecar` writes the sidecar's stdin).
pub(crate) fn on_sidecar_ready_legendary() {
    on_sidecar_ready_legendary_over(legendary_ctx());
}

/// [`on_sidecar_ready_legendary`] over a given context.
pub(crate) fn on_sidecar_ready_legendary_over(ctx: Option<&Arc<LegendaryCtx>>) {
    if let Some(ctx) = ctx {
        gamelib_legendary::mirror::resend_full(ctx);
        // 91.2-36 (WR-30): the frames the boot sweep held for the sidecar go out from their own thread (never this reader
        // thread); nothing waits on it.
        drop(gamelib_legendary::library::release_held_sidecar_frames(ctx));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
    use gamelib_engine::sinks::EngineUi;
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
    use gamelib_launch::runner::stream::OutputSink;
    use gamelib_legendary::runner::{LegendaryRunner, SeamFuture};
    use gamelib_legendary::testing::{
        golden_dir, load_transcript_named, Chunk, Pipe, RunnerScriptStep, ScriptedEpicStatus,
        ScriptedRunner, Transcript,
    };
    use gamelib_legendary::{library, stores};
    use gamelib_store::host::StoreHost;
    use gamelib_store::json;
    use gamelib_testutil::FakeHome;
    use gamelib_wine::ctx::WineCtx;
    use serde_json::{json, Map};

    /// The title of the committed `flows--install--capture-title-plain` golden (the tracer of 91-14).
    const APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";

    /// A launch context over a fake home, built as the 91-14 replay builds its own (a Mac host, online).
    pub(crate) fn launch_over(root: &Path) -> Arc<LaunchCtx> {
        launch_over_with(root, None)
    }

    /// [`launch_over`] with the engine context's UI, when given.
    pub(crate) fn launch_over_with(root: &Path, ui: Option<Arc<dyn EngineUi>>) -> Arc<LaunchCtx> {
        launch_over_with_emitter(root, ui, None)
    }

    /// [`launch_over_with`] with the engine context's frontend emitter too (92.3-13: a test reads the renderer pushes).
    pub(crate) fn launch_over_with_emitter(
        root: &Path,
        ui: Option<Arc<dyn EngineUi>>,
        emitter: Option<Arc<dyn gamelib_core::emitter::FrontendEmitter>>,
    ) -> Arc<LaunchCtx> {
        let mut engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Mac,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_online(true);
        if let Some(ui) = ui {
            engine = engine.with_ui(ui);
        }
        if let Some(emitter) = emitter {
            engine = engine.with_emitter(emitter);
        }
        let engine = Arc::new(engine);
        let knownfix = Arc::new(KnownFixCtx::new(
            Arc::clone(&engine),
            None,
            "https://relay.test",
            "1.2.3",
        ));
        let wine = Arc::new(WineCtx::new(Arc::clone(&engine), root.join("runtimes")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Mac,
            InfoPaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                temp: root.join("temp"),
                public_dir: None,
            },
            "0.0.0".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
    }

    /// Records the host of every call and answers through the crate's scripted runner (which ignores the host).
    struct HostRecordingRunner {
        inner: Arc<ScriptedRunner>,
        hosts: Mutex<Vec<RunnerHost>>,
    }

    impl LegendaryRunner for HostRecordingRunner {
        fn run<'a>(
            &'a self,
            args: RunnerCallArgs,
            host: &'a RunnerHost,
            sink: Arc<dyn OutputSink>,
        ) -> SeamFuture<'a, ExecResult> {
            self.hosts.lock().unwrap().push(host.clone());
            self.inner.run(args, host, sink)
        }
    }

    fn copy_tree(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy_tree(&entry.path(), &target);
            } else {
                std::fs::copy(entry.path(), &target).unwrap();
            }
        }
    }

    /// A context over a fake home with the tracer's seed and install info, a scripted install that replays the
    /// committed transcript, and a runner that records the host it is handed.
    fn scripted_ctx(home: &FakeHome) -> (Arc<LegendaryCtx>, Arc<HostRecordingRunner>) {
        let root = home.root().to_path_buf();
        std::fs::write(
            root.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
        let scripted = ScriptedRunner::new(
            vec![RunnerScriptStep::for_subcommand(
                "install",
                "install-capture-title",
            )],
            Vec::new(),
        );
        let recording = Arc::new(HostRecordingRunner {
            inner: scripted,
            hosts: Mutex::new(Vec::new()),
        });
        let ctx = build_ctx(launch_over(&root), Platform::Mac, None)
            .with_runner(recording.clone())
            .with_epic_status(ScriptedEpicStatus::new(false));
        copy_tree(
            &golden_dir("flows").join("seed").join("game"),
            &ctx.paths.config_dir,
        );
        let info_text: String = load_transcript_named("info-json-installed")
            .chunks
            .iter()
            .filter(|c| c.pipe == Pipe::Stdout)
            .map(|c| c.text.as_str())
            .collect();
        stores::set_install_info(&ctx, APP, json::parse(info_text.as_bytes()).unwrap())
            .expect("the install info cache is writable");
        library::init(&ctx);
        (Arc::new(ctx), recording)
    }

    fn valid_install(home: &FakeHome) -> Value {
        json!({
            "appName": APP,
            "path": home.root().join("home").join("Games").to_string_lossy(),
            "platformToInstall": "Windows",
        })
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    /// A context that no op can run over: built over the fake home, scripted with nothing.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<LegendaryCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux, None))
    }

    #[test]
    fn legendary_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("legendary-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-app-name-9f3";
        let cases: Vec<(&str, Vec<Value>)> = vec![
            ("no argument", vec![]),
            ("a string", vec![json!(secret)]),
            (
                "a missing field",
                vec![json!({ "appName": secret, "path": "/x" })],
            ),
            (
                "a mistyped field",
                vec![json!({ "appName": secret, "path": 4, "platformToInstall": "Mac" })],
            ),
            (
                "two arguments",
                vec![
                    json!({ "appName": secret, "path": "/x", "platformToInstall": "Mac" }),
                    json!(secret),
                ],
            ),
        ];
        for (label, args) in &cases {
            for ctx in [None, Some(&installed)] {
                let err = rpc_legendary_install_over(ctx, args, host).unwrap_err();
                assert_eq!(err, "legendary_install:bad-args", "{label}");
                assert!(
                    !err.contains(secret),
                    "{label}: the answer echoed the input"
                );
            }
        }
        let update_cases: Vec<(&str, Vec<Value>)> = vec![
            ("no argument", vec![]),
            ("a number", vec![json!(secret.len())]),
            (
                "two arguments",
                vec![json!({ "appName": secret }), json!(secret)],
            ),
        ];
        for (label, args) in &update_cases {
            for ctx in [None, Some(&installed)] {
                let err = rpc_legendary_update_over(ctx, args, host).unwrap_err();
                assert_eq!(err, "legendary_update:bad-args", "{label}");
                assert!(
                    !err.contains(secret),
                    "{label}: the answer echoed the input"
                );
            }
        }
    }

    #[test]
    fn legendary_dispatch_a_value_the_crate_refuses_answers_the_crates_fixed_text_without_echo() {
        let home = FakeHome::new("legendary-shell-crate-refusal-");
        let ctx = bare_ctx(&home);
        let secret = "-SECRET-option-looking";
        // Well-formed for the generated decode, refused by the crate: an app name legendary would read as an option.
        let err = rpc_legendary_install_over(
            Some(&ctx),
            &[json!({ "appName": secret, "path": "/x", "platformToInstall": "Mac" })],
            host,
        )
        .unwrap_err();
        assert_eq!(err, "legendary_install:bad-args");
        let err = rpc_legendary_update_over(Some(&ctx), &[json!({ "appName": secret })], host)
            .unwrap_err();
        assert_eq!(err, "legendary_update:bad-args");
        // An unknown key passes the generated decode (it checks the fields it reads) and is refused by the crate's strict
        // decode, so it is `bad-args` once the context is there (before it, the call is not ready), and echoes nothing.
        let err = rpc_legendary_install_over(
            Some(&ctx),
            &[json!({ "appName": "x", "path": "/x", "platformToInstall": "Mac", "extra": secret })],
            host,
        )
        .unwrap_err();
        assert_eq!(err, "legendary_install:bad-args");
        let err = rpc_legendary_update_over(
            Some(&ctx),
            &[json!({ "appName": "x", "extra": secret })],
            host,
        )
        .unwrap_err();
        assert_eq!(err, "legendary_update:bad-args");
    }

    #[test]
    fn legendary_dispatch_an_op_before_install_answers_not_ready() {
        let valid_install = json!({ "appName": APP, "path": "/x", "platformToInstall": "Windows" });
        assert_eq!(
            rpc_legendary_install_over(None, std::slice::from_ref(&valid_install), host)
                .unwrap_err(),
            "legendary_install:not-ready"
        );
        assert_eq!(
            rpc_legendary_update_over(None, &[json!({ "appName": APP })], host).unwrap_err(),
            "legendary_update:not-ready"
        );
        // The real arms read the process-wide context, which no unit test installs.
        assert!(legendary_ctx().is_none());
        assert_eq!(
            rpc_legendary_install(&[valid_install]).unwrap_err(),
            "legendary_install:not-ready"
        );
        assert_eq!(
            rpc_legendary_update(&[json!({ "appName": APP })]).unwrap_err(),
            "legendary_update:not-ready"
        );
    }

    #[test]
    fn legendary_dispatch_the_host_is_taken_only_once_the_context_is_there() {
        let taken = std::cell::Cell::new(false);
        let _ = rpc_legendary_install_over(
            None,
            &[json!({ "appName": APP, "path": "/x", "platformToInstall": "Windows" })],
            || {
                taken.set(true);
                host()
            },
        );
        assert!(
            !taken.get(),
            "the shell read its environment for a call that could not run"
        );
    }

    #[test]
    fn legendary_dispatch_install_over_a_scripted_runner_answers_done_and_the_runner_saw_the_host()
    {
        let home = FakeHome::new("legendary-shell-install-");
        let (ctx, recording) = scripted_ctx(&home);
        let answer = rpc_legendary_install_over(Some(&ctx), &[valid_install(&home)], host).unwrap();
        assert_eq!(answer, json!({ "status": "done" }));
        let hosts = recording.hosts.lock().unwrap();
        assert!(!hosts.is_empty(), "the install ran no legendary command");
        for seen in hosts.iter() {
            assert_eq!(seen.path, "/host/bin", "the shell's PATH was not appended");
            assert_eq!(
                seen.env.get("GAMELIB_TEST").map(String::as_str),
                Some("1"),
                "the shell's environment was not appended"
            );
        }
        // The call that ran was the install, under the app name's abort id.
        let calls = recording.inner.calls();
        assert!(
            calls.iter().any(|call| call["commandParts"]
                .as_array()
                .is_some_and(|parts| parts.first().is_some_and(|part| part == "install"))),
            "no install call among {calls:?}"
        );
        assert!(recording.inner.misses().is_empty());
    }

    #[test]
    fn legendary_dispatch_an_install_whose_values_the_crate_accepts_does_not_run_on_a_refused_platform(
    ) {
        let home = FakeHome::new("legendary-shell-platform-");
        let (ctx, recording) = scripted_ctx(&home);
        let mut call = valid_install(&home);
        call["platformToInstall"] = json!("Android");
        let err = rpc_legendary_install_over(Some(&ctx), &[call], host).unwrap_err();
        assert_eq!(err, "legendary_install:bad-args");
        assert!(
            recording.hosts.lock().unwrap().is_empty(),
            "a refused call ran a command"
        );
    }

    #[test]
    fn legendary_dispatch_the_paths_follow_the_engine_paths_and_the_snap_rule() {
        let home = FakeHome::new("legendary-shell-paths-");
        let root = home.root().to_path_buf();
        let plain = build_ctx(launch_over(&root), Platform::Linux, None);
        assert!(!plain.snap);
        assert_eq!(
            plain.paths.config_dir,
            root.join("legendaryConfig").join("legendary")
        );
        assert_eq!(
            plain.paths.redist_dir,
            root.join("tools").join("redist").join("legendary")
        );
        let snap = build_ctx(launch_over(&root), Platform::Linux, Some(root.join("xdg")));
        assert!(snap.snap);
        assert_eq!(snap.paths.config_dir, root.join("xdg").join("legendary"));
    }

    #[test]
    fn legendary_dispatch_game_settings_reads_the_engine_merge() {
        let home = FakeHome::new("legendary-shell-settings-");
        let root = home.root().to_path_buf();
        let ctx = bare_ctx(&home);
        // No document for the app: the global defaults, the shared prefix under the engine's home.
        let none = ctx.game_settings().wine_settings("no-such-app").unwrap();
        // Compared as paths, not text: the engine joins by component (`\` on Windows) where the expectation spells `/`.
        assert_eq!(
            none.wine_prefix.as_deref().map(Path::new),
            Some(root.join("home/Games/GameLib/Prefixes/shared").as_path())
        );
        assert_eq!(none.proton, Some(false), "the default Wine is not proton");
        assert_eq!(
            ctx.game_settings().default_wine_is_proton(),
            Some(false),
            "a game with no wineVersion of its own is looked up under the default Wine (91.2 D-54)"
        );
        // A game document with a proton `wineVersion` and a `~` prefix: both come through, `~` expanded.
        let games = root.join("GamesConfig");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(
            games.join("proton-app.json"),
            json!({
                "proton-app": {
                    "wineVersion": { "bin": "/opt/p/proton", "name": "Proton 9", "type": "proton" },
                    "winePrefix": "~/Games/Prefixes/proton-app"
                },
                "version": "v2"
            })
            .to_string(),
        )
        .unwrap();
        let proton = ctx.game_settings().wine_settings("proton-app").unwrap();
        assert_eq!(
            proton.wine_prefix.as_deref().map(Path::new),
            Some(root.join("home/Games/Prefixes/proton-app").as_path())
        );
        assert_eq!(proton.proton, Some(true));
    }

    #[test]
    fn legendary_dispatch_settings_facts_follow_flatpak_and_the_program_files_base() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, value)| value.to_string())
            }
        };
        assert!(!settings_facts(&env(&[])).is_flatpak);
        assert!(!settings_facts(&env(&[("FLATPAK_ID", "")])).is_flatpak);
        let flatpak = settings_facts(&env(&[
            ("FLATPAK_ID", "io.x.App"),
            ("PROGRAMFILES(X86)", "C:\\PF86"),
        ]));
        assert!(flatpak.is_flatpak);
        assert_eq!(flatpak.program_files_x86.as_deref(), Some("C:\\PF86"));
        assert_eq!(flatpak.steam_root_default, None);
    }

    #[test]
    fn legendary_dispatch_snap_needs_both_variables() {
        let os = |text: &str| Some(OsString::from(text));
        assert_eq!(
            snap_config_home(os("/snap/gamelib/1"), os("/home/u/snap/cfg")),
            Some(PathBuf::from("/home/u/snap/cfg"))
        );
        // No SNAP, or an empty one (the TS `Boolean(env.SNAP)`), is no snap whatever XDG_CONFIG_HOME says.
        assert_eq!(snap_config_home(None, os("/home/u/.config")), None);
        assert_eq!(snap_config_home(os(""), os("/home/u/.config")), None);
        // A snap with no config home cannot be laid out under it: the plain layout, so the crate sets
        // LEGENDARY_CONFIG_PATH like everywhere else.
        assert_eq!(snap_config_home(os("/snap/gamelib/1"), None), None);
        assert_eq!(snap_config_home(os("/snap/gamelib/1"), os("")), None);
    }

    /// A context over a fake home whose runner answers `steps` and records the host of every call.
    fn recording_ctx(
        home: &FakeHome,
        steps: Vec<RunnerScriptStep>,
    ) -> (Arc<LegendaryCtx>, Arc<HostRecordingRunner>) {
        // The runner is only reached once legendary's binary resolves: point the settings at one (nothing runs it).
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
        let recording = Arc::new(HostRecordingRunner {
            inner: ScriptedRunner::new(steps, Vec::new()),
            hosts: Mutex::new(Vec::new()),
        });
        let ctx = build_ctx(launch_over(home.root()), Platform::Mac, None)
            .with_runner(recording.clone())
            .with_epic_status(ScriptedEpicStatus::new(false));
        (Arc::new(ctx), recording)
    }

    /// A scripted run of `subcommand` that ends with `exit_code` after `stdout`.
    fn run_step(subcommand: &str, exit_code: i64, stdout: &str) -> RunnerScriptStep {
        RunnerScriptStep::for_subcommand(subcommand, "inline").with_inline(Transcript {
            case_id: "inline".to_string(),
            chunks: vec![Chunk {
                pipe: Pipe::Stdout,
                text: stdout.to_string(),
            }],
            meta: json!({ "source": "synthetic", "exit": { "code": exit_code, "signal": null } }),
        })
    }

    #[test]
    fn legendary_dispatch_login_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo_the_code(
    ) {
        let home = FakeHome::new("legendary-shell-login-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-exchange-code-31337";
        let cases: Vec<(&str, Vec<Value>)> = vec![
            ("no argument", vec![]),
            ("an object", vec![json!({ "code": secret, "osUser": "x" })]),
            ("a number", vec![json!(secret.len())]),
            ("two arguments", vec![json!(secret), json!(secret)]),
            (
                "a code over the cap",
                vec![json!(format!(
                    "{secret}{}",
                    "x".repeat(LOGIN_CODE_MAX_BYTES)
                ))],
            ),
        ];
        for (label, args) in &cases {
            for ctx in [None, Some(&installed)] {
                let err = rpc_legendary_login_over(ctx, args, || "someone".to_string(), host)
                    .unwrap_err();
                assert_eq!(err, "legendary_login:bad-args", "{label}");
                assert!(
                    !err.contains(secret),
                    "{label}: the answer echoed the input"
                );
            }
        }
    }

    #[test]
    fn legendary_dispatch_login_before_install_answers_not_ready_and_takes_neither_the_user_nor_the_host(
    ) {
        let taken = std::cell::Cell::new(0);
        let err = rpc_legendary_login_over(
            None,
            &[json!("a-code")],
            || {
                taken.set(taken.get() + 1);
                "someone".to_string()
            },
            || {
                taken.set(taken.get() + 1);
                host()
            },
        )
        .unwrap_err();
        assert_eq!(err, "legendary_login:not-ready");
        assert_eq!(
            taken.get(),
            0,
            "the shell read its facts for a call that could not run"
        );
        // The real arm reads the process-wide context, which no unit test installs.
        assert_eq!(
            rpc_legendary_login(&[json!("a-code")]).unwrap_err(),
            "legendary_login:not-ready"
        );
    }

    #[test]
    fn legendary_dispatch_login_over_a_scripted_runner_answers_done_with_the_shells_user_and_host()
    {
        let home = FakeHome::new("legendary-shell-login-");
        let (ctx, recording) = recording_ctx(
            &home,
            vec![run_step("auth", 0, "[cli] INFO: Successfully logged in\n")],
        );
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(
            &ctx.paths.user_json,
            json!({ "account_id": "acct-1", "displayName": "Player One" }).to_string(),
        )
        .unwrap();
        let code = "a-fresh-exchange-code";
        let answer = rpc_legendary_login_over(
            Some(&ctx),
            &[json!(code)],
            || "the-os-user".to_string(),
            host,
        )
        .unwrap();
        assert_eq!(answer["status"], json!("done"));
        assert_eq!(answer["data"]["user"], json!("the-os-user"));
        assert_eq!(answer["data"]["account_id"], json!("acct-1"));
        assert_eq!(answer["data"]["displayName"], json!("Player One"));
        assert!(
            !answer.to_string().contains(code),
            "the answer carried the code"
        );
        let hosts = recording.hosts.lock().unwrap();
        assert_eq!(hosts.len(), 1, "login ran more than one legendary command");
        assert_eq!(
            hosts[0].path, "/host/bin",
            "the shell's PATH was not appended"
        );
    }

    #[test]
    fn legendary_dispatch_login_with_an_empty_code_answers_failed_with_null_data_and_runs_nothing()
    {
        let home = FakeHome::new("legendary-shell-login-empty-");
        let (ctx, recording) = recording_ctx(&home, Vec::new());
        let answer =
            rpc_legendary_login_over(Some(&ctx), &[json!("")], || "someone".to_string(), host)
                .unwrap();
        assert_eq!(answer, json!({ "status": "failed", "data": null }));
        assert!(recording.hosts.lock().unwrap().is_empty(), "legendary ran");
    }

    #[test]
    fn legendary_dispatch_probe_answers_the_verdict_and_the_run_saw_the_host() {
        let home = FakeHome::new("legendary-shell-probe-");
        let (ctx, recording) = recording_ctx(
            &home,
            vec![run_step(
                "status",
                0,
                "{\"account\": \"someone\", \"games_available\": 3}",
            )],
        );
        let answer = rpc_legendary_probe_over(Some(&ctx), &[], host).unwrap();
        assert_eq!(answer, json!("healthy"));
        let hosts = recording.hosts.lock().unwrap();
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].path, "/host/bin");

        let (expired_ctx, _) = recording_ctx(
            &home,
            vec![run_step(
                "status",
                1,
                "Stored credentials are no longer valid! Please login again.",
            )],
        );
        assert_eq!(
            rpc_legendary_probe_over(Some(&expired_ctx), &[], host).unwrap(),
            json!("expired")
        );
    }

    #[test]
    fn legendary_dispatch_probe_and_is_logged_in_bad_args_and_not_ready_answer_the_fixed_text() {
        let home = FakeHome::new("legendary-shell-probe-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-probe-argument-88";
        for ctx in [None, Some(&installed)] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = rpc_legendary_probe_over(ctx, &args, host).unwrap_err();
                assert_eq!(err, "legendary_probe:bad-args");
                assert!(!err.contains(secret));
                let err = rpc_legendary_is_logged_in_over(ctx, &args).unwrap_err();
                assert_eq!(err, "legendary_is_logged_in:bad-args");
                assert!(!err.contains(secret));
            }
        }
        assert_eq!(
            rpc_legendary_probe_over(None, &[], host).unwrap_err(),
            "legendary_probe:not-ready"
        );
        assert_eq!(
            rpc_legendary_is_logged_in_over(None, &[]).unwrap_err(),
            "legendary_is_logged_in:not-ready"
        );
        assert_eq!(
            rpc_legendary_probe(&[]).unwrap_err(),
            "legendary_probe:not-ready"
        );
        assert_eq!(
            rpc_legendary_is_logged_in(&[]).unwrap_err(),
            "legendary_is_logged_in:not-ready"
        );
    }

    #[test]
    fn legendary_dispatch_generic_op_answers_not_ready_bad_args_and_its_own_op_without_a_host() {
        let home = FakeHome::new("legendary-shell-generic-op-");
        let (ctx, runner) = scripted_ctx(&home);
        let host = || -> Value { panic!("legendary_games_list takes no runner host") };
        // No context yet.
        assert_eq!(
            rpc_legendary_op_over(None, "legendary_games_list", &[], host).unwrap_err(),
            "legendary_games_list:not-ready"
        );
        // A stray argument is the crate's fixed text and never echoes what was sent.
        let secret = "SECRET-generic-op-argument-47";
        let err = rpc_legendary_op_over(Some(&ctx), "legendary_games_list", &[json!(secret)], host)
            .unwrap_err();
        assert_eq!(err, "legendary_games_list:bad-args");
        assert!(!err.contains(secret));
        // An op with no generated decode here is refused, never reaching the crate.
        assert_eq!(
            rpc_legendary_op_over(Some(&ctx), "legendary_install", &[], host).unwrap_err(),
            "legendary_install:bad-args"
        );
        // The op itself: the (empty) library as an array, with no runner call.
        let answer = rpc_legendary_op_over(Some(&ctx), "legendary_games_list", &[], host).unwrap();
        assert_eq!(answer, json!([]));
        assert!(runner.hosts.lock().unwrap().is_empty());
        assert_eq!(
            rpc_legendary_op("legendary_games_list", &[]).unwrap_err(),
            "legendary_games_list:not-ready"
        );
    }

    /// One valid-shape argument list per generic op this test runs (none that starts a legendary run of its own length).
    fn generic_op_calls() -> Vec<(&'static str, Vec<Value>)> {
        vec![
            ("legendary_library_init", vec![]),
            ("legendary_refresh", vec![]),
            ("legendary_refresh_installed", vec![]),
            ("legendary_game_info", vec![json!({ "appName": "abc" })]),
            ("legendary_list_updateable", vec![]),
            (
                "legendary_launch_options",
                vec![json!({ "appName": "abc" })],
            ),
            ("legendary_extra_info", vec![json!({ "appName": "abc" })]),
            (
                "legendary_apply_mac_arch",
                vec![json!({ "appName": "abc", "verdict": "64" })],
            ),
            (
                "legendary_force_uninstall",
                vec![json!({ "appName": "abc" })],
            ),
            ("legendary_repair", vec![json!({ "appName": "abc" })]),
            ("legendary_uninstall", vec![json!({ "appName": "abc" })]),
            (
                "legendary_move_install",
                vec![
                    json!({ "appName": "abc", "newInstallPath": "/srv/games", "knownInstalls": [] }),
                ],
            ),
            (
                "legendary_import",
                vec![
                    json!({ "appName": "abc", "folderPath": "/srv/games/abc", "platform": "Windows" }),
                ],
            ),
            (
                "legendary_sync_saves",
                vec![json!({ "appName": "abc", "arg": "--skip-upload", "path": "" })],
            ),
            (
                "legendary_change_install_path",
                vec![json!({ "appName": "abc", "newPath": "/srv/games/abc" })],
            ),
            ("legendary_clear_cache", vec![json!("all")]),
            ("legendary_cleanup", vec![]),
        ]
    }

    #[test]
    fn legendary_dispatch_generic_ops_append_the_runner_host_exactly_for_the_runner_host_ops() {
        let home = FakeHome::new("legendary-shell-generic-host-");
        let (ctx, _runner) = scripted_ctx(&home);
        for (op, args) in generic_op_calls() {
            let asked = std::cell::Cell::new(0);
            let counting_host = || {
                asked.set(asked.get() + 1);
                host()
            };
            let answer = rpc_legendary_op_over(Some(&ctx), op, &args, counting_host);
            let want = usize::from(gamelib_legendary::RUNNER_HOST_OPS.contains(&op));
            assert_eq!(asked.get(), want, "{op}");
            let bad_args = format!("{op}:bad-args");
            assert!(
                !matches!(&answer, Err(e) if *e == bad_args || e.ends_with(":not-ready")),
                "{op}: {answer:?}"
            );
            // A host of the sidecar's own makes the list one too long, so the crate refuses it before anything runs.
            let mut with_host = args.clone();
            with_host.push(host());
            if want == 1 {
                assert_eq!(
                    rpc_legendary_op_over(Some(&ctx), op, &with_host, host).unwrap_err(),
                    bad_args,
                    "{op}"
                );
            }
        }
    }

    /// 91.2-10 (research gap 2): the `legendary_clear_cache` arm reaches the crate op with the scope as sent (no host appended), empties
    /// the stores the scope names and answers `null`; a scope outside the closed pair, and a second argument, are the fixed
    /// `<op>:bad-args` with the stores untouched.
    #[test]
    fn legendary_dispatch_clear_cache_empties_the_scoped_stores_and_refuses_anything_else() {
        let home = FakeHome::new("legendary-shell-clear-cache-");
        let (ctx, runner) = scripted_ctx(&home);
        let seed = |ctx: &LegendaryCtx| {
            stores::set_game_info(ctx, "ns", json::Json::from(json!({ "about": "x" }))).unwrap();
            stores::set_install_info(ctx, APP, json::Json::from(json!({ "game": 1 }))).unwrap();
        };
        seed(&ctx);
        let clear = |args: &[Value]| {
            rpc_legendary_op_over(Some(&ctx), "legendary_clear_cache", args, || {
                panic!("a cache clear takes no runner host")
            })
        };

        for bad in [
            vec![json!("everything")],
            vec![json!("ALL")],
            vec![json!(1)],
            vec![],
            vec![json!("all"), json!("all")],
        ] {
            assert_eq!(
                clear(&bad).unwrap_err(),
                "legendary_clear_cache:bad-args",
                "{bad:?}"
            );
        }
        assert!(stores::get_game_info(&ctx, "ns").is_some());
        assert!(stores::get_install_info(&ctx, APP).is_some());

        assert_eq!(clear(&[json!("gameinfo")]).unwrap(), Value::Null);
        assert!(stores::get_game_info(&ctx, "ns").is_none());
        assert!(
            stores::get_install_info(&ctx, APP).is_some(),
            "install info stays"
        );
        assert_eq!(clear(&[json!("all")]).unwrap(), Value::Null);
        assert!(stores::get_install_info(&ctx, APP).is_none());
        assert!(runner.hosts.lock().unwrap().is_empty(), "no runner call");

        // Not ready: the fixed text, before anything is cleared.
        assert_eq!(
            rpc_legendary_op_over(None, "legendary_clear_cache", &[json!("all")], host)
                .unwrap_err(),
            "legendary_clear_cache:not-ready"
        );
    }

    /// 91.2-10 (research gap 2): the `legendary_cleanup` arm appends the runner host, reaches the crate op, runs `legendary cleanup`
    /// once under the logout's abort id and answers `null`; a host of the sidecar's own and an argument are the fixed `<op>:bad-args`
    /// before any run.
    #[test]
    fn legendary_dispatch_cleanup_appends_the_host_runs_cleanup_under_the_logouts_abort_id_and_answers_null(
    ) {
        let home = FakeHome::new("legendary-shell-cleanup-");
        let root = home.root().to_path_buf();
        std::fs::write(
            root.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
        let scripted = ScriptedRunner::new(vec![run_step("cleanup", 0, "")], Vec::new());
        let recording = Arc::new(HostRecordingRunner {
            inner: scripted,
            hosts: Mutex::new(Vec::new()),
        });
        let ctx = Arc::new(
            build_ctx(launch_over(&root), Platform::Mac, None)
                .with_runner(recording.clone())
                .with_epic_status(ScriptedEpicStatus::new(false)),
        );

        let answer = rpc_legendary_op_over(Some(&ctx), "legendary_cleanup", &[], host).unwrap();

        assert_eq!(answer, Value::Null);
        {
            let hosts = recording.hosts.lock().unwrap();
            assert_eq!(hosts.len(), 1, "one cleanup run");
            assert_eq!(hosts[0].path, "/host/bin", "the shell's PATH was appended");
        }
        let calls = recording.inner.calls();
        assert!(
            calls
                .iter()
                .any(|call| call["abortId"] == json!("legandary-cleanup")),
            "the run is observed under the logout's abort id: {calls:?}"
        );
        for bad in [vec![json!("x")], vec![host()]] {
            assert_eq!(
                rpc_legendary_op_over(Some(&ctx), "legendary_cleanup", &bad, host).unwrap_err(),
                "legendary_cleanup:bad-args"
            );
        }
        assert_eq!(
            recording.hosts.lock().unwrap().len(),
            1,
            "a bad call ran nothing"
        );
    }

    /// Legendary's side of a `sync-saves --accept-path` run: the scripted run, then the `installed.json` legendary leaves, holding
    /// `save_path` for the title.
    struct SavePathWritingRunner {
        inner: Arc<ScriptedRunner>,
        installed: PathBuf,
        save_path: String,
        hosts: Mutex<Vec<RunnerHost>>,
        write_lock: Mutex<()>,
    }

    impl LegendaryRunner for SavePathWritingRunner {
        fn run<'a>(
            &'a self,
            args: RunnerCallArgs,
            host: &'a RunnerHost,
            sink: Arc<dyn OutputSink>,
        ) -> SeamFuture<'a, ExecResult> {
            self.hosts.lock().unwrap().push(host.clone());
            Box::pin(async move {
                let result = self.inner.run(args, host, sink).await;
                // Two runs of one title overlap in the concurrency probe: serialise the read-modify-write and swap the
                // file in whole, so the op never reads the half-written file a bare `fs::write` truncates first.
                let _guard = self.write_lock.lock().unwrap();
                let mut data: Value =
                    serde_json::from_str(&std::fs::read_to_string(&self.installed).unwrap())
                        .unwrap();
                data[APP]["save_path"] = json!(self.save_path);
                let staged = self.installed.with_extension("json.tmp");
                std::fs::write(&staged, serde_json::to_string(&data).unwrap()).unwrap();
                std::fs::rename(&staged, &self.installed).unwrap();
                result
            })
        }
    }

    /// A Mac context over a fake home seeded with the Mac-native title (no stored save path), whose `sync-saves` runs `runs` times,
    /// each leaving `save_path` in `installed.json`.
    fn default_save_path_ctx(
        home: &FakeHome,
        runs: usize,
        save_path: &str,
    ) -> (Arc<LegendaryCtx>, Arc<SavePathWritingRunner>) {
        let root = home.root().to_path_buf();
        std::fs::write(
            root.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
        let steps = (0..runs)
            .map(|_| run_step("sync-saves", 0, ""))
            .collect::<Vec<_>>();
        let probe = build_ctx(launch_over(&root), Platform::Mac, None);
        let runner = Arc::new(SavePathWritingRunner {
            inner: ScriptedRunner::new(steps, Vec::new()),
            installed: probe.paths.installed_json.clone(),
            save_path: save_path.to_string(),
            hosts: Mutex::new(Vec::new()),
            write_lock: Mutex::new(()),
        });
        let ctx = probe
            .with_runner(runner.clone())
            .with_epic_status(ScriptedEpicStatus::new(false));
        copy_tree(
            &golden_dir("flows").join("seed").join("game-installed-mac"),
            &ctx.paths.config_dir,
        );
        library::init(&ctx);
        (Arc::new(ctx), runner)
    }

    /// 91.2-09 (research gap 1), 92.3-11: the crate's `legendary_default_save_path` op, called as the native `getDefaultSavePath` handler
    /// calls it (`[{ appName }, host]`, the host the shell's own), reaches the stub run and answers the path it wrote into
    /// `installed.json`.
    #[test]
    fn legendary_dispatch_default_save_path_takes_the_host_and_answers_the_path_the_run_wrote() {
        let home = FakeHome::new("legendary-shell-default-save-path-");
        let (ctx, runner) = default_save_path_ctx(&home, 1, "/Volumes/Oracle/Saves/Demo");
        let answer = gamelib_legendary::dispatch_sync(
            "legendary_default_save_path",
            &[json!({ "appName": APP }), host()],
            &ctx,
        )
        .unwrap();
        assert_eq!(answer, json!("/Volumes/Oracle/Saves/Demo"));
        {
            let hosts = runner.hosts.lock().unwrap();
            assert_eq!(hosts.len(), 1, "one sync-saves run");
            assert_eq!(hosts[0].path, "/host/bin", "the shell's PATH was passed");
        }
        let calls = runner.inner.calls();
        assert!(
            calls
                .iter()
                .any(|call| call["abortId"] == json!(format!("{APP}-savePath"))),
            "the run is observed under <app>-savePath: {calls:?}"
        );
        // A bad call is the fixed text, before any run.
        let err = gamelib_legendary::dispatch_sync(
            "legendary_default_save_path",
            &[json!({ "appName": APP, "extra": 1 }), host()],
            &ctx,
        )
        .unwrap_err();
        assert_eq!(err, "legendary_default_save_path:bad-args");
        assert_eq!(runner.hosts.lock().unwrap().len(), 1);
    }

    /// PROBE EDGE (concurrency): two default-save-path requests for one title at once share the abort id `<app>-savePath`. Each
    /// answers a path or the op's own error text, and both return.
    #[test]
    fn legendary_dispatch_two_default_save_path_requests_for_one_title_each_answer_a_path_or_the_ops_error(
    ) {
        let home = FakeHome::new("legendary-shell-default-save-path-twice-");
        let (ctx, _runner) = default_save_path_ctx(&home, 2, "/Volumes/Oracle/Saves/Demo");
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let answers: Vec<Result<Value, String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    let ctx = Arc::clone(&ctx);
                    let barrier = Arc::clone(&barrier);
                    scope.spawn(move || {
                        barrier.wait();
                        gamelib_legendary::dispatch_sync(
                            "legendary_default_save_path",
                            &[json!({ "appName": APP }), host()],
                            &ctx,
                        )
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(answers.len(), 2, "both requests returned");
        for answer in &answers {
            match answer {
                Ok(path) => assert_eq!(path, &json!("/Volumes/Oracle/Saves/Demo")),
                Err(text) => assert!(
                    !text.is_empty()
                        && !text.ends_with(":bad-args")
                        && !text.ends_with(":not-ready"),
                    "{text}"
                ),
            }
        }
    }

    #[test]
    fn legendary_dispatch_library_snapshot_bad_args_and_not_ready_answer_the_fixed_text() {
        let home = FakeHome::new("legendary-shell-snapshot-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-snapshot-argument-31";
        for ctx in [None, Some(&installed)] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = rpc_legendary_library_snapshot_over(ctx, &args).unwrap_err();
                assert_eq!(err, "legendary_library_snapshot:bad-args");
                assert!(!err.contains(secret));
            }
        }
        assert_eq!(
            rpc_legendary_library_snapshot_over(None, &[]).unwrap_err(),
            "legendary_library_snapshot:not-ready"
        );
        assert_eq!(
            rpc_legendary_library_snapshot(&[]).unwrap_err(),
            "legendary_library_snapshot:not-ready"
        );
    }

    #[test]
    fn legendary_dispatch_library_snapshot_answers_the_whole_state_at_its_rev() {
        let home = FakeHome::new("legendary-shell-snapshot-");
        let (ctx, _runner) = scripted_ctx(&home);
        let answer = rpc_legendary_library_snapshot_over(Some(&ctx), &[]).unwrap();
        let mut keys: Vec<&str> = answer
            .as_object()
            .expect("the snapshot is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["allGames", "games", "installed", "rev"]);
        assert!(answer["allGames"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == APP));
        assert_eq!(answer, gamelib_legendary::mirror::snapshot(&ctx).to_value());
    }

    /// A UI whose sidecar sink keeps every frame, so the real `ShellEngineUi::send_to_sidecar` path (not a headless context) is
    /// what a library write and the READY resend go through.
    pub(crate) type SeenFrames = Arc<Mutex<Vec<(String, Vec<Value>)>>>;

    pub(crate) fn sidecar_recording_ui(seen: &SeenFrames) -> Arc<dyn EngineUi> {
        sidecar_recording_ui_after(seen, || {})
    }

    /// [`sidecar_recording_ui`] whose sidecar sink runs `before` ahead of recording each frame (a slow or stalled pipe).
    pub(crate) fn sidecar_recording_ui_after(
        seen: &SeenFrames,
        before: impl Fn() + Send + Sync + 'static,
    ) -> Arc<dyn EngineUi> {
        struct NoEmit;
        impl gamelib_core::emitter::FrontendEmitter for NoEmit {
            fn emit(&self, _channel: &str, _args: Vec<Value>) {}
        }
        let sent = Arc::clone(seen);
        Arc::new(crate::engine_dispatch::ShellEngineUi::with_sinks(
            Arc::new(NoEmit),
            Box::new(|_, _| {}),
            Box::new(|| {}),
            Box::new(move |channel, args| {
                before();
                sent.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((channel.to_string(), args));
            }),
        ))
    }

    #[test]
    fn legendary_dispatch_sidecar_ready_resends_one_full_mirror_frame_through_the_contexts_ui() {
        let home = FakeHome::new("legendary-shell-ready-");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let ctx = Arc::new(build_ctx(
            launch_over_with(home.root(), Some(sidecar_recording_ui(&seen))),
            Platform::Linux,
            None,
        ));
        // Before the sidecar existed a library write sent a frame that went nowhere; READY asks for the whole picture again.
        library::init(&ctx);
        assert!(gamelib_legendary::mirror::wait_idle(
            &ctx,
            std::time::Duration::from_secs(5)
        ));
        let before = seen.lock().unwrap().len();

        on_sidecar_ready_legendary_over(Some(&ctx));
        assert!(gamelib_legendary::mirror::wait_idle(
            &ctx,
            std::time::Duration::from_secs(5)
        ));
        let sent = seen.lock().unwrap();
        assert_eq!(sent.len(), before + 1, "one frame, not one per entry");
        let (channel, args) = sent.last().unwrap();
        assert_eq!(channel, "legendaryLibraryChanged");
        assert_eq!(args.len(), 1);
        assert_eq!(args[0]["full"], json!(true));
        assert!(args[0]["allGames"].is_array());
        assert_eq!(
            args[0]["rev"],
            gamelib_legendary::mirror::snapshot(&ctx).to_value()["rev"],
            "a full frame at the library's current rev"
        );
        // No context yet (a READY before `install`): nothing to resend and nothing to panic over.
        on_sidecar_ready_legendary_over(None);
    }

    /// The `legendaryMacArchVerdict` frames a recording sink kept.
    fn verdict_frames(seen: &SeenFrames) -> Vec<Value> {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == gamelib_legendary::library::MAC_ARCH_VERDICT_FRAME)
            .map(|(_, args)| args[0].clone())
            .collect()
    }

    /// WR-30 (91.2-36): the boot sweep runs before the sidecar exists, so the shell's context holds the 32-bit verdict frame
    /// and READY sends it, once, from its own thread.
    #[test]
    fn legendary_dispatch_sidecar_ready_releases_a_verdict_frame_held_since_boot() {
        let home = FakeHome::new("legendary-shell-held-");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let ctx = Arc::new(
            build_ctx(
                launch_over_with(home.root(), Some(sidecar_recording_ui(&seen))),
                Platform::Linux,
                None,
            )
            .with_sidecar_frames_held(),
        );
        library::apply_mac_arch(&ctx, APP, MacArchVerdict::Bits32);
        assert!(gamelib_legendary::mirror::wait_idle(
            &ctx,
            std::time::Duration::from_secs(5)
        ));
        assert!(
            verdict_frames(&seen).is_empty(),
            "no sidecar yet: the frame is held, not sent into nothing"
        );

        on_sidecar_ready_legendary_over(Some(&ctx));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while verdict_frames(&seen).is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            verdict_frames(&seen),
            vec![json!({ "appName": APP, "verdict": "32" })]
        );

        // A second READY sends nothing again; give a stray sender time to show itself.
        on_sidecar_ready_legendary_over(Some(&ctx));
        assert!(gamelib_legendary::mirror::wait_idle(
            &ctx,
            std::time::Duration::from_secs(5)
        ));
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(verdict_frames(&seen).len(), 1);
    }

    /// A context over a fake home whose UI is the recording sidecar sink, with `installed.json` seeded with `apps` (so the first
    /// `refresh_installed` gains them and queues one frame).
    fn mirror_ctx_with_installed(
        home: &FakeHome,
        seen: &SeenFrames,
        before: impl Fn() + Send + Sync + 'static,
        apps: &[&str],
    ) -> Arc<LegendaryCtx> {
        let ctx = Arc::new(build_ctx(
            launch_over_with(home.root(), Some(sidecar_recording_ui_after(seen, before))),
            Platform::Linux,
            None,
        ));
        let mut entries = Map::new();
        for app in apps {
            entries.insert(
                (*app).to_string(),
                json!({
                    "app_name": app, "base_urls": [], "can_run_offline": true, "egl_guid": "guid",
                    "executable": "game.exe", "install_path": "/Games/x", "install_size": 1,
                    "install_tags": [], "is_dlc": false, "launch_parameters": "",
                    "needs_verification": false, "platform": "Windows", "prereq_info": null,
                    "requires_ot": false, "save_path": null, "title": app, "version": "1.0.0",
                }),
            );
        }
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(
            &ctx.paths.installed_json,
            serde_json::to_string(&Value::Object(entries)).unwrap(),
        )
        .unwrap();
        ctx
    }

    fn highest_rev_seen(seen: &SeenFrames) -> u64 {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == "legendaryLibraryChanged")
            .filter_map(|(_, args)| args[0]["rev"].as_u64())
            .max()
            .unwrap_or(0)
    }

    /// 91.2-05 (research Pitfall 1): a library-changing op replies only after its frame is out. The sidecar sink is slow (100 ms a
    /// frame), so a reply that did not wait would find the recording empty; the test never calls `wait_idle` itself.
    #[test]
    fn legendary_dispatch_a_library_changing_op_replies_after_its_frame_was_handed_to_the_ui() {
        let home = FakeHome::new("legendary-shell-reply-order-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            || std::thread::sleep(Duration::from_millis(100)),
            &["Alpha"],
        );
        let host = || -> Value { panic!("legendary_refresh_installed takes no runner host") };
        rpc_legendary_op_over(Some(&ctx), "legendary_refresh_installed", &[], host).unwrap();
        let frames = seen.lock().unwrap().clone();
        assert_eq!(
            frames.len(),
            1,
            "the frame was out before the reply: {frames:?}"
        );
        let (channel, args) = &frames[0];
        assert_eq!(channel, "legendaryLibraryChanged");
        assert_eq!(args[0]["rev"], json!(1));
        assert_eq!(args[0]["installed"][0]["appName"], json!("Alpha"));
    }

    /// A read op does not wait: a writer held busy by the UI (a pipe that stalled) does not delay `legendary_game_info`.
    #[test]
    fn legendary_dispatch_a_read_op_does_not_wait_for_the_mirror_writer() {
        let home = FakeHome::new("legendary-shell-read-nowait-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            move || {
                let mut open = held.0.lock().unwrap();
                while !*open {
                    open = held.1.wait(open).unwrap();
                }
            },
            &["Alpha"],
        );
        // The write queues a frame and the writer blocks inside the sink on it.
        legendary_library::refresh_installed(&ctx);
        let host = || -> Value { panic!("legendary_game_info takes no runner host") };
        let started = std::time::Instant::now();
        let _ = rpc_legendary_op_over(
            Some(&ctx),
            "legendary_game_info",
            &[json!({ "appName": "Alpha" })],
            host,
        );
        let waited = started.elapsed();
        assert!(
            !gamelib_legendary::mirror::wait_idle(&ctx, Duration::from_millis(10)),
            "the writer is still held, so the read really ran against a busy writer"
        );
        // Let the writer finish before the context goes away.
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_legendary::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        assert!(
            waited < MIRROR_REPLY_BOUND / 2,
            "a read waited {waited:?} for the writer"
        );
    }

    /// A writer that never goes idle does not withhold the op's own answer: the reply goes out after [`MIRROR_REPLY_BOUND`].
    #[test]
    fn legendary_dispatch_a_stalled_writer_delays_the_reply_by_the_bound_and_no_more() {
        let home = FakeHome::new("legendary-shell-stalled-writer-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            move || {
                let mut open = held.0.lock().unwrap();
                while !*open {
                    open = held.1.wait(open).unwrap();
                }
            },
            &["Alpha"],
        );
        let host = || -> Value { panic!("legendary_refresh_installed takes no runner host") };
        let started = std::time::Instant::now();
        let answer = rpc_legendary_op_over(Some(&ctx), "legendary_refresh_installed", &[], host);
        let waited = started.elapsed();
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_legendary::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        assert!(
            answer.is_ok(),
            "the op's own result is never withheld: {answer:?}"
        );
        assert!(waited >= MIRROR_REPLY_BOUND, "waited only {waited:?}");
        assert!(waited < MIRROR_REPLY_BOUND * 3, "waited {waited:?}");
    }

    /// Probe edge (concurrency): two library-changing ops replying at once each wait for the same writer. Reply order is not
    /// asserted; each reply is sent only after every frame queued before it is out.
    #[test]
    fn legendary_dispatch_two_library_changing_ops_replying_together_each_find_their_frame_out() {
        let home = FakeHome::new("legendary-shell-reply-race-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            || std::thread::sleep(Duration::from_millis(100)),
            &["Alpha", "Beta"],
        );
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let ctx = Arc::clone(&ctx);
                let seen = Arc::clone(&seen);
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    let host = || -> Value { panic!("no runner host") };
                    rpc_legendary_op_over(Some(&ctx), "legendary_refresh_installed", &[], host)
                        .unwrap();
                    // The library changed once before either reply, so the frame naming it is already out.
                    highest_rev_seen(&seen)
                })
            })
            .collect();
        for worker in workers {
            assert!(worker.join().unwrap() >= 1);
        }
    }

    /// 91.1-17 (carry-forward from 91.1-14): the UI behind the mirror must be a real `send_to_sidecar`, because a headless context
    /// only bumps `rev`. The shell's UI writes the sidecar's stdin, and the reader thread calls the READY resend. A test cannot spawn
    /// the sidecar, so both facts are pinned in the source.
    #[test]
    fn legendary_dispatch_the_mirror_is_fed_by_the_shells_real_sidecar_sink_and_the_ready_line_resends(
    ) {
        let engine = include_str!("engine_dispatch.rs");
        assert!(engine.contains("sidecar: Box::new(send_frame_to_sidecar),"));
        assert!(engine.contains(".with_ui(Arc::clone(&ui))"));
        let sidecar = include_str!("sidecar.rs");
        assert!(sidecar.contains("crate::legendary_dispatch::on_sidecar_ready_legendary();"));
        let production = production_source();
        assert!(production.contains("LegendaryLibrarySnapshotArgs::from_args(args)?;"));
    }

    #[test]
    fn legendary_dispatch_is_logged_in_follows_legendarys_user_json() {
        let home = FakeHome::new("legendary-shell-isloggedin-");
        let ctx = bare_ctx(&home);
        assert_eq!(
            rpc_legendary_is_logged_in_over(Some(&ctx), &[]).unwrap(),
            json!(false)
        );
        std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
        std::fs::write(&ctx.paths.user_json, "{}").unwrap();
        assert_eq!(
            rpc_legendary_is_logged_in_over(Some(&ctx), &[]).unwrap(),
            json!(true)
        );
    }

    /// The OS user name the account carries is the one the OS reports (`os.userInfo().username`), never empty on a Unix host where
    /// the effective user has a passwd entry; it needs no environment variable.
    #[cfg(unix)]
    #[test]
    fn legendary_dispatch_os_user_name_comes_from_the_passwd_entry() {
        let name = passwd_user_name().expect("the effective user has a passwd entry");
        assert!(!name.is_empty());
        assert_eq!(os_user_name(), name);
    }

    /// The production half of this file (the test module cut off).
    fn production_source() -> &'static str {
        let source = include_str!("legendary_dispatch.rs");
        &source[..source.find("#[cfg(test)]").unwrap()]
    }

    #[test]
    fn legendary_dispatch_install_builds_over_the_launch_context_and_logs_nothing() {
        let source = production_source();
        // The install is built over the launch context (the TS abort registry's forward ends the run through it) and
        // waits for it: no launch context, no legendary one.
        assert!(source.contains("launch_dispatch::launch_ctx()"));
        assert!(source.contains("Arc::clone(launch)"));
        // T-28-04: no argument is formatted into a log line or an answer, and the shell logs nothing of its own.
        assert!(!source.contains("format!("));
        assert!(!source.contains("shell_log"));
        // The arms append the shell's runner host, never one the sidecar sent.
        assert_eq!(source.matches("launch_dispatch::runner_host)").count(), 5);
        // The login arm appends the shell's OS user and the shell's runner host, taken only once the context is there.
        assert!(source.contains("os_user_name,\n        launch_dispatch::runner_host,"));
    }

    #[test]
    fn legendary_dispatch_each_arm_decodes_with_the_generated_args_before_it_runs() {
        let source = production_source();
        assert!(source.contains("LegendaryInstallArgs::from_args(args)?;"));
        assert!(source.contains("LegendaryUpdateArgs::from_args(args)?;"));
        assert!(source.contains("LegendaryLogoutArgs::from_args(args)?;"));
        assert!(source.contains("LegendaryProbeArgs::from_args(args)?;"));
        assert!(source.contains("LegendaryIsLoggedInArgs::from_args(args)?;"));
        // The login decode keeps its result: the code is read from it, never from the raw arguments.
        assert!(source.contains("LegendaryLoginArgs::from_args(args)?;"));
    }

    /// 91.1-12 (D-10): the context the app installs carries the shell's real login window, so the Rust wipe clears the same
    /// cookies and storage the TS did. A test cannot build one (it needs an `AppHandle`), so the source is pinned.
    #[test]
    fn legendary_dispatch_install_gives_the_context_the_shells_login_window() {
        let source = production_source();
        assert!(source.contains("pub(crate) fn install(app: &AppHandle)"));
        assert!(source.contains(
            ".with_login_window(Arc::new(humble_login::ShellLoginWindow::new(app.clone())))"
        ));
    }

    #[test]
    fn legendary_dispatch_logout_bad_args_and_not_ready_answer_the_fixed_text() {
        let home = FakeHome::new("legendary-shell-logout-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-logout-argument-77";
        for args in [vec![json!(secret)], vec![json!({ "appName": secret })]] {
            for ctx in [None, Some(&installed)] {
                let err = rpc_legendary_logout_over(ctx, &args, host).unwrap_err();
                assert_eq!(err, "legendary_logout:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
        }
        assert_eq!(
            rpc_legendary_logout_over(None, &[], host).unwrap_err(),
            "legendary_logout:not-ready"
        );
        // The real arm reads the process-wide context, which no unit test installs.
        assert_eq!(
            rpc_legendary_logout(&[]).unwrap_err(),
            "legendary_logout:not-ready"
        );
    }

    /// T-91.1-26: a context with no login window cannot wipe Epic's cookies, so the sign-out reports it instead of resolving.
    /// The run still got the shell's host (`auth --delete` goes first), and the answer is a fixed word with no path in it.
    #[test]
    fn legendary_dispatch_logout_without_a_login_window_reports_the_failure_and_the_run_saw_the_host(
    ) {
        let home = FakeHome::new("legendary-shell-logout-nowindow-");
        let (ctx, recording) = scripted_ctx(&home);
        let err = rpc_legendary_logout_over(Some(&ctx), &[], host).unwrap_err();
        // The window's fixed word (`no-window`), as the TS threw for a missing seam: no path, no cookie data.
        assert_eq!(err, "no-window");
        let hosts = recording.hosts.lock().unwrap();
        assert!(!hosts.is_empty(), "the sign-out ran no legendary command");
        assert!(hosts.iter().all(|seen| seen.path == "/host/bin"));
    }

    /// Boot over a fake home with no legendary files (a signed-out user): the call returns at once, the init reads two
    /// missing directories and asks the runner for nothing, and the watcher the boot armed gives up its registrant
    /// within the exit budget.
    #[test]
    fn legendary_dispatch_boot_with_no_files_starts_no_runner_and_leaves_within_the_exit_budget() {
        let home = FakeHome::new("legendary-shell-boot-");
        let scripted = ScriptedRunner::new(Vec::new(), Vec::new());
        let ctx = Arc::new(
            build_ctx(launch_over(home.root()), Platform::Mac, None).with_runner(scripted.clone()),
        );
        let shutdown = Shutdown::new();

        let started = std::time::Instant::now();
        let handle = start_boot(Arc::clone(&ctx), shutdown.clone());
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "start_boot blocked"
        );
        tauri::async_runtime::block_on(handle).expect("the boot task ended");

        assert!(
            scripted.calls().is_empty(),
            "the boot ran a legendary command"
        );
        assert!(scripted.misses().is_empty(), "the boot asked the runner");
        let budget = gamelib_core::shutdown::ExitBudget::DEFAULT.drain_budget();
        let drained = std::time::Instant::now();
        assert_eq!(shutdown.drain(budget), Vec::<&'static str>::new());
        assert!(drained.elapsed() < budget, "the boot held the exit");
    }

    /// A Mac context carries the real probe (91.1-15, from 91.1-14: until the shell installs one the sweep is a
    /// no-op); another host has no native build to measure and keeps the default.
    #[test]
    fn legendary_dispatch_a_mac_context_carries_the_real_mac_arch_probe() {
        let home = FakeHome::new("legendary-shell-probe-installed-");
        let mac = build_ctx(launch_over(home.root()), Platform::Mac, None);
        assert!(mac.has_mac_arch_probe());
        let linux = build_ctx(launch_over(home.root()), Platform::Linux, None);
        assert!(!linux.has_mac_arch_probe());
        // The context the shell builds for this host follows the host.
        let own = build_ctx(launch_over(home.root()), platform(), None);
        assert_eq!(own.has_mac_arch_probe(), cfg!(target_os = "macos"));
    }

    /// The real probe over real `lipo` and `file` (macOS only): a bundle holding a universal binary is `64`, one
    /// holding only an i386 slice is `32`, and a bundle with nothing to measure is no verdict, never a `32`.
    #[cfg(target_os = "macos")]
    #[test]
    fn legendary_dispatch_the_mac_arch_probe_measures_real_mach_o_files() {
        fn bundle(root: &Path, name: &str, bytes: &[u8]) -> String {
            let macos = root
                .join(format!("{name}.app"))
                .join("Contents")
                .join("MacOS");
            std::fs::create_dir_all(&macos).unwrap();
            std::fs::write(macos.join("game"), bytes).unwrap();
            root.to_string_lossy().into_owned()
        }
        let home = FakeHome::new("legendary-shell-probe-real-");
        let probe = ShellMacArchProbe::new();
        let universal = std::fs::read("/bin/ls").unwrap();
        // A thin 32-bit Mach-O header: magic, CPU_TYPE_I386, subtype, MH_EXECUTE and empty load commands.
        let mut i386 = Vec::new();
        for word in [0xfeed_faceu32, 7, 3, 2, 0, 0, 0] {
            i386.extend_from_slice(&word.to_le_bytes());
        }
        i386.extend_from_slice(&[0u8; 64]);

        let sixty_four = bundle(&home.root().join("a"), "Game", &universal);
        let thirty_two = bundle(&home.root().join("b"), "Game", &i386);
        let junk = bundle(&home.root().join("c"), "Game", b"not a Mach-O file");
        let empty = home.root().join("d");
        std::fs::create_dir_all(&empty).unwrap();

        tauri::async_runtime::block_on(async {
            assert_eq!(
                probe.verdict("A", &sixty_four, None).await,
                Some(MacArchVerdict::Bits64)
            );
            assert_eq!(
                probe.verdict("B", &thirty_two, Some("Game.app")).await,
                Some(MacArchVerdict::Bits32)
            );
            assert_eq!(probe.verdict("C", &junk, None).await, None);
            assert_eq!(
                probe.verdict("D", &empty.to_string_lossy(), None).await,
                None
            );
        });
    }
}
