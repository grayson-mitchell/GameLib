//! The clone core's single-flight map and its per-boot signer (`createRunnerCloneFlights` of `runnerClone.ts` and
//! `createOverlayRunnerCloneFlights` of `overlayRunnerClone.ts`, Phase 97.1-05).
//!
//! Two concurrent [`ensure_runner`](super::build::ensure_runner) calls for the same runner directory share one clone: the
//! first call runs it, the second awaits the same answer (STM-05, resolved explicit). A call for another build, or for the
//! other policy (its own runners root), runs its own flight. The TypeScript kept one `Map` per boot in each of its two
//! modules; here it is one value the context owns, so the state is per boot as it was and a second [`RunnerFlights`] has
//! its own map.
//!
//! The flights also own the [`Signer`]: its plist counter is per boot, so the entitlement plists of two concurrent builds
//! never share a name inside one partial directory (they have separate partials, and the counter keeps names unique in
//! any case). And they own the [`Removals`], so that no removal a flight left behind can reach into a later flight's
//! runner.
//!
//! An entry lives exactly as long as its flight: the leader removes it when the flight settles or when the leader's own
//! future is dropped, so an interrupted call never leaves a key behind that [`RunnerFlights::in_flight_keys`] would report
//! (the prune skips a partial whose runner is in flight).

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;

use super::build::CloneOutcome;
use super::sign::Signer;

type Cell = Arc<OnceCell<CloneOutcome>>;

/// What [`Removals::run`] answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Removal {
    /// The removal ran to its end with this answer; `false` too when its task was lost.
    Done(bool),
    /// The quit token fired. The removal never ran, or it still runs on and nothing waits for it.
    Cancelled,
}

/// The multi-file removals of one flight table (WR-02): one at a time, on the blocking pool, raced against the quit token.
///
/// - **No registrant.** A removal is safe to cut anywhere: a half-deleted runner fails its next verify, or is pruned again.
///   Holding one would make a quit wait for a 1 GB deletion that does not fit the exit budget.
/// - **One at a time, under a lock the blocking closure owns.** A caller dropped without a quit leaves its removal queued or
///   running; the lock outlives that caller because the future never holds it. A new flight takes it
///   ([`Removals::settled`]) before it looks at its runner directory, so such a removal can never delete a runner a later
///   call built at the same path.
/// - **A quit abandons the wait.** The call answers inside the exit budget (`remove_dir_all` cannot be interrupted), and a
///   removal still queued when the quit fires does nothing.
#[derive(Default)]
pub(crate) struct Removals {
    lock: Arc<tokio::sync::Mutex<()>>,
}

impl Removals {
    /// Runs `work` on the blocking pool once every earlier removal has ended.
    pub(crate) async fn run<F>(&self, token: &CancellationToken, work: F) -> Removal
    where
        F: FnOnce() -> bool + Send + 'static,
    {
        if token.is_cancelled() {
            return Removal::Cancelled;
        }
        let held = tokio::select! {
            biased;
            () = token.cancelled() => return Removal::Cancelled,
            held = Arc::clone(&self.lock).lock_owned() => held,
        };
        let quit = token.clone();
        let task = tokio::task::spawn_blocking(move || {
            // Owned by the closure, never by the future: the lock is held until the removal ends, whoever still waits.
            let _held = held;
            !quit.is_cancelled() && work()
        });
        tokio::select! {
            biased;
            () = token.cancelled() => Removal::Cancelled,
            done = task => Removal::Done(done.unwrap_or(false)),
        }
    }

    /// Waits until no removal is running or queued. `false` when the quit token fired first.
    pub(crate) async fn settled(&self, token: &CancellationToken) -> bool {
        tokio::select! {
            biased;
            () = token.cancelled() => false,
            _held = self.lock.lock() => true,
        }
    }
}

/// One single-flight map per boot, and the boot's entitlement signer.
#[derive(Default)]
pub struct RunnerFlights {
    in_flight: Mutex<HashMap<String, Cell>>,
    signer: Signer,
    removals: Removals,
}

/// Removes the leader's entry when the leader's future ends, however it ends.
struct Leader<'a> {
    flights: &'a RunnerFlights,
    key: &'a str,
    cell: Cell,
}

impl Drop for Leader<'_> {
    fn drop(&mut self) {
        let mut map = self
            .flights
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if map
            .get(self.key)
            .is_some_and(|held| Arc::ptr_eq(held, &self.cell))
        {
            map.remove(self.key);
        }
    }
}

impl RunnerFlights {
    /// An empty map and a fresh signer; nothing else is allocated.
    pub fn new() -> RunnerFlights {
        RunnerFlights::default()
    }

    /// The boot's signer (plist sequence numbers start at 1 and count up).
    pub fn signer(&self) -> &Signer {
        &self.signer
    }

    /// This table's removals, run one at a time.
    pub(crate) fn removals(&self) -> &Removals {
        &self.removals
    }

    /// The runner directories a flight is running for right now.
    pub fn in_flight_keys(&self) -> Vec<String> {
        self.in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }

    /// Runs `build` for `key` unless a flight for `key` is already running, in which case this call awaits that flight's
    /// answer and `build` is never called. The answer is the same value for every caller of one flight.
    pub async fn share<F, Fut>(&self, key: &str, build: F) -> CloneOutcome
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = CloneOutcome>,
    {
        let (cell, leads) = {
            let mut map = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            match map.get(key) {
                Some(cell) => (Arc::clone(cell), false),
                None => {
                    let cell: Cell = Arc::new(OnceCell::new());
                    map.insert(key.to_string(), Arc::clone(&cell));
                    (cell, true)
                }
            }
        };
        let _leader = leads.then(|| Leader {
            flights: self,
            key,
            cell: Arc::clone(&cell),
        });
        cell.get_or_init(build).await.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;

    use tokio::sync::oneshot;

    use super::*;

    #[tokio::test]
    async fn two_callers_of_one_key_share_one_flight_and_the_entry_goes_when_it_settles() {
        let flights = RunnerFlights::new();
        let runs = AtomicUsize::new(0);
        let gate = tokio::sync::Notify::new();
        let work = || async {
            runs.fetch_add(1, Ordering::SeqCst);
            gate.notified().await;
            CloneOutcome::Cancelled
        };
        let first = flights.share("a", work);
        let second = flights.share("a", work);
        let release = async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            assert_eq!(flights.in_flight_keys(), vec!["a".to_string()]);
            gate.notify_one();
        };
        let (a, b, ()) = tokio::join!(first, second, release);
        assert_eq!((a, b), (CloneOutcome::Cancelled, CloneOutcome::Cancelled));
        assert_eq!(runs.load(Ordering::SeqCst), 1, "one flight ran");
        assert!(flights.in_flight_keys().is_empty());
    }

    #[tokio::test]
    async fn another_key_runs_its_own_flight() {
        let flights = RunnerFlights::new();
        let runs = AtomicUsize::new(0);
        let work = || async {
            runs.fetch_add(1, Ordering::SeqCst);
            CloneOutcome::Cancelled
        };
        flights.share("a", work).await;
        flights.share("b", work).await;
        flights.share("a", work).await;
        assert_eq!(
            runs.load(Ordering::SeqCst),
            3,
            "a settled flight is not reused"
        );
    }

    #[tokio::test]
    async fn a_dropped_leader_leaves_no_key_behind() {
        let flights = RunnerFlights::new();
        let never = || std::future::pending::<CloneOutcome>();
        let leader = flights.share("a", never);
        let timed = tokio::time::timeout(Duration::from_millis(20), leader).await;
        assert!(timed.is_err());
        assert!(flights.in_flight_keys().is_empty());
    }

    /// A removal that says it began, then runs until the test releases it. The bound on the wait only keeps a broken
    /// build from hanging; a passing test releases it first.
    fn held_removal() -> (
        impl FnOnce() -> bool + Send + 'static,
        oneshot::Receiver<()>,
        mpsc::Sender<()>,
    ) {
        let (began, on_began) = oneshot::channel();
        let (release, released) = mpsc::channel::<()>();
        let work = move || {
            let _ = began.send(());
            released.recv_timeout(Duration::from_secs(5)).is_ok()
        };
        (work, on_began, release)
    }

    #[tokio::test]
    async fn a_quit_during_a_removal_answers_at_once_and_the_removal_runs_on() {
        let removals = Removals::default();
        let token = CancellationToken::new();
        let (work, began, release) = held_removal();
        let quit = async {
            began.await.expect("the removal began");
            token.cancel();
        };
        let (answer, ()) = tokio::join!(removals.run(&token, work), quit);
        assert_eq!(answer, Removal::Cancelled);
        release.send(()).expect("the removal is still running");
        assert!(removals.settled(&CancellationToken::new()).await);
    }

    #[tokio::test]
    async fn settled_waits_for_a_removal_whose_caller_was_dropped() {
        let removals = Removals::default();
        let token = CancellationToken::new();
        let (work, began, release) = held_removal();
        tokio::select! {
            answer = removals.run(&token, work) => panic!("the removal answered {answer:?}"),
            began = began => began.expect("the removal began"),
        }
        let mut settled = pin!(removals.settled(&token));
        tokio::select! {
            biased;
            _ = &mut settled => panic!("settled while a removal runs"),
            () = std::future::ready(()) => {}
        }
        release.send(()).expect("the removal is still running");
        assert!(settled.await);
    }

    #[tokio::test]
    async fn a_removal_asked_for_after_the_quit_never_runs() {
        let removals = Removals::default();
        let token = CancellationToken::new();
        token.cancel();
        let ran = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&ran);
        let answer = removals
            .run(&token, move || {
                count.fetch_add(1, Ordering::SeqCst);
                true
            })
            .await;
        assert_eq!(answer, Removal::Cancelled);
        assert_eq!(ran.load(Ordering::SeqCst), 0);
    }
}
