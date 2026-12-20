//! The download manager's Steam runner (Phase 93, STO-04, D-12, D-17).
//!
//! A native Steam install is `gamelib_steamlaunch::install_route::install` called in process and an update is
//! `update_route::update`, over the same installed context and op registry the `steamlaunch_*` ops use. Nothing here talks to the sidecar: what only the TypeScript can
//! still run (a bridge or bottle route, and the removal of a demoted native copy) leaves through [`BridgeHandOff`], the
//! one port out of the shell for a Steam run.
//!
//! **Cancel.** The install crate registers its run some time after the route began, so a cancel is signalled at once and
//! then repeatedly until the route has answered (`cancel_until_settled`). A cancelled run that did not finish is an abort,
//! whatever it answered: a signal that lands during the depot plan build must not be recorded as a failure.
//!
//! The hand-off is [`crate::downloads_handoff::FrameHandOff`].

use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element::{self, DmStatus};
use gamelib_downloads::ports::{BoxFuture, CancellationToken, RunError, RunOutcome};
use gamelib_steamlaunch::install_route::{self, InstallAnswer, RouteAnswer};
use gamelib_steamlaunch::stop::{stop_native, PhaseResult, StopPhase};
use gamelib_steamlaunch::update_route::{self, UpdateAnswer};
use gamelib_steamlaunch::{ops, route};
use gamelib_store::json::Json;
use serde_json::Value;

use crate::downloads_runners::{cancel_until_settled, params_of, picked, AppRuns};
use crate::steamlaunch_dispatch::run_in_process;

/// The shutdown registrant a Stop holds while it works.
const STOP_REGISTRANT: &str = "downloads-steam-stop";

/// What of a Steam install or update the TypeScript still runs (D-17). Production is
/// [`crate::downloads_handoff::FrameHandOff`].
///
/// Every run is handed the queue's cancel token for it and answers how it ended. [`BridgeHandOff::live_run`] and
/// [`BridgeHandOff::cancel_run`] are for the abort registry's questions, which name an app and no run.
pub(crate) trait BridgeHandOff: Send + Sync + 'static {
    /// The whole install in router mode, for an app with a demoted native copy: the router removes the copy, then
    /// installs.
    fn run_router(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome>;

    /// The install the route answered for the bridge. Nothing has been installed yet.
    fn install(
        &self,
        element: Json,
        answer: RouteAnswer,
        native_orphan: bool,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome>;

    /// The update of a bridge copy. `unattended` is `false` for an update the user asked for, which is what re-arms
    /// auto-update for the game.
    fn update(
        &self,
        element: Json,
        unattended: bool,
        opt_in_dlc: Option<Vec<u32>>,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome>;

    /// An install that finished in Rust with a demoted native copy flagged: removes the copy, then answers `result`
    /// (the TS `InstallResult`, read with [`outcome_of_result`]) as the run's outcome.
    fn settle(
        &self,
        element: Json,
        result: Value,
        cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome>;

    /// Whether a handed-off run of `app` is in flight.
    fn live_run(&self, app: &str) -> bool;

    /// Cancels the handed-off run of `app`. `true` when there was one.
    fn cancel_run(&self, app: &str) -> bool;

    /// A new Steam run of `app` begins, handed off or not: what an earlier run left behind for it is over.
    fn run_begins(&self, app: &str);

    /// Whether the Stop of `app` belongs to the hand-off: a run of it is in flight, or its last one was answered by the
    /// TypeScript, which runs the router's whole Stop before it answers.
    fn owns_stop(&self, app: &str) -> bool;
}

/// What the adapter asks of the Steam crates. Production is [`InstalledSteam`]; a test scripts it.
pub(crate) trait Steam: Send + Sync + 'static {
    /// Whether `app` has a demoted native copy (`route::demoted_native_orphan_probe`).
    fn orphan(&self, app: String) -> BoxFuture<Result<bool, String>>;

    /// Runs the install route of `app` to its answer.
    fn install(&self, app: String, args: Value) -> BoxFuture<Result<InstallAnswer, String>>;

    /// Runs the update route of `app` to its answer.
    fn update(&self, app: String, args: Value) -> BoxFuture<Result<UpdateAnswer, String>>;

    /// Runs the Rust phases of a Stop of `app`: before the bridge's half and, when that stopped nothing, after it.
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
        Box::pin(run_in_process(
            "downloads-steam-stop",
            app,
            |ctx, installed, app| {
                let host = &installed.hosts.stop;
                let notices = &installed.hosts.direct.notice_seq;
                if let PhaseResult::Continue =
                    stop_native(ctx, host, notices, app, StopPhase::BeforeBridge)
                {
                    stop_native(ctx, host, notices, app, StopPhase::AfterBridge);
                }
            },
        ))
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

/// How a run whose TS `InstallResult` is `result` ended. A run that was cancelled and did not finish is an abort.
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
    handoff: Arc<dyn BridgeHandOff>,
    shutdown: Shutdown,
    /// The runs that have not answered: a cancel is signalled by app, so only an app's newest run sends it.
    runs: AppRuns,
}

impl SteamRunner {
    /// The runner over the process's installed Steam contexts and its one hand-off.
    pub(crate) fn new(shutdown: Shutdown) -> SteamRunner {
        let handoff = Arc::new(crate::downloads_handoff::hand_off());
        SteamRunner::over(Arc::new(InstalledSteam), handoff, shutdown)
    }

    pub(crate) fn over(
        steam: Arc<dyn Steam>,
        handoff: Arc<dyn BridgeHandOff>,
        shutdown: Shutdown,
    ) -> SteamRunner {
        SteamRunner {
            steam,
            handoff,
            shutdown,
            runs: AppRuns::default(),
        }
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
            this.handoff.run_begins(&app);
            match this.steam.orphan(app.clone()).await {
                Err(text) => return outcome_of_refusal(text, cancel.is_cancelled()),
                Ok(_) if cancel.is_cancelled() => return RunOutcome::of(DmStatus::Abort),
                Ok(true) => return this.handoff.run_router(element, cancel).await,
                Ok(false) => {}
            }
            let run = this
                .steam
                .install(app.clone(), steam_install_args(&element));
            let signal = || {
                if turn.is_newest() {
                    this.steam.cancel(&app);
                }
            };
            let answer = cancel_until_settled(run, cancel.clone(), &this.shutdown, signal).await;
            match answer {
                Err(text) => outcome_of_refusal(text, cancel.is_cancelled()),
                Ok(InstallAnswer::Route { .. }) if cancel.is_cancelled() => {
                    RunOutcome::of(DmStatus::Abort)
                }
                Ok(InstallAnswer::Route {
                    answer,
                    native_orphan,
                }) => {
                    this.handoff
                        .install(element, answer, native_orphan, cancel)
                        .await
                }
                // The copy is removed whatever the install came to, as the router awaited it.
                Ok(InstallAnswer::Done {
                    result,
                    native_orphan: true,
                }) => this.handoff.settle(element, result, cancel).await,
                Ok(InstallAnswer::Done {
                    result,
                    native_orphan: false,
                }) => outcome_of_result(&result, cancel.is_cancelled()),
            }
        })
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
            this.handoff.run_begins(&app);
            let run = this.steam.update(app.clone(), update_overwrites(&element));
            let signal = || {
                if turn.is_newest() {
                    this.steam.cancel(&app);
                }
            };
            let answer = cancel_until_settled(run, cancel.clone(), &this.shutdown, signal).await;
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
                    this.handoff
                        .update(element, unattended, opt_in_dlc, cancel)
                        .await
                }
            }
        })
    }

    /// The abort registry's question for a Steam element: a native install run of the app, or a handed-off one.
    pub(crate) fn steam_abortable(&self, element: &Json) -> bool {
        SteamRunner::app(element)
            .is_some_and(|app| self.steam.running(&app) || self.handoff.live_run(&app))
    }

    /// Signals the Steam element's run: a handed-off run's cancel, and the native install's when one is registered. A
    /// handed-off run can have an install run of its own registered here, and its driver must hear the cancel either way.
    pub(crate) fn steam_abort(&self, element: &Json) -> bool {
        let Some(app) = SteamRunner::app(element) else {
            return false;
        };
        let handed_off = self.handoff.cancel_run(&app);
        let native = self.steam.running(&app) && self.steam.cancel(&app);
        handed_off || native
    }

    /// Stops the Steam element's game operation, off the caller: the Stop's last phase can wait out a grace for a
    /// process to close. Nothing runs for a handed-off run: the TypeScript stops it, with the bridge session's own stop
    /// this side does not have, so the Stop happens once.
    pub(crate) fn steam_stop(&self, element: &Json) {
        let Some(app) = SteamRunner::app(element) else {
            return;
        };
        if self.handoff.owns_stop(&app) {
            return;
        }
        let stop = self.steam.stop(app.clone());
        let registrant = self.shutdown.register(STOP_REGISTRANT);
        let exit = self.shutdown.token();
        tauri::async_runtime::spawn(async move {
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
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
            Box::pin(std::future::ready(Ok(())))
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

    #[derive(Default)]
    struct Port {
        calls: Mutex<Vec<String>>,
        owns_stop: std::sync::atomic::AtomicBool,
        live: std::sync::atomic::AtomicBool,
    }

    impl Port {
        fn answer(&self, call: String) -> BoxFuture<RunOutcome> {
            self.calls.lock().unwrap().push(call);
            ready(RunOutcome {
                handed_off_to_steam: true,
                ..RunOutcome::of(DmStatus::Done)
            })
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl BridgeHandOff for Port {
        fn run_router(&self, element: Json, _cancel: CancellationToken) -> BoxFuture<RunOutcome> {
            self.answer(format!(
                "run_router {}",
                element::app_name(&element).unwrap_or_default()
            ))
        }

        fn install(
            &self,
            _element: Json,
            answer: RouteAnswer,
            native_orphan: bool,
            _cancel: CancellationToken,
        ) -> BoxFuture<RunOutcome> {
            self.answer(format!(
                "install force={} orphan={native_orphan}",
                answer.force_windows_via_bottle
            ))
        }

        fn update(
            &self,
            _element: Json,
            unattended: bool,
            opt_in_dlc: Option<Vec<u32>>,
            _cancel: CancellationToken,
        ) -> BoxFuture<RunOutcome> {
            self.answer(format!("update unattended={unattended} dlc={opt_in_dlc:?}"))
        }

        fn settle(
            &self,
            _element: Json,
            result: Value,
            _cancel: CancellationToken,
        ) -> BoxFuture<RunOutcome> {
            self.answer(format!("settle {result}"))
        }

        fn live_run(&self, _app: &str) -> bool {
            self.live.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn cancel_run(&self, app: &str) -> bool {
            let live = self.live_run(app);
            if live {
                self.calls.lock().unwrap().push(format!("cancel_run {app}"));
            }
            live
        }

        fn run_begins(&self, _app: &str) {
            self.owns_stop
                .store(false, std::sync::atomic::Ordering::SeqCst);
        }

        fn owns_stop(&self, _app: &str) -> bool {
            self.owns_stop.load(std::sync::atomic::Ordering::SeqCst)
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
        port: Arc<Port>,
        runner: SteamRunner,
    }

    fn rig(steam: Scripted) -> Rig {
        let steam = Arc::new(steam);
        let port: Arc<Port> = Arc::default();
        Rig {
            runner: SteamRunner::over(
                Arc::clone(&steam) as Arc<dyn Steam>,
                Arc::clone(&port) as Arc<dyn BridgeHandOff>,
                Shutdown::new(),
            ),
            steam,
            port,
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
        block_paused(
            rig.runner
                .steam_install(element("install", json!({})), CancellationToken::new()),
        )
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
        assert!(rig.port.calls().is_empty());
        assert!(rig.steam.cancels.lock().unwrap().is_empty());
    }

    #[test]
    fn an_app_with_a_demoted_native_copy_is_run_whole_by_the_router() {
        let rig = rig(Scripted {
            orphan: true,
            ..Scripted::default()
        });
        assert!(install(&rig).handed_off_to_steam);
        assert_eq!(rig.port.calls(), ["run_router 620"]);
        assert!(rig.steam.installs.lock().unwrap().is_empty());
    }

    #[test]
    fn a_bridge_route_goes_through_the_port_with_its_answer() {
        let rig = installing(Script::Answer(Ok(InstallAnswer::Route {
            answer: RouteAnswer {
                force_windows_via_bottle: true,
            },
            native_orphan: true,
        })));
        install(&rig);
        assert_eq!(rig.port.calls(), ["install force=true orphan=true"]);
    }

    #[test]
    fn a_finished_install_with_a_flagged_orphan_is_settled_once_and_answers_the_ports_outcome() {
        let rig = installing(Script::Answer(done(json!({ "status": "done" }), true)));
        assert!(install(&rig).handed_off_to_steam, "the port's outcome");
        assert_eq!(rig.port.calls(), [r#"settle {"status":"done"}"#]);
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
        assert_eq!(
            refused.error.unwrap(),
            RunError {
                message: "sign in".to_owned(),
                action: Some("signIn".to_owned()),
                timed_out: false,
            }
        );
        let silent = outcome_of_result(
            &json!({ "status": "error", "error": "failed", "timedOut": true }),
            false,
        );
        assert!(silent.error.unwrap().timed_out);
    }

    #[test]
    fn an_element_whose_app_is_not_a_steam_id_starts_nothing() {
        for app in ["", "../620", "62a", "99999999999"] {
            let rig = installing(Script::Answer(done(json!({ "status": "done" }), false)));
            let element = element("install", json!({ "appName": app }));
            let outcome = block_paused(rig.runner.steam_install(element, CancellationToken::new()));
            assert_eq!(outcome.status, DmStatus::Error, "{app:?}");
            assert!(rig.steam.installs.lock().unwrap().is_empty(), "{app:?}");
            assert!(rig.port.calls().is_empty(), "{app:?}");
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
            assert!(rig.port.calls().is_empty());
        }
    }

    #[test]
    fn a_bridge_update_goes_through_the_port_with_its_unattended_and_dlc() {
        for (unattended, dlc, call) in [
            (true, None, "update unattended=true dlc=None"),
            (false, None, "update unattended=false dlc=None"),
            (
                false,
                Some(vec![900301]),
                "update unattended=false dlc=Some([900301])",
            ),
        ] {
            let rig = updating(Script::Answer(Ok(UpdateAnswer::Bridge {
                unattended,
                opt_in_dlc: dlc,
            })));
            update(&rig, json!({}));
            assert_eq!(rig.port.calls(), [call]);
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
    fn a_bridge_answer_that_arrives_after_a_cancel_is_not_handed_off() {
        let rig = installing(Script::OnCancel(Ok(InstallAnswer::Route {
            answer: RouteAnswer {
                force_windows_via_bottle: false,
            },
            native_orphan: false,
        })));
        let runner = rig.runner.clone();
        let outcome = cancelled_midway(move |cancel| {
            runner.steam_install(element("install", json!({})), cancel)
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.port.calls().is_empty());

        let rig = updating(Script::OnCancel(Ok(UpdateAnswer::Bridge {
            unattended: false,
            opt_in_dlc: None,
        })));
        let runner = rig.runner.clone();
        let outcome = cancelled_midway(move |cancel| {
            runner.steam_update(element("update", json!({})), cancel)
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(rig.port.calls().is_empty());
    }

    #[test]
    fn steam_abort_arms() {
        use std::sync::atomic::Ordering::SeqCst;
        let rig = rig(Scripted::default());
        let element = element("install", json!({}));
        assert!(!rig.runner.steam_abortable(&element));

        rig.steam.running.store(true, SeqCst);
        assert!(rig.runner.steam_abortable(&element));
        assert!(rig.runner.steam_abort(&element));
        assert_eq!(*rig.steam.cancels.lock().unwrap(), ["620"]);
        assert!(rig.port.calls().is_empty());

        rig.steam.running.store(false, SeqCst);
        rig.port.live.store(true, SeqCst);
        assert!(rig.runner.steam_abortable(&element));
        assert!(rig.runner.steam_abort(&element));
        assert_eq!(rig.port.calls(), ["cancel_run 620"]);
        assert_eq!(*rig.steam.cancels.lock().unwrap(), ["620"]);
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
        let install = element("install", json!({}));
        assert!(!shell.abortable(&install));
        rig.port
            .live
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(shell.abortable(&install));
        assert!(shell.abort(&install));
        assert_eq!(rig.port.calls(), ["cancel_run 620"]);
        let done = block_paused(shell.install(install, CancellationToken::new()));
        assert_eq!(done, RunOutcome::of(DmStatus::Done));
        let done =
            block_paused(shell.update(element("update", json!({})), CancellationToken::new()));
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
        assert!(rig.port.calls().is_empty());

        rig.runner
            .steam_stop(&element("install", json!({ "appName": "../620" })));
        assert_eq!(rig.steam.stops.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_stop_the_hand_off_owns_is_not_run_here_and_a_new_run_takes_it_back() {
        use std::sync::atomic::Ordering::SeqCst;
        let rig = installing(Script::Answer(done(json!({ "status": "done" }), false)));
        let element = element("install", json!({}));
        rig.port.owns_stop.store(true, SeqCst);
        rig.runner.steam_stop(&element);
        assert!(rig.steam.stops.lock().unwrap().is_empty());

        block_paused(
            rig.runner
                .steam_install(element.clone(), CancellationToken::new()),
        );
        rig.runner.steam_stop(&element);
        assert_eq!(*rig.steam.stops.lock().unwrap(), ["620"]);
        assert!(rig.runner.shutdown.drain(Duration::from_secs(2)).is_empty());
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
