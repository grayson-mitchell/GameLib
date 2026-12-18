//! The shell's side of the Amazon services (Phase 92.3, STO-03, D-17, D-20, D-21): the one [`NileCtx`] and the `rustInvoke`
//! arms over the Tauri-free `gamelib-nile` crate. The nile twin of `gog_dispatch.rs`.
//!
//! The ops here sit behind cross-runner channels, so they stay sidecar-reached (D-20, D-21): the 92.3 thin router calls them
//! through `requestRustInvoke`, and no native channel is registered in this file. The renderer never reaches them. (The nile-only
//! channels, the sign-in pair among them, go native in 92.3-15.)
//!
//! The context holds the shell's real login window ([`humble_login::ShellLoginWindow`], installed by [`install`]). A unit test
//! builds a context without one ([`build_ctx`]), because a window needs an `AppHandle`.
//!
//! One `Arc<NileCtx>` is built in `run_setup` right after the GOG context, over that same `Arc<LaunchCtx>`: a runner call shares
//! the launch context's abort table and shutdown token, so the TS abort registry's forward to `launch_runner_abort` ends a Rust
//! nile run. Building it spawns nothing and waits on nothing. An op before [`install`] answers `<op>:not-ready`.
//!
//! **The boot task ([`start_boot`], 92.3-12).** [`install`] starts it, once, as GOG's does: the sidecar no longer constructs the
//! TypeScript nile manager (`createStoreManagers` builds the thin router), so this is the only nile library writer. It holds one
//! `nile-boot-task` registrant, reads nile's two files into the library (`nile_library_load`, one mirror frame) and then runs the
//! sync the TS `init()` started unawaited (`nile_refresh`, a no-op when signed out), each under [`BOOT_INIT_TIMEOUT`] and the
//! shutdown token. The TS init's one-time copy of a pre-existing global nile config folder (a Heroic-era layout) is not ported:
//! this project has no installed base to migrate (confirmed at the switch).
//!
//! **Ordering with the mirror (D-14).** An op that changes the library replies only after the mirror writer handed its frames to
//! the sidecar ([`wait_for_mirror_frames`], bounded at [`MIRROR_REPLY_BOUND`]), so a reader that awaits the op and then reads the
//! mirror sees the library after it. At the sidecar's READY line ([`on_sidecar_ready_nile`]) the shell queues one full
//! `nileLibraryChanged` frame, because every frame sent before the sidecar existed was dropped.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`), the app folder, user-data folder and tools
//! path (the launch context's engine paths, which are the ones `appPaths.ts` derives) and, per call, the runner host (the
//! environment a child inherits and the `PATH`, [`launch_dispatch::runner_host`]), which the sidecar must not send (T-88.1-14).
//!
//! T-92.3-01 (T-28-04 / T-91-43): nothing here formats an argument, a path, a token, an account name or an app name into a log
//! line or an error. A rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate
//! decodes the arguments strictly again.

use super::*;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_log::{Level, Prefix};
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};

use crate::inprocess_args::{NileChangeInstallPathArgs, NileChangeVersionPinnedStatusArgs};
use crate::ipc_contract::{
    NileForceUninstallArgs, NileImportArgs, NileInstallArgs, NileInstallInfoArgs,
    NileInstallStateArgs, NileLibrarySnapshotArgs, NileListUpdatesArgs, NileMoveInstallArgs,
    NileRefreshArgs, NileRefreshInstalledArgs, NileRepairArgs, NileStopArgs, NileStopGameArgs,
    NileUninstallArgs, NileUpdateArgs,
};

/// The one context, set once by [`install`].
static NILE_CTX: OnceLock<Arc<NileCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn nile_ctx() -> Option<&'static Arc<NileCtx>> {
    NILE_CTX.get()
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

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake home. Nothing here
/// spawns, connects or waits. The paths are the launch context's engine paths (`appPaths.ts`'s `appFolder`, `userData` and
/// `toolsPath`), laid out as `deriveNilePaths` lays them out.
pub(crate) fn build_ctx(launch: Arc<LaunchCtx>, platform: Platform) -> NileCtx {
    let paths = NilePaths::derive(
        &launch.engine.paths.app_folder,
        &launch.engine.paths.user_data,
        &launch.engine.paths.tools_path,
    );
    NileCtx::new(launch, paths, platform)
}

/// Builds the one context and stores it. Called from `run_setup` after the GOG context; without a launch context there is nothing
/// to build over and every nile channel keeps answering not-ready. A second call is ignored (the first context stays). The
/// context carries the shell's login window: the sign-out's cookie step drives it, and without one that step is skipped and
/// says so. Returns at once: it starts the one bounded boot task ([`start_boot`], 92.3-12), which loads and refreshes the Rust
/// library from boot on.
pub(crate) fn install(app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    let ctx = build_ctx(Arc::clone(launch), platform())
        .with_login_window(Arc::new(humble_login::ShellLoginWindow::new(app.clone())));
    // A second call keeps the first context, and its boot task.
    drop(install_over(
        &NILE_CTX,
        Arc::new(ctx),
        gamelib_core::shutdown::global().clone(),
    ));
}

/// Stores `ctx` in `slot` and starts its boot task, once: a second call finds the slot taken, keeps the first context and starts
/// nothing (two boots would be two library writers). Split from [`install`] so a unit test can run it over its own slot.
fn install_over(
    slot: &OnceLock<Arc<NileCtx>>,
    ctx: Arc<NileCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
) -> Option<tauri::async_runtime::JoinHandle<()>> {
    if slot.set(Arc::clone(&ctx)).is_err() {
        return None;
    }
    Some(start_boot(ctx, shutdown))
}

/// The generated decode of each channel's own arguments (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no
/// generated decode here is not an arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "nile_change_install_path" => NileChangeInstallPathArgs::from_args(args).map(|_| ()),
        "nile_change_version_pinned_status" => {
            NileChangeVersionPinnedStatusArgs::from_args(args).map(|_| ())
        }
        "nile_force_uninstall" => NileForceUninstallArgs::from_args(args).map(|_| ()),
        "nile_import" => NileImportArgs::from_args(args).map(|_| ()),
        "nile_install" => NileInstallArgs::from_args(args).map(|_| ()),
        "nile_install_info" => NileInstallInfoArgs::from_args(args).map(|_| ()),
        "nile_install_state" => NileInstallStateArgs::from_args(args).map(|_| ()),
        "nile_library_snapshot" => NileLibrarySnapshotArgs::from_args(args).map(|_| ()),
        "nile_list_updates" => NileListUpdatesArgs::from_args(args).map(|_| ()),
        "nile_move_install" => NileMoveInstallArgs::from_args(args).map(|_| ()),
        "nile_refresh" => NileRefreshArgs::from_args(args).map(|_| ()),
        "nile_refresh_installed" => NileRefreshInstalledArgs::from_args(args).map(|_| ()),
        "nile_repair" => NileRepairArgs::from_args(args).map(|_| ()),
        "nile_stop" => NileStopArgs::from_args(args).map(|_| ()),
        "nile_stop_game" => NileStopGameArgs::from_args(args).map(|_| ()),
        "nile_uninstall" => NileUninstallArgs::from_args(args).map(|_| ()),
        "nile_update" => NileUpdateArgs::from_args(args).map(|_| ()),
        // 92.3-19: the three sign-in reads have no `rustInvoke` channel (so no generated decode): the sign-in owner calls them in
        // process with no arguments, and anything else is the fixed text.
        "nile_is_logged_in" | "nile_probe_session" | "nile_user_data" if args.is_empty() => Ok(()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the sidecar (the host is the shell's, appended after). The generated decode reads the
/// leading values and ignores a surplus, so a call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        "nile_move_install" => 3,
        "nile_change_install_path"
        | "nile_change_version_pinned_status"
        | "nile_import"
        | "nile_install_state"
        | "nile_stop_game"
        | "nile_update" => 2,
        "nile_force_uninstall"
        | "nile_install"
        | "nile_install_info"
        | "nile_repair"
        | "nile_stop"
        | "nile_uninstall" => 1,
        // `nile_is_logged_in`, `nile_library_snapshot`, `nile_list_updates`, `nile_probe_session`, `nile_refresh`,
        // `nile_refresh_installed`, `nile_user_data` and anything else: none.
        _ => 0,
    }
}

/// The ops that change the nile library state, so queue a mirror frame when they do. Each replies only after the mirror writer has
/// handed its frames to the sidecar ([`wait_for_mirror_frames`]), so a reader that awaits one of these and then reads the mirror
/// sees the library after the op, never before it. `nile_install_state` is in the list beyond the plan's eleven: it moves the
/// installed map and the entry (one frame) and the router's post-install step awaits it.
const LIBRARY_CHANGING_OPS: &[&str] = &[
    "nile_change_install_path",
    "nile_change_version_pinned_status",
    "nile_force_uninstall",
    "nile_import",
    "nile_install",
    "nile_install_state",
    "nile_move_install",
    "nile_refresh",
    "nile_refresh_installed",
    "nile_repair",
    "nile_uninstall",
    "nile_update",
];

/// The longest a reply waits for the mirror writer to go idle. The writer sends to the sidecar's stdin; a stalled pipe must not
/// withhold an op's own result, so past this the reply goes out and one fixed warning line says so.
const MIRROR_REPLY_BOUND: Duration = Duration::from_secs(2);

/// The one fixed line logged when [`MIRROR_REPLY_BOUND`] passes: no title, path or argument.
const MIRROR_WAIT_WARNING: &str = "nile library mirror: reply sent before the writer went idle";

/// Before a library-changing op replies, waits (bounded by [`MIRROR_REPLY_BOUND`]) until every frame queued so far is out, so the
/// frame reaches the sidecar ahead of the reply on the one ordered pipe. Reads and every other op do not wait.
pub(crate) fn wait_for_mirror_frames(ctx: &NileCtx, op: &str) {
    if !LIBRARY_CHANGING_OPS.contains(&op) {
        return;
    }
    if !gamelib_nile::mirror::wait_idle(ctx, MIRROR_REPLY_BOUND) {
        ctx.launch
            .log_sink
            .general(Prefix::Nile, Level::Warning, MIRROR_WAIT_WARNING);
    }
}

/// The ops whose last argument is the shell's prepare host (the wine host the wineserver stop runs under, T-88.1-26), not the
/// runner host: the crate's `runner_host_ops` does not list them, so the shell names them itself.
const PREPARE_HOST_OPS: &[&str] = &["nile_stop_game"];

/// The argument list the crate is handed for `op`, from what the sidecar sent: the runner host (the shell's own facts,
/// T-88.1-14) is appended after the sent arguments for the ops in the crate's `runner_host_ops`, and the prepare host for
/// [`PREPARE_HOST_OPS`]. `nile_move_install` is sent as it is, with no host: its census argument is passed through untouched
/// (92.3-13 makes the shell supply the census).
fn prepare_call(
    op: &str,
    args: &[Value],
    host: impl FnOnce() -> Value,
    prepare_host: impl FnOnce() -> Value,
) -> Vec<Value> {
    let mut call = args.to_vec();
    if gamelib_nile::runner_host_ops().contains(&op) {
        call.push(host());
    }
    if PREPARE_HOST_OPS.contains(&op) {
        call.push(prepare_host());
    }
    call
}

/// The body of the nile arms over a given context and hosts: `op` is the op the arm names (a string literal the parity test holds
/// equal to the arm's own name), `args` are what the sidecar sent. The generated decode and the arity run first, so a bad call
/// is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the crate over
/// [`prepare_call`]'s arguments. A library-changing op replies only after the mirror writer went idle (or the bound passed). The
/// hosts are the shell's own facts, taken only once the context is there. These arms run on the dispatcher's worker thread for
/// this one request, never inside a runtime, so the crate's own `dispatch_sync` drives the op there.
pub(crate) fn rpc_nile_op_over(
    ctx: Option<&Arc<NileCtx>>,
    op: &'static str,
    args: &[Value],
    host: impl FnOnce() -> Value,
    prepare_host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    if args.len() > max_args(op) {
        return Err([op, ":bad-args"].concat());
    }
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    let call = prepare_call(op, args, host, prepare_host);
    let answer = gamelib_nile::dispatch_sync(op, &call, ctx);
    wait_for_mirror_frames(ctx, op);
    answer
}

/// The nile `rustInvoke` arms: one shared body for every op the 92.3 router calls, each arm of the router naming its own op.
pub(crate) fn rpc_nile_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_nile_op_over(
        nile_ctx(),
        op,
        args,
        launch_dispatch::runner_host,
        launch_dispatch::prepare_host,
    )
}

/// Sidecar READY (92.3-01, D-14): queues one full mirror frame at the library's current `rev`, because every frame sent before the
/// sidecar existed was dropped. Does nothing without a context. Never blocks: the mirror's writer thread sends it, through the
/// context's `EngineUi` (the shell's `ShellEngineUi`, whose `send_to_sidecar` writes the sidecar's stdin). The crate's writer logs
/// `nile library mirror: full frame sent rev=<n> entries=<n>` when it hands the frame over.
pub(crate) fn on_sidecar_ready_nile() {
    on_sidecar_ready_nile_over(nile_ctx());
}

/// [`on_sidecar_ready_nile`] over a given context.
pub(crate) fn on_sidecar_ready_nile_over(ctx: Option<&Arc<NileCtx>>) {
    if let Some(ctx) = ctx {
        gamelib_nile::mirror::resend_full(ctx);
    }
}

/// The whole boot init, and then the sync, each must end inside this (shutdown contract rule 4: boot work is bounded). It is the
/// legendary library's one bound, shared so the stores cannot drift. It sits under the sidecar's 60 s cap. A slower disk or a hung
/// nile loses only the rest of that step, which starts over next boot.
const BOOT_INIT_TIMEOUT: Duration = gamelib_legendary::library::LIBRARY_INIT_TIMEOUT;

/// The registrant the boot task holds while it runs.
const BOOT_REGISTRANT: &str = "nile-boot-task";

/// Runs `work` under the token and `bound`: an exit that begins, or the bound passing, drops it (and kills a child it holds).
/// Answers whether it ran to its end.
async fn within<F: std::future::Future>(
    token: &gamelib_launch::CancellationToken,
    bound: Duration,
    work: F,
) -> bool {
    tokio::select! {
        biased;
        _ = token.cancelled() => false,
        done = tokio::time::timeout(bound, work) => done.is_ok(),
    }
}

/// The boot work over a given context and runner host. Holds a `nile-boot-task` registrant for exactly its in-flight time. The
/// library load (nile's `library.json` and `installed.json` into memory, one mirror frame) runs first so the mirror has the
/// stored library at once; then the sync the TS `init()` started unawaited (`nile_refresh`: a no-op when signed out, a single flight
/// otherwise). Each step is bounded by `bound` and ends with the shutdown token; a cut leaves the rest to the next boot, and the
/// one fixed line below says so (no path, no account).
async fn boot_with(
    ctx: Arc<NileCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
    host: Value,
    bound: Duration,
) {
    let _registrant = shutdown.register(BOOT_REGISTRANT);
    let token = shutdown.token();
    if !within(
        &token,
        bound,
        gamelib_nile::dispatch("nile_library_load", &[], &ctx),
    )
    .await
    {
        shell_eprintln!(
            "[shell] nile: the boot library load did not finish; the rest waits for the next boot"
        );
        return;
    }
    if !within(
        &token,
        bound,
        gamelib_nile::dispatch("nile_refresh", &[host], &ctx),
    )
    .await
    {
        shell_eprintln!("[shell] nile: the boot library refresh did not finish; the rest waits for the next boot");
    }
}

/// The boot work over the production runner host.
async fn boot(ctx: Arc<NileCtx>, shutdown: gamelib_core::shutdown::Shutdown) {
    boot_with(
        ctx,
        shutdown,
        launch_dispatch::runner_host(),
        BOOT_INIT_TIMEOUT,
    )
    .await;
}

/// Starts [`boot`] on the shell's async runtime and returns at once. The handle ends when the work does. Called once, by
/// [`install_over`].
pub(crate) fn start_boot(
    ctx: Arc<NileCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
) -> tauri::async_runtime::JoinHandle<()> {
    tauri::async_runtime::spawn(boot(ctx, shutdown))
}

#[cfg(test)]
pub(crate) mod tests {
    /// The ops of the crate's `ops` whose app channel is native (`nile_native.rs`, 92.3-15), not a `rustInvoke` arm: the shell calls them
    /// in process, so they have no generated decode here and an `rpc_nile_op` call for one is refused with the fixed `<op>:bad-args`.
    /// `nile_user_data` is not listed: it has both, the native `getAmazonUserInfo` and a `rustInvoke` arm.
    const NATIVE_ONLY_OPS: &[&str] = &[
        "nile_login",
        "nile_login_data",
        "nile_logout",
        "nile_version",
    ];

    use super::*;

    use std::sync::Mutex;
    use std::time::Instant;

    use gamelib_launch::runner::stream::LaunchLogSink;
    use gamelib_testutil::FakeHome;
    use serde_json::json;

    use crate::legendary_dispatch::tests::{
        launch_over, launch_over_with, sidecar_recording_ui_after, SeenFrames,
    };

    /// A plain Amazon app name (the crate refuses anything else as an argv word).
    const APP: &str = "amzn1.adg.product.0001";

    /// A context built without a window, over a fake home.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<NileCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux))
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    fn prepare() -> Value {
        json!({ "wine": { "path": "/host/bin" } })
    }

    /// `rpc_nile_op_over` with a host that must not be asked for (an op that takes none).
    fn rpc_without_host(
        ctx: Option<&Arc<NileCtx>>,
        op: &'static str,
        args: &[Value],
    ) -> Result<Value, String> {
        rpc_nile_op_over(
            ctx,
            op,
            args,
            || panic!("{op} takes no runner host"),
            || panic!("{op} takes no prepare host"),
        )
    }

    #[test]
    fn nile_dispatch_library_snapshot_is_not_ready_before_install() {
        assert_eq!(
            rpc_nile_op_over(None, "nile_library_snapshot", &[], host, prepare).unwrap_err(),
            "nile_library_snapshot:not-ready"
        );
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            rpc_nile_op("nile_library_snapshot", &[]).unwrap_err(),
            "nile_library_snapshot:not-ready"
        );
    }

    #[test]
    fn nile_dispatch_library_snapshot_answers_the_crates_snapshot_over_an_installed_context() {
        let home = FakeHome::new("nile-shell-snapshot-");
        let ctx = bare_ctx(&home);
        let answer = rpc_without_host(Some(&ctx), "nile_library_snapshot", &[]).unwrap();
        let mut keys: Vec<&str> = answer
            .as_object()
            .expect("the snapshot is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["entries", "installed", "rev"]);
        assert_eq!(answer, gamelib_nile::mirror::snapshot(&ctx).to_value());
    }

    #[test]
    fn nile_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("nile-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-snapshot-argument-31";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![json!(secret)],
                vec![json!({ "x": secret })],
                vec![json!(1), json!(secret)],
            ] {
                let err = rpc_nile_op_over(ctx, "nile_library_snapshot", &args, host, prepare)
                    .unwrap_err();
                assert_eq!(err, "nile_library_snapshot:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
            // The ops that take an app name refuse a wrong type and a surplus the same way, before and after the install.
            for (op, args) in [
                ("nile_repair", vec![json!(secret), json!(secret)]),
                ("nile_uninstall", vec![json!({ "x": secret })]),
                ("nile_install", vec![json!(secret)]),
                ("nile_stop_game", vec![json!(APP), json!(secret)]),
                ("nile_move_install", vec![json!(APP), json!(secret)]),
            ] {
                let err = rpc_nile_op_over(ctx, op, &args, host, prepare).unwrap_err();
                assert_eq!(err, format!("{op}:bad-args"));
                assert!(!err.contains(secret), "{op} echoed the input");
            }
            // An op with no generated decode is not an arm: refused with the same fixed text.
            let err = rpc_nile_op_over(ctx, "nile_not_an_arm", &[json!(secret)], host, prepare)
                .unwrap_err();
            assert_eq!(err, "nile_not_an_arm:bad-args");
            assert!(!err.contains(secret));
        }
    }

    /// Every op the shell has an arm for, with arguments of the shape the contract allows.
    fn sample_args(op: &str) -> Vec<Value> {
        match op {
            "nile_change_install_path" => vec![json!(APP), json!("/new/path")],
            "nile_change_version_pinned_status" | "nile_install_state" => {
                vec![json!(APP), json!(true)]
            }
            "nile_force_uninstall"
            | "nile_install_info"
            | "nile_repair"
            | "nile_stop"
            | "nile_uninstall"
            | "nile_update" => vec![json!(APP)],
            "nile_import" => vec![json!(APP), json!("/folder")],
            "nile_install" => vec![json!({ "appName": APP, "path": "/games" })],
            "nile_move_install" => vec![
                json!(APP),
                json!("/new/path"),
                json!({ "knownInstalls": [{ "key": "gog:1", "path": "/g" }], "protectedRoots": ["/protected"] }),
            ],
            "nile_stop_game" => vec![json!(APP), json!(true)],
            // `nile_is_logged_in`, `nile_library_snapshot`, `nile_list_updates`, `nile_probe_session`, `nile_refresh`,
            // `nile_refresh_installed`, `nile_user_data`.
            _ => vec![],
        }
    }

    /// The ops the shell routes over `rustInvoke`: every op in the crate's `ops` bar the native-only ones (`nile_native.rs`).
    fn routed_ops() -> Vec<&'static str> {
        gamelib_nile::ops()
            .into_iter()
            .filter(|op| !NATIVE_ONLY_OPS.contains(op))
            .collect()
    }

    #[test]
    fn nile_dispatch_every_routed_op_has_a_generated_decode_that_takes_its_sample_arguments() {
        // 17 channels of 92.3-01 plus the three sign-in reads of 92.3-15 (`nile_is_logged_in`, `nile_probe_session`, `nile_user_data`).
        assert_eq!(routed_ops().len(), 20, "{:?}", routed_ops());
        for op in routed_ops() {
            let args = sample_args(op);
            assert!(generated_decode(op, &args).is_ok(), "{op}");
            assert!(args.len() <= max_args(op), "{op}");
        }
    }

    #[test]
    fn nile_dispatch_only_the_crates_runner_host_ops_get_the_runner_host_appended() {
        for op in routed_ops() {
            let args = sample_args(op);
            let call = prepare_call(op, &args, host, prepare);
            if gamelib_nile::runner_host_ops().contains(&op) {
                assert_eq!(call.last(), Some(&host()), "{op}");
                assert_eq!(call.len(), args.len() + 1, "{op}");
                assert_eq!(&call[..args.len()], &args[..], "{op}");
            } else if PREPARE_HOST_OPS.contains(&op) {
                assert_eq!(call.last(), Some(&prepare()), "{op}");
                assert_eq!(call.len(), args.len() + 1, "{op}");
            } else {
                assert_eq!(call, args, "{op} takes no host");
            }
        }
        // The ops the router sends with a host are exactly these (the crate's list, narrowed to the ones with a channel).
        let mut with_host: Vec<&str> = routed_ops()
            .into_iter()
            .filter(|op| gamelib_nile::runner_host_ops().contains(op))
            .collect();
        with_host.sort_unstable();
        assert_eq!(
            with_host,
            [
                "nile_import",
                "nile_install",
                "nile_install_info",
                "nile_list_updates",
                "nile_probe_session",
                "nile_refresh",
                "nile_repair",
                "nile_uninstall",
                "nile_update"
            ]
        );
    }

    /// `nile_move_install` is sent `[appName, newInstallPath, { knownInstalls, protectedRoots }]` with no runner host (92.2-20 `## TS
    /// post-steps kept`, coordinator 2026-12-16), and its census reaches the crate untouched, a `null` census included (a census that
    /// could not be read, which the crate refuses on: T-92.3-03).
    #[test]
    fn nile_dispatch_move_install_reaches_the_crate_as_sent_with_no_host() {
        assert!(!gamelib_nile::runner_host_ops().contains(&"nile_move_install"));
        for census in [
            json!({ "knownInstalls": [{ "key": "gog:1", "path": "/g" }], "protectedRoots": ["/protected"] }),
            json!({ "knownInstalls": null, "protectedRoots": [] }),
            json!({ "knownInstalls": [] }),
        ] {
            let args = vec![json!(APP), json!("/new/path"), census];
            assert!(generated_decode("nile_move_install", &args).is_ok());
            assert_eq!(
                prepare_call(
                    "nile_move_install",
                    &args,
                    || panic!("no runner host"),
                    || panic!("no prepare host")
                ),
                args
            );
        }
        // An unknown member of the census is refused by the crate's own strict decode (the generated one reads the leading values
        // only), with the fixed text and before any move: it is never passed on.
        let home = FakeHome::new("nile-shell-move-census-");
        let ctx = bare_ctx(&home);
        let bad = vec![
            json!(APP),
            json!("/p"),
            json!({ "knownInstalls": null, "protectedRoots": [], "extra": 1 }),
        ];
        assert_eq!(
            rpc_without_host(Some(&ctx), "nile_move_install", &bad).unwrap_err(),
            "nile_move_install:bad-args"
        );
    }

    /// `nile_update` takes its worker count as `null` or leaves it out, and the host lands last either way.
    #[test]
    fn nile_dispatch_update_and_install_take_their_optional_arguments() {
        for sent in [
            vec![json!(APP)],
            vec![json!(APP), Value::Null],
            vec![json!(APP), json!(4)],
        ] {
            assert!(generated_decode("nile_update", &sent).is_ok(), "{sent:?}");
            assert!(sent.len() <= max_args("nile_update"));
            let call = prepare_call("nile_update", &sent, host, prepare);
            assert_eq!(&call[..sent.len()], &sent[..]);
            assert_eq!(call.last(), Some(&host()));
        }
        for sent in [
            json!({ "appName": APP, "path": "/p" }),
            json!({ "appName": APP, "path": "/p", "platformToInstall": "Windows", "maxWorkers": 4 }),
            json!({ "appName": APP, "path": "/p", "platformToInstall": null, "maxWorkers": null }),
        ] {
            assert!(
                generated_decode("nile_install", std::slice::from_ref(&sent)).is_ok(),
                "{sent}"
            );
        }
        // The install object is strict in the crate: a member nile does not read (Epic's `sdlList`) is the fixed bad-args, before
        // any run starts.
        let home = FakeHome::new("nile-shell-install-strict-");
        let ctx = bare_ctx(&home);
        let strict = rpc_nile_op_over(
            Some(&ctx),
            "nile_install",
            &[json!({ "appName": APP, "path": "/p", "sdlList": [] })],
            host,
            prepare,
        );
        assert_eq!(strict.unwrap_err(), "nile_install:bad-args");
    }

    /// `nile_stop_game` is a launch-slice op over the production launcher steps: with the wine stop off it ends the tracked run and
    /// answers `null`, and the shell's prepare host is the last argument the crate sees.
    #[test]
    fn nile_dispatch_stop_game_answers_null_over_an_installed_context() {
        let home = FakeHome::new("nile-shell-stop-game-");
        let ctx = bare_ctx(&home);
        let answer = rpc_nile_op_over(
            Some(&ctx),
            "nile_stop_game",
            &[json!(APP), json!(false)],
            || panic!("nile_stop_game takes no runner host"),
            launch_dispatch::prepare_host,
        )
        .unwrap();
        assert_eq!(answer, Value::Null);
        // Before the install it is not ready, and the prepare host is never read.
        assert_eq!(
            rpc_nile_op_over(
                None,
                "nile_stop_game",
                &[json!(APP), json!(false)],
                || panic!("no runner host"),
                || panic!("no prepare host")
            )
            .unwrap_err(),
            "nile_stop_game:not-ready"
        );
    }

    /// What a context logged, as the message text only (the level and prefix are fixed by the call under test).
    #[derive(Default)]
    struct RecordingLogSink {
        lines: Mutex<Vec<String>>,
    }

    impl LaunchLogSink for RecordingLogSink {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<gamelib_log::TargetBatch>) {}
        fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
            self.lines.lock().unwrap().push(msg.to_string());
        }
    }

    /// Writes `installed.json` with one record per id.
    fn seed_installed(ctx: &NileCtx, ids: &[&str]) {
        std::fs::create_dir_all(&ctx.paths.nile_config).unwrap();
        let records: Vec<Value> = ids
            .iter()
            .map(|id| json!({ "id": id, "version": "1.0", "path": "/games/x", "size": 1 }))
            .collect();
        std::fs::write(&ctx.paths.installed_json, Value::Array(records).to_string()).unwrap();
    }

    /// A context over a fake home whose UI is the recording sidecar sink (`before` runs ahead of each frame: a slow or stalled
    /// pipe) and whose log sink is `sink`.
    fn mirror_ctx(
        home: &FakeHome,
        seen: &SeenFrames,
        sink: &Arc<RecordingLogSink>,
        before: impl Fn() + Send + Sync + 'static,
    ) -> Arc<NileCtx> {
        let launch = Arc::try_unwrap(launch_over_with(
            home.root(),
            Some(sidecar_recording_ui_after(seen, before)),
        ))
        .ok()
        .expect("the launch context has one owner")
        .with_log_sink(sink.clone());
        Arc::new(build_ctx(Arc::new(launch), Platform::Linux))
    }

    fn nile_frames(seen: &SeenFrames) -> Vec<Value> {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == "nileLibraryChanged")
            .filter_map(|(_, args)| args.first().cloned())
            .collect()
    }

    /// A library-changing op replies only after its frame is out. The sidecar sink is slow (100 ms a frame), so a reply that did not
    /// wait would find the recording empty; the test never calls `wait_idle` itself.
    #[test]
    fn nile_dispatch_a_library_changing_op_replies_after_its_frame_was_handed_to_the_ui() {
        let home = FakeHome::new("nile-shell-reply-order-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx(&home, &seen, &sink, || {
            std::thread::sleep(Duration::from_millis(100))
        });
        seed_installed(&ctx, &["amzn1.adg.product.0001"]);
        let answer = rpc_without_host(Some(&ctx), "nile_refresh_installed", &[]).unwrap();
        assert_eq!(answer, Value::Null);
        let frames = nile_frames(&seen);
        assert_eq!(
            frames.len(),
            1,
            "the frame was out before the reply: {frames:?}"
        );
        assert_eq!(frames[0]["rev"], json!(1));
        assert!(sink.lines.lock().unwrap().is_empty(), "nothing was logged");
    }

    /// A read op does not wait: a writer held busy by the UI (a pipe that stalled) does not delay `nile_library_snapshot`.
    #[test]
    fn nile_dispatch_a_read_op_does_not_wait_for_the_mirror_writer() {
        let home = FakeHome::new("nile-shell-read-nowait-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx(&home, &seen, &sink, move || {
            let mut open = held.0.lock().unwrap();
            while !*open {
                open = held.1.wait(open).unwrap();
            }
        });
        seed_installed(&ctx, &["amzn1.adg.product.0001"]);
        // The write queues a frame and the writer blocks inside the sink on it.
        gamelib_nile::library::load::refresh_installed(&ctx);
        let started = Instant::now();
        let _ = rpc_without_host(Some(&ctx), "nile_library_snapshot", &[]);
        let waited = started.elapsed();
        assert!(
            !gamelib_nile::mirror::wait_idle(&ctx, Duration::from_millis(10)),
            "the writer is still held, so the read really ran against a busy writer"
        );
        // Let the writer finish before the context goes away.
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_nile::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        assert!(
            waited < MIRROR_REPLY_BOUND / 2,
            "a read waited {waited:?} for the writer"
        );
    }

    /// A writer that never goes idle does not withhold the op's own answer: the reply goes out after [`MIRROR_REPLY_BOUND`], with
    /// one fixed line in the log.
    #[test]
    fn nile_dispatch_a_stalled_writer_delays_the_reply_by_the_bound_and_logs_one_fixed_line() {
        let home = FakeHome::new("nile-shell-stalled-writer-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx(&home, &seen, &sink, move || {
            let mut open = held.0.lock().unwrap();
            while !*open {
                open = held.1.wait(open).unwrap();
            }
        });
        seed_installed(&ctx, &["amzn1.adg.product.0001"]);
        let started = Instant::now();
        let answer = rpc_without_host(Some(&ctx), "nile_refresh_installed", &[]);
        let waited = started.elapsed();
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_nile::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        assert!(
            answer.is_ok(),
            "the op's own result is never withheld: {answer:?}"
        );
        assert!(waited >= MIRROR_REPLY_BOUND, "waited only {waited:?}");
        assert!(waited < MIRROR_REPLY_BOUND * 3, "waited {waited:?}");
        assert_eq!(
            *sink.lines.lock().unwrap(),
            vec![MIRROR_WAIT_WARNING.to_string()]
        );
    }

    /// READY asks for the whole picture again: exactly one `nileLibraryChanged` frame at the library's current `rev`, not one per
    /// entry, through the context's real sidecar sink (a headless context only bumps `rev`).
    #[test]
    fn nile_dispatch_sidecar_ready_resends_one_full_mirror_frame_through_the_contexts_ui() {
        let home = FakeHome::new("nile-shell-ready-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx(&home, &seen, &sink, || {});
        seed_installed(&ctx, &["amzn1.adg.product.0001", "amzn1.adg.product.0002"]);
        // Before the sidecar existed a library write sent a frame that went nowhere.
        gamelib_nile::library::load::refresh_installed(&ctx);
        assert!(gamelib_nile::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        let before = nile_frames(&seen).len();

        on_sidecar_ready_nile_over(Some(&ctx));
        assert!(gamelib_nile::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        let frames = nile_frames(&seen);
        assert_eq!(frames.len(), before + 1, "one frame, not one per entry");
        let frame = frames.last().unwrap();
        assert_eq!(frame["kind"], json!("full"));
        assert_eq!(frame["installed"].as_array().unwrap().len(), 2);
        assert_eq!(
            frame["rev"],
            gamelib_nile::mirror::snapshot(&ctx).to_value()["rev"],
            "a full frame at the library's current rev"
        );
        // The crate's writer logs the counts of the full frame it handed over.
        assert!(
            sink.lines
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.starts_with(gamelib_nile::mirror::FULL_FRAME_LOG)),
            "the full frame line was not logged"
        );
    }

    /// A READY before `install` (no context): nothing to resend and nothing to panic over.
    #[test]
    fn nile_dispatch_sidecar_ready_with_no_context_sends_nothing() {
        on_sidecar_ready_nile_over(None);
        // The process-wide context is unset in a unit test, so the production entry is the same no-op.
        on_sidecar_ready_nile();
        assert!(nile_ctx().is_none());
    }

    /// The boot task reads nile's two files into the library (one mirror frame) and, signed out, the sync after it is a no-op that
    /// spawns nothing; it leaves no registrant behind.
    #[test]
    fn nile_dispatch_boot_loads_the_library_and_leaves_no_registrant() {
        let home = FakeHome::new("nile-shell-boot-load-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx(&home, &seen, &sink, || {});
        seed_installed(&ctx, &["amzn1.adg.product.0001", "amzn1.adg.product.0002"]);
        assert_eq!(gamelib_nile::mirror::snapshot(&ctx).installed.len(), 0);
        let shutdown = ctx.shutdown().clone();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            shutdown.clone(),
            host(),
            BOOT_INIT_TIMEOUT,
        ));
        assert_eq!(gamelib_nile::mirror::snapshot(&ctx).installed.len(), 2);
        assert!(gamelib_nile::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        assert!(!nile_frames(&seen).is_empty(), "the load queued a frame");
        let budget = gamelib_core::shutdown::ExitBudget::DEFAULT.drain_budget();
        assert_eq!(shutdown.drain(budget), Vec::<&'static str>::new());
    }

    /// An exit that has begun ends the boot at once and loads nothing: the token is raced first.
    #[test]
    fn nile_dispatch_boot_does_nothing_once_the_shutdown_has_begun() {
        let home = FakeHome::new("nile-shell-boot-cancelled-");
        let ctx = bare_ctx(&home);
        seed_installed(&ctx, &["amzn1.adg.product.0001"]);
        let shutdown = ctx.shutdown().clone();
        let budget = gamelib_core::shutdown::ExitBudget::DEFAULT.drain_budget();
        assert_eq!(shutdown.drain(budget), Vec::<&'static str>::new());
        let started = Instant::now();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            shutdown.clone(),
            host(),
            BOOT_INIT_TIMEOUT,
        ));
        assert_eq!(gamelib_nile::mirror::snapshot(&ctx).installed.len(), 0);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// The boot task is started by `install` (once) and the READY hook is wired. Nothing else calls it: `main.rs` and `sidecar.rs`
    /// reach the boot only through `install` and the READY resend.
    #[test]
    fn nile_dispatch_the_boot_is_started_by_install_and_the_ready_hook_is_wired() {
        let main = include_str!("main.rs");
        let sidecar = include_str!("sidecar.rs");
        assert!(!main.contains("nile_dispatch::start_boot"));
        assert!(!sidecar.contains("nile_dispatch::start_boot"));
        let production = production_source();
        assert!(production.contains("Some(start_boot(ctx, shutdown))"));
        assert_eq!(production.matches("start_boot(ctx").count(), 1);
        assert!(production.contains("install_over(\n        &NILE_CTX,"));
        assert!(sidecar.contains("crate::nile_dispatch::on_sidecar_ready_nile();"));
        assert!(main.contains("nile_dispatch::install(app.handle());"));
    }

    /// `install` over a context starts the boot once: the task loads the stored library into the mirror and releases its registrant
    /// when it ends. A second install keeps the first context and starts no second boot.
    #[test]
    fn nile_dispatch_install_starts_the_boot_once_and_a_second_install_starts_none() {
        let home = FakeHome::new("nile-shell-install-boot-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx(&home, &seen, &sink, || {});
        seed_installed(&ctx, &["amzn1.adg.product.0001", "amzn1.adg.product.0002"]);
        let slot: OnceLock<Arc<NileCtx>> = OnceLock::new();
        let shutdown = ctx.shutdown().clone();

        let first = install_over(&slot, Arc::clone(&ctx), shutdown.clone())
            .expect("the first install starts the boot");
        tauri::async_runtime::block_on(first).expect("the boot task ended");
        assert_eq!(gamelib_nile::mirror::snapshot(&ctx).installed.len(), 2);
        assert!(gamelib_nile::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        assert!(
            !nile_frames(&seen).is_empty(),
            "the boot's load queued a frame"
        );
        // The sidecar's READY then asks for the whole picture: the first full frame, at the rev the boot reached, is the one the
        // crate's writer logs (`nile library mirror: full frame sent rev=<n> entries=<n>`).
        on_sidecar_ready_nile_over(Some(&ctx));
        assert!(gamelib_nile::mirror::wait_idle(
            &ctx,
            Duration::from_secs(5)
        ));
        assert!(
            sink.lines
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.starts_with(gamelib_nile::mirror::FULL_FRAME_LOG)),
            "the first full frame after the boot was not logged"
        );
        let budget = gamelib_core::shutdown::ExitBudget::DEFAULT.drain_budget();
        assert_eq!(
            shutdown.drain(budget),
            Vec::<&'static str>::new(),
            "the boot's registrant is released when it finishes"
        );

        let other = bare_ctx(&home);
        assert!(
            install_over(&slot, other, shutdown).is_none(),
            "a second install starts no second boot"
        );
        assert!(
            Arc::ptr_eq(slot.get().unwrap(), &ctx),
            "the first context stays"
        );
    }

    /// The call sites are pinned in the source: a test cannot start `run_setup`, and the install must follow the GOG one.
    #[test]
    fn nile_dispatch_run_setup_installs_the_context_after_the_gog_one() {
        let main = include_str!("main.rs");
        let gog = main
            .find("gog_dispatch::install(app.handle());")
            .expect("the GOG install");
        let nile = main
            .find("nile_dispatch::install(app.handle());")
            .expect("the nile install");
        assert!(gog < nile, "nile installs after gog");
    }

    #[test]
    fn nile_dispatch_install_builds_over_the_launch_context_and_logs_nothing() {
        let source = production_source();
        // Built over the launch context (the TS abort registry's forward ends the run through it): no launch context, no nile one.
        assert!(source.contains("launch_dispatch::launch_ctx()"));
        assert!(source.contains("Arc::clone(launch)"));
        assert!(source.contains("humble_login::ShellLoginWindow::new(app.clone())"));
        // T-92.3-01: no argument, path, token, account or app name is formatted into a log line or an answer.
        assert!(!source.contains("format!("));
        assert!(!source.contains("shell_log"));
        // The arm appends the shell's runner host, never one the sidecar sent, and the library-changing ops wait for the writer.
        assert!(source.contains("launch_dispatch::runner_host"));
        assert!(source.contains("NileLibrarySnapshotArgs::from_args(args)"));
        assert!(source.contains("LIBRARY_CHANGING_OPS.contains(&op)"));
        // The boot is held to the shutdown contract: a registrant for its in-flight time, every wait bounded.
        assert!(source.contains("shutdown.register(BOOT_REGISTRANT)"));
        assert!(source.contains("tokio::time::timeout(bound, work)"));
    }

    /// The production half of this file (the test module cut off).
    fn production_source() -> &'static str {
        let source = include_str!("nile_dispatch.rs");
        &source[..source.find("#[cfg(test)]").unwrap()]
    }
}
