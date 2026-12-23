//! The one async single-flight table, behind the clone core's [`RunnerFlights`](crate::clone::flights::RunnerFlights) and
//! the DRM mode's setup, Valve client and component tables (STM-05, WR-06).
//!
//! Concurrent [`SharedFlights::share`] calls for one key share one flight and one answer. The flight is a `OnceCell`, so when
//! the caller that runs the work is dropped, a waiting caller runs its own work inside the same flight. Every caller is
//! therefore a holder of the entry, not only the first: the key stays while anyone still waits for an answer, and a later
//! call joins the takeover instead of starting a second run beside it.
//!
//! [`flight`](crate::flight) is a different mechanism without this bug: its followers never run the leader's work inside its
//! flight. They get the leader's answer or its panic word.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use tokio::sync::OnceCell;

type Cell<T> = Arc<OnceCell<T>>;

/// One key's running flight.
struct Entry<T> {
    cell: Cell<T>,
    /// The callers inside [`SharedFlights::share`] on this cell.
    holders: usize,
}

/// A single-flight table with one answer type.
pub(crate) struct SharedFlights<T> {
    in_flight: Mutex<HashMap<String, Entry<T>>>,
}

// By hand: a derive would demand `T: Default`, which an answer type need not be.
impl<T> Default for SharedFlights<T> {
    fn default() -> SharedFlights<T> {
        SharedFlights {
            in_flight: Mutex::new(HashMap::new()),
        }
    }
}

/// One caller's hold on a flight, from before its first await until its future ends, however it ends.
///
/// Dropping it takes this caller off the count and removes the entry when the cell has its answer or when nobody else holds
/// it. An answered cell goes even while others still hold it: they have the answer to read, and a call that arrives now must
/// start its own flight. The count is explicit, and changed only under the map lock, because `Arc::strong_count` is wrong
/// inside `drop`: two holders that leave together each still see the other's `Arc`, and the entry would stay for ever.
struct Holder<'a, T> {
    flights: &'a SharedFlights<T>,
    key: &'a str,
    cell: Cell<T>,
}

impl<T> Drop for Holder<'_, T> {
    fn drop(&mut self) {
        let mut map = self
            .flights
            .in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // An old holder never touches a newer flight of its key.
        let Some(entry) = map
            .get_mut(self.key)
            .filter(|entry| Arc::ptr_eq(&entry.cell, &self.cell))
        else {
            return;
        };
        entry.holders -= 1;
        if entry.holders == 0 || entry.cell.initialized() {
            map.remove(self.key);
        }
    }
}

impl<T: Clone> SharedFlights<T> {
    /// Runs `run` for `key` unless a flight for `key` is already running, in which case this call awaits that flight's
    /// answer. `run` is then called only if every caller ahead of this one is dropped before the answer, and this call takes
    /// over. The answer is the same value for every caller of one flight.
    pub(crate) async fn share<F, Fut>(&self, key: &str, run: F) -> T
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = T>,
    {
        let cell = {
            let mut map = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            let entry = map.entry(key.to_string()).or_insert_with(|| Entry {
                cell: Arc::new(OnceCell::new()),
                holders: 0,
            });
            entry.holders += 1;
            Arc::clone(&entry.cell)
        };
        let holder = Holder {
            flights: self,
            key,
            cell,
        };
        holder.cell.get_or_init(run).await.clone()
    }
}

impl<T> SharedFlights<T> {
    /// The keys a flight is running for right now.
    pub(crate) fn in_flight_keys(&self) -> Vec<String> {
        self.in_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }
}

/// Polls a pinned future once, by hand: its output, or `None` while it is pending. It lets a flight test decide which caller
/// moves next, so that nothing sleeps and nothing depends on timing.
#[cfg(test)]
pub(crate) async fn poll_once<F: Future + Unpin>(future: &mut F) -> Option<F::Output> {
    use std::pin::Pin;
    use std::task::Poll;

    std::future::poll_fn(|cx| {
        Poll::Ready(match Pin::new(&mut *future).poll(cx) {
            Poll::Ready(output) => Some(output),
            Poll::Pending => None,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::Notify;

    use super::*;

    /// One run of a flight's work: counted, then held until the test releases its gate.
    async fn held_work(runs: &AtomicUsize, release: &Notify, answer: u32) -> u32 {
        runs.fetch_add(1, Ordering::SeqCst);
        release.notified().await;
        answer
    }

    #[tokio::test]
    async fn a_takeover_is_joined_by_the_next_caller() {
        let flights = SharedFlights::<u32>::default();
        let runs = AtomicUsize::new(0);
        let (never, takeover, third_gate) = (Notify::new(), Notify::new(), Notify::new());

        let mut leader = Box::pin(flights.share("a", || held_work(&runs, &never, 1)));
        assert_eq!(poll_once(&mut leader).await, None);
        let mut gone = Box::pin(flights.share("a", || held_work(&runs, &never, 2)));
        assert_eq!(poll_once(&mut gone).await, None);
        drop(gone);
        assert_eq!(flights.in_flight_keys(), vec!["a".to_string()]);
        let mut follower = Box::pin(flights.share("a", || held_work(&runs, &takeover, 3)));
        assert_eq!(poll_once(&mut follower).await, None);
        assert_eq!(runs.load(Ordering::SeqCst), 1, "only the leader runs");

        drop(leader);
        assert_eq!(poll_once(&mut follower).await, None);
        assert_eq!(runs.load(Ordering::SeqCst), 2, "the follower took over");

        let mut third = Box::pin(flights.share("a", || held_work(&runs, &third_gate, 4)));
        assert_eq!(poll_once(&mut third).await, None);
        assert_eq!(runs.load(Ordering::SeqCst), 2, "the third caller joined");

        takeover.notify_one();
        assert_eq!(poll_once(&mut follower).await, Some(3));
        assert_eq!(poll_once(&mut third).await, Some(3));
        assert_eq!(runs.load(Ordering::SeqCst), 2);
        assert!(flights.in_flight_keys().is_empty());
    }

    #[tokio::test]
    async fn a_settled_flight_is_over_at_once() {
        let flights = SharedFlights::<u32>::default();
        let runs = AtomicUsize::new(0);
        let (release, next_gate) = (Notify::new(), Notify::new());

        let mut leader = Box::pin(flights.share("a", || held_work(&runs, &release, 1)));
        assert_eq!(poll_once(&mut leader).await, None);
        let mut follower = Box::pin(flights.share("a", || held_work(&runs, &release, 2)));
        assert_eq!(poll_once(&mut follower).await, None);

        release.notify_one();
        assert_eq!(poll_once(&mut leader).await, Some(1));
        assert!(flights.in_flight_keys().is_empty());

        let mut next = Box::pin(flights.share("a", || held_work(&runs, &next_gate, 3)));
        assert_eq!(poll_once(&mut next).await, None);
        assert_eq!(runs.load(Ordering::SeqCst), 2, "the new call runs its own");

        assert_eq!(poll_once(&mut follower).await, Some(1));
        drop(follower);
        assert_eq!(flights.in_flight_keys(), vec!["a".to_string()]);
    }
}
