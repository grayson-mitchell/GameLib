//! The shell's [`Runner`] for the Rust download manager (Phase 93, STO-04, D-12).
//!
//! An element's install or update is the store crate's own op, called in process: the leading arguments are built here from
//! the element's `params`, the runner host is appended and the crate's `dispatch_sync` decodes them strictly and drives the
//! typed function behind the op (under its `guarded`: a shutdown registrant, the shutdown race and a panic catch). No sidecar
//! shim is on the path. `dispatch_sync` refuses a tokio runtime context, so each run has a plain thread of its own.
//!
//! **Cancel.** A run claims its app's abort id and registers its child under it some time after it started, and it can make
//! several runs under the one claim. One signal at cancel time can therefore find nothing (RESEARCH Pitfall 3), so
//! [`cancel_until_settled`] repeats it until the run has answered. The signal is `call_runner::run_abort`, the runner half of
//! `abort_run`: the other half ends a tracked game registered under the same id, which is not this run's to end.
//!
//! **No caller yet.** The cutover (93-17) puts [`ShellRunner`] in the `DownloadsCtx`.
#![allow(dead_code)]

use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::shutdown::Shutdown;
use gamelib_downloads::element::{self, DmStatus};
use gamelib_downloads::ports::{BoxFuture, CancellationToken, RunError, RunOutcome, Runner};
use gamelib_launch::runner::call_runner;
use gamelib_store::json::Json;
use serde_json::{Map, Value};

use crate::native_router::on_plain_thread;
use crate::{gog_dispatch, launch_dispatch};

/// How often a cancelled run's abort is signalled again until the run has answered.
const REISSUE_EVERY: Duration = Duration::from_millis(100);

/// The shutdown registrant held while a cancelled run is being signalled.
const CANCEL_REGISTRANT: &str = "downloads-cancel";

/// Drives `run` to its answer. Once `cancel` fires, `signal` is called at once and then every [`REISSUE_EVERY`] until the run
/// answers or the exit begins, so a cancel that came before the runner registered its abort id still reaches it.
///
/// A registrant of `shutdown` is held from the cancel until then and no longer (D-15). An exit ends the signalling (the run's
/// own op is raced against the same token) and the run is still awaited.
pub(crate) async fn cancel_until_settled<T>(
    run: impl Future<Output = T>,
    cancel: CancellationToken,
    shutdown: &Shutdown,
    mut signal: impl FnMut(),
) -> T {
    let mut run = pin!(run);
    tokio::select! {
        biased;
        answer = &mut run => return answer,
        _ = cancel.cancelled() => {}
    }
    let registrant = shutdown.register(CANCEL_REGISTRANT);
    let exit = shutdown.token();
    let mut every = tokio::time::interval(REISSUE_EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            answer = &mut run => return answer,
            _ = exit.cancelled() => break,
            _ = every.tick() => signal(),
        }
    }
    drop(registrant);
    run.await
}

/// A store whose installs and updates this adapter runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Store {
    Gog,
}

impl Store {
    fn of(runner: &str) -> Option<Store> {
        match runner {
            "gog" => Some(Store::Gog),
            _ => None,
        }
    }
}

/// One op call: the store, the op and its arguments up to the runner host.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub(crate) store: Store,
    pub(crate) op: &'static str,
    pub(crate) args: Vec<Value>,
}

/// What the adapter asks of the store crates. Production is [`InstalledStores`]; a test scripts it.
pub(crate) trait Stores: Send + Sync + 'static {
    /// Runs `call` to its end: the op's `{ status, error? }`, or the text of an op that could not answer one.
    fn run(&self, call: Call) -> BoxFuture<Result<Value, String>>;

    /// Whether an abort id is held for `app` (the TS `aborts.has`).
    fn has_abort(&self, store: Store, app: &str) -> bool;

    /// Signals the run registered for `app`. `true` when there was one.
    fn abort(&self, store: Store, app: &str) -> bool;
}

/// [`Stores`] over the process's installed contexts.
struct InstalledStores;

impl Stores for InstalledStores {
    fn run(&self, call: Call) -> BoxFuture<Result<Value, String>> {
        Box::pin(async move {
            let Call {
                store,
                op,
                mut args,
            } = call;
            let not_ready = || [op, ":not-ready"].concat();
            match store {
                Store::Gog => {
                    let ctx = gog_dispatch::gog_ctx().cloned().ok_or_else(not_ready)?;
                    on_plain_thread(op, move || {
                        args.push(launch_dispatch::runner_host());
                        let answer = gamelib_gog::dispatch_sync(op, &args, &ctx);
                        gog_dispatch::wait_for_mirror_frames(&ctx, op);
                        answer
                    })
                    .await?
                }
            }
        })
    }

    fn has_abort(&self, store: Store, app: &str) -> bool {
        match store {
            Store::Gog => {
                gog_dispatch::gog_ctx().is_some_and(|ctx| call_runner::has_abort(&ctx.launch, app))
            }
        }
    }

    fn abort(&self, store: Store, app: &str) -> bool {
        match store {
            Store::Gog => {
                gog_dispatch::gog_ctx().is_some_and(|ctx| call_runner::run_abort(&ctx.launch, app))
            }
        }
    }
}

/// An element's `params` as a JSON object; empty when it has none.
fn params_of(element: &Json) -> Map<String, Value> {
    match element.get("params").map(Json::to_value) {
        Some(Value::Object(params)) => params,
        _ => Map::new(),
    }
}

/// Copies `params[from]` to `args[to]` when it is there and not `null`: an unset argument is left out, as the routers left
/// an `undefined` out.
fn pick(params: &Map<String, Value>, args: &mut Map<String, Value>, from: &str, to: &str) {
    if let Some(value) = params.get(from).filter(|value| !value.is_null()) {
        args.insert(to.to_owned(), value.clone());
    }
}

fn picked(params: &Map<String, Value>, keys: &[(&str, &str)]) -> Value {
    let mut args = Map::new();
    for (from, to) in keys {
        pick(params, &mut args, from, to);
    }
    Value::Object(args)
}

fn app_value(params: &Map<String, Value>) -> Value {
    params.get("appName").cloned().unwrap_or(Value::Null)
}

/// The first argument of `gog_install` (`gamelib_gog::game::InstallArgs`), from a queue element.
pub(crate) fn gog_install_args(element: &Json) -> Value {
    picked(
        &params_of(element),
        &[
            ("appName", "appName"),
            ("path", "path"),
            ("platformToInstall", "platformToInstall"),
            ("installDlcs", "installDlcs"),
            ("installLanguage", "installLanguage"),
            ("build", "build"),
            ("branch", "branch"),
        ],
    )
}

/// The arguments of `gog_update`: the app name and its `UpdateOverwrites`, from a queue element.
pub(crate) fn gog_update_args(element: &Json) -> Vec<Value> {
    let params = params_of(element);
    let overwrites = picked(
        &params,
        &[
            ("build", "build"),
            ("branch", "branch"),
            ("installLanguage", "language"),
            ("installDlcs", "dlcs"),
            ("dependencies", "dependencies"),
        ],
    );
    vec![app_value(&params), overwrites]
}

/// How a run that answered `answer` ended.
///
/// A run whose token was cancelled and that did not finish is an abort, whatever it answered: the signal can land on one of
/// the op's own reads (an install-info pass), which then reports a failure of its own. An op the exit cut short is an abort
/// too: it was interrupted, it did not fail.
fn outcome_of(answer: Result<Value, String>, cancelled: bool) -> RunOutcome {
    let message = match answer {
        Ok(value) => match value.get("status").and_then(Value::as_str) {
            Some("done") => return RunOutcome::of(DmStatus::Done),
            Some("abort") => return RunOutcome::of(DmStatus::Abort),
            _ => value
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        },
        Err(text) if text.ends_with(":shutdown") => return RunOutcome::of(DmStatus::Abort),
        Err(text) => text,
    };
    if cancelled {
        return RunOutcome::of(DmStatus::Abort);
    }
    failed(message)
}

fn failed(message: String) -> RunOutcome {
    RunOutcome {
        error: Some(RunError {
            // A read that was silent for its whole idle window: the request never answered.
            timed_out: message.contains(":idle-timeout"),
            message,
            action: None,
        }),
        ..RunOutcome::of(DmStatus::Error)
    }
}

fn ready(outcome: RunOutcome) -> BoxFuture<RunOutcome> {
    Box::pin(std::future::ready(outcome))
}

/// The store runners behind the download manager's [`Runner`] port.
pub(crate) struct ShellRunner {
    stores: Arc<dyn Stores>,
    shutdown: Shutdown,
}

impl ShellRunner {
    /// The runner over the process's installed store contexts.
    pub(crate) fn new() -> ShellRunner {
        ShellRunner::over(
            Arc::new(InstalledStores),
            gamelib_core::shutdown::global().clone(),
        )
    }

    pub(crate) fn over(stores: Arc<dyn Stores>, shutdown: Shutdown) -> ShellRunner {
        ShellRunner { stores, shutdown }
    }

    fn run(&self, call: Call, app: String, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        // Cancelled before it began: nothing is started, so there is nothing to signal.
        if cancel.is_cancelled() {
            return ready(RunOutcome::of(DmStatus::Abort));
        }
        let stores = Arc::clone(&self.stores);
        let shutdown = self.shutdown.clone();
        let store = call.store;
        Box::pin(async move {
            let run = stores.run(call);
            let signal = || {
                stores.abort(store, &app);
            };
            let answer = cancel_until_settled(run, cancel.clone(), &shutdown, signal).await;
            outcome_of(answer, cancel.is_cancelled())
        })
    }
}

/// What an element of a runner this adapter does not know answers.
fn no_runner(element: &Json) -> BoxFuture<RunOutcome> {
    ready(failed(format!(
        "no download runner for '{}'",
        element::runner(element).unwrap_or_default()
    )))
}

fn target(element: &Json) -> Option<(Store, String)> {
    Some((
        Store::of(element::runner(element)?)?,
        element::app_name(element)?.to_owned(),
    ))
}

impl Runner for ShellRunner {
    fn install(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        let Some((store, app)) = target(&element) else {
            return no_runner(&element);
        };
        let (op, args) = match store {
            Store::Gog => ("gog_install", vec![gog_install_args(&element)]),
        };
        self.run(Call { store, op, args }, app, cancel)
    }

    fn update(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        let Some((store, app)) = target(&element) else {
            return no_runner(&element);
        };
        let (op, args) = match store {
            Store::Gog => ("gog_update", gog_update_args(&element)),
        };
        self.run(Call { store, op, args }, app, cancel)
    }

    fn abortable(&self, element: &Json) -> bool {
        target(element).is_some_and(|(store, app)| self.stores.has_abort(store, &app))
    }

    fn abort(&self, element: &Json) -> bool {
        target(element).is_some_and(|(store, app)| self.stores.abort(store, &app))
    }

    fn stop(&self, element: &Json) {
        self.abort(element);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use tokio::time::Instant;

    const GOG_INSTALL: &str = include_str!(
        "../crates/gamelib-downloads/tests/fixtures/golden/queue/dedupe_replaces_in_place.json"
    );
    const UPDATE_DONE: &str =
        include_str!("../crates/gamelib-downloads/tests/fixtures/golden/run/update_done.json");

    /// The first element of `golden` that is a `kind` of `runner`, with its home placeholder filled in.
    fn golden_element(golden: &str, runner: &str, kind: &str) -> Json {
        fn find(value: &Value, runner: &str, kind: &str) -> Option<Value> {
            if value["type"] == kind && value["params"]["runner"] == runner {
                return Some(value.clone());
            }
            match value {
                Value::Object(map) => map.values().find_map(|v| find(v, runner, kind)),
                Value::Array(items) => items.iter().find_map(|v| find(v, runner, kind)),
                _ => None,
            }
        }
        let root: Value = serde_json::from_str(&golden.replace("{home}", "/home/u")).unwrap();
        Json::from(find(&root, runner, kind).expect("the golden has the element"))
    }

    fn element(runner: &str, app: &str, kind: &str) -> Json {
        Json::from(json!({
            "type": kind,
            "params": {
                "appName": app,
                "runner": runner,
                "path": "/games",
                "platformToInstall": "Windows",
                "gameInfo": { "app_name": app, "title": "T", "runner": runner },
            }
        }))
    }

    fn block_paused<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn a_golden_gog_install_decodes_under_the_crates_strict_args() {
        let element = golden_element(GOG_INSTALL, "gog", "install");
        let args = [gog_install_args(&element), json!({})];
        let (decoded, _) = gamelib_gog::game::decode_install("gog_install", &args).unwrap();
        assert_eq!(decoded.app_name, element::app_name(&element).unwrap());
        assert_eq!(decoded.path, "/home/u/games");
        assert_eq!(decoded.platform_to_install, "osx");

        // The element's own params are not those arguments: they carry `runner` and `gameInfo`.
        let raw = [element.get("params").unwrap().to_value(), json!({})];
        assert_eq!(
            gamelib_gog::game::decode_install("gog_install", &raw).unwrap_err(),
            "gog_install:bad-args"
        );
    }

    #[test]
    fn every_gog_install_param_reaches_its_argument() {
        let element = Json::from(json!({ "type": "install", "params": {
            "appName": "1207658930", "runner": "gog", "path": "/games", "platformToInstall": "Windows",
            "installDlcs": ["d1", "d2"], "installLanguage": "de-DE", "build": "42", "branch": "beta",
            "sdlList": [], "size": "1 GiB", "gameInfo": {}, "futureKey": 1,
        }}));
        let args = [gog_install_args(&element), json!({})];
        let (decoded, _) = gamelib_gog::game::decode_install("gog_install", &args).unwrap();
        assert_eq!(
            decoded.install_dlcs,
            Some(vec!["d1".to_owned(), "d2".to_owned()])
        );
        assert_eq!(decoded.install_language.as_deref(), Some("de-DE"));
        assert_eq!(decoded.build.as_deref(), Some("42"));
        assert_eq!(decoded.branch.as_deref(), Some("beta"));
    }

    #[test]
    fn a_golden_gog_update_decodes_with_its_overwrites() {
        let element = golden_element(UPDATE_DONE, "gog", "update");
        let mut args = gog_update_args(&element);
        args.push(json!({}));
        let (app, overwrites, _) = gamelib_gog::game::decode_update("gog_update", &args).unwrap();
        assert_eq!(app, "a");
        let overwrites = overwrites.unwrap();
        assert_eq!(overwrites.build.as_deref(), Some("42"));
        assert_eq!(overwrites.branch.as_deref(), Some("beta"));
        assert_eq!(overwrites.language.as_deref(), Some("de-DE"));
        assert_eq!(overwrites.dlcs, Some(vec!["d1".to_owned()]));
        assert_eq!(overwrites.dependencies, Some(vec!["MSVC2017".to_owned()]));
    }

    #[test]
    fn a_cancel_before_the_abort_id_is_registered_is_not_lost() {
        block_paused(async {
            let shutdown = Shutdown::new();
            let cancel = CancellationToken::new();
            cancel.cancel();
            let registered = Arc::new(AtomicBool::new(false));
            let aborted = CancellationToken::new();
            let signals: Arc<Mutex<Vec<Instant>>> = Arc::default();

            let start = Instant::now();
            let run = {
                let (registered, aborted) = (Arc::clone(&registered), aborted.clone());
                async move {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    registered.store(true, Ordering::SeqCst);
                    aborted.cancelled().await;
                    "abort"
                }
            };
            let signal = {
                let (registered, aborted, signals) = (
                    Arc::clone(&registered),
                    aborted.clone(),
                    Arc::clone(&signals),
                );
                move || {
                    signals.lock().unwrap().push(Instant::now());
                    if registered.load(Ordering::SeqCst) {
                        aborted.cancel();
                    }
                }
            };
            let answer = tokio::time::timeout(
                Duration::from_secs(5),
                cancel_until_settled(run, cancel, &shutdown, signal),
            )
            .await
            .expect("the run settled");

            assert_eq!(answer, "abort");
            let seen = signals.lock().unwrap().clone();
            assert_eq!(seen[0], start, "the first signal is at the cancel");
            assert!(seen.len() >= 4, "signalled {} times", seen.len());
            for pair in seen.windows(2) {
                assert!(pair[1] - pair[0] >= REISSUE_EVERY, "re-issued early");
            }

            tokio::time::sleep(Duration::from_secs(1)).await;
            assert_eq!(
                signals.lock().unwrap().len(),
                seen.len(),
                "a signal was sent after the run had settled"
            );
            assert!(shutdown.drain(Duration::ZERO).is_empty());
        });
    }

    #[test]
    fn an_uncancelled_run_is_never_signalled() {
        block_paused(async {
            let shutdown = Shutdown::new();
            let run = async {
                tokio::time::sleep(Duration::from_secs(2)).await;
                7
            };
            let answer = cancel_until_settled(run, CancellationToken::new(), &shutdown, || {
                panic!("an uncancelled run was signalled")
            })
            .await;
            assert_eq!(answer, 7);
        });
    }

    #[test]
    fn the_signalling_holds_a_registrant_and_an_exit_ends_it() {
        block_paused(async {
            let shutdown = Shutdown::new();
            let cancel = CancellationToken::new();
            cancel.cancel();
            let signals = Arc::new(Mutex::new(0u32));
            let count = Arc::clone(&signals);
            let run = async {
                tokio::time::sleep(Duration::from_secs(10)).await;
                "late"
            };
            let driven = {
                let shutdown = shutdown.clone();
                tokio::spawn(async move {
                    cancel_until_settled(run, cancel, &shutdown, move || {
                        *count.lock().unwrap() += 1
                    })
                    .await
                })
            };
            tokio::time::sleep(Duration::from_millis(250)).await;
            assert_eq!(
                shutdown.drain(Duration::ZERO),
                vec![CANCEL_REGISTRANT],
                "the loop holds its registrant"
            );
            shutdown.token().cancel();
            tokio::time::sleep(Duration::from_millis(50)).await;
            let at_exit = *signals.lock().unwrap();
            assert!(at_exit >= 1);
            assert!(
                shutdown.drain(Duration::ZERO).is_empty(),
                "the registrant outlived the loop"
            );
            assert_eq!(driven.await.unwrap(), "late", "the run is still awaited");
            assert_eq!(*signals.lock().unwrap(), at_exit);
        });
    }

    /// Scripted stores: a run that answers `answer` at once, or, with none, waits for a signal and answers `abort`.
    #[derive(Default)]
    pub(super) struct Scripted {
        pub(super) answer: Mutex<Option<Result<Value, String>>>,
        pub(super) calls: Mutex<Vec<Call>>,
        pub(super) signals: Mutex<Vec<(Store, String)>>,
        pub(super) aborted: CancellationToken,
        pub(super) held: AtomicBool,
    }

    impl Stores for Arc<Scripted> {
        fn run(&self, call: Call) -> BoxFuture<Result<Value, String>> {
            self.calls.lock().unwrap().push(call);
            let answer = self.answer.lock().unwrap().clone();
            let aborted = self.aborted.clone();
            Box::pin(async move {
                match answer {
                    Some(answer) => answer,
                    None => {
                        aborted.cancelled().await;
                        Ok(json!({ "status": "abort" }))
                    }
                }
            })
        }

        fn has_abort(&self, _store: Store, _app: &str) -> bool {
            self.held.load(Ordering::SeqCst)
        }

        fn abort(&self, store: Store, app: &str) -> bool {
            self.signals.lock().unwrap().push((store, app.to_owned()));
            self.aborted.cancel();
            true
        }
    }

    pub(super) fn runner_over(scripted: &Arc<Scripted>) -> ShellRunner {
        ShellRunner::over(Arc::new(Arc::clone(scripted)), Shutdown::new())
    }

    fn run_with(answer: Result<Value, String>) -> RunOutcome {
        let scripted = Arc::new(Scripted::default());
        *scripted.answer.lock().unwrap() = Some(answer);
        let runner = runner_over(&scripted);
        block_paused(runner.install(element("gog", "1", "install"), CancellationToken::new()))
    }

    #[test]
    fn an_answer_maps_to_its_outcome() {
        assert_eq!(
            run_with(Ok(json!({ "status": "done" }))),
            RunOutcome::of(DmStatus::Done)
        );
        assert_eq!(
            run_with(Ok(json!({ "status": "abort" }))),
            RunOutcome::of(DmStatus::Abort)
        );
        assert_eq!(
            run_with(Err("gog_install:shutdown".into())),
            RunOutcome::of(DmStatus::Abort)
        );
        let error = run_with(Ok(json!({ "status": "error", "error": "disk full" })));
        assert_eq!(error.status, DmStatus::Error);
        assert_eq!(error.error.unwrap().message, "disk full");
        let rejected = run_with(Err("gog_install:already-running".into()));
        assert_eq!(
            rejected.error.unwrap(),
            RunError {
                message: "gog_install:already-running".into(),
                action: None,
                timed_out: false
            }
        );
        let silent = run_with(Err("legendary_info:idle-timeout".into()));
        assert!(silent.error.unwrap().timed_out);
    }

    #[test]
    fn a_cancelled_run_that_answers_a_failure_is_an_abort() {
        assert_eq!(
            outcome_of(Err("gog_install:failed".into()), true),
            RunOutcome::of(DmStatus::Abort)
        );
        assert_eq!(
            outcome_of(Ok(json!({ "status": "error" })), true),
            RunOutcome::of(DmStatus::Abort)
        );
        assert_eq!(
            outcome_of(Ok(json!({ "status": "done" })), true),
            RunOutcome::of(DmStatus::Done)
        );
    }

    #[test]
    fn a_gog_run_is_cancelled_by_its_app_name() {
        let scripted = Arc::new(Scripted::default());
        let runner = runner_over(&scripted);
        let outcome = block_paused(async {
            let cancel = CancellationToken::new();
            let run = tokio::spawn(runner.install(element("gog", "77", "install"), cancel.clone()));
            tokio::time::sleep(Duration::from_millis(10)).await;
            assert!(scripted.signals.lock().unwrap().is_empty());
            cancel.cancel();
            run.await.unwrap()
        });
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert_eq!(
            *scripted.signals.lock().unwrap(),
            vec![(Store::Gog, "77".to_owned())]
        );
    }

    #[test]
    fn a_run_cancelled_before_it_began_starts_nothing() {
        let scripted = Arc::new(Scripted::default());
        let runner = runner_over(&scripted);
        let cancel = CancellationToken::new();
        cancel.cancel();
        let outcome = block_paused(runner.update(element("gog", "77", "update"), cancel));
        assert_eq!(outcome, RunOutcome::of(DmStatus::Abort));
        assert!(scripted.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn abortable_is_whether_the_apps_id_is_held() {
        let scripted = Arc::new(Scripted::default());
        let runner = runner_over(&scripted);
        let element = element("gog", "77", "install");
        assert!(!runner.abortable(&element));
        scripted.held.store(true, Ordering::SeqCst);
        assert!(runner.abortable(&element));
    }

    #[test]
    fn a_runner_this_adapter_does_not_know_answers_an_error_and_starts_nothing() {
        let scripted = Arc::new(Scripted::default());
        let runner = runner_over(&scripted);
        let outcome =
            block_paused(runner.install(element("zoom", "z", "install"), CancellationToken::new()));
        assert_eq!(outcome.status, DmStatus::Error);
        assert_eq!(
            outcome.error.unwrap().message,
            "no download runner for 'zoom'"
        );
        assert!(scripted.calls.lock().unwrap().is_empty());
    }
}
