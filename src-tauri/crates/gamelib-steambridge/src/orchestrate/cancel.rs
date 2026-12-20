//! One cancel per app (98.3-02): every run of a title holds a [`Run`] from before its first op, so a cancel that
//! lands before an op registers is not lost. [`cancel_app`] cancels the run's token and calls each fan-out the run
//! has registered (the depot run, the tracked ops, a bottle provision, a pinned-engine download).
//!
//! A run is in flight until its last [`Run`] drops, cancelled or not. A title whose runs are all cancelled is
//! tearing down; the next [`begin`] for it is a new run with a token of its own.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio_util::sync::CancellationToken;

type Hook = Arc<dyn Fn() + Send + Sync>;

/// One generation of a title's run.
struct Entry {
    token: CancellationToken,
    /// The live [`Run`]s of this generation. Changed only under the registry's lock.
    runs: AtomicUsize,
    hooks: Mutex<BTreeMap<u64, Hook>>,
    /// Cancelled once the last [`Run`] of this generation dropped.
    settled: CancellationToken,
}

/// The generations of each title in flight, oldest first; only the last can be live.
static REGISTRY: Mutex<BTreeMap<String, Vec<Arc<Entry>>>> = Mutex::new(BTreeMap::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A run's hold on its title. Dropping it ends the hold.
pub struct Run {
    app_id: String,
    entry: Arc<Entry>,
}

/// Starts a run of `app_id`, or joins the live one and shares its token.
pub fn begin(app_id: &str) -> Run {
    let mut registry = lock(&REGISTRY);
    match live(&registry, app_id) {
        Some(entry) => held(app_id, entry),
        None => start(&mut registry, app_id),
    }
}

/// Starts a run of `app_id` only when no live run holds it, `None` when one does. The check and the registration
/// are one step. A run that is tearing down does not count.
pub fn try_begin(app_id: &str) -> Option<Run> {
    let mut registry = lock(&REGISTRY);
    live(&registry, app_id)
        .is_none()
        .then(|| start(&mut registry, app_id))
}

/// Waits while `app_id`'s newest run is cancelled and has not settled (T-23-15).
pub async fn torn_down(app_id: &str) {
    loop {
        let settled = match lock(&REGISTRY)
            .get(app_id)
            .and_then(|entries| entries.last())
        {
            Some(entry) if entry.token.is_cancelled() => entry.settled.clone(),
            _ => return,
        };
        settled.cancelled().await;
    }
}

type Registry = BTreeMap<String, Vec<Arc<Entry>>>;

fn live(registry: &Registry, app_id: &str) -> Option<Arc<Entry>> {
    registry
        .get(app_id)
        .and_then(|entries| entries.last())
        .filter(|entry| !entry.token.is_cancelled())
        .cloned()
}

fn start(registry: &mut Registry, app_id: &str) -> Run {
    let entry = Arc::new(Entry {
        token: CancellationToken::new(),
        runs: AtomicUsize::new(0),
        hooks: Mutex::new(BTreeMap::new()),
        settled: CancellationToken::new(),
    });
    registry
        .entry(app_id.to_string())
        .or_default()
        .push(entry.clone());
    held(app_id, entry)
}

/// One more hold on `entry`. Called under the registry's lock.
fn held(app_id: &str, entry: Arc<Entry>) -> Run {
    entry.runs.fetch_add(1, Ordering::Relaxed);
    Run {
        app_id: app_id.to_string(),
        entry,
    }
}

impl Run {
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub fn token(&self) -> &CancellationToken {
        &self.entry.token
    }

    /// Registers `fan_out` until the guard drops. On a run already cancelled it is called at once.
    #[must_use]
    pub fn on_cancel(&self, fan_out: impl Fn() + Send + Sync + 'static) -> HookGuard {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let hook: Hook = Arc::new(fan_out);
        lock(&self.entry.hooks).insert(id, hook.clone());
        if self.entry.token.is_cancelled() {
            hook();
        }
        HookGuard {
            entry: self.entry.clone(),
            id,
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let mut registry = lock(&REGISTRY);
        if self.entry.runs.fetch_sub(1, Ordering::Relaxed) > 1 {
            return;
        }
        if let Some(entries) = registry.get_mut(&self.app_id) {
            entries.retain(|entry| !Arc::ptr_eq(entry, &self.entry));
            if entries.is_empty() {
                registry.remove(&self.app_id);
            }
        }
        // After the entry left the registry, so a woken waiter never finds it again.
        self.entry.settled.cancel();
    }
}

/// A registered fan-out. Dropping it unregisters.
pub struct HookGuard {
    entry: Arc<Entry>,
    id: u64,
}

impl Drop for HookGuard {
    fn drop(&mut self) {
        lock(&self.entry.hooks).remove(&self.id);
    }
}

/// Cancels `app_id`'s run and calls each registered fan-out once. `false` when the title has no run. A repeated
/// call fans out again, so a repeated cancel also reaches an op that registered after the first.
pub fn cancel_app(app_id: &str) -> bool {
    let Some(entries) = lock(&REGISTRY).get(app_id).cloned() else {
        return false;
    };
    for entry in entries {
        entry.token.cancel();
        // Called outside the lock: a fan-out reaches into other registries.
        let hooks: Vec<Hook> = lock(&entry.hooks).values().cloned().collect();
        for hook in hooks {
            hook();
        }
    }
    true
}

/// Every title with a run that has not settled, once each.
pub fn apps_in_flight() -> Vec<String> {
    lock(&REGISTRY).keys().cloned().collect()
}

/// Whether `app_id`'s run was cancelled and has not settled yet, with no newer run over it.
pub fn is_tearing_down(app_id: &str) -> bool {
    lock(&REGISTRY)
        .get(app_id)
        .and_then(|entries| entries.last())
        .is_some_and(|entry| entry.token.is_cancelled())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(run: &Run, count: &Arc<AtomicUsize>) -> HookGuard {
        let count = count.clone();
        run.on_cancel(move || {
            count.fetch_add(1, Ordering::SeqCst);
        })
    }

    fn listed(app_id: &str) -> usize {
        apps_in_flight().iter().filter(|app| *app == app_id).count()
    }

    #[test]
    fn a_second_begin_shares_the_token_and_the_last_drop_ends_the_entry() {
        let first = begin("900001");
        let second = begin("900001");
        assert_eq!(listed("900001"), 1, "listed once");
        second.token().cancel();
        assert!(first.token().is_cancelled(), "one token");
        drop(first);
        assert_eq!(listed("900001"), 1, "a run still holds it");
        drop(second);
        assert_eq!(listed("900001"), 0);
    }

    #[test]
    fn a_cancel_calls_each_registered_fan_out_once() {
        assert!(!cancel_app("900002"), "no run");
        let run = begin("900002");
        let kept = Arc::new(AtomicUsize::new(0));
        let dropped = Arc::new(AtomicUsize::new(0));
        let _kept = counted(&run, &kept);
        drop(counted(&run, &dropped));
        assert!(cancel_app("900002"));
        assert!(run.token().is_cancelled());
        assert_eq!(kept.load(Ordering::SeqCst), 1);
        assert_eq!(
            dropped.load(Ordering::SeqCst),
            0,
            "a dropped guard unregisters"
        );
        let late = Arc::new(AtomicUsize::new(0));
        let _late = counted(&run, &late);
        assert_eq!(
            late.load(Ordering::SeqCst),
            1,
            "registered on a cancelled run"
        );
    }

    #[tokio::test]
    async fn try_begin_refuses_a_live_run_and_torn_down_waits_for_a_cancelled_one() {
        let old = try_begin("900004").expect("no run");
        assert!(try_begin("900004").is_none(), "a live run holds the title");
        cancel_app("900004");
        let mut waiting = std::pin::pin!(torn_down("900004"));
        std::future::poll_fn(|cx| {
            assert!(std::future::Future::poll(waiting.as_mut(), cx).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
        drop(old);
        waiting.await;
        let next = try_begin("900004").expect("settled");
        assert!(!next.token().is_cancelled());
    }

    #[test]
    fn a_cancelled_run_is_tearing_down_until_it_drops_and_the_next_has_its_own_token() {
        let old = begin("900003");
        assert!(!is_tearing_down("900003"));
        cancel_app("900003");
        assert!(is_tearing_down("900003"));
        let new = begin("900003");
        assert!(!new.token().is_cancelled());
        assert!(!is_tearing_down("900003"), "a newer run is live");
        drop(new);
        assert!(
            is_tearing_down("900003"),
            "the old run has still not settled"
        );
        assert_eq!(listed("900003"), 1);
        drop(old);
        assert!(!is_tearing_down("900003"));
        assert_eq!(listed("900003"), 0);
    }
}
