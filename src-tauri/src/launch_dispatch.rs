//! The shell's side of the launch services (Phase 88.1, SVC-03): the one [`LaunchCtx`], and the
//! `launch_*` `rustInvoke` arms over the Tauri-free `gamelib-launch` crate.
//!
//! D-20: one `Arc<LaunchCtx>` is built by [`install`] in `run_setup` right after
//! [`knownfix_dispatch::install`], from the engine, known-fix, wine and information contexts already installed
//! (the information context is the one `info_dispatch` owns, so the native system-information channel and the
//! launch log share one single-flight cache, 88.1-11). Each `rustInvoke` arm runs the crate's `dispatch_sync` on
//! the dispatcher's worker thread. Until [`install`] has run, every arm answers `<op>:not-ready`.
//!
//! 98.2-02: the env-builder, prefix-check and prepare arms are retired, as nothing in the sidecar sent them; the
//! Rust launch runs those ops in process. `checkWineBeforeLaunch` keeps its body here for the Steam bridge.
//!
//! T-88.1-13: the arguments are decoded by a typed decode (a wrong shape is rejected the same fixed
//! `<op>:bad-args` literal before and after the install) and an arity check, and a rejection never echoes the
//! caller's value. The crate then decodes strictly again.
//!
//! T-88.1-14: the host facts the ops read (the process environment, the Darwin release) are
//! [`wine_dispatch::wine_run_host`], appended here; the sidecar sends neither.
//!
//! 88.3-06 (D-01, D-26): the `launch_run` arm starts one Play in the Rust launch funnel
//! (`gamelib_launch::funnel`); the funnel's manager hooks are [`RoutedHooks`], every one answered in Rust (98.2-01
//! retired the hook channel to the TS managers), and [`ShellFunnel`] does the funnel's window, wake lock and CLI
//! exit work through the shell's own functions. A Steam game is refused at the arm's entry: Steam Play is
//! `steamlaunch_play`.
//!
//! 88.1-14 (D-28): the context carries a dialog source, [`ShellDialogs`], the same native message box
//! `dialog_message` shows, so `checkWineBeforeLaunch` asks its question from Rust. A dismissal is `None`, never
//! index 0 (CR-04). The box is shown on a thread of its own, so the op awaits a future and a quit with the question
//! open ends the op at once.

use super::*;

use crate::legendary_hooks::{self, RoutedHooks};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::deps::WineManagerFacts;
use gamelib_launch::prepare::dialogs::LaunchDialogs;

/// The one context, set once by [`install`].
static LAUNCH_CTX: OnceLock<Arc<LaunchCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn launch_ctx() -> Option<&'static Arc<LaunchCtx>> {
    LAUNCH_CTX.get()
}

/// The name of the thread each launch question's native box is shown and awaited on (never the shared blocking
/// pool: the user may take as long as they like to answer, and a pool worker held that long is one the rest of
/// the shell needs; and dropping a runtime waits without limit for its blocking tasks).
const DIALOG_THREAD_NAME: &str = "launch-dialog";

/// The prepare steps' modal over the shell's native message box: the same box `dialog_message` builds
/// ([`dialogs::rpc_dialog_message`]: two labels are an `OkCancelCustom`, built and shown on the main thread and
/// awaited on the calling one). The call is awaited on a `launch-dialog` thread of its own ([`ask_on_own_thread`]),
/// and the op awaits a future, so `guarded` and the funnel's launch task still poll their shutdown `select!` while
/// the question is open (88.1-REVIEW WR-04). A thread still waiting for an answer at exit holds no registrant and
/// ends with the process. A dismissal, a failure to show it, a thread that would not start or ended without
/// answering, and any answer that is not a button index are all `None` (CR-04, T-88.1-34): a failed dialog is
/// never read as "Yes".
struct ShellDialogs {
    app: AppHandle,
}

impl LaunchDialogs for ShellDialogs {
    fn ask(
        &self,
        title: &str,
        message: &str,
        buttons: &[String],
    ) -> gamelib_core::process::BoxFuture<Option<usize>> {
        let app = self.app.clone();
        let argument =
            serde_json::json!({ "title": title, "message": message, "buttons": buttons });
        let shown = buttons.len();
        ask_on_own_thread(move || {
            let answer = dialogs::rpc_dialog_message(&[argument], &app).ok()?;
            // A dismissal is `null`; a click is the button's index, which must be one of the labels shown.
            answer
                .as_u64()
                .map(|index| index as usize)
                .filter(|index| *index < shown)
        })
    }
}

/// Runs `show` (the native box, which waits for the user) on a thread named [`DIALOG_THREAD_NAME`] and answers
/// what it answers through a one-shot slot, so the caller is never parked. A thread that would not start, and one
/// that ended without answering (a panic), answer `None`: a failed dialog is never read as "Yes".
fn ask_on_own_thread(
    show: impl FnOnce() -> Option<usize> + Send + 'static,
) -> gamelib_core::process::BoxFuture<Option<usize>> {
    let (tx, rx) = answer_slot::<Option<usize>>();
    let spawned = thread::Builder::new()
        .name(DIALOG_THREAD_NAME.into())
        .spawn(move || tx.send(show()));
    if spawned.is_err() {
        return Box::pin(std::future::ready(None));
    }
    Box::pin(async move { rx.await.flatten() })
}

/// The slot a dialog's thread answers into and the future reads: a value, the waker of whoever awaits it, and
/// whether the thread ended without answering.
struct AnswerSlot<T> {
    value: Option<T>,
    waker: Option<std::task::Waker>,
    closed: bool,
}

/// The sending half. Dropping it without sending (a panicking thread) closes the slot, so the future
/// answers `None` instead of waiting forever.
struct AnswerSender<T>(Arc<Mutex<AnswerSlot<T>>>);

impl<T> AnswerSender<T> {
    fn send(self, value: T) {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        slot.value = Some(value);
        if let Some(waker) = slot.waker.take() {
            waker.wake();
        }
    }
}

impl<T> Drop for AnswerSender<T> {
    fn drop(&mut self) {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        slot.closed = true;
        if let Some(waker) = slot.waker.take() {
            waker.wake();
        }
    }
}

/// The receiving half: ready with the thread's answer, or with `None` if the thread ended without one.
struct AnswerReceiver<T>(Arc<Mutex<AnswerSlot<T>>>);

impl<T> std::future::Future for AnswerReceiver<T> {
    type Output = Option<T>;

    fn poll(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<T>> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(value) = slot.value.take() {
            return std::task::Poll::Ready(Some(value));
        }
        if slot.closed {
            return std::task::Poll::Ready(None);
        }
        slot.waker = Some(cx.waker().clone());
        std::task::Poll::Pending
    }
}

fn answer_slot<T>() -> (AnswerSender<T>, AnswerReceiver<T>) {
    let slot = Arc::new(Mutex::new(AnswerSlot {
        value: None,
        waker: None,
        closed: false,
    }));
    (AnswerSender(Arc::clone(&slot)), AnswerReceiver(slot))
}

/// The funnel's window and power work over the shell's own functions (88.3-06, D-26): the main window, the
/// display-sleep wake lock and the CLI exit. Every call runs on the funnel's worker thread, the thread the
/// `rustInvoke` arms already run these functions on. A failed hide or wake lock is a fixed line in `gamelib.log` and
/// never fails the launch (the TS ignored neither failure's cause either); the exit takes the graceful path
/// ([`app_lifecycle::rpc_app_exit`]: the sidecar is told to begin its shutdown, then the app exits through the run
/// loop's exit events, so the one exit budget applies and no wait of its own is added).
struct ShellFunnel {
    app: AppHandle,
}

impl gamelib_launch::funnel::shell::FunnelShell for ShellFunnel {
    fn hide_main_window(&self) {
        if app_lifecycle::rpc_main_window_hide(&self.app).is_err() {
            shell_log("launch funnel: the main window could not be hidden");
        }
    }

    fn wake_lock_start(&self, kind: &str) -> Option<u32> {
        match wake_lock::wake_lock_start(kind) {
            Ok(id) => Some(id),
            Err(_) => {
                shell_log("launch funnel: the display wake lock could not be taken");
                None
            }
        }
    }

    fn wake_lock_stop(&self, id: u32) {
        if wake_lock::wake_lock_stop(id).is_err() {
            shell_log("launch funnel: the display wake lock could not be released");
        }
    }

    fn exit_app(&self) {
        let _ = app_lifecycle::rpc_app_exit(&self.app);
    }
}

/// The hooks the shell's launch context carries: legendary's, GOG's, sideload's and nile's, all in Rust (91.1-16, 92.1-08,
/// 92.3-10, D-16; the router and its route table are `legendary_hooks`).
fn shell_hooks() -> Arc<dyn gamelib_launch::hooks::ManagerHooks> {
    Arc::new(RoutedHooks::new(
        legendary_hooks::legendary_hooks(),
        legendary_hooks::gog_hooks(),
        legendary_hooks::nile_hooks(),
        legendary_hooks::sideload_hooks(),
    ))
}

/// The context with the shell's manager hooks ([`install`] calls this; a test calls it over its own context to see
/// what the installed one carries).
fn with_shell_hooks(ctx: LaunchCtx) -> LaunchCtx {
    ctx.with_hooks(shell_hooks())
}

/// The wine manager's shell facts for the prepare steps (88.1-14): the discovery host `getAlternativeWine` runs over
/// ([`wine_dispatch::discovery_host`], with the custom paths scanned), the install settings the global config holds now
/// and the cancel registry the renderer's `abort(version)` reaches, so a default-wine download started by a launch
/// can be cancelled like one the renderer started.
struct ShellWineManager {
    wine: Arc<gamelib_wine::ctx::WineCtx>,
}

impl WineManagerFacts for ShellWineManager {
    fn discovery_host(&self, path: Option<String>) -> Value {
        wine_dispatch::discovery_host(&self.wine, path, Some(true))
    }

    fn install_settings(&self) -> gamelib_wine::manager::install::InstallSettings {
        wine_dispatch::read_install_settings(&self.wine)
    }

    fn register_install(&self, id: &str) -> (gamelib_launch::CancellationToken, Box<dyn Send>) {
        let (cancel, guard) = wine_dispatch::register_install(id);
        (cancel, Box::new(guard))
    }
}

/// Builds the launch context from the engine, known-fix, wine and information contexts and stores it, with the
/// dialog source over the app's native message box and the manager hooks (88.2-18). A no-op when any of the four was not installed (no home
/// directory), so every launch channel answers not ready. A second call is ignored (the first context stays).
pub(crate) fn install(app: &AppHandle) {
    let (Some(engine), Some(knownfix), Some(wine), Some(info)) = (
        engine_dispatch::engine_ctx(),
        knownfix_dispatch::knownfix_ctx(),
        wine_dispatch::wine_ctx(),
        info_dispatch::info_ctx(),
    ) else {
        return;
    };
    let ctx = LaunchCtx::new(
        Arc::clone(engine),
        Arc::clone(knownfix),
        Arc::clone(wine),
        Arc::clone(info),
    )
    .with_dialogs(Arc::new(ShellDialogs { app: app.clone() }))
    .with_manager(Arc::new(ShellWineManager {
        wine: Arc::clone(wine),
    }));
    // 88.2-18 (D-26): the manager hooks the runner's error handler asks (the game's title, forceUninstall).
    // `errors` stays `None`, the production handler (88.2-09), which reads the dialogs and hooks set here.
    let ctx = with_shell_hooks(ctx);
    // 88.3-06 (D-26): the funnel's window, wake lock and CLI exit over the shell's own functions.
    let ctx = ctx.with_shell(Arc::new(ShellFunnel { app: app.clone() }));
    let _ = LAUNCH_CTX.set(Arc::new(ctx));
}

/// Runs `op` over `args` for a `rustInvoke` arm. These arms run on the dispatcher's worker thread, never
/// inside a runtime, so the crate's own `dispatch_sync` drives the op there. `ctx` is the installed context,
/// passed in so a test drives this over its own; before [`install`] the answer is `<op>:not-ready`.
fn rpc_launch_op(
    ctx: Option<&Arc<LaunchCtx>>,
    op: &'static str,
    args: &[Value],
) -> Result<Value, String> {
    let ctx = ctx.ok_or_else(|| format!("{op}:not-ready"))?;
    gamelib_launch::dispatch_sync(op, args, ctx)
}

/// The settings object of a decoded call: the generated decode takes any JSON value (`x-rust-value`), so the
/// object check is here, before the context is looked at, and answers the same fixed `<op>:bad-args`.
fn settings_object(settings: Value, op: &str) -> Result<Value, String> {
    match settings {
        Value::Object(_) => Ok(settings),
        _ => Err(format!("{op}:bad-args")),
    }
}

/// The body of the `launch_epic_service_offline` arm over a given context: the generated decode (`[service?]`, one
/// of the three service names) and an arity check first, so a bad call is rejected the same fixed `<op>:bad-args`
/// literal before and after the install and never echoes the sidecar's value, then the crate over exactly one
/// argument (an absent service is `null`, the default `Epic Games Store`).
fn epic_service_offline_over(
    ctx: Option<&Arc<LaunchCtx>>,
    args: &[Value],
) -> Result<Value, String> {
    let decoded = LaunchEpicServiceOfflineArgs::from_args(args)?;
    if args.len() > 1 {
        return Err("launch_epic_service_offline:bad-args".to_string());
    }
    let service = match decoded.service {
        None => Value::Null,
        Some(LaunchEpicServiceOfflineArgsService::EpicGamesStore) => {
            Value::String("Epic Games Store".to_string())
        }
        Some(LaunchEpicServiceOfflineArgsService::Fortnite) => {
            Value::String("Fortnite".to_string())
        }
        Some(LaunchEpicServiceOfflineArgsService::RocketLeague) => {
            Value::String("Rocket League".to_string())
        }
    };
    rpc_launch_op(ctx, "launch_epic_service_offline", &[service])
}

/// The `launch_epic_service_offline` `rustInvoke` arm (88.1-11, D-19): whether the Epic status page says a service
/// is down (`isEpicServiceOffline`). One JSON GET through the engine fetch seam, nothing when the app is not online
/// (which answers `true`); the offline notification and the log lines are Rust's. A single bounded request, so the
/// sidecar keeps it inside the 60 s `RUST_INVOKE_TIMEOUT_MS`.
pub(crate) fn rpc_launch_epic_service_offline(args: &[Value]) -> Result<Value, String> {
    epic_service_offline_over(launch_ctx(), args)
}

/// The process facts the prepare step reads that are not the wine host's: `isSteamDeckGameMode`, `isSteamDeck`,
/// `isFlatpak` and `flatpakRuntimeVersion` of `constants/environment.ts`. `env` reads one variable and `manifest`
/// the Flatpak manifest (`/app/manifest.json`), so a test can drive both; `wine` is [`wine_dispatch::wine_run_host`].
fn prepare_host_over(
    env: &dyn Fn(&str) -> Option<String>,
    manifest: &dyn Fn() -> Option<String>,
    wine: Value,
) -> Value {
    let has = |key: &str, test: &dyn Fn(&str) -> bool| env(key).is_some_and(|value| test(&value));
    let game_mode = has("XDG_CURRENT_DESKTOP", &|v| v == "gamescope");
    let desktop = has("SESSION_MANAGER", &|v| v.contains("unix/steamdeck"))
        && has("HOME", &|v| v == "/home/deck")
        && has("DESKTOP_SESSION", &|v| v.contains("steamos"));
    let flatpak = has("FLATPAK_ID", &|v| !v.is_empty());
    // The runtime version the Flatpak manifest names, `unknown` when it cannot be read, and empty off Flatpak.
    let runtime = if flatpak {
        manifest()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|manifest| manifest["runtime-version"].as_str().map(str::to_string))
            .unwrap_or_else(|| "unknown".to_string())
    } else {
        String::new()
    };
    serde_json::json!({
        "wine": wine,
        "steamDeckGameMode": game_mode,
        "steamDeck": game_mode || desktop,
        "flatpak": flatpak,
        "flatpakRuntimeVersion": runtime,
    })
}

/// [`prepare_host_over`] over this process: its environment and the Flatpak manifest, built by the shell and never
/// taken from the sidecar (T-88.1-26).
pub(crate) fn prepare_host() -> Value {
    prepare_host_over(
        &|key| std::env::var(key).ok(),
        &|| std::fs::read_to_string("/app/manifest.json").ok(),
        wine_dispatch::wine_run_host(),
    )
}

/// The body of [`rpc_launch_check_wine_before_launch`] over a given context and host: the generated decode (one
/// object of the facts only the TS has), an object check on the game's wine and an arity check first, so a bad call
/// is rejected the same fixed `<op>:bad-args` literal before and after the install and never echoes the sidecar's
/// value, then the crate over `[args, host]` (which decodes strictly again). `host` is the shell's own facts
/// (T-88.1-14), taken only once the context is there.
fn check_wine_before_launch_over(
    ctx: Option<&Arc<LaunchCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    let decoded = LaunchCheckWineBeforeLaunchArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_check_wine_before_launch:bad-args".to_string());
    }
    settings_object(decoded.wine_version, "launch_check_wine_before_launch")?;
    let ctx = ctx.ok_or_else(|| "launch_check_wine_before_launch:not-ready".to_string())?;
    rpc_launch_op(
        Some(ctx),
        "launch_check_wine_before_launch",
        &[args[0].clone(), host()],
    )
}

/// `checkWineBeforeLaunch` (88.1-14, D-28, D-19, D-30), the wine self-heal before a launch, called in process by the
/// Steam bridge (`steambridge_dispatch`; its `rustInvoke` arm is retired, 98.2-02). It checks the game's wine, then the default wine (asking the user through
/// [`ShellDialogs`] whether to continue with it), then the wines installed here, and downloads the default wine for the
/// OS when none works. It answers `{ ok, wineVersion?, persistGameWine, globalWineVersion?, log }`: the writes are data
/// for the caller to apply, Rust writes no config here (Pitfall 7). The shell appends
/// [`wine_dispatch::wine_run_host`]. A question waits for the user and a download can take minutes; the crate's
/// `guarded` registrant and the shutdown token end it at exit.
pub(crate) fn rpc_launch_check_wine_before_launch(args: &[Value]) -> Result<Value, String> {
    check_wine_before_launch_over(launch_ctx(), args, wine_dispatch::wine_run_host)
}

/// What the shell knows of its own process that a runner call needs and the sidecar must not send (T-88.1-14): the
/// environment the child inherits as a map (a variable that is not UTF-8 is left out, as the crate's snapshot holds
/// text) and the `PATH` the PowerShell probe searches (empty when it is unset or not UTF-8). The sidecar is this
/// shell's child, so its environment is this one's. `vars` and `path` are what this process reads, so a test can
/// drive both.
fn runner_host_over(
    vars: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
    path: Option<std::ffi::OsString>,
) -> Value {
    let env: serde_json::Map<String, Value> = vars
        .filter_map(|(key, value)| {
            Some((
                key.into_string().ok()?,
                Value::String(value.into_string().ok()?),
            ))
        })
        .collect();
    serde_json::json!({
        "env": env,
        "path": path.and_then(|path| path.into_string().ok()).unwrap_or_default(),
    })
}

/// [`runner_host_over`] over this process: its environment and its `PATH` (`var_os` finds `Path` on Windows). The
/// legendary shell arms append it too (91-19), so it is `pub(crate)`.
pub(crate) fn runner_host() -> Value {
    runner_host_over(std::env::vars_os(), std::env::var_os("PATH"))
}

/// The body of the `launch_runner_call` arm over a given context and host: the generated decode (one object, the
/// runner one of the five names) and an arity check first, so a bad call is rejected the same fixed `<op>:bad-args`
/// literal before and after the install and never echoes the sidecar's value, then the crate over `[call, host]`,
/// which decodes the object strictly again. `host` is the shell's own facts (T-88.1-14), taken only once the context
/// is there.
fn runner_call_over(
    ctx: Option<&Arc<LaunchCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    LaunchRunnerCallArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_runner_call:bad-args".to_string());
    }
    let ctx = ctx.ok_or_else(|| "launch_runner_call:not-ready".to_string())?;
    rpc_launch_op(Some(ctx), "launch_runner_call", &[args[0].clone(), host()])
}

/// The `launch_runner_call` `rustInvoke` arm (88.2-15, D-02, D-19): a runner command, helper class, run to its end and
/// answered as the TS `ExecResult`. The call runs here, on the dispatcher's worker thread for this one request (every
/// `rustInvoke` runs on its own spawned thread, so a long run never holds the reader or another call), and a call
/// that observes the stream writes its `runnerOutput` and `runnerSpawned` frames to the sidecar's stdin from that
/// thread before this arm returns, so they reach the sidecar ahead of the reply on the one ordered pipe. The shell
/// appends [`runner_host`]. A runner command runs as long as an install or a game, so the sidecar lists the channel as
/// unbounded (`UNBOUNDED_RUST_CHANNELS`); the abort id, `launch_runner_kill`, the crate's `guarded` registrant and the
/// shutdown token end it.
pub(crate) fn rpc_launch_runner_call(args: &[Value]) -> Result<Value, String> {
    runner_call_over(launch_ctx(), args, runner_host)
}

/// The host facts of a funnel run (T-88.1-14): the runner host (the environment the scripts inherit and the `PATH`)
/// and the wine host (the environment and the Darwin release), both read from this process, never from the sidecar.
fn funnel_host() -> Value {
    serde_json::json!({ "runner": runner_host(), "wine": wine_dispatch::wine_run_host() })
}

/// What the `launch_run` arm answers for a Steam game. Steam Play is `steamlaunch_play`; the funnel never sees one.
const STEAM_NOT_IN_FUNNEL: &str = "launch_run:steam-not-in-funnel";

/// The body of the `launch_run` arm over a given context and host: the generated decode (one object, the runner
/// one of the five names) and an arity check first, so a bad call is rejected the same fixed `<op>:bad-args` literal
/// before and after the install and never echoes the sidecar's value; then a Steam game is refused
/// ([`STEAM_NOT_IN_FUNNEL`], 98.2-01, T-98.2-01) before any hook, process or file is touched; then the crate over
/// `[params, host]`, which decodes the object strictly again. `host` is the shell's own facts, taken only once the
/// context is there.
fn launch_run_over(
    ctx: Option<&Arc<LaunchCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    let params = LaunchRunArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_run:bad-args".to_string());
    }
    if params.runner == LaunchRunArgsRunner::Steam {
        return Err(STEAM_NOT_IN_FUNNEL.to_string());
    }
    let ctx = ctx.ok_or_else(|| "launch_run:not-ready".to_string())?;
    rpc_launch_op(Some(ctx), "launch_run", &[args[0].clone(), host()])
}

/// The `launch_run` `rustInvoke` arm (88.3-06, D-01, D-19): one Play through the Rust launch funnel, answering
/// `{ status }` when the game's process is over. The funnel runs here, on the dispatcher's worker thread for this one
/// request (every `rustInvoke` runs on its own spawned thread), asks the store crates through [`RoutedHooks`]
/// and reaches the window and the wake lock through [`ShellFunnel`]. A launch spans a whole play session, so the sidecar lists
/// the channel as unbounded (`UNBOUNDED_RUST_CHANNELS`); the funnel's registrant and the app shutdown end it. There is
/// no sidecar fallback: before [`install`] the answer is `launch_run:not-ready`.
pub(crate) fn rpc_launch_run(args: &[Value]) -> Result<Value, String> {
    launch_run_over(launch_ctx(), args, funnel_host)
}

/// The boot scan over a given context and host (88.3-12, D-08, D-10): re-adopts the games a crashed GameLib left running and
/// writes the one fixed line that reports the counts (adopted, removed, owed scripts, skipped), never an app name, a path or a
/// pid list. The scan is bounded by `READOPT_BOOT_BOUND` and `READOPT_RECORD_CAP` in the crate.
fn readopt_over(ctx: &LaunchCtx, host: &gamelib_launch::runner::call_runner::RunnerHost) {
    let report = gamelib_launch::game::readopt::start_with_host(ctx, host);
    shell_log(&format!(
        "launch re-adoption: {} adopted, {} removed, {} owed scripts, {} skipped",
        report.adopted, report.removed, report.owed_scripts, report.skipped
    ));
}

/// Starts re-adoption once per boot (88.3-12, D-08, D-10), right after [`install`]: the store host is open and the one
/// context exists. The scan runs on its own named thread (`launch-readopt`), so setup never waits for it; it is synchronous
/// and bounded in the crate, and everything it leaves waiting (an exit watch, an owed script) is a task holding a shutdown
/// registrant. A no-op when the context was not installed (no home directory). An after-script a re-adopted game owes runs over
/// the shell's own environment, as a launch's does.
pub(crate) fn start_readoption() {
    let Some(ctx) = launch_ctx() else {
        return;
    };
    let ctx = Arc::clone(ctx);
    let started = std::thread::Builder::new()
        .name("launch-readopt".to_string())
        .spawn(move || {
            let host = serde_json::from_value(runner_host()).unwrap_or_default();
            readopt_over(&ctx, &host);
        });
    if started.is_err() {
        shell_log("launch re-adoption: the scan thread could not be started");
    }
}

/// The body of the `launch_readopted_announce` arm over a given context: the generated decode (no argument) and an arity check
/// first, so a bad call is rejected the same fixed `<op>:bad-args` literal before and after the install and never echoes the
/// sidecar's value, then the crate's announcement.
fn readopted_announce_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchReadoptedAnnounceArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("launch_readopted_announce:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_readopted_announce", args)
}

/// The `launch_readopted_announce` `rustInvoke` arm (88.3-12, D-19, Pitfall 9): the sidecar sends it on every `frontendReady`.
/// It re-sends `gameStatusUpdate { status: 'playing' }` for each game the boot scan adopted, marks the context so a game adopted
/// later announces itself, and answers how many it announced. It takes no argument, so it only re-sends the status of entries
/// the registry already proved. A registry read and a few pushes, so the sidecar keeps it inside the 60 s
/// `RUST_INVOKE_TIMEOUT_MS`; before [`install`] the answer is `launch_readopted_announce:not-ready`.
pub(crate) fn rpc_launch_readopted_announce(args: &[Value]) -> Result<Value, String> {
    readopted_announce_over(launch_ctx(), args)
}

/// The body of the `launch_window_raise` arm over a given context: the generated decode (`[{ context, pids?, processNames? }]`) and an
/// arity check first, so a bad call is rejected the same fixed `<op>:bad-args` literal before and after the install and never
/// echoes the sidecar's value, then the crate, which decodes the object strictly again and runs the raise.
fn window_raise_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchWindowRaiseArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_window_raise:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_window_raise", args)
}

/// The `launch_window_raise` `rustInvoke` arm (88.3-13, D-19, D-21): brings a Wine game's window to the front on macOS. The raise
/// runs `osascript` as a Helper through the context's spawn seam, at most 12 attempts 1.5 s apart and one 2.5 s settle re-raise
/// (about 21 s without a prompt; the `osascript` itself has no limit, since a first run waits on the Automation consent
/// prompt), so the sidecar lists the channel as unbounded (`UNBOUNDED_RUST_CHANNELS`); the app shutdown ends it. It answers `null`, and a
/// failed `osascript` is a warning line, never an error. There is no sidecar fallback: before [`install`] the answer is
/// `launch_window_raise:not-ready`.
pub(crate) fn rpc_launch_window_raise(args: &[Value]) -> Result<Value, String> {
    window_raise_over(launch_ctx(), args)
}

/// The body of the `launch_runner_kill` arm over a given context: the generated decode (`[streamId]`) and an arity
/// check first, then the crate, which bounds the id (a name with no path separator or control character) and ends the
/// run of the call that watches that stream. The crate answers how many runs it ended; the sidecar is told whether one
/// answered, so the answer is a boolean (`false` for an id no run holds, a run that has already ended included).
fn runner_kill_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchRunnerKillArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_runner_kill:bad-args".to_string());
    }
    let ended = rpc_launch_op(ctx, "launch_runner_kill", args)?;
    Ok(Value::Bool(ended.as_u64().is_some_and(|count| count > 0)))
}

/// The `launch_runner_kill` `rustInvoke` arm (88.2-15, D-02, D-19): ends the run of the call that watches the stream the
/// caller opened (the spawned handle's `kill()` and spawnAsync's abort send it). A lookup and a signal, so the sidecar
/// keeps it inside the 60 s `RUST_INVOKE_TIMEOUT_MS`; the crate does not cut it short at shutdown, because the quit-kill
/// runs while the shutdown token may already be cancelled. A kill never reaches another run: it ends only what answers to
/// the id the caller named.
pub(crate) fn rpc_launch_runner_kill(args: &[Value]) -> Result<Value, String> {
    runner_kill_over(launch_ctx(), args)
}

/// The body of the `launch_runner_abort` arm over a given context: the generated decode (`[abortId]`) and an arity check
/// first, then the crate, which bounds the id and answers whether a run answered to it.
fn runner_abort_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchRunnerAbortArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_runner_abort:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_runner_abort", args)
}

/// The `launch_runner_abort` `rustInvoke` arm (88.2-15, D-02, D-19): `abortController.abort()` for a run of either class,
/// by the abort id the call was given (the download manager's cancel sends it). The run then answers its call `{ abort:
/// true }`. A lookup and a signal, so the sidecar keeps it inside the 60 s `RUST_INVOKE_TIMEOUT_MS`.
pub(crate) fn rpc_launch_runner_abort(args: &[Value]) -> Result<Value, String> {
    runner_abort_over(launch_ctx(), args)
}

/// The body of the `launch_wine_command` arm over a given context and host: the generated decode (one object; a
/// `gameSettings` that is present must be an object) and an arity check first, so a bad call is rejected the same fixed
/// `<op>:bad-args` literal before and after the install and never echoes the sidecar's value, then the crate over
/// `[call, host]`, which decodes the object strictly again. `host` is the shell's own wine facts (T-88.1-14), taken only
/// once the context is there.
fn wine_command_over(
    ctx: Option<&Arc<LaunchCtx>>,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    let decoded = LaunchWineCommandArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_wine_command:bad-args".to_string());
    }
    if let Some(settings) = decoded.game_settings {
        settings_object(settings, "launch_wine_command")?;
    }
    let ctx = ctx.ok_or_else(|| "launch_wine_command:not-ready".to_string())?;
    rpc_launch_op(Some(ctx), "launch_wine_command", &[args[0].clone(), host()])
}

/// The `launch_wine_command` `rustInvoke` arm (88.2-17, D-02, D-19): `runWineCommand`, one wine command for a game or an
/// installer, answered `{ stdout, stderr, code? }`. It runs on the dispatcher's worker thread for this one request (every
/// `rustInvoke` runs on its own spawned thread, so a run that lasts as long as a game holds neither the reader nor another
/// call), and a call that observes the stream writes its `runnerOutput` and `runnerSpawned` frames from that thread before
/// the arm returns, so they precede the reply on the one ordered stdin pipe. The shell appends
/// [`wine_dispatch::wine_run_host`]. A wine command runs as long as the game or installer it hosts, so the sidecar lists the
/// channel as unbounded (`UNBOUNDED_RUST_CHANNELS`); a tracked kill, the crate's `guarded` registrant and the shutdown token
/// end it.
pub(crate) fn rpc_launch_wine_command(args: &[Value]) -> Result<Value, String> {
    wine_command_over(launch_ctx(), args, wine_dispatch::wine_run_host)
}

/// The body of the `launch_spawn_async` arm over a given context: the generated decode (`[args]` only, one object) and an
/// arity check first, so a bad call is rejected the same fixed `<op>:bad-args` literal before and after the install and
/// never echoes the sidecar's value, then the crate, which decodes the object strictly again and bounds the stream id. The
/// call needs no host: the caller names the whole environment when it wants one. A program that could not be started is the
/// crate's `Err` text, which passes through as the dispatch error.
fn spawn_async_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchSpawnAsyncArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_spawn_async:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_spawn_async", args)
}

/// The `launch_spawn_async` `rustInvoke` arm (88.2-17, D-02, D-19): `spawnAsync`, one program run to its end and answered
/// `{ code, stdout, stderr, timedOut, aborted }`. It runs on the dispatcher's worker thread for this one request, and a call
/// that observes the stream writes its `runnerOutput` frames from that thread before the arm returns, so they precede the
/// reply on the one ordered stdin pipe. A caller runs installers and archive moves for hours, so the sidecar lists the
/// channel as unbounded (`UNBOUNDED_RUST_CHANNELS`); the `launch_runner_kill` on its stream id, the caller's own timeout and
/// the crate's `guarded` registrant and shutdown token end it.
pub(crate) fn rpc_launch_spawn_async(args: &[Value]) -> Result<Value, String> {
    spawn_async_over(launch_ctx(), args)
}

/// The body of the `launch_tracked_kill` arm over a given context: the generated decode (`[{ runner?, key? }]`) and an arity
/// check first, then the crate, which bounds each name and answers how many registered runs it ended.
fn tracked_kill_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchTrackedKillArgs::from_args(args)?;
    if args.len() != 1 {
        return Err("launch_tracked_kill:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_tracked_kill", args)
}

/// The `launch_tracked_kill` `rustInvoke` arm (88.2-17, D-07, D-19): `killTracked`, the managers' stop. No field ends every
/// registered run, `runner` alone every run of that runner, both one run; the answer is how many it ended. A lookup and a
/// signal bounded by the child grace, so the sidecar keeps it inside the 60 s `RUST_INVOKE_TIMEOUT_MS`; the crate does not cut
/// it short at shutdown, because the quit-kill runs while the shutdown token may already be cancelled.
pub(crate) fn rpc_launch_tracked_kill(args: &[Value]) -> Result<Value, String> {
    tracked_kill_over(launch_ctx(), args)
}

/// The body of the `launch_tracked_kill_all` arm over a given context: no argument (anything sent is the fixed `<op>:bad-args`
/// literal, before and after the install), then the crate, which ends every registered run and answers how many.
fn tracked_kill_all_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchTrackedKillAllArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("launch_tracked_kill_all:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_tracked_kill_all", args)
}

/// The `launch_tracked_kill_all` `rustInvoke` arm (88.2-17, D-07, D-19): `killAllTracked`, ending every registered run, games
/// through their own handles and helpers through their tokens, and answering how many it ended. It waits up to the exit
/// budget's child grace for them, on the dispatcher's worker thread for this one request (never the reply thread), so the
/// sidecar keeps it inside the 60 s `RUST_INVOKE_TIMEOUT_MS`. The quit handler (88.2-19) is its one caller; the crate does not
/// cut it short at shutdown.
pub(crate) fn rpc_launch_tracked_kill_all(args: &[Value]) -> Result<Value, String> {
    tracked_kill_all_over(launch_ctx(), args)
}

/// The body of the `launch_games_running` arm over a given context: no argument, then the crate's registry read.
fn games_running_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchGamesRunningArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("launch_games_running:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_games_running", args)
}

/// The `launch_games_running` `rustInvoke` arm (88.2-17, D-07, D-19): whether a game run is registered, the answer the quit
/// check reads. A registry read, so the sidecar keeps it inside the 60 s `RUST_INVOKE_TIMEOUT_MS`.
pub(crate) fn rpc_launch_games_running(args: &[Value]) -> Result<Value, String> {
    games_running_over(launch_ctx(), args)
}

/// The body of the `launch_games_list` arm over a given context: no argument, then the crate's registry read.
fn games_list_over(ctx: Option<&Arc<LaunchCtx>>, args: &[Value]) -> Result<Value, String> {
    LaunchGamesListArgs::from_args(args)?;
    if !args.is_empty() {
        return Err("launch_games_list:bad-args".to_string());
    }
    rpc_launch_op(ctx, "launch_games_list", args)
}

/// The `launch_games_list` `rustInvoke` arm (quick 261204-l6w): the running games as `[{ runner, key }]`, the names the quit
/// dialog reads, and nothing else of a run. A registry read under one lock, so the sidecar keeps it inside the 60 s
/// `RUST_INVOKE_TIMEOUT_MS`.
pub(crate) fn rpc_launch_games_list(args: &[Value]) -> Result<Value, String> {
    games_list_over(launch_ctx(), args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_store::host::StoreHost;
    use gamelib_testutil::FakeHome;
    use gamelib_wine::ctx::WineCtx;
    use serde_json::json;

    /// A launch context over a fake HOME, built the way [`install`] builds the real one.
    fn ctx_over(home: &FakeHome) -> Arc<LaunchCtx> {
        Arc::new(ctx_built(home, None))
    }

    /// [`ctx_over`] as a value, with an engine log when one is given (a hook failure's fixed line lands there).
    fn ctx_built(
        home: &FakeHome,
        log: Option<Arc<dyn gamelib_engine::sinks::EngineLog>>,
    ) -> LaunchCtx {
        ctx_built_with(home, log, None)
    }

    /// [`ctx_built`] with the emitter the renderer's pushes go to, when one is given.
    fn ctx_built_with(
        home: &FakeHome,
        log: Option<Arc<dyn gamelib_engine::sinks::EngineLog>>,
        emitter: Option<Arc<dyn gamelib_core::emitter::FrontendEmitter>>,
    ) -> LaunchCtx {
        let root = home.root().to_path_buf();
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Linux,
            EnginePaths {
                app_folder: root.join("app"),
                user_data: root.join("app"),
                tools_path: root.join("app").join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        );
        let engine = match log {
            Some(log) => engine.with_log(log),
            None => engine,
        };
        let engine = Arc::new(match emitter {
            Some(emitter) => engine.with_emitter(emitter),
            None => engine,
        });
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
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: root.join("app"),
                user_data: root.join("app"),
                temp: root.join("temp"),
                public_dir: None,
            },
            "1.2.3".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        LaunchCtx::new(engine, knownfix, wine, info)
    }

    /// The shell's host facts, fixed: no variable set, so `LD_PRELOAD` is the empty default.
    fn host() -> Value {
        json!({"env": {}})
    }

    #[test]
    fn the_epic_arm_answers_not_ready_before_the_install_and_offline_for_an_app_that_is_not_online()
    {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        assert_eq!(
            epic_service_offline_over(None, &[]),
            Err("launch_epic_service_offline:not-ready".to_string())
        );
        // The context starts not online, so no request is made and the answer is offline.
        for args in [
            vec![],
            vec![Value::Null],
            vec![json!("Epic Games Store")],
            vec![json!("Fortnite")],
            vec![json!("Rocket League")],
        ] {
            assert_eq!(
                epic_service_offline_over(Some(&ctx), &args),
                Ok(json!(true)),
                "{args:?}"
            );
        }
        // Its one argument is optional, so an empty call is valid; anything else is the fixed literal, never
        // echoing what was sent, before and after the install.
        let secret = "/Users/someone/secret-profile-path";
        for args in [
            vec![json!(secret)],
            vec![json!("fortnite")],
            vec![json!(1)],
            vec![json!({"x": secret})],
            vec![Value::Null, Value::Null],
            vec![json!("Fortnite"), json!("Fortnite")],
        ] {
            for ctx in [None, Some(&ctx)] {
                let err = epic_service_offline_over(ctx, &args).unwrap_err();
                assert_eq!(err, "launch_epic_service_offline:bad-args", "{args:?}");
                assert!(!err.contains(secret));
            }
        }
    }

    #[test]
    fn the_prepare_host_reads_the_deck_and_flatpak_facts_the_way_the_ts_constants_do() {
        let env_of = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_string())
            }
        };
        let none = || None;
        let wine = json!({"env": {}});
        let plain = prepare_host_over(&env_of(&[]), &none, wine.clone());
        assert_eq!(
            plain,
            json!({"wine": {"env": {}}, "steamDeckGameMode": false, "steamDeck": false,
                   "flatpak": false, "flatpakRuntimeVersion": ""})
        );
        let game_mode = prepare_host_over(
            &env_of(&[("XDG_CURRENT_DESKTOP", "gamescope")]),
            &none,
            wine.clone(),
        );
        assert_eq!(game_mode["steamDeckGameMode"], json!(true));
        assert_eq!(game_mode["steamDeck"], json!(true));
        // Desktop mode needs all three of its variables.
        let desktop = prepare_host_over(
            &env_of(&[
                ("SESSION_MANAGER", "local/x,unix/steamdeck:/tmp/ICE"),
                ("HOME", "/home/deck"),
                ("DESKTOP_SESSION", "plasma-steamos-wayland"),
            ]),
            &none,
            wine.clone(),
        );
        assert_eq!(desktop["steamDeckGameMode"], json!(false));
        assert_eq!(desktop["steamDeck"], json!(true));
        let partial = prepare_host_over(
            &env_of(&[
                ("SESSION_MANAGER", "unix/steamdeck"),
                ("HOME", "/home/deck"),
            ]),
            &none,
            wine.clone(),
        );
        assert_eq!(partial["steamDeck"], json!(false));
        // Flatpak: the version the manifest names, `unknown` when it cannot be read, nothing off Flatpak.
        let manifest = || Some(r#"{"runtime-version": "24.08"}"#.to_string());
        let flatpak = prepare_host_over(
            &env_of(&[("FLATPAK_ID", "io.x.App")]),
            &manifest,
            wine.clone(),
        );
        assert_eq!(flatpak["flatpak"], json!(true));
        assert_eq!(flatpak["flatpakRuntimeVersion"], json!("24.08"));
        let unreadable =
            prepare_host_over(&env_of(&[("FLATPAK_ID", "io.x.App")]), &none, wine.clone());
        assert_eq!(unreadable["flatpakRuntimeVersion"], json!("unknown"));
        let off = prepare_host_over(&env_of(&[]), &manifest, wine);
        assert_eq!(off["flatpakRuntimeVersion"], json!(""));
    }

    fn check_wine_args(wine: Value) -> Value {
        json!({
            "appName": "1234",
            "runner": "gog",
            "wineVersion": wine,
            "verboseLogs": false,
            "disableLogs": false,
        })
    }

    #[test]
    fn the_check_wine_arm_is_not_ready_before_the_install_and_rejects_a_wrong_call_after() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let secret = "/Users/someone/secret-profile-path";
        let wine = json!({"bin": "/nonexistent/wine", "name": "W", "type": "wine"});
        assert_eq!(
            check_wine_before_launch_over(None, &[check_wine_args(wine.clone())], host),
            Err("launch_check_wine_before_launch:not-ready".to_string())
        );
        // A game wine that is not an object is refused before and after the install, without echoing it.
        for ctx in [None, Some(&ctx)] {
            let err = check_wine_before_launch_over(ctx, &[check_wine_args(json!(secret))], host)
                .unwrap_err();
            assert_eq!(err, "launch_check_wine_before_launch:bad-args");
            assert!(!err.contains(secret));
        }
        // An unknown key and a runner outside the five are refused by the generated decode.
        let mut extra = check_wine_args(wine.clone());
        extra["extra"] = json!(secret);
        let mut epic = check_wine_args(wine);
        epic["runner"] = json!("epic");
        for args in [extra, epic] {
            let err = check_wine_before_launch_over(Some(&ctx), &[args], host).unwrap_err();
            assert_eq!(err, "launch_check_wine_before_launch:bad-args");
            assert!(!err.contains(secret));
        }
    }

    #[test]
    fn a_context_with_no_dialog_source_answers_every_question_as_a_dismissal() {
        // The context the CLI builds (and `ctx_over` here) has no dialog source: the question is never shown and the
        // answer is a dismissal, which `checkWineBeforeLaunch` reads as "No" (T-88.1-34).
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        assert!(ctx.dialogs.is_none());
        let buttons = ["YES".to_string(), "NO".to_string()];
        assert_eq!(
            block_on(gamelib_launch::prepare::dialogs::ask(
                &ctx, "title", "message", &buttons
            )),
            None
        );
    }

    /// A runner call as the sidecar sends it: a `/bin/sh` that prints and exits.
    fn runner_call_args(script: &str) -> Value {
        json!({
            "commandParts": ["-c", script],
            "runner": {"name": "sideload", "bin": "/bin/sh", "logPrefix": "Sideload"},
            "env": [["ZED", "1"], ["ALPHA", "2"]]
        })
    }

    #[test]
    fn the_runner_host_is_the_shells_environment_as_a_map_and_its_path() {
        use std::ffi::OsString;
        let vars = vec![
            (OsString::from("A"), OsString::from("1")),
            (OsString::from("PATH"), OsString::from("/bin:/usr/bin")),
        ];
        assert_eq!(
            runner_host_over(vars.into_iter(), Some(OsString::from("/bin:/usr/bin"))),
            json!({"env": {"A": "1", "PATH": "/bin:/usr/bin"}, "path": "/bin:/usr/bin"})
        );
        // No PATH is the empty text, and a variable that is not UTF-8 is left out.
        assert_eq!(
            runner_host_over(std::iter::empty(), None),
            json!({"env": {}, "path": ""})
        );
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let bad = OsString::from_vec(vec![0x66, 0xff]);
            let vars = vec![(OsString::from("BAD"), bad.clone())];
            assert_eq!(
                runner_host_over(vars.into_iter(), Some(bad)),
                json!({"env": {}, "path": ""})
            );
        }
        // This process's own host carries what the process holds.
        let host = runner_host();
        assert!(host["env"].is_object());
        assert!(host["path"].is_string());
    }

    #[test]
    fn the_runner_call_arm_is_not_ready_before_the_install_and_rejects_a_wrong_call_the_same_way_after(
    ) {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let secret = "/Users/someone/secret-profile-path";
        assert_eq!(
            runner_call_over(None, &[runner_call_args("true")], host),
            Err("launch_runner_call:not-ready".to_string())
        );
        let mut stray_runner = runner_call_args("true");
        stray_runner["runner"]["name"] = json!("epic");
        let mut bad_target = runner_call_args("true");
        bad_target["logTargets"] = json!([{"target": {"kind": secret}}]);
        let wrong: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(secret)],
            vec![json!({"commandParts": secret})],
            vec![runner_call_args("true"), json!(secret)],
            vec![stray_runner],
            vec![bad_target],
        ];
        for args in wrong {
            for ctx in [None, Some(&ctx)] {
                let err = runner_call_over(ctx, &args, host).unwrap_err();
                assert_eq!(err, "launch_runner_call:bad-args", "{args:?}");
                assert!(!err.contains(secret), "{args:?}");
            }
        }
        // An unknown key and a pair that is not two items pass the generated decode and are the crate's to refuse, which
        // needs the context: the same fixed literal, never echoing what was sent.
        let mut extra = runner_call_args("true");
        extra["extra"] = json!(secret);
        let mut short_pair = runner_call_args("true");
        short_pair["env"] = json!([["ONLY-KEY"]]);
        for args in [extra, short_pair] {
            let err = runner_call_over(Some(&ctx), &[args], host).unwrap_err();
            assert_eq!(err, "launch_runner_call:bad-args");
            assert!(!err.contains(secret));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_runner_call_arm_runs_the_call_over_the_shells_host_and_answers_the_exec_result() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        // The child sees the shell's variables (the host) and the caller's own, which win.
        let got = runner_call_over(
            Some(&ctx),
            &[runner_call_args("printf '%s-%s' \"$HOST_ONLY\" \"$ZED\"")],
            || json!({"env": {"HOST_ONLY": "h", "ZED": "host", "PATH": "/usr/bin:/bin"}, "path": "/usr/bin:/bin"}),
        )
        .unwrap();
        assert_eq!(got["stdout"], json!("h-1"), "{got}");
        assert!(got.get("error").is_none(), "{got}");
        // A non-zero exit is the answer's `error`, not an `Err`.
        let failed = runner_call_over(Some(&ctx), &[runner_call_args("exit 3")], host).unwrap();
        assert!(failed["error"].is_string(), "{failed}");
    }

    #[test]
    fn the_kill_and_abort_arms_are_not_ready_before_the_install_and_reject_a_wrong_call_the_same_way_after(
    ) {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let secret = "/Users/someone/secret-profile-path";
        assert_eq!(
            runner_kill_over(None, &[json!("stream-1")]),
            Err("launch_runner_kill:not-ready".to_string())
        );
        assert_eq!(
            runner_abort_over(None, &[json!("abort-1")]),
            Err("launch_runner_abort:not-ready".to_string())
        );
        // Not a string, no argument, a second argument and an id with a path separator are the fixed literal.
        let wrong: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(1)],
            vec![json!({"x": secret})],
            vec![json!("a"), json!(secret)],
        ];
        for args in &wrong {
            for ctx in [None, Some(&ctx)] {
                let err = runner_kill_over(ctx, args).unwrap_err();
                assert_eq!(err, "launch_runner_kill:bad-args", "{args:?}");
                assert!(!err.contains(secret));
                let err = runner_abort_over(ctx, args).unwrap_err();
                assert_eq!(err, "launch_runner_abort:bad-args", "{args:?}");
                assert!(!err.contains(secret));
            }
        }
        for bad in [secret, "", "a\\b", "line\nbreak"] {
            let err = runner_kill_over(Some(&ctx), &[json!(bad)]).unwrap_err();
            assert_eq!(err, "launch_runner_kill:bad-args", "{bad:?}");
            assert!(!err.contains(secret));
            let err = runner_abort_over(Some(&ctx), &[json!(bad)]).unwrap_err();
            assert_eq!(err, "launch_runner_abort:bad-args", "{bad:?}");
            assert!(!err.contains(secret));
        }
    }

    #[test]
    fn a_kill_or_abort_for_an_id_no_run_holds_answers_false_and_reaches_nothing() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        assert_eq!(
            runner_kill_over(Some(&ctx), &[json!("unknown-stream")]),
            Ok(json!(false))
        );
        assert_eq!(
            runner_abort_over(Some(&ctx), &[json!("unknown-abort")]),
            Ok(json!(false))
        );
    }

    /// Calls a runner that sleeps on a thread, waits until the arm under test answers `true` for `id` and answers
    /// what the call answered. A run is registered only once its child is spawned, so the arm is retried.
    #[cfg(unix)]
    fn end_a_sleeping_run(
        ctx: &Arc<LaunchCtx>,
        call: Value,
        end: impl Fn(&Arc<LaunchCtx>) -> Result<Value, String>,
    ) -> Value {
        let runner_ctx = Arc::clone(ctx);
        let runner = std::thread::spawn(move || runner_call_over(Some(&runner_ctx), &[call], host));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            if end(ctx) == Ok(json!(true)) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the run never answered to its id"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        runner.join().unwrap().unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_kill_by_stream_id_ends_that_run_only_and_the_call_answers_ended() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let mut other = runner_call_args("sleep 30");
        other["streamId"] = json!("stream-other");
        other["observe"] = json!(true);
        let other_ctx = Arc::clone(&ctx);
        let other_run =
            std::thread::spawn(move || runner_call_over(Some(&other_ctx), &[other], host));
        let mut mine = runner_call_args("sleep 30");
        mine["streamId"] = json!("stream-mine");
        mine["observe"] = json!(true);
        let answered = end_a_sleeping_run(&ctx, mine, |ctx| {
            runner_kill_over(Some(ctx), &[json!("stream-mine")])
        });
        assert!(
            answered.get("abort") == Some(&json!(true)) || answered["error"].is_string(),
            "{answered}"
        );
        // The other run is still going: it answers to its own id, and then ends.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while runner_kill_over(Some(&ctx), &[json!("stream-other")]) != Ok(json!(true)) {
            assert!(
                std::time::Instant::now() < deadline,
                "the other run was gone"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        other_run.join().unwrap().unwrap();
        // Both are gone now.
        assert_eq!(
            runner_kill_over(Some(&ctx), &[json!("stream-mine")]),
            Ok(json!(false))
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_abort_by_abort_id_ends_the_run_and_the_call_answers_abort() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let mut call = runner_call_args("sleep 30");
        call["abortId"] = json!("abort-mine");
        let answered = end_a_sleeping_run(&ctx, call, |ctx| {
            runner_abort_over(Some(ctx), &[json!("abort-mine")])
        });
        assert_eq!(answered["abort"], json!(true), "{answered}");
        assert_eq!(
            runner_abort_over(Some(&ctx), &[json!("abort-mine")]),
            Ok(json!(false))
        );
    }
    /// A game's settings whose wine is not installed here: the wine command core answers `Invalid wine` for it without
    /// spawning anything, so the arms run end to end on every OS.
    fn missing_wine_settings(prefix: &std::path::Path) -> Value {
        json!({
            "winePrefix": prefix.to_string_lossy(),
            "wineVersion": {"bin": "/nonexistent/wine-bin", "name": "Nothing", "type": "wine"}
        })
    }

    fn wine_command_args(prefix: &std::path::Path) -> Value {
        json!({
            "gameSettings": missing_wine_settings(prefix),
            "commandParts": ["cmd", "/c", "echo", "x"],
            "skipPrefixCheckIKnowWhatImDoing": true,
            "options": {"env": {"ZED": "1"}, "wrappers": ["wrap"], "trackKey": "key-1"},
            "logTargets": [{"target": {"kind": "general"}}],
            "observe": false
        })
    }

    #[test]
    fn the_wine_command_arm_is_not_ready_before_the_install_and_rejects_a_wrong_call_the_same_way_after(
    ) {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let secret = "/Users/someone/secret-profile-path";
        let prefix = home.root().join("prefix");
        assert_eq!(
            wine_command_over(None, &[wine_command_args(&prefix)], host),
            Err("launch_wine_command:not-ready".to_string())
        );

        let mut command_settings_text = wine_command_args(&prefix);
        command_settings_text["gameSettings"] = json!(secret);
        let mut command_stray_target = wine_command_args(&prefix);
        command_stray_target["logTargets"] = json!([{"target": {"kind": secret}}]);
        let wrong_command: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(secret)],
            vec![json!({"commandParts": secret})],
            vec![wine_command_args(&prefix), json!(secret)],
            vec![command_settings_text],
            vec![command_stray_target],
        ];
        for args in &wrong_command {
            for ctx in [None, Some(&ctx)] {
                let err = wine_command_over(ctx, args, host).unwrap_err();
                assert_eq!(err, "launch_wine_command:bad-args", "{args:?}");
                assert!(!err.contains(secret), "{args:?}");
            }
        }
        // An unknown key passes the generated decode and is the crate's to refuse, which needs the context: the same literal.
        let mut extra = wine_command_args(&prefix);
        extra["extra"] = json!(secret);
        let err = wine_command_over(Some(&ctx), &[extra], host).unwrap_err();
        assert_eq!(err, "launch_wine_command:bad-args");
        assert!(!err.contains(secret));
    }

    #[test]
    fn the_wine_command_arm_runs_the_call_over_the_shells_wine_host_and_answers_stdout_and_stderr()
    {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let prefix = home.root().join("prefix");
        let got = wine_command_over(Some(&ctx), &[wine_command_args(&prefix)], host).unwrap();
        // A wine that is not installed is refused without a spawn: an empty stdout, `Invalid wine` and no code.
        assert_eq!(got, json!({"stdout": "", "stderr": "Invalid wine"}));
        // The shell's own host carries its wine facts: the process environment.
        let own = wine_dispatch::wine_run_host();
        assert!(own["env"].is_object());
    }

    /// A spawnAsync call as the sidecar sends it: `/bin/sh -c <script>` with a `PATH` and nothing else in its environment.
    fn spawn_async_args(script: &str) -> Value {
        json!({
            "command": "/bin/sh",
            "args": ["-c", script],
            "env": {"PATH": "/usr/bin:/bin"}
        })
    }

    #[test]
    fn the_spawn_async_kill_and_query_arms_are_not_ready_before_the_install_and_reject_a_wrong_call_the_same_way_after(
    ) {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let secret = "/Users/someone/secret-profile-path";
        assert_eq!(
            spawn_async_over(None, &[spawn_async_args("true")]),
            Err("launch_spawn_async:not-ready".to_string())
        );
        assert_eq!(
            tracked_kill_over(None, &[json!({})]),
            Err("launch_tracked_kill:not-ready".to_string())
        );
        assert_eq!(
            tracked_kill_all_over(None, &[]),
            Err("launch_tracked_kill_all:not-ready".to_string())
        );
        assert_eq!(
            games_running_over(None, &[]),
            Err("launch_games_running:not-ready".to_string())
        );
        assert_eq!(
            games_list_over(None, &[]),
            Err("launch_games_list:not-ready".to_string())
        );

        let mut stray_timeout = spawn_async_args("true");
        stray_timeout["timeoutMs"] = json!(secret);
        let wrong_spawn: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(secret)],
            vec![json!({"command": 1})],
            vec![json!({"args": [secret]})],
            vec![spawn_async_args("true"), json!(secret)],
            vec![stray_timeout],
        ];
        for args in &wrong_spawn {
            for ctx in [None, Some(&ctx)] {
                let err = spawn_async_over(ctx, args).unwrap_err();
                assert_eq!(err, "launch_spawn_async:bad-args", "{args:?}");
                assert!(!err.contains(secret), "{args:?}");
            }
        }
        // An unknown key passes the generated decode and is the crate's to refuse, which needs the context: the same literal.
        let mut extra = spawn_async_args("true");
        extra["extra"] = json!(secret);
        let err = spawn_async_over(Some(&ctx), &[extra]).unwrap_err();
        assert_eq!(err, "launch_spawn_async:bad-args");
        assert!(!err.contains(secret));
        // A stream id with a path separator is refused by the crate with the same literal.
        let mut bad_id = spawn_async_args("true");
        bad_id["streamId"] = json!(secret);
        let err = spawn_async_over(Some(&ctx), &[bad_id]).unwrap_err();
        assert_eq!(err, "launch_spawn_async:bad-args");

        let wrong_kill: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(secret)],
            vec![json!({"runner": 1})],
            vec![json!({}), json!(secret)],
        ];
        for args in &wrong_kill {
            for ctx in [None, Some(&ctx)] {
                let err = tracked_kill_over(ctx, args).unwrap_err();
                assert_eq!(err, "launch_tracked_kill:bad-args", "{args:?}");
                assert!(!err.contains(secret), "{args:?}");
            }
        }
        // An unbounded name and an unknown key are the crate's to refuse.
        for bad in [
            json!({"runner": ""}),
            json!({"key": secret.repeat(40)}),
            json!({"x": 1}),
        ] {
            let err = tracked_kill_over(Some(&ctx), &[bad]).unwrap_err();
            assert_eq!(err, "launch_tracked_kill:bad-args");
            assert!(!err.contains(secret));
        }
        // The three queries take nothing: anything sent is the fixed literal, before and after the install.
        for args in [vec![json!(secret)], vec![json!({}), json!(1)]] {
            for ctx in [None, Some(&ctx)] {
                let err = tracked_kill_all_over(ctx, &args).unwrap_err();
                assert_eq!(err, "launch_tracked_kill_all:bad-args");
                let err = games_running_over(ctx, &args).unwrap_err();
                assert_eq!(err, "launch_games_running:bad-args");
                assert!(!err.contains(secret));
                let err = games_list_over(ctx, &args).unwrap_err();
                assert_eq!(err, "launch_games_list:bad-args");
                assert!(!err.contains(secret));
            }
        }
    }

    #[test]
    fn the_registry_arms_answer_nothing_running_over_an_empty_registry() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        assert_eq!(games_running_over(Some(&ctx), &[]), Ok(json!(false)));
        assert_eq!(games_list_over(Some(&ctx), &[]), Ok(json!([])));
        assert_eq!(tracked_kill_all_over(Some(&ctx), &[]), Ok(json!(0)));
        assert_eq!(tracked_kill_over(Some(&ctx), &[json!({})]), Ok(json!(0)));
        assert_eq!(
            tracked_kill_over(Some(&ctx), &[json!({"runner": "gog", "key": "none"})]),
            Ok(json!(0))
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_spawn_async_arm_runs_a_real_program_and_answers_its_result() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let got = spawn_async_over(
            Some(&ctx),
            &[spawn_async_args("printf out; printf err >&2; exit 3")],
        )
        .unwrap();
        assert_eq!(
            got,
            json!({"code": 3, "stdout": "out", "stderr": "err", "timedOut": false, "aborted": false})
        );
        // A timeout the TypeScript held as NaN or Infinity arrives as null and is no timeout at all.
        let mut no_timeout = spawn_async_args("printf done");
        no_timeout["timeoutMs"] = Value::Null;
        let got = spawn_async_over(Some(&ctx), &[no_timeout]).unwrap();
        assert_eq!(got["stdout"], json!("done"), "{got}");
        assert_eq!(got["timedOut"], json!(false), "{got}");
        // A timeout ends the child and answers `timedOut` with a null code.
        let mut slow = spawn_async_args("sleep 30");
        slow["timeoutMs"] = json!(300);
        let got = spawn_async_over(Some(&ctx), &[slow]).unwrap();
        assert_eq!(got["timedOut"], json!(true), "{got}");
        assert_eq!(got["code"], Value::Null, "{got}");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_cannot_start_is_the_spawn_async_dispatch_error_with_the_crates_text() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let mut call = spawn_async_args("true");
        call["command"] = json!(home.root().join("no-such-program").to_string_lossy());
        let err = spawn_async_over(Some(&ctx), &[call]).unwrap_err();
        assert!(!err.is_empty());
        assert!(
            !err.ends_with(":bad-args") && !err.ends_with(":not-ready"),
            "{err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_spawn_async_kill_by_stream_id_ends_that_call_with_aborted() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let mut call = spawn_async_args("sleep 30");
        call["streamId"] = json!("spawn-stream-1");
        let call_ctx = Arc::clone(&ctx);
        let run = std::thread::spawn(move || spawn_async_over(Some(&call_ctx), &[call]));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while runner_kill_over(Some(&ctx), &[json!("spawn-stream-1")]) != Ok(json!(true)) {
            assert!(
                std::time::Instant::now() < deadline,
                "the call never registered"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let got = run.join().unwrap().unwrap();
        assert_eq!(got["aborted"], json!(true), "{got}");
        assert_eq!(got["code"], Value::Null, "{got}");
    }

    /// A runner call that marks that it has started and then sleeps, tracked under `{ sideload, key }`, on a thread. The run
    /// is registered before its child is spawned, so the marker proves the registry holds it.
    #[cfg(unix)]
    fn sleeping_tracked_run(
        ctx: &Arc<LaunchCtx>,
        key: &str,
        marker: &std::path::Path,
    ) -> std::thread::JoinHandle<Result<Value, String>> {
        let mut call = runner_call_args(&format!("touch '{}'; sleep 30", marker.display()));
        call["trackKey"] = json!(key);
        let ctx = Arc::clone(ctx);
        std::thread::spawn(move || runner_call_over(Some(&ctx), &[call], host))
    }

    #[cfg(unix)]
    fn wait_for_markers(markers: &[std::path::PathBuf]) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !markers.iter().all(|marker| marker.exists()) {
            assert!(
                std::time::Instant::now() < deadline,
                "the runs never started"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_tracked_kill_ends_the_run_its_filter_names_and_a_kill_all_ends_the_rest() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let markers: Vec<std::path::PathBuf> = ["one", "two", "three"]
            .iter()
            .map(|name| home.root().join(format!("started-{name}")))
            .collect();
        let first = sleeping_tracked_run(&ctx, "key-one", &markers[0]);
        let second = sleeping_tracked_run(&ctx, "key-two", &markers[1]);
        let third = sleeping_tracked_run(&ctx, "key-three", &markers[2]);
        wait_for_markers(&markers);
        // The helper runs are not games.
        assert_eq!(games_running_over(Some(&ctx), &[]), Ok(json!(false)));
        assert_eq!(games_list_over(Some(&ctx), &[]), Ok(json!([])));

        // A filter that names nothing registered ends nothing.
        assert_eq!(
            tracked_kill_over(Some(&ctx), &[json!({"runner": "sideload", "key": "other"})]),
            Ok(json!(0))
        );
        // Both fields end one run, and only that run.
        assert_eq!(
            tracked_kill_over(
                Some(&ctx),
                &[json!({"runner": "sideload", "key": "key-one"})]
            ),
            Ok(json!(1))
        );
        let ended = first.join().unwrap().unwrap();
        assert!(
            ended.get("abort") == Some(&json!(true)) || ended["error"].is_string(),
            "{ended}"
        );
        assert!(!second.is_finished() && !third.is_finished());

        // A kill-all ends every run still registered and answers how many.
        assert_eq!(tracked_kill_all_over(Some(&ctx), &[]), Ok(json!(2)));
        for run in [second, third] {
            let ended = run.join().unwrap().unwrap();
            assert!(
                ended.get("abort") == Some(&json!(true)) || ended["error"].is_string(),
                "{ended}"
            );
        }
        assert_eq!(tracked_kill_all_over(Some(&ctx), &[]), Ok(json!(0)));
    }

    // ---- the launch dialog and the installed context (88.1-14, 88.2-18) ------------------------------

    use gamelib_launch::hooks::testing::{HookCall, RecordingHooks};
    use gamelib_launch::hooks::{LaunchFacts, LaunchHookReply};
    use gamelib_launch::runner::RunnerName;
    use std::future::Future;

    /// Drives a future to its answer on the calling thread.
    fn block_on<F: Future>(future: F) -> F::Output {
        struct ThreadWaker(thread::Thread);
        impl std::task::Wake for ThreadWaker {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let waker = std::task::Waker::from(Arc::new(ThreadWaker(thread::current())));
        let mut cx = std::task::Context::from_waker(&waker);
        let mut future = Box::pin(future);
        loop {
            if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
                return out;
            }
            thread::park_timeout(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_launch_dialog_is_shown_on_a_thread_of_its_own_and_never_blocks_the_caller() {
        let (name_tx, name_rx) = std::sync::mpsc::channel::<Option<String>>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let future = ask_on_own_thread(move || {
            name_tx
                .send(thread::current().name().map(str::to_string))
                .ok();
            // A closure run inline on the caller would answer `Some(9)` here, after the timeout.
            match release_rx.recv_timeout(Duration::from_secs(10)) {
                Ok(()) => Some(0),
                Err(_) => Some(9),
            }
        });
        // The caller got its future back while the box is still waiting for an answer.
        let name = name_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the dialog closure never ran");
        assert_eq!(name.as_deref(), Some(DIALOG_THREAD_NAME));
        assert_ne!(
            name.as_deref(),
            thread::current().name(),
            "the box was shown on the caller's thread"
        );
        release_tx.send(()).unwrap();
        assert_eq!(block_on(future), Some(0));
    }

    #[test]
    fn a_launch_dialog_thread_that_ends_without_answering_is_a_dismissal() {
        // A box that could not be shown (here a panic on its thread) is never read as "Yes".
        let answer = block_on(ask_on_own_thread(|| panic!("the box could not be shown")));
        assert_eq!(answer, None);
    }

    /// The text of the part of `install` the shell composes its context in.
    fn install_source() -> &'static str {
        let source = include_str!("launch_dispatch.rs");
        let start = source.find("pub(crate) fn install(").unwrap();
        let end = start + source[start..].find("/// Runs `op` over `args`").unwrap();
        &source[start..end]
    }

    #[test]
    fn the_installed_context_carries_the_hooks_the_dialogs_and_the_default_error_handler() {
        let home = FakeHome::new("launch-shell-");
        let ctx = with_shell_hooks(ctx_built(&home, None));
        assert!(ctx.hooks.is_some(), "the shell context carries the hooks");
        // The runner's RunnerErrors default (None) is the 88.2-09 error_handler, which reads these hooks.
        assert!(ctx.errors.is_none());
        // `install` builds the real context from an AppHandle no unit test has, so its composition is pinned
        // as source: the dialogs (88.1) and the hooks (88.2-18) are both set before the context is stored.
        let install = install_source();
        assert!(install.contains(".with_dialogs(Arc::new(ShellDialogs"));
        assert!(install.contains("with_shell_hooks(ctx)"));
        assert!(!install.contains("with_errors("));
    }

    /// Polls `condition` until it holds or five seconds pass.
    #[cfg(unix)]
    fn wait_until(condition: impl Fn() -> bool) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            if condition() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        condition()
    }

    // ---- the funnel over the shell (88.3-06, D-01, D-19, D-26) ---------------------------------------------

    fn launch_run_params(app_name: &str) -> Value {
        json!({ "appName": app_name, "runner": "sideload" })
    }

    /// Recording hooks that answer a native game installed at `install_path`, whose process starts and ends at once.
    fn recording_native_game(install_path: &str) -> Arc<RecordingHooks> {
        let facts: LaunchFacts = serde_json::from_value(json!({
            "gameInfo": {
                "title": "Alpha",
                "install": { "install_path": install_path, "platform": "linux" }
            },
            "settings": {},
            "isNative": true,
        }))
        .unwrap();
        Arc::new(
            RecordingHooks::new()
                .with_launch_facts(Ok(facts))
                .with_launch(Ok(LaunchHookReply {
                    launched: true,
                    rotated: false,
                })),
        )
    }

    /// An install folder under `home` that exists, so the funnel goes on to the launch.
    fn installed_game(home: &FakeHome) -> String {
        let install = home.root().join("games").join("alpha");
        std::fs::create_dir_all(&install).unwrap();
        install.to_string_lossy().into_owned()
    }

    fn no_host() -> Value {
        json!({})
    }

    #[test]
    fn launch_run_reaches_the_funnel_and_asks_no_store_for_a_hook_it_does_not_define() {
        for runner in ["legendary", "nile", "sideload"] {
            let home = FakeHome::new("launch-shell-");
            let recorder = recording_native_game(&installed_game(&home));
            let routed = RoutedHooks::new(
                recorder.clone(),
                recorder.clone(),
                recorder.clone(),
                recorder.clone(),
            );
            let ctx = Arc::new(ctx_built(&home, None).with_hooks(Arc::new(routed)));

            let params = json!({ "appName": "alpha", "runner": runner });
            let answer = launch_run_over(Some(&ctx), &[params], no_host);
            assert_eq!(answer, Ok(json!({ "status": "done" })), "{runner}");

            let calls = recorder.calls();
            assert!(
                matches!(calls.first(), Some(HookCall::LaunchFacts { .. })),
                "{runner}: {calls:?}"
            );
            assert!(
                calls
                    .iter()
                    .any(|call| matches!(call, HookCall::Launch { .. })),
                "{runner}: {calls:?}"
            );
            // Presence and the bottle re-persist are the router's own `unavailable`: no store was asked, and the
            // launch still ran to `done`.
            assert!(
                !calls.iter().any(|call| matches!(
                    call,
                    HookCall::SetPresence { .. }
                        | HookCall::ClearPresence { .. }
                        | HookCall::PersistBottleWineVersion { .. }
                )),
                "{runner}: {calls:?}"
            );
        }
    }

    #[test]
    fn launch_run_refuses_a_steam_game_before_any_hook() {
        let home = FakeHome::new("launch-shell-");
        // The recorder is the context's hooks itself, so any hook call at all is seen.
        let recorder = recording_native_game(&installed_game(&home));
        let ctx = Arc::new(ctx_built(&home, None).with_hooks(recorder.clone()));
        let params = json!({ "appName": "440", "runner": "steam" });
        for ctx in [None, Some(&ctx)] {
            let answer = launch_run_over(ctx, std::slice::from_ref(&params), || {
                panic!("a refused launch reads no host facts")
            });
            assert_eq!(answer, Err("launch_run:steam-not-in-funnel".to_string()));
        }
        assert!(recorder.calls().is_empty(), "{:?}", recorder.calls());
    }

    #[test]
    fn launch_run_is_not_ready_before_the_install_and_rejects_a_wrong_call_the_same_way_after() {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        assert_eq!(
            launch_run_over(None, &[launch_run_params("alpha")], no_host),
            Err("launch_run:not-ready".to_string())
        );
        let secret = "SECRET-APP-NAME";
        let wrong: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!("not an object")],
            vec![json!({ "runner": "legendary" })],
            vec![json!({ "appName": secret })],
            vec![json!({ "appName": secret, "runner": "epic" })],
            vec![json!({ "appName": secret, "runner": "gog", "args": "-windowed" })],
            vec![json!({ "appName": secret, "runner": "gog", "skipVersionCheck": "yes" })],
            vec![json!({ "appName": secret, "runner": "gog" }), json!(secret)],
        ];
        for args in &wrong {
            for ctx in [None, Some(&ctx)] {
                let err = launch_run_over(ctx, args, no_host).unwrap_err();
                assert_eq!(err, "launch_run:bad-args", "{args:?}");
                assert!(!err.contains(secret), "{args:?}");
            }
        }
        // An unknown key passes the generated decode and is the crate's to refuse, which needs the context.
        let err = launch_run_over(
            Some(&ctx),
            &[json!({ "appName": secret, "runner": "gog", "extra": 1 })],
            no_host,
        )
        .unwrap_err();
        assert_eq!(err, "launch_run:bad-args");
        assert!(!err.contains(secret));
        // An app name the crate refuses (empty, or longer than its bound), and a host it does not know.
        for name in [String::new(), "a".repeat(257)] {
            let err = launch_run_over(
                Some(&ctx),
                &[json!({ "appName": name, "runner": "gog" })],
                no_host,
            )
            .unwrap_err();
            assert_eq!(err, "launch_run:bad-args");
        }
        let err = launch_run_over(
            Some(&ctx),
            &[launch_run_params("alpha")],
            || json!({ "other": 1 }),
        )
        .unwrap_err();
        assert_eq!(err, "launch_run:bad-args");
    }

    #[test]
    fn the_funnel_host_carries_the_runner_host_and_the_wine_host_and_the_crate_accepts_it() {
        let host = funnel_host();
        assert!(host["runner"]["env"].is_object());
        assert!(host["runner"]["path"].is_string());
        assert!(host["wine"]["env"].is_object());
        // The crate's strict decode takes exactly this shape, so a real call is not refused for its host.
        let decoded: gamelib_launch::funnel::FunnelHost = serde_json::from_value(host).unwrap();
        assert!(!decoded.runner.env.is_empty());
    }

    #[test]
    fn the_installed_context_carries_the_funnel_shell_over_the_shells_own_functions() {
        // `install` builds the context from an AppHandle no unit test has, so its composition is pinned as source.
        let install = install_source();
        assert!(install.contains("with_shell_hooks(ctx)"));
        assert!(install.contains(".with_shell(Arc::new(ShellFunnel"));
        // ShellFunnel is the shell's own functions: the window, the wake lock, and the graceful exit.
        let source = include_str!("launch_dispatch.rs");
        let start = source
            .find("impl gamelib_launch::funnel::shell::FunnelShell for ShellFunnel")
            .unwrap();
        let end = start
            + source[start..]
                .find("/// The hooks the shell's launch context carries")
                .unwrap();
        let shell = &source[start..end];
        for call in [
            "app_lifecycle::rpc_main_window_hide(&self.app)",
            "wake_lock::wake_lock_start(kind)",
            "wake_lock::wake_lock_stop(id)",
            "app_lifecycle::rpc_app_exit(&self.app)",
        ] {
            assert!(shell.contains(call), "{call}");
        }
        // A failed hide or wake lock is a fixed line and never an error of the launch.
        assert_eq!(shell.matches("shell_log(\"launch funnel: ").count(), 3);
    }

    // ---- re-adoption at boot and its announcement (88.3-12) ------------------------------------------

    /// What the renderer would have been pushed. Unix only, like the one test that reads it.
    #[cfg(unix)]
    #[derive(Default)]
    struct Pushed(std::sync::Mutex<Vec<(String, Vec<Value>)>>);

    #[cfg(unix)]
    impl Pushed {
        fn statuses(&self) -> Vec<Value> {
            self.0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .iter()
                .filter(|(channel, _)| channel == "gameStatusUpdate")
                .flat_map(|(_, args)| args.clone())
                .collect()
        }
    }

    #[cfg(unix)]
    impl gamelib_core::emitter::FrontendEmitter for Pushed {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push((channel.to_string(), args));
        }
    }

    /// Ends the game it names when dropped, on a pass or a panic.
    #[cfg(unix)]
    struct Stray(u32, Option<u64>);

    #[cfg(unix)]
    impl Drop for Stray {
        fn drop(&mut self) {
            if let Some(stamp) = self.1 {
                let _ = gamelib_proc::kill_tree::kill_game_tree(
                    self.0,
                    stamp,
                    std::time::Duration::from_millis(500),
                );
            }
        }
    }

    #[test]
    fn the_window_raise_arm_is_not_ready_before_the_install_and_rejects_a_wrong_call_the_same_way_after(
    ) {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        let call = json!({ "context": "bridge:1", "pids": ["12", "x"], "processNames": ["a.exe"] });
        assert_eq!(
            window_raise_over(None, std::slice::from_ref(&call)),
            Err("launch_window_raise:not-ready".to_string())
        );
        // A Linux context: the raise is the no-op the TS had off macOS, and the answer is null.
        assert_eq!(
            window_raise_over(Some(&ctx), std::slice::from_ref(&call)),
            Ok(Value::Null)
        );
        let secret = "SECRET-RAISE-CONTEXT";
        let wrong: Vec<Vec<Value>> = vec![
            vec![],
            vec![json!(secret)],
            vec![json!({})],
            vec![json!({ "pids": [secret] })],
            vec![json!({ "context": 1, "pids": [secret] })],
            vec![json!({ "context": "c", "pids": secret })],
            vec![json!({ "context": "c", "pids": [1] })],
            vec![call.clone(), json!(secret)],
        ];
        for args in &wrong {
            for ctx in [None, Some(&ctx)] {
                let err = window_raise_over(ctx, args).unwrap_err();
                assert_eq!(err, "launch_window_raise:bad-args", "{args:?}");
                assert!(!err.contains(secret), "{args:?}");
            }
        }
        // An unknown key passes the generated decode (it ignores unknown keys) and is the crate's strict decode to refuse.
        let err = window_raise_over(Some(&ctx), &[json!({ "context": "c", "script": secret })])
            .unwrap_err();
        assert_eq!(err, "launch_window_raise:bad-args");
        assert!(!err.contains(secret));
    }

    #[test]
    fn the_readoption_arm_is_not_ready_before_the_install_and_rejects_a_wrong_call_the_same_way_after(
    ) {
        let home = FakeHome::new("launch-shell-");
        let ctx = ctx_over(&home);
        assert_eq!(
            readopted_announce_over(None, &[]),
            Err("launch_readopted_announce:not-ready".to_string())
        );
        // Nothing adopted: the announcement says so and marks the context.
        assert_eq!(readopted_announce_over(Some(&ctx), &[]), Ok(json!(0)));
        let secret = "/Users/someone/secret-profile-path";
        for args in [
            vec![json!(secret)],
            vec![json!({ "appName": secret })],
            vec![Value::Null],
        ] {
            for ctx in [None, Some(&ctx)] {
                let err = readopted_announce_over(ctx, &args).unwrap_err();
                assert_eq!(err, "launch_readopted_announce:bad-args", "{args:?}");
                assert!(!err.contains(secret));
            }
        }
    }

    #[test]
    fn the_boot_call_is_one_named_thread_started_right_after_the_install() {
        let main = include_str!("main.rs");
        let setup = main
            .split("fn run_setup(")
            .nth(1)
            .expect("run_setup is in main.rs");
        assert_eq!(
            setup.matches("launch_dispatch::start_readoption()").count(),
            1
        );
        let install = setup
            .find("launch_dispatch::install(app.handle())")
            .expect("run_setup installs the launch context");
        let start = setup
            .find("launch_dispatch::start_readoption()")
            .expect("run_setup starts re-adoption");
        assert!(install < start, "re-adoption starts after the install");
        // Setup never waits for the scan: it runs on its own named thread.
        let source = include_str!("launch_dispatch.rs");
        let body = source
            .split("pub(crate) fn start_readoption()")
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .expect("start_readoption is in launch_dispatch.rs");
        assert!(body.contains("\"launch-readopt\""), "{body}");
        assert!(body.contains(".spawn("), "{body}");
        assert!(!body.contains(".join("), "setup must not wait for the scan");
    }

    #[test]
    fn the_boot_scan_without_an_install_does_nothing() {
        // The shell's context is a process-wide static no unit test installs, so the call is a no-op here.
        assert!(launch_ctx().is_none());
        start_readoption();
    }

    #[cfg(unix)]
    #[test]
    fn a_surviving_game_is_adopted_at_boot_announced_and_killed_by_the_quit() {
        use gamelib_launch::game::record::{
            record_path, write_atomic, LaunchRecord, RecordState, RECORD_VERSION,
        };
        let home = FakeHome::new("launch-shell-");
        let pushed = Arc::new(Pushed::default());
        let ctx = Arc::new(ctx_built_with(&home, None, Some(pushed.clone())));

        // The game an earlier GameLib started: its own session, its leader and start stamp the proof. The handle is
        // dropped without waiting, as a crash drops it.
        let mut cmd = std::process::Command::new("sleep");
        cmd.arg("300")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let handle = gamelib_proc::spawn_game_tracked(cmd, None).expect("spawn the game");
        let (pid, stamp) = (handle.pid, handle.stamp.expect("the game's start stamp"));
        let _stray = Stray(pid, Some(stamp));
        drop(handle);

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis() as u64;
        let app_folder = home.root().join("app");
        let path = record_path(&app_folder, RunnerName::Sideload, "survivor");
        write_atomic(
            &path,
            &LaunchRecord {
                version: RECORD_VERSION,
                runner: "sideload".to_string(),
                app_name: "survivor".to_string(),
                pid,
                stamp,
                pgid: pid,
                members: Vec::new(),
                launch_started_at_ms: now.saturating_sub(5_000),
                start_playing_at_ms: now.saturating_sub(4_000),
                state: RecordState::Running,
                killed_at_ms: None,
                after_script: None,
                capture_offset: None,
            },
        )
        .expect("the record is written");

        // The boot scan, the way `start_readoption` runs it (on a plain thread, as the named one is).
        let scan = {
            let ctx = Arc::clone(&ctx);
            std::thread::spawn(move || readopt_over(&ctx, &Default::default()))
        };
        scan.join().expect("the scan thread");

        // Nothing is announced before the renderer listens; then the announce answers one game, as Playing.
        assert!(pushed.statuses().is_empty(), "{:?}", pushed.statuses());
        assert_eq!(readopted_announce_over(Some(&ctx), &[]), Ok(json!(1)));
        assert_eq!(
            pushed.statuses(),
            vec![json!({ "appName": "survivor", "runner": "sideload", "status": "playing" })]
        );
        // The quit dialog sees it, and names it by its runner and key alone.
        assert_eq!(games_running_over(Some(&ctx), &[]), Ok(json!(true)));
        assert_eq!(
            games_list_over(Some(&ctx), &[]),
            Ok(json!([{ "runner": "sideload", "key": "survivor" }]))
        );
        assert!(gamelib_proc::probe::is_alive(pid));

        // The quit's kill ends it through its proof, and its record, which owes no after script, is
        // removed at the kill (quick 261128-dth)..
        assert_eq!(tracked_kill_all_over(Some(&ctx), &[]), Ok(json!(1)));
        assert!(
            wait_until(|| !gamelib_proc::probe::is_alive(pid)),
            "the game was not ended"
        );
        assert!(
            wait_until(|| !path.exists()),
            "a record that owes nothing was kept"
        );
        assert!(
            wait_until(|| games_running_over(Some(&ctx), &[]) == Ok(json!(false))),
            "the registry still holds the game"
        );
    }
}
