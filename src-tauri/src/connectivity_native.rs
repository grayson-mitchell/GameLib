//! The one connectivity owner (Phase 98, 98-09): probing, the retry countdown and the three renderer channels
//! (`get-connectivity-status`, `set-connectivity-online` and the renderer's `connectivity-changed` send).
//!
//! The decisions are `gamelib_app::connectivity::Monitor` (pure, pinned to goldens recorded from the TypeScript monitor). This file is
//! the courier the sidecar's `online_monitor.ts` used to be: it feeds the machine its events, runs every effect it asks for, and pushes
//! each change to the renderer. The `connectivityMirror` frame it also raises has no reader since 98.5-01: it is observed by the
//! sign-in owner's tap and dropped.
//!
//! **Rust shutdown contract.** Each probe round is one task holding a `gamelib_core::shutdown::global()` `Registrant` for exactly as long
//! as it is in flight; every task (round, countdown tick) watches `global().token()`, so exit never waits on a probe. Each request is
//! bounded by the 10 s probe timeout. A wait for the connection ([`ConnectivityOwner::run_once_when_online`]) holds one registrant,
//! takes its bound from the caller and ends on the token. Nothing here spawns a child process.
//!
//! T-98-24: the renderer's status is a hint, and only the three status words pass the manifest. A renderer claim is corrected by the next
//! probe or watch. T-98-26: the probes send nothing about the user; a probe error is logged as a fixed word, never with its URL.

use crate::native_router::{invalid_args, NativeCtx, NativeFuture, SendPayload};
use gamelib_app::connectivity::{
    ConnectivityPush, ConnectivityStatus, Effect, Event, LogLevel, Monitor, ProbeFailure,
    OFFLINE_WATCH_INTERVAL_MS, PROBE_URLS, SOURCE_RENDERER,
};
use gamelib_core::shutdown::Shutdown;
use gamelib_log::{Level, Prefix};
use gamelib_steambridge::head::connectivity::check_with_shutdown;
use gamelib_steambridge::head::prod::ProdConnectivity;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::Instant;

/// How long one probe request may take: the TypeScript's `timeout: 10000`.
pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// What a probe that ran past [`PROBE_TIMEOUT`] reports, in the place the TypeScript printed axios's `ECONNABORTED`.
const TIMEOUT_REASON: &str = "ECONNABORTED";
/// What a request that failed before any answer reports: a fixed word, never the transport's own text (which carries the URL).
const REQUEST_FAILED_REASON: &str = "request-failed";

/// The channel the renderer receives each change on, and the sidecar's mirror frame that carries the same payload.
const RENDERER_CHANNEL: &str = "connectivity-changed";
const MIRROR_FRAME: &str = "connectivityMirror";

/// One request of a probe round: the HTTP status it answered, or the reason word it failed with.
pub(crate) type ProbeFuture = Pin<Box<dyn Future<Output = Result<u16, String>> + Send>>;

/// The fresh offline check's answer: `Ok(offline)`, or `Err` for a check that broke (read as "not offline", logged).
pub(crate) type FreshFuture = Pin<Box<dyn Future<Output = Result<bool, String>> + Send>>;

/// What the owner reaches the network through: one HEAD request for the probe round, and the DNS check the offline watch runs.
/// The owner holds the bound and the race.
pub(crate) trait ProbePort: Send + Sync + 'static {
    fn head(&self, url: &str) -> ProbeFuture;
    /// The offline watch's fresh check (`gamelib_steambridge` `check_with_shutdown`, reason `periodic watch`): whether the machine looks
    /// offline right now. Holds its own shutdown registrant and ends on the token.
    fn fresh_check(&self, reason: &str, shutdown: &Shutdown) -> FreshFuture;
}

/// The reason the offline watch's fresh check logs (`Connectivity: fresh check (periodic watch) -> ...`), the TypeScript's word.
const WATCH_REASON: &str = "periodic watch";

/// What the owner tells the rest of the shell, so the effects are testable without an `AppHandle`.
pub(crate) trait Sinks: Send + Sync + 'static {
    /// One push to the renderer.
    fn emit_renderer(&self, channel: &str, args: Vec<Value>);
    /// One one-way frame: observed by the sign-in owner or dropped.
    fn send_sidecar(&self, channel: &str, args: Vec<Value>);
    /// The status moved: the sign-in owner, the engine's online flag and its download-queue and GOG edges.
    fn status_changed(&self, status: ConnectivityStatus);
    /// One log line, under the `Connection` prefix.
    fn log(&self, level: LogLevel, line: &str);
}

/// The send a renderer fired on one of the two connectivity send channels, validated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnectivitySend {
    /// `connectivity-changed`: the renderer's DOM `online` or `offline` event reports a status.
    Changed(ConnectivityStatus),
    /// `set-connectivity-online`: the renderer says a request just worked.
    SetOnline,
}

/// The state the one lock guards: the machine and the handles of the tasks it asked for.
struct State {
    monitor: Monitor,
    rounds: HashMap<u64, AbortHandle>,
    timers: HashMap<u64, AbortHandle>,
}

/// The connectivity owner.
pub(crate) struct ConnectivityOwner {
    state: Mutex<State>,
    probe: Arc<dyn ProbePort>,
    sinks: Arc<dyn Sinks>,
    shutdown: Shutdown,
    runtime: tokio::runtime::Handle,
    /// Whether the last status was `online`, for the waits.
    online: watch::Sender<bool>,
}

/// The answer of one probe round before it becomes an event.
enum RoundOutcome {
    Answered {
        host: String,
        status_code: u16,
        elapsed_ms: u64,
    },
    Failed(Vec<ProbeFailure>),
}

/// `new URL(url).host` for the four fixed probe URLs.
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest).to_string()
}

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Races the four probe URLs: the first answer (any HTTP status) wins, and the others are aborted when the set drops. When every request
/// fails the failures come back in [`PROBE_URLS`] order.
async fn race_probes(port: &dyn ProbePort) -> RoundOutcome {
    let mut set: JoinSet<(usize, Result<u16, String>, u64)> = JoinSet::new();
    for (index, url) in PROBE_URLS.iter().enumerate() {
        let request = port.head(url);
        set.spawn(async move {
            let started = Instant::now();
            let result = match tokio::time::timeout(PROBE_TIMEOUT, request).await {
                Ok(result) => result,
                Err(_) => Err(TIMEOUT_REASON.to_string()),
            };
            (index, result, elapsed_ms(started))
        });
    }
    let mut failures: Vec<Option<ProbeFailure>> = PROBE_URLS.iter().map(|_| None).collect();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((index, Ok(status_code), elapsed)) => {
                return RoundOutcome::Answered {
                    host: host_of(PROBE_URLS[index]),
                    status_code,
                    elapsed_ms: elapsed,
                };
            }
            Ok((index, Err(reason), elapsed)) => {
                failures[index] = Some(ProbeFailure {
                    host: host_of(PROBE_URLS[index]),
                    reason,
                    elapsed_ms: elapsed,
                });
            }
            // A request task that panicked answers nothing: it counts as failed, with no detail to print.
            Err(_) => {}
        }
    }
    RoundOutcome::Failed(failures.into_iter().flatten().collect())
}

impl ConnectivityOwner {
    pub(crate) fn new(
        epoch: String,
        probe: Arc<dyn ProbePort>,
        sinks: Arc<dyn Sinks>,
        shutdown: Shutdown,
        runtime: tokio::runtime::Handle,
    ) -> Arc<ConnectivityOwner> {
        Arc::new(ConnectivityOwner {
            state: Mutex::new(State {
                monitor: Monitor::new(epoch),
                rounds: HashMap::new(),
                timers: HashMap::new(),
            }),
            probe,
            sinks,
            shutdown,
            runtime,
            online: watch::Sender::new(false),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts the monitor: the first status is `check-online` and the first round decides, and the offline watch begins its beat (the first
    /// one a full interval from now). Returns at once.
    pub(crate) fn start(self: &Arc<Self>) {
        self.handle(Event::Start);
        let this = Arc::clone(self);
        let token = self.shutdown.token();
        let period = Duration::from_millis(OFFLINE_WATCH_INTERVAL_MS);
        self.runtime.spawn(async move {
            let mut beat = tokio::time::interval_at(Instant::now() + period, period);
            // A beat the runtime missed is not made up: the machine ignores a tick while a check is still running anyway.
            beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = token.cancelled() => return,
                    _ = beat.tick() => this.handle(Event::WatchTick),
                }
            }
        });
    }

    /// A fresh check from outside (the TypeScript `connectivityNow` found the machine offline while the monitor said online): the machine
    /// hands the decision back to the probe loop, and ignores it unless the status is `online`.
    pub(crate) fn recheck(self: &Arc<Self>, reason: &str, finding: &str) {
        self.handle(Event::Recheck {
            reason: reason.to_string(),
            finding: finding.to_string(),
        });
    }

    /// What `get-connectivity-status` answers: the last push.
    pub(crate) fn snapshot(&self) -> ConnectivityPush {
        self.lock().monitor.snapshot()
    }

    /// A renderer status claim: `connectivity-changed` carries the word, `set-connectivity-online` is `online`.
    pub(crate) fn set_status_from_renderer(self: &Arc<Self>, status: ConnectivityStatus) {
        self.handle(Event::SetStatus {
            status,
            source: Some(SOURCE_RENDERER.to_string()),
        });
    }

    /// Runs `work` once the status is `online`: at once when it already is, otherwise at the next change to it (the TypeScript's
    /// `runOnceWhenOnline`). Returns at once.
    ///
    /// The wait is bounded: after `bound` one line is logged and `work` is dropped, and the shutdown token drops it too. A registrant
    /// named `name` is held from this call until the wait ends or `work` returns. `work` runs on a plain thread of its own, so it may
    /// call a crate port (`dispatch_sync` refuses under a runtime context).
    pub(crate) fn run_once_when_online(
        self: &Arc<Self>,
        name: &'static str,
        bound: Duration,
        work: impl FnOnce() + Send + 'static,
    ) {
        let registrant = self.shutdown.register(name);
        let token = self.shutdown.token();
        let mut online = self.online.subscribe();
        let sinks = Arc::clone(&self.sinks);
        self.runtime.spawn(async move {
            let seen = tokio::select! {
                biased;
                _ = token.cancelled() => return,
                seen = tokio::time::timeout(bound, online.wait_for(|online| *online)) => {
                    // `Ok(false)` is an owner that is gone: no status can change any more.
                    seen.map(|changed| changed.is_ok())
                }
            };
            match seen {
                Ok(true) => {
                    let spawned = thread::Builder::new()
                        .name(name.to_string())
                        .spawn(move || {
                            let _held = registrant;
                            // A panic in the work ends this thread only.
                            let _ = catch_unwind(AssertUnwindSafe(work));
                        });
                    if spawned.is_err() {
                        sinks.log(
                            LogLevel::Error,
                            &format!("Connectivity: no thread for {name}, it was not run"),
                        );
                    }
                }
                Ok(false) => {}
                Err(_) => sinks.log(
                    LogLevel::Info,
                    &format!(
                        "Connectivity: still not online after {} s, {name} was not run",
                        bound.as_secs()
                    ),
                ),
            }
        });
    }

    /// Feeds the machine one event and runs every effect it asks for, in order, under the one lock so two events never interleave their
    /// pushes. No effect calls back into the owner synchronously: tasks are spawned, never run inline.
    pub(crate) fn handle(self: &Arc<Self>, event: Event) {
        let mut state = self.lock();
        if let Event::RoundAnswered { round, .. } | Event::RoundFailed { round, .. } = &event {
            state.rounds.remove(round);
        }
        if let Event::RetryTick { timer } = &event {
            state.timers.remove(timer);
        }
        let effects = state.monitor.handle(event);
        for effect in effects {
            self.run_effect(&mut state, effect);
        }
    }

    fn run_effect(self: &Arc<Self>, state: &mut State, effect: Effect) {
        match effect {
            Effect::Publish(push) => {
                // A push is plain data; a serialisation failure cannot happen for these fields and would only drop the push.
                if let Ok(value) = serde_json::to_value(&push) {
                    self.sinks
                        .emit_renderer(RENDERER_CHANNEL, vec![value.clone()]);
                    self.sinks.send_sidecar(MIRROR_FRAME, vec![value]);
                }
            }
            Effect::StartRound { round } => {
                let this = Arc::clone(self);
                let task = self
                    .runtime
                    .spawn(async move { this.run_round(round).await });
                state.rounds.insert(round, task.abort_handle());
            }
            Effect::CancelRound { round } => {
                if let Some(task) = state.rounds.remove(&round) {
                    task.abort();
                }
            }
            Effect::ScheduleRetryTick { timer, after_ms } => {
                let this = Arc::clone(self);
                let token = self.shutdown.token();
                let task = self.runtime.spawn(async move {
                    tokio::select! {
                        _ = token.cancelled() => {}
                        _ = tokio::time::sleep(Duration::from_millis(after_ms)) => {
                            this.handle(Event::RetryTick { timer });
                        }
                    }
                });
                state.timers.insert(timer, task.abort_handle());
            }
            Effect::CancelRetryTick { timer } => {
                if let Some(task) = state.timers.remove(&timer) {
                    task.abort();
                }
            }
            Effect::StartFreshCheck => {
                // The check runs in its own task so a panic inside it is seen here as a failed check, never a watch that stays in flight.
                let this = Arc::clone(self);
                let token = self.shutdown.token();
                self.runtime.spawn(async move {
                    let check = this.runtime.spawn({
                        let port = Arc::clone(&this.probe);
                        let shutdown = this.shutdown.clone();
                        async move { port.fresh_check(WATCH_REASON, &shutdown).await }
                    });
                    let event = tokio::select! {
                        _ = token.cancelled() => return,
                        joined = check => match joined {
                            Ok(Ok(offline)) => Event::FreshCheckDone { offline },
                            Ok(Err(error)) => Event::FreshCheckFailed { error },
                            Err(error) => Event::FreshCheckFailed { error: error.to_string() },
                        },
                    };
                    this.handle(event);
                });
            }
            Effect::StatusChanged(status) => {
                self.online
                    .send_replace(status == ConnectivityStatus::Online);
                self.sinks.status_changed(status);
            }
            Effect::Log { level, line } => self.sinks.log(level, &line),
        }
    }

    /// One probe round: holds a registrant while it is in flight and ends on the shutdown token.
    async fn run_round(self: Arc<Self>, round: u64) {
        let registrant = self.shutdown.register("connectivity-round");
        let token = self.shutdown.token();
        let outcome = tokio::select! {
            _ = token.cancelled() => return,
            outcome = race_probes(&*self.probe) => outcome,
        };
        drop(registrant);
        let event = match outcome {
            RoundOutcome::Answered {
                host,
                status_code,
                elapsed_ms,
            } => Event::RoundAnswered {
                round,
                host,
                status_code,
                elapsed_ms,
            },
            RoundOutcome::Failed(failures) => Event::RoundFailed { round, failures },
        };
        self.handle(event);
    }
}

// ---- the process-wide owner and its production ports -------------------------------------------------------------------------

static OWNER: OnceLock<Arc<ConnectivityOwner>> = OnceLock::new();

/// The installed owner, once [`start_connectivity`] ran.
pub(crate) fn owner() -> Option<&'static Arc<ConnectivityOwner>> {
    OWNER.get()
}

/// The production probe: a HEAD over the shell's reqwest, built on first use so the TLS provider (installed in `run_setup`) is in place.
/// Redirects are not followed (a redirect is an answer), and a request that answers with any status counts.
struct ReqwestProbe {
    client: OnceLock<Result<reqwest::Client, String>>,
    /// The fresh check's ports: the interfaces, the DNS lookups and the engine context's online flag.
    fresh: Arc<ProdConnectivity>,
}

impl ReqwestProbe {
    fn new() -> ReqwestProbe {
        ReqwestProbe {
            client: OnceLock::new(),
            fresh: Arc::new(ProdConnectivity::new(|| {
                crate::engine_dispatch::engine_ctx().cloned()
            })),
        }
    }
}

impl ProbePort for ReqwestProbe {
    fn fresh_check(&self, reason: &str, shutdown: &Shutdown) -> FreshFuture {
        let port = Arc::clone(&self.fresh);
        let reason = reason.to_string();
        let shutdown = shutdown.clone();
        Box::pin(async move {
            Ok(check_with_shutdown(&*port, &reason, &shutdown)
                .await
                .offline)
        })
    }

    fn head(&self, url: &str) -> ProbeFuture {
        let client = self
            .client
            .get_or_init(|| {
                reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(PROBE_TIMEOUT)
                    .build()
                    .map_err(|e| e.to_string())
            })
            .clone();
        let url = url.to_string();
        Box::pin(async move {
            let client = client.map_err(|_| REQUEST_FAILED_REASON.to_string())?;
            match client
                .head(&url)
                .header(reqwest::header::CACHE_CONTROL, "no-cache")
                .send()
                .await
            {
                Ok(response) => Ok(response.status().as_u16()),
                Err(error) if error.is_timeout() => Err(TIMEOUT_REASON.to_string()),
                Err(_) => Err(REQUEST_FAILED_REASON.to_string()),
            }
        })
    }
}

/// The engine's three words for the monitor's state: only `check-online` (not yet probed) is unknown, never offline.
fn engine_word(status: ConnectivityStatus) -> &'static str {
    match status {
        ConnectivityStatus::Online => "online",
        ConnectivityStatus::Offline => "offline",
        ConnectivityStatus::CheckOnline => "unknown",
    }
}

/// The engine edge's work for one status: sets the engine's online flag (which also drives the download queue's pause and resume and the
/// GOG online legs). A failure is logged as a fixed line; the engine keeps its last value, which the next change corrects (T-87-75).
fn set_engine_online(status: ConnectivityStatus) {
    let word = json!({ "status": engine_word(status) });
    if crate::engine_dispatch::rpc_engine_set_online(&[word]).is_err() {
        gamelib_log::log(
            Prefix::Connection,
            Level::Warning,
            "Connectivity: the engine's online flag could not be set",
        );
    }
}

/// The ordered hand-off from the owner's tasks to the engine's online flag (CR-01).
///
/// `rpc_engine_set_online` drives `gamelib_engine::dispatch_sync`, which answers `engine_set_online:wrong-thread` and does nothing when a
/// tokio runtime context is current. Every probe-driven status change reaches [`Sinks::status_changed`] from a task on the runtime, so the
/// call cannot run there. One dedicated plain `std` thread owns it instead: the sink sends each status down an `mpsc` channel (a single
/// consumer keeps the changes in the order the owner made them) and returns at once, so the owner's lock is never held across the engine
/// call.
///
/// **Rust shutdown contract.** The thread holds a `gamelib_core::shutdown::global()` registrant (`connectivity-engine-edge`) for exactly
/// the one item it is applying, so exit waits for an edge in flight and never for an idle thread. An item dequeued after the token is
/// cancelled is dropped: the engine is shutting down. The work per item is the engine's local flag plus two in-process hooks, no wait.
struct EngineEdge {
    tx: Option<mpsc::Sender<ConnectivityStatus>>,
}

impl EngineEdge {
    /// Starts the thread; `apply` runs once per status, in order, on that thread. A thread that cannot start leaves an edge that logs and
    /// drops each status (the next change corrects the flag).
    fn start(
        shutdown: Shutdown,
        apply: impl Fn(ConnectivityStatus) + Send + 'static,
    ) -> EngineEdge {
        let (tx, rx) = mpsc::channel::<ConnectivityStatus>();
        let spawned = thread::Builder::new()
            .name("connectivity-engine-edge".to_string())
            .spawn(move || {
                let token = shutdown.token();
                while let Ok(status) = rx.recv() {
                    if token.is_cancelled() {
                        continue;
                    }
                    let _held = shutdown.register("connectivity-engine-edge");
                    // A panic in the edge ends this item, not the thread: the next change still reaches the engine.
                    let _ = catch_unwind(AssertUnwindSafe(|| apply(status)));
                }
            });
        EngineEdge {
            tx: spawned.is_ok().then_some(tx),
        }
    }

    fn send(&self, status: ConnectivityStatus) {
        let sent = matches!(&self.tx, Some(tx) if tx.send(status).is_ok());
        if !sent {
            gamelib_log::log(
                Prefix::Connection,
                Level::Warning,
                "Connectivity: the engine's online flag could not be set",
            );
        }
    }
}

/// The production sinks: the renderer through the shell's emitter, the sidecar through its frame writer, and the in-process listeners.
struct ShellSinks {
    emitter: Arc<dyn gamelib_core::emitter::FrontendEmitter>,
    edge: EngineEdge,
}

impl Sinks for ShellSinks {
    fn emit_renderer(&self, channel: &str, args: Vec<Value>) {
        self.emitter.emit(channel, args);
    }

    fn send_sidecar(&self, channel: &str, args: Vec<Value>) {
        crate::engine_dispatch::send_frame_to_sidecar(channel, args);
    }

    fn status_changed(&self, status: ConnectivityStatus) {
        // The sign-in owner starts a pass on a non-online to online edge (92.3-14); it is in process and takes no engine call, so it stays
        // inline. The engine flag (the download queue's pause and resume, the GOG online legs) goes to the edge thread (CR-01).
        crate::signin_dispatch::observe_connectivity(status.as_str());
        self.edge.send(status);
    }

    fn log(&self, level: LogLevel, line: &str) {
        let level = match level {
            LogLevel::Info => Level::Info,
            LogLevel::Error => Level::Error,
        };
        gamelib_log::log(Prefix::Connection, level, line);
    }
}

/// Builds the one owner over the production ports and starts it. Called once from `run_setup`, after the engine, the download queue
/// and the sign-in owner exist (their edges are called in process) and before the sidecar is spawned. Starts one round and returns at
/// once; a second call keeps the first owner.
pub(crate) fn start_connectivity(app: &tauri::AppHandle) {
    let epoch = {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        format!("{nanos:x}-{:x}", std::process::id())
    };
    let sinks = Arc::new(ShellSinks {
        emitter: Arc::new(crate::steampoll_dispatch::TauriFrontendEmitter(app.clone())),
        edge: EngineEdge::start(gamelib_core::shutdown::global().clone(), set_engine_online),
    });
    let runtime = tauri::async_runtime::handle().inner().clone();
    let owner = ConnectivityOwner::new(
        epoch,
        Arc::new(ReqwestProbe::new()),
        sinks,
        gamelib_core::shutdown::global().clone(),
        runtime,
    );
    if OWNER.set(Arc::clone(&owner)).is_ok() {
        owner.start();
    }
}

// ---- the renderer channels ---------------------------------------------------------------------------------------------------

/// Validate the args of a `connectivity-changed` send: one of the three status words.
pub(crate) fn parse_connectivity_changed(args: &[Value]) -> Result<SendPayload, &'static str> {
    let [Value::String(word)] = args else {
        return Err("bad-args");
    };
    let status = match word.as_str() {
        "online" => ConnectivityStatus::Online,
        "offline" => ConnectivityStatus::Offline,
        "check-online" => ConnectivityStatus::CheckOnline,
        _ => return Err("invalid_value"),
    };
    Ok(SendPayload::Connectivity(ConnectivitySend::Changed(status)))
}

/// Validate the args of a `set-connectivity-online` send: none.
pub(crate) fn parse_set_connectivity_online(args: &[Value]) -> Result<SendPayload, &'static str> {
    if args.is_empty() {
        Ok(SendPayload::Connectivity(ConnectivitySend::SetOnline))
    } else {
        Err("too_big")
    }
}

/// Runs one validated connectivity send on its slice worker.
pub(crate) fn run_send(send: ConnectivitySend) -> Result<(), String> {
    let Some(owner) = owner() else {
        return Err("connectivity: the monitor is not running".to_string());
    };
    run_send_on(owner, send);
    Ok(())
}

fn run_send_on(owner: &Arc<ConnectivityOwner>, send: ConnectivitySend) {
    match send {
        ConnectivitySend::Changed(status) => owner.set_status_from_renderer(status),
        ConnectivitySend::SetOnline => owner.set_status_from_renderer(ConnectivityStatus::Online),
    }
}

/// `get-connectivity-status` (invoke, slice `app-shell`): the last push, `{ status, retryIn, epoch, seq }`.
pub(crate) fn get_connectivity_status(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        if !args.is_empty() {
            return Err(invalid_args(
                "get-connectivity-status",
                &["(args)"],
                &["too_big"],
            ));
        }
        let owner = owner().ok_or_else(|| "connectivity:not-ready".to_string())?;
        serde_json::to_value(owner.snapshot()).map_err(|e| e.to_string())
    })
}

/// The longest a `connectivity_recheck` argument may be: the two words the TypeScript sends are a launch reason (`launch <appId>`) and a source
/// name (`dns-failed`), both short.
const RECHECK_ARG_MAX: usize = 128;

/// `RUST_CONNECTIVITY_RECHECK`: `[reason, finding]`, two bounded strings, from the sidecar's `connectivityNow` through the mirror's
/// `recheckConnectivity`. Feeds [`Event::Recheck`]; the machine ignores it unless the status is `online`. Answers `null`.
pub(crate) fn rpc_connectivity_recheck(args: &[Value]) -> Result<Value, String> {
    let (reason, finding) = match args {
        [Value::String(reason), Value::String(finding)]
            if !reason.is_empty()
                && reason.len() <= RECHECK_ARG_MAX
                && !finding.is_empty()
                && finding.len() <= RECHECK_ARG_MAX =>
        {
            (reason, finding)
        }
        _ => return Err("connectivity_recheck:bad-args".to_string()),
    };
    let owner = owner().ok_or_else(|| "connectivity_recheck:not-ready".to_string())?;
    owner.recheck(reason, finding);
    Ok(Value::Null)
}

/// `RUST_CONNECTIVITY_STATUS`: the sidecar mirror's boot seed, the same snapshot. Takes no argument.
pub(crate) fn rpc_connectivity_status(args: &[Value]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err("connectivity_status:bad-args".to_string());
    }
    let owner = owner().ok_or_else(|| "connectivity_status:not-ready".to_string())?;
    serde_json::to_value(owner.snapshot()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_router::NativeHost;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// What a scripted request does.
    #[derive(Clone)]
    enum Script {
        Answer(u16),
        Fail(&'static str),
        Hang,
    }

    /// What the scripted fresh check answers.
    #[derive(Clone)]
    enum Fresh {
        Offline(bool),
        Broken(&'static str),
        Slow(u64),
        Panics,
    }

    /// A probe port that answers every URL from a script and counts the requests it was handed.
    struct Scripted {
        script: Mutex<Script>,
        requests: AtomicUsize,
        fresh: Mutex<Fresh>,
        fresh_reasons: Mutex<Vec<String>>,
    }

    impl Scripted {
        fn new(script: Script) -> Arc<Scripted> {
            Arc::new(Scripted {
                script: Mutex::new(script),
                requests: AtomicUsize::new(0),
                fresh: Mutex::new(Fresh::Offline(false)),
                fresh_reasons: Mutex::new(Vec::new()),
            })
        }

        fn set_fresh(&self, fresh: Fresh) {
            *self.fresh.lock().unwrap() = fresh;
        }

        fn fresh_checks(&self) -> usize {
            self.fresh_reasons.lock().unwrap().len()
        }

        fn set(&self, script: Script) {
            *self.script.lock().unwrap() = script;
        }
    }

    impl ProbePort for Scripted {
        fn fresh_check(&self, reason: &str, shutdown: &Shutdown) -> FreshFuture {
            self.fresh_reasons.lock().unwrap().push(reason.to_string());
            let answer = self.fresh.lock().unwrap().clone();
            // The real check holds a registrant while it runs; the scripted one does too, so a test sees what a check in flight holds.
            let registrant = shutdown.register("steambridge-connectivity");
            Box::pin(async move {
                let _held = registrant;
                match answer {
                    Fresh::Offline(offline) => Ok(offline),
                    Fresh::Broken(error) => Err(error.to_string()),
                    Fresh::Slow(ms) => {
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                        Ok(true)
                    }
                    Fresh::Panics => panic!("the check broke"),
                }
            })
        }

        fn head(&self, _url: &str) -> ProbeFuture {
            self.requests.fetch_add(1, Ordering::SeqCst);
            let script = self.script.lock().unwrap().clone();
            Box::pin(async move {
                match script {
                    Script::Answer(code) => Ok(code),
                    Script::Fail(reason) => Err(reason.to_string()),
                    Script::Hang => std::future::pending().await,
                }
            })
        }
    }

    /// Every effect the owner sent out, in order.
    #[derive(Debug, Clone, PartialEq)]
    enum Out {
        Renderer(String, Vec<Value>),
        Sidecar(String, Vec<Value>),
        Changed(ConnectivityStatus),
        Log(String),
    }

    #[derive(Default)]
    struct Recording {
        out: Mutex<Vec<Out>>,
    }

    impl Recording {
        fn all(&self) -> Vec<Out> {
            self.out.lock().unwrap().clone()
        }

        fn pushes(&self) -> Vec<Value> {
            self.all()
                .into_iter()
                .filter_map(|o| match o {
                    Out::Renderer(_, mut args) => args.pop(),
                    _ => None,
                })
                .collect()
        }

        fn changes(&self) -> Vec<ConnectivityStatus> {
            self.all()
                .into_iter()
                .filter_map(|o| match o {
                    Out::Changed(s) => Some(s),
                    _ => None,
                })
                .collect()
        }

        fn logs(&self) -> Vec<String> {
            self.all()
                .into_iter()
                .filter_map(|o| match o {
                    Out::Log(line) => Some(line),
                    _ => None,
                })
                .collect()
        }
    }

    impl Sinks for Recording {
        fn emit_renderer(&self, channel: &str, args: Vec<Value>) {
            self.out
                .lock()
                .unwrap()
                .push(Out::Renderer(channel.to_string(), args));
        }
        fn send_sidecar(&self, channel: &str, args: Vec<Value>) {
            self.out
                .lock()
                .unwrap()
                .push(Out::Sidecar(channel.to_string(), args));
        }
        fn status_changed(&self, status: ConnectivityStatus) {
            self.out.lock().unwrap().push(Out::Changed(status));
        }
        fn log(&self, _level: LogLevel, line: &str) {
            self.out.lock().unwrap().push(Out::Log(line.to_string()));
        }
    }

    struct Rig {
        owner: Arc<ConnectivityOwner>,
        port: Arc<Scripted>,
        rec: Arc<Recording>,
        shutdown: Shutdown,
    }

    fn rig(script: Script) -> Rig {
        let port = Scripted::new(script);
        let rec = Arc::new(Recording::default());
        let shutdown = Shutdown::new();
        let owner = ConnectivityOwner::new(
            "epoch-test".to_string(),
            port.clone(),
            rec.clone(),
            shutdown.clone(),
            tokio::runtime::Handle::current(),
        );
        Rig {
            owner,
            port,
            rec,
            shutdown,
        }
    }

    /// Lets the spawned tasks run up to their next wait without moving the paused clock.
    async fn settle() {
        for _ in 0..32 {
            tokio::task::yield_now().await;
        }
    }

    async fn advance(ms: u64) {
        tokio::time::advance(Duration::from_millis(ms)).await;
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_first_round_answered_goes_online_and_reaches_every_listener() {
        let rig = rig(Script::Answer(403));
        rig.owner.start();
        settle().await;

        let pushes = rig.rec.pushes();
        let words: Vec<(&str, u64)> = pushes
            .iter()
            .map(|p| (p["status"].as_str().unwrap(), p["seq"].as_u64().unwrap()))
            .collect();
        assert_eq!(words, vec![("check-online", 1), ("online", 2)]);
        assert_eq!(pushes[1]["epoch"], "epoch-test");
        assert_eq!(pushes[1]["retryIn"], 0);
        // The sign-in owner and the engine see every change, in order.
        assert_eq!(
            rig.rec.changes(),
            vec![ConnectivityStatus::CheckOnline, ConnectivityStatus::Online]
        );
        // The sidecar's mirror frame carries the very payload the renderer got, on the same two pushes.
        let frames: Vec<Value> = rig
            .rec
            .all()
            .into_iter()
            .filter_map(|o| match o {
                Out::Sidecar(channel, mut args) => {
                    assert_eq!(channel, "connectivityMirror");
                    args.pop()
                }
                _ => None,
            })
            .collect();
        assert_eq!(frames, pushes);
        // The answer is logged with the TypeScript's wording; a status of any HTTP code counts.
        assert!(rig
            .rec
            .logs()
            .iter()
            .any(|l| l.starts_with("Connectivity probe answered by ") && l.contains("(HTTP 403,")));
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_get_status_answers_the_last_push() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        let snapshot = serde_json::to_value(rig.owner.snapshot()).unwrap();
        assert_eq!(Some(&snapshot), rig.rec.pushes().last());
        assert_eq!(snapshot["status"], "online");
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_renderer_claims_move_the_status_with_the_renderer_source() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;

        run_send_on(
            &rig.owner,
            ConnectivitySend::Changed(ConnectivityStatus::Offline),
        );
        assert_eq!(rig.owner.snapshot().status, ConnectivityStatus::Offline);
        assert!(rig
            .rec
            .logs()
            .contains(&"Connectivity: offline (from renderer)".to_string()));

        run_send_on(&rig.owner, ConnectivitySend::SetOnline);
        assert_eq!(rig.owner.snapshot().status, ConnectivityStatus::Online);
        assert!(rig
            .rec
            .logs()
            .contains(&"Connectivity: online (from renderer)".to_string()));
    }

    #[test]
    fn connectivity_native_the_manifest_words_are_the_only_ones_accepted() {
        for word in ["online", "offline", "check-online"] {
            assert!(matches!(
                parse_connectivity_changed(&[json!(word)]),
                Ok(SendPayload::Connectivity(ConnectivitySend::Changed(_)))
            ));
        }
        for bad in [
            vec![],
            vec![json!("bogus")],
            vec![json!("Online")],
            vec![json!("")],
            vec![json!(1)],
            vec![json!(null)],
            vec![json!("online"), json!("offline")],
        ] {
            assert!(parse_connectivity_changed(&bad).is_err(), "{bad:?}");
        }
        assert!(parse_set_connectivity_online(&[]).is_ok());
        assert!(parse_set_connectivity_online(&[json!("x")]).is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_failed_round_counts_down_five_seconds_then_probes_again() {
        let rig = rig(Script::Fail("ENOTFOUND"));
        rig.owner.start();
        settle().await;
        let retry_ins = |rec: &Recording| -> Vec<u64> {
            rec.pushes()
                .iter()
                .map(|p| p["retryIn"].as_u64().unwrap())
                .collect()
        };
        // check-online (0), then the failed round starts the 5 s countdown.
        assert_eq!(retry_ins(&rig.rec), vec![0, 5]);
        assert_eq!(rig.port.requests.load(Ordering::SeqCst), 4);
        assert!(rig.rec.logs().iter().any(|l| l
            .starts_with("Connectivity probe failed on every host (github.com: ENOTFOUND after ")));

        for _ in 0..5 {
            advance(1000).await;
        }
        // The countdown ended at zero: a second round of four requests started, and its failure waits ten seconds this time.
        assert_eq!(retry_ins(&rig.rec), vec![0, 5, 4, 3, 2, 1, 0, 10]);
        assert_eq!(rig.port.requests.load(Ordering::SeqCst), 8);

        // The network comes back: the next round that runs reaches online and stops the countdown.
        rig.port.set(Script::Answer(200));
        for _ in 0..10 {
            advance(1000).await;
        }
        assert_eq!(rig.owner.snapshot().status, ConnectivityStatus::Online);
        let after = rig.rec.pushes().len();
        advance(60_000).await;
        assert_eq!(rig.rec.pushes().len(), after, "online stops the countdown");
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_request_past_ten_seconds_is_a_timeout_failure() {
        let rig = rig(Script::Hang);
        rig.owner.start();
        settle().await;
        advance(9_999).await;
        assert_eq!(rig.owner.snapshot().retry_in, 0);
        advance(1).await;
        assert_eq!(rig.owner.snapshot().retry_in, 5);
        assert!(rig
            .rec
            .logs()
            .iter()
            .any(|l| l.contains("github.com: ECONNABORTED after 10000ms")));
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_cancelled_round_late_answer_is_ignored() {
        let rig = rig(Script::Hang);
        rig.owner.start();
        settle().await;
        // The renderer moves the status while the round hangs: that round belongs to the previous status.
        run_send_on(&rig.owner, ConnectivitySend::SetOnline);
        let pushes = rig.rec.pushes().len();
        advance(60_000).await;
        assert_eq!(rig.rec.pushes().len(), pushes);
        assert_eq!(rig.owner.snapshot().status, ConnectivityStatus::Online);
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_shutdown_stops_a_round_and_releases_its_registrant() {
        let rig = rig(Script::Hang);
        rig.owner.start();
        settle().await;
        // The round is in flight: it holds one registrant (drain cancels the token and reports who is still held; this thread is blocked
        // meanwhile, so the round cannot have let go yet).
        assert_eq!(
            rig.shutdown.drain(Duration::from_millis(1)),
            vec!["connectivity-round"]
        );
        settle().await;
        assert!(
            rig.shutdown.drain(Duration::from_millis(1)).is_empty(),
            "the token ended the round and its registrant is released"
        );
        // No countdown ever starts after the token: the round never reported.
        advance(60_000).await;
        assert_eq!(rig.owner.snapshot().retry_in, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_shutdown_stops_the_countdown_timer() {
        let rig = rig(Script::Fail("ENOTFOUND"));
        rig.owner.start();
        settle().await;
        assert_eq!(rig.owner.snapshot().retry_in, 5);
        rig.shutdown.token().cancel();
        advance(30_000).await;
        assert_eq!(
            rig.owner.snapshot().retry_in,
            5,
            "no tick fires after the token"
        );
    }

    fn statuses(rig: &Rig) -> Vec<String> {
        rig.rec
            .pushes()
            .iter()
            .map(|p| p["status"].as_str().unwrap().to_string())
            .collect()
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_the_watch_checks_an_online_status_every_fifteen_seconds() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        assert_eq!(statuses(&rig), vec!["check-online", "online"]);
        advance(14_999).await;
        assert_eq!(
            rig.port.fresh_checks(),
            0,
            "the first beat is a full interval away"
        );
        advance(1).await;
        assert_eq!(rig.port.fresh_checks(), 1);
        advance(15_000).await;
        assert_eq!(rig.port.fresh_checks(), 2);
        assert_eq!(
            *rig.port.fresh_reasons.lock().unwrap(),
            vec!["periodic watch", "periodic watch"]
        );
        // An online answer changes nothing.
        assert_eq!(statuses(&rig), vec!["check-online", "online"]);
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_watch_that_finds_offline_hands_the_status_back_to_the_probe_loop(
    ) {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        rig.port.set_fresh(Fresh::Offline(true));
        // The next round must not answer, so the flip stays visible.
        rig.port.set(Script::Hang);
        advance(15_000).await;
        assert_eq!(
            statuses(&rig),
            vec!["check-online", "online", "check-online"]
        );
        assert!(rig
            .rec
            .logs()
            .contains(&"Connectivity: check-online (periodic check found offline)".to_string()));
        // The status is no longer online, so the beat checks nothing more.
        advance(30_000).await;
        assert_eq!(rig.port.fresh_checks(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_beat_while_a_check_runs_starts_no_second_one() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        rig.port.set_fresh(Fresh::Slow(20_000));
        rig.port.set(Script::Hang);
        advance(15_000).await;
        assert_eq!(rig.port.fresh_checks(), 1);
        // The beat at 30 s lands while the 20 s check (started at 15 s) is still running.
        advance(15_000).await;
        assert_eq!(
            rig.port.fresh_checks(),
            1,
            "the machine ignores a beat in flight"
        );
        advance(5_000).await;
        assert_eq!(
            statuses(&rig).last().unwrap(),
            "check-online",
            "the slow check's answer lands"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_the_watch_checks_nothing_while_the_status_is_not_online() {
        let rig = rig(Script::Hang);
        rig.owner.start();
        settle().await;
        advance(60_000).await;
        assert_eq!(rig.port.fresh_checks(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_broken_check_fails_open_and_the_watch_goes_on() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        rig.port.set_fresh(Fresh::Broken("resolver gone"));
        advance(15_000).await;
        assert_eq!(
            statuses(&rig),
            vec!["check-online", "online"],
            "a broken check never reads as offline"
        );
        assert!(rig
            .rec
            .logs()
            .contains(&"Connectivity: periodic check failed: resolver gone".to_string()));
        advance(15_000).await;
        assert_eq!(rig.port.fresh_checks(), 2, "the next beat checks again");
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_check_that_panics_counts_as_failed_and_the_watch_goes_on() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        rig.port.set_fresh(Fresh::Panics);
        advance(15_000).await;
        assert_eq!(statuses(&rig), vec!["check-online", "online"]);
        assert!(rig
            .rec
            .logs()
            .iter()
            .any(|l| l.starts_with("Connectivity: periodic check failed:")));
        advance(15_000).await;
        assert_eq!(
            rig.port.fresh_checks(),
            2,
            "a panicked check does not leave the watch in flight"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_shutdown_stops_the_watch() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        rig.shutdown.token().cancel();
        advance(60_000).await;
        assert_eq!(rig.port.fresh_checks(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_recheck_moves_an_online_status_back_to_check_online() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        rig.port.set(Script::Hang);
        rig.owner.recheck("launch 730", "dns-failed");
        settle().await;
        assert_eq!(
            statuses(&rig),
            vec!["check-online", "online", "check-online"]
        );
        assert!(rig.rec.logs().contains(
            &"Connectivity: check-online (fresh check at launch 730 found dns-failed)".to_string()
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_a_recheck_is_ignored_unless_the_status_is_online() {
        let rig = rig(Script::Hang);
        rig.owner.start();
        settle().await;
        rig.owner.recheck("launch 730", "dns-failed");
        settle().await;
        assert_eq!(statuses(&rig), vec!["check-online"]);
        // Offline is not moved either: nothing would ever leave it but the probe loop.
        rig.owner
            .set_status_from_renderer(ConnectivityStatus::Offline);
        settle().await;
        rig.owner.recheck("launch 730", "dns-failed");
        settle().await;
        assert_eq!(statuses(&rig), vec!["check-online", "offline"]);
    }

    #[test]
    fn connectivity_native_the_recheck_arm_takes_two_bounded_strings() {
        let long = "x".repeat(RECHECK_ARG_MAX + 1);
        for bad in [
            vec![],
            vec![json!("launch 1")],
            vec![json!("launch 1"), json!("dns-failed"), json!("extra")],
            vec![json!("launch 1"), json!(3)],
            vec![json!(null), json!("dns-failed")],
            vec![json!(""), json!("dns-failed")],
            vec![json!("launch 1"), json!("")],
            vec![json!(long), json!("dns-failed")],
            vec![json!("launch 1"), json!(long)],
        ] {
            assert_eq!(
                rpc_connectivity_recheck(&bad),
                Err("connectivity_recheck:bad-args".to_string()),
                "{bad:?}"
            );
        }
        // Well formed, but no owner is installed in this binary's other tests.
        assert_eq!(
            rpc_connectivity_recheck(&[json!("launch 1"), json!("dns-failed")]),
            Err("connectivity_recheck:not-ready".to_string())
        );
    }

    #[test]
    fn connectivity_native_host_names_and_engine_words_agree_with_the_typescript() {
        assert_eq!(host_of("https://github.com"), "github.com");
        assert_eq!(host_of("https://cloudflare-dns.com/"), "cloudflare-dns.com");
        assert_eq!(engine_word(ConnectivityStatus::CheckOnline), "unknown");
        assert_eq!(engine_word(ConnectivityStatus::Online), "online");
        assert_eq!(engine_word(ConnectivityStatus::Offline), "offline");
    }

    /// Collects what the edge thread was handed and whether a tokio runtime context was current when it ran (CR-01).
    #[derive(Default)]
    struct EdgeLog {
        seen: Mutex<Vec<(ConnectivityStatus, bool)>>,
    }

    impl EdgeLog {
        fn apply(&self, status: ConnectivityStatus) {
            let in_runtime = tokio::runtime::Handle::try_current().is_ok();
            self.seen.lock().unwrap().push((status, in_runtime));
        }

        fn seen(&self) -> Vec<(ConnectivityStatus, bool)> {
            self.seen.lock().unwrap().clone()
        }
    }

    struct NullEmitter;
    impl gamelib_core::emitter::FrontendEmitter for NullEmitter {
        fn emit(&self, _channel: &str, _args: Vec<Value>) {}
    }

    /// The real `ShellSinks`, with the edge's engine call replaced by a recorder (the only seam: the hand-off is production code).
    fn shell_sinks_over(log: &Arc<EdgeLog>, shutdown: &Shutdown) -> Arc<ShellSinks> {
        let log = Arc::clone(log);
        Arc::new(ShellSinks {
            emitter: Arc::new(NullEmitter),
            edge: EngineEdge::start(shutdown.clone(), move |status| log.apply(status)),
        })
    }

    async fn wait_for_edge(log: &EdgeLog, count: usize) {
        for _ in 0..500 {
            if log.seen().len() >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!(
            "the edge thread did not apply {count} statuses: {:?}",
            log.seen()
        );
    }

    #[tokio::test]
    async fn connectivity_native_engine_edge_runs_off_the_runtime_for_a_probe_driven_change() {
        // CR-01: the first round answers inside a spawned task on the runtime, so `status_changed(Online)` is reached from there. The engine
        // call (`dispatch_sync` refuses `wrong-thread` under a runtime context) must run on the edge's plain thread.
        let log = Arc::new(EdgeLog::default());
        let shutdown = Shutdown::new();
        let sinks = shell_sinks_over(&log, &shutdown);
        let owner = ConnectivityOwner::new(
            "epoch-test".to_string(),
            Scripted::new(Script::Answer(200)),
            sinks,
            shutdown.clone(),
            tokio::runtime::Handle::current(),
        );
        owner.start();
        wait_for_edge(&log, 2).await;
        assert_eq!(
            log.seen(),
            vec![
                (ConnectivityStatus::CheckOnline, false),
                (ConnectivityStatus::Online, false)
            ],
            "every engine edge ran with no runtime context, in the owner's order"
        );
    }

    #[tokio::test]
    async fn connectivity_native_engine_edge_keeps_the_order_of_changes_from_a_task() {
        let log = Arc::new(EdgeLog::default());
        let shutdown = Shutdown::new();
        let sinks = shell_sinks_over(&log, &shutdown);
        let sent = [
            ConnectivityStatus::Offline,
            ConnectivityStatus::CheckOnline,
            ConnectivityStatus::Online,
            ConnectivityStatus::Offline,
        ];
        tokio::spawn(async move {
            for status in sent {
                sinks.status_changed(status);
            }
        })
        .await
        .unwrap();
        wait_for_edge(&log, sent.len()).await;
        let statuses: Vec<_> = log.seen().into_iter().map(|(s, _)| s).collect();
        assert_eq!(statuses, sent.to_vec());
    }

    #[tokio::test]
    async fn connectivity_native_engine_edge_holds_a_registrant_only_while_applying_and_drops_after_cancel(
    ) {
        let shutdown = Shutdown::new();
        let (entered_tx, entered_rx) = mpsc::channel::<()>();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let release_rx = Mutex::new(release_rx);
        let applied = Arc::new(Mutex::new(Vec::new()));
        let edge = {
            let applied = Arc::clone(&applied);
            let entered_tx = Mutex::new(entered_tx);
            EngineEdge::start(shutdown.clone(), move |status| {
                applied.lock().unwrap().push(status);
                entered_tx.lock().unwrap().send(()).unwrap();
                release_rx.lock().unwrap().recv().unwrap();
            })
        };
        edge.send(ConnectivityStatus::Online);
        tokio::task::spawn_blocking(move || {
            entered_rx.recv_timeout(Duration::from_secs(5)).unwrap()
        })
        .await
        .unwrap();
        // One item in flight: exit would wait for it, and name it when it overran.
        assert_eq!(
            shutdown.drain(Duration::from_millis(50)),
            vec!["connectivity-engine-edge"]
        );
        release_tx.send(()).unwrap();
        // Idle again: nothing held. Then cancel, and a later status is dropped, not applied.
        for _ in 0..200 {
            if shutdown.drain(Duration::from_millis(10)).is_empty() {
                break;
            }
        }
        assert!(shutdown.drain(Duration::from_millis(10)).is_empty());
        shutdown.token().cancel();
        edge.send(ConnectivityStatus::Offline);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(*applied.lock().unwrap(), vec![ConnectivityStatus::Online]);
    }

    /// The bound the tests of the wait hand in.
    const WAIT: Duration = Duration::from_secs(3600);

    /// Registers a wait whose work sends once. `Disconnected` on the receiver means the work was dropped without running.
    fn wait_for_online(rig: &Rig, name: &'static str) -> mpsc::Receiver<bool> {
        let (tx, rx) = mpsc::channel();
        rig.owner.run_once_when_online(name, WAIT, move || {
            // The work drives crate ports, which refuse to run under a runtime context.
            let _ = tx.send(tokio::runtime::Handle::try_current().is_err());
        });
        rx
    }

    /// The work ran, once, with no runtime context.
    fn assert_ran_once(rx: &mpsc::Receiver<bool>) {
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    fn assert_dropped_unrun(rx: &mpsc::Receiver<bool>) {
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_run_once_when_online_runs_at_once_when_online() {
        let rig = rig(Script::Answer(200));
        rig.owner.start();
        settle().await;
        let rx = wait_for_online(&rig, "test-wait");
        settle().await;
        assert_ran_once(&rx);
        assert!(rig.shutdown.drain(Duration::from_secs(5)).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_run_once_when_online_runs_at_the_change_to_online_and_only_once() {
        let rig = rig(Script::Hang);
        rig.owner.start();
        settle().await;
        let rx = wait_for_online(&rig, "test-wait");
        rig.owner
            .set_status_from_renderer(ConnectivityStatus::Offline);
        settle().await;
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));

        run_send_on(&rig.owner, ConnectivitySend::SetOnline);
        settle().await;
        assert_ran_once(&rx);
        // A later edge to online has nothing left to run.
        rig.owner
            .set_status_from_renderer(ConnectivityStatus::Offline);
        run_send_on(&rig.owner, ConnectivitySend::SetOnline);
        settle().await;
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_run_once_when_online_gives_up_at_the_bound_and_logs_one_line() {
        let rig = rig(Script::Hang);
        let rx = wait_for_online(&rig, "test-wait");
        settle().await;
        advance(3_599_999).await;
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Empty));
        assert!(rig.rec.logs().is_empty());
        advance(1).await;
        assert_dropped_unrun(&rx);
        assert_eq!(
            rig.rec.logs(),
            vec!["Connectivity: still not online after 3600 s, test-wait was not run".to_string()]
        );
        assert!(rig.shutdown.drain(Duration::from_millis(1)).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_run_once_when_online_ends_on_shutdown_and_releases_its_registrant()
    {
        let rig = rig(Script::Hang);
        let rx = wait_for_online(&rig, "test-wait");
        settle().await;
        // The drain cancels the token; this thread is blocked meanwhile, so the wait cannot have let go yet.
        assert_eq!(
            rig.shutdown.drain(Duration::from_millis(1)),
            vec!["test-wait"]
        );
        settle().await;
        assert!(rig.shutdown.drain(Duration::from_millis(1)).is_empty());
        run_send_on(&rig.owner, ConnectivitySend::SetOnline);
        settle().await;
        assert_dropped_unrun(&rx);
        assert!(!rig.rec.logs().iter().any(|l| l.contains("was not run")));
    }

    #[tokio::test(start_paused = true)]
    async fn connectivity_native_run_once_when_online_runs_each_of_two_waits_once() {
        let rig = rig(Script::Hang);
        rig.owner.start();
        settle().await;
        let first = wait_for_online(&rig, "test-first");
        let second = wait_for_online(&rig, "test-second");
        settle().await;
        run_send_on(&rig.owner, ConnectivitySend::SetOnline);
        settle().await;
        assert_ran_once(&first);
        assert_ran_once(&second);
    }

    struct NoHost;
    impl NativeHost for NoHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
    }

    #[test]
    fn connectivity_native_rpc_arms_refuse_arguments_and_answer_not_ready_without_an_owner() {
        // No owner is installed in this test binary's other tests, so the not-ready word is the answer.
        assert_eq!(
            rpc_connectivity_status(&[json!(1)]),
            Err("connectivity_status:bad-args".to_string())
        );
        let ctx = Arc::new(NativeCtx::for_tests(Arc::new(NoHost), None));
        let refused = tauri::async_runtime::block_on(get_connectivity_status(ctx, vec![json!(1)]));
        assert!(refused.unwrap_err().contains("too_big"));
    }
}
