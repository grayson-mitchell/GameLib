//! The shell's side of the Amazon services (Phase 92.3, STO-03, D-17, D-20, D-21): the one [`NileCtx`] and the in-process arms
//! over the Tauri-free `gamelib-nile` crate. The nile twin of `gog_dispatch.rs`.
//!
//! The shell calls these ops in process; there is no Node process. The callers are the native handlers (`refresh_native`,
//! `import_native`, `move_native`, `game_control_native`, `updates_native`, `uninstall_native`, `game_native`), each through
//! [`rpc_nile_op`]; no native channel is registered in this file. The renderer never reaches the arms directly. The ops of the
//! crate that have no arm here are native-only (`nile_native.rs`, the download queue, the launch hook) or are called straight
//! into the crate (the sign-in owner and `getAmazonUserInfo`).
//!
//! The context holds the shell's real login window ([`humble_login::ShellLoginWindow`], installed by [`install`]). A unit test
//! builds a context without one ([`build_ctx`]), because a window needs an `AppHandle`.
//!
//! One `Arc<NileCtx>` is built in `run_setup` right after the GOG context, over that same `Arc<LaunchCtx>`: a runner call shares
//! the launch context's abort table and shutdown token, so the TS abort registry's forward to `launch_runner_abort` ends a Rust
//! nile run. Building it spawns nothing and waits on nothing. An op before [`install`] answers `<op>:not-ready`.
//!
//! **The boot task ([`start_boot`], 92.3-12).** [`install`] starts it, once, as GOG's does: there is no TypeScript nile manager,
//! so this is the only nile library writer. It holds one
//! `nile-boot-task` registrant, reads nile's two files into the library (`nile_library_load`) and then runs the
//! sync the TS `init()` started unawaited (`nile_refresh`, a no-op when signed out), each under [`BOOT_INIT_TIMEOUT`] and the
//! shutdown token. The TS init's one-time copy of a pre-existing global nile config folder (a Heroic-era layout) is not ported:
//! this project has no installed base to migrate (confirmed at the switch).
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`), the app folder, user-data folder and tools
//! path (the launch context's engine paths, which are the ones `appPaths.ts` derives) and, per call, the runner host (the
//! environment a child inherits and the `PATH`, [`launch_dispatch::runner_host`]), which no caller supplies (T-88.1-14).
//!
//! T-92.3-01 (T-28-04 / T-91-43): nothing here formats an argument, a path, a token, an account name or an app name into a log
//! line or an error. A rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate
//! decodes the arguments strictly again.

use super::*;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::runner_log;
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};

use crate::inprocess_args::{
    NileChangeInstallPathArgs, NileChangeVersionPinnedStatusArgs, NileImportArgs,
    NileInstallInfoArgs, NileInstallStateArgs, NileListUpdatesArgs, NileMoveInstallArgs,
    NileRefreshArgs, NileRefreshInstalledArgs, NileRepairArgs, NileStopArgs, NileStopGameArgs,
    NileUninstallArgs,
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
        "nile_import" => NileImportArgs::from_args(args).map(|_| ()),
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
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the shell's callers (the host is the shell's, appended after). The generated decode reads the
/// leading values and ignores a surplus, so a call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        "nile_move_install" => 3,
        "nile_change_install_path"
        | "nile_change_version_pinned_status"
        | "nile_import"
        | "nile_install_state"
        | "nile_stop_game" => 2,
        "nile_install_info" | "nile_repair" | "nile_stop" | "nile_uninstall" => 1,
        // `nile_library_snapshot`, `nile_list_updates`, `nile_refresh`, `nile_refresh_installed` and anything else: none.
        _ => 0,
    }
}

/// The ops whose last argument is the shell's prepare host (the wine host the wineserver stop runs under, T-88.1-26), not the
/// runner host: the crate's `runner_host_ops` does not list them, so the shell names them itself.
const PREPARE_HOST_OPS: &[&str] = &["nile_stop_game"];

/// The argument list the crate is handed for `op`, from what the caller sent: the runner host (the shell's own facts,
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
/// equal to the arm's own name), `args` are what the caller sent. The generated decode and the arity run first, so a bad call
/// is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the crate over
/// [`prepare_call`]'s arguments. The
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
    gamelib_nile::dispatch_sync(op, &call, ctx)
}

/// The nile arms: one shared body for every op the shell's native handlers call in process, each caller naming its own op.
pub(crate) fn rpc_nile_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_nile_op_over(
        nile_ctx(),
        op,
        args,
        launch_dispatch::runner_host,
        launch_dispatch::prepare_host,
    )
}

/// The whole boot init, and then the sync, each must end inside this (shutdown contract rule 4: boot work is bounded). It is the
/// legendary library's one bound, shared so the stores cannot drift. A slower disk or a hung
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
/// library load (nile's `library.json` and `installed.json` into memory) runs first so the
/// stored library is there at once; then the sync the TS `init()` started unawaited (`nile_refresh`: a no-op when signed out, a single flight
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
    // Claimed before the task exists, so no run of this boot can write ahead of the rotation (quick 261229-c3i).
    runner_log::claim_rotation(&ctx.launch, gamelib_core::paths::LogRunner::Nile);
    tauri::async_runtime::spawn(boot(ctx, shutdown))
}

// Argument decoders moved here from the generated contract, unchanged (98.5-10): the wire that shared them is gone and
// this handler still calls the same op in process.

#[derive(Debug, Clone, Copy)]
pub(crate) struct NileLibrarySnapshotArgs;

impl NileLibrarySnapshotArgs {
    pub(crate) fn from_args(_args: &[Value]) -> Result<Self, String> {
        Ok(Self)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// The ops of the crate's `ops` that have no arm here: the shell calls them in process some other way (`nile_native.rs`, the
    /// download queue, the launch hook, the sign-in owner), so they have no generated decode and an `rpc_nile_op` call for one is
    /// refused with the fixed `<op>:bad-args`.
    /// The three sign-in reads are listed since quick 261223-m5k: no caller reaches them through [`rpc_nile_op`]. The sign-in owner
    /// calls `nile_is_logged_in` and `nile_probe_session` in process through the crate, and `nile_user_data` is the native
    /// `getAmazonUserInfo`.
    /// `nile_force_uninstall` is listed since 98.2-11: its channel is retired, and the launch hook calls the function.
    /// `nile_install` and `nile_update` are listed since 98.3-15: their channels are retired, and the download queue runs them in
    /// process over the context.
    const NATIVE_ONLY_OPS: &[&str] = &[
        "nile_force_uninstall",
        "nile_install",
        "nile_is_logged_in",
        "nile_login",
        "nile_login_data",
        "nile_logout",
        "nile_probe_session",
        "nile_update",
        "nile_user_data",
        "nile_version",
    ];

    use super::*;

    use std::time::Instant;

    use gamelib_testutil::FakeHome;
    use serde_json::json;

    use crate::legendary_dispatch::tests::{
        launch_over, previous_session, runner_log_path, WriterSink,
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
        assert_eq!(answer, gamelib_nile::library::snapshot(&ctx).to_value());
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
            "nile_install_info" | "nile_repair" | "nile_stop" | "nile_uninstall" => {
                vec![json!(APP)]
            }
            "nile_import" => vec![json!(APP), json!("/folder")],
            "nile_move_install" => vec![
                json!(APP),
                json!("/new/path"),
                json!({ "knownInstalls": [{ "key": "gog:1", "path": "/g" }], "protectedRoots": ["/protected"] }),
            ],
            "nile_stop_game" => vec![json!(APP), json!(true)],
            // `nile_library_snapshot`, `nile_list_updates`, `nile_refresh`, `nile_refresh_installed`.
            _ => vec![],
        }
    }

    /// The ops the shell routes through `rpc_nile_op`: every op in the crate's `ops` bar the native-only ones.
    fn routed_ops() -> Vec<&'static str> {
        gamelib_nile::ops()
            .into_iter()
            .filter(|op| !NATIVE_ONLY_OPS.contains(op))
            .collect()
    }

    #[test]
    fn nile_dispatch_every_routed_op_has_a_generated_decode_that_takes_its_sample_arguments() {
        // 17 channels of 92.3-01 plus the three sign-in reads of 92.3-15 (`nile_is_logged_in`, `nile_probe_session`, `nile_user_data`).
        // 98.2-11: 20 -> 19, `nile_force_uninstall` left the arms.
        // 98.3-15: 19 -> 17, `nile_install` and `nile_update` left the arms.
        // quick 261223-m5k: 17 -> 14, the three sign-in reads are native-only: no caller reaches them through `rpc_nile_op`.
        assert_eq!(routed_ops().len(), 14, "{:?}", routed_ops());
        for op in routed_ops() {
            let args = sample_args(op);
            assert!(generated_decode(op, &args).is_ok(), "{op}");
            assert!(args.len() <= max_args(op), "{op}");
        }
    }

    /// Every native-only op is one the crate lists, and none has a decode here: an `rpc_nile_op` call for one is the fixed
    /// `<op>:bad-args`, as GOG's native-only ops are.
    #[test]
    fn nile_dispatch_every_native_only_op_is_a_crate_op_with_no_decode_here() {
        for op in NATIVE_ONLY_OPS {
            assert!(gamelib_nile::ops().contains(op), "{op}");
            assert!(generated_decode(op, &[]).is_err(), "{op} has a decode");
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
                "nile_install_info",
                "nile_list_updates",
                "nile_refresh",
                "nile_repair",
                "nile_uninstall"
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

    /// Writes `installed.json` with one record per id.
    fn seed_installed(ctx: &NileCtx, ids: &[&str]) {
        std::fs::create_dir_all(&ctx.paths.nile_config).unwrap();
        let records: Vec<Value> = ids
            .iter()
            .map(|id| json!({ "id": id, "version": "1.0", "path": "/games/x", "size": 1 }))
            .collect();
        std::fs::write(&ctx.paths.installed_json, Value::Array(records).to_string()).unwrap();
    }

    /// The boot task reads nile's two files into the library and, signed out, the sync after it is a no-op that
    /// spawns nothing; it leaves no registrant behind.
    #[test]
    fn nile_dispatch_boot_loads_the_library_and_leaves_no_registrant() {
        let home = FakeHome::new("nile-shell-boot-load-");
        let ctx = bare_ctx(&home);
        seed_installed(&ctx, &["amzn1.adg.product.0001", "amzn1.adg.product.0002"]);
        assert_eq!(gamelib_nile::library::snapshot(&ctx).installed.len(), 0);
        let shutdown = ctx.shutdown().clone();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            shutdown.clone(),
            host(),
            BOOT_INIT_TIMEOUT,
        ));
        assert_eq!(gamelib_nile::library::snapshot(&ctx).installed.len(), 2);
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
        assert_eq!(gamelib_nile::library::snapshot(&ctx).installed.len(), 0);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// The boot task is started by `install` (once). Nothing else calls it: `main.rs` reaches the boot only through `install`.
    #[test]
    fn nile_dispatch_the_boot_is_started_by_install() {
        let main = include_str!("main.rs");
        assert!(!main.contains("nile_dispatch::start_boot"));
        let production = production_source();
        assert!(production.contains("Some(start_boot(ctx, shutdown))"));
        assert_eq!(production.matches("start_boot(ctx").count(), 1);
        assert!(production.contains("install_over(\n        &NILE_CTX,"));
        assert!(main.contains("nile_dispatch::install(app.handle());"));
    }

    /// `install` over a context starts the boot once: the task loads the stored library and releases its registrant
    /// when it ends. A second install keeps the first context and starts no second boot.
    #[test]
    fn nile_dispatch_install_starts_the_boot_once_and_a_second_install_starts_none() {
        let home = FakeHome::new("nile-shell-install-boot-");
        let ctx = bare_ctx(&home);
        seed_installed(&ctx, &["amzn1.adg.product.0001", "amzn1.adg.product.0002"]);
        let slot: OnceLock<Arc<NileCtx>> = OnceLock::new();
        let shutdown = ctx.shutdown().clone();

        let first = install_over(&slot, Arc::clone(&ctx), shutdown.clone())
            .expect("the first install starts the boot");
        tauri::async_runtime::block_on(first).expect("the boot task ended");
        assert_eq!(gamelib_nile::library::snapshot(&ctx).installed.len(), 2);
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
        // The arm appends the shell's runner host, never one a caller sent.
        assert!(source.contains("launch_dispatch::runner_host"));
        assert!(source.contains("NileLibrarySnapshotArgs::from_args(args)"));
        // The boot is held to the shutdown contract: a registrant for its in-flight time, every wait bounded.
        assert!(source.contains("shutdown.register(BOOT_REGISTRANT)"));
        assert!(source.contains("tokio::time::timeout(bound, work)"));
    }

    /// The production half of this file (the test module cut off).
    fn production_source() -> &'static str {
        let source = include_str!("nile_dispatch.rs");
        &source[..source.find("#[cfg(test)]").unwrap()]
    }

    // ---------------------------------------------------------------------------------------------------------
    // The runner log rotates once per boot (quick 261229-c3i)
    // ---------------------------------------------------------------------------------------------------------

    /// A boot context over `home` whose logs go through `sink`; the binary does not exist, so a run through the
    /// production seam starts no program and still writes its lines.
    fn logged_ctx(home: &FakeHome, sink: Arc<WriterSink>, disable_logs: bool) -> Arc<NileCtx> {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": {
                "altNileBin": home.root().join("no-such").join("nile"),
                "disableLogs": disable_logs
            } })
            .to_string(),
        )
        .unwrap();
        let launch = Arc::try_unwrap(launch_over(home.root()))
            .ok()
            .expect("the launch context has one owner")
            .with_log_sink(sink);
        Arc::new(build_ctx(Arc::new(launch), Platform::Linux))
    }

    fn run_once(ctx: &Arc<NileCtx>) {
        let ran = tauri::async_runtime::block_on(gamelib_nile::runner::run_nile(
            ctx,
            &gamelib_nile::command::NileCommand::Version,
            gamelib_nile::runner::RunOptions::default(),
            &gamelib_launch::runner::call_runner::RunnerHost::default(),
            Arc::new(gamelib_launch::runner::stream::NullSink),
        ))
        .expect("the run was prepared");
        assert!(ran.error.is_some(), "there is no binary to run");
    }

    fn commands_in(log: &str) -> usize {
        std::fs::read_to_string(log)
            .expect("a log")
            .matches("nile --version")
            .count()
    }

    /// The previous session's log moves to `.old` once, the claim is made before `start_boot` returns, so a run that
    /// starts straight after it lands in the new file, and a second run in the same boot appends.
    #[test]
    fn nile_dispatch_the_boot_rotates_the_runner_log_once_and_a_second_run_appends() {
        let home = FakeHome::new("nile-shell-runner-log-");
        let log = runner_log_path(&home, "nile");
        previous_session(&log);
        std::fs::write(format!("{log}.old"), "two sessions ago\n").unwrap();
        let sink = WriterSink::over(&home);
        let ctx = logged_ctx(&home, sink.clone(), false);

        let handle = start_boot(Arc::clone(&ctx), ctx.shutdown().clone());
        assert_eq!(
            *sink.claims.lock().unwrap(),
            [std::thread::current().id()],
            "one claim, made by start_boot itself and not by the task it spawned"
        );
        run_once(&ctx);
        tauri::async_runtime::block_on(handle).expect("the boot task ended");
        sink.flush();
        assert_eq!(
            std::fs::read_to_string(format!("{log}.old")).unwrap(),
            "previous session\n"
        );
        assert!(!std::fs::read_to_string(&log)
            .unwrap()
            .contains("previous session"));
        let after_boot = commands_in(&log);
        assert!(after_boot > 0, "the run landed in the new file");

        run_once(&ctx);
        sink.flush();
        assert_eq!(
            std::fs::read_to_string(format!("{log}.old")).unwrap(),
            "previous session\n",
            "a second run rotated nothing"
        );
        assert!(commands_in(&log) > after_boot, "a second run appended");
    }

    #[test]
    fn nile_dispatch_disabled_logs_move_and_write_nothing() {
        let home = FakeHome::new("nile-shell-runner-log-off-");
        let log = runner_log_path(&home, "nile");
        previous_session(&log);
        let sink = WriterSink::over(&home);
        let ctx = logged_ctx(&home, sink.clone(), true);

        let handle = start_boot(Arc::clone(&ctx), ctx.shutdown().clone());
        run_once(&ctx);
        tauri::async_runtime::block_on(handle).expect("the boot task ended");
        sink.flush();

        assert_eq!(std::fs::read_to_string(&log).unwrap(), "previous session\n");
        assert!(!std::path::Path::new(&format!("{log}.old")).exists());
    }
}
