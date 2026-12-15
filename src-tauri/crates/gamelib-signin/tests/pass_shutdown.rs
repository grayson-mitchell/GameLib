//! The pass holds a shutdown Registrant for its life and a cancelled token ends it inside the exit budget with every
//! in-flight probe aborted (92.2-11, D-17, Convention 4). Paused time: a hung probe would otherwise sit at the 45 s
//! bound, nine times the whole exit budget.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::{ExitBudget, Shutdown};
use gamelib_signin::pass::PASS_REGISTRANT;
use gamelib_signin::source::BoxFuture;
use gamelib_signin::store::{FlagStore, SignInStore, VerdictStore};
use gamelib_signin::{
    run_pass, Epochs, Outcomes, Pass, PassDeps, ProbeAnswer, SourceError, VerdictSource,
};
use serde_json::Value;
use tokio::time::{timeout, Instant};

/// A store whose probe (and optionally whose signed-in read) never settles.
struct Hung {
    store: SignInStore,
    hang_logged_in: bool,
    starts: Arc<AtomicUsize>,
    aborts: Arc<AtomicUsize>,
}

impl VerdictSource for Hung {
    fn store(&self) -> SignInStore {
        self.store
    }

    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
        let hang = self.hang_logged_in;
        Box::pin(async move {
            if hang {
                std::future::pending::<()>().await;
            }
            Ok(true)
        })
    }

    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        Box::pin(std::future::pending())
    }

    fn abort(&self) {
        self.aborts.fetch_add(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct Frames(Mutex<usize>);

impl FrontendEmitter for Frames {
    fn emit(&self, _channel: &str, _args: Vec<Value>) {
        *self.0.lock().unwrap() += 1;
    }
}

struct NoFlags;

impl FlagStore for NoFlags {
    fn expired(&self, _store: VerdictStore) -> Option<bool> {
        None
    }

    fn set_expired(&self, _store: VerdictStore, _expired: bool) {
        panic!("a cancelled pass must apply no verdict");
    }
}

struct Rig {
    deps: Arc<PassDeps>,
    shutdown: Shutdown,
    outcomes: Arc<Outcomes>,
    frames: Arc<Frames>,
    starts: Arc<AtomicUsize>,
    aborts: Arc<AtomicUsize>,
}

fn rig(hang_logged_in: bool) -> Rig {
    let shutdown = Shutdown::new();
    let epochs = Arc::new(Epochs::new());
    let frames = Arc::new(Frames::default());
    let outcomes = Arc::new(Outcomes::new(epochs.clone(), frames.clone()));
    let starts = Arc::new(AtomicUsize::new(0));
    let aborts = Arc::new(AtomicUsize::new(0));
    let sources = SignInStore::ALL
        .iter()
        .map(|&store| {
            Arc::new(Hung {
                store,
                hang_logged_in,
                starts: starts.clone(),
                aborts: aborts.clone(),
            }) as Arc<dyn VerdictSource>
        })
        .collect();
    Rig {
        deps: Arc::new(PassDeps::new(
            sources,
            epochs,
            outcomes.clone(),
            Arc::new(NoFlags),
            shutdown.clone(),
        )),
        shutdown,
        outcomes,
        frames,
        starts,
        aborts,
    }
}

async fn settle() {
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_token_ends_a_running_pass_inside_the_exit_budget_with_every_probe_aborted() {
    let rig = rig(false);
    let pass = {
        let deps = rig.deps.clone();
        tokio::spawn(async move { run_pass(&deps).await })
    };
    settle().await;
    assert_eq!(rig.starts.load(Ordering::SeqCst), 5, "all five probes run");
    assert_eq!(rig.aborts.load(Ordering::SeqCst), 0);

    let began = Instant::now();
    // The exit path: cancel the token and look at who still holds work. The pass is the one registrant, so it is
    // registered while it runs.
    let held_at_cancel = rig.shutdown.drain(Duration::ZERO);
    assert_eq!(held_at_cancel, vec![PASS_REGISTRANT]);

    let labels = timeout(ExitBudget::DEFAULT.drain_budget(), pass)
        .await
        .expect("the pass outlived the exit budget")
        .unwrap();
    assert!(
        began.elapsed() < ExitBudget::DEFAULT.drain_budget(),
        "{:?}",
        began.elapsed()
    );
    assert!(labels.is_empty(), "no store reports an outcome: {labels:?}");
    assert_eq!(
        rig.aborts.load(Ordering::SeqCst),
        5,
        "abort is called once per store"
    );
    assert!(rig.outcomes.snapshot().is_empty(), "nothing was recorded");
    assert_eq!(*rig.frames.0.lock().unwrap(), 0, "nothing was published");
    assert!(
        rig.shutdown.drain(Duration::ZERO).is_empty(),
        "the registrant is released once the pass returned"
    );
}

#[tokio::test(start_paused = true)]
async fn a_pass_stuck_reading_who_is_signed_in_still_ends_with_the_token() {
    let rig = rig(true);
    let pass = {
        let deps = rig.deps.clone();
        tokio::spawn(async move { run_pass(&deps).await })
    };
    settle().await;
    assert_eq!(rig.starts.load(Ordering::SeqCst), 0, "no probe has started");
    rig.shutdown.token().cancel();
    let labels = timeout(ExitBudget::DEFAULT.drain_budget(), pass)
        .await
        .expect("the pass outlived the exit budget")
        .unwrap();
    assert!(labels.is_empty());
    assert_eq!(rig.starts.load(Ordering::SeqCst), 0);
    assert_eq!(
        rig.aborts.load(Ordering::SeqCst),
        0,
        "nothing was in flight to abort"
    );
    assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_token_cancelled_before_the_call_starts_no_probe() {
    let rig = rig(false);
    rig.shutdown.token().cancel();
    let labels = run_pass(&rig.deps).await;
    assert!(labels.is_empty());
    assert_eq!(rig.starts.load(Ordering::SeqCst), 0, "no probe started");
    assert_eq!(rig.aborts.load(Ordering::SeqCst), 0);
    assert!(
        rig.shutdown.drain(Duration::ZERO).is_empty(),
        "the registrant is released on the early return too"
    );
}

#[tokio::test(start_paused = true)]
async fn the_owner_starts_nothing_and_holds_nothing_after_the_token_is_cancelled() {
    let rig = rig(false);
    let owner = Pass::new();
    rig.shutdown.token().cancel();
    owner.request_with(rig.deps.clone());
    owner.request_with(rig.deps.clone());
    settle().await;
    assert_eq!(rig.starts.load(Ordering::SeqCst), 0);
    assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
    // The latch was released, so a later request is accepted rather than coalesced into a pass that never ends.
    owner.request_with(rig.deps.clone());
    settle().await;
    assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
}
