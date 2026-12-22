//! The native install terminal (90.1-15): the Rust port of `gameInstallDepot.ts`
//! (`installDepotDownload`, `runNativeDepotDownload` up to the adoption tail,
//! `runNativeDepotDownloadLeased`) and the resume breadcrumb writes it makes
//! (`library/resumeBreadcrumbs.ts`, `library/manifestFlags.ts` `readInstalledAtStart`).
//!
//! [`install`] runs, in the TS order: the client-ready gate, the run's in-flight push to the owner,
//! the `user-install` lease (held for the whole run and released by a drop guard on every exit), the
//! target, `installedAtStart`, the awaited `markStarted` breadcrumb, the plan and the job (through
//! `job::download_steam_depots`, an `InProcessJobHost` whose sink is a `ProgressMapper`), the outcome,
//! the breadcrumb clear, and answers `{ result, handoff? }`. The adoption tail (`probeSteamPid`,
//! InstallApp adoption, the pending-adoption record, the poll start) stays TS and runs from `handoff`.
//!
//! Every library write goes through `LibOwner::op` (D-17); the run holds a `ctx.shutdown` registrant for
//! exactly its duration (D-19). Secret hygiene (T-28-04): nothing here logs a path, a key or a lease
//! detail; log lines name the app id and a status word.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, OnceLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steamfiles::acf;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::bridge_facts::bottle_steamapps_dir;
use crate::delete::{is_numeric_app_id, title_of};
use crate::errors::{
    classify_copy, classify_depot_error, DepotStatus, Thrown, CONNECTION_DROPPED, GENERIC,
    NOT_SIGNED_IN, NO_STEAM_LIBRARY,
};
use crate::helper::{request_install_app, InstallAppOutcome};
use crate::host::guard_install_root;
use crate::job::{download_steam_depots, random_job_id, DownloadOpts};
use crate::location::{
    resolve_steam_install_target, resolve_steam_library_root, InstallTarget, LocationError,
};
use crate::plan::{CancelToken, PlanOpts};
use crate::ports::{Acquired, InstallCm, InstallCtx, LibOwner};
use crate::update::{bridge_bottle_name, poll_roots, UpdateSettings};

/// The lease reason a native install holds for its whole run.
pub const USER_INSTALL: &str = "user-install";

/// The registrant name a run holds in `ctx.shutdown` while it is in flight.
pub const SHUTDOWN_NAME: &str = "steam-install";

/// The TS `InstallArgs` members the install reads. Every other member the queue sends is kept but not
/// read (the TS passed the whole object through).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallArgsIn {
    /// The library the user picked; an override `resolveSteamInstallTarget` maps to a registered one.
    #[serde(default)]
    pub path: Option<String>,
    /// The opt-in DLC the user ticked (quick 261122-rgi). Only digit-only ids are used.
    #[serde(default)]
    pub steam_opt_in_dlc: Option<Vec<String>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The steampoll source a bottle or bridge install polls (`pollerSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PollerSource {
    Bottle,
    Bridge,
}

/// What [`install`] takes: the golden `install` op's `input`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallOpArgs {
    pub app_id: String,
    /// The depot OS the plan selects for (`macos`, `windows`, `linux`).
    pub os: String,
    /// The bottle or bridge `steamapps` a Windows install writes into, replacing the native target.
    #[serde(default)]
    pub target_steamapps_dir_override: Option<String>,
    #[serde(default)]
    pub poller_source: Option<PollerSource>,
    #[serde(default)]
    pub install_args: InstallArgsIn,
}

/// What a payload that does not decode answers (the shell sends it back as the op's answer).
pub const INVALID_ARGS: &str = "invalid-args";

impl PollerSource {
    fn word(self) -> &'static str {
        match self {
            PollerSource::Bottle => "bottle",
            PollerSource::Bridge => "bridge",
        }
    }
}

impl InstallOpArgs {
    /// Decodes the shell's payload strictly: an unknown top-level member, a wrong type or an OS word
    /// the plan does not know is refused with [`INVALID_ARGS`].
    pub fn decode(value: &Value) -> Result<InstallOpArgs, String> {
        let args: InstallOpArgs =
            serde_json::from_value(value.clone()).map_err(|_| INVALID_ARGS.to_string())?;
        if !matches!(args.os.as_str(), "macos" | "windows" | "linux") {
            return Err(INVALID_ARGS.to_string());
        }
        Ok(args)
    }
}

/// T-90.1-39: a target override is accepted only in the shapes the TS callers send (the Steam bottle's
/// `steamapps`, or the app's bridge bottle's), absolute and under a `steamapps` component, before any
/// port call. Anything else is refused with the unsafe-path copy.
fn check_target_override(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &InstallOpArgs,
) -> Result<(), Value> {
    let Some(raw) = args.target_steamapps_dir_override.as_deref() else {
        return Ok(());
    };
    let home = ctx.paths.home.as_path();
    let given = PathBuf::from(raw);
    let shaped = [
        settings.steam_bottle.clone(),
        bridge_bottle_name(home, &args.app_id),
    ]
    .into_iter()
    .flatten()
    .any(|bottle| bottle_steamapps_dir(home, &bottle) == given);
    let guarded = guard_install_root(&given.join("common").to_string_lossy()).is_ok();
    if shaped && guarded {
        return Ok(());
    }
    log::warn!(
        "SteamGame: refused an install target override for appId {} that is not a GameLib bottle's steamapps",
        args.app_id
    );
    let classified = classify_depot_error(
        &Thrown::error("install target override refused (traversal guard)"),
        &ctx.catalog,
    );
    Err(error_result(classified.message))
}

/// The install-time client gate's reply (`readClientReady`): a transport failure or a reply of the
/// wrong shape is a refusal carrying an error, never a deferral to a setup prompt Rust did not send.
struct ClientReady {
    ready: bool,
    /// `needs-install` or `needs-launch` when not ready, or `invalid-app-id` for a non-numeric appId
    /// (quick 261204-vzf, merged in 90.2-28), which is never a setup cause.
    status: &'static str,
    error: Option<String>,
}

const UNUSABLE_REPLY: &str = "The Steam client check returned an unusable reply";

fn read_client_ready(reply: &Value) -> ClientReady {
    let unusable = |error: Option<String>| ClientReady {
        ready: false,
        status: "needs-install",
        error: Some(error.unwrap_or_else(|| UNUSABLE_REPLY.to_string())),
    };
    let Some(ready) = reply.get("ready").and_then(Value::as_bool) else {
        return unusable(None);
    };
    if ready {
        return ClientReady {
            ready: true,
            status: "ready",
            error: None,
        };
    }
    let error = reply
        .get("error")
        .and_then(Value::as_str)
        .map(str::to_string);
    let status = match reply.get("status").and_then(Value::as_str) {
        Some("needs-install") => "needs-install",
        Some("needs-launch") => "needs-launch",
        Some("invalid-app-id") => "invalid-app-id",
        _ => return unusable(error),
    };
    ClientReady {
        ready: false,
        status,
        error,
    }
}

impl ClientReady {
    /// The `InstallResult` a not-ready client ends the route with, or `None` when it is ready. A
    /// missing or never-launched client is a precondition, not a failure (quick 261027-tot): Rust
    /// already sent the guided-setup prompt, so the install defers. A reported error stays an error,
    /// and so does `invalid-app-id` with or without an error text (quick 261204-vzf): only
    /// `needs-install` and `needs-launch` with no error defer.
    fn refusal(&self, app_id: &str, route: &str) -> Option<Value> {
        if self.ready {
            return None;
        }
        let setup_cause = matches!(self.status, "needs-install" | "needs-launch");
        Some(match &self.error {
            None if setup_cause => {
                log::info!(
                    "SteamGame: appId {app_id} Steam client not ready ({}); guided setup requested, deferring the {route}",
                    self.status
                );
                json!({ "status": "done", "deferredToSetup": true })
            }
            None => error_result(format!("Steam client not ready for appId {app_id}")),
            Some(error) => error_result(error.clone()),
        })
    }
}

/// `installResultForRefusal` (Phase 54), per word since 90.3-06 (todo 15). The four sign-in words keep the
/// not-signed-in copy and offer Sign in; `client-not-ready` is a dropped connection, so it reads that copy and
/// offers Retry; `shutting-down` is GameLib quitting, so the install ends quietly as an abort, with no dialog.
/// A word outside the six answers the generic copy with no affordance. The TS twin is `installResultForRefusal`
/// in `installFlight.ts`. The bridge orchestrator (`gamelib-steambridge`, `orchestrate`) answers its own lease
/// refusals with it, so the two installs cannot drift.
pub fn result_for_refusal(catalog: &Catalog, app_id: &str, refusal: &str) -> Value {
    log::warn!(
        "SteamGame: appId {app_id} install refused, no authenticated Steam session ({refusal})"
    );
    let copy = match refusal {
        "shutting-down" => return status("abort"),
        "not-signed-in" | "token-absent" | "token-unreadable" | "logon-rejected" => NOT_SIGNED_IN,
        "client-not-ready" => CONNECTION_DROPPED,
        _ => {
            let classified = classify_copy(GENERIC, catalog);
            return error_result(classified.message);
        }
    };
    let classified = classify_copy(copy, catalog);
    let mut result = error_result(classified.message);
    result["errorAction"] = json!(classified.action);
    result
}

/// The install result for a target that could not be resolved (90.3-06, todos 1 and 19). An unsafe installdir is
/// a security abort, classified here so the untrusted candidate never reaches the dialog (T-37-01 / 37-REVIEW
/// C-01: only the log line, which names the app id and no source; the location message names ACF or PICS). No
/// registered Steam library (D-01: now reachable on every OS) has its own copy, never a timeout.
pub fn location_error_result(catalog: &Catalog, app_id: &str, error: &LocationError) -> Value {
    match error {
        LocationError::Unsafe(e) => {
            log::warn!("SteamGame: rejected an unsafe installdir for appId {app_id}");
            let classified = classify_depot_error(&Thrown::error(e.message.clone()), catalog);
            error_result(classified.message)
        }
        LocationError::NoLibraries { .. } => {
            log::warn!("SteamGame: no registered Steam library for appId {app_id}");
            error_result(classify_copy(NO_STEAM_LIBRARY, catalog).message)
        }
    }
}

/// Releases the lease on every exit path, including an abort and a panic (the 90 IN-03 class).
/// WR-03: every lease holder in the crate takes one, so a panic that `ops::dispatch` turns into an
/// `<op>:panic` answer never leaves a lease counted (and the signed-in CM session open) until quit.
pub struct LeaseGuard {
    cm: Arc<dyn InstallCm>,
    lease_id: u32,
}

impl LeaseGuard {
    pub fn new(cm: Arc<dyn InstallCm>, lease_id: u32) -> LeaseGuard {
        LeaseGuard { cm, lease_id }
    }
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        self.cm.release(self.lease_id);
    }
}

/// An `InstallResult` with no optional member.
fn status(word: &str) -> Value {
    json!({ "status": word })
}

fn error_result(error: impl Into<String>) -> Value {
    json!({ "status": "error", "error": error.into() })
}

/// `readInstalledAtStart` (WR-07): whether the title already holds a full install when the job
/// starts. A manifest that exists but does not parse, or cannot be read, counts as installed (the
/// conservative side for the cancel-delete guard); only a missing manifest or a parsed one without
/// bit 4 is `false`.
pub fn read_installed_at_start(steamapps_dir: &Path, app_id: &str) -> bool {
    let read = acf::read_acf(&steamapps_dir.join(format!("appmanifest_{app_id}.acf")));
    if !read.exists {
        return false;
    }
    match read.record {
        Some(record) if read.parsed => record.state_flags.unwrap_or(0) & 4 != 0,
        _ => true,
    }
}

// ---------------------------------------------------------------------------------------------
// The per-appId single-flight (T-23-12, T-23-15, D-UAT-05)
// ---------------------------------------------------------------------------------------------

/// A per-boot run token, the TS `TokenedInFlightMap.nextToken`: positive, one per run, carried by the
/// run's `begin`, `aborted` and `end` pushes so the owner never mixes two runs of one app.
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// Poison-tolerant: a panic in one run must never wedge every later install of the app.
fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct SlotState {
    /// `stop()` (or a shutdown) landed: the run is tearing down, never joined.
    aborted: bool,
    /// The owner has the run's `begin`. An abort before it is pushed right after it, so the owner
    /// always sees `begin` first.
    begun: bool,
    /// The run's `end` is pushed; a later cancel is a no-op.
    ended: bool,
    /// Callers waiting on this run's answer: joiners of a live run, and callers waiting out a
    /// teardown before they start fresh.
    joiners: usize,
    waiting: usize,
    answer: Option<Value>,
}

/// One app's run (the TS `NativeInstallEntry`): registered before the run's first port call, so a
/// cancel or a second install that arrives during any later await finds it (the WR-01 lesson: capture
/// and register before anything can wait).
struct RunSlot {
    token: u64,
    app_id: String,
    cancel: CancelToken,
    owner: Arc<dyn LibOwner>,
    state: Mutex<SlotState>,
    settled: Condvar,
}

impl RunSlot {
    fn push(&self, op: &str) {
        let args = json!({ "appId": self.app_id, "token": self.token, "op": op });
        if self.owner.op("steamlib_session_native", args).is_err() {
            log::warn!(
                "SteamGame: the owner refused the native-install {op} push for appId {}",
                self.app_id
            );
        }
    }

    /// The run's `begin` push, and its `aborted` when a cancel already landed. The pushes are made
    /// under the slot lock, so a cancel racing this can never put `aborted` before `begin`.
    fn begin(&self) {
        let mut st = locked(&self.state);
        st.begun = true;
        self.push("begin");
        if st.aborted {
            self.push("aborted");
        }
    }

    fn end(&self) {
        let mut st = locked(&self.state);
        st.ended = true;
        self.push("end");
    }

    fn is_aborted(&self) -> bool {
        locked(&self.state).aborted
    }

    /// `stop()`: marks the run tearing down, tells the owner, then cancels the run's token (whose
    /// listener cancels the depot job). False when the run already ended.
    fn abort(&self) -> bool {
        {
            let mut st = locked(&self.state);
            if st.ended {
                return false;
            }
            let first = !st.aborted;
            st.aborted = true;
            if first && st.begun {
                self.push("aborted");
            }
        }
        // Outside the lock: the listener calls `JobRunner::cancel`.
        self.cancel.cancel();
        true
    }

    fn settle(&self, answer: Value) {
        locked(&self.state).answer = Some(answer);
        self.settled.notify_all();
    }

    /// Waits for the run's answer. `teardown` counts the caller as waiting out a teardown rather than
    /// joining.
    fn wait(&self, teardown: bool) -> Value {
        let mut st = locked(&self.state);
        if teardown {
            st.waiting += 1;
        } else {
            st.joiners += 1;
        }
        loop {
            if let Some(answer) = &st.answer {
                return answer.clone();
            }
            st = self.settled.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }
}

fn registry() -> &'static Mutex<HashMap<String, Arc<RunSlot>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<RunSlot>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// What [`run_info`] reports of an app's run in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunInfo {
    /// The run was cancelled and is tearing down.
    pub aborted: bool,
    /// Callers that joined the live run.
    pub joiners: usize,
    /// Callers waiting for the teardown to end before they start fresh.
    pub waiting: usize,
}

/// The app's run in flight, or `None` (the TS `nativeInstallsInFlight.has(appId)`).
pub fn run_info(app_id: &str) -> Option<RunInfo> {
    let slot = locked(registry()).get(app_id).cloned()?;
    let st = locked(&slot.state);
    Some(RunInfo {
        aborted: st.aborted,
        joiners: st.joiners,
        waiting: st.waiting,
    })
}

/// Every app the registry holds, sorted: the runs in flight, live or tearing down (the keys the TS
/// `nativeInstallsInFlight` had), and a cancel-delete's reservation, whose tree is being removed (98.2-14).
pub fn apps_in_flight() -> Vec<String> {
    let mut apps: Vec<String> = locked(registry()).keys().cloned().collect();
    apps.sort();
    apps
}

/// `SteamGame.stop()` for a native install: aborts the app's run between plan steps and cancels its
/// depot job. True when a run was in flight.
pub fn cancel(app_id: &str) -> bool {
    let slot = locked(registry()).get(app_id).cloned();
    slot.is_some_and(|slot| slot.abort())
}

/// [`cancel`] for every run in flight (the shell's sidecar-EOF and exit hooks, 90.1-19). Answers how
/// many runs it cancelled.
pub fn cancel_all() -> usize {
    let slots: Vec<Arc<RunSlot>> = locked(registry()).values().cloned().collect();
    slots.into_iter().filter(|slot| slot.abort()).count()
}

/// CR-01: Delete Files holds the app in the install registry across its removal, so an install of the
/// app cannot start while the partial tree is deleted (the TS had "no await between the in-flight
/// check and the delete"; Rust ops run on their own threads, so that window needs a lock).
///
/// The reservation is a slot already marked aborted and ended: an [`install_with`] that finds it
/// waits it out as a teardown (T-23-15) and starts fresh once it drops; [`cancel`] finds nothing to
/// cancel; nothing is ever pushed to the owner for it. Dropping it removes the entry and wakes every
/// waiter, a panic included.
pub struct DeleteReservation {
    slot: Arc<RunSlot>,
}

/// Reserves `app_id` for a cancel-delete, or `None` when a run (or another reservation) already holds
/// it. The check and the insert are one step under the registry lock.
pub fn reserve_for_delete(ctx: &InstallCtx, app_id: &str) -> Option<DeleteReservation> {
    let mut reg = locked(registry());
    if reg.contains_key(app_id) {
        return None;
    }
    let slot = Arc::new(RunSlot {
        // Never pushed: the reservation is not a run, so it takes no run token.
        token: 0,
        app_id: app_id.to_string(),
        cancel: CancelToken::new(),
        owner: ctx.owner.clone(),
        state: Mutex::new(SlotState {
            aborted: true,
            ended: true,
            ..SlotState::default()
        }),
        settled: Condvar::new(),
    });
    reg.insert(app_id.to_string(), slot.clone());
    Some(DeleteReservation { slot })
}

impl Drop for DeleteReservation {
    fn drop(&mut self) {
        {
            let mut reg = locked(registry());
            if reg
                .get(&self.slot.app_id)
                .is_some_and(|s| Arc::ptr_eq(s, &self.slot))
            {
                reg.remove(&self.slot.app_id);
            }
        }
        // Only teardown waiters can be waiting (the slot is aborted from birth), and they look again.
        self.slot.settle(json!({ "result": status("abort") }));
    }
}

/// Ends the run on every exit path, a panic included: the `end` push, the registry entry (only this
/// run's: a newer run of the app keeps its own), then the answer to every waiter.
struct Finish {
    slot: Arc<RunSlot>,
    answer: Option<Value>,
}

impl Drop for Finish {
    fn drop(&mut self) {
        self.slot.end();
        {
            let mut reg = locked(registry());
            if reg
                .get(&self.slot.app_id)
                .is_some_and(|s| Arc::ptr_eq(s, &self.slot))
            {
                reg.remove(&self.slot.app_id);
            }
        }
        let answer = self.answer.take().unwrap_or_else(|| {
            json!({ "result": error_result(format!("The install of {} ended unexpectedly", self.slot.app_id)) })
        });
        self.slot.settle(answer);
    }
}

/// D-19: watches `ctx.shutdown`'s token for the run's duration; a shutdown cancels the run as
/// [`cancel`] does, and the run still writes its incomplete breadcrumb before it returns (the WR-05
/// lesson: no durable step is skipped by the cut). Dropping the watch stops its thread. The resume
/// op (90.1-16) holds one too, over its verify job's token.
pub(crate) struct ShutdownWatch {
    done: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ShutdownWatch {
    fn start(ctx: &InstallCtx, slot: &Arc<RunSlot>) -> ShutdownWatch {
        let slot = slot.clone();
        let app_id = slot.app_id.clone();
        ShutdownWatch::start_with(ctx, "native install", &app_id, move || {
            slot.abort();
        })
    }

    /// Runs `on_shutdown` if `ctx.shutdown` is cancelled before the watch drops. `what` and `app_id`
    /// name the run in the log lines.
    pub(crate) fn start_with(
        ctx: &InstallCtx,
        what: &'static str,
        app_id: &str,
        on_shutdown: impl FnOnce() + Send + 'static,
    ) -> ShutdownWatch {
        ShutdownWatch::start_on(&ctx.shutdown, what, app_id, on_shutdown)
    }

    /// [`ShutdownWatch::start_with`] over a bare [`Shutdown`], for a caller that holds no `InstallCtx`
    /// (a non-install op that registers through `ops::track_op`).
    pub(crate) fn start_on(
        shutdown: &Shutdown,
        what: &'static str,
        app_id: &str,
        on_shutdown: impl FnOnce() + Send + 'static,
    ) -> ShutdownWatch {
        let token = shutdown.token();
        let (done, ended) = tokio::sync::oneshot::channel::<()>();
        let app_id = app_id.to_string();
        let thread = std::thread::Builder::new()
            .name("gamelib-install-shutdown".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().build() else {
                    log::warn!(
                        "SteamGame: no shutdown watch for the {what} of appId {app_id}; a quit will not cancel it"
                    );
                    return;
                };
                if rt.block_on(token.run_until_cancelled(ended)).is_none() {
                    log::info!("SteamGame: shutting down; cancelling the {what} of appId {app_id}");
                    on_shutdown();
                }
            });
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(_) => {
                log::warn!("SteamGame: the shutdown watch did not start; a quit will not cancel this {what}");
                None
            }
        };
        ShutdownWatch {
            done: Some(done),
            thread,
        }
    }
}

impl Drop for ShutdownWatch {
    fn drop(&mut self) {
        drop(self.done.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// `install(ctx, args)`: a native depot install with fresh job ids. Answers `{ result, handoff? }`.
pub fn install(ctx: &InstallCtx, settings: &UpdateSettings, args: &InstallOpArgs) -> Value {
    install_with(ctx, settings, args, &random_job_id)
}

/// [`install`] with the job ids `new_id` names (a replay passes the oracle's `<UUID-n>` namer).
///
/// The single-flight (`installDepotDownload`): a second call for an app whose run is live joins it
/// and answers the same; a call while the run is tearing down after a cancel waits for it to end,
/// then looks again (and joins a run another waiter started, so two fresh runs never overlap).
pub fn install_with(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &InstallOpArgs,
    new_id: &dyn Fn() -> String,
) -> Value {
    let app_id = args.app_id.as_str();
    // WR-04 (a TF-19-2 sibling), 90.5-02: the first check, before the target override (which joins the
    // id into a bridge bottle path), the registry, the client gate and any push to the owner, so a
    // bad id reaches no path and writes no in-flight push. The spelling is the hand-off's.
    if !is_numeric_app_id(app_id) {
        log::warn!("SteamGame: install refused a non-numeric appId");
        return json!({ "result": error_result(format!("Invalid appId: {app_id}")) });
    }
    if let Err(result) = check_target_override(ctx, settings, args) {
        return json!({ "result": result });
    }
    let slot = loop {
        let mut reg = locked(registry());
        match reg.get(app_id).cloned() {
            Some(existing) => {
                drop(reg);
                let teardown = existing.is_aborted();
                let answer = existing.wait(teardown);
                if !teardown {
                    // T-23-12: one job for both callers.
                    return answer;
                }
                // T-23-15: the torn-down run has ended; look again.
            }
            None => {
                let slot = Arc::new(RunSlot {
                    token: NEXT_TOKEN.fetch_add(1, Ordering::SeqCst),
                    app_id: app_id.to_string(),
                    cancel: CancelToken::new(),
                    owner: ctx.owner.clone(),
                    state: Mutex::new(SlotState::default()),
                    settled: Condvar::new(),
                });
                reg.insert(app_id.to_string(), slot.clone());
                break slot;
            }
        }
    };

    // Dropped in reverse: the run ends (`end`, registry, waiters), the watch stops, then the
    // registrant goes, so exit waits for the breadcrumb writes and no longer.
    let _registrant = ctx.shutdown.register(SHUTDOWN_NAME);
    let _watch = ShutdownWatch::start(ctx, &slot);
    let mut finish = Finish {
        slot: slot.clone(),
        answer: None,
    };
    let answer = run_native(ctx, settings, args, &slot, new_id);
    finish.answer = Some(answer.clone());
    answer
}

/// How the target resolve ended for [`resolve_target_or_cancel`].
enum TargetWait {
    Resolved(Result<InstallTarget, LocationError>),
    /// The run's cancel landed first; the read, if one is still out, was abandoned.
    Cancelled,
}

/// What the target-resolve waiter hears: the read's answer, or the run's cancel.
enum TargetEvent {
    Reply(Result<InstallTarget, LocationError>),
    /// The resolve thread panicked. Sent from the thread itself, because the waiter cannot see the
    /// panic from the channel closing: the cancel listener holds a sender until the call returns.
    Panicked,
    Cancelled,
}

/// `resolve_steam_install_target`, waited on for its reply or the run's cancel, whichever comes first
/// (a reply wins when both are ready). The resolve runs on a thread named `steaminstall-target-<appId>`
/// (the id is digits only, checked in `install_with`) and answers over a bounded channel. A cancel
/// does not wait out the PICS read: the install ends as an abort at once, and the abandoned thread
/// finishes on the read's own bound and its send fails silently. That thread holds no shutdown
/// registrant (the run's registrant, held by `install_with`, covers the run; nothing the abandoned read
/// does is durable), so exit never waits for it. The read needs no lease: `fetch_installdir` asks the
/// anonymous client, and falls back only to a session that is already open (`acquire_open`, never a
/// new logon), so an abandoned read cannot open a CM connection of its own after a cancel. A panic on
/// the thread is caught there and sent as `TargetEvent::Panicked`: the waiter cannot see it from the
/// channel closing, because the cancel listener holds a sender until this function returns. A thread that cannot start falls back to the inline
/// resolve. The cancel listener is registered before `is_cancelled` is read, so a cancel is never lost
/// between the two.
fn resolve_target_or_cancel(
    ctx: &InstallCtx,
    slot: &RunSlot,
    default_steam_path: &str,
    app_id: &str,
    override_path: Option<&str>,
) -> TargetWait {
    let (tx, rx) = mpsc::sync_channel::<TargetEvent>(2);
    let cancel_tx = tx.clone();
    let _listener = slot.cancel.on_cancel(move || {
        let _ = cancel_tx.send(TargetEvent::Cancelled);
    });
    if slot.cancel.is_cancelled() {
        return TargetWait::Cancelled;
    }
    let worker = {
        let ctx = ctx.clone();
        let default_steam_path = default_steam_path.to_string();
        let app_id = app_id.to_string();
        let override_path = override_path.map(str::to_string);
        std::thread::Builder::new()
            .name(format!("steaminstall-target-{app_id}"))
            .spawn(move || {
                let resolved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    resolve_steam_install_target(
                        &ctx,
                        &default_steam_path,
                        &app_id,
                        override_path.as_deref(),
                    )
                }));
                let _ = tx.send(match resolved {
                    Ok(resolved) => TargetEvent::Reply(resolved),
                    Err(_) => TargetEvent::Panicked,
                });
            })
    };
    if worker.is_err() {
        log::warn!(
            "SteamGame: the target-resolve thread for appId {app_id} did not start; resolving inline"
        );
        return TargetWait::Resolved(resolve_steam_install_target(
            ctx,
            default_steam_path,
            app_id,
            override_path,
        ));
    }
    match rx.recv() {
        Ok(TargetEvent::Reply(resolved)) => TargetWait::Resolved(resolved),
        Ok(TargetEvent::Cancelled) => match rx.try_recv() {
            Ok(TargetEvent::Reply(resolved)) => TargetWait::Resolved(resolved),
            Ok(TargetEvent::Panicked) => panic!("the install target resolve panicked"),
            _ => TargetWait::Cancelled,
        },
        // The resolve panicked: surface it as the inline call would, so the op's panic guard and the
        // lease guard see it as before.
        Ok(TargetEvent::Panicked) | Err(_) => panic!("the install target resolve panicked"),
    }
}

/// `runNativeDepotDownload` after the in-flight registration: answers `{ result, handoff? }`.
fn run_native(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &InstallOpArgs,
    slot: &RunSlot,
    new_id: &dyn Fn() -> String,
) -> Value {
    let app_id = args.app_id.as_str();
    let cancel = &slot.cancel;
    let client = read_client_ready(&ctx.cm.ensure_client_ready(app_id));
    slot.begin();
    if slot.is_aborted() {
        return json!({ "result": status("abort") });
    }
    if let Some(result) = client.refusal(app_id, "install") {
        return json!({ "result": result });
    }
    // The id was checked numeric in `install_with` (WR-04, 90.5-02), so the target resolve and
    // `read_installed_at_start` below can join it into `appmanifest_<id>.acf`.

    // Phase 54: one authenticated lease for the whole run, taken before the target (so the installdir
    // fallback sees an open session) and before the breadcrumb (so a refused install leaves none).
    let lease_id = match ctx.cm.acquire(USER_INSTALL, Some(app_id)) {
        Acquired::Granted { lease_id, .. } => lease_id,
        Acquired::Refused { refusal } => {
            return json!({ "result": result_for_refusal(&ctx.catalog, app_id, &refusal) });
        }
    };
    let _lease = LeaseGuard::new(ctx.cm.clone(), lease_id);

    // The target resolve reads PICS, each read on its own bound, so a cancel is not left to wait them
    // out: `resolve_target_or_cancel` answers on whichever of the reply or the cancel comes first.
    let resolved = match resolve_target_or_cancel(
        ctx,
        slot,
        &settings.default_steam_path,
        app_id,
        args.install_args.path.as_deref(),
    ) {
        TargetWait::Cancelled => return json!({ "result": status("abort") }),
        TargetWait::Resolved(Ok(resolved)) => resolved,
        TargetWait::Resolved(Err(e)) => {
            return json!({ "result": location_error_result(&ctx.catalog, app_id, &e) })
        }
    };
    if resolved.installdir_fallback_used {
        log::warn!(
            "SteamGame: appId {app_id} installs to the fallback directory (PICS installdir was absent)"
        );
    }
    // D-UAT-05: a cancel during the target resolve stops here, before any breadcrumb or job.
    if slot.is_aborted() {
        return json!({ "result": status("abort") });
    }
    let target = args
        .target_steamapps_dir_override
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(|| resolved.target_steamapps_dir.clone());

    // Pitfall 3 / 90 CR-01: the breadcrumb is on disk before the download starts, and a failed write
    // ends the run before any job.
    let installed_at_start = read_installed_at_start(&target, app_id);
    if installed_at_start {
        log::info!("SteamGame: appId {app_id} was already installed when the job started; cancel-delete will refuse");
    }
    let mark = json!({
        "appId": app_id,
        "op": "markStarted",
        "targetSteamappsDir": target.to_string_lossy(),
        "installdir": resolved.installdir,
        "installedAtStart": installed_at_start,
    });
    if let Err(e) = ctx.owner.op("steamlib_resume", mark) {
        log::warn!("SteamGame: the install-start breadcrumb for appId {app_id} was not written; not downloading");
        return json!({ "result": error_result(e) });
    }

    // Quick 261122-rgi (D-01): digit-only opt-in DLC ids; with none the plan is the plain one.
    let chosen: Vec<String> = args
        .install_args
        .steam_opt_in_dlc
        .iter()
        .flatten()
        .filter(|id| is_numeric_app_id(id))
        .cloned()
        .collect();
    if !chosen.is_empty() {
        log::info!(
            "SteamGame: install of appId {app_id} carries opt-in DLC {}",
            chosen.join(",")
        );
    }
    let opts = DownloadOpts {
        plan: PlanOpts {
            os: args.os.clone(),
            target_steamapps_dir: target.clone(),
            installdir: resolved.installdir.clone(),
            default_steam_path: Some(settings.default_steam_path.clone()),
            chosen_opt_in_dlc: (!chosen.is_empty()).then_some(chosen),
            ..PlanOpts::default()
        },
        session_reason: None,
    };
    let outcome = download_steam_depots(ctx, app_id, &opts, cancel, new_id);
    // 90.1-12: a cancel that landed before the depot registry held the job was not delivered to it;
    // the token says so now. An abort raced against a finished job reports cancelled (D-UAT-09),
    // unless an update already committed (no install commits one).
    let committed = outcome.delta.as_ref().is_some_and(|d| d.committed);
    let cancelled = outcome.status == DepotStatus::Cancelled
        || (outcome.status == DepotStatus::Done && cancel.is_cancelled() && !committed);
    if cancelled {
        // D-UAT-09: the entry reads incomplete and resumable for the rest of this session. An abort
        // that raced a finished job was already marked by the job's outcome (90.4-05): not twice.
        if !outcome.marked_incomplete {
            let mark = json!({ "appId": app_id, "op": "markIncomplete" });
            if let Err(e) = ctx.owner.op("steamlib_resume", mark) {
                log::warn!("SteamGame: appId {app_id} was cancelled but not marked incomplete");
                return json!({ "result": error_result(e) });
            }
        }
        return json!({ "result": status("abort") });
    }
    if outcome.status == DepotStatus::Error {
        log::warn!("SteamGame: depot install failed for appId {app_id}");
        // 37-02 (D-06/D-07): the classifier's affordance is forwarded untouched, never re-classified.
        let mut result = error_result(outcome.error.clone().unwrap_or_default());
        if let Some(action) = outcome.error_action {
            result["errorAction"] = json!(action);
        }
        // Read by the download manager, which shows its own reason for a read that never answered.
        if outcome.classified.as_ref().is_some_and(|c| c.timed_out) {
            result["timedOut"] = json!(true);
        }
        return json!({ "result": result });
    }

    // 260821-rb5: the job wrote its own manifest, so the breadcrumb has served its purpose. Cleared
    // before any poll starts; a failed clear is not reported as done (T-90.1-42).
    if let Err(e) = ctx
        .owner
        .op("steamlib_resume", json!({ "appId": app_id, "op": "clear" }))
    {
        log::warn!("SteamGame: appId {app_id} downloaded but its breadcrumb was not cleared");
        return json!({ "result": error_result(e) });
    }
    let skipped = outcome.skipped_depots.unwrap_or_default();
    let mut result = status("done");
    if resolved.installdir_fallback_used {
        result["installdirFallbackUsed"] = json!(true);
    }
    match args.poller_source {
        // The bottle or bridge install polls its own steamapps; Steam never adopts it, so no handoff.
        Some(source) => {
            let options = json!({
                "source": source.word(),
                "isNativeHandoff": true,
                "skippedDepots": skipped,
            });
            if let Err(e) = start_install_poll(ctx, settings, app_id, options) {
                log::warn!("SteamGame: the install poll for appId {app_id} did not start");
                return json!({ "result": error_result(e) });
            }
            json!({ "result": result })
        }
        // Phase 81 D-14: the native route on every OS. The TS adoption tail runs from `handoff`.
        None => json!({
            "result": result,
            "handoff": {
                "manifestPath": target.join(format!("appmanifest_{app_id}.acf")).to_string_lossy(),
                "skippedDepots": skipped,
            },
        }),
    }
}

/// `startInstallPolling`: the Rust install poll for `app_id` with `options`.
pub(crate) fn start_install_poll(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
    options: Value,
) -> Result<Value, String> {
    ctx.poll.op(
        "steampoll_install_start",
        json!({
            "appId": app_id,
            "title": title_of(ctx, app_id),
            "roots": poll_roots(ctx, settings, app_id),
            "options": options,
        }),
    )
}

// ---------------------------------------------------------------------------------------------
// The steam://install hand-off route
// ---------------------------------------------------------------------------------------------

/// What [`handoff_install`] takes: the golden `handoffInstall` op's `input`. `experimental_install_app`
/// is the `steamExperimentalInstallApp` setting, read by the TS shell (its one reader) and passed in;
/// `path` is the install args' library choice, for InstallApp's library folder.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HandoffArgs {
    pub app_id: String,
    #[serde(default)]
    pub experimental_install_app: bool,
    #[serde(default)]
    pub path: Option<String>,
}

impl HandoffArgs {
    /// Decodes the shell's payload strictly: an unknown member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<HandoffArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| INVALID_ARGS.to_string())
    }
}

/// `install()`'s hand-off branch (the setting-OFF route): the client-ready gate, the opt-in InstallApp
/// route (quick 261105-ord), else `steam://install/<id>`, then the delegated install poll. Answers
/// `{ result }`. The URL is built only from a numeric appId (T-03-01).
pub fn handoff_install(ctx: &InstallCtx, settings: &UpdateSettings, args: &HandoffArgs) -> Value {
    let app_id = args.app_id.as_str();
    if !is_numeric_app_id(app_id) {
        log::warn!(
            "SteamGame: rejected a non-numeric appId; not constructing a steam:// URL (T-03-01)"
        );
        return json!({ "result": error_result(format!("Invalid appId: {app_id}")) });
    }
    let url = format!("steam://install/{app_id}");

    // D-UAT-19: the hand-off needs a Steam client to handle steam://.
    let client = read_client_ready(&ctx.cm.ensure_client_ready(app_id));
    if let Some(result) = client.refusal(app_id, "steam://install hand-off") {
        return json!({ "result": result });
    }

    let delegated = json!({ "delegatedToSteamClient": true });
    if args.experimental_install_app {
        let library =
            resolve_steam_library_root(&settings.default_steam_path, args.path.as_deref());
        match request_install_app(ctx, app_id, library.as_deref()) {
            InstallAppOutcome::Ok { folder_index } => {
                log::info!("SteamGame: Steam is installing appId {app_id} via InstallApp (library folder index {folder_index})");
                if start_install_poll(ctx, settings, app_id, delegated).is_err() {
                    log::warn!(
                        "SteamGame: the delegated install poll for appId {app_id} did not start"
                    );
                }
                return json!({ "result": handed_off() });
            }
            InstallAppOutcome::Error { code } => {
                log::error!("SteamGame: Steam refused InstallApp for appId {app_id} (EAppUpdateError {code})");
                return json!({ "result": error_result(format!(
                    "Steam refused the install of {app_id} (EAppUpdateError {code})"
                )) });
            }
            InstallAppOutcome::Unavailable { reason } => {
                log::info!("SteamGame: InstallApp unavailable for appId {app_id} ({reason}); falling back to steam://install");
            }
        }
    }

    log::info!("SteamGame: delegating install for appId {app_id} via {url}");
    if ctx.opener.open(&url).is_err() {
        // No poll: one that started here would keep the game "installing" with no Steam behind it.
        log::warn!("SteamGame: the steam://install link for appId {app_id} did not open");
        return json!({ "result": error_result(format!("Could not hand the install of {app_id} to Steam")) });
    }
    // quick 261024-exo: the delegated poll survives Steam's startup and the user's install dialog. A
    // failed start is logged: Steam has the install either way (C-WR-03).
    if start_install_poll(ctx, settings, app_id, delegated).is_err() {
        log::warn!("SteamGame: the delegated install poll for appId {app_id} did not start");
    }
    json!({ "result": handed_off() })
}

/// quick 261121-97s: Steam owns the download from here, so the queue must not log it as finished.
fn handed_off() -> Value {
    json!({ "status": "done", "handedOffToSteam": true })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn refusal_of(reply: Value) -> Option<Value> {
        read_client_ready(&reply).refusal("730", "install")
    }

    /// Quick 261204-vzf (merged in 90.2-28): a non-numeric appId has its own status word. With or
    /// without an error text it ends the install as an error, never as a deferral to the guided setup.
    #[test]
    fn invalid_app_id_is_an_install_error_with_or_without_an_error_text() {
        assert_eq!(
            read_client_ready(&json!({ "status": "invalid-app-id", "ready": false })).status,
            "invalid-app-id",
            "the word is kept, not folded into needs-install"
        );
        assert_eq!(
            refusal_of(json!({
                "status": "invalid-app-id",
                "ready": false,
                "error": "Invalid appId: ../x"
            })),
            Some(json!({ "status": "error", "error": "Invalid appId: ../x" }))
        );
        assert_eq!(
            refusal_of(json!({ "status": "invalid-app-id", "ready": false })),
            Some(json!({ "status": "error", "error": "Steam client not ready for appId 730" }))
        );
    }

    #[test]
    fn a_missing_or_unlaunched_client_with_no_error_still_defers_to_setup() {
        for status in ["needs-install", "needs-launch"] {
            assert_eq!(
                refusal_of(json!({ "status": status, "ready": false })),
                Some(json!({ "status": "done", "deferredToSetup": true })),
                "{status}"
            );
        }
        assert_eq!(
            refusal_of(json!({ "status": "ready", "ready": true })),
            None
        );
        // An unknown word still folds into a needs-install refusal carrying an error.
        assert_eq!(
            refusal_of(json!({ "status": "bogus", "ready": false })),
            Some(json!({ "status": "error", "error": UNUSABLE_REPLY }))
        );
    }
}
