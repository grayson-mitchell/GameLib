//! The shared redistributable cache's lock table (95.1-04, SC1): the Rust port of
//! `bridge/sharedRedistLocks.ts` (the oracle it replaces), which the TS bridge kept around the whole
//! download call.
//!
//! Two kinds of key, both per cache directory:
//!
//! - `depot:<cache>|<id>` around a depot's section after its installscript names (the installscript
//!   read or fetch, the verify or the full download, and the index write): its two downloads write
//!   the same files, so two calls for one depot must not overlap.
//! - `index:<cache>` around every index read-modify-write.
//!
//! The order rule: a depot lock may take the index lock, never the reverse. A thread that holds an
//! index lock and asks for a depot lock is refused ([`LockOrderError`]), so the reverse order can
//! never be waited on and the two kinds cannot deadlock. Neither lock is re-entrant: asking for the
//! index lock again while holding it is refused the same way (it would wait on itself).
//!
//! Each key is a FIFO ticket lock: a waiter takes the next ticket under the key's mutex, so every
//! waiter runs its OWN closure, in arrival order, once the holder releases. `std::sync::Mutex` alone
//! is not fair, and "each waiter runs its own closure in arrival order" is the contract (WR-02: a
//! waiter uses its own cancel token and re-reads the index, instead of inheriting another call's).
//! A closure that panics releases its lock (the guard releases on unwind), so the next waiter runs.
//!
//! Entries are never removed: there is one per cache directory and depot id, a set bounded by the
//! depots Steam publishes under 228980. The keys are lexical (no file is touched), because the cache
//! directory may not exist yet at the first call and a key must not change once it does.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use crate::location::normalize_lexical;

/// The reverse lock order, or a re-entered index lock: refused instead of waited on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockOrderError {
    /// A depot lock was asked for while this thread holds an index lock.
    DepotUnderIndex,
    /// The index lock was asked for while this thread already holds it.
    IndexReentered,
}

impl fmt::Display for LockOrderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LockOrderError::DepotUnderIndex => f.write_str(
                "shared redist lock order: a depot lock may not be taken under the index lock",
            ),
            LockOrderError::IndexReentered => f.write_str(
                "shared redist lock order: the index lock is already held by this thread",
            ),
        }
    }
}

impl std::error::Error for LockOrderError {}

/// The tickets of one key: the next to hand out and the one being served.
#[derive(Default)]
struct Tickets {
    next: u64,
    serving: u64,
}

#[derive(Default)]
struct KeyLock {
    tickets: Mutex<Tickets>,
    turn: Condvar,
}

fn relock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned lock still holds consistent counters (they change in one statement).
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn table() -> &'static Mutex<HashMap<String, Arc<KeyLock>>> {
    static TABLE: OnceLock<Mutex<HashMap<String, Arc<KeyLock>>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn key_lock(key: &str) -> Arc<KeyLock> {
    relock(table()).entry(key.to_string()).or_default().clone()
}

thread_local! {
    /// True while this thread runs a closure under an index lock.
    static HOLDING_INDEX: Cell<bool> = const { Cell::new(false) };
}

/// Holds one key until dropped (on a normal return and on a panic alike).
struct Held {
    lock: Arc<KeyLock>,
}

impl Held {
    /// Takes the next ticket and waits for its turn.
    fn take(lock: Arc<KeyLock>) -> Held {
        let mut tickets = relock(&lock.tickets);
        let mine = tickets.next;
        tickets.next += 1;
        while tickets.serving != mine {
            tickets = lock.turn.wait(tickets).unwrap_or_else(|e| e.into_inner());
        }
        drop(tickets);
        Held { lock }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        relock(&self.lock.tickets).serving += 1;
        self.lock.turn.notify_all();
    }
}

fn cache_key(cache: &Path) -> String {
    normalize_lexical(cache).to_string_lossy().into_owned()
}

fn depot_key(cache: &Path, depot_id: &str) -> String {
    format!("depot:{}|{depot_id}", cache_key(cache))
}

fn index_key(cache: &Path) -> String {
    format!("index:{}", cache_key(cache))
}

/// Runs `f` under the FIFO lock `depot:<cache>|<depot_id>`. Refused while this thread holds an
/// index lock ([`LockOrderError::DepotUnderIndex`]). `f` may take the index lock.
pub fn with_depot_lock<T>(
    cache: &Path,
    depot_id: &str,
    f: impl FnOnce() -> T,
) -> Result<T, LockOrderError> {
    if HOLDING_INDEX.with(Cell::get) {
        return Err(LockOrderError::DepotUnderIndex);
    }
    let _held = Held::take(key_lock(&depot_key(cache, depot_id)));
    Ok(f())
}

/// Runs `f` under the FIFO lock `index:<cache>`. Refused when this thread already holds it
/// ([`LockOrderError::IndexReentered`]).
pub fn with_index_lock<T>(cache: &Path, f: impl FnOnce() -> T) -> Result<T, LockOrderError> {
    if HOLDING_INDEX.with(Cell::get) {
        return Err(LockOrderError::IndexReentered);
    }
    let _held = Held::take(key_lock(&index_key(cache)));
    /// Clears the flag on a normal return and on a panic alike.
    struct Flag;
    impl Drop for Flag {
        fn drop(&mut self) {
            HOLDING_INDEX.with(|h| h.set(false));
        }
    }
    HOLDING_INDEX.with(|h| h.set(true));
    let _flag = Flag;
    Ok(f())
}

/// How many callers are queued behind the holder of `depot:<cache>|<depot_id>` (0 when it is free or
/// held with nobody waiting). Observation only: a replay uses it to know a second call is really
/// blocked on the lock.
pub fn depot_waiters(cache: &Path, depot_id: &str) -> usize {
    let lock = key_lock(&depot_key(cache, depot_id));
    let tickets = relock(&lock.tickets);
    usize::try_from((tickets.next - tickets.serving).saturating_sub(1)).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    /// A cache path no other test in this binary uses, so the process-wide table is not shared.
    fn cache(name: &str) -> std::path::PathBuf {
        Path::new("/gamelib-redist-locks-test").join(name)
    }

    fn wait_for(what: &str, cond: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn waiters_run_in_arrival_order_not_wake_up_order() {
        let c = cache("fifo");
        let record = Mutex::new(Vec::new());
        let (release_a, hold_a) = mpsc::channel::<()>();
        let (record, c) = (&record, &c);
        thread::scope(|s| {
            s.spawn(move || {
                with_depot_lock(c, "1", || {
                    record.lock().unwrap().push("A");
                    hold_a.recv().unwrap();
                })
                .unwrap();
            });
            wait_for("A to hold the lock", || !record.lock().unwrap().is_empty());
            s.spawn(move || {
                with_depot_lock(c, "1", || record.lock().unwrap().push("B")).unwrap();
            });
            wait_for("B to queue", || depot_waiters(c, "1") == 1);
            s.spawn(move || {
                with_depot_lock(c, "1", || record.lock().unwrap().push("C")).unwrap();
            });
            wait_for("C to queue", || depot_waiters(c, "1") == 2);
            release_a.send(()).unwrap();
        });
        assert_eq!(*record.lock().unwrap(), vec!["A", "B", "C"]);
        assert_eq!(depot_waiters(c, "1"), 0);
    }

    #[test]
    fn different_keys_do_not_block_each_other() {
        let c = cache("keys");
        let (release, hold) = mpsc::channel::<()>();
        let held = Mutex::new(false);
        let held = &held;
        let c = &c;
        thread::scope(|s| {
            s.spawn(move || {
                with_depot_lock(c, "1", || {
                    *held.lock().unwrap() = true;
                    hold.recv().unwrap();
                })
                .unwrap();
            });
            wait_for("the first depot lock", || *held.lock().unwrap());
            // Another depot, the index and another cache all run while depot 1 is held.
            assert_eq!(with_depot_lock(c, "2", || 2), Ok(2));
            assert_eq!(with_index_lock(c, || 3), Ok(3));
            assert_eq!(with_depot_lock(&cache("keys-other"), "1", || 4), Ok(4));
            release.send(()).unwrap();
        });
    }

    #[test]
    fn a_depot_lock_under_the_index_lock_is_refused_and_the_forward_order_is_allowed() {
        let c = cache("order");
        let reverse = with_index_lock(&c, || with_depot_lock(&c, "1", || ()));
        assert_eq!(reverse, Ok(Err(LockOrderError::DepotUnderIndex)));
        // The index lock is released: the forward order (depot, then index) still works.
        let forward = with_depot_lock(&c, "1", || with_index_lock(&c, || 7));
        assert_eq!(forward, Ok(Ok(7)));
        // Re-entering the index lock would wait on itself: refused.
        let again = with_index_lock(&c, || with_index_lock(&c, || ()));
        assert_eq!(again, Ok(Err(LockOrderError::IndexReentered)));
    }

    #[test]
    fn a_closure_that_panics_releases_the_lock_and_the_next_waiter_runs() {
        let c = cache("panic");
        let panicked = thread::spawn({
            let c = c.clone();
            move || {
                let _ = with_depot_lock(&c, "1", || panic!("a closure that panics"));
            }
        })
        .join();
        assert!(panicked.is_err());
        assert_eq!(with_depot_lock(&c, "1", || "next"), Ok("next"));
        // A panic under the index lock also clears the thread's holding flag (a pool thread reuse).
        let c2 = c.clone();
        let _ = thread::spawn(move || {
            let _ = with_index_lock(&c2, || panic!("under the index lock"));
        })
        .join();
        assert_eq!(with_index_lock(&c, || 1), Ok(1));
    }
}
