//! The shell's side of the GOG services (Phase 92.1, STO-02, D-17, D-20, D-21): the one [`GogCtx`] and the `rustInvoke`
//! arms over the Tauri-free `gamelib-gog` crate.
//!
//! The ops here sit behind cross-runner channels, so they stay sidecar-reached (D-20, D-21): the 92.1 router calls them
//! through `requestRustInvoke`, and no native channel is registered in this file. The renderer never reaches them.
//!
//! The context holds the shell's real login window ([`humble_login::ShellLoginWindow`], installed by [`install`]). A unit
//! test builds a context without one ([`build_ctx`]), because a window needs an `AppHandle`.
//!
//! One `Arc<GogCtx>` is built in `run_setup` right after the legendary context, over that same `Arc<LaunchCtx>`: a runner
//! call shares the launch context's abort table and shutdown token, so the TS abort registry's forward to
//! `launch_runner_abort` ends a Rust gogdl run. Building it spawns nothing and waits on nothing; there is no boot task
//! here (92.1-08 adds it, so the Rust GOG library does not refresh beside the TypeScript one). An op before [`install`]
//! answers `<op>:not-ready`.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`), the app folder, user-data folder and
//! tools path (the launch context's engine paths, which are the ones `appPaths.ts` derives) and, per call, the runner host
//! (the environment a child inherits and the `PATH`, [`launch_dispatch::runner_host`]), which the sidecar must not send
//! (T-88.1-14).
//!
//! T-28-04 / T-91-43: nothing here formats an argument, a path, a token or an app name into a log line or an error. A
//! rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate decodes the
//! arguments strictly again.

use super::*;

use gamelib_engine::config as engine_config;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_log::{Level, Prefix};
use serde_json::json;

use crate::ipc_contract::{
    GogAchievementsArgs, GogAchievementsClearArgs, GogApplyMacArchArgs, GogChangePinnedStatusArgs,
    GogCheckOfflineInstallerArgs, GogClearCacheArgs, GogDefaultSavePathsArgs, GogExecutableArgs,
    GogExtraInfoArgs, GogForceUninstallArgs, GogImportArgs, GogInstallArgs, GogInstallInfoArgs,
    GogLaunchOptionsArgs, GogLibrarySnapshotArgs, GogListUpdateableArgs, GogMoveInstallArgs,
    GogPlaytimeGetArgs, GogPresenceSettingChangedArgs, GogProbeSessionArgs, GogProductApiArgs,
    GogRedistQueueElementArgs, GogRefreshArgs, GogRefreshInstalledArgs, GogRepairArgs,
    GogSyncSavesArgs, GogUninstallArgs, GogUpdateArgs,
};

/// The one context, set once by [`install`].
static GOG_CTX: OnceLock<Arc<GogCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn gog_ctx() -> Option<&'static Arc<GogCtx>> {
    GOG_CTX.get()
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
/// `toolsPath`), laid out as `deriveGogPaths` lays them out.
pub(crate) fn build_ctx(launch: Arc<LaunchCtx>, platform: Platform) -> GogCtx {
    let paths = GogPaths::derive(
        &launch.engine.paths.app_folder,
        &launch.engine.paths.user_data,
        &launch.engine.paths.tools_path,
    );
    GogCtx::new(launch, paths, platform)
}

/// Builds the one context and stores it. Called from `run_setup` after the legendary context; without a launch context there
/// is nothing to build over and every GOG channel keeps answering not-ready. A second call is ignored (the first context
/// stays). The context carries the shell's login window (D-17): the sign-out's storage and cookie steps drive it, and without
/// one a wipe step fails at its start.
pub(crate) fn install(app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    let ctx = build_ctx(Arc::clone(launch), platform())
        .with_login_window(Arc::new(humble_login::ShellLoginWindow::new(app.clone())));
    // A second call keeps the first context.
    let _ = GOG_CTX.set(Arc::new(ctx));
}

/// The generated decode of each channel's own arguments (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no
/// generated decode here is not an arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "gog_library_snapshot" => GogLibrarySnapshotArgs::from_args(args).map(|_| ()),
        "gog_install_info" => GogInstallInfoArgs::from_args(args).map(|_| ()),
        "gog_list_updateable" => GogListUpdateableArgs::from_args(args).map(|_| ()),
        "gog_extra_info" => GogExtraInfoArgs::from_args(args).map(|_| ()),
        "gog_launch_options" => GogLaunchOptionsArgs::from_args(args).map(|_| ()),
        "gog_refresh" => GogRefreshArgs::from_args(args).map(|_| ()),
        "gog_refresh_installed" => GogRefreshInstalledArgs::from_args(args).map(|_| ()),
        "gog_apply_mac_arch" => GogApplyMacArchArgs::from_args(args).map(|_| ()),
        "gog_change_pinned_status" => GogChangePinnedStatusArgs::from_args(args).map(|_| ()),
        "gog_executable" => GogExecutableArgs::from_args(args).map(|_| ()),
        "gog_product_api" => GogProductApiArgs::from_args(args).map(|_| ()),
        "gog_check_offline_installer" => GogCheckOfflineInstallerArgs::from_args(args).map(|_| ()),
        "gog_uninstall" => GogUninstallArgs::from_args(args).map(|_| ()),
        "gog_install" => GogInstallArgs::from_args(args).map(|_| ()),
        "gog_update" => GogUpdateArgs::from_args(args).map(|_| ()),
        "gog_move_install" => GogMoveInstallArgs::from_args(args).map(|_| ()),
        "gog_repair" => GogRepairArgs::from_args(args).map(|_| ()),
        "gog_import" => GogImportArgs::from_args(args).map(|_| ()),
        "gog_force_uninstall" => GogForceUninstallArgs::from_args(args).map(|_| ()),
        "gog_default_save_paths" => GogDefaultSavePathsArgs::from_args(args).map(|_| ()),
        "gog_sync_saves" => GogSyncSavesArgs::from_args(args).map(|_| ()),
        "gog_redist_queue_element" => GogRedistQueueElementArgs::from_args(args).map(|_| ()),
        "gog_probe_session" => GogProbeSessionArgs::from_args(args).map(|_| ()),
        "gog_clear_cache" => GogClearCacheArgs::from_args(args).map(|_| ()),
        "gog_presence_setting_changed" => {
            GogPresenceSettingChangedArgs::from_args(args).map(|_| ())
        }
        "gog_achievements" => GogAchievementsArgs::from_args(args).map(|_| ()),
        "gog_achievements_clear" => GogAchievementsClearArgs::from_args(args).map(|_| ()),
        "gog_playtime_get" => GogPlaytimeGetArgs::from_args(args).map(|_| ()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the sidecar (the host is the shell's, appended after). The generated decode reads the
/// leading values and ignores a surplus, so a call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        "gog_install_info" | "gog_uninstall" | "gog_move_install" => 3,
        "gog_apply_mac_arch"
        | "gog_change_pinned_status"
        | "gog_product_api"
        | "gog_update"
        | "gog_import"
        | "gog_achievements" => 2,
        "gog_extra_info"
        | "gog_launch_options"
        | "gog_refresh"
        | "gog_executable"
        | "gog_check_offline_installer"
        | "gog_install"
        | "gog_repair"
        | "gog_force_uninstall"
        | "gog_default_save_paths"
        | "gog_sync_saves"
        | "gog_redist_queue_element"
        | "gog_clear_cache"
        | "gog_presence_setting_changed"
        | "gog_achievements_clear"
        | "gog_playtime_get" => 1,
        // `gog_library_snapshot`, `gog_list_updateable`, `gog_refresh_installed`, `gog_probe_session` and anything else: none.
        _ => 0,
    }
}

/// The ops that change the GOG library state, so queue a mirror frame when they do. Each replies only after the mirror writer has
/// handed its frames to the sidecar ([`wait_for_mirror_frames`]), so a reader that awaits one of these and then reads the mirror
/// sees the library after the op, never before it.
const LIBRARY_CHANGING_OPS: &[&str] = &[
    "gog_apply_mac_arch",
    "gog_change_pinned_status",
    "gog_clear_cache",
    "gog_force_uninstall",
    "gog_import",
    "gog_install",
    "gog_move_install",
    "gog_refresh",
    "gog_refresh_installed",
    "gog_repair",
    "gog_uninstall",
    "gog_update",
];

/// The longest a reply waits for the mirror writer to go idle. The writer sends to the sidecar's stdin; a stalled pipe must not
/// withhold an op's own result, so past this the reply goes out and one fixed warning line says so.
const MIRROR_REPLY_BOUND: Duration = Duration::from_secs(2);

/// The one fixed line logged when [`MIRROR_REPLY_BOUND`] passes: no title, path or argument.
const MIRROR_WAIT_WARNING: &str = "gog library mirror: reply sent before the writer went idle";

/// Before a library-changing op replies, waits (bounded by [`MIRROR_REPLY_BOUND`]) until every frame queued so far is out, so the
/// frame reaches the sidecar ahead of the reply on the one ordered pipe. Reads and every other op do not wait.
fn wait_for_mirror_frames(ctx: &GogCtx, op: &str) {
    if !LIBRARY_CHANGING_OPS.contains(&op) {
        return;
    }
    if !gamelib_gog::mirror::wait_idle(ctx, MIRROR_REPLY_BOUND) {
        ctx.launch
            .log_sink
            .general(Prefix::Gog, Level::Warning, MIRROR_WAIT_WARNING);
    }
}

/// The global `disableLogs` setting as stored (the factory default, `false`, when nothing is stored): the `Games List` log's switch.
/// `gog_refresh` takes it from here, never from the sidecar (92-18 owed line, T-92.1-03).
fn stored_disable_logs(ctx: &GogCtx) -> bool {
    let facts = crate::legendary_dispatch::settings_facts(&|key| std::env::var(key).ok());
    engine_config::global_settings_merged(&ctx.launch.engine, &facts)
        .get("disableLogs")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// The argument list the crate is handed for `op`, from what the sidecar sent: `gog_refresh` gets `[{ disableLogs }]` from the
/// stored global setting (whatever the sidecar sent is dropped), and the runner host (the shell's own facts, T-88.1-14) is appended
/// after the sent arguments for the ops in the crate's `runner_host_ops`. A `gog_install_info` call with a left-out middle argument
/// reaches the crate with it as `null` (the wire's own spelling) or left out (the op accepts both); the host is always last.
fn prepare_call(
    ctx: &GogCtx,
    op: &str,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Vec<Value> {
    let mut call = if op == "gog_refresh" {
        vec![json!({ "disableLogs": stored_disable_logs(ctx) })]
    } else {
        args.to_vec()
    };
    if gamelib_gog::runner_host_ops().contains(&op) {
        call.push(host());
    }
    call
}

/// The body of the GOG arms over a given context and host: `op` is the op the arm names (a string literal the parity test
/// holds equal to the arm's own name), `args` are what the sidecar sent. The generated decode and the arity run first, so a
/// bad call is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the
/// crate over [`prepare_call`]'s arguments. A library-changing op replies only after the mirror writer went idle (or the bound
/// passed). `host` is the shell's own facts, taken only once the context is there. These arms run on the dispatcher's worker thread
/// for this one request, never inside a runtime, so the crate's own `dispatch_sync` drives the op there.
pub(crate) fn rpc_gog_op_over(
    ctx: Option<&Arc<GogCtx>>,
    op: &'static str,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    if args.len() > max_args(op) {
        return Err([op, ":bad-args"].concat());
    }
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    let call = prepare_call(ctx, op, args, host);
    let answer = gamelib_gog::dispatch_sync(op, &call, ctx);
    wait_for_mirror_frames(ctx, op);
    answer
}

/// The GOG `rustInvoke` arms: one shared body for every op the 92.1 router calls, each arm of the router naming its own op.
pub(crate) fn rpc_gog_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_gog_op_over(gog_ctx(), op, args, launch_dispatch::runner_host)
}

/// Sidecar READY (92.1-01, 92-18 owed line): queues one full mirror frame at the library's current `rev`, because every frame sent
/// before the sidecar existed was dropped. Does nothing without a context. Never blocks: the mirror's writer thread sends it,
/// through the context's `EngineUi` (the shell's `ShellEngineUi`, whose `send_to_sidecar` writes the sidecar's stdin). The crate's
/// writer logs `gog library mirror: full frame sent rev=<n> games=<n>` when it hands the frame over.
pub(crate) fn on_sidecar_ready_gog() {
    on_sidecar_ready_gog_over(gog_ctx());
}

/// [`on_sidecar_ready_gog`] over a given context.
pub(crate) fn on_sidecar_ready_gog_over(ctx: Option<&Arc<GogCtx>>) {
    if let Some(ctx) = ctx {
        gamelib_gog::mirror::resend_full(ctx);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use std::sync::Mutex;
    use std::time::Instant;

    use gamelib_gog::stores::{store, GogStore};
    use gamelib_launch::runner::stream::LaunchLogSink;
    use gamelib_store::json::Json;
    use gamelib_testutil::FakeHome;

    use crate::legendary_dispatch::tests::{
        launch_over, launch_over_with, sidecar_recording_ui_after, SeenFrames,
    };

    /// The ops whose app channel is native (the `gog` slice, `gog_native.rs`): they are in the crate's `ops`, and no `rustInvoke` arm
    /// reaches them. 92.1-04 names these four; 92.1-09 and 92.1-13 add theirs.
    const NATIVE_ONLY_OPS: &[&str] = &[
        "gog_branch_password_get",
        "gog_branch_password_set",
        "gog_linux_installer_languages",
        "gog_version",
    ];

    /// A context built without a window, over a fake home.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<GogCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux))
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    #[test]
    fn gog_dispatch_library_snapshot_is_not_ready_before_install() {
        assert_eq!(
            rpc_gog_op_over(None, "gog_library_snapshot", &[], host).unwrap_err(),
            "gog_library_snapshot:not-ready"
        );
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            rpc_gog_op("gog_library_snapshot", &[]).unwrap_err(),
            "gog_library_snapshot:not-ready"
        );
    }

    #[test]
    fn gog_dispatch_library_snapshot_answers_the_crates_snapshot_over_an_installed_context() {
        let home = FakeHome::new("gog-shell-snapshot-");
        let ctx = bare_ctx(&home);
        let answer = rpc_gog_op_over(Some(&ctx), "gog_library_snapshot", &[], || {
            panic!("gog_library_snapshot takes no runner host")
        })
        .unwrap();
        let mut keys: Vec<&str> = answer
            .as_object()
            .expect("the snapshot is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["games", "installed", "missingInstallFolders", "rev"]);
        assert_eq!(answer, gamelib_gog::mirror::snapshot(&ctx).to_value());
    }

    #[test]
    fn gog_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("gog-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-snapshot-argument-31";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![json!(secret)],
                vec![json!({ "x": secret })],
                vec![json!(1), json!(secret)],
            ] {
                let err = rpc_gog_op_over(ctx, "gog_library_snapshot", &args, host).unwrap_err();
                assert_eq!(err, "gog_library_snapshot:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
            // An op with no generated decode is not an arm: refused with the same fixed text.
            let err = rpc_gog_op_over(ctx, "gog_not_an_arm", &[json!(secret)], host).unwrap_err();
            assert_eq!(err, "gog_not_an_arm:bad-args");
            assert!(!err.contains(secret));
        }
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

    /// A context over a fake home whose UI is the recording sidecar sink (`before` runs ahead of each frame: a slow or stalled
    /// pipe) and whose log sink is `sink`, with `installed.json` seeded with `apps` (so the first `gog_refresh_installed` gains
    /// them and queues one frame). Every record's install folder is the system temp folder, which an op that deletes must never
    /// be pointed at: [`mirror_ctx_with_records`] takes the records.
    fn mirror_ctx_with_installed(
        home: &FakeHome,
        seen: &SeenFrames,
        sink: &Arc<RecordingLogSink>,
        before: impl Fn() + Send + Sync + 'static,
        apps: &[&str],
    ) -> Arc<GogCtx> {
        let folder = std::env::temp_dir().to_string_lossy().into_owned();
        let records = apps
            .iter()
            .map(|app| installed_record(app, &folder))
            .collect();
        mirror_ctx_with_records(home, seen, sink, before, records)
    }

    /// One `installed.json` entry for `app` installed at `folder`.
    fn installed_record(app: &str, folder: &str) -> Value {
        json!({
            "appName": app,
            "install_path": folder,
            "executable": folder,
            "install_size": "1.00 GB",
            "is_dlc": false,
            "version": "1.0",
            "platform": "osx",
            "buildId": "1",
            "language": "en-US",
            "installedDLCs": [],
            "installedWithDLCs": false
        })
    }

    /// [`mirror_ctx_with_installed`] over given `installed.json` records.
    fn mirror_ctx_with_records(
        home: &FakeHome,
        seen: &SeenFrames,
        sink: &Arc<RecordingLogSink>,
        before: impl Fn() + Send + Sync + 'static,
        records: Vec<Value>,
    ) -> Arc<GogCtx> {
        let launch = Arc::try_unwrap(launch_over_with(
            home.root(),
            Some(sidecar_recording_ui_after(seen, before)),
        ))
        .ok()
        .expect("the launch context has one owner")
        .with_log_sink(sink.clone());
        let ctx = Arc::new(build_ctx(Arc::new(launch), Platform::Linux));
        store(&ctx, GogStore::Installed)
            .expect("the installed store")
            .set("installed", Json::from(Value::Array(records)))
            .expect("the write");
        ctx
    }

    fn gog_frames(seen: &SeenFrames) -> Vec<Value> {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == "gogLibraryChanged")
            .filter_map(|(_, args)| args.first().cloned())
            .collect()
    }

    #[test]
    fn gog_dispatch_install_info_reaches_the_crate_with_the_host_last_and_a_left_out_argument_as_sent(
    ) {
        let home = FakeHome::new("gog-shell-install-info-");
        let ctx = bare_ctx(&home);
        let call = |args: &[Value]| prepare_call(&ctx, "gog_install_info", args, host);
        assert_eq!(
            call(&[json!("123"), Value::Null, Value::Null]),
            vec![json!("123"), Value::Null, Value::Null, host()]
        );
        assert_eq!(call(&[json!("123")]), vec![json!("123"), host()]);
        assert_eq!(
            call(&[json!("123"), json!("windows"), json!({ "branch": "beta" })]),
            vec![
                json!("123"),
                json!("windows"),
                json!({ "branch": "beta" }),
                host()
            ]
        );
        // The sent shapes the contract allows decode (the crate pads a left-out middle one); none of them is refused here.
        for args in [
            vec![json!("123")],
            vec![json!("123"), Value::Null],
            vec![json!("123"), Value::Null, Value::Null],
            vec![json!("123"), json!("osx"), json!({ "build": "1" })],
        ] {
            assert!(generated_decode("gog_install_info", &args).is_ok());
            assert!(args.len() <= max_args("gog_install_info"));
        }
    }

    #[test]
    fn gog_dispatch_only_the_crates_runner_host_ops_get_the_host_appended() {
        let home = FakeHome::new("gog-shell-host-ops-");
        let ctx = bare_ctx(&home);
        for op in gamelib_gog::runner_host_ops() {
            if !gamelib_gog::ops().contains(&op) || op == "gog_refresh" {
                continue;
            }
            let args: Vec<Value> = match op {
                "gog_install_info" | "gog_check_offline_installer" => vec![json!("123")],
                _ => vec![],
            };
            let call = prepare_call(&ctx, op, &args, host);
            assert_eq!(call.last(), Some(&host()), "{op}");
            assert_eq!(call.len(), args.len() + 1, "{op}");
        }
        for op in [
            "gog_library_snapshot",
            "gog_extra_info",
            "gog_launch_options",
            "gog_executable",
            "gog_product_api",
            "gog_refresh_installed",
            "gog_apply_mac_arch",
            "gog_change_pinned_status",
            "gog_force_uninstall",
            "gog_redist_queue_element",
            "gog_clear_cache",
            "gog_achievements_clear",
        ] {
            let args = [json!("123")];
            let call = prepare_call(&ctx, op, &args, || panic!("{op} takes no runner host"));
            assert_eq!(call, args.to_vec(), "{op}");
        }
    }

    /// Writes the stored global settings (`config.json` under the app folder) with `disableLogs` as given.
    fn store_disable_logs(home: &FakeHome, value: bool) {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "disableLogs": value } }).to_string(),
        )
        .unwrap();
    }

    #[test]
    fn gog_dispatch_refresh_takes_disable_logs_from_the_stored_setting_never_from_the_sidecar() {
        // Nothing stored: the factory default, false, whatever the sidecar sent.
        let home = FakeHome::new("gog-shell-refresh-default-");
        let ctx = bare_ctx(&home);
        for sent in [
            vec![],
            vec![json!({})],
            vec![Value::Null],
            vec![json!({ "disableLogs": true })],
        ] {
            assert_eq!(
                prepare_call(&ctx, "gog_refresh", &sent, host),
                vec![json!({ "disableLogs": false }), host()]
            );
        }
        // Stored true: true, and a sidecar's false does not undo it.
        let home = FakeHome::new("gog-shell-refresh-stored-");
        store_disable_logs(&home, true);
        let ctx = bare_ctx(&home);
        for sent in [vec![json!({})], vec![json!({ "disableLogs": false })]] {
            assert_eq!(
                prepare_call(&ctx, "gog_refresh", &sent, host),
                vec![json!({ "disableLogs": true }), host()]
            );
        }
        // Stored false: false, and a sidecar's true does not set it.
        let home = FakeHome::new("gog-shell-refresh-stored-false-");
        store_disable_logs(&home, false);
        let ctx = bare_ctx(&home);
        assert_eq!(
            prepare_call(&ctx, "gog_refresh", &[json!({ "disableLogs": true })], host),
            vec![json!({ "disableLogs": false }), host()]
        );
    }

    #[test]
    fn gog_dispatch_every_channel_answers_the_fixed_bad_args_text_for_a_wrong_shape_and_never_echoes(
    ) {
        let home = FakeHome::new("gog-shell-badargs-all-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-argument-77c";
        let cases: Vec<(&'static str, Vec<Vec<Value>>)> = vec![
            (
                "gog_library_snapshot",
                vec![vec![json!(secret)], vec![json!({ "x": secret })]],
            ),
            ("gog_list_updateable", vec![vec![json!(secret)]]),
            ("gog_refresh_installed", vec![vec![json!(secret)]]),
            (
                "gog_install_info",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1"), json!(1)],
                    vec![json!("1"), Value::Null, json!(secret)],
                    vec![json!("1"), Value::Null, Value::Null, json!(secret)],
                ],
            ),
            (
                "gog_refresh",
                vec![
                    vec![json!(1)],
                    vec![json!({ "disableLogs": secret })],
                    vec![json!({}), json!(secret)],
                ],
            ),
            (
                "gog_apply_mac_arch",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(5)],
                    vec![json!("1"), json!("32"), json!(secret)],
                ],
            ),
            (
                "gog_change_pinned_status",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(secret)],
                    vec![json!("1"), json!(true), json!(secret)],
                ],
            ),
            (
                "gog_product_api",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(secret)],
                    vec![json!("1"), json!([1])],
                    vec![json!("1"), json!([]), json!(secret)],
                ],
            ),
        ];
        let secret_census = json!({ "knownInstalls": secret });
        let install = json!({ "appName": "1", "path": "/p", "platformToInstall": "Windows" });
        let save = json!({ "appName": "1" });
        let cases: Vec<(&'static str, Vec<Vec<Value>>)> = {
            let mut cases = cases;
            cases.push((
                "gog_uninstall",
                vec![
                    vec![],
                    vec![json!("1")],
                    vec![json!("1"), json!({})],
                    vec![json!("1"), json!({}), secret_census.clone()],
                    vec![json!(1), json!({}), json!({ "knownInstalls": null })],
                    vec![
                        json!("1"),
                        json!({}),
                        json!({ "knownInstalls": null }),
                        json!(secret),
                    ],
                ],
            ));
            cases.push((
                "gog_install",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1")],
                    vec![json!({ "appName": "1", "path": "/p" })],
                    vec![json!({ "appName": 1, "path": "/p", "platformToInstall": "Windows" })],
                    vec![install.clone(), json!(secret)],
                ],
            ));
            cases.push((
                "gog_update",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1"), json!(5)],
                    vec![json!("1"), Value::Null, json!(secret)],
                ],
            ));
            cases.push((
                "gog_move_install",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!("/p")],
                    vec![json!("1"), json!(1), json!({ "knownInstalls": null })],
                    vec![json!("1"), json!("/p"), secret_census],
                    vec![
                        json!("1"),
                        json!("/p"),
                        json!({ "knownInstalls": null }),
                        json!(secret),
                    ],
                ],
            ));
            cases.push((
                "gog_import",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(1)],
                    vec![json!("1"), json!("/p"), json!(secret)],
                ],
            ));
            cases.push((
                "gog_default_save_paths",
                vec![
                    vec![],
                    vec![json!("1")],
                    vec![json!({ "appName": 1 })],
                    vec![json!({ "appName": "1", "alreadyDefined": secret })],
                    vec![json!({ "appName": "1", "alreadyDefined": [{ "name": "n" }] })],
                    vec![save.clone(), json!(secret)],
                ],
            ));
            cases.push((
                "gog_sync_saves",
                vec![
                    vec![],
                    vec![json!({ "appName": "1", "arg": "--accept-path" })],
                    vec![json!({ "appName": "1", "arg": secret })],
                    vec![json!({ "appName": "1", "arg": "--skip-upload", "locations": secret })],
                    vec![
                        json!({ "appName": "1", "arg": "--skip-upload" }),
                        json!(secret),
                    ],
                ],
            ));
            cases.push((
                "gog_redist_queue_element",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!({})],
                    vec![json!({ "gameInfo": {}, "queuedAppNames": secret })],
                    vec![json!({ "gameInfo": {} }), json!(secret)],
                ],
            ));
            cases.push((
                "gog_probe_session",
                vec![vec![json!(secret)], vec![json!({ "x": secret })]],
            ));
            cases.push((
                "gog_clear_cache",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!({ "keepInstalled": secret })],
                    vec![json!({}), json!(secret)],
                ],
            ));
            cases.push((
                "gog_presence_setting_changed",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!(secret)],
                    vec![json!(true), json!(secret)],
                ],
            ));
            cases.push((
                "gog_achievements",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1"), json!(5)],
                    vec![json!("1"), json!("en"), json!(secret)],
                ],
            ));
            cases.push((
                "gog_achievements_clear",
                vec![
                    vec![json!(1)],
                    vec![json!({ "x": secret })],
                    vec![json!("1"), json!(secret)],
                ],
            ));
            cases.push((
                "gog_playtime_get",
                vec![vec![], vec![json!(1)], vec![json!("1"), json!(secret)]],
            ));
            cases
        };
        let one_string_ops = [
            "gog_extra_info",
            "gog_launch_options",
            "gog_executable",
            "gog_check_offline_installer",
            "gog_repair",
            "gog_force_uninstall",
        ];
        let mut all: Vec<(&'static str, Vec<Vec<Value>>)> = cases;
        for op in one_string_ops {
            all.push((
                op,
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!({ "x": secret })],
                    vec![json!("1"), json!(secret)],
                ],
            ));
        }
        // Every channel the crate lists as an app op is covered by a case, but the ops whose channel is native (92.1-04: the `gog` slice's
        // `gog_native.rs` answers them, validated by its own handlers and the manifest vectors) have no `rustInvoke` arm here.
        let mut covered: Vec<&str> = all.iter().map(|(op, _)| *op).collect();
        covered.sort_unstable();
        let rust_invoke_ops: Vec<&str> = gamelib_gog::ops()
            .into_iter()
            .filter(|op| !NATIVE_ONLY_OPS.contains(op))
            .collect();
        assert_eq!(covered, rust_invoke_ops);
        for op in NATIVE_ONLY_OPS {
            assert!(gamelib_gog::ops().contains(op), "{op}");
            assert!(generated_decode(op, &[]).is_err(), "{op} has a decode");
        }
        for (op, shapes) in &all {
            for args in shapes {
                for ctx in [None, Some(&installed)] {
                    let err = rpc_gog_op_over(ctx, op, args, host).unwrap_err();
                    assert_eq!(err, format!("{op}:bad-args"), "{op} {args:?}");
                    assert!(!err.contains(secret), "{op}: the answer echoed the input");
                }
            }
        }
    }

    /// `gog_uninstall`'s three arguments as the TS facade sends them: the app, the remove flags and the census (`null` is a census that
    /// could not be read).
    fn uninstall_args(app: &str, removal: Value) -> Vec<Value> {
        vec![json!(app), json!({ "shouldRemovePrefix": false }), removal]
    }

    #[test]
    fn gog_dispatch_uninstall_reaches_the_crate_with_the_host_appended_and_the_census_as_sent() {
        let home = FakeHome::new("gog-shell-uninstall-route-");
        let ctx = bare_ctx(&home);
        let sent = uninstall_args("123", json!({ "knownInstalls": null }));
        // The shell appends the runner host after the three sent arguments.
        let call = prepare_call(&ctx, "gog_uninstall", &sent, host);
        assert_eq!(call.len(), 4);
        assert_eq!(&call[..3], &sent[..]);
        assert_eq!(call[3], host());
        // The three sent shapes the contract allows decode, and none is refused by the arity.
        for removal in [
            json!({ "knownInstalls": null }),
            json!({ "knownInstalls": [] }),
            json!({
                "knownInstalls": [{ "key": "legendary/a", "path": "/games/a" }],
                "protectedRoots": ["/games"],
                "knownTitles": { "legendary/a": "A" }
            }),
        ] {
            let args = uninstall_args("123", removal);
            assert!(generated_decode("gog_uninstall", &args).is_ok());
            assert!(args.len() <= max_args("gog_uninstall"));
        }
        // Over an installed context the call is the crate's: an app that is not installed is its own fixed `failed`, which is
        // neither the shell's `bad-args` nor `not-ready`.
        assert_eq!(
            rpc_gog_op_over(Some(&ctx), "gog_uninstall", &sent, host).unwrap_err(),
            "gog_uninstall:failed"
        );
        assert_eq!(
            rpc_gog_op_over(None, "gog_uninstall", &sent, host).unwrap_err(),
            "gog_uninstall:not-ready"
        );
    }

    #[test]
    fn gog_dispatch_uninstall_refuses_an_extra_member_in_any_object_and_never_echoes_it() {
        let home = FakeHome::new("gog-shell-uninstall-strict-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-uninstall-member-9d";
        let census = || json!({ "knownInstalls": null });
        // The generated decode reads the shape and the types; the crate, behind it, refuses a member that is not in the contract
        // (`deny_unknown_fields`). So a wrong type or a missing census is refused before the install too, and an extra member by
        // the crate, once the context is there.
        let wrong_shape: Vec<Vec<Value>> = vec![
            uninstall_args("123", json!({ "knownInstalls": secret })),
            // Too few and too many arguments.
            vec![json!("123"), json!({})],
            vec![json!("123"), json!({}), census(), json!(secret)],
            vec![json!(secret), json!({ "shouldRemovePrefix": 1 }), census()],
        ];
        let extra_member: Vec<Vec<Value>> = vec![
            uninstall_args("123", json!({ "knownInstalls": null, "extra": secret })),
            uninstall_args(
                "123",
                json!({ "knownInstalls": [{ "key": "k", "path": "/p", "extra": secret }] }),
            ),
            vec![json!("123"), json!({ "extra": secret }), census()],
            uninstall_args(
                "123",
                json!({ "knownInstalls": null, "knownTitles": [secret] }),
            ),
        ];
        for (args, contexts) in wrong_shape
            .iter()
            .map(|args| (args, vec![None, Some(&installed)]))
            .chain(
                extra_member
                    .iter()
                    .map(|args| (args, vec![Some(&installed)])),
            )
        {
            for ctx in contexts {
                let err = rpc_gog_op_over(ctx, "gog_uninstall", args, host).unwrap_err();
                assert_eq!(err, "gog_uninstall:bad-args", "{args:?}");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
        }
    }

    /// An uninstall that deletes an install folder replies only after the library frame it queued is out (`gog_uninstall` is a
    /// library-changing op). The folder is under the fake home, never a shared one.
    #[test]
    fn gog_dispatch_uninstall_replies_after_the_installed_list_frame_was_handed_to_the_ui() {
        let home = FakeHome::new("gog-shell-uninstall-order-");
        let folder = home.root().join("Games").join("Uninstall Me");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("data.bin"), b"x").unwrap();
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_records(
            &home,
            &seen,
            &sink,
            || std::thread::sleep(Duration::from_millis(100)),
            vec![installed_record("1000000009", &folder.to_string_lossy())],
        );
        // The installed map holds the game (and that first frame is out) before the uninstall removes it.
        gamelib_gog::library::overlay::refresh_installed(&ctx);
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        let before = gog_frames(&seen).len();
        let args = uninstall_args("1000000009", json!({ "knownInstalls": [] }));
        let answer = rpc_gog_op_over(Some(&ctx), "gog_uninstall", &args, host).unwrap();
        assert!(
            answer.get("refused").is_none() && answer.get("failed").is_none(),
            "the uninstall ran: {answer:?}"
        );
        assert!(!folder.exists(), "the install folder was deleted");
        let frames = gog_frames(&seen);
        assert!(
            frames.len() > before,
            "the frame was out before the reply: {frames:?}"
        );
        assert!(LIBRARY_CHANGING_OPS.contains(&"gog_uninstall"));
    }

    /// The crate's strict decode of an install: a member the contract does not name (`sdlList`, `dependencies`, `unattended`) is the
    /// fixed `gog_install:bad-args`, never an install that quietly ignores it (92-21).
    #[test]
    fn gog_dispatch_install_refuses_sdl_list_dependencies_and_unattended_and_never_echoes_them() {
        let home = FakeHome::new("gog-shell-install-strict-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-install-member-4e";
        let base =
            || json!({ "appName": "1000000001", "path": "/games", "platformToInstall": "Windows" });
        for member in ["sdlList", "dependencies", "unattended", "password"] {
            let mut object = base();
            object[member] = json!(secret);
            let err =
                rpc_gog_op_over(Some(&installed), "gog_install", &[object], host).unwrap_err();
            assert_eq!(err, "gog_install:bad-args", "{member}");
            assert!(!err.contains(secret));
        }
        // The same members in an update's overwrites (its `dependencies` is the `gog-redist` entry's own and decodes).
        for member in ["sdlList", "unattended", "password"] {
            let err = rpc_gog_op_over(
                Some(&installed),
                "gog_update",
                &[json!("1000000001"), json!({ member: secret })],
                host,
            )
            .unwrap_err();
            assert_eq!(err, "gog_update:bad-args", "{member}");
            assert!(!err.contains(secret));
        }
        // A plain install decodes: the sent shape reaches the crate's decoder with the host after it.
        let call = prepare_call(&installed, "gog_install", &[base()], host);
        assert_eq!(call, vec![base(), host()]);
        assert!(gamelib_gog::game::decode_install("gog_install", &call).is_ok());
    }

    /// `gog_update` is `[appName, overwrites | null, host]`, the overwrites may be left out: both sent shapes reach the crate's decoder.
    #[test]
    fn gog_dispatch_update_with_the_overwrites_null_or_left_out_both_reach_the_crate() {
        let home = FakeHome::new("gog-shell-update-shapes-");
        let ctx = bare_ctx(&home);
        for sent in [
            vec![json!("123")],
            vec![json!("123"), Value::Null],
            vec![json!("123"), json!({ "build": "9", "dlcs": ["a"] })],
            vec![json!("gog-redist"), json!({ "dependencies": ["vcredist"] })],
        ] {
            assert!(generated_decode("gog_update", &sent).is_ok(), "{sent:?}");
            assert!(sent.len() <= max_args("gog_update"));
            let call = prepare_call(&ctx, "gog_update", &sent, host);
            assert_eq!(call.last(), Some(&host()));
            let (app, overwrites, _) = gamelib_gog::game::decode_update("gog_update", &call)
                .unwrap_or_else(|e| panic!("{sent:?} -> {e}"));
            assert_eq!(app, sent[0].as_str().unwrap());
            assert_eq!(
                overwrites.is_some(),
                sent.get(1).is_some_and(|o| !o.is_null())
            );
        }
    }

    /// `gog_sync_saves` with `locations: null` (or left out) is the TS `undefined`: the crate decodes both as no locations, and a list
    /// stays a list.
    #[test]
    fn gog_dispatch_sync_saves_locations_null_reaches_the_crate_as_undefined() {
        let home = FakeHome::new("gog-shell-sync-locations-");
        let ctx = bare_ctx(&home);
        let sent = |locations: Option<Value>| {
            let mut object = json!({ "appName": "1000000001", "arg": "--skip-upload" });
            if let Some(locations) = locations {
                object["locations"] = locations;
            }
            vec![object]
        };
        for (locations, expect_some) in [
            (None, false),
            (Some(Value::Null), false),
            (Some(json!([{ "name": "Saves", "location": "/s" }])), true),
        ] {
            let args = sent(locations);
            assert!(generated_decode("gog_sync_saves", &args).is_ok());
            let call = prepare_call(&ctx, "gog_sync_saves", &args, host);
            let (decoded, _) = gamelib_gog::saves::decode_sync("gog_sync_saves", &call).unwrap();
            assert_eq!(decoded.locations.is_some(), expect_some);
        }
        // The direction word is one of the four, here and in the crate.
        let args = vec![json!({ "appName": "1", "arg": "--accept-path" })];
        assert_eq!(
            rpc_gog_op_over(Some(&ctx), "gog_sync_saves", &args, host).unwrap_err(),
            "gog_sync_saves:bad-args"
        );
    }

    /// Install, update, move, repair, import and force-uninstall change the installed list, so each replies only after the mirror writer
    /// went idle; the reads and the save and probe ops do not wait.
    #[test]
    fn gog_dispatch_the_write_ops_are_library_changing_and_the_save_and_probe_ops_are_not() {
        for op in [
            "gog_install",
            "gog_update",
            "gog_move_install",
            "gog_repair",
            "gog_import",
            "gog_force_uninstall",
            "gog_uninstall",
        ] {
            assert!(LIBRARY_CHANGING_OPS.contains(&op), "{op}");
        }
        for op in [
            "gog_default_save_paths",
            "gog_sync_saves",
            "gog_redist_queue_element",
            "gog_probe_session",
        ] {
            assert!(!LIBRARY_CHANGING_OPS.contains(&op), "{op}");
        }
    }

    /// `gog_clear_cache` reaches the crate over an installed context: the four caches are emptied, the answer is `null`, a member the
    /// contract does not name is the crate's fixed `bad-args`, and it replies after the mirror writer went idle (it is library-changing).
    #[test]
    fn gog_dispatch_clear_cache_empties_the_caches_answers_null_and_refuses_an_extra_member() {
        use gamelib_gog::stores::{cache, GogCache};
        let home = FakeHome::new("gog-shell-clear-cache-");
        let ctx = bare_ctx(&home);
        for which in [
            GogCache::ApiInfo,
            GogCache::InstallInfo,
            GogCache::Achievements,
        ] {
            cache(&ctx, which)
                .unwrap()
                .set("k", Json::from(json!(1)))
                .unwrap();
        }
        let no_host = || panic!("gog_clear_cache takes no runner host");
        let args = [json!({ "keepInstalled": false })];
        assert_eq!(
            rpc_gog_op_over(Some(&ctx), "gog_clear_cache", &args, no_host).unwrap(),
            Value::Null
        );
        for which in [
            GogCache::ApiInfo,
            GogCache::InstallInfo,
            GogCache::Achievements,
        ] {
            assert!(
                cache(&ctx, which).unwrap().entries().is_empty(),
                "{which:?}"
            );
        }
        let secret = "SECRET-clear-cache-member-2b";
        let err = rpc_gog_op_over(
            Some(&ctx),
            "gog_clear_cache",
            &[json!({ "extra": secret })],
            no_host,
        )
        .unwrap_err();
        assert_eq!(err, "gog_clear_cache:bad-args");
        assert!(!err.contains(secret));
        assert!(LIBRARY_CHANGING_OPS.contains(&"gog_clear_cache"));
    }

    /// The presence, achievements and playtime channels: the optional arguments (`lang`, `appName`) may be left out or `null`, and the
    /// shell appends the host to the three ops that take one and to no other.
    #[test]
    fn gog_dispatch_achievements_presence_and_playtime_take_their_optional_arguments_and_the_host()
    {
        let home = FakeHome::new("gog-shell-presence-ops-");
        let ctx = bare_ctx(&home);
        for sent in [
            vec![json!("123")],
            vec![json!("123"), Value::Null],
            vec![json!("123"), json!("en-US")],
        ] {
            assert!(
                generated_decode("gog_achievements", &sent).is_ok(),
                "{sent:?}"
            );
            assert!(sent.len() <= max_args("gog_achievements"));
            let call = prepare_call(&ctx, "gog_achievements", &sent, host);
            assert_eq!(&call[..sent.len()], &sent[..]);
            assert_eq!(call.last(), Some(&host()));
        }
        for sent in [vec![], vec![json!("123")], vec![Value::Null]] {
            assert!(generated_decode("gog_achievements_clear", &sent).is_ok());
            assert!(sent.len() <= max_args("gog_achievements_clear"));
            // Over an installed context the crate clears one game's entry, or the whole cache, and answers `null`.
            assert_eq!(
                rpc_gog_op_over(Some(&ctx), "gog_achievements_clear", &sent, || {
                    panic!("gog_achievements_clear takes no runner host")
                })
                .unwrap(),
                Value::Null
            );
        }
        let call = prepare_call(&ctx, "gog_presence_setting_changed", &[json!(true)], host);
        assert_eq!(call, vec![json!(true), host()]);
        let call = prepare_call(&ctx, "gog_playtime_get", &[json!("123")], host);
        assert_eq!(call, vec![json!("123"), host()]);
    }

    /// A library-changing op replies only after its frame is out. The sidecar sink is slow (100 ms a frame), so a reply that did not
    /// wait would find the recording empty; the test never calls `wait_idle` itself.
    #[test]
    fn gog_dispatch_a_library_changing_op_replies_after_its_frame_was_handed_to_the_ui() {
        let home = FakeHome::new("gog-shell-reply-order-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            &sink,
            || std::thread::sleep(Duration::from_millis(100)),
            &["1000000001"],
        );
        let answer = rpc_gog_op_over(Some(&ctx), "gog_refresh_installed", &[], || {
            panic!("gog_refresh_installed takes no runner host")
        })
        .unwrap();
        assert_eq!(answer, Value::Null);
        let frames = gog_frames(&seen);
        assert_eq!(
            frames.len(),
            1,
            "the frame was out before the reply: {frames:?}"
        );
        assert_eq!(frames[0]["rev"], json!(1));
        assert!(sink.lines.lock().unwrap().is_empty(), "nothing was logged");
    }

    /// A read op does not wait: a writer held busy by the UI (a pipe that stalled) does not delay `gog_launch_options`.
    #[test]
    fn gog_dispatch_a_read_op_does_not_wait_for_the_mirror_writer() {
        let home = FakeHome::new("gog-shell-read-nowait-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            &sink,
            move || {
                let mut open = held.0.lock().unwrap();
                while !*open {
                    open = held.1.wait(open).unwrap();
                }
            },
            &["1000000001"],
        );
        // The write queues a frame and the writer blocks inside the sink on it.
        gamelib_gog::library::overlay::refresh_installed(&ctx);
        let started = Instant::now();
        let _ = rpc_gog_op_over(
            Some(&ctx),
            "gog_launch_options",
            &[json!("1000000001")],
            || panic!("gog_launch_options takes no runner host"),
        );
        let waited = started.elapsed();
        assert!(
            !gamelib_gog::mirror::wait_idle(&ctx, Duration::from_millis(10)),
            "the writer is still held, so the read really ran against a busy writer"
        );
        // Let the writer finish before the context goes away.
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        assert!(
            waited < MIRROR_REPLY_BOUND / 2,
            "a read waited {waited:?} for the writer"
        );
    }

    /// A writer that never goes idle does not withhold the op's own answer: the reply goes out after [`MIRROR_REPLY_BOUND`], with
    /// one fixed line in the log.
    #[test]
    fn gog_dispatch_a_stalled_writer_delays_the_reply_by_the_bound_and_logs_one_fixed_line() {
        let home = FakeHome::new("gog-shell-stalled-writer-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            &sink,
            move || {
                let mut open = held.0.lock().unwrap();
                while !*open {
                    open = held.1.wait(open).unwrap();
                }
            },
            &["1000000001"],
        );
        let started = Instant::now();
        let answer = rpc_gog_op_over(Some(&ctx), "gog_refresh_installed", &[], || {
            panic!("gog_refresh_installed takes no runner host")
        });
        let waited = started.elapsed();
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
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

    /// READY asks for the whole picture again: exactly one `gogLibraryChanged` frame at the library's current `rev`, not one per
    /// entry, through the context's real sidecar sink (a headless context only bumps `rev`).
    #[test]
    fn gog_dispatch_sidecar_ready_resends_one_full_mirror_frame_through_the_contexts_ui() {
        let home = FakeHome::new("gog-shell-ready-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx =
            mirror_ctx_with_installed(&home, &seen, &sink, || {}, &["1000000001", "1000000002"]);
        // Before the sidecar existed a library write sent a frame that went nowhere.
        gamelib_gog::library::overlay::refresh_installed(&ctx);
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        let before = gog_frames(&seen).len();

        on_sidecar_ready_gog_over(Some(&ctx));
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        let frames = gog_frames(&seen);
        assert_eq!(frames.len(), before + 1, "one frame, not one per entry");
        let frame = frames.last().unwrap();
        assert_eq!(frame["full"], json!(true));
        assert_eq!(frame["games"], json!([]));
        assert_eq!(frame["installed"].as_array().unwrap().len(), 2);
        assert_eq!(
            frame["rev"],
            gamelib_gog::mirror::snapshot(&ctx).to_value()["rev"],
            "a full frame at the library's current rev"
        );
        // The crate's writer logs the counts of the full frame it handed over.
        assert!(
            sink.lines
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.starts_with(gamelib_gog::mirror::FULL_FRAME_LOG)),
            "the full frame line was not logged"
        );
    }

    /// A READY before `install` (no context): nothing to resend and nothing to panic over.
    #[test]
    fn gog_dispatch_sidecar_ready_with_no_context_sends_nothing() {
        on_sidecar_ready_gog_over(None);
        // The process-wide context is unset in a unit test, so the production entry is the same no-op.
        on_sidecar_ready_gog();
        assert!(gog_ctx().is_none());
    }

    /// The UI behind the mirror must be a real `send_to_sidecar`, because a headless context only bumps `rev`: the shell's UI writes the
    /// sidecar's stdin, and the reader thread calls the READY resend. A test cannot spawn the sidecar, so the call sites are pinned in
    /// the source.
    #[test]
    fn gog_dispatch_the_ready_line_resends_and_run_setup_installs_the_context() {
        let sidecar = include_str!("sidecar.rs");
        assert!(sidecar.contains("crate::gog_dispatch::on_sidecar_ready_gog();"));
        let main = include_str!("main.rs");
        assert!(main.contains("gog_dispatch::install(app.handle());"));
        let engine = include_str!("engine_dispatch.rs");
        assert!(engine.contains("sidecar: Box::new(send_frame_to_sidecar),"));
        let production = production_source();
        assert!(production.contains("gamelib_gog::mirror::resend_full(ctx)"));
    }

    #[test]
    fn gog_dispatch_install_builds_over_the_launch_context_and_logs_nothing() {
        let source = production_source();
        // The install is built over the launch context (the TS abort registry's forward ends the run through it) and waits
        // for it: no launch context, no GOG one.
        assert!(source.contains("launch_dispatch::launch_ctx()"));
        assert!(source.contains("Arc::clone(launch)"));
        assert!(source.contains("humble_login::ShellLoginWindow::new(app.clone())"));
        // T-28-04: no argument, path, token or app name is formatted into a log line or an answer.
        assert!(!source.contains("format!("));
        assert!(!source.contains("shell_log"));
        // The arm appends the shell's runner host, never one the sidecar sent.
        assert!(source.contains("launch_dispatch::runner_host"));
        assert!(source.contains("GogLibrarySnapshotArgs::from_args(args)"));
        // `gog_refresh`'s `disableLogs` is the stored global setting's, and the library-changing ops wait for the mirror writer.
        assert!(source.contains("\"disableLogs\": stored_disable_logs(ctx)"));
        assert!(source.contains("LIBRARY_CHANGING_OPS.contains(&op)"));
    }

    /// The production half of this file (the test module cut off).
    fn production_source() -> &'static str {
        let source = include_str!("gog_dispatch.rs");
        &source[..source.find("#[cfg(test)]").unwrap()]
    }
}
