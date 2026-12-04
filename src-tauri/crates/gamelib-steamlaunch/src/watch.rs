//! The launch watch: the running-app poll after a launch, the hold and its release (filled by 90.2-10).
//!
//! 90.2-11 put the registry here first, because Stop cancels a watch: [`WatchRegistry`] holds one
//! [`WatchHandle`] per appId (the TS `SteamLaunchWatchRegistry`), each with its own cancel token and its
//! "has shown `launching`" flag, and [`cancel_watch`] is `cancelSteamLaunchWatch`. The registry is a
//! per-boot value the shell builds once and hands to Stop (`stop::StopHost`) and to the watch, since the
//! `LaunchCtx` in `ports.rs` takes no new member.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub use gamelib_launch::CancellationToken;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// One running launch watch: its cancel token and whether it has shown `launching`.
#[derive(Default)]
pub struct WatchHandle {
    token: CancellationToken,
    shown: AtomicBool,
}

impl WatchHandle {
    pub fn new() -> Arc<WatchHandle> {
        Arc::new(WatchHandle::default())
    }

    /// The watch's cancel token: the watch stops at its next look once this is cancelled.
    pub fn token(&self) -> &CancellationToken {
        &self.token
    }

    /// Records that the watch sent `launching` (the TS `entry.shown = true`).
    pub fn mark_shown(&self) {
        self.shown.store(true, Ordering::SeqCst);
    }

    pub fn shown(&self) -> bool {
        self.shown.load(Ordering::SeqCst)
    }

    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

/// The running launch watches by appId.
#[derive(Default)]
pub struct WatchRegistry {
    watches: Mutex<HashMap<String, Arc<WatchHandle>>>,
}

impl WatchRegistry {
    pub fn new() -> WatchRegistry {
        WatchRegistry::default()
    }

    /// Registers `handle` as `app_id`'s watch, answering the one it replaced.
    pub fn insert(&self, app_id: &str, handle: Arc<WatchHandle>) -> Option<Arc<WatchHandle>> {
        locked(&self.watches).insert(app_id.to_string(), handle)
    }

    /// `app_id`'s running watch.
    pub fn get(&self, app_id: &str) -> Option<Arc<WatchHandle>> {
        locked(&self.watches).get(app_id).cloned()
    }

    /// Removes `app_id`'s watch only when it is still `handle` (the TS
    /// `if (registry.get(appId) === entry) registry.delete(appId)`). `true` when it was removed.
    pub fn remove_if(&self, app_id: &str, handle: &Arc<WatchHandle>) -> bool {
        let mut watches = locked(&self.watches);
        if watches.get(app_id).is_some_and(|h| Arc::ptr_eq(h, handle)) {
            watches.remove(app_id);
            return true;
        }
        false
    }
}

/// What [`cancel_watch`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchCancel {
    /// A watch was running and is now cancelled.
    pub cancelled: bool,
    /// That watch had shown `launching`, so the frontend holds a Playing state only a `done` ends.
    pub shown: bool,
}

/// `cancelSteamLaunchWatch`: cancels `app_id`'s running watch, if any, and drops it from the registry.
pub fn cancel_watch(registry: &WatchRegistry, app_id: &str) -> WatchCancel {
    let Some(handle) = locked(&registry.watches).remove(app_id) else {
        return WatchCancel {
            cancelled: false,
            shown: false,
        };
    };
    let shown = handle.shown();
    handle.token.cancel();
    WatchCancel {
        cancelled: true,
        shown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_answers_shown_and_drops_the_watch() {
        let registry = WatchRegistry::new();
        assert_eq!(
            cancel_watch(&registry, "1"),
            WatchCancel {
                cancelled: false,
                shown: false
            }
        );
        let handle = WatchHandle::new();
        handle.mark_shown();
        registry.insert("1", handle.clone());
        let got = cancel_watch(&registry, "1");
        assert!(got.cancelled && got.shown && handle.is_cancelled());
        assert!(registry.get("1").is_none());
        assert!(!registry.remove_if("1", &handle));
    }

    #[test]
    fn remove_if_keeps_a_newer_watch() {
        let registry = WatchRegistry::new();
        let old = WatchHandle::new();
        let new = WatchHandle::new();
        registry.insert("1", old.clone());
        registry.insert("1", new.clone());
        assert!(!registry.remove_if("1", &old));
        assert!(registry.remove_if("1", &new));
    }
}
