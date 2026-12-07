//! The in-process depot `JobHost` (90.1-10, SC2), replacing the shell's `ShellJobHost`.
//!
//! `ShellJobHost` streamed every job event to Node as a `send` frame and asked Node for each CDN
//! token and manifest request code over `SidecarState::invoke`; Node asked the CM and sent the answer
//! back. [`InProcessJobHost`] answers both in Rust: events go to a sink the caller supplies, the CDN
//! token is answered here (CF-06: none is ever requested), and the request code is asked of the CM on
//! the lease the caller holds, through [`InstallCm`].
//!
//! The depot crate calls [`JobHost::manifest_request_code`] from a `spawn_blocking` worker of its own
//! runtime, so the CM read goes through `asyncapi::call_blocking` (the production [`InstallCm`] does
//! that), which is legal there (A1, 90.1-02).
//!
//! Secret hygiene (T-28-04 / T-90.1-24): nothing here formats a job id, key, token, request code or
//! CDN URL into a log line or an error. Errors are the fixed `BLOCKED_REPLY`, `transient:<word>`
//! (32 ASCII characters at most) and `depot:bad-reply`; the `Debug` render names no field value.

use std::collections::HashMap;
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gamelib_depot::fetch::{BLOCKED_REPLY, TRANSIENT_REPLY_PREFIX};
use gamelib_depot::job::JobEventBody;
use gamelib_depot::{JobEvent, JobHost, TokenRequest};
use serde_json::Value;

use crate::ports::{InstallCm, TIMEOUT};

/// Bound on the per-job event queue. A full queue drops progress, never blocks the job.
pub const EVENT_QUEUE_BOUND: usize = 64;

/// The one short retry a non-droppable event gets on a full queue.
const FULL_QUEUE_RETRY: Duration = Duration::from_millis(2);

/// The error for a request-code reply of the wrong shape.
pub const BAD_REPLY: &str = "depot:bad-reply";

/// EResult 40, Blocked: Steam refused the manifest.
const ERESULT_BLOCKED: i64 = 40;

/// Where the job's events go. Runs on the host's writer thread, in emit order.
pub type EventSink = Box<dyn Fn(JobEvent) + Send>;

/// The branch and depot owners a request code is asked for. The TS refresher
/// (`requestCodeRefresher`, `depotRust/install.ts`) asked for each depot's owner app (falling back
/// to the job's app) on the plan's branch (default `public`); the depot crate passes only the job's
/// app id, so the host carries the rest.
#[derive(Clone, PartialEq, Eq)]
pub struct CodeScope {
    pub branch: String,
    /// Depot id -> owner app id.
    pub owner_by_depot: HashMap<String, String>,
}

impl Default for CodeScope {
    fn default() -> Self {
        Self {
            branch: "public".to_string(),
            owner_by_depot: HashMap::new(),
        }
    }
}

impl CodeScope {
    /// The owners a `depot_job_run` request names (`depots[]` and `retiredDepots[]`, each
    /// `{depotId, ownerAppId}`), on `branch`.
    pub fn from_request(request: &Value, branch: &str) -> Self {
        let mut owner_by_depot = HashMap::new();
        for list in ["depots", "retiredDepots"] {
            for d in request
                .get(list)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let (Some(depot), Some(owner)) = (
                    d.get("depotId").and_then(Value::as_str),
                    d.get("ownerAppId").and_then(Value::as_str),
                ) {
                    owner_by_depot.insert(depot.to_string(), owner.to_string());
                }
            }
        }
        Self {
            branch: branch.to_string(),
            owner_by_depot,
        }
    }
}

/// What [`InProcessJobHost::offer`] did with one event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Queued for the sink.
    Queued,
    /// The queue was full. `retried` is true for a non-droppable event that got its one retry.
    Dropped { retried: bool },
    /// [`InProcessJobHost::finish`] already ran, or the writer is gone.
    Closed,
}

/// Progress ticks and host summaries are superseded by the next one; anything else (planned,
/// warning, stage) is worth one short retry.
pub fn is_droppable(ev: &JobEvent) -> bool {
    matches!(
        ev.body,
        JobEventBody::Progress { .. } | JobEventBody::HostSummary { .. }
    )
}

/// The `JobHost` an install op hands the depot crate. One per job run.
pub struct InProcessJobHost {
    job_id: String,
    lease_id: u32,
    app_id: String,
    scope: CodeScope,
    cm: Arc<dyn InstallCm>,
    tx: Mutex<Option<SyncSender<JobEvent>>>,
    writer: Mutex<Option<thread::JoinHandle<()>>>,
}

impl std::fmt::Debug for InProcessJobHost {
    /// Names no job id, lease, app or owner (T-28-04).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InProcessJobHost").finish_non_exhaustive()
    }
}

impl InProcessJobHost {
    /// A host for `job_id` asking request codes on `lease_id`, every depot owned by `app_id` on the
    /// `public` branch.
    pub fn new(
        job_id: String,
        lease_id: u32,
        app_id: String,
        cm: Arc<dyn InstallCm>,
        sink: EventSink,
    ) -> Arc<Self> {
        Self::with_scope(job_id, lease_id, app_id, CodeScope::default(), cm, sink)
    }

    /// [`Self::new`] with the branch and per-depot owners the request codes are asked for.
    pub fn with_scope(
        job_id: String,
        lease_id: u32,
        app_id: String,
        scope: CodeScope,
        cm: Arc<dyn InstallCm>,
        sink: EventSink,
    ) -> Arc<Self> {
        let (tx, rx) = sync_channel::<JobEvent>(EVENT_QUEUE_BOUND);
        // Bounded by the job: the loop ends when every sender is dropped (finish() or the host going
        // away), and finish() joins it. If the thread cannot start, `rx` is dropped with the closure
        // and every emit answers `Closed`; the job runs on without events.
        let writer = thread::Builder::new()
            .name("depot-events".into())
            .spawn(move || {
                for ev in rx {
                    sink(ev);
                }
            })
            .ok();
        Arc::new(Self {
            job_id,
            lease_id,
            app_id,
            scope,
            cm,
            tx: Mutex::new(Some(tx)),
            writer: Mutex::new(writer),
        })
    }

    /// Queues `ev` with the drop policy: on a full queue a droppable event is dropped, anything else
    /// is retried once after 2 ms and then dropped. Never blocks for longer than that retry.
    pub fn offer(&self, ev: JobEvent) -> Offer {
        let tx = match self.tx.lock() {
            Ok(g) => g.clone(),
            Err(_) => return Offer::Closed,
        };
        let Some(tx) = tx else {
            return Offer::Closed;
        };
        let droppable = is_droppable(&ev);
        match tx.try_send(ev) {
            Ok(()) => Offer::Queued,
            Err(TrySendError::Disconnected(_)) => Offer::Closed,
            Err(TrySendError::Full(_)) if droppable => Offer::Dropped { retried: false },
            Err(TrySendError::Full(ev)) => {
                thread::sleep(FULL_QUEUE_RETRY);
                match tx.try_send(ev) {
                    Ok(()) => Offer::Queued,
                    Err(TrySendError::Disconnected(_)) => Offer::Closed,
                    Err(TrySendError::Full(_)) => Offer::Dropped { retried: true },
                }
            }
        }
    }

    /// Drops the sender and joins the writer, so every queued event has reached the sink before the
    /// caller's next statement (the outcome cannot overtake its events). Idempotent.
    pub fn finish(&self) {
        if let Ok(mut tx) = self.tx.lock() {
            tx.take();
        }
        let handle = self.writer.lock().ok().and_then(|mut w| w.take());
        if let Some(h) = handle {
            let _ = h.join();
        }
    }

    /// True when `job_id` is this host's job or its manifest-summary id (`summary-<appId>`).
    fn is_own_job(&self, job_id: &str) -> bool {
        job_id == self.job_id || job_id.strip_prefix("summary-") == Some(self.app_id.as_str())
    }
}

impl JobHost for InProcessJobHost {
    fn emit(&self, ev: JobEvent) {
        let _ = self.offer(ev);
    }

    /// CF-06: no CDN auth token is ever requested. `""` (no token) for this host's job, `None`
    /// otherwise, as `depotHostRegistration.ts` answered.
    fn cdn_token(&self, req: TokenRequest) -> Result<Option<String>, String> {
        Ok(self.is_own_job(&req.job_id).then(String::new))
    }

    /// Asks the CM on the held lease for the depot's owner app and the scope's branch. Called from
    /// the depot crate's `spawn_blocking` worker.
    fn manifest_request_code(
        &self,
        app_id: &str,
        depot_id: &str,
        manifest_id: &str,
    ) -> Result<Option<String>, String> {
        let owner = self
            .scope
            .owner_by_depot
            .get(depot_id)
            .map(String::as_str)
            .unwrap_or(app_id);
        let (Ok(owner), Ok(depot)) = (owner.parse::<u32>(), depot_id.parse::<u32>()) else {
            return Err(transient("failed"));
        };
        reply_to_code(self.cm.manifest_request_code(
            self.lease_id,
            owner,
            depot,
            manifest_id.to_string(),
            self.scope.branch.clone(),
        ))
    }
}

/// `transient:<reason>`, the reason clipped to 32 ASCII characters: the error the depot crate reads
/// as "could not ask Steam" (a `not_signed_in` reason offers sign-in, anything else a retry).
pub fn transient(reason: &str) -> String {
    let clipped: String = reason.chars().filter(char::is_ascii).take(32).collect();
    format!("{TRANSIENT_REPLY_PREFIX}{clipped}")
}

/// Maps the CM's typed request-code reply to the depot crate's answer, as `depotHostRegistration.ts`
/// and `requestCodeRefresher` did between them:
///
/// - `{ok:true, result:{requestCode}}`: a decimal code other than `0` is `Some`, anything else
///   (no code, `0`, not decimal) is `None` (no code; the crate fails the depot as unavailable);
/// - `{ok:false, eresult:40}` (Blocked): [`BLOCKED_REPLY`], which the crate turns into a skipped depot;
/// - `{ok:false, kind:"leaseUnknown"}` (the session's not-signed-in): `transient:not_signed_in`;
/// - `{ok:false, kind:"timeout"|"network"}`, or the port's own [`TIMEOUT`]: `transient:<kind>`;
/// - any other refusal or infrastructure error: `transient:failed`;
/// - a reply of the wrong shape: [`BAD_REPLY`].
///
/// Nothing in the reply is echoed: every error is a fixed word (T-28-04).
pub fn reply_to_code(reply: Result<Value, String>) -> Result<Option<String>, String> {
    let v = match reply {
        Ok(v) => v,
        Err(e) if e == TIMEOUT => return Err(transient("timeout")),
        Err(_) => return Err(transient("failed")),
    };
    match v.get("ok").and_then(Value::as_bool) {
        Some(true) => {
            let Some(result) = v.get("result").filter(|r| r.is_object()) else {
                return Err(BAD_REPLY.to_string());
            };
            let code = match result.get("requestCode") {
                // A uint64 may arrive as a number; render it as the TS `String()` did.
                Some(Value::Number(n)) => match n.as_u64() {
                    Some(n) => Some(n.to_string()),
                    None => return Err(BAD_REPLY.to_string()),
                },
                Some(other) => reply_to_option(other.clone())?,
                None => None,
            };
            Ok(code.filter(|c| !c.is_empty() && c != "0" && c.bytes().all(|b| b.is_ascii_digit())))
        }
        Some(false) => {
            if v.get("eresult").and_then(Value::as_i64) == Some(ERESULT_BLOCKED) {
                return Err(BLOCKED_REPLY.to_string());
            }
            let not_signed_in = v.get("refusal").and_then(Value::as_str) == Some("not-signed-in");
            match v.get("kind").and_then(Value::as_str) {
                _ if not_signed_in => Err(transient("not_signed_in")),
                Some("leaseUnknown") => Err(transient("not_signed_in")),
                Some(kind @ ("timeout" | "network")) => Err(transient(kind)),
                _ => Err(transient("failed")),
            }
        }
        None => Err(BAD_REPLY.to_string()),
    }
}

/// JSON null is "none"; a string (including `""`, meaning none either) passes through; anything else
/// is [`BAD_REPLY`].
pub fn reply_to_option(v: Value) -> Result<Option<String>, String> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s)),
        _ => Err(BAD_REPLY.to_string()),
    }
}

/// Rejects an install root that is not absolute, has a `.` or `..` segment, or has no `steamapps`
/// component above its leaf (T-73-45 / T-90.1-25). Segments are split on both separators by hand
/// because `Path::components` silently drops interior `.` segments. Moved from the shell's
/// `depot_dispatch.rs`, which calls this copy until its job arms retire (90.1-27).
pub fn guard_install_root(root: &str) -> Result<(), String> {
    let bad = || "depot_job_run:bad-install-root".to_string();
    if !std::path::Path::new(root).is_absolute() {
        return Err(bad());
    }
    let segs: Vec<&str> = root.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    if segs.iter().any(|s| *s == "." || *s == "..") {
        return Err(bad());
    }
    let Some((_leaf, ancestors)) = segs.split_last() else {
        return Err(bad());
    };
    if ancestors
        .iter()
        .any(|s| s.eq_ignore_ascii_case("steamapps"))
    {
        Ok(())
    } else {
        Err(bad())
    }
}
