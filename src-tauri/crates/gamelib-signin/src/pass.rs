//! The bounded boot probe pass and its single-flight owner (`signInProbe/pass.ts`, Phase 92.2 D-22).
//!
//! Five probes (Epic, GOG, Amazon, Humble, Steam) run in parallel inside one window of
//! [`SIGN_IN_PROBE_BOUND_MS`]. A probe that has not settled by the bound is aborted and records `unknown`, which never
//! writes: a timeout is not evidence of a signed-out store. Each settled probe applies its verdict behind the epoch
//! fence, records its own outcome and publishes the map at once (a fast store never waits on a slow sibling). A
//! `stale` verdict records nothing.
//!
//! Shutdown contract (Convention 4, D-17): [`run_pass`] holds a `gamelib_core::shutdown` Registrant for its whole
//! life. When the token is cancelled every in-flight source is aborted, no verdict is applied and the pass returns
//! at once, so it ends well inside `ExitBudget::DEFAULT`. The pass spawns no child and no timer of its own: the only
//! timers are the bound sleeps of each probe and each signed-in read, dropped with them, and the owner's two short-lived
//! tasks are bounded by the same token.
//!
//! [`Pass`] is the owner: single-flight (a request during a pass queues exactly one re-run), edge-gated (only a
//! non-online to online edge starts a pass, never a timer) and held back by an optional seed (`when_ready`).

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::join_all;
use futures_util::FutureExt;
use gamelib_core::shutdown::Shutdown;
use tokio::sync::watch;
use tokio::time::{sleep, Instant};

use crate::epochs::Epochs;
use crate::outcomes::Outcomes;
use crate::source::{BoxFuture, ProbeAnswer, SourceError, VerdictSource};
use crate::store::{FlagStore, SignInProbeOutcome, SignInStore, VerdictStore};
use crate::verdict::{apply_verdict_then, SignInVerdict};

/// The single bound for every store's probe: Rust's `KEYRING_READ_TIMEOUT`, the floor REQ-34.4.1-GAP-11 names.
pub const SIGN_IN_PROBE_BOUND_MS: u64 = 45_000;

/// The name the pass holds in the shutdown registry while it runs.
pub const PASS_REGISTRANT: &str = "signin-probe-pass";

fn store_label(store: SignInStore) -> &'static str {
    match store {
        SignInStore::Legendary => "legendary",
        SignInStore::Gog => "gog",
        SignInStore::Nile => "nile",
        SignInStore::Humble => "humble",
        SignInStore::Steam => "steam",
    }
}

/// Races `run` against the bound (`boundedSignInProbe`). `unknown` when `run` has not settled by the bound, and also
/// when it settled at or after it: the boundary is decided by elapsed time, not by which side of the race won, so a
/// probe answering exactly at the bound is `unknown` on every scheduler and `on_bound` (the abort) still fires. The
/// bound is polled first so a tie always goes to it.
pub async fn bounded_probe<F>(run: F, on_bound: impl FnOnce()) -> SignInProbeOutcome
where
    F: Future<Output = SignInProbeOutcome>,
{
    let started = Instant::now();
    let bound = sleep(Duration::from_millis(SIGN_IN_PROBE_BOUND_MS));
    tokio::pin!(bound);
    tokio::pin!(run);
    tokio::select! {
        biased;
        _ = &mut bound => {
            on_bound();
            SignInProbeOutcome::Unknown
        }
        outcome = &mut run => {
            if started.elapsed() >= Duration::from_millis(SIGN_IN_PROBE_BOUND_MS) {
                SignInProbeOutcome::Unknown
            } else {
                outcome
            }
        }
    }
}

/// Takes a finished line. Only store, outcome and verdict words, a flag and a duration are ever in one: no account, no token
/// and no text of a failure.
pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// Everything one pass reads, shared so the owner can run it from a spawned task.
#[derive(Clone)]
pub struct PassDeps {
    /// One source per store; sorted into store order (Epic, GOG, Amazon, Humble, Steam) so probes start and publish
    /// in the TypeScript's order.
    sources: Vec<Arc<dyn VerdictSource>>,
    pub epochs: Arc<Epochs>,
    pub outcomes: Arc<Outcomes>,
    pub flags: Arc<dyn FlagStore>,
    pub shutdown: Shutdown,
    /// Where each probe's one line goes; none by default.
    log: Option<LogSink>,
}

impl PassDeps {
    pub fn new(
        mut sources: Vec<Arc<dyn VerdictSource>>,
        epochs: Arc<Epochs>,
        outcomes: Arc<Outcomes>,
        flags: Arc<dyn FlagStore>,
        shutdown: Shutdown,
    ) -> Self {
        sources.sort_by_key(|source| source.store());
        Self {
            sources,
            epochs,
            outcomes,
            flags,
            shutdown,
            log: None,
        }
    }

    /// Logs one line per probe to `log`.
    pub fn with_log(mut self, log: LogSink) -> Self {
        self.log = Some(log);
        self
    }
}

/// The stores that answer signed in. Every source is asked at once; one that fails, or has not answered within
/// [`SIGN_IN_PROBE_BOUND_MS`], counts as signed out for this pass only and the others still probe. The bound keeps a read
/// that never settles (a lost shell reply, a view awaiting its seed) from holding the pass, and with it the owner's
/// single-flight latch, until exit (Convention 4 rule 4: nothing started at boot waits without a limit; WR-19).
async fn logged_in_sources(deps: &PassDeps) -> Vec<Arc<dyn VerdictSource>> {
    let bound = Duration::from_millis(SIGN_IN_PROBE_BOUND_MS);
    let answers = join_all(deps.sources.iter().map(|source| async move {
        let asked = tokio::time::timeout(
            bound,
            AssertUnwindSafe(async { source.is_logged_in().await }).catch_unwind(),
        )
        .await;
        matches!(asked, Ok(Ok(Ok(true))))
    }))
    .await;
    deps.sources
        .iter()
        .zip(answers)
        .filter(|(_, signed_in)| *signed_in)
        .map(|(source, _)| source.clone())
        .collect()
}

/// What the probe's answer carried besides its outcome, read once the probe settles. A bound that fires first
/// leaves both unset.
#[derive(Default)]
struct Carried {
    applied: Option<bool>,
    epoch: Option<u64>,
}

/// One store: probe within the bound, apply, record and publish. `None` when the shutdown token ended it.
async fn probe_store(deps: &PassDeps, source: &Arc<dyn VerdictSource>) -> Option<String> {
    let store = source.store();
    let token = deps.shutdown.token();
    // Captured before the probe starts: a sign-in that completes while it is in flight moves the epoch and the
    // verdict is refused (T-49-10).
    let epoch = deps.epochs.capture(store);
    let carried = Mutex::new(Carried::default());
    let started = Instant::now();
    let bound_reached = AtomicBool::new(false);

    let run = async {
        let answered: Result<Result<ProbeAnswer, SourceError>, _> =
            AssertUnwindSafe(async { source.probe().await })
                .catch_unwind()
                .await;
        match answered {
            Ok(Ok(answer)) => {
                let mut carried = carried.lock().unwrap_or_else(|e| e.into_inner());
                match answer {
                    ProbeAnswer::Outcome(_) => {}
                    ProbeAnswer::WithEpoch { epoch, .. } => carried.epoch = epoch,
                    ProbeAnswer::Applied { applied, .. } => carried.applied = Some(applied),
                }
                answer.outcome()
            }
            // A rejected or panicking probe is `unknown`, never a write.
            _ => SignInProbeOutcome::Unknown,
        }
    };
    let bounded = bounded_probe(run, || {
        bound_reached.store(true, Ordering::Relaxed);
        source.abort();
    });
    let outcome = tokio::select! {
        biased;
        _ = token.cancelled() => {
            source.abort();
            return None;
        }
        outcome = bounded => outcome,
    };

    let carried = carried.lock().unwrap_or_else(|e| e.into_inner());
    // The outcome is recorded behind the epoch fence, in the same step as the check (and the flag write): a sign-in on
    // another thread cannot land between them and have its `healthy` overwritten (T-49-10, WR-17).
    let record = || deps.outcomes.record(store, Some(outcome));
    // A flag store that panics is this store's `error` and the siblings carry on (IN-17). The epoch fence reads through a
    // poisoned lock, so the next sign-in still works.
    let decided = std::panic::catch_unwind(AssertUnwindSafe(|| {
        if store == SignInStore::Humble {
            // Rust already wrote (or declined to write) the verdict: stale when it says so or when the fence moved.
            if carried.applied == Some(false) || deps.epochs.guarded(store, epoch, record).is_none()
            {
                return SignInVerdict::Stale;
            }
            return SignInVerdict::Unchanged;
        }
        if carried
            .epoch
            .is_some_and(|rust_epoch| !deps.epochs.observe_external(store, rust_epoch))
        {
            // The verdict belongs to a Rust session an answer the pass has already seen replaced: nothing is written.
            return SignInVerdict::Stale;
        }
        match VerdictStore::try_from(store) {
            Ok(verdict_store) => apply_verdict_then(
                verdict_store,
                outcome,
                epoch,
                &deps.epochs,
                deps.flags.as_ref(),
                record,
            ),
            Err(_) if deps.epochs.guarded(store, epoch, record).is_none() => SignInVerdict::Stale,
            Err(_) => SignInVerdict::Unchanged,
        }
    }));
    let verdict = decided.as_ref().map_or("error", |verdict| verdict.label());
    if let Some(log) = &deps.log {
        log(&format!(
            "sign-in probe: {} {} verdict={verdict} bound={} elapsedMs={}",
            store_label(store),
            outcome_label(outcome),
            bound_reached.load(Ordering::Relaxed),
            started.elapsed().as_millis()
        ));
    }
    match decided {
        Err(_) => return Some(format!("{}:error", store_label(store))),
        Ok(SignInVerdict::Stale) => return Some(format!("{}:stale", store_label(store))),
        Ok(_) => {}
    }
    // Per store, immediately: a fast store's verdict reaches the renderer without waiting on a slower sibling.
    deps.outcomes.publish();
    Some(format!("{}:{}", store_label(store), outcome_label(outcome)))
}

fn outcome_label(outcome: SignInProbeOutcome) -> &'static str {
    match outcome {
        SignInProbeOutcome::Healthy => "healthy",
        SignInProbeOutcome::Expired => "expired",
        SignInProbeOutcome::Unknown => "unknown",
    }
}

/// One pass: probe every signed-in store in parallel. Returns the `store:outcome` labels (what the TypeScript logs),
/// empty when the shutdown token ended it. Holds a shutdown Registrant for its whole life.
pub async fn run_pass(deps: &PassDeps) -> Vec<String> {
    let _registrant = deps.shutdown.register(PASS_REGISTRANT);
    let token = deps.shutdown.token();
    if token.is_cancelled() {
        return Vec::new();
    }
    let signed_in = tokio::select! {
        biased;
        _ = token.cancelled() => return Vec::new(),
        signed_in = logged_in_sources(deps) => signed_in,
    };
    join_all(signed_in.iter().map(|source| probe_store(deps, source)))
        .await
        .into_iter()
        .flatten()
        .collect()
}

#[derive(Default)]
struct OwnerState {
    in_flight: bool,
    rerun_pending: bool,
    started: bool,
    online: bool,
    deps: Option<Arc<PassDeps>>,
    ready: Option<watch::Receiver<bool>>,
}

/// One pass owner per boot (D-05): the single-flight latch and the edge state are fields of the instance, so two
/// owners never share a latch.
#[derive(Clone, Default)]
pub struct Pass {
    state: Arc<Mutex<OwnerState>>,
}

/// Clears the in-flight latch if the pass task unwinds. A clean exit releases the latch itself, in the same critical
/// section as its re-run decision ([`settle`]), and disarms this guard: a guard that cleared the latch again on drop
/// would wipe a re-run (or a whole new pass's latch) a request on another thread set in between.
struct InFlight {
    owner: Arc<Mutex<OwnerState>>,
    armed: bool,
}

impl Drop for InFlight {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = self.owner.lock().unwrap_or_else(|e| e.into_inner());
        state.in_flight = false;
        state.rerun_pending = false;
    }
}

/// The owner's decision once a pass settled, made and acted on under one lock: `true` runs the queued re-run (the latch
/// stays held); `false` releases the latch, so a request that arrives after this sees no pass in flight and starts one.
/// The TypeScript decided and released in one synchronous `.finally`; on a multi-thread runtime two critical sections
/// would leave a window in which a request coalesces into a re-run that is then cleared and lost.
fn settle(owner: &Mutex<OwnerState>, cancelled: bool) -> bool {
    let mut state = owner.lock().unwrap_or_else(|e| e.into_inner());
    if state.rerun_pending && !cancelled {
        state.rerun_pending = false;
        return true;
    }
    state.in_flight = false;
    state.rerun_pending = false;
    false
}

impl Pass {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, OwnerState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Single-flight request over the deps `start` configured. `false` (and nothing runs) before `start`: callers can
    /// fire early, so this is a no-op, but a visible one.
    pub fn request(&self) -> bool {
        let Some(deps) = self.lock().deps.clone() else {
            return false;
        };
        self.request_with(deps);
        true
    }

    /// Single-flight request over explicit deps. While a pass is in flight this only sets a flag; the pass runs once
    /// more when it settles, however many requests arrived. Spawns on the current tokio runtime.
    pub fn request_with(&self, deps: Arc<PassDeps>) {
        {
            let mut state = self.lock();
            if state.in_flight {
                state.rerun_pending = true;
                return;
            }
            state.in_flight = true;
        }
        let owner = self.state.clone();
        tokio::spawn(async move {
            let mut latch = InFlight {
                owner: owner.clone(),
                armed: true,
            };
            loop {
                run_pass(&deps).await;
                if !settle(&owner, deps.shutdown.token().is_cancelled()) {
                    break;
                }
            }
            latch.armed = false;
        });
    }

    /// Registration only: the first call configures the deps, remembers the connectivity state and, when already
    /// online, queues one request. Returns `true` the first time and `false` on every later call (one listener).
    /// `when_ready` is a seed that settles once everything the first pass reads has arrived; every request the owner
    /// starts waits for it, and a seed that fails still releases it (the caller maps its result to `()`).
    pub fn start(
        &self,
        deps: Arc<PassDeps>,
        online: bool,
        when_ready: Option<BoxFuture<'static, ()>>,
    ) -> bool {
        let shutdown = deps.shutdown.clone();
        {
            let mut state = self.lock();
            if state.started {
                return false;
            }
            state.started = true;
            state.online = online;
            state.deps = Some(deps);
            if let Some(seed) = when_ready {
                let (settled, ready) = watch::channel(false);
                state.ready = Some(ready);
                let token = shutdown.token();
                tokio::spawn(async move {
                    tokio::select! {
                        biased;
                        _ = token.cancelled() => {}
                        _ = seed => { let _ = settled.send(true); }
                    }
                });
            }
        }
        if online {
            // The first run is deferred one turn (the TypeScript's `setImmediate`), never run inside `start`.
            let owner = self.clone();
            tokio::spawn(async move { owner.request_when_ready() });
        }
        true
    }

    /// A connectivity change. Only a non-online to online edge starts a pass; a repeated `online` is not an edge.
    pub fn on_connectivity(&self, status: &str) {
        let edge = {
            let mut state = self.lock();
            let edge = status == "online" && !state.online;
            state.online = status == "online";
            edge
        };
        if edge {
            self.request_when_ready();
        }
    }

    fn request_when_ready(&self) {
        let (ready, shutdown) = {
            let state = self.lock();
            (
                state.ready.clone(),
                state.deps.as_ref().map(|deps| deps.shutdown.clone()),
            )
        };
        let owner = self.clone();
        let (Some(mut ready), Some(shutdown)) = (ready, shutdown) else {
            owner.request();
            return;
        };
        let token = shutdown.token();
        tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = token.cancelled() => {}
                seeded = ready.wait_for(|settled| *settled) => {
                    if seeded.is_ok() {
                        drop(seeded);
                        owner.request();
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_flight() -> Arc<Mutex<OwnerState>> {
        Arc::new(Mutex::new(OwnerState {
            in_flight: true,
            ..OwnerState::default()
        }))
    }

    #[test]
    fn settling_with_a_queued_rerun_keeps_the_latch_and_runs_once_more() {
        let owner = in_flight();
        owner.lock().unwrap().rerun_pending = true;
        assert!(settle(&owner, false));
        let state = owner.lock().unwrap();
        assert!(state.in_flight && !state.rerun_pending);
    }

    #[test]
    fn a_request_after_the_latch_release_is_not_lost_to_the_guard() {
        // WR-16: the pass settled with nothing queued and released the latch ...
        let owner = in_flight();
        let latch = InFlight {
            owner: owner.clone(),
            armed: true,
        };
        assert!(!settle(&owner, false));
        assert!(!owner.lock().unwrap().in_flight);
        // ... then a request on another thread takes the latch for its own pass and one more request coalesces into
        // it, before the first task's guard is dropped.
        {
            let mut state = owner.lock().unwrap();
            state.in_flight = true;
            state.rerun_pending = true;
        }
        let mut latch = latch;
        latch.armed = false;
        drop(latch);
        let state = owner.lock().unwrap();
        assert!(
            state.in_flight && state.rerun_pending,
            "the disarmed guard leaves the new pass's latch and its queued re-run alone"
        );
    }

    #[test]
    fn an_unwinding_pass_still_releases_the_latch() {
        let owner = in_flight();
        owner.lock().unwrap().rerun_pending = true;
        drop(InFlight {
            owner: owner.clone(),
            armed: true,
        });
        let state = owner.lock().unwrap();
        assert!(!state.in_flight && !state.rerun_pending);
    }

    #[test]
    fn a_cancelled_token_releases_the_latch_with_a_rerun_queued() {
        let owner = in_flight();
        owner.lock().unwrap().rerun_pending = true;
        assert!(!settle(&owner, true));
        let state = owner.lock().unwrap();
        assert!(!state.in_flight && !state.rerun_pending);
    }
}
