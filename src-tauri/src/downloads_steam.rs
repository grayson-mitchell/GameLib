//! The download manager's Steam runner (Phase 93, STO-04, D-12, D-17; Phase 98.3).
//!
//! A native Steam install is `gamelib_steamlaunch::install_route::install` called in process and an update is
//! `update_route::update`, over the same installed context and op registry the `steamlaunch_*` ops use. What a route
//! answers for the bridge runs in process too, through the orchestrator ([`BridgeRuns`]). Nothing here talks to the
//! sidecar.
//!
//! **Bridge runs.** There are four ([`Mode`]): the router mode, for an app with a demoted native copy (the route, then the
//! demoted copy's removal for an answer that installs, then what it answered); the bridge install the route answered; the bridge update; and the
//! settle of a finished install that flags a demoted copy. Each holds the title's orchestrator run
//! (`orchestrate::cancel`) from before its first step, so the queue's cancel and the abort registry reach it. A
//! cancelled run that is not done is an abort, and the Stop that is owed ([`owes_stop`]) runs once, before the queue
//! learns how the run ended.
//!
//! **Cancel.** The install crate registers its run some time after the route began, so a cancel is signalled at once and
//! then repeatedly until the route has answered (`cancel_until_settled`). A cancelled run that did not finish is an abort,
//! whatever it answered: a signal that lands during the depot plan build must not be recorded as a failure.
//!
//! **Exit.** A bridge run stops being waited for on the shutdown token; its own task and ops hold their registrants.

use std::collections::HashSet;
use std::future::Future;
use std::sync::{Arc, Mutex};

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element::{self, DmStatus};
use gamelib_downloads::ports::{BoxFuture, CancellationToken, RunError, RunOutcome};
use gamelib_steambridge::orchestrate::cancel::{self as runs_cancel, Run};
use gamelib_steambridge::orchestrate::install::RunArgs;
use gamelib_steambridge::orchestrate::maintenance::UpdateRunArgs;
use gamelib_steamlaunch::install_route::{self, InstallAnswer};
use gamelib_steamlaunch::update_route::{self, UpdateAnswer};
use gamelib_steamlaunch::{ops, route};
use gamelib_store::json::Json;
use serde_json::{json, Map, Value};

use crate::downloads_runners::{cancel_until_settled, params_of, picked, AppRun, AppRuns};
use crate::steamlaunch_dispatch::run_in_process;

/// The shutdown registrant a Stop holds while it works.
const STOP_REGISTRANT: &str = "downloads-steam-stop";

/// What of a queued Steam run goes to the bridge orchestrator. Production is
/// [`crate::bridge_orchestrator::QueueRuns`]; a test records.
pub(crate) trait BridgeRuns: Send + Sync + 'static {
    /// Whether another operation holds `app`, so that a queued run of it now would be refused.
    fn busy(&self, app: &str) -> bool;

    /// `removeDemotedNativeOrphan`: behind its three gates the native copy is removed. A failure is only logged.
    fn remove_orphan(&self, app: String) -> BoxFuture<()>;

    /// The bridge install of `run`'s title, to its `InstallResult`. `Err` is a run that could not answer.
    fn install(&self, run: Arc<Run>, args: RunArgs) -> BoxFuture<Result<Value, String>>;

    /// The update of `run`'s bridge copy, to its `InstallResult`.
    fn update(&self, run: Arc<Run>, args: UpdateRunArgs) -> BoxFuture<Result<Value, String>>;
}

/// Whether a bridge run was cancelled: by the queue, or through the orchestrator's registry.
fn stopped(cancel: &CancellationToken, run: &Run) -> bool {
    cancel.is_cancelled() || run.token().is_cancelled()
}

/// Which bridge run a queued element took.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// An app with a demoted native copy: the install route, then the copy's removal for an answer that installs,
    /// then what the route answered.
    Router,
    /// The install the route answered for the bridge.
    Install,
    /// The update of a bridge copy.
    Update,
    /// A finished install that flags a demoted native copy. Not cancellable: the copy is removed only when the result installed (WR-05).
    Settle,
}

/// Whether a finished install's `result` went ahead, so that the demoted native copy it replaces may be removed
/// (96.3 review WR-05): `done` and not handed off to setup. A refusal, an error, an abort or a setup hand-off keeps
/// the native copy.
fn installed(result: &Value) -> bool {
    result["status"] == "done" && result["deferredToSetup"] != true
}

/// Whether the Stop follows a bridge run. It ends a running game as well as a download, so it does not follow an
/// update nobody cancelled (the game may be being played) or a native install that finished (Steam may own the rest
/// of it). A run refused as busy owes none either, as it would end what the other operation runs; a cancelled run
/// still owes one.
fn owes_stop(mode: Mode, result: &Value, cancelled: bool) -> bool {
    let busy = result["busy"] == true;
    cancelled
        || (!busy
            && (mode == Mode::Install || (mode != Mode::Update && result["status"] != "done")))
}

/// What the adapter asks of the Steam crates. Production is [`InstalledSteam`]; a test scripts it.
pub(crate) trait Steam: Send + Sync + 'static {
    /// Whether `app` has a demoted native copy (`route::demoted_native_orphan_probe`).
    fn orphan(&self, app: String) -> BoxFuture<Result<bool, String>>;

    /// Runs the install route of `app` to its answer.
    fn install(&self, app: String, args: Value) -> BoxFuture<Result<InstallAnswer, String>>;

    /// Runs the update route of `app` to its answer.
    fn update(&self, app: String, args: Value) -> BoxFuture<Result<UpdateAnswer, String>>;

    /// Runs the whole Stop of `app` (`bridge_orchestrator::steam_stop`): each step that stopped something ends it.
    fn stop(&self, app: String) -> BoxFuture<Result<(), String>>;

    /// Whether a native install run is registered for `app`.
    fn running(&self, app: &str) -> bool;

    /// Signals `app`'s install run and its cancellable ops, as `steaminstall_cancel` does. `true` when there was one.
    fn cancel(&self, app: &str) -> bool;
}

/// [`Steam`] over the process's installed contexts.
struct InstalledSteam;

impl Steam for InstalledSteam {
    fn orphan(&self, app: String) -> BoxFuture<Result<bool, String>> {
        Box::pin(run_in_process(
            "downloads-steam-probe",
            app,
            |ctx, installed, app| {
                route::demoted_native_orphan_probe(ctx, &installed.hosts.route, app)
            },
        ))
    }

    fn install(&self, app: String, args: Value) -> BoxFuture<Result<InstallAnswer, String>> {
        Box::pin(run_in_process(
            "downloads-steam-install",
            app,
            move |ctx, installed, app| {
                install_route::install(ctx, &installed.hosts.install, app, &args)
            },
        ))
    }

    fn update(&self, app: String, args: Value) -> BoxFuture<Result<UpdateAnswer, String>> {
        Box::pin(run_in_process(
            "downloads-steam-update",
            app,
            move |ctx, installed, app| {
                update_route::update(ctx, &installed.hosts.route, app, &args)
            },
        ))
    }

    fn stop(&self, app: String) -> BoxFuture<Result<(), String>> {
        Box::pin(crate::bridge_orchestrator::steam_stop(app))
    }

    fn running(&self, app: &str) -> bool {
        gamelib_steaminstall::install::run_info(app).is_some()
    }

    fn cancel(&self, app: &str) -> bool {
        let run = gamelib_steaminstall::install::cancel(app);
        let tracked = gamelib_steaminstall::ops::cancel_tracked_app(app);
        run || tracked > 0
    }
}

/// The `args` of the install route (the router's `InstallArgs`), from a queue element.
pub(crate) fn steam_install_args(element: &Json) -> Value {
    let mut args = picked(
        &params_of(element),
        &[
            ("path", "path"),
            ("installDlcs", "installDlcs"),
            ("sdlList", "sdlList"),
            ("platformToInstall", "platformToInstall"),
            ("installLanguage", "installLanguage"),
            ("build", "build"),
            ("branch", "branch"),
            ("steamForceWindowsViaBottle", "steamForceWindowsViaBottle"),
            ("steamOptInDlc", "steamOptInDlc"),
        ],
    );
    if let Some(path) = element::install_path(element) {
        args["path"] = Value::from(path.replace('\'', ""));
    }
    args
}

/// The args of a bridge run, and of the router mode's route: the TypeScript `installArgsOf`. `path` is always there
/// and `sdlList` holds no empty entry.
pub(crate) fn bridge_install_args(element: &Json) -> Map<String, Value> {
    let mut args = steam_install_args(element);
    if args.get("path").is_none() {
        args["path"] = Value::from("");
    }
    let mut sdl = match args.get_mut("sdlList").map(Value::take) {
        Some(Value::Array(entries)) => entries,
        _ => Vec::new(),
    };
    sdl.retain(|entry| entry != "");
    args["sdlList"] = Value::Array(sdl);
    match args {
        Value::Object(args) => args,
        _ => Map::new(),
    }
}

/// The overwrites of the update route, from a queue element.
pub(crate) fn update_overwrites(element: &Json) -> Value {
    let mut args = picked(&params_of(element), &[("steamOptInDlc", "steamOptInDlc")]);
    args["unattended"] = Value::Bool(element::unattended(element));
    args
}

fn ready(outcome: RunOutcome) -> BoxFuture<RunOutcome> {
    Box::pin(std::future::ready(outcome))
}

fn failed(message: String) -> RunOutcome {
    RunOutcome {
        error: Some(RunError {
            message,
            ..RunError::default()
        }),
        ..RunOutcome::of(DmStatus::Error)
    }
}

/// How a run whose `InstallResult` is `result` ended. A run that was cancelled and did not finish is an abort.
pub(crate) fn outcome_of_result(result: &Value, cancelled: bool) -> RunOutcome {
    let flag = |key: &str| result.get(key) == Some(&Value::Bool(true));
    let text = |key: &str| result.get(key).and_then(Value::as_str);
    match text("status") {
        Some("done") => RunOutcome {
            deferred_to_setup: flag("deferredToSetup"),
            handed_off_to_steam: flag("handedOffToSteam"),
            ..RunOutcome::of(DmStatus::Done)
        },
        Some("abort") => RunOutcome::of(DmStatus::Abort),
        _ if cancelled => RunOutcome::of(DmStatus::Abort),
        _ => RunOutcome {
            error: Some(RunError {
                message: text("error").unwrap_or_default().to_owned(),
                action: text("errorAction").map(str::to_owned),
                timed_out: flag("timedOut"),
                busy: flag("busy"),
                cause: None,
            }),
            ..RunOutcome::of(DmStatus::Error)
        },
    }
}

/// How a run whose call could not answer at all ended: a cancel and an exit are aborts.
fn outcome_of_refusal(text: String, cancelled: bool) -> RunOutcome {
    if cancelled || text == ops::SHUTTING_DOWN {
        return RunOutcome::of(DmStatus::Abort);
    }
    failed(text)
}

/// The Steam half of the download manager's `Runner`.
#[derive(Clone)]
pub(crate) struct SteamRunner {
    steam: Arc<dyn Steam>,
    bridge: Arc<dyn BridgeRuns>,
    shutdown: Shutdown,
    /// The runs that have not answered: a cancel is signalled by app, so only an app's newest run sends it.
    runs: AppRuns,
    /// The apps whose last Steam run was a bridge run. Such a run stops its game itself when a Stop is owed, so the
    /// queue's own Stop of them is not run again ([`SteamRunner::steam_stop`]).
    self_stopping: Arc<Mutex<HashSet<String>>>,
}

impl SteamRunner {
    /// The runner over the process's installed Steam contexts and its orchestrator.
    pub(crate) fn new(shutdown: Shutdown) -> SteamRunner {
        let bridge = Arc::new(crate::bridge_orchestrator::QueueRuns::production());
        SteamRunner::over(Arc::new(InstalledSteam), bridge, shutdown)
    }

    pub(crate) fn over(
        steam: Arc<dyn Steam>,
        bridge: Arc<dyn BridgeRuns>,
        shutdown: Shutdown,
    ) -> SteamRunner {
        SteamRunner {
            steam,
            bridge,
            shutdown,
            runs: AppRuns::default(),
            self_stopping: Arc::default(),
        }
    }

    fn self_stopping(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.self_stopping.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The app of a Steam element. It reaches paths, so it is held to the launch ops' own rule.
    fn app(element: &Json) -> Option<String> {
        element::app_name(element)
            .filter(|app| ops::valid_app_id(app))
            .map(str::to_owned)
    }

    /// Installs a Steam element.
    pub(crate) fn steam_install(
        &self,
        element: Json,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        let Some(app) = SteamRunner::app(&element) else {
            return ready(failed(
                "the queue element names no valid Steam app id".to_owned(),
            ));
        };
        let this = self.clone();
        Box::pin(async move {
            if cancel.is_cancelled() {
                return RunOutcome::of(DmStatus::Abort);
            }
            let turn = this.runs.begin(app.clone());
            this.self_stopping().remove(&app);
            match this.steam.orphan(app.clone()).await {
                Err(text) => return outcome_of_refusal(text, cancel.is_cancelled()),
                Ok(_) if cancel.is_cancelled() => return RunOutcome::of(DmStatus::Abort),
                Ok(true) => {
                    let run = this.begin_bridge(&app);
                    let work = this.router(&app, &turn, &element, cancel.clone(), Arc::clone(&run));
                    return this
                        .bridged(&app, &turn, cancel, Mode::Router, run, work)
                        .await;
                }
                Ok(false) => {}
            }
            let route = this
                .steam
                .install(app.clone(), steam_install_args(&element));
            let signal = || {
                if turn.is_newest() {
                    this.steam.cancel(&app);
                }
            };
            let answer = cancel_until_settled(route, cancel.clone(), &this.shutdown, signal).await;
            match answer {
                Err(text) => outcome_of_refusal(text, cancel.is_cancelled()),
                Ok(InstallAnswer::Route { .. }) if cancel.is_cancelled() => {
                    RunOutcome::of(DmStatus::Abort)
                }
                Ok(InstallAnswer::Route {
                    answer,
                    native_orphan,
                }) => {
                    let run = this.begin_bridge(&app);
                    let args = RunArgs {
                        install_args: bridge_install_args(&element),
                        force_windows_via_bottle: answer.force_windows_via_bottle,
                    };
                    let work = {
                        let (bridge, run, app) =
                            (Arc::clone(&this.bridge), Arc::clone(&run), app.clone());
                        let cancel = cancel.clone();
                        async move {
                            if native_orphan {
                                bridge.remove_orphan(app).await;
                            }
                            if stopped(&cancel, &run) {
                                return Ok(json!({ "status": "abort" }));
                            }
                            bridge.install(run, args).await
                        }
                    };
                    this.bridged(&app, &turn, cancel, Mode::Install, run, work)
                        .await
                }
                // The copy is removed only when the finished install went ahead (WR-05); a refused or
                // deferred result keeps it. The run still holds its title and owes its Stop.
                Ok(InstallAnswer::Done {
                    result,
                    native_orphan: true,
                }) => {
                    let run = this.begin_bridge(&app);
                    let removal =
                        installed(&result).then(|| this.bridge.remove_orphan(app.clone()));
                    let work = async move {
                        if let Some(removal) = removal {
                            removal.await;
                        }
                        Ok(result)
                    };
                    this.bridged(&app, &turn, cancel, Mode::Settle, run, work)
                        .await
                }
                Ok(InstallAnswer::Done {
                    result,
                    native_orphan: false,
                }) => outcome_of_result(&result, cancel.is_cancelled()),
            }
        })
    }

    /// The title's orchestrator run, for a bridge run of it. From here the run stops its game itself.
    fn begin_bridge(&self, app: &str) -> Arc<Run> {
        self.self_stopping().insert(app.to_owned());
        Arc::new(runs_cancel::begin(app))
    }

    /// The router mode's work: the install route first, then the demoted copy's removal for an answer that installs
    /// (a bridge route before its install, a finished `done` that did not defer to setup), then what the route
    /// answered. The route is signalled by `run`'s token, which the queue's cancel and the abort registry both reach.
    fn router<'a>(
        &'a self,
        app: &'a str,
        turn: &'a AppRun,
        element: &Json,
        cancel: CancellationToken,
        run: Arc<Run>,
    ) -> impl Future<Output = Result<Value, String>> + Send + 'a {
        let args = bridge_install_args(element);
        async move {
            let abort = json!({ "status": "abort" });
            let route = self
                .steam
                .install(app.to_owned(), Value::Object(args.clone()));
            let signal = || {
                if turn.is_newest() {
                    self.steam.cancel(app);
                }
            };
            let token = run.token().clone();
            match cancel_until_settled(route, token, &self.shutdown, signal).await? {
                InstallAnswer::Route { .. } if stopped(&cancel, &run) => Ok(abort),
                InstallAnswer::Route { answer, .. } => {
                    // Before the bridge install, so its surviving-copy notice is not shown for the copy being replaced.
                    self.bridge.remove_orphan(app.to_owned()).await;
                    if stopped(&cancel, &run) {
                        return Ok(abort);
                    }
                    let args = RunArgs {
                        install_args: args,
                        force_windows_via_bottle: answer.force_windows_via_bottle,
                    };
                    self.bridge.install(run, args).await
                }
                InstallAnswer::Done {
                    result,
                    native_orphan,
                } => {
                    if native_orphan && installed(&result) {
                        self.bridge.remove_orphan(app.to_owned()).await;
                    }
                    Ok(result)
                }
            }
        }
    }

    /// Drives a bridge run's `work` to its answer: the queue's cancel goes into the orchestrator's registry, a
    /// cancelled run that is not done is an abort, and the Stop that is owed runs before the outcome is answered.
    async fn bridged(
        &self,
        app: &str,
        turn: &AppRun,
        cancel: CancellationToken,
        mode: Mode,
        run: Arc<Run>,
        work: impl Future<Output = Result<Value, String>>,
    ) -> RunOutcome {
        let fan_out = || {
            if turn.is_newest() {
                runs_cancel::cancel_app(app);
            }
        };
        let mut fanned = cancel.is_cancelled();
        if fanned {
            fan_out();
        }
        let exit = self.shutdown.token();
        let mut work = std::pin::pin!(work);
        let result = loop {
            tokio::select! {
                biased;
                // Ahead of the work, so the work reads a run the queue's cancel has already reached.
                _ = cancel.cancelled(), if !fanned => {
                    fanned = true;
                    fan_out();
                }
                result = &mut work => break result,
                _ = exit.cancelled() => return RunOutcome::of(DmStatus::Abort),
            }
        };
        let cancelled = stopped(&cancel, &run);
        // The run is over: the Stop below is not part of it.
        drop(run);
        let mut result = match result {
            Err(text) if text == ops::SHUTTING_DOWN => return RunOutcome::of(DmStatus::Abort),
            Err(text) => json!({ "status": "error", "error": text }),
            Ok(result) => result,
        };
        if cancelled && result["status"] != "done" {
            result = json!({ "status": "abort" });
        }
        if owes_stop(mode, &result, cancelled) {
            self.stop_of(app).await;
        }
        outcome_of_result(&result, cancelled)
    }

    /// Updates a Steam element.
    pub(crate) fn steam_update(
        &self,
        element: Json,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        let Some(app) = SteamRunner::app(&element) else {
            return ready(failed(
                "the queue element names no valid Steam app id".to_owned(),
            ));
        };
        let this = self.clone();
        Box::pin(async move {
            if cancel.is_cancelled() {
                return RunOutcome::of(DmStatus::Abort);
            }
            let turn = this.runs.begin(app.clone());
            this.self_stopping().remove(&app);
            let route = this.steam.update(app.clone(), update_overwrites(&element));
            let signal = || {
                if turn.is_newest() {
                    this.steam.cancel(&app);
                }
            };
            let answer = cancel_until_settled(route, cancel.clone(), &this.shutdown, signal).await;
            match answer {
                Err(text) => outcome_of_refusal(text, cancel.is_cancelled()),
                Ok(UpdateAnswer::Done(result)) => outcome_of_result(&result, cancel.is_cancelled()),
                Ok(UpdateAnswer::Bridge { .. }) if cancel.is_cancelled() => {
                    RunOutcome::of(DmStatus::Abort)
                }
                Ok(UpdateAnswer::Bridge {
                    unattended,
                    opt_in_dlc,
                }) => {
                    let run = this.begin_bridge(&app);
                    let args = UpdateRunArgs {
                        unattended,
                        opt_in_dlc: opt_in_dlc.map(|ids| ids.iter().map(u32::to_string).collect()),
                    };
                    let work = this.bridge.update(Arc::clone(&run), args);
                    this.bridged(&app, &turn, cancel, Mode::Update, run, work)
                        .await
                }
            }
        })
    }

    /// Whether another operation holds the Steam element's title ([`BridgeRuns::busy`]).
    pub(crate) fn steam_busy(&self, element: &Json) -> bool {
        SteamRunner::app(element).is_some_and(|app| self.bridge.busy(&app))
    }

    /// The abort registry's question for a Steam element: a native install run of the app, or a run the
    /// orchestrator's cancel registry holds.
    pub(crate) fn steam_abortable(&self, element: &Json) -> bool {
        SteamRunner::app(element).is_some_and(|app| {
            self.steam.running(&app) || runs_cancel::apps_in_flight().contains(&app)
        })
    }

    /// Signals the Steam element's run: the orchestrator's, and the native install's when one is registered. A bridge
    /// run can have an install run of its own registered here, and it must hear the cancel either way.
    pub(crate) fn steam_abort(&self, element: &Json) -> bool {
        let Some(app) = SteamRunner::app(element) else {
            return false;
        };
        let bridged = runs_cancel::cancel_app(&app);
        let native = self.steam.running(&app) && self.steam.cancel(&app);
        bridged || native
    }

    /// Stops the Steam element's game operation, off the caller: the Stop's last phase can wait out a grace for a
    /// process to close. Nothing runs after or during a bridge run, which stops its game itself, so the Stop happens
    /// once.
    pub(crate) fn steam_stop(&self, element: &Json) {
        let Some(app) = SteamRunner::app(element) else {
            return;
        };
        if self.self_stopping().contains(&app) {
            return;
        }
        let this = self.clone();
        tauri::async_runtime::spawn(this.stop_of(&app));
    }

    /// One Stop of `app`, under a registrant taken at the call and ended by the exit. A failure is logged.
    fn stop_of(&self, app: &str) -> impl Future<Output = ()> + Send + 'static {
        let app = app.to_owned();
        let stop = self.steam.stop(app.clone());
        let registrant = self.shutdown.register(STOP_REGISTRANT);
        let exit = self.shutdown.token();
        async move {
            let ended = tokio::select! {
                biased;
                ended = stop => ended,
                _ = exit.cancelled() => Ok(()),
            };
            if let Err(error) = ended {
                crate::shell_log_detail(
                    &format!("SteamGame.stop: appId {app} was not stopped"),
                    &error,
                );
            }
            drop(registrant);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_steamlaunch::install_route::RouteAnswer;
    use std::sync::Mutex;
    use std::time::Duration;

    /// What a scripted run does.
    #[derive(Clone)]
    enum Script<T> {
        /// Answers at once.
        Answer(T),
        /// Waits for the first cancel signal, then answers: a run that unwinds on its cancel.
        OnCancel(T),
        /// Answers once the token is cancelled by the test, whatever is signalled.
        When(CancellationToken, T),
    }

    #[derive(Default)]
    struct Scripted {
        orphan: bool,
        install: Mutex<Option<Script<Result<InstallAnswer, String>>>>,
        installs: Mutex<Vec<(String, Value)>>,
        update: Mutex<Option<Script<Result<UpdateAnswer, String>>>>,
        updates: Mutex<Vec<(String, Value)>>,
        stops: Mutex<Vec<String>>,
        stop_fails: bool,
        /// What ran, in order: the bridge runs' calls and each Stop as it runs.
        log: Arc<Mutex<Vec<String>>>,
        running: std::sync::atomic::AtomicBool,
        cancels: Mutex<Vec<String>>,
        cancelled: CancellationToken,
    }

    impl Scripted {
        fn play<T: Send + 'static>(&self, script: Script<T>) -> BoxFuture<T> {
            let cancelled = self.cancelled.clone();
            Box::pin(async move {
                match script {
                    Script::Answer(answer) => answer,
                    Script::OnCancel(answer) => {
                        cancelled.cancelled().await;
                        answer
                    }
                    Script::When(ready, answer) => {
                        ready.cancelled().await;
                        answer
                    }
                }
            })
        }
    }

    impl Steam for Scripted {
        fn orphan(&self, _app: String) -> BoxFuture<Result<bool, String>> {
            Box::pin(std::future::ready(Ok(self.orphan)))
        }

        fn install(&self, app: String, args: Value) -> BoxFuture<Result<InstallAnswer, String>> {
            self.installs.lock().unwrap().push((app, args));
            let script = self.install.lock().unwrap().clone().expect("an install");
            self.play(script)
        }

        fn update(&self, app: String, args: Value) -> BoxFuture<Result<UpdateAnswer, String>> {
            self.updates.lock().unwrap().push((app, args));
            let script = self.update.lock().unwrap().clone().expect("an update");
            self.play(script)
        }

        fn stop(&self, app: String) -> BoxFuture<Result<(), String>> {
            self.stops.lock().unwrap().push(app);
            let log = Arc::clone(&self.log);
            let answer = if self.stop_fails {
                Err("fake".to_owned())
            } else {
                Ok(())
            };
            Box::pin(async move {
                log.lock().unwrap().push("stop".to_owned());
                answer
            })
        }

        fn running(&self, _app: &str) -> bool {
            self.running.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn cancel(&self, app: &str) -> bool {
            self.cancels.lock().unwrap().push(app.to_owned());
            self.cancelled.cancel();
            true
        }
    }

    /// What a scripted bridge run waits for before it answers.
    #[derive(Clone)]
    enum Held {
        /// The orchestrator run's cancel.
        RunCancel,
        /// A token of the test's own.
        Token(CancellationToken),
    }

    /// Records the bridge runs. Every run is done and handed off to Steam unless scripted.
    #[derive(Default)]
    struct Recorder {
        log: Arc<Mutex<Vec<String>>>,
        /// The `(install args, forced)` of each bridge install.
        installs: Mutex<Vec<(Value, bool)>>,
        updates: Mutex<Vec<(bool, Option<Vec<String>>)>>,
        answer: Mutex<Option<Result<Value, String>>>,
        held: Mutex<Option<Held>>,
        removal_held: Mutex<Option<CancellationToken>>,
        /// The run token of each bridge run.
        tokens: Mutex<Vec<CancellationToken>>,
        /// The apps another operation holds.
        busy: Mutex<Vec<String>>,
    }

    impl Recorder {
        fn run(&self, run: Arc<Run>) -> BoxFuture<Result<Value, String>> {
            let answer = self
                .answer
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| Ok(json!({ "status": "done", "handedOffToSteam": true })));
            let held = self.held.lock().unwrap().clone();
            self.tokens.lock().unwrap().push(run.token().clone());
            Box::pin(async move {
                match held {
                    Some(Held::RunCancel) => run.token().cancelled().await,
                    Some(Held::Token(token)) => token.cancelled().await,
                    None => {}
                }
                answer
            })
        }

        fn calls(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }
    }

    impl BridgeRuns for Recorder {
        fn busy(&self, app: &str) -> bool {
            self.busy.lock().unwrap().iter().any(|held| held == app)
        }

        fn remove_orphan(&self, app: String) -> BoxFuture<()> {
            let held = self.removal_held.lock().unwrap().take();
            let log = Arc::clone(&self.log);
            Box::pin(async move {
                log.lock().unwrap().push(format!("remove_orphan {app}"));
                if let Some(held) = held {
                    held.cancelled().await;
                }
            })
        }

        fn install(&self, run: Arc<Run>, args: RunArgs) -> BoxFuture<Result<Value, String>> {
            self.log
                .lock()
                .unwrap()
                .push(format!("install {}", run.app_id()));
            self.installs.lock().unwrap().push((
                Value::Object(args.install_args),
                args.force_windows_via_bottle,
            ));
            self.run(run)
        }

        fn update(&self, run: Arc<Run>, args: UpdateRunArgs) -> BoxFuture<Result<Value, String>> {
            self.log
                .lock()
                .unwrap()
                .push(format!("update {}", run.app_id()));
            self.updates
                .lock()
                .unwrap()
                .push((args.unattended, args.opt_in_dlc));
            self.run(run)
        }
    }

    fn element(kind: &str, extra: Value) -> Json {
        let mut params = json!({
            "appName": "620",
            "runner": "steam",
            "path": "/games",
            "platformToInstall": "Mac",
            "gameInfo": { "app_name": "620" },
            "size": "1 GiB",
        });
        for (key, value) in extra.as_object().unwrap() {
            params[key] = value.clone();
        }
        Json::from(json!({ "type": kind, "params": params }))
    }

    struct Rig {
        steam: Arc<Scripted>,
        bridge: Arc<Recorder>,
        runner: SteamRunner,
    }

    /// The orchestrator's cancel registry is the process's, so a test whose app takes a bridge run or is aborted
    /// uses an app id of its own.
    fn rig(steam: Scripted) -> Rig {
        let bridge = Arc::new(Recorder {
            log: Arc::clone(&steam.log),
            ..Recorder::default()
        });
        let steam = Arc::new(steam);
        Rig {
            runner: SteamRunner::over(
                Arc::clone(&steam) as Arc<dyn Steam>,
                Arc::clone(&bridge) as Arc<dyn BridgeRuns>,
                Shutdown::new(),
            ),
            steam,
            bridge,
        }
    }

    fn installing(script: Script<Result<InstallAnswer, String>>) -> Rig {
        rig(Scripted {
            install: Mutex::new(Some(script)),
            ..Scripted::default()
        })
    }

    fn done(result: Value, native_orphan: bool) -> Result<InstallAnswer, String> {
        Ok(InstallAnswer::Done {
            result,
            native_orphan,
        })
    }

    fn block_paused<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap()
            .block_on(future)
    }

    fn install(rig: &Rig) -> RunOutcome {
        install_of(rig, "620")
    }

    fn install_of(rig: &Rig, app: &str) -> RunOutcome {
        block_paused(rig.runner.steam_install(
            element("install", json!({ "appName": app })),
            CancellationToken::new(),
        ))
    }

    /// Runs `run` and cancels its token once it has been going for a while.
    fn cancelled_midway(
        run: impl FnOnce(CancellationToken) -> BoxFuture<RunOutcome>,
    ) -> RunOutcome {
        block_paused(async {
            let cancel = CancellationToken::new();
            let running = tokio::spawn(run(cancel.clone()));
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(!running.is_finished(), "the run waits for its cancel");
            cancel.cancel();
            tokio::time::timeout(Duration::from_secs(5), running)
                .await
                .expect("the run settled")
                .unwrap()
        })
    }

    /// A run that tripped its watchdog is cancelled and settled without its answer, so the app can be run again while it is
    /// still signalling (93 review WR-02).
    #[test]
    fn a_run_that_has_not_answered_its_cancel_does_not_signal_the_apps_next_run() {
        let failed = || done(json!({ "status": "error", "error": "no" }), false);
        let rig = installing(Script::When(CancellationToken::new(), failed()));
        block_paused(async {
            let signals = || rig.steam.cancels.lock().unwrap().len();
            let wait = || tokio::time::sleep(Duration::from_secs(1));

            let tripped = CancellationToken::new();
            let first = tokio::spawn(
                rig.runner
                    .steam_install(element("install", json!({})), tripped.clone()),
            );
            wait().await;
            tripped.cancel();
            wait().await;
            assert!(
                signals() >= 2,
                "the tripped run is signalled until it answers"
            );

            let answer = CancellationToken::new();
            *rig.steam.install.lock().unwrap() = Some(Script::When(answer.clone(), failed()));
            let retry = tokio::spawn(
                rig.runner
                    .steam_install(element("install", json!({})), CancellationToken::new()),
            );
            // Once the retry has begun.
            tokio::time::sleep(Duration::from_millis(50)).await;
            let before = signals();
            wait().await;
            assert_eq!(
                signals(),
                before,
                "the retry was signalled by the tripped run"
            );

            answer.cancel();
            assert_eq!(retry.await.unwrap().status, DmStatus::Error);
            wait().await;
            assert!(
                signals() > before,
                "with the retry over, the tripped run is signalled again"
            );
            first.abort();
        });
    }

    #[test]
    fn the_elements_params_are_the_routers_install_args() {
        let element = element(
            "install",
            json!({
                "path": "/My 'Games'",
                "installDlcs": ["1"],
                "sdlList": [],
                "installLanguage": "de",
                "build": "42",
                "branch": "beta",
                "steamForceWindowsViaBottle": true,
                "steamOptInDlc": ["900301"],
                "futureKey": 1,
            }),
        );
        assert_eq!(
            steam_install_args(&element),
            json!({
                "path": "/My Games",
                "installDlcs": ["1"],
                "sdlList": [],
                "platformToInstall": "Mac",
                "installLanguage": "de",
                "build": "42",
                "branch": "beta",
                "steamForceWindowsViaBottle": true,
                "steamOptInDlc": ["900301"],
            })
        );
    }

    #[test]
    fn a_native_install_is_the_routes_own_result_and_touches_no_port() {
        let rig = installing(Script::Answer(done(json!({ "status": "done" }), false)));
        assert_eq!(install(&rig), RunOutcome::of(DmStatus::Done));
        let installs = rig.steam.installs.lock().unwrap().clone();
        assert_eq!(installs.len(), 1);
        assert_eq!(installs[0].0, "620");
        assert_eq!(installs[0].1["path"], "/games");
        assert!(rig.bridge.calls().is_empty());
        assert!(rig.steam.cancels.lock().unwrap().is_empty());
    }

    #[test]
    fn an_app_with_a_demoted_native_copy_is_removed_routed_and_run_in_router_mode() {
        let rig = rig(Scripted {
            orphan: true,
            install: Mutex::new(Some(Script::Answer(Ok(InstallAnswer::Route {
                answer: RouteAnswer {
                    force_windows_via_bottle: true,
                },
                native_orphan: false,
            })))),
            ..Scripted::default()
        });
        assert!(install_of(&rig, "621").handed_off_to_steam);
        assert_eq!(rig.bridge.calls(), ["remove_orphan 621", "install 621"]);
        assert_eq!(rig.steam.installs.lock().unwrap().len(), 1);
        assert!(rig.bridge.installs.lock().unwrap()[0].1, "forced");
    }

    #[test]
    fn a_bridge_route_runs_in_the_orchestrator_with_its_answer_and_is_followed_by_the_stop() {
        let rig = installing(Script::Answer(Ok(InstallAnswer::Route {
            answer: RouteAnswer {
                force_windows_via_bottle: true,
            },
            native_orphan: true,
        })));
        install_of(&rig, "622");
        assert_eq!(
            rig.bridge.calls(),
            ["remove_orphan 622", "install 622", "stop"]
        );
        assert_eq!(
            *rig.bridge.installs.lock().unwrap(),
            [(
                json!({ "path": "/games", "platformToInstall": "Mac", "sdlList": [] }),
                true
            )]
        );
    }

    #[test]
    fn a_bridge_install_refused_as_busy_runs_no_stop() {
        for (app, answer, busy) in [
            (
                "6341",
                json!({ "status": "error", "error": "another", "busy": true }),
                true,
            ),
            ("6342", json!({ "status": "error", "error": "no" }), false),
        ] {
            let rig = bridged(app);
            *rig.bridge.answer.lock().unwrap() = Some(Ok(answer));
            let outcome = install_of(&rig, app);
            assert_eq!(outcome.status, DmStatus::Error);
            assert_eq!(outcome.is_busy(), busy, "{app}");
            let stops: &[&str] = if busy { &[] } else { &[app] };
            assert_eq!(*rig.steam.stops.lock().unwrap(), stops);
        }
    }

    #[test]
    fn a_finished_install_with_a_flagged_orphan_is_settled_once_and_answers_its_own_result() {
        let rig = installing(Script::Answer(done(json!({ "status": "done" }), true)));
        assert_eq!(install_of(&rig, "623"), RunOutcome::of(DmStatus::Done));
        assert_eq!(rig.bridge.calls(), ["remove_orphan 623"]);
    }

    /// A router-mode rig: the pre-probe finds a demoted native copy and the route answers `answer`.
    fn routing(answer: Result<InstallAnswer, String>) -> Rig {
        rig(Scripted {
            orphan: true,
            install: Mutex::new(Some(Script::Answer(answer))),
            ..Scripted::default()
        })
    }

    #[test]
    fn a_route_that_requires_crossover_keeps_the_native_copy_in_router_mode() {
        let rig = routing(done(
            json!({ "status": "error", "error": "CrossOver is required" }),
            true,
        ));
        let outcome = install_of(&rig, "632");
        assert_eq!(outcome.status, DmStatus::Error);
        assert!(
            !rig.bridge.calls().contains(&"remove_orphan 632".to_owned()),
            "a CrossOver-required answer keeps the native copy (WR-05): {:?}",
            rig.bridge.calls()
        );
    }

    #[test]
    fn a_route_that_defers_to_setup_keeps_the_native_copy_in_router_mode() {
        let rig = routing(done(
            json!({ "status": "done", "deferredToSetup": true }),
            true,
        ));
        install_of(&rig, "633");
        assert!(
            !rig.bridge.calls().contains(&"remove_orphan 633".to_owned()),
            "a setup-required answer keeps the native copy (WR-05): {:?}",
            rig.bridge.calls()
        );
    }

    #[test]
    fn a_route_that_fails_keeps_the_native_copy_in_router_mode() {
        let rig = routing(Err("steamlaunch_install:failed".to_owned()));
        install_of(&rig, "634");
        assert!(
            !rig.bridge.calls().contains(&"remove_orphan 634".to_owned()),
            "a route that fails keeps the native copy (WR-05): {:?}",
            rig.bridge.calls()
        );
    }

    #[test]
    fn a_finished_install_removes_the_native_copy_once_in_router_mode() {
        let rig = routing(done(json!({ "status": "done" }), true));
        assert_eq!(install_of(&rig, "635"), RunOutcome::of(DmStatus::Done));
        assert_eq!(
            rig.bridge.calls(),
            ["remove_orphan 635"],
            "a finished install removes the copy once (WR-05)"
        );
    }

    #[test]
    fn nothing_is_removed_before_the_route_has_answered_in_router_mode() {
        let held = CancellationToken::new();
        let rig = rig(Scripted {
            orphan: true,
            install: Mutex::new(Some(Script::When(
                held.clone(),
                Ok(InstallAnswer::Route {
                    answer: RouteAnswer {
                        force_windows_via_bottle: false,
                    },
                    native_orphan: false,
                }),
            ))),
            ..Scripted::default()
        });
        block_paused(async {
            let running = tokio::spawn(rig.runner.steam_install(
                element("install", json!({ "appName": "636" })),
                CancellationToken::new(),
            ));
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(
                rig.bridge.calls().is_empty(),
                "nothing is removed while the route is unanswered (WR-05): {:?}",
                rig.bridge.calls()
            );
            held.cancel();
            running.await.unwrap();
        });
        assert_eq!(rig.bridge.calls(), ["remove_orphan 636", "install 636"]);
    }

    #[test]
    fn a_finished_install_that_errored_keeps_the_native_copy_and_still_stops() {
        let rig = installing(Script::Answer(done(
            json!({ "status": "error", "error": "no" }),
            true,
        )));
        assert_eq!(install_of(&rig, "637").status, DmStatus::Error);
        assert_eq!(
            rig.bridge.calls(),
            ["stop"],
            "an errored install keeps the copy and its owed Stop still runs (WR-05)"
        );
    }

    #[test]
    fn a_result_keeps_its_flags_reason_action_and_timeout() {
        assert_eq!(
            outcome_of_result(&json!({ "status": "done", "deferredToSetup": true }), false),
            RunOutcome {
                deferred_to_setup: true,
                ..RunOutcome::of(DmStatus::Done)
            }
        );
        assert_eq!(
            outcome_of_result(
                &json!({ "status": "done", "handedOffToSteam": true }),
                false
            ),
            RunOutcome {
                handed_off_to_steam: true,
                ..RunOutcome::of(DmStatus::Done)
            }
        );
        let refused = outcome_of_result(
            &json!({ "status": "error", "error": "sign in", "errorAction": "signIn" }),
            false,
        );
        assert!(!refused.is_busy());
        assert_eq!(
            refused.error.unwrap(),
            RunError {
                message: "sign in".to_owned(),
                action: Some("signIn".to_owned()),
                timed_out: false,
                busy: false,
                cause: None,
            }
        );
        let silent = outcome_of_result(
            &json!({ "status": "error", "error": "failed", "timedOut": true }),
            false,
        );
        assert!(silent.error.unwrap().timed_out);
    }

    #[test]
    fn a_busy_result_is_a_busy_error_and_a_cancelled_one_is_an_abort() {
        let busy = json!({ "status": "error", "error": "another", "busy": true });
        assert!(outcome_of_result(&busy, false).is_busy());
        assert_eq!(
            outcome_of_result(&busy, true),
            RunOutcome::of(DmStatus::Abort)
        );
        let plain = json!({ "status": "error", "error": "another", "busy": false });
        assert!(!outcome_of_result(&plain, false).is_busy());
    }

    #[test]
    fn the_busy_question_goes_to_the_bridge_for_a_steam_app_only() {
        use crate::downloads_runners::ShellRunner;
        use gamelib_downloads::ports::Runner;
        let rig = rig(Scripted::default());
        rig.bridge.busy.lock().unwrap().push("632".to_owned());
        rig.bridge.busy.lock().unwrap().push("../632".to_owned());
        let shell = ShellRunner::new().with_steam(rig.runner.clone());
        let of = |app: &str| element("update", json!({ "appName": app }));
        assert!(shell.busy(&of("632")));
        assert!(!shell.busy(&of("633")));
        assert!(!shell.busy(&of("../632")), "not a Steam app id");
        assert!(!shell.busy(&element(
            "update",
            json!({ "appName": "632", "runner": "gog" })
        )));
    }

    #[test]
    fn an_element_whose_app_is_not_a_steam_id_starts_nothing() {
        for app in ["", "../620", "62a", "99999999999"] {
            let rig = installing(Script::Answer(done(json!({ "status": "done" }), false)));
            let element = element("install", json!({ "appName": app }));
            let outcome = block_paused(rig.runner.steam_install(element, CancellationToken::new()));
            assert_eq!(outcome.status, DmStatus::Error, "{app:?}");
            assert!(rig.steam.installs.lock().unwrap().is_empty(), "{app:?}");
            assert!(rig.bridge.calls().is_empty(), "{app:?}");
        }
    }

    #[test]
    fn a_route_that_could_not_run_is_an_error_and_an_exit_is_an_abort() {
        let rig = installing(Script::Answer(Err("steamlaunch:not-ready".to_owned())));
        assert_eq!(
            install(&rig).error.unwrap().message,
            "steamlaunch:not-ready"
        );
        let rig = installing(Script::Answer(Err(ops::SHUTTING_DOWN.to_owned())));
        assert_eq!(install(&rig), RunOutcome::of(DmStatus::Abort));
    }

    fn updating(script: Script<Result<UpdateAnswer, String>>) -> Rig {
        rig(Scripted {
            update: Mutex::new(Some(script)),
            ..Scripted::default()
        })
    }

    fn update(rig: &Rig, extra: Value) -> RunOutcome {
        block_paused(
            rig.runner
                .steam_update(element("update", extra), CancellationToken::new()),
        )
    }

    #[test]
    fn an_update_that_finished_in_rust_is_its_own_result() {
        for (result, status) in [
            (json!({ "status": "done" }), DmStatus::Done),
            (json!({ "status": "abort" }), DmStatus::Abort),
            (json!({ "status": "error", "error": "no" }), DmStatus::Error),
        ] {
            let rig = updating(Script::Answer(Ok(UpdateAnswer::Done(result))));
            assert_eq!(update(&rig, json!({})).status, status);
            assert!(rig.bridge.calls().is_empty());
        }
    }

    #[test]
    fn a_bridge_update_runs_in_the_orchestrator_with_its_unattended_and_dlc() {
        for (app, unattended, dlc, expected) in [
            ("6241", true, None, None),
            ("6242", false, None, None),
            (
                "6243",
                false,
                Some(vec![900301]),
                Some(vec!["900301".to_owned()]),
            ),
        ] {
            let rig = updating(Script::Answer(Ok(UpdateAnswer::Bridge {
                unattended,
                opt_in_dlc: dlc,
            })));
            update(&rig, json!({ "appName": app }));
            assert_eq!(rig.bridge.calls(), [format!("update {app}")]);
            assert_eq!(
                *rig.bridge.updates.lock().unwrap(),
                [(unattended, expected)]
            );
        }
    }

    #[test]
    fn an_update_asks_the_route_with_the_elements_overwrites() {
        for (extra, args) in [
            (json!({}), json!({ "unattended": false })),
            (
                json!({ "unattended": "yes" }),
                json!({ "unattended": false }),
            ),
            (json!({ "unattended": true }), json!({ "unattended": true })),
            (
                json!({ "steamOptInDlc": ["900301"], "build": "42" }),
                json!({ "unattended": false, "steamOptInDlc": ["900301"] }),
            ),
        ] {
            let rig = updating(Script::Answer(Ok(UpdateAnswer::Done(
                json!({ "status": "done" }),
            ))));
            update(&rig, extra);
            assert_eq!(
                *rig.steam.updates.lock().unwrap(),
                [("620".to_owned(), args)]
            );
        }
    }

    #[test]
    fn a_cancel_during_the_plan_build_settles_as_abort() {
        // The plan build answers its failure copy once the signal lands on one of its reads.
        let rig = installing(Script::OnCancel(done(
            json!({ "status": "error", "error": "The Steam download failed.", "errorAction": "retry" }),
            false,
        )));
        let runner = rig.runner.clone();
        let outcome = cancelled_midway(move |cancel| {
            runner.steam_install(element("install", json!({})), cancel)
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert_eq!(
            rig.steam
                .cancels
                .lock()
                .unwrap()
                .first()
                .map(String::as_str),
            Some("620")
        );
    }

    #[test]
    fn a_cancel_during_the_depot_download_settles_as_abort() {
        let rig = installing(Script::OnCancel(done(json!({ "status": "abort" }), false)));
        let runner = rig.runner.clone();
        let outcome = cancelled_midway(move |cancel| {
            runner.steam_install(element("install", json!({})), cancel)
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(!rig.steam.cancels.lock().unwrap().is_empty());
    }

    #[test]
    fn a_route_that_fails_to_answer_after_a_cancel_is_an_abort() {
        let rig = installing(Script::OnCancel(Err(
            "downloads-steam-install: panic".to_owned()
        )));
        let runner = rig.runner.clone();
        let outcome = cancelled_midway(move |cancel| {
            runner.steam_install(element("install", json!({})), cancel)
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
    }

    #[test]
    fn a_bridge_answer_that_arrives_after_a_cancel_starts_no_bridge_run() {
        let rig = installing(Script::OnCancel(Ok(InstallAnswer::Route {
            answer: RouteAnswer {
                force_windows_via_bottle: false,
            },
            native_orphan: false,
        })));
        let runner = rig.runner.clone();
        let outcome = cancelled_midway(move |cancel| {
            runner.steam_install(element("install", json!({ "appName": "625" })), cancel)
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.bridge.calls().is_empty());

        let rig = updating(Script::OnCancel(Ok(UpdateAnswer::Bridge {
            unattended: false,
            opt_in_dlc: None,
        })));
        let runner = rig.runner.clone();
        let outcome = cancelled_midway(move |cancel| {
            runner.steam_update(element("update", json!({ "appName": "625" })), cancel)
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.bridge.calls().is_empty());
    }

    fn bridged(app: &str) -> Rig {
        let rig = installing(Script::Answer(Ok(InstallAnswer::Route {
            answer: RouteAnswer {
                force_windows_via_bottle: false,
            },
            native_orphan: false,
        })));
        assert!(
            !rig.runner
                .steam_abortable(&element("install", json!({ "appName": app }))),
            "nothing runs yet"
        );
        rig
    }

    #[test]
    fn steam_abort_reaches_a_native_run_and_answers_false_with_none() {
        use std::sync::atomic::Ordering::SeqCst;
        let rig = rig(Scripted::default());
        let element = element("install", json!({ "appName": "626" }));
        assert!(!rig.runner.steam_abortable(&element));
        assert!(!rig.runner.steam_abort(&element), "no run of the app");
        assert!(rig.steam.stops.lock().unwrap().is_empty());

        rig.steam.running.store(true, SeqCst);
        assert!(rig.runner.steam_abortable(&element));
        assert!(rig.runner.steam_abort(&element));
        assert_eq!(*rig.steam.cancels.lock().unwrap(), ["626"]);
        assert!(rig.bridge.calls().is_empty());
    }

    #[test]
    fn steam_abort_cancels_a_bridge_runs_token_and_the_run_is_abortable_while_it_runs() {
        let rig = bridged("629");
        *rig.bridge.held.lock().unwrap() = Some(Held::RunCancel);
        *rig.bridge.answer.lock().unwrap() = Some(Ok(json!({ "status": "error", "error": "no" })));
        let element = element("install", json!({ "appName": "629" }));
        let outcome = block_paused(async {
            let running = tokio::spawn(
                rig.runner
                    .steam_install(element.clone(), CancellationToken::new()),
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(rig.runner.steam_abortable(&element));
            assert!(rig.runner.steam_abort(&element));
            running.await.unwrap()
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.bridge.tokens.lock().unwrap()[0].is_cancelled());
        assert!(!rig.runner.steam_abortable(&element));
        assert_eq!(*rig.steam.stops.lock().unwrap(), ["629"]);
    }

    #[test]
    fn the_shell_runner_sends_a_steam_element_to_this_adapter() {
        use crate::downloads_runners::ShellRunner;
        use gamelib_downloads::ports::Runner;
        let rig = installing(Script::Answer(done(json!({ "status": "done" }), false)));
        *rig.steam.update.lock().unwrap() = Some(Script::Answer(Ok(UpdateAnswer::Done(
            json!({ "status": "done" }),
        ))));
        let shell = ShellRunner::new().with_steam(rig.runner.clone());
        let install = element("install", json!({ "appName": "627" }));
        assert!(!shell.abortable(&install));
        let held = runs_cancel::begin("627");
        assert!(shell.abortable(&install));
        assert!(shell.abort(&install));
        assert!(held.token().is_cancelled());
        drop(held);
        let done = block_paused(shell.install(install, CancellationToken::new()));
        assert_eq!(done, RunOutcome::of(DmStatus::Done));
        let done = block_paused(shell.update(
            element("update", json!({ "appName": "627" })),
            CancellationToken::new(),
        ));
        assert_eq!(done, RunOutcome::of(DmStatus::Done));
        assert_eq!(rig.steam.installs.lock().unwrap().len(), 1);
        assert_eq!(rig.steam.updates.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_stop_runs_the_rust_phases_and_releases_its_registrant() {
        let rig = rig(Scripted::default());
        rig.runner.steam_stop(&element("install", json!({})));
        assert_eq!(*rig.steam.stops.lock().unwrap(), ["620"]);
        assert!(rig.runner.shutdown.drain(Duration::from_secs(2)).is_empty());
        assert!(rig.bridge.installs.lock().unwrap().is_empty());

        rig.runner
            .steam_stop(&element("install", json!({ "appName": "../620" })));
        assert_eq!(rig.steam.stops.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_queues_stop_of_a_bridge_run_is_not_run_again_and_a_new_run_takes_it_back() {
        let rig = bridged("628");
        let element = element("install", json!({ "appName": "628" }));
        let release = CancellationToken::new();
        *rig.bridge.held.lock().unwrap() = Some(Held::Token(release.clone()));
        block_paused(async {
            let cancel = CancellationToken::new();
            let running = tokio::spawn(rig.runner.steam_install(element.clone(), cancel.clone()));
            tokio::time::sleep(Duration::from_millis(50)).await;
            // As a pause does: the abort, the Stop, then the token.
            rig.runner.steam_abort(&element);
            rig.runner.steam_stop(&element);
            cancel.cancel();
            release.cancel();
            running.await.unwrap()
        });
        rig.runner.steam_stop(&element);
        assert_eq!(*rig.steam.stops.lock().unwrap(), ["628"]);

        *rig.steam.install.lock().unwrap() =
            Some(Script::Answer(done(json!({ "status": "done" }), false)));
        *rig.bridge.held.lock().unwrap() = None;
        install_of(&rig, "628");
        rig.runner.steam_stop(&element);
        assert_eq!(*rig.steam.stops.lock().unwrap(), ["628", "628"]);
        assert!(rig.runner.shutdown.drain(Duration::from_secs(2)).is_empty());
    }

    /// The Stop button's side of a queued bridge run: the bridge run cancel and the Steam Stop over the rig's own
    /// `Steam`. It reaches nothing else.
    struct StopPress(Arc<Scripted>);

    impl crate::game_control_native::KillShell for StopPress {
        fn abort(&self, _id: &str) -> Result<bool, String> {
            Ok(false)
        }

        fn cancel_bridge_run(&self, app_id: &str) {
            runs_cancel::cancel_app(app_id);
        }

        fn steam_stop(&self, app_id: &str) -> Result<(), String> {
            tauri::async_runtime::block_on(self.0.stop(app_id.to_owned()))
        }

        fn tracked_kill(&self, _runner: &'static str, _app_name: &str) -> Result<(), String> {
            unreachable!("a Steam Stop")
        }

        fn is_native(&self, _runner: &'static str, _app_name: &str) -> Result<bool, String> {
            unreachable!("a Steam Stop")
        }

        fn shutdown_wine(
            &self,
            _runner: gamelib_app::uninstall::Runner,
            _app_name: &str,
        ) -> Result<(), String> {
            unreachable!("a Steam Stop")
        }

        fn run_store_op(&self, _op: &'static str, _args: &[Value]) -> Result<Value, String> {
            unreachable!("a Steam Stop")
        }

        fn log(&self, _prefix: gamelib_log::Prefix, _level: gamelib_log::Level, _message: &str) {}
    }

    /// The `kill` channel's Stop cancels the run through the orchestrator's registry, not the queue's token. The run
    /// settles as an abort and still runs the Stop it owes, so the game is stopped twice: once by the press and once by
    /// the run that unwound.
    #[test]
    fn a_stop_press_ends_a_queued_bridge_install_as_an_abort_and_the_run_stops_too() {
        let rig = bridged("631");
        *rig.bridge.held.lock().unwrap() = Some(Held::RunCancel);
        *rig.bridge.answer.lock().unwrap() = Some(Ok(json!({ "status": "abort" })));
        let element = element("install", json!({ "appName": "631" }));
        let press = Arc::new(StopPress(Arc::clone(&rig.steam)));
        let outcome = block_paused(async {
            let running = tokio::spawn(
                rig.runner
                    .steam_install(element.clone(), CancellationToken::new()),
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            crate::game_control_native::kill_with(
                crate::game_control_native::KillEnv {
                    shell: press,
                    native: None,
                    shutdown: Shutdown::new(),
                },
                gamelib_app::kill::KillRequest {
                    app_name: "631".to_owned(),
                    runner: gamelib_app::uninstall::Runner::Steam,
                },
            )
            .await
            .expect("the press");
            running.await.unwrap()
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.bridge.tokens.lock().unwrap()[0].is_cancelled());
        assert_eq!(*rig.steam.stops.lock().unwrap(), ["631", "631"]);
        assert!(!rig.runner.steam_abortable(&element));
        assert!(rig.runner.shutdown.drain(Duration::from_secs(2)).is_empty());
    }

    #[test]
    fn an_exit_ends_the_wait_for_a_bridge_run_as_an_abort_with_no_stop() {
        let rig = bridged("630");
        *rig.bridge.held.lock().unwrap() = Some(Held::Token(CancellationToken::new()));
        let element = element("install", json!({ "appName": "630" }));
        let outcome = block_paused(async {
            let running = tokio::spawn(
                rig.runner
                    .steam_install(element.clone(), CancellationToken::new()),
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            rig.runner.shutdown.token().cancel();
            running.await.unwrap()
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.steam.stops.lock().unwrap().is_empty());
    }

    /// The recorded cases only the hand-off's transport could produce: a frame that failed its schema, a cancel for a
    /// token nobody held (`steam_abort_reaches_a_native_run_and_answers_false_with_none` covers no run of an app) and a
    /// game object that could not be constructed.
    const TRANSPORT_ONLY: [&str; 4] = [
        "bad-cancel-frame-is-dropped",
        "bad-run-frame-is-dropped",
        "cancel-of-an-unknown-run-is-ignored",
        "game-constructor-throws",
    ];

    /// One recorded `queue_handoff` case through the runner: which runs ran, whether the Stop followed, the outcome.
    fn replay(case: &Value) {
        let name = case["case"].as_str().expect("a name");
        let step = &case["steps"][0];
        let frame = &step["input"]["frame"];
        let mode = frame["mode"].as_str().expect("a mode");
        let answer = &frame["answer"];
        let stage = step["input"]["cancel"].as_str();
        let calls = step["rust"].as_array().expect("the recorded calls");
        let call = |channel: &str| calls.iter().find(|c| c["channel"] == channel);
        // The recorded answer to the queue: the one entry that hands the run's token back. Its channel
        // retired with the hand-off, so it is found by its shape.
        let answers_the_run = |c: &Value| c["args"][0].get("runToken").is_some();
        let settled =
            &calls.iter().find(|c| answers_the_run(c)).expect("a settle")["args"][0]["result"];

        let route = |force, native_orphan| {
            Script::Answer(Ok(InstallAnswer::Route {
                answer: RouteAnswer {
                    force_windows_via_bottle: force,
                },
                native_orphan,
            }))
        };
        let steam = Scripted {
            orphan: mode == "router",
            stop_fails: name == "stop-failure-is-logged",
            install: Mutex::new(Some(match mode {
                "install" => route(
                    answer["forceWindowsViaBottle"] == true,
                    answer["nativeOrphan"] == true,
                ),
                "settle" => Script::Answer(done(answer["result"].clone(), true)),
                _ => route(false, false),
            })),
            update: Mutex::new(Some(Script::Answer(Ok(UpdateAnswer::Bridge {
                unattended: answer["unattended"] == true,
                opt_in_dlc: None,
            })))),
            ..Scripted::default()
        };
        let rig = rig(steam);
        // The driver's own answer. A cancelled run that answered abort is replayed from an error, which the cancel
        // turns into one.
        *rig.bridge.answer.lock().unwrap() = Some(if name.ends_with("-throws") {
            Err(settled["error"].as_str().expect("an error").to_owned())
        } else if stage.is_some() && settled["status"] == "abort" {
            Ok(json!({ "status": "error" }))
        } else {
            Ok(settled.clone())
        });

        let cancel = CancellationToken::new();
        match (stage, mode) {
            (Some("orphan-removal"), _) | (Some(_), "settle") => {
                *rig.bridge.removal_held.lock().unwrap() = Some(cancel.clone())
            }
            (Some(_), _) => *rig.bridge.held.lock().unwrap() = Some(Held::RunCancel),
            (None, _) => {}
        }
        let mut element = frame["element"].clone();
        element["type"] = Value::from(if mode == "update" {
            "update"
        } else {
            "install"
        });
        let element = Json::from(element);
        let outcome = block_paused(async {
            let running = tokio::spawn(if mode == "update" {
                rig.runner.steam_update(element, cancel.clone())
            } else {
                rig.runner.steam_install(element, cancel.clone())
            });
            if stage.is_some() {
                tokio::time::sleep(Duration::from_millis(50)).await;
                cancel.cancel();
            }
            tokio::time::timeout(Duration::from_secs(5), running)
                .await
                .unwrap_or_else(|_| panic!("{name}: the run did not settle"))
                .unwrap()
        });

        let mut expected = Vec::new();
        for recorded in calls {
            match recorded["channel"].as_str().expect("a channel") {
                "remove_demoted_native_orphan" => expected.push("remove_orphan 730"),
                // WR-05: the TypeScript removed the copy whatever the settled install came to; the Rust keeps it
                // for a result that did not install, so `settle-abort` and `settle-error` expect no removal.
                "settle_install_answer" => {
                    if installed(&recorded["args"][0]["result"]) {
                        expected.push("remove_orphan 730")
                    }
                }
                "router_install" => expected.extend(["remove_orphan 730", "install 730"]),
                "install_bottle_or_bridge" => expected.push("install 730"),
                "drive_bridge_update" => expected.push("update 730"),
                "router_stop" => expected.push("stop"),
                "abort_seen" => {}
                _ if answers_the_run(recorded) => {}
                other => panic!("{name}: unknown channel {other}"),
            }
        }
        assert_eq!(rig.bridge.calls(), expected, "{name}");

        if let Some(recorded) = call("install_bottle_or_bridge") {
            let forced = recorded["args"][1]["forceWindowsViaBottle"] == true;
            assert_eq!(
                *rig.bridge.installs.lock().unwrap(),
                [(recorded["args"][0].clone(), forced)],
                "{name}"
            );
        }
        if let Some(recorded) = call("router_install") {
            let routed = rig.steam.installs.lock().unwrap()[0].1.clone();
            assert_eq!(routed, recorded["args"][0], "{name}");
            let installed = rig.bridge.installs.lock().unwrap()[0].0.clone();
            assert_eq!(installed, recorded["args"][0], "{name}");
        }

        let status = match settled["status"].as_str() {
            Some("done") => DmStatus::Done,
            Some("abort") => DmStatus::Abort,
            _ => DmStatus::Error,
        };
        assert_eq!(outcome.status, status, "{name}");
        if status == DmStatus::Error {
            assert_eq!(
                outcome.error.expect("an error").message,
                settled["error"].as_str().unwrap_or_default(),
                "{name}"
            );
        }
    }

    #[test]
    fn each_recorded_hand_off_case_replays_through_the_runner() {
        const DIR: &str = "crates/gamelib-steambridge/tests/fixtures/golden/queue_handoff";
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(DIR);
        let mut replayed = 0;
        let mut left = 0;
        for file in std::fs::read_dir(dir).expect("the family") {
            let path = file.expect("a file").path();
            if path.ends_with("MANIFEST.json") {
                continue;
            }
            let case: Value =
                serde_json::from_slice(&std::fs::read(&path).expect("a case")).expect("json");
            if TRANSPORT_ONLY.contains(&case["case"].as_str().expect("a name")) {
                left += 1;
                continue;
            }
            replay(&case);
            replayed += 1;
        }
        assert_eq!(left, TRANSPORT_ONLY.len());
        assert!(replayed >= 26, "{replayed}");
    }

    #[test]
    fn a_run_cancelled_before_it_began_starts_nothing() {
        let rig = installing(Script::Answer(done(json!({ "status": "done" }), false)));
        let cancel = CancellationToken::new();
        cancel.cancel();
        let outcome = block_paused(
            rig.runner
                .steam_install(element("install", json!({})), cancel),
        );
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.steam.installs.lock().unwrap().is_empty());
    }
}
