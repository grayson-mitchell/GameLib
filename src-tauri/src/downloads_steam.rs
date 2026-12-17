//! The download manager's Steam runner (Phase 93, STO-04, D-12, D-17).
//!
//! A native Steam install is `gamelib_steamlaunch::install_route::install` called in process, over the same installed
//! context and op registry the `steamlaunch_*` ops use. Nothing here talks to the sidecar: what only the TypeScript can
//! still run (a bridge or bottle route, and the removal of a demoted native copy) leaves through [`BridgeHandOff`], the
//! one port out of the shell for a Steam run.
//!
//! **Cancel.** The install crate registers its run some time after the route began, so a cancel is signalled at once and
//! then repeatedly until the route has answered (`cancel_until_settled`). A cancelled run that did not finish is an abort,
//! whatever it answered: a signal that lands during the depot plan build must not be recorded as a failure.
//!
//! **No caller yet.** The cutover (93-17) puts the runner in the `DownloadsCtx`; 93-14 replaces [`UnwiredHandOff`].
#![allow(dead_code)]

use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element::{self, DmStatus};
use gamelib_downloads::ports::{BoxFuture, CancellationToken, RunError, RunOutcome};
use gamelib_steamlaunch::install_route::{self, InstallAnswer, RouteAnswer};
use gamelib_steamlaunch::{ops, route};
use gamelib_store::json::Json;
use serde_json::Value;

use crate::downloads_runners::{cancel_until_settled, params_of, picked};
use crate::steamlaunch_dispatch::run_in_process;

/// What of a Steam install or update the TypeScript still runs (D-17). The implementation is 93-14's.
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
}

/// The hand-off before 93-14 wires it: every run is an error that says so, and nothing is ever in flight.
pub(crate) struct UnwiredHandOff;

impl UnwiredHandOff {
    fn refuse(&self, what: &str) -> BoxFuture<RunOutcome> {
        ready(failed(format!(
            "Steam {what} needs the bridge hand-off, which is not wired yet"
        )))
    }
}

impl BridgeHandOff for UnwiredHandOff {
    fn run_router(&self, _element: Json, _cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        self.refuse("router install")
    }

    fn install(
        &self,
        _element: Json,
        _answer: RouteAnswer,
        _native_orphan: bool,
        _cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        self.refuse("bridge install")
    }

    fn update(
        &self,
        _element: Json,
        _unattended: bool,
        _opt_in_dlc: Option<Vec<u32>>,
        _cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        self.refuse("bridge update")
    }

    fn settle(
        &self,
        _element: Json,
        _result: Value,
        _cancel: CancellationToken,
    ) -> BoxFuture<RunOutcome> {
        self.refuse("install settle")
    }

    fn live_run(&self, _app: &str) -> bool {
        false
    }

    fn cancel_run(&self, _app: &str) -> bool {
        false
    }
}

/// What the adapter asks of the Steam crates. Production is [`InstalledSteam`]; a test scripts it.
pub(crate) trait Steam: Send + Sync + 'static {
    /// Whether `app` has a demoted native copy (`route::demoted_native_orphan_probe`).
    fn orphan(&self, app: String) -> BoxFuture<Result<bool, String>>;

    /// Runs the install route of `app` to its answer.
    fn install(&self, app: String, args: Value) -> BoxFuture<Result<InstallAnswer, String>>;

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
}

impl SteamRunner {
    /// The runner over the process's installed Steam contexts, with no hand-off wired.
    pub(crate) fn new(shutdown: Shutdown) -> SteamRunner {
        SteamRunner::over(Arc::new(InstalledSteam), Arc::new(UnwiredHandOff), shutdown)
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
        }
    }

    /// This runner with `handoff` as its way out of the shell.
    pub(crate) fn with_hand_off(self, handoff: Arc<dyn BridgeHandOff>) -> SteamRunner {
        SteamRunner { handoff, ..self }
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
                this.steam.cancel(&app);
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
    }

    #[derive(Default)]
    struct Scripted {
        orphan: bool,
        install: Mutex<Option<Script<Result<InstallAnswer, String>>>>,
        installs: Mutex<Vec<(String, Value)>>,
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
            self.calls.lock().unwrap().push(format!("cancel_run {app}"));
            true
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
