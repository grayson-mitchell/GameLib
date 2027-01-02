//! The game page's control channels answered by the shell (Phase 98.3). `repair` is Verify (98.3-08): a thin adapter
//! over `gamelib_app::repair`, which holds the order and the words. `kill` is Stop (98.3-10): the same shape over
//! `gamelib_app::kill`.
//!
//! **The Steam arm.** A title installed in its bridge bottle runs the orchestrator's
//! [`run_verify`](gamelib_steambridge::orchestrate::maintenance::run_verify), which sends no frame and takes its own run;
//! else a title with a native manifest runs `steaminstall_validate`; else the body refuses it. **The other stores** run
//! their crate's own `repair`, the body the `rustInvoke` arm ran. Each claims the app's abort id itself, so Stop still
//! ends it.
//!
//! **Threads and exit.** A repair runs on a plain thread (the crates drive runtimes of their own) holding a registrant
//! until it returns. The store runs are helper children, the bridge verify watches the shutdown token and the native
//! validate is a tracked op, so exit ends each of them.
//!
//! **Stop.** The abort asks the owners of abort ids without an error for a miss. A Steam game then has its bridge run
//! cancelled and the download queue's own three-step Stop run; the other stores end their runs through their crates, and
//! GOG and Epic end a wine server with the game's launch settings read here. Only stamped, registered runs are
//! signalled. A Stop runs on a plain thread holding a registrant, and none starts once exit has begun.
//!
//! **The quit's stops (98.5-19).** Quitting GameLib with Yes stops each running game through [`stop_games`], which runs the
//! same [`kill_with`] body for every game, concurrently, under one bound of [`QUIT_STOP_BOUND`]. **A Steam game (98.5-32)**
//! is one GameLib launched through Steam and follows: it is stopped through the installed launch path's `stop_for_quit`
//! (its watch cancelled, its own processes asked to close, a survivor force-ended after a 2 s grace), never through the
//! Stop cascade, whose first half cancels depot installs. Steam itself is never signalled.

use super::*;

use std::path::PathBuf;
use std::time::Instant;

use gamelib_app::game::HostOs;
use gamelib_app::kill::{
    kill as kill_body, KillLevel, KillLine, KillPorts, KillRequest, KillSource,
};
use gamelib_app::repair::{
    repair as repair_body, Fill, LineSource, ProgressUpdate, RepairLevel, RepairLine, RepairPorts,
    RepairReport, RepairRequest, SteamWait, Text,
};
use gamelib_app::uninstall::{Runner, StatusUpdate};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_i18n::Catalog;
use gamelib_info::sysinfo::format::filesize;
use gamelib_log::{Level, Prefix};
use gamelib_steambridge::orchestrate::cancel::cancel_app;
use gamelib_steambridge::orchestrate::maintenance::run_verify;
use gamelib_steamlaunch::adoption::PlayDecision;
use serde_json::{json, Map, Value};

use crate::game_native::{is_native_with, parse_get_game_info, ProdReads, RunnerReads};
use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;
use crate::uninstall_native::is_plain_app_name;

/// The registrant one repair holds from before its thread starts until the body returns.
pub(crate) const REGISTRANT: &str = "app-repair";

/// What a repair answers when a context it needs is not installed yet.
const NOT_READY: &str = "repair:not-ready";

/// What a repair answers once exit has begun: no verify starts then.
const SHUTTING_DOWN: &str = "repair:shutting-down";

/// What a repair calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls and reaches
/// nothing outside its temporary directory. Every method runs on a plain thread of the repair's.
pub(crate) trait RepairShell: Send + Sync {
    /// Whether the online monitor says online.
    fn is_online(&self) -> bool;
    /// One fresh, bounded look at the connection: whether the computer is offline right now.
    fn looks_offline(&self) -> bool;
    /// The runner's library entry for the game, `None` for one it lacks.
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value>;
    /// The store's `<runner>_repair` op.
    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
    /// The orchestrator's bridge verify of the title.
    fn bridge_verify(&self, app_id: &str) -> Result<Value, String>;
    /// `steampoll_acf_read_update` of the game's native manifest.
    fn acf_read_update(&self, app_id: &str) -> Result<Value, String>;
    /// What Steam needs before it can verify the title, from the game's pending-adoption record.
    fn steam_wait(&self, app_id: &str) -> Option<SteamWait>;
    /// `steaminstall_validate`; it blocks until Steam's validation ends or the op is cancelled.
    fn validate(&self, args: &[Value]) -> Result<Value, String>;
    /// Whether a GameLib window is in front, false when it cannot be told.
    fn in_front(&self) -> bool;
    /// The text in the profile's language, with `fill` in it.
    fn translate(&self, text: &Text, fill: Fill) -> String;
    /// Shows an OS notification.
    fn notify(&self, title: &str, body: &str);
}

/// What a repair runs over.
pub(crate) struct RepairEnv {
    /// The user's home, where the bridge bottles are.
    pub(crate) user_home: PathBuf,
    /// The renderer push.
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// Every other call into the shell.
    pub(crate) shell: Arc<dyn RepairShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

/// `RepairPorts` for one game over one env.
struct ProdPorts<'a> {
    env: &'a RepairEnv,
    request: &'a RepairRequest,
}

impl RepairPorts for ProdPorts<'_> {
    fn is_online(&self) -> bool {
        self.env.shell.is_online()
    }

    fn looks_offline(&self) -> bool {
        self.env.shell.looks_offline()
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.env
            .emitter
            .emit("gameStatusUpdate", vec![json!(update)]);
    }

    fn send_progress(&self, update: &ProgressUpdate) {
        self.env.emitter.emit("progressUpdate", vec![json!(update)]);
    }

    fn in_front(&self) -> bool {
        self.env.shell.in_front()
    }

    fn title(&self) -> String {
        self.env
            .shell
            .library_entry(self.request.runner.as_str(), &self.request.app_name)
            .as_ref()
            .and_then(|entry| entry.get("title"))
            .and_then(Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(&self.request.app_name)
            .to_string()
    }

    fn notify(&self, title: &str, body: &Text, fill: Fill) {
        let body = self.env.shell.translate(body, fill);
        self.env.shell.notify(title, &body);
    }

    fn log(&self, line: &RepairLine) {
        let level = match line.level {
            RepairLevel::Error => gamelib_log::Level::Error,
            RepairLevel::Warning => gamelib_log::Level::Warning,
            RepairLevel::Info => gamelib_log::Level::Info,
        };
        let prefix = match (line.source, self.request.runner) {
            (LineSource::Store, Runner::Gog) => Prefix::Gog,
            (LineSource::Store, Runner::Legendary) => Prefix::Legendary,
            _ => Prefix::Backend,
        };
        gamelib_log::log(prefix, level, &line.message);
    }

    fn store_repair(&self) -> Result<Value, String> {
        let app_name = &self.request.app_name;
        let (op, args) = match self.request.runner {
            Runner::Gog => ("gog_repair", json!(app_name)),
            Runner::Legendary => ("legendary_repair", json!({ "appName": app_name })),
            Runner::Nile => ("nile_repair", json!(app_name)),
            // The body asks only those three.
            Runner::Sideload | Runner::Steam => return Err(NOT_READY.to_string()),
        };
        self.env.shell.run_store_op(op, &[args])
    }

    fn bridge_install(&self) -> bool {
        gamelib_steaminstall::bridge_facts::find_bridge_install_bottle(
            &self.env.user_home,
            &self.request.app_name,
        )
        .is_some()
    }

    fn bridge_verify(&self) -> Result<Value, String> {
        self.env.shell.bridge_verify(&self.request.app_name)
    }

    fn acf_listed(&self) -> bool {
        self.env
            .shell
            .acf_read_update(&self.request.app_name)
            .is_ok_and(|fields| !fields.is_null())
    }

    fn steam_wait(&self) -> Option<SteamWait> {
        self.env.shell.steam_wait(&self.request.app_name)
    }

    fn steam_validate(&self) -> Result<Value, String> {
        self.env
            .shell
            .validate(&[json!({ "appId": self.request.app_name })])
    }
}

/// One repair over `env`: the settings barrier, then the whole body on a plain thread holding a registrant until it
/// returns. `Ok` says how the verify ended; `Err` is a repair that was not started or did not finish.
pub(crate) async fn repair_with(
    env: RepairEnv,
    request: RepairRequest,
) -> Result<RepairReport, String> {
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("repair", move || {
        let _held = registrant;
        repair_body(
            &request,
            &ProdPorts {
                env: &env,
                request: &request,
            },
        )
    })
    .await
}

// ---------------------------------------------------------------------------------------------
// The renderer channel
// ---------------------------------------------------------------------------------------------

/// The path and code of an argument a channel refuses.
type Rejection = (&'static str, &'static str);

/// Decodes `[appName, runner]`, strictly: the app name is a plain name (1 to 4096 UTF-16 units,
/// [`is_plain_app_name`]) and the runner one of the five.
fn game_request(args: &[Value]) -> Result<(String, Runner), Rejection> {
    let (app_name, runner) = parse_get_game_info(args)?;
    if !is_plain_app_name(&app_name) {
        return Err(("0", "custom"));
    }
    Ok((
        app_name,
        Runner::parse(runner).ok_or(("1", "invalid_value"))?,
    ))
}

fn repair_channel_request(args: &[Value]) -> Result<RepairRequest, Rejection> {
    let (app_name, runner) = game_request(args)?;
    Ok(RepairRequest { app_name, runner })
}

async fn repair_channel<F>(
    args: &[Value],
    run: impl FnOnce(RepairRequest) -> F,
) -> Result<Value, String>
where
    F: std::future::Future<Output = Result<RepairReport, String>>,
{
    let request = repair_channel_request(args)
        .map_err(|(path, code)| invalid_args("repair", &[path], &[code]))?;
    let report = run(request).await?;
    Ok(json!(report))
}

/// `repair`: the renderer's Verify (98.3-08). It resolves once the whole body has run, with its [`RepairReport`]: a
/// failed verify resolves too, so the renderer reads how it ended from the answer, never from a rejection, and shows it.
/// The body also notifies while GameLib is not in front.
pub(crate) fn repair(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        repair_channel(&args, |request| async move {
            let engine = engine_dispatch::engine_ctx()
                .cloned()
                .ok_or_else(|| NOT_READY.to_string())?;
            let env = RepairEnv {
                user_home: engine.paths.user_home.clone(),
                emitter: Arc::clone(&engine.emitter),
                shell: Arc::new(ProdShell {
                    engine,
                    host: Arc::clone(&ctx.host),
                }),
                native: Some(ctx),
                shutdown: gamelib_core::shutdown::global().clone(),
            };
            repair_with(env, request).await
        })
        .await
    })
}

// ---------------------------------------------------------------------------------------------
// The production shell
// ---------------------------------------------------------------------------------------------

/// Play's adoption decision, as Verify reads it. An adopted game can be verified; a stopped Steam loads the install as
/// `steam://validate` starts it; an unreadable manifest is left to Steam.
fn steam_wait_of(decision: PlayDecision) -> Option<SteamWait> {
    match decision {
        PlayDecision::Restart => Some(SteamWait::Restart),
        PlayDecision::OpenSteam => Some(SteamWait::SignIn),
        PlayDecision::Launch | PlayDecision::ClearAndLaunch | PlayDecision::Unknown => None,
    }
}

/// `text` in `catalog`'s language, with `fill` in it. A size reads as the app's own sizes do.
fn rendered(catalog: &Catalog, text: &Text, fill: Fill) -> String {
    let mut params = Map::new();
    match fill {
        Fill::Count(count) => return catalog.t_count(text.key, text.default, count, &params),
        Fill::Size(bytes) => {
            params.insert("size".to_string(), json!(filesize(bytes as f64, true)));
        }
        Fill::Nothing => {}
    }
    catalog.t_unescaped(text.key, text.default, &params)
}

/// The shell's own bodies, called in process.
struct ProdShell {
    engine: Arc<EngineCtx>,
    host: Arc<dyn NativeHost>,
}

impl RepairShell for ProdShell {
    fn is_online(&self) -> bool {
        self.engine.is_online()
    }

    fn looks_offline(&self) -> bool {
        tauri::async_runtime::block_on(crate::connectivity_native::looks_offline_now("verify"))
    }

    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value> {
        tauri::async_runtime::block_on(ProdReads.library_entry(runner, app_name))
            .ok()
            .flatten()
    }

    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        match op {
            "gog_repair" => gog_dispatch::rpc_gog_op(op, args),
            "legendary_repair" => legendary_dispatch::rpc_legendary_op(op, args),
            "nile_repair" => nile_dispatch::rpc_nile_op(op, args),
            _ => Err(NOT_READY.to_string()),
        }
    }

    fn bridge_verify(&self, app_id: &str) -> Result<Value, String> {
        let ctx = crate::bridge_orchestrator::run_ctx().ok_or_else(|| NOT_READY.to_string())?;
        tauri::async_runtime::block_on(run_verify(&ctx, app_id))
    }

    fn acf_read_update(&self, app_id: &str) -> Result<Value, String> {
        let roots = crate::steamlaunch_dispatch::poll_roots_in_process(app_id)
            .ok_or_else(|| NOT_READY.to_string())?;
        steampoll_dispatch::rpc_steampoll_acf_read_update(&[
            json!({ "roots": roots, "appId": app_id, "source": "native" }),
        ])
    }

    fn steam_wait(&self, app_id: &str) -> Option<SteamWait> {
        steam_wait_of(crate::steamlaunch_dispatch::pending_decision_in_process(
            app_id,
        )?)
    }

    fn validate(&self, args: &[Value]) -> Result<Value, String> {
        crate::steaminstall_dispatch::rpc_steaminstall_validate(args)
    }

    fn in_front(&self) -> bool {
        app_shell_native::app_in_front(&self.host, gamelib_core::shutdown::global())
    }

    fn translate(&self, text: &Text, fill: Fill) -> String {
        rendered(&self.engine.i18n.current(), text, fill)
    }

    fn notify(&self, title: &str, body: &str) {
        // The `notify` send's own body: skipped in Steam Deck game mode, delivered off this thread.
        if app_shell_native::run_notify(&self.host, title.to_string(), body.to_string()).is_err() {
            shell_log("repair: the notification could not be shown");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Stop
// ---------------------------------------------------------------------------------------------

/// The registrant one Stop holds from before its thread starts until the body returns.
const KILL_REGISTRANT: &str = "app-kill";

/// What a Stop answers when a context it needs is not installed yet.
const KILL_NOT_READY: &str = "kill:not-ready";

/// What a Stop answers once exit has begun: the quit ends the tracked runs itself.
const KILL_SHUTTING_DOWN: &str = "kill:shutting-down";

/// What a Stop calls in the rest of the shell. Production is [`ProdKill`]; a test records the calls and signals nothing.
/// Every method runs on a plain thread of the Stop's and writes no line about its own failure.
pub(crate) trait KillShell: Send + Sync {
    /// The owners of abort ids: `Ok(false)` when nothing answered to `id`.
    fn abort(&self, id: &str) -> Result<bool, String>;
    /// Cancels the app's orchestrator run, if it has one.
    fn cancel_bridge_run(&self, app_id: &str);
    /// The download queue's Stop of a Steam game (`bridge_orchestrator::steam_stop`).
    fn steam_stop(&self, app_id: &str) -> Result<(), String>;
    /// A quit's stop of a Steam game GameLib launched (`gamelib_steamlaunch::stop::stop_for_quit` over the installed
    /// launch path): the outcome's fixed word. `Err(NOT_READY)` when the launch path is not installed, which the quit
    /// counts as skipped; any other `Err` is a failed stop. Answers `Err(NOT_READY)` unless a shell implements it.
    fn steam_quit_stop(&self, _app_id: &str) -> Result<&'static str, String> {
        Err(gamelib_steamlaunch::ports::NOT_READY.to_string())
    }
    /// Ends the runs tracked for `(runner, app_name)`.
    fn tracked_kill(&self, runner: &'static str, app_name: &str) -> Result<(), String>;
    /// `isNative` of the installed build.
    fn is_native(&self, runner: &'static str, app_name: &str) -> Result<bool, String>;
    /// GOG's or Epic's wine shutdown over the game's launch settings.
    fn shutdown_wine(&self, runner: Runner, app_name: &str) -> Result<(), String>;
    /// A store op (`nile_stop`, `nile_stop_game`, `sideload_stop`).
    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
    /// One line in `gamelib.log`.
    fn log(&self, prefix: Prefix, level: Level, message: &str);
}

/// What a Stop runs over.
pub(crate) struct KillEnv {
    /// Every call into the shell.
    pub(crate) shell: Arc<dyn KillShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

/// `KillPorts` for one game over one env.
struct ProdKillPorts<'a> {
    env: &'a KillEnv,
    request: &'a KillRequest,
}

impl ProdKillPorts<'_> {
    fn app(&self) -> &str {
        &self.request.app_name
    }
}

impl KillPorts for ProdKillPorts<'_> {
    fn abort(&self) -> bool {
        match self.env.shell.abort(self.app()) {
            Ok(found) => found,
            Err(word) => {
                self.env.shell.log(
                    Prefix::Backend,
                    Level::Warning,
                    &format!("Aborting {} failed: {word}", self.app()),
                );
                // A failed abort is its own line, not a miss.
                true
            }
        }
    }

    fn cancel_bridge_run(&self) {
        self.env.shell.cancel_bridge_run(self.app());
    }

    fn steam_stop(&self) -> Result<(), String> {
        self.env.shell.steam_stop(self.app())
    }

    fn tracked_kill(&self) -> Result<(), String> {
        self.env
            .shell
            .tracked_kill(self.request.runner.as_str(), self.app())
    }

    fn is_native(&self) -> bool {
        // A read that failed leaves wine alone: there is nothing to say which wine the game ran under.
        self.env
            .shell
            .is_native(self.request.runner.as_str(), self.app())
            .unwrap_or_else(|word| {
                self.env.shell.log(
                    Prefix::Backend,
                    Level::Warning,
                    &format!("Reading whether {} is native failed: {word}", self.app()),
                );
                true
            })
    }

    fn shutdown_wine(&self) -> Result<(), String> {
        self.env
            .shell
            .shutdown_wine(self.request.runner, self.app())
    }

    fn nile_stop(&self) -> Result<(), String> {
        self.env
            .shell
            .run_store_op("nile_stop", &[json!(self.app())])
            .map(drop)
    }

    fn nile_stop_game(&self) -> Result<(), String> {
        // `true`: stop wine too.
        self.env
            .shell
            .run_store_op("nile_stop_game", &[json!(self.app()), json!(true)])
            .map(drop)
    }

    fn sideload_stop(&self) -> Result<(), String> {
        self.env
            .shell
            .run_store_op("sideload_stop", &[json!(self.app())])
            .map(drop)
    }

    fn log(&self, line: &KillLine) {
        let level = match line.level {
            KillLevel::Info => Level::Info,
            KillLevel::Warning => Level::Warning,
        };
        let prefix = match (line.source, self.request.runner) {
            (KillSource::Store, Runner::Gog) => Prefix::Gog,
            (KillSource::Store, Runner::Legendary) => Prefix::Legendary,
            (KillSource::Store, Runner::Nile) => Prefix::Nile,
            (KillSource::Store, Runner::Sideload) => Prefix::Sideload,
            _ => Prefix::Backend,
        };
        self.env.shell.log(prefix, level, &line.message);
    }
}

/// One Stop over `env`: the settings barrier, then the whole body on a plain thread holding a registrant until it
/// returns. `Err` is a Stop that was not started, did not finish, or whose Steam Stop or settings read failed.
pub(crate) async fn kill_with(env: KillEnv, request: KillRequest) -> Result<(), String> {
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(KILL_REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(KILL_SHUTTING_DOWN.to_string());
    }
    on_plain_thread("kill", move || {
        let _held = registrant;
        kill_body(
            &request,
            &ProdKillPorts {
                env: &env,
                request: &request,
            },
        )
    })
    .await?
}

/// The op a quit's Steam stop is tracked under, so the exit reaches it.
const QUIT_STEAM_STOP_OP: &str = "quit-steam-stop";

/// A quit's stop of one Steam game over the installed launch path, on a plain thread of its own: the launch crate's
/// `stop_for_quit`, whose outcome is answered as its fixed word. `Err(NOT_READY)` before the launch path is installed.
async fn steam_quit_stop(app_id: String) -> Result<&'static str, String> {
    crate::steamlaunch_dispatch::run_in_process(
        QUIT_STEAM_STOP_OP,
        app_id,
        |ctx, installed, app_id| {
            gamelib_steamlaunch::stop::stop_for_quit(ctx, &installed.hosts.stop, app_id)
                .outcome
                .kind()
        },
    )
    .await
}

/// How long the quit waits, in total, for the per-game stops. A stop that overruns keeps running under its own `app-kill`
/// registrant, which is how the exit waits for it inside its budget.
pub(crate) const QUIT_STOP_BOUND: Duration = Duration::from_secs(4);

/// How a quit's per-game stops ended. Counts only: a title or a path never reaches a log through here.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct QuitStops {
    /// Stops that finished without an error.
    pub(crate) stopped: u32,
    /// Stops that finished with an error, or whose thread ended without an answer.
    pub(crate) failed: u32,
    /// Stops still running when the bound ended.
    pub(crate) overran: u32,
    /// Pairs not stopped here: another runner, a key that is no plain app name (a Steam app id that is no plain number),
    /// or a Steam game while the launch path is not installed.
    pub(crate) skipped: u32,
}

/// How one thread of a quit's stops ended.
enum Ended {
    /// The stop finished without an error.
    Stopped,
    /// The stop finished with an error. The store's fixed name only: the error text can hold a path, and this is logged.
    Failed(&'static str),
    /// Nothing here could stop it (the launch path is not installed yet).
    Skipped,
}

/// The line a pair that no step here stops leaves.
fn skipped_line(runner: &str) {
    shell_log(&format!(
        "quit: not stopping a {runner} game here (not a store this step stops, or a key that is not a plain name)"
    ));
}

/// What a Steam game's stop outcome means for the quit: a game that is already gone (no folder, no process) is no failure.
fn steam_quit_end(word: &'static str) -> Ended {
    match word {
        "stopped" | "no-process" | "no-folder" => Ended::Stopped,
        _ => Ended::Failed(Runner::Steam.as_str()),
    }
}

/// The per-game Stop of a quit over envs from `make_env`: one thread per `(runner, key)` runs [`kill_with`] to completion
/// (a Steam game, the launch path's `stop_for_quit`), and the answers are collected until `bound` has passed in total.
/// Nothing is spawned or signalled here: the Stop body does that through its own paths. An overrunner is left on its
/// thread, holding its `app-kill` registrant (a Steam stop, its launch-path registrant).
pub(crate) fn stop_games_with(
    make_env: impl Fn() -> KillEnv,
    games: &[(String, String)],
    bound: Duration,
) -> QuitStops {
    let deadline = Instant::now() + bound;
    let mut stops = QuitStops::default();
    let (sender, receiver) = std::sync::mpsc::channel::<Ended>();
    let mut started: u32 = 0;
    for (runner, key) in games {
        let env = make_env();
        let sender = sender.clone();
        let spawned = match Runner::parse(runner) {
            // A Steam game GameLib follows: a plain app id, stopped through the installed launch path.
            Some(Runner::Steam) if gamelib_steamlaunch::ops::valid_app_id(key) => {
                let app_id = key.clone();
                thread::Builder::new()
                    .name("quit-stop".to_string())
                    .spawn(move || {
                        let ended = match env.shell.steam_quit_stop(&app_id) {
                            Ok(word) => {
                                shell_log(&format!("quit: Steam game {app_id}: {word}"));
                                steam_quit_end(word)
                            }
                            Err(error) if error == gamelib_steamlaunch::ports::NOT_READY => {
                                Ended::Skipped
                            }
                            Err(_) => Ended::Failed(Runner::Steam.as_str()),
                        };
                        let _ = sender.send(ended);
                    })
            }
            Some(runner) if runner != Runner::Steam && is_plain_app_name(key) => {
                let request = KillRequest {
                    app_name: key.clone(),
                    runner,
                };
                thread::Builder::new()
                    .name("quit-stop".to_string())
                    .spawn(move || {
                        let answer = tauri::async_runtime::block_on(kill_with(env, request));
                        let _ = sender.send(match answer {
                            Ok(()) => Ended::Stopped,
                            Err(_) => Ended::Failed(runner.as_str()),
                        });
                    })
            }
            _ => {
                stops.skipped += 1;
                skipped_line(runner);
                continue;
            }
        };
        match spawned {
            Ok(_) => started += 1,
            Err(_) => stops.failed += 1,
        }
    }
    drop(sender);
    let mut answered: u32 = 0;
    while answered < started {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(remaining) {
            Ok(Ended::Stopped) => stops.stopped += 1,
            Ok(Ended::Failed(store)) => {
                stops.failed += 1;
                shell_log(&format!("quit: the stop of a {store} game failed"));
            }
            Ok(Ended::Skipped) => {
                stops.skipped += 1;
                shell_log(
                    "quit: a Steam game was not stopped here (the launch path is not installed)",
                );
            }
            // Every sender is gone without an answer: a thread that panicked past its guard.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                stops.failed += started - answered;
                answered = started;
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
        }
        answered += 1;
    }
    stops.overran = started - answered;
    if stops.overran > 0 {
        shell_log(&format!(
            "WARN: quit: {} stop(s) still running at the {} s bound; left to their own registrants",
            stops.overran,
            bound.as_secs_f32()
        ));
    }
    stops
}

/// The quit's stops in the app: `(runner, key)` pairs stopped as the renderer's Stop would, with no settings barrier (a quit
/// has nothing to wait for) and the process's shutdown. Answers how many stopped.
pub(crate) fn stop_games(games: &[(String, String)]) -> Result<u32, String> {
    let stops = stop_games_with(
        || KillEnv {
            shell: Arc::new(ProdKill),
            native: None,
            shutdown: gamelib_core::shutdown::global().clone(),
        },
        games,
        QUIT_STOP_BOUND,
    );
    Ok(stops.stopped)
}

async fn kill_channel<F>(
    args: &[Value],
    run: impl FnOnce(KillRequest) -> F,
) -> Result<Value, String>
where
    F: std::future::Future<Output = Result<(), String>>,
{
    let (app_name, runner) =
        game_request(args).map_err(|(path, code)| invalid_args("kill", &[path], &[code]))?;
    run(KillRequest { app_name, runner }).await?;
    Ok(Value::Null)
}

/// `kill`: the renderer's Stop (98.3-10). It resolves once the game's run has been ended.
pub(crate) fn kill(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        kill_channel(&args, |request| async move {
            let env = KillEnv {
                shell: Arc::new(ProdKill),
                native: Some(ctx),
                shutdown: gamelib_core::shutdown::global().clone(),
            };
            kill_with(env, request).await
        })
        .await
    })
}

/// The shell's own bodies, called in process. Each looks its context up at the call.
struct ProdKill;

/// The facts of this process a store's launch steps run under, as the store's launch hooks read them.
fn launch_facts() -> (Value, Value) {
    (
        launch_dispatch::runner_host(),
        launch_dispatch::prepare_host(),
    )
}

fn gog_shutdown(app_name: &str) -> Result<(), String> {
    use gamelib_gog::launch::{shutdown_game_wine, GamelibLaunchSteps, LaunchHosts};
    let ctx = gog_dispatch::gog_ctx()
        .cloned()
        .ok_or_else(|| KILL_NOT_READY.to_string())?;
    let (runner, prepare) = launch_facts();
    let hosts = LaunchHosts {
        runner: crate::launch_dispatch::decoded_host(runner),
        prepare: crate::launch_dispatch::decoded_host(prepare),
        tools: wine_dispatch::tools_host(),
    };
    let steps = GamelibLaunchSteps::new((*ctx).clone(), hosts);
    tauri::async_runtime::block_on(shutdown_game_wine(&ctx, &steps, app_name));
    Ok(())
}

fn legendary_shutdown(app_name: &str) -> Result<(), String> {
    use gamelib_legendary::launch::{shutdown_game_wine, GamelibLaunchSteps, LaunchHosts};
    let ctx = legendary_dispatch::legendary_ctx()
        .cloned()
        .ok_or_else(|| KILL_NOT_READY.to_string())?;
    let (runner, prepare) = launch_facts();
    let hosts = LaunchHosts {
        runner: crate::launch_dispatch::decoded_host(runner),
        prepare: crate::launch_dispatch::decoded_host(prepare),
        tools: wine_dispatch::tools_host(),
    };
    let steps = GamelibLaunchSteps::new((*ctx).clone(), hosts);
    tauri::async_runtime::block_on(shutdown_game_wine(&ctx, &steps, app_name));
    Ok(())
}

impl KillShell for ProdKill {
    fn abort(&self, id: &str) -> Result<bool, String> {
        app_shell_native::abort_owners(id)
    }

    fn cancel_bridge_run(&self, app_id: &str) {
        cancel_app(app_id);
    }

    fn steam_stop(&self, app_id: &str) -> Result<(), String> {
        tauri::async_runtime::block_on(crate::bridge_orchestrator::steam_stop(app_id.to_string()))
    }

    fn steam_quit_stop(&self, app_id: &str) -> Result<&'static str, String> {
        tauri::async_runtime::block_on(steam_quit_stop(app_id.to_string()))
    }

    fn tracked_kill(&self, runner: &'static str, app_name: &str) -> Result<(), String> {
        let ctx = launch_dispatch::launch_ctx().ok_or_else(|| KILL_NOT_READY.to_string())?;
        tauri::async_runtime::block_on(ctx.registry.kill_tracked(
            &ctx.engine.shutdown,
            Some(runner),
            Some(app_name),
        ));
        Ok(())
    }

    fn is_native(&self, runner: &'static str, app_name: &str) -> Result<bool, String> {
        tauri::async_runtime::block_on(is_native_with(
            &ProdReads,
            runner,
            app_name,
            HostOs::current(),
        ))
    }

    fn shutdown_wine(&self, runner: Runner, app_name: &str) -> Result<(), String> {
        match runner {
            Runner::Gog => gog_shutdown(app_name),
            Runner::Legendary => legendary_shutdown(app_name),
            // The body asks only those two.
            Runner::Nile | Runner::Sideload | Runner::Steam => Err(KILL_NOT_READY.to_string()),
        }
    }

    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        match op {
            "nile_stop" | "nile_stop_game" => nile_dispatch::rpc_nile_op(op, args),
            "sideload_stop" => sideload_dispatch::rpc_sideload_op(op, args),
            _ => Err(KILL_NOT_READY.to_string()),
        }
    }

    fn log(&self, prefix: Prefix, level: Level, message: &str) {
        gamelib_log::log(prefix, level, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_app::repair::{NO_SPACE_SIZE, OFFLINE, REPAIRED_COUNT, UNCONFIRMED};
    use gamelib_testutil::FakeHome;
    use std::fs;
    use std::sync::Mutex;

    const APP: &str = "730";

    /// Keeps every renderer push.
    #[derive(Default)]
    struct Pushes(Mutex<Vec<(String, Value)>>);

    impl FrontendEmitter for Pushes {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0
                .lock()
                .unwrap()
                .push((channel.to_string(), args[0].clone()));
        }
    }

    /// The shipped English catalogue.
    fn english() -> Catalog {
        let locales = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public/locales");
        Catalog::load(&locales, "en")
    }

    /// Records every call and answers as scripted.
    #[derive(Default)]
    struct Recording {
        offline: bool,
        /// What the look at the connection after a failure finds.
        down: bool,
        /// Whether a GameLib window is in front.
        front: bool,
        /// What the store helper prints.
        stderr: &'static str,
        manifest: bool,
        wait: Option<SteamWait>,
        calls: Mutex<Vec<(&'static str, Value)>>,
    }

    impl Recording {
        fn record(&self, call: &'static str, args: Value) {
            self.calls.lock().unwrap().push((call, args));
        }
    }

    impl RepairShell for Recording {
        fn is_online(&self) -> bool {
            !self.offline
        }

        fn looks_offline(&self) -> bool {
            self.down
        }

        fn library_entry(&self, _runner: &'static str, _app_name: &str) -> Option<Value> {
            Some(json!({ "title": "Fixture" }))
        }

        fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            self.record("store", json!([op, args]));
            Ok(json!({ "stdout": "", "stderr": self.stderr }))
        }

        fn bridge_verify(&self, app_id: &str) -> Result<Value, String> {
            self.record("bridge", json!(app_id));
            Ok(json!({ "stdout": "", "stderr": "", "repaired": true }))
        }

        fn acf_read_update(&self, app_id: &str) -> Result<Value, String> {
            self.record("acf", json!(app_id));
            Ok(if self.manifest {
                json!({ "buildid": "1" })
            } else {
                Value::Null
            })
        }

        fn steam_wait(&self, _app_id: &str) -> Option<SteamWait> {
            self.wait
        }

        fn validate(&self, args: &[Value]) -> Result<Value, String> {
            self.record("validate", json!(args));
            Ok(json!({ "stdout": "", "stderr": "" }))
        }

        fn in_front(&self) -> bool {
            self.front
        }

        fn translate(&self, text: &Text, fill: Fill) -> String {
            rendered(&english(), text, fill)
        }

        fn notify(&self, title: &str, body: &str) {
            self.record("notify", json!([title, body]));
        }
    }

    struct Rig {
        home: FakeHome,
        shell: Arc<Recording>,
        pushes: Arc<Pushes>,
        shutdown: Shutdown,
    }

    fn rig(shell: Recording) -> Rig {
        Rig {
            home: FakeHome::new("game-control"),
            shell: Arc::new(shell),
            pushes: Arc::default(),
            shutdown: Shutdown::new(),
        }
    }

    impl Rig {
        fn env(&self) -> RepairEnv {
            RepairEnv {
                user_home: self.home.root().to_path_buf(),
                emitter: Arc::clone(&self.pushes) as Arc<dyn FrontendEmitter>,
                shell: Arc::clone(&self.shell) as Arc<dyn RepairShell>,
                native: None,
                shutdown: self.shutdown.clone(),
            }
        }

        fn run(&self, app_name: &str, runner: Runner) {
            let request = RepairRequest {
                app_name: app_name.to_string(),
                runner,
            };
            tauri::async_runtime::block_on(repair_with(self.env(), request)).unwrap();
        }

        /// The app's own bridge bottle, holding its manifest.
        fn seed_bridge_install(&self) {
            let bottle = self.home.root().join(format!(
                "Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-{APP}"
            ));
            let steamapps = bottle.join("drive_c/Program Files (x86)/Steam/steamapps");
            fs::create_dir_all(&steamapps).unwrap();
            fs::write(bottle.join("cxbottle.conf"), "[Bottle]\n").unwrap();
            fs::write(steamapps.join(format!("appmanifest_{APP}.acf")), "").unwrap();
        }

        fn calls(&self) -> Vec<(&'static str, Value)> {
            self.shell.calls.lock().unwrap().clone()
        }

        fn statuses(&self) -> Vec<String> {
            self.pushes
                .0
                .lock()
                .unwrap()
                .iter()
                .map(|(channel, payload)| {
                    format!("{channel}:{}", payload["status"].as_str().unwrap())
                })
                .collect()
        }
    }

    const FRAMES: [&str; 3] = [
        "gameStatusUpdate:repairing",
        "progressUpdate:repairing",
        "gameStatusUpdate:done",
    ];

    #[test]
    fn game_control_native_a_bridge_install_runs_the_bridge_verify_alone() {
        let rig = rig(Recording {
            manifest: true,
            ..Recording::default()
        });
        rig.seed_bridge_install();
        rig.run(APP, Runner::Steam);
        assert_eq!(
            rig.calls(),
            [
                ("bridge", json!(APP)),
                ("notify", json!(["Fixture", "Repaired damaged files"])),
            ]
        );
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_a_native_manifest_runs_validate() {
        let rig = rig(Recording {
            manifest: true,
            ..Recording::default()
        });
        rig.run(APP, Runner::Steam);
        assert_eq!(
            rig.calls(),
            [
                ("acf", json!(APP)),
                ("validate", json!([{ "appId": APP }])),
                ("notify", json!(["Fixture", "Finished Repairing"])),
            ]
        );
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_an_install_steam_has_not_loaded_is_not_validated() {
        assert_eq!(
            steam_wait_of(PlayDecision::Restart),
            Some(SteamWait::Restart)
        );
        assert_eq!(
            steam_wait_of(PlayDecision::OpenSteam),
            Some(SteamWait::SignIn)
        );
        for decision in [
            PlayDecision::Launch,
            PlayDecision::ClearAndLaunch,
            PlayDecision::Unknown,
        ] {
            assert_eq!(steam_wait_of(decision), None, "{decision:?}");
        }
        let rig = rig(Recording {
            manifest: true,
            wait: Some(SteamWait::Restart),
            ..Recording::default()
        });
        rig.run(APP, Runner::Steam);
        let text = gamelib_app::repair::NEEDS_STEAM_RESTART.default;
        assert_eq!(
            rig.calls(),
            [("acf", json!(APP)), ("notify", json!(["Fixture", text])),]
        );
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_neither_install_verifies_nothing() {
        let rig = rig(Recording::default());
        rig.run(APP, Runner::Steam);
        assert_eq!(
            rig.calls(),
            [
                ("acf", json!(APP)),
                (
                    "notify",
                    json!(["Fixture", "Verify failed. Details are in the log."])
                ),
            ]
        );
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_each_store_runs_its_own_op_with_its_own_args() {
        for (runner, op, args) in [
            (Runner::Gog, "gog_repair", json!([APP])),
            (
                Runner::Legendary,
                "legendary_repair",
                json!([{ "appName": APP }]),
            ),
            (Runner::Nile, "nile_repair", json!([APP])),
        ] {
            let rig = rig(Recording::default());
            rig.run(APP, runner);
            assert_eq!(rig.calls()[0], ("store", json!([op, args])), "{op}");
        }
        let rig = rig(Recording::default());
        rig.run(APP, Runner::Sideload);
        assert_eq!(
            rig.calls(),
            [("notify", json!(["Fixture", UNCONFIRMED.default]))]
        );
    }

    #[test]
    fn game_control_native_an_offline_repair_reaches_nothing() {
        let rig = rig(Recording {
            offline: true,
            ..Recording::default()
        });
        rig.run(APP, Runner::Gog);
        // It reaches no store and sends no status, and is still announced.
        assert_eq!(
            rig.calls(),
            [("notify", json!(["Fixture", OFFLINE.default]))]
        );
        assert!(rig.statuses().is_empty());
    }

    #[test]
    fn game_control_native_nothing_is_notified_while_gamelib_is_in_front() {
        let rig = rig(Recording {
            front: true,
            ..Recording::default()
        });
        rig.run(APP, Runner::Sideload);
        assert!(rig.calls().is_empty());
        assert_eq!(rig.statuses(), FRAMES);
    }

    #[test]
    fn game_control_native_a_known_count_is_said_in_the_counted_text() {
        let rig = rig(Recording {
            stderr: "[V2] INFO: Found 2 broken files",
            ..Recording::default()
        });
        rig.run(APP, Runner::Gog);
        assert_eq!(
            rig.calls()[1],
            ("notify", json!(["Fixture", "Repaired 2 damaged files"]))
        );
        assert_eq!(
            rendered(&english(), &REPAIRED_COUNT, Fill::Count(1)),
            "Repaired 1 damaged file"
        );
    }

    #[test]
    fn game_control_native_the_needed_space_is_said_as_a_size() {
        assert_eq!(
            rendered(&english(), &NO_SPACE_SIZE, Fill::Size(3_543_348_019)),
            "There isn't enough free disk space to verify this game. The store needs 3.3 GiB free, the size of the whole game."
        );
    }

    #[test]
    fn game_control_native_the_channel_answers_how_the_verify_ended() {
        let rig = rig(Recording::default());
        rig.seed_bridge_install();
        let answered = tauri::async_runtime::block_on(repair_channel(
            &[json!(APP), json!("steam")],
            |request| repair_with(rig.env(), request),
        ));
        assert_eq!(answered, Ok(json!({ "outcome": "repaired" })));

        let refused = tauri::async_runtime::block_on(repair_channel(
            &[json!(APP), json!("epic")],
            |request| repair_with(rig.env(), request),
        ));
        assert_eq!(
            refused,
            Err(invalid_args("repair", &["1"], &["invalid_value"]))
        );
    }

    #[test]
    fn game_control_native_a_failure_with_the_connection_down_answers_offline() {
        for (down, outcome) in [(true, "offline"), (false, "failed")] {
            // Neither a bridge install nor a manifest: the verify fails.
            let rig = rig(Recording {
                down,
                ..Recording::default()
            });
            let answered = tauri::async_runtime::block_on(repair_channel(
                &[json!(APP), json!("steam")],
                |request| repair_with(rig.env(), request),
            ));
            assert_eq!(answered, Ok(json!({ "outcome": outcome })), "{down}");
            assert_eq!(rig.statuses(), FRAMES, "{down}");
        }
    }

    #[test]
    fn game_control_native_no_repair_starts_once_exit_has_begun() {
        let rig = rig(Recording::default());
        // A drain cancels the token, as the exit's does.
        rig.shutdown.drain(std::time::Duration::ZERO);
        let request = RepairRequest {
            app_name: APP.to_string(),
            runner: Runner::Gog,
        };
        assert_eq!(
            tauri::async_runtime::block_on(repair_with(rig.env(), request)),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(rig.calls().is_empty());
    }

    #[test]
    fn game_control_native_the_channel_decodes_an_app_name_and_a_runner_strictly() {
        for bad in [
            vec![],
            vec![json!(APP)],
            vec![json!(""), json!("gog")],
            vec![json!("a/b"), json!("gog")],
            vec![json!(".."), json!("gog")],
            vec![json!(APP), json!("epic")],
            vec![json!(APP), json!(1)],
            vec![json!(1), json!("gog")],
            vec![json!(APP), json!("gog"), json!("more")],
        ] {
            assert!(repair_channel_request(&bad).is_err(), "{bad:?}");
        }
        let request = repair_channel_request(&[json!(APP), json!("sideload")]).unwrap();
        assert_eq!(
            (request.app_name.as_str(), request.runner),
            (APP, Runner::Sideload)
        );
    }

    /// Records a Stop's calls and lines and answers as scripted.
    #[derive(Default)]
    struct StopRecording {
        abort: Option<Result<bool, String>>,
        native: bool,
        fails: bool,
        calls: Mutex<Vec<(&'static str, Value)>>,
        lines: Mutex<Vec<(&'static str, &'static str, String)>>,
    }

    impl StopRecording {
        fn record(&self, call: &'static str, args: Value) -> Result<(), String> {
            self.calls.lock().unwrap().push((call, args));
            if self.fails {
                Err("fake".to_string())
            } else {
                Ok(())
            }
        }
    }

    impl KillShell for StopRecording {
        fn abort(&self, id: &str) -> Result<bool, String> {
            let _ = self.record("abort", json!(id));
            self.abort.clone().unwrap_or(Ok(false))
        }

        fn cancel_bridge_run(&self, app_id: &str) {
            let _ = self.record("cancel-bridge-run", json!(app_id));
        }

        fn steam_stop(&self, app_id: &str) -> Result<(), String> {
            self.record("steam-stop", json!(app_id))
        }

        fn tracked_kill(&self, runner: &'static str, app_name: &str) -> Result<(), String> {
            self.record("tracked-kill", json!([runner, app_name]))
        }

        fn is_native(&self, runner: &'static str, app_name: &str) -> Result<bool, String> {
            self.record("is-native", json!([runner, app_name]))
                .map(|()| self.native)
        }

        fn shutdown_wine(&self, runner: Runner, app_name: &str) -> Result<(), String> {
            self.record("shutdown-wine", json!([runner.as_str(), app_name]))
        }

        fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            self.record("store", json!([op, args]))
                .map(|()| Value::Null)
        }

        fn log(&self, prefix: Prefix, level: Level, message: &str) {
            let prefix = match prefix {
                Prefix::Backend => "Backend",
                Prefix::Gog => "Gog",
                Prefix::Legendary => "Legendary",
                Prefix::Nile => "Nile",
                Prefix::Sideload => "Sideload",
                _ => "other",
            };
            let level = match level {
                Level::Info => "info",
                Level::Warning => "warning",
                _ => "other",
            };
            self.lines
                .lock()
                .unwrap()
                .push((prefix, level, message.to_string()));
        }
    }

    type Stopped = (
        Result<Value, String>,
        Vec<(&'static str, Value)>,
        Vec<(&'static str, &'static str, String)>,
    );

    /// One `kill` call through the channel's decode and the body, over `shell`.
    fn stop(shell: StopRecording, args: &[Value]) -> Stopped {
        let shell = Arc::new(shell);
        let shutdown = Shutdown::new();
        let answer = tauri::async_runtime::block_on(kill_channel(args, |request| {
            kill_with(
                KillEnv {
                    shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                    native: None,
                    shutdown: shutdown.clone(),
                },
                request,
            )
        }));
        assert!(
            shutdown.drain(std::time::Duration::from_secs(2)).is_empty(),
            "the registrant was released"
        );
        let calls = shell.calls.lock().unwrap().clone();
        let lines = shell.lines.lock().unwrap().clone();
        (answer, calls, lines)
    }

    fn miss(app: &str) -> (&'static str, &'static str, String) {
        (
            "Backend",
            "info",
            format!("No abort controller for {app} - nothing to abort"),
        )
    }

    #[test]
    fn game_control_native_a_steam_stop_cancels_the_bridge_run_then_runs_the_steps() {
        let (answer, calls, lines) = stop(StopRecording::default(), &[json!(APP), json!("steam")]);
        assert_eq!(answer, Ok(Value::Null));
        assert_eq!(
            calls,
            [
                ("abort", json!(APP)),
                ("cancel-bridge-run", json!(APP)),
                ("steam-stop", json!(APP)),
            ]
        );
        assert_eq!(lines, [miss(APP)]);
    }

    #[test]
    fn game_control_native_a_steam_stop_that_could_not_run_rejects() {
        let shell = StopRecording {
            fails: true,
            abort: Some(Ok(true)),
            ..StopRecording::default()
        };
        let (answer, _, lines) = stop(shell, &[json!(APP), json!("steam")]);
        assert_eq!(answer, Err("fake".to_string()));
        assert!(lines.is_empty(), "{lines:?}");
    }

    #[test]
    fn game_control_native_a_gog_or_epic_stop_ends_wine_only_for_a_game_that_is_not_native() {
        for runner in ["gog", "legendary"] {
            let (answer, calls, lines) =
                stop(StopRecording::default(), &[json!(APP), json!(runner)]);
            assert_eq!(answer, Ok(Value::Null));
            assert_eq!(
                calls,
                [
                    ("abort", json!(APP)),
                    ("tracked-kill", json!([runner, APP])),
                    ("is-native", json!([runner, APP])),
                    ("shutdown-wine", json!([runner, APP])),
                ],
                "{runner}"
            );
            assert_eq!(lines, [miss(APP)]);

            let native = StopRecording {
                native: true,
                ..StopRecording::default()
            };
            let (_, calls, _) = stop(native, &[json!(APP), json!(runner)]);
            assert_eq!(calls.last().unwrap().0, "is-native", "{runner}");
        }
    }

    #[test]
    fn game_control_native_amazon_and_sideload_stop_through_their_ops() {
        let (_, calls, _) = stop(StopRecording::default(), &[json!(APP), json!("nile")]);
        assert_eq!(
            calls,
            [
                ("abort", json!(APP)),
                ("store", json!(["nile_stop", [APP]])),
                ("store", json!(["nile_stop_game", [APP, true]])),
            ]
        );
        let (_, calls, _) = stop(StopRecording::default(), &[json!(APP), json!("sideload")]);
        assert_eq!(
            calls,
            [
                ("abort", json!(APP)),
                ("store", json!(["sideload_stop", [APP]])),
            ]
        );
    }

    #[test]
    fn game_control_native_a_store_step_that_fails_is_a_warning_and_stopping_goes_on() {
        let failed = "Ending the tracked run failed; stopping goes on: fake";
        for (runner, prefix, warnings, last) in [
            ("nile", "Nile", 2, "store"),
            ("sideload", "Sideload", 1, "store"),
        ] {
            let shell = StopRecording {
                fails: true,
                abort: Some(Ok(true)),
                ..StopRecording::default()
            };
            let (answer, calls, lines) = stop(shell, &[json!(APP), json!(runner)]);
            assert_eq!(answer, Ok(Value::Null), "{runner}");
            assert_eq!(calls.last().unwrap().0, last, "{runner}");
            assert_eq!(
                lines,
                vec![(prefix, "warning", failed.to_string()); warnings],
                "{runner}"
            );
        }
    }

    #[test]
    fn game_control_native_a_failed_abort_is_a_warning_and_not_a_miss() {
        let shell = StopRecording {
            abort: Some(Err("fake".to_string())),
            ..StopRecording::default()
        };
        let (answer, calls, lines) = stop(shell, &[json!(APP), json!("sideload")]);
        assert_eq!(answer, Ok(Value::Null));
        assert_eq!(calls.len(), 2);
        assert_eq!(
            lines,
            [("Backend", "warning", format!("Aborting {APP} failed: fake"))]
        );
    }

    #[test]
    fn game_control_native_a_stop_that_cannot_be_decoded_reaches_nothing() {
        for bad in [
            vec![],
            vec![json!(APP)],
            vec![json!("a/b"), json!("gog")],
            vec![json!(APP), json!("epic")],
        ] {
            let (answer, calls, _) = stop(StopRecording::default(), &bad);
            assert!(answer.is_err(), "{bad:?}");
            assert!(calls.is_empty(), "{bad:?}");
        }
    }

    #[test]
    fn game_control_native_no_stop_starts_once_exit_has_begun() {
        let shell = Arc::new(StopRecording::default());
        let shutdown = Shutdown::new();
        shutdown.drain(std::time::Duration::ZERO);
        let request = KillRequest {
            app_name: APP.to_string(),
            runner: Runner::Steam,
        };
        let env = KillEnv {
            shell: Arc::clone(&shell) as Arc<dyn KillShell>,
            native: None,
            shutdown,
        };
        assert_eq!(
            tauri::async_runtime::block_on(kill_with(env, request)),
            Err(KILL_SHUTTING_DOWN.to_string())
        );
        assert!(shell.calls.lock().unwrap().is_empty());
    }

    /// A shell whose store op waits at a gate chosen per key: `Barrier` needs two arrivals (so the stops must run
    /// together), `Held` waits until the test releases it.
    struct GateShell {
        barrier: Option<std::sync::Barrier>,
        held_key: Option<&'static str>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
        ran: Mutex<Vec<String>>,
        /// The Steam app ids a quit's stop reached, in the order they arrived.
        steam: Mutex<Vec<String>>,
        /// What a quit's Steam stop answers.
        steam_answer: Mutex<Result<&'static str, String>>,
    }

    impl KillShell for GateShell {
        fn steam_quit_stop(&self, app_id: &str) -> Result<&'static str, String> {
            if self.held_key == Some(app_id) {
                // Released by the test, or by its sender dropping.
                let _ = self
                    .release
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(20));
            }
            self.steam.lock().unwrap().push(app_id.to_string());
            self.steam_answer.lock().unwrap().clone()
        }

        fn abort(&self, _id: &str) -> Result<bool, String> {
            Ok(true)
        }
        fn cancel_bridge_run(&self, _app_id: &str) {}
        fn steam_stop(&self, _app_id: &str) -> Result<(), String> {
            Ok(())
        }
        fn tracked_kill(&self, _runner: &'static str, _app_name: &str) -> Result<(), String> {
            Ok(())
        }
        fn is_native(&self, _runner: &'static str, _app_name: &str) -> Result<bool, String> {
            Ok(true)
        }
        fn shutdown_wine(&self, _runner: Runner, _app_name: &str) -> Result<(), String> {
            Ok(())
        }
        fn run_store_op(&self, _op: &'static str, args: &[Value]) -> Result<Value, String> {
            let key = args[0].as_str().unwrap_or_default().to_string();
            if let Some(barrier) = &self.barrier {
                barrier.wait();
            }
            if self.held_key == Some(key.as_str()) {
                // Released by the test, or by its sender dropping.
                let _ = self
                    .release
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(20));
            }
            self.ran.lock().unwrap().push(key);
            Ok(Value::Null)
        }
        fn log(&self, _prefix: Prefix, _level: Level, _message: &str) {}
    }

    fn gate_shell(
        barrier: Option<usize>,
        held_key: Option<&'static str>,
    ) -> (Arc<GateShell>, std::sync::mpsc::Sender<()>) {
        let (release, wait) = std::sync::mpsc::channel();
        (
            Arc::new(GateShell {
                barrier: barrier.map(std::sync::Barrier::new),
                held_key,
                release: Mutex::new(wait),
                ran: Mutex::new(Vec::new()),
                steam: Mutex::new(Vec::new()),
                steam_answer: Mutex::new(Ok("stopped")),
            }),
            release,
        )
    }

    fn pair(runner: &str, key: &str) -> (String, String) {
        (runner.to_string(), key.to_string())
    }

    #[test]
    fn game_control_native_the_quit_stops_every_game_together_and_counts_them() {
        // Each sideload stop waits for the other: one after the other would never finish inside the bound.
        let (shell, _release) = gate_shell(Some(2), None);
        let started = Instant::now();
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: Shutdown::new(),
            },
            &[pair("sideload", "a"), pair("sideload", "b")],
            Duration::from_secs(10),
        );
        assert_eq!(
            stops,
            QuitStops {
                stopped: 2,
                ..QuitStops::default()
            }
        );
        assert!(started.elapsed() < Duration::from_secs(9));
        let mut ran = shell.ran.lock().unwrap().clone();
        ran.sort();
        assert_eq!(ran, ["a", "b"]);
    }

    #[test]
    fn game_control_native_a_stop_that_never_ends_is_an_overrun_inside_the_bound() {
        let (shell, release) = gate_shell(None, Some("held"));
        let shutdown = Shutdown::new();
        let started = Instant::now();
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: shutdown.clone(),
            },
            &[pair("sideload", "held"), pair("sideload", "free")],
            Duration::from_millis(400),
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "returned in the bound"
        );
        assert_eq!(
            stops,
            QuitStops {
                stopped: 1,
                overran: 1,
                ..QuitStops::default()
            }
        );
        // The overrunner still holds its registrant, which is how the exit waits for it.
        assert_eq!(shutdown.drain(Duration::from_millis(50)), ["app-kill"]);
        release.send(()).unwrap();
    }

    #[test]
    fn game_control_native_an_unknown_runner_or_a_bad_key_is_skipped_and_the_rest_stop() {
        let (shell, _release) = gate_shell(None, None);
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: Shutdown::new(),
            },
            &[
                pair("epic", "x"),
                pair("steam", "7/30"),
                pair("steam", "demo"),
                pair("sideload", "a/b"),
                pair("sideload", "ok"),
            ],
            Duration::from_secs(5),
        );
        assert_eq!(
            stops,
            QuitStops {
                stopped: 1,
                skipped: 4,
                ..QuitStops::default()
            }
        );
        assert_eq!(*shell.ran.lock().unwrap(), ["ok"]);
        assert!(
            shell.steam.lock().unwrap().is_empty(),
            "no id that is not a plain number reaches the launch path"
        );
    }

    #[test]
    fn game_control_native_the_quit_stops_a_followed_steam_game_beside_the_others() {
        let (shell, _release) = gate_shell(None, None);
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: Shutdown::new(),
            },
            &[pair("sideload", "a"), pair("steam", "22000")],
            Duration::from_secs(5),
        );
        assert_eq!(
            stops,
            QuitStops {
                stopped: 2,
                ..QuitStops::default()
            }
        );
        assert_eq!(*shell.ran.lock().unwrap(), ["a"]);
        assert_eq!(*shell.steam.lock().unwrap(), ["22000"]);
    }

    #[test]
    fn game_control_native_a_steam_game_already_gone_is_no_failure_and_a_refused_one_is_counted() {
        for (word, stopped, failed) in [
            ("stopped", 1, 0),
            ("no-process", 1, 0),
            ("no-folder", 1, 0),
            ("not-permitted", 0, 1),
            ("failed", 0, 1),
        ] {
            let (shell, _release) = gate_shell(None, None);
            *shell.steam_answer.lock().unwrap() = Ok(word);
            let stops = stop_games_with(
                || KillEnv {
                    shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                    native: None,
                    shutdown: Shutdown::new(),
                },
                &[pair("steam", "22000")],
                Duration::from_secs(5),
            );
            assert_eq!(
                stops,
                QuitStops {
                    stopped,
                    failed,
                    ..QuitStops::default()
                },
                "{word}"
            );
        }
    }

    #[test]
    fn game_control_native_a_steam_stop_that_errs_or_has_no_launch_path_does_not_strand_the_rest() {
        let (shell, _release) = gate_shell(None, None);
        *shell.steam_answer.lock().unwrap() = Err("quit-steam-stop:shutting-down".to_string());
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: Shutdown::new(),
            },
            &[pair("steam", "22000"), pair("sideload", "a")],
            Duration::from_secs(5),
        );
        assert_eq!(
            stops,
            QuitStops {
                stopped: 1,
                failed: 1,
                ..QuitStops::default()
            }
        );
        // The launch path is not installed yet: skipped, as any pair no step here stops.
        let (shell, _release) = gate_shell(None, None);
        *shell.steam_answer.lock().unwrap() =
            Err(gamelib_steamlaunch::ports::NOT_READY.to_string());
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: Shutdown::new(),
            },
            &[pair("steam", "22000")],
            Duration::from_secs(5),
        );
        assert_eq!(
            stops,
            QuitStops {
                skipped: 1,
                ..QuitStops::default()
            }
        );
    }

    #[test]
    fn game_control_native_a_steam_stop_that_never_answers_is_an_overrun_inside_the_bound() {
        // The launch crate's own grace fits the bound with room for the scan and the force step.
        assert!(gamelib_steamlaunch::stop::QUIT_GRACE < QUIT_STOP_BOUND);
        // A game that never ends is an overrun at the bound, so the quit goes on to the exit; the others stop.
        let (shell, release) = gate_shell(None, Some("22000"));
        let started = Instant::now();
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: Shutdown::new(),
            },
            &[pair("steam", "22000"), pair("sideload", "free")],
            Duration::from_millis(400),
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "returned in the bound"
        );
        assert_eq!(
            stops,
            QuitStops {
                stopped: 1,
                overran: 1,
                ..QuitStops::default()
            }
        );
        release.send(()).unwrap();
    }

    #[test]
    fn game_control_native_a_failed_stop_is_counted_and_does_not_strand_the_others() {
        let shell = Arc::new(StopRecording {
            fails: true,
            ..StopRecording::default()
        });
        let stops = stop_games_with(
            || KillEnv {
                shell: Arc::clone(&shell) as Arc<dyn KillShell>,
                native: None,
                shutdown: Shutdown::new(),
            },
            &[pair("nile", "a"), pair("sideload", "b")],
            Duration::from_secs(5),
        );
        // A store step that fails is a warning inside the Stop body and the stop still ends.
        assert_eq!(stops.stopped + stops.failed, 2, "{stops:?}");
        assert_eq!(stops.overran, 0);
    }

    #[test]
    fn game_control_native_the_quit_stop_helper_spawns_and_signals_nothing_itself() {
        let source = include_str!("game_control_native.rs");
        let (production, _) = source.split_once("#[cfg(test)]").unwrap();
        // Built from halves so this text does not match the acceptance grep itself.
        let spawn = ["Command", "::new"].concat();
        let signal = ["libc", "::kill"].concat();
        for line in production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
        {
            assert!(!line.contains(&spawn), "{line}");
            assert!(!line.contains(&signal), "{line}");
        }
    }
}
