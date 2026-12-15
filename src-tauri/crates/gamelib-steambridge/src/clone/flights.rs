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
//! any case).
//!
//! An entry lives exactly as long as its flight: the leader removes it when the flight settles or when the leader's own
//! future is dropped, so an interrupted call never leaves a key behind that [`RunnerFlights::in_flight_keys`] would report
//! (the prune skips a partial whose runner is in flight).

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use tokio::sync::OnceCell;

use super::build::CloneOutcome;
use super::sign::Signer;

type Cell = Arc<OnceCell<CloneOutcome>>;

/// One single-flight map per boot, and the boot's entitlement signer.
#[derive(Default)]
pub struct RunnerFlights {
    in_flight: Mutex<HashMap<String, Cell>>,
    signer: Signer,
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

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
}
