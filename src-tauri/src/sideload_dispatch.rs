//! The shell's side of the sideloaded-game services (Phase 92.3, STO-03, D-17, D-20, D-21): the one [`SideloadCtx`], its real
//! ports ([`ShellSideloadPorts`]) and the `rustInvoke` arms over the Tauri-free `gamelib-sideload` crate. The sideload twin of
//! `nile_dispatch.rs`.
//!
//! The ops here sit behind cross-runner channels, so they stay sidecar-reached (D-20, D-21): the 92.3 thin router calls them through
//! `requestRustInvoke` and no native channel is registered in this file. The renderer never reaches them.
//!
//! One `Arc<SideloadCtx>` is built in `run_setup` right after the Amazon context, over that same `Arc<LaunchCtx>`: a runner call
//! shares the launch context's abort table and shutdown token. Building it spawns nothing and waits on nothing. An op before
//! [`install`] answers `<op>:not-ready`.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`) and, per call, the launcher's process facts
//! ([`launch_hosts`]: the runner host, the prepare host and the tools host), which the sidecar must not send (T-88.1-14, T-88.1-26).
//! `sideload_stop` runs through [`gamelib_sideload::dispatch_sync_with_steps`] over the launcher steps built from those facts, not
//! the plain dispatch (whose default hosts hold an empty process environment, enough for the tracked kill but not for the
//! `wineboot -k` fallback).
//!
//! T-92.3-17 (T-28-04 / T-91-43): nothing here formats an argument, a path, an executable or an app name into a log line or an error.
//! A rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate decodes the arguments
//! strictly again.

use super::*;

use serde_json::json;

use gamelib_engine::config::{self as engine_config, SettingsFacts};
use gamelib_engine::jsutil::js_truthy;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_safety::wire::{RemoveReply, Reply, Request};
use gamelib_sideload::ctx::{Platform, PortFuture, SideloadCtx, SideloadPorts};
use gamelib_sideload::launch::{GamelibLaunchSteps, LaunchHosts};

use crate::ipc_contract::{SideloadStopArgs, SideloadUninstallArgs};

/// The one context, set once by [`install`].
static SIDELOAD_CTX: OnceLock<Arc<SideloadCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn sideload_ctx() -> Option<&'static Arc<SideloadCtx>> {
    SIDELOAD_CTX.get()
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

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake home. Nothing here spawns,
/// connects or waits.
pub(crate) fn build_ctx(launch: Arc<LaunchCtx>, platform: Platform) -> SideloadCtx {
    build_ctx_with(launch, platform, PortCalls::shell())
}

/// [`build_ctx`] over the dispatcher calls the ports make: a unit test hands recording stubs, production hands the shell's own.
pub(crate) fn build_ctx_with(
    launch: Arc<LaunchCtx>,
    platform: Platform,
    calls: PortCalls,
) -> SideloadCtx {
    // The ports read the library and the settings through a context of their own that shares the launch context (the store host)
    // and has the crate's local ports, so a port never re-enters the context that holds it.
    let reader = SideloadCtx::new(Arc::clone(&launch), platform);
    SideloadCtx::new(launch, platform).with_ports(Arc::new(ShellSideloadPorts { reader, calls }))
}

/// Builds the one context and stores it. Called from `run_setup` after the Amazon context; without a launch context there is
/// nothing to build over and every sideload channel keeps answering not-ready. A second call is ignored (the first context
/// stays). Spawns nothing and waits on nothing.
pub(crate) fn install(_app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    // A second call keeps the first context.
    drop(SIDELOAD_CTX.set(Arc::new(build_ctx(Arc::clone(launch), platform()))));
}

/// One call into a shell dispatcher that already owns the work (`shortcuts_dispatch`, `info_dispatch`, `safety_dispatch`): the
/// arguments the channel takes in, the answer or the dispatcher's own fixed error text out. A unit test hands a recording stub.
pub(crate) type PortCall = Arc<dyn Fn(&[Value]) -> Result<Value, String> + Send + Sync>;

/// The dispatcher calls the ports make, and the one process fact they read (the discovered Steam root, a settings default).
#[derive(Clone)]
pub(crate) struct PortCalls {
    pub(crate) shortcuts_add: PortCall,
    pub(crate) shortcuts_remove: PortCall,
    pub(crate) shortcuts_steam_remove: PortCall,
    pub(crate) recent_remove: PortCall,
    pub(crate) check_removal: PortCall,
    pub(crate) remove_tree: PortCall,
    /// The Steam root GameLib discovers for this host: the factory default of `defaultSteamPath`, as the sidecar was told at spawn.
    pub(crate) steam_root: Arc<dyn Fn() -> Option<String> + Send + Sync>,
}

impl PortCalls {
    /// The shell's own dispatchers. The removal goes through `safety_dispatch`, the one place that pauses the store workers around
    /// a delete of app data and evicts what it deleted, and that runs the `gamelib-safety` guard (every target re-checked).
    pub(crate) fn shell() -> PortCalls {
        PortCalls {
            shortcuts_add: Arc::new(shortcuts_dispatch::rpc_shortcuts_add),
            shortcuts_remove: Arc::new(shortcuts_dispatch::rpc_shortcuts_remove),
            shortcuts_steam_remove: Arc::new(shortcuts_dispatch::rpc_shortcuts_steam_remove),
            recent_remove: Arc::new(info_dispatch::rpc_info_recent_remove),
            check_removal: Arc::new(safety_dispatch::rpc_safety_check_removal),
            remove_tree: Arc::new(safety_dispatch::rpc_safety_remove_tree),
            steam_root: Arc::new(|| Some(gamelib_steamfiles::discover::discover_default().path)),
        }
    }
}

/// The fixed word of a port that could not run: the dispatcher was not installed, the call failed or its answer was not the shape
/// the crate reads. Never a path, a title or an argument (T-92.3-17).
const PORT_UNAVAILABLE: &str = "unavailable";
const PORT_FAILED: &str = "rust-invoke-failed";

/// What the shell hands the sideload crate's ports (92.3-06, 92.2-14 carry-forward 1): the shortcut writes, the Steam shortcut, the
/// recent-games list and the guarded removal, each through the dispatcher that already owns it.
///
/// **No other removal path (T-92.3-15).** The only delete a port can reach is `remove_tree`, which forwards to
/// `safety_dispatch`'s `safety_remove_tree` (the `gamelib-safety` guard re-checks every target before it deletes); `check_removal`
/// is read-only. This file holds no file or directory deletion of its own, which a test over the production source holds.
///
/// **The shortcut arguments come from the library (T-92.3-16).** The port is handed only the app name; the game's title, art,
/// install path and executable are read from the stored library entry and the settings from the stored global config, never from
/// anything the sidecar sent. An entry the library no longer holds (the uninstall removes it before the shortcut steps run, a
/// quirk copied from the TypeScript) is the empty-title sentinel, which the shortcut ops refuse without touching a file.
pub(crate) struct ShellSideloadPorts {
    /// A sideload context with the crate's local ports, over the same launch context: how a port reads the library and the settings.
    reader: SideloadCtx,
    calls: PortCalls,
}

/// A JSON string field, or `None` for an absent or `null` one (`value ?? undefined`).
fn text_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

/// `ShortcutGame` for the game, from its library entry: the TypeScript's `shortcutInputs`. The entry is `{}` for a game the library
/// does not hold: an empty title (which the ops refuse) and no Steam capability. The app name is the port's own, so the strict
/// decode of the channel still passes.
pub(crate) fn shortcut_game(app_name: &str, entry: &Value) -> Value {
    let install = entry.get("install").unwrap_or(&Value::Null);
    let mut game = serde_json::Map::new();
    game.insert("appName".to_string(), json!(app_name));
    game.insert("runner".to_string(), json!("sideload"));
    game.insert(
        "title".to_string(),
        json!(text_field(entry, "title").unwrap_or_default()),
    );
    game.insert(
        "isDlc".to_string(),
        json!(install.get("is_dlc") == Some(&Value::Bool(true))),
    );
    for (key, from, source) in [
        ("artSquare", "art_square", entry),
        ("artCover", "art_cover", entry),
        ("artLogo", "art_logo", entry),
        ("installPath", "install_path", install),
        ("executable", "executable", install),
    ] {
        if let Some(text) = text_field(source, from) {
            game.insert(key.to_string(), json!(text));
        }
    }
    // `storeCapabilities[info.runner].canAddSteamShortcut`: true for a sideloaded game, false for the library's `{}` sentinel.
    game.insert(
        "canAddSteamShortcut".to_string(),
        json!(text_field(entry, "runner").as_deref() == Some("sideload")),
    );
    Value::Object(game)
}

/// `ShortcutSettings` from the stored global settings: the three switches as JavaScript truthiness and the Steam path when there
/// is one.
pub(crate) fn shortcut_settings(settings: &serde_json::Map<String, Value>) -> Value {
    let flag = |key: &str| settings.get(key).is_some_and(js_truthy);
    let mut out = serde_json::Map::new();
    out.insert(
        "addDesktopShortcuts".to_string(),
        json!(flag("addDesktopShortcuts")),
    );
    out.insert(
        "addStartMenuShortcuts".to_string(),
        json!(flag("addStartMenuShortcuts")),
    );
    out.insert(
        "addSteamShortcuts".to_string(),
        json!(flag("addSteamShortcuts")),
    );
    if let Some(path) = settings.get("defaultSteamPath").and_then(Value::as_str) {
        out.insert("defaultSteamPath".to_string(), json!(path));
    }
    Value::Object(out)
}

/// Runs `call` on a plain thread and waits for it without blocking the runtime. The shortcut dispatchers drive their own crate
/// runtime and refuse a tokio thread (`wrong-thread`), and a tokio blocking thread is still inside a runtime, so a port cannot call
/// them where it runs. The thread holds a `Shutdown` registrant for its whole life, so an exit that begins waits for the call (the
/// dispatchers carry their own bounds). `Err(())` is any failure to run or answer.
async fn call_on_thread(
    shutdown: &gamelib_core::shutdown::Shutdown,
    call: &PortCall,
    args: Vec<Value>,
) -> Result<Result<Value, String>, ()> {
    let registrant = shutdown.register("sideload-port");
    let (tx, rx) = tokio::sync::oneshot::channel();
    let call = Arc::clone(call);
    std::thread::Builder::new()
        .name("sideload-port".to_string())
        .spawn(move || {
            let _held = registrant;
            // A receiver that went away (the op was cut by an exit) needs no answer.
            drop(tx.send(call(&args)));
        })
        .map_err(|_| ())?;
    rx.await.map_err(|_| ())
}

impl ShellSideloadPorts {
    /// The stored global settings the shortcut ops read.
    fn settings(&self) -> Value {
        let facts = SettingsFacts {
            steam_root_default: (self.calls.steam_root)(),
            ..crate::legendary_dispatch::settings_facts(&|key| std::env::var(key).ok())
        };
        shortcut_settings(&engine_config::global_settings_merged(
            &self.reader.launch.engine,
            &facts,
        ))
    }

    /// The game's `ShortcutGame`, from the stored library entry.
    fn game(&self, app_name: &str) -> Value {
        shortcut_game(
            app_name,
            &gamelib_sideload::library::game_info(&self.reader, app_name),
        )
    }

    /// One dispatcher call answered as success or the fixed word of the port. The dispatcher's own text is dropped: it can name a file.
    async fn run(&self, call: &PortCall, arg: Value, failed: &'static str) -> Result<(), String> {
        match call_on_thread(self.reader.shutdown(), call, vec![arg]).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(text)) if text.ends_with(":not-ready") => Err(PORT_UNAVAILABLE.to_string()),
            Ok(Err(_)) | Err(()) => Err(failed.to_string()),
        }
    }

    /// One safety call: the request through the dispatcher's strict decode, the answer read back as the crate's own reply type.
    async fn safety<T: serde::de::DeserializeOwned>(
        &self,
        call: &PortCall,
        request: &Request,
    ) -> Result<T, String> {
        let arg = serde_json::to_value(request).map_err(|_| PORT_FAILED.to_string())?;
        let answer = call_on_thread(self.reader.shutdown(), call, vec![arg])
            .await
            .map_err(|()| PORT_FAILED.to_string())?
            .map_err(|_| PORT_FAILED.to_string())?;
        serde_json::from_value(answer).map_err(|_| PORT_FAILED.to_string())
    }
}

impl SideloadPorts for ShellSideloadPorts {
    fn add_shortcuts<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            // `notify: false`: the store manager's add shows nothing, and a partial failure rejects.
            let arg = json!({ "game": self.game(app_name), "settings": self.settings(), "notify": false });
            self.run(&self.calls.shortcuts_add, arg, "shortcuts-failed")
                .await
        })
    }

    fn remove_shortcuts<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let arg = json!({ "game": self.game(app_name), "notify": false });
            self.run(&self.calls.shortcuts_remove, arg, "shortcuts-failed")
                .await
        })
    }

    fn remove_steam_shortcut<'a>(
        &'a self,
        app_name: &'a str,
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let arg = json!({ "game": self.game(app_name), "settings": self.settings() });
            self.run(
                &self.calls.shortcuts_steam_remove,
                arg,
                "steam-shortcut-failed",
            )
            .await
        })
    }

    fn remove_recent<'a>(&'a self, app_name: &'a str) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let arg = json!({ "appName": app_name });
            self.run(&self.calls.recent_remove, arg, "recent-games-failed")
                .await
        })
    }

    fn check_removal<'a>(&'a self, request: &'a Request) -> PortFuture<'a, Result<Reply, String>> {
        Box::pin(async move { self.safety(&self.calls.check_removal, request).await })
    }

    fn remove_tree<'a>(
        &'a self,
        request: &'a Request,
    ) -> PortFuture<'a, Result<RemoveReply, String>> {
        Box::pin(async move { self.safety(&self.calls.remove_tree, request).await })
    }
}

/// The generated decode of each channel's own arguments (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no generated
/// decode here is not an arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "sideload_stop" => SideloadStopArgs::from_args(args).map(|_| ()),
        "sideload_uninstall" => SideloadUninstallArgs::from_args(args).map(|_| ()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the sidecar. The generated decode reads the leading values and ignores a surplus, so a
/// call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        "sideload_stop" | "sideload_uninstall" => 1,
        _ => 0,
    }
}

/// The ops that run over the launcher steps and so need the shell's process facts.
const STEP_OPS: &[&str] = &["sideload_stop"];

/// The launcher's process facts, read from this process and never taken from the sidecar: the environment a child inherits and the
/// `PATH`, the prepare step's host and the tool facts the wine finish step runs under. A fact that does not read back (it cannot:
/// the shell builds each as the crate's own shape, which the tests below hold) is left empty rather than failing a stop.
fn launch_hosts() -> LaunchHosts {
    LaunchHosts {
        runner: serde_json::from_value(launch_dispatch::runner_host()).unwrap_or_default(),
        prepare: serde_json::from_value(launch_dispatch::prepare_host()).unwrap_or_default(),
        tools: wine_dispatch::tools_host(),
    }
}

/// The body of the sideload arms over a given context and hosts: `op` is the op the arm names (a string literal the parity test
/// holds equal to the arm's own name), `args` are what the sidecar sent. The generated decode and the arity run first, so a bad
/// call is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the crate
/// over the launcher steps the shell builds from `hosts` (taken only once the context is there). These arms run on the
/// dispatcher's worker thread for this one request, never inside a runtime, so the crate's own synchronous entry drives the op.
pub(crate) fn rpc_sideload_op_over(
    ctx: Option<&Arc<SideloadCtx>>,
    op: &'static str,
    args: &[Value],
    hosts: impl FnOnce() -> LaunchHosts,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    if args.len() > max_args(op) {
        return Err([op, ":bad-args"].concat());
    }
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    // Only the ops that go through the launcher steps read the process facts; an uninstall never asks for them.
    let hosts = if STEP_OPS.contains(&op) {
        hosts()
    } else {
        LaunchHosts::default()
    };
    let steps = GamelibLaunchSteps::new((**ctx).clone(), hosts);
    gamelib_sideload::dispatch_sync_with_steps(op, args, ctx, &steps)
}

/// The sideload `rustInvoke` arms: one shared body for every op the 92.3 router calls, each arm of the router naming its own op.
pub(crate) fn rpc_sideload_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_sideload_op_over(sideload_ctx(), op, args, launch_hosts)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use gamelib_testutil::FakeHome;
    use serde_json::json;

    use crate::legendary_dispatch::tests::launch_over;

    /// A context built without a window, over a fake home.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<SideloadCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux))
    }

    /// `rpc_sideload_op_over` with hosts that must not be asked for (an op that is refused before the context).
    fn rpc_without_hosts(
        ctx: Option<&Arc<SideloadCtx>>,
        op: &'static str,
        args: &[Value],
    ) -> Result<Value, String> {
        rpc_sideload_op_over(ctx, op, args, || panic!("{op} asked for the hosts"))
    }

    #[test]
    fn sideload_dispatch_stop_is_not_ready_before_install() {
        assert_eq!(
            rpc_without_hosts(None, "sideload_stop", &[json!("a")]).unwrap_err(),
            "sideload_stop:not-ready"
        );
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            rpc_sideload_op("sideload_stop", &[json!("a")]).unwrap_err(),
            "sideload_stop:not-ready"
        );
    }

    #[test]
    fn sideload_dispatch_stop_over_an_installed_context_reaches_the_crate_and_answers_null() {
        let home = FakeHome::new("sideload-shell-stop-");
        let ctx = bare_ctx(&home);
        // An app the library lacks has no executable: nothing is touched and the answer is `null` (delta
        // `sideload-stop-unknown-app-is-a-no-op`). The hosts are the shell's own, built once the context is there.
        let answer = rpc_sideload_op_over(Some(&ctx), "sideload_stop", &[json!("a")], || {
            LaunchHosts::default()
        });
        assert_eq!(answer, Ok(Value::Null));
    }

    #[test]
    fn sideload_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("sideload-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-stop-argument-92";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![],
                vec![json!(1)],
                vec![json!({ "x": secret })],
                vec![json!("a"), json!(secret)],
            ] {
                let err = rpc_without_hosts(ctx, "sideload_stop", &args).unwrap_err();
                assert_eq!(err, "sideload_stop:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
            // An op with no generated decode is not an arm: refused with the same fixed text.
            let err = rpc_without_hosts(ctx, "sideload_not_an_arm", &[json!(secret)]).unwrap_err();
            assert_eq!(err, "sideload_not_an_arm:bad-args");
            assert!(!err.contains(secret));
        }
    }

    use std::sync::Mutex;

    use gamelib_safety::tri::Tri;

    /// What each stubbed dispatcher was called with, in order, by the name of the call.
    type Log = Arc<Mutex<Vec<(&'static str, Value)>>>;

    fn recording(log: &Log, name: &'static str, answer: Result<Value, String>) -> PortCall {
        let log = Arc::clone(log);
        Arc::new(move |args: &[Value]| {
            log.lock().unwrap().push((name, args[0].clone()));
            answer.clone()
        })
    }

    /// Every dispatcher call stubbed to answer `answer` (the safety calls get their own reply).
    fn stub_calls(log: &Log, answer: Result<Value, String>) -> PortCalls {
        let item = json!({ "id": "folder", "verdict": "yes", "reason": "ok", "isLink": false, "absent": false });
        let reply = json!({ "overall": "yes", "items": [item] });
        PortCalls {
            shortcuts_add: recording(log, "shortcuts_add", answer.clone()),
            shortcuts_remove: recording(log, "shortcuts_remove", answer.clone()),
            shortcuts_steam_remove: recording(log, "shortcuts_steam_remove", answer.clone()),
            recent_remove: recording(log, "recent_remove", answer),
            check_removal: recording(log, "check_removal", Ok(reply)),
            remove_tree: recording(
                log,
                "remove_tree",
                Ok(json!({ "overall": "yes", "items": [item], "outcome": "removed" })),
            ),
            steam_root: Arc::new(|| Some("/steam/root".to_string())),
        }
    }

    const APP: &str = "sideload-0001";

    /// The stored library entry of [`APP`], and a context whose ports call the stubs.
    fn seeded(home: &FakeHome, log: &Log, answer: Result<Value, String>) -> SideloadCtx {
        seeded_with(home, stub_calls(log, answer))
    }

    /// [`seeded`] over the dispatcher calls the caller built.
    fn seeded_with(home: &FakeHome, calls: PortCalls) -> SideloadCtx {
        let dir = home.root().join("userData").join("sideload_apps");
        std::fs::create_dir_all(&dir).unwrap();
        let entry = json!({
            "runner": "sideload", "app_name": APP, "title": "Oracle Sideload",
            "install": { "executable": "/g/game", "install_path": "/g", "platform": "linux", "is_dlc": false },
            "art_cover": "https://example.invalid/cover.png", "art_square": "https://example.invalid/square.png",
            "is_installed": true, "canRunOffline": true
        });
        std::fs::write(
            dir.join("library.json"),
            json!({ "games": [entry] }).to_string(),
        )
        .unwrap();
        build_ctx_with(launch_over(home.root()), Platform::Linux, calls)
    }

    fn game_of(call: &Value) -> &Value {
        &call["game"]
    }

    #[test]
    fn sideload_dispatch_add_shortcuts_builds_the_game_and_settings_from_the_stored_library() {
        let home = FakeHome::new("sideload-shell-add-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(json!({ "written": 1 })));
        assert_eq!(
            tauri::async_runtime::block_on(ctx.ports().add_shortcuts(APP)),
            Ok(())
        );
        let calls = log.lock().unwrap().clone();
        assert_eq!(calls.len(), 1, "one dispatcher call");
        let (name, arg) = &calls[0];
        assert_eq!(*name, "shortcuts_add");
        assert_eq!(
            game_of(arg),
            &json!({
                "appName": APP, "runner": "sideload", "title": "Oracle Sideload", "isDlc": false,
                "artSquare": "https://example.invalid/square.png", "artCover": "https://example.invalid/cover.png",
                "installPath": "/g", "executable": "/g/game", "canAddSteamShortcut": true
            })
        );
        // The three switches are off in a profile that stored nothing; the Steam path is the discovered root.
        assert_eq!(
            arg["settings"],
            json!({
                "addDesktopShortcuts": false, "addStartMenuShortcuts": false, "addSteamShortcuts": false,
                "defaultSteamPath": "/steam/root"
            })
        );
        assert_eq!(
            arg["notify"],
            json!(false),
            "the store manager's add shows nothing"
        );
        assert!(arg.get("fromMenu").is_none());
    }

    #[test]
    fn sideload_dispatch_the_remove_ports_send_the_typescripts_argument_shapes() {
        let home = FakeHome::new("sideload-shell-remove-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(Value::Null));
        let ports = ctx.ports();
        tauri::async_runtime::block_on(async {
            assert_eq!(ports.remove_shortcuts(APP).await, Ok(()));
            assert_eq!(ports.remove_steam_shortcut(APP).await, Ok(()));
            assert_eq!(ports.remove_recent(APP).await, Ok(()));
        });
        let calls = log.lock().unwrap().clone();
        let names: Vec<_> = calls.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "shortcuts_remove",
                "shortcuts_steam_remove",
                "recent_remove"
            ]
        );
        // `removeShortcuts`: `{ game, notify: false }`, no settings.
        assert_eq!(calls[0].1["notify"], json!(false));
        assert!(calls[0].1.get("settings").is_none());
        assert_eq!(game_of(&calls[0].1)["appName"], json!(APP));
        // `removeNonSteamGame`: `{ game, settings }`, no notify.
        assert!(calls[1].1.get("notify").is_none());
        assert_eq!(
            calls[1].1["settings"]["defaultSteamPath"],
            json!("/steam/root")
        );
        assert_eq!(game_of(&calls[1].1)["title"], json!("Oracle Sideload"));
        // `removeRecentGame`: `{ appName }` to the recent-games dispatcher.
        assert_eq!(calls[2].1, json!({ "appName": APP }));
    }

    #[test]
    fn sideload_dispatch_a_game_the_library_lacks_is_the_empty_title_sentinel_the_ops_refuse() {
        let home = FakeHome::new("sideload-shell-sentinel-");
        let log: Log = Arc::default();
        let ctx = build_ctx_with(
            launch_over(home.root()),
            Platform::Linux,
            stub_calls(&log, Ok(Value::Null)),
        );
        tauri::async_runtime::block_on(ctx.ports().remove_shortcuts("gone")).unwrap();
        let calls = log.lock().unwrap().clone();
        assert_eq!(
            game_of(&calls[0].1),
            &json!({
                "appName": "gone", "runner": "sideload", "title": "", "isDlc": false,
                "canAddSteamShortcut": false
            })
        );
    }

    #[test]
    fn sideload_dispatch_a_failed_port_answers_a_fixed_word_never_the_dispatchers_text() {
        let home = FakeHome::new("sideload-shell-words-");
        let secret = "/SECRET/path/with/a/name";
        let log: Log = Arc::default();
        let ctx = seeded(
            &home,
            &log,
            Err(format!("Could not write shortcuts: {secret}")),
        );
        let ports = ctx.ports();
        let answers = tauri::async_runtime::block_on(async {
            [
                ports.add_shortcuts(APP).await,
                ports.remove_shortcuts(APP).await,
                ports.remove_steam_shortcut(APP).await,
                ports.remove_recent(APP).await,
            ]
        });
        assert_eq!(
            answers,
            [
                Err("shortcuts-failed".to_string()),
                Err("shortcuts-failed".to_string()),
                Err("steam-shortcut-failed".to_string()),
                Err("recent-games-failed".to_string()),
            ]
        );
        // A dispatcher that is not installed yet is `unavailable`, the word the crate's own default answers.
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Err("shortcuts_add:not-ready".to_string()));
        assert_eq!(
            tauri::async_runtime::block_on(ctx.ports().add_shortcuts(APP)),
            Err("unavailable".to_string())
        );
    }

    fn removal_request() -> Request {
        serde_json::from_value(json!({
            "targets": [{ "id": "folder", "path": "/g", "kind": "sideload-folder", "executable": "game" }],
            "knownInstalls": [{ "key": "gog:1", "path": "/other" }],
            "selfKey": "sideload:sideload-0001",
            "protectedRoots": ["/protected"]
        }))
        .unwrap()
    }

    #[test]
    fn sideload_dispatch_check_removal_forwards_the_request_and_returns_the_reply_unchanged() {
        let home = FakeHome::new("sideload-shell-check-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(Value::Null));
        let request = removal_request();
        let reply = tauri::async_runtime::block_on(ctx.ports().check_removal(&request)).unwrap();
        assert_eq!(reply.overall, Tri::Yes);
        let calls = log.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "check_removal");
        assert_eq!(calls[0].1, serde_json::to_value(&request).unwrap());
    }

    #[test]
    fn sideload_dispatch_remove_tree_runs_only_through_the_safety_dispatcher() {
        let home = FakeHome::new("sideload-shell-tree-");
        let log: Log = Arc::default();
        let ctx = seeded(&home, &log, Ok(Value::Null));
        let request = removal_request();
        let reply = tauri::async_runtime::block_on(ctx.ports().remove_tree(&request)).unwrap();
        assert_eq!(reply.outcome, gamelib_safety::wire::Outcome::Removed);
        let calls = log.lock().unwrap().clone();
        let names: Vec<_> = calls.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            ["remove_tree"],
            "no other call, and no check of the port's own"
        );
        assert_eq!(calls[0].1, serde_json::to_value(&request).unwrap());
        // A safety dispatcher that fails is a fixed word, not its text.
        let failing = PortCalls {
            remove_tree: Arc::new(|_: &[Value]| Err("safety_remove_tree:/SECRET".to_string())),
            ..stub_calls(&log, Ok(Value::Null))
        };
        let ctx = build_ctx_with(launch_over(home.root()), Platform::Linux, failing);
        assert_eq!(
            tauri::async_runtime::block_on(ctx.ports().remove_tree(&request)).unwrap_err(),
            "rust-invoke-failed"
        );
    }

    #[test]
    fn sideload_dispatch_the_serialized_request_passes_the_real_safety_decode_and_its_reply_reads_back(
    ) {
        // The shell's own `safety_check_removal` over a folder in the fake home: read-only, so nothing is touched. Holds that
        // the crate's `Request` is accepted by the generated strict decode and the answer is the crate's `Reply`.
        let home = FakeHome::new("sideload-shell-realcheck-");
        let folder = home.root().join("Games").join("Oracle");
        std::fs::create_dir_all(&folder).unwrap();
        let request: Request = serde_json::from_value(json!({
            "targets": [{ "id": "folder", "path": folder.to_string_lossy(), "kind": "sideload-folder",
                          "executable": "game" }],
            "knownInstalls": [],
            "protectedRoots": []
        }))
        .unwrap();
        let calls = PortCalls::shell();
        let ctx = build_ctx_with(launch_over(home.root()), Platform::Linux, calls);
        let reply = tauri::async_runtime::block_on(ctx.ports().check_removal(&request)).unwrap();
        assert_eq!(reply.items.len(), 1, "one verdict for the one target");
    }

    /// The names of the stubbed dispatcher calls so far.
    fn names(log: &Log) -> Vec<&'static str> {
        log.lock().unwrap().iter().map(|(name, _)| *name).collect()
    }

    fn uninstall(ctx: &Arc<SideloadCtx>, request: Value) -> Result<Value, String> {
        rpc_sideload_op_over(Some(ctx), "sideload_uninstall", &[request], || {
            panic!("an uninstall takes no host")
        })
    }

    #[test]
    fn sideload_dispatch_uninstall_keeping_the_files_runs_the_three_bookkeeping_ports_after_the_entry_leaves(
    ) {
        let home = FakeHome::new("sideload-shell-uninstall-keep-");
        let log: Log = Arc::default();
        let ctx = Arc::new(seeded(&home, &log, Ok(Value::Null)));
        let answer = uninstall(&ctx, json!({ "appName": APP })).unwrap();
        assert_eq!(answer["stderr"], json!(""));
        assert!(answer.get("refused").is_none_or(|v| v == &json!(false)));
        // Recent games, shortcuts, then the Steam shortcut: the crate's order, each through the shell's dispatcher, and the entry is
        // already gone when they read it (the copied TypeScript quirk): the game they are told about is the empty-title sentinel.
        assert_eq!(
            names(&log),
            [
                "recent_remove",
                "shortcuts_remove",
                "shortcuts_steam_remove"
            ]
        );
        let calls = log.lock().unwrap().clone();
        assert_eq!(game_of(&calls[1].1)["title"], json!(""));
        let library = std::fs::read_to_string(
            home.root()
                .join("userData")
                .join("sideload_apps")
                .join("library.json"),
        )
        .unwrap();
        assert!(!library.contains(APP), "the entry left the library");
    }

    #[test]
    fn sideload_dispatch_uninstall_with_files_checks_twice_and_removes_only_through_the_safety_port(
    ) {
        let home = FakeHome::new("sideload-shell-uninstall-files-");
        let log: Log = Arc::default();
        let ctx = Arc::new(seeded(&home, &log, Ok(Value::Null)));
        let request = json!({ "appName": APP, "deleteFiles": true, "knownInstalls": [], "protectedRoots": [] });
        let answer = uninstall(&ctx, request).unwrap();
        assert_eq!(answer["stderr"], json!(""));
        assert_eq!(
            names(&log),
            [
                "check_removal",
                "check_removal",
                "remove_tree",
                "recent_remove",
                "shortcuts_remove",
                "shortcuts_steam_remove"
            ],
            "check, check again, then the one removal"
        );
        let calls = log.lock().unwrap().clone();
        let target = &calls[2].1["targets"][0];
        assert_eq!(target["kind"], json!("sideload-folder"));
        assert_eq!(target["path"], json!("/g"));
        assert_eq!(target["executable"], json!("game"));
    }

    #[test]
    fn sideload_dispatch_uninstall_with_a_census_that_could_not_be_read_refuses_before_any_removal()
    {
        let home = FakeHome::new("sideload-shell-uninstall-census-");
        let log: Log = Arc::default();
        // The safety guard answers `unknown` for a missing census; the stub stands in for it.
        let mut calls = stub_calls(&log, Ok(Value::Null));
        calls.check_removal = recording(
            &log,
            "check_removal",
            Ok(
                json!({ "overall": "unknown", "items": [{ "id": "folder", "verdict": "unknown", "reason": "known-installs-unreadable", "isLink": false, "absent": false }] }),
            ),
        );
        let ctx = Arc::new(seeded_with(&home, calls));
        let answer = uninstall(
            &ctx,
            json!({ "appName": APP, "deleteFiles": true, "knownInstalls": null }),
        )
        .unwrap();
        assert_eq!(answer["refused"], json!(true));
        assert_eq!(
            names(&log),
            ["check_removal"],
            "refused: nothing was removed and no bookkeeping ran"
        );
    }

    #[test]
    fn sideload_dispatch_uninstall_bad_args_never_echo() {
        let home = FakeHome::new("sideload-shell-uninstall-bad-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-uninstall-argument-92";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![],
                vec![json!(secret)],
                vec![json!({ "appName": 1 })],
                vec![json!({ "appName": "a" }), json!(secret)],
            ] {
                let err = rpc_without_hosts(ctx, "sideload_uninstall", &args).unwrap_err();
                assert_eq!(err, "sideload_uninstall:bad-args");
                assert!(!err.contains(secret));
            }
        }
        // The generated decode does not refuse an unknown key, and `knownTitles` is opaque to it (a key-to-title map); the crate decodes
        // both strictly, once the context is there.
        for arg in [
            json!({ "appName": "a", "x": secret }),
            json!({ "appName": "a", "knownTitles": { "k": 1 } }),
        ] {
            let err =
                rpc_without_hosts(Some(&installed), "sideload_uninstall", &[arg]).unwrap_err();
            assert_eq!(err, "sideload_uninstall:bad-args");
            assert!(!err.contains(secret));
        }
        assert_eq!(
            rpc_without_hosts(None, "sideload_uninstall", &[json!({ "appName": "a" })])
                .unwrap_err(),
            "sideload_uninstall:not-ready"
        );
    }

    #[test]
    fn sideload_dispatch_deletes_nothing_itself() {
        // T-92.3-15: the production half of this file holds no file or directory deletion; the only removal is the safety dispatcher's.
        let source = include_str!("sideload_dispatch.rs");
        let production = source
            .split("#[cfg(test)]")
            .next()
            .expect("the file has a production half");
        for needle in ["remove_dir", "remove_file", "fs::remove", "rmdir", "unlink"] {
            assert!(!production.contains(needle), "{needle}");
        }
        assert!(production.contains("safety_dispatch::rpc_safety_remove_tree"));
        assert!(production.contains("safety_dispatch::rpc_safety_check_removal"));
    }

    #[test]
    fn sideload_dispatch_the_shortcut_settings_read_the_switches_as_javascript_truthiness() {
        let stored = json!({
            "addDesktopShortcuts": true, "addStartMenuShortcuts": 0, "addSteamShortcuts": "yes",
            "defaultSteamPath": "/s"
        });
        assert_eq!(
            shortcut_settings(stored.as_object().unwrap()),
            json!({
                "addDesktopShortcuts": true, "addStartMenuShortcuts": false,
                "addSteamShortcuts": true, "defaultSteamPath": "/s"
            })
        );
        assert_eq!(
            shortcut_settings(&serde_json::Map::new()),
            json!({ "addDesktopShortcuts": false, "addStartMenuShortcuts": false, "addSteamShortcuts": false })
        );
    }

    #[test]
    fn sideload_dispatch_the_production_hosts_read_back_as_the_crates_own_shapes() {
        // `launch_hosts` falls back to an empty fact on a parse failure; this holds that the shell's own JSON never takes it.
        assert!(
            serde_json::from_value::<gamelib_launch::runner::call_runner::RunnerHost>(
                launch_dispatch::runner_host()
            )
            .is_ok()
        );
        assert!(
            serde_json::from_value::<gamelib_launch::prepare::launch::PrepareHost>(
                launch_dispatch::prepare_host()
            )
            .is_ok()
        );
        let hosts = launch_hosts();
        assert!(
            !hosts.runner.env.is_empty(),
            "the process environment is the runner's"
        );
    }
}
