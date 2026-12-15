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
//! timers are the per-probe bound sleeps, dropped with their probe, and the owner's two short-lived tasks are
//! bounded by the same token.
//!
//! [`Pass`] is the owner: single-flight (a request during a pass queues exactly one re-run), edge-gated (only a
//! non-online to online edge starts a pass, never a timer) and held back by an optional seed (`when_ready`).

use std::future::Future;
use std::panic::AssertUnwindSafe;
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
use crate::verdict::{apply_verdict, SignInVerdict};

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
        }
    }
}

/// The stores that answer signed in. Every source is asked at once; one that fails counts as signed out for this
/// pass only and the others still probe.
async fn logged_in_sources(deps: &PassDeps) -> Vec<Arc<dyn VerdictSource>> {
    let answers = join_all(deps.sources.iter().map(|source| async move {
        let asked = AssertUnwindSafe(source.is_logged_in()).catch_unwind().await;
        matches!(asked, Ok(Ok(true)))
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

enum Settled {
    Stale,
    Unchanged,
    Verdict(SignInVerdict),
}

/// One store: probe within the bound, apply, record and publish. `None` when the shutdown token ended it.
async fn probe_store(deps: &PassDeps, source: &Arc<dyn VerdictSource>) -> Option<String> {
    let store = source.store();
    let token = deps.shutdown.token();
    // Captured before the probe starts: a sign-in that completes while it is in flight moves the epoch and the
    // verdict is refused (T-49-10).
    let epoch = deps.epochs.capture(store);
    let carried = Mutex::new(Carried::default());

    let run = async {
        let answered: Result<Result<ProbeAnswer, SourceError>, _> =
            AssertUnwindSafe(source.probe()).catch_unwind().await;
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
    let bounded = bounded_probe(run, || source.abort());
    let outcome = tokio::select! {
        biased;
        _ = token.cancelled() => {
            source.abort();
            return None;
        }
        outcome = bounded => outcome,
    };

    let carried = carried.lock().unwrap_or_else(|e| e.into_inner());
    let settled = if store == SignInStore::Humble {
        // Rust already wrote (or declined to write) the verdict: stale when it says so or when the fence moved.
        if carried.applied == Some(false) || !deps.epochs.is_current(store, epoch) {
            Settled::Stale
        } else {
            Settled::Unchanged
        }
    } else if carried
        .epoch
        .is_some_and(|rust_epoch| !deps.epochs.observe_external(store, rust_epoch))
    {
        // The verdict belongs to a Rust session an answer the pass has already seen replaced: nothing is written.
        Settled::Stale
    } else {
        match VerdictStore::try_from(store) {
            Ok(verdict_store) => Settled::Verdict(apply_verdict(
                verdict_store,
                outcome,
                epoch,
                &deps.epochs,
                deps.flags.as_ref(),
            )),
            Err(_) => Settled::Unchanged,
        }
    };
    if matches!(
        settled,
        Settled::Stale | Settled::Verdict(SignInVerdict::Stale)
    ) {
        return Some(format!("{}:stale", store_label(store)));
    }
    deps.outcomes.record(store, Some(outcome));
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

/// Clears the in-flight latch even if the pass task unwinds.
struct InFlight(Arc<Mutex<OwnerState>>);

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.in_flight = false;
        state.rerun_pending = false;
    }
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
            let _latch = InFlight(owner.clone());
            loop {
                run_pass(&deps).await;
                let mut state = owner.lock().unwrap_or_else(|e| e.into_inner());
                if state.rerun_pending && !deps.shutdown.token().is_cancelled() {
                    state.rerun_pending = false;
                } else {
                    break;
                }
            }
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
