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
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use gamelib_steamfiles::acf;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::errors::{classify_depot_error, DepotStatus, Thrown};
use crate::job::{download_steam_depots, random_job_id, DownloadOpts};
use crate::location::resolve_steam_install_target;
use crate::plan::{CancelToken, PlanOpts};
use crate::ports::{Acquired, InstallCm, InstallCtx, LibOwner};
use crate::update::UpdateSettings;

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

/// Releases the lease on every exit path, including an abort and a panic (the 90 IN-03 class).
struct LeaseGuard {
    cm: Arc<dyn InstallCm>,
    lease_id: u32,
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
/// lesson: no durable step is skipped by the cut). Dropping the watch stops its thread.
struct ShutdownWatch {
    done: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ShutdownWatch {
    fn start(ctx: &InstallCtx, slot: &Arc<RunSlot>) -> ShutdownWatch {
        let token = ctx.shutdown.token();
        let (done, ended) = tokio::sync::oneshot::channel::<()>();
        let slot = slot.clone();
        let thread = std::thread::Builder::new()
            .name("gamelib-install-shutdown".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().build() else {
                    log::warn!(
                        "SteamGame: no shutdown watch for appId {}; a quit will not cancel it",
                        slot.app_id
                    );
                    return;
                };
                if rt.block_on(token.run_until_cancelled(ended)).is_none() {
                    log::info!(
                        "SteamGame: shutting down; cancelling the native install of appId {}",
                        slot.app_id
                    );
                    slot.abort();
                }
            });
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(_) => {
                log::warn!("SteamGame: the shutdown watch did not start; a quit will not cancel this install");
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
    let client = ctx.cm.ensure_client_ready(app_id);
    slot.begin();
    if slot.is_aborted() {
        return json!({ "result": status("abort") });
    }
    if client.get("ready") != Some(&Value::Bool(true)) {
        return json!({ "result": error_result(format!("Steam client not ready for appId {app_id}")) });
    }

    let acquired = ctx.cm.acquire(USER_INSTALL, Some(app_id));
    let lease_id = match acquired {
        Acquired::Granted { lease_id, .. } => lease_id,
        Acquired::Refused { .. } => {
            return json!({ "result": error_result("not signed in") });
        }
    };
    let _lease = LeaseGuard {
        cm: ctx.cm.clone(),
        lease_id,
    };

    let resolved = match resolve_steam_install_target(
        ctx,
        &settings.default_steam_path,
        app_id,
        args.install_args.path.as_deref(),
    ) {
        Ok(resolved) => resolved,
        Err(e) => {
            let classified = classify_depot_error(&Thrown::error(e.to_string()), &ctx.catalog);
            return json!({ "result": error_result(classified.message) });
        }
    };
    // D-UAT-05: a cancel during the target resolve stops here, before any breadcrumb or job.
    if slot.is_aborted() {
        return json!({ "result": status("abort") });
    }
    let target = args
        .target_steamapps_dir_override
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| resolved.target_steamapps_dir.clone());

    // Pitfall 3 / 90 CR-01: the breadcrumb is on disk before the download starts, and a failed write
    // ends the run before any job.
    let installed_at_start = read_installed_at_start(&target, app_id);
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

    let opts = DownloadOpts {
        plan: PlanOpts {
            os: args.os.clone(),
            target_steamapps_dir: target.clone(),
            installdir: resolved.installdir.clone(),
            default_steam_path: Some(settings.default_steam_path.clone()),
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
        // D-UAT-09: the entry reads incomplete and resumable for the rest of this session.
        let mark = json!({ "appId": app_id, "op": "markIncomplete" });
        if let Err(e) = ctx.owner.op("steamlib_resume", mark) {
            log::warn!("SteamGame: appId {app_id} was cancelled but not marked incomplete");
            return json!({ "result": error_result(e) });
        }
        return json!({ "result": status("abort") });
    }
    if outcome.status == DepotStatus::Error {
        let error = outcome.error.clone().unwrap_or_default();
        log::warn!("SteamGame: depot install failed for appId {app_id}");
        // 37-02 (D-06/D-07): the classifier's affordance is forwarded untouched.
        let mut result = error_result(error);
        if let Some(action) = outcome.error_action {
            result["errorAction"] = json!(action);
        }
        return json!({ "result": result });
    }
    let clear = json!({ "appId": app_id, "op": "clear" });
    if let Err(e) = ctx.owner.op("steamlib_resume", clear) {
        return json!({ "result": error_result(e) });
    }
    let manifest_path = target.join(format!("appmanifest_{app_id}.acf"));
    json!({
        "result": status("done"),
        "handoff": {
            "manifestPath": manifest_path.to_string_lossy(),
            "skippedDepots": outcome.skipped_depots.unwrap_or_default(),
        },
    })
}
