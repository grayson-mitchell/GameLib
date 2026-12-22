//! Persistence of the library and the sync stamp (D-12).
//!
//! The entries are written through `CacheView::set("games", ...)`, so the value, `__timestamp.games` and
//! the version envelope are the bytes the TS `CacheStore` wrote. The sync stamp goes through
//! `CacheView::set("syncedAt", ...)` on `steam_sync` the same way.
//!
//! # Schedule
//!
//! A change marks the store dirty and wakes the coalescer, a task spawned on the handle given to
//! `Owner::open`. It waits for [`COALESCE_TRAILING_MS`] of quiet, but never longer than
//! [`COALESCE_MAX_WAIT_MS`] after the first change of the window, then writes once. Each write is two
//! fsynced atomic writes of the whole `games` array (a 546 KB, 409 game file), so a Refresh is one
//! write and a poll burst is one write.
//!
//! - [`PersistClass::Immediate`] writes before the op returns.
//! - A [`PersistClass::Coalesced`] change that arrives after the shutdown token is cancelled writes before
//!   its op returns too (`Owner::after_op`): the coalescer ends with the token while the sidecar, a source
//!   of changes, lives until the children stage of the exit, so a late change would hold the pending
//!   registrant to the drain deadline and still lose its bytes.
//! - [`PersistClass::Skip`] never marks the store dirty.
//! - A pending write holds a `gamelib_core::shutdown::global()` registrant from the change until the
//!   bytes land, so the exit waits for it. The registrant is released when a write fails, so a store that
//!   cannot be written never holds the exit open; the entries stay dirty and the next change or flush
//!   writes them. A cancelled shutdown token makes the coalescer write what is pending and stop.
//! - `Owner::flush(bound)` is the exit drain's entry: it writes within the bound it is handed.
//! - A read-only store is served from memory and never written.
//! - A failed write keeps the store dirty and logs one line per distinct error kind until a write
//!   succeeds.
//!
//! The write runs on whichever thread asks for it (the coalescer task, an `Immediate` op, a flush
//! thread) under one write lock, never under the owner's state lock.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_info::cache_view::{CacheParams, CacheView, InvalidateCheck};
use gamelib_store::host::{Store, StoreHost};
use gamelib_store::json::{Json, Num};
use tokio::sync::Notify;
use tokio::time::{sleep, Instant};
use tokio_util::sync::CancellationToken;

use crate::metadata::Metadata;
use crate::owner::Inner;

/// Quiet time that closes a coalescing window.
pub const COALESCE_TRAILING_MS: u64 = 300;
/// The longest a window stays open after its first change.
pub const COALESCE_MAX_WAIT_MS: u64 = 2_000;

/// The name the pending write holds at the shutdown registry.
pub(crate) const REGISTRANT_NAME: &str = "steamlib-persist";

/// `store_cache/steam_library.json`: no lifespan, an entry is never invalidated by age.
pub const STEAM_LIBRARY: CacheParams = CacheParams {
    store: "steam_library",
    lifespan_min: None,
    invalidate: InvalidateCheck::Never,
};

/// `store_cache/steam_sync.json`: the time of the last Refresh. No lifespan.
pub const STEAM_SYNC: CacheParams = CacheParams {
    store: "steam_sync",
    lifespan_min: None,
    invalidate: InvalidateCheck::Never,
};

/// How an op reaches the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistClass {
    /// Written before the op returns: `ResumeOp::MarkStarted` (a `kill -9` leaves no ACF), and
    /// `ResumeOp::Clear` and `ResumeOp::MarkIncomplete` (a restart in the middle of a cancel must not
    /// read a stale installed flag or breadcrumb).
    Immediate,
    /// Marks the store dirty; the coalescer writes it once the window closes.
    Coalesced,
    /// Pushed to the renderer, never persisted. No op of the owner uses it any more (every op that pushes
    /// also writes); it is what the tests load a library with (`replace_entries`).
    Skip,
}

/// The cache views the owner writes through.
pub(crate) struct Persist {
    pub(crate) library: CacheView,
    pub(crate) sync: CacheView,
    /// `steam_metadata`, for the two sub-key writes the owner makes. `None` when the file cannot be
    /// opened (not a JSON object): the owner still serves the library.
    pub(crate) metadata: Option<Metadata>,
    library_store: Arc<Store>,
    sync_store: Arc<Store>,
    /// One writer at a time: the coalescer, an `Immediate` op and a flush thread never interleave.
    write_lock: Mutex<()>,
    /// Wakes the coalescer on a change.
    pub(crate) wake: Arc<Notify>,
    /// Set for an owner opened over a library file that could not be read: it serves memory and
    /// writes nothing, whatever the (scratch) stores underneath would allow.
    inert: bool,
}

impl Persist {
    pub(crate) fn open(
        host: &StoreHost,
        user_data: &Path,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Persist> {
        let dir = user_data.join("store_cache");
        let metadata = Metadata::open(host, user_data, clock.clone()).ok();
        Ok(Persist {
            library: CacheView::open(host, user_data, STEAM_LIBRARY, clock.clone())?,
            sync: CacheView::open(host, user_data, STEAM_SYNC, clock)?,
            metadata,
            library_store: host.open_cache(&dir, STEAM_LIBRARY.store)?,
            sync_store: host.open_cache(&dir, STEAM_SYNC.store)?,
            write_lock: Mutex::new(()),
            wake: Arc::new(Notify::new()),
            inert: false,
        })
    }

    /// Opens over `scratch`, a location that holds nothing, and never writes: the library the owner
    /// serves starts empty and stays in memory. For a `steam_library` file that is not a readable store
    /// (the real file is never opened, copied over or replaced by this owner). No metadata store is
    /// opened, so the two sub-key writes it would make are not made either.
    pub(crate) fn open_inert(
        host: &StoreHost,
        scratch: &Path,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Persist> {
        let dir = scratch.join("store_cache");
        Ok(Persist {
            library: CacheView::open(host, scratch, STEAM_LIBRARY, clock.clone())?,
            sync: CacheView::open(host, scratch, STEAM_SYNC, clock)?,
            metadata: None,
            library_store: host.open_cache(&dir, STEAM_LIBRARY.store)?,
            sync_store: host.open_cache(&dir, STEAM_SYNC.store)?,
            write_lock: Mutex::new(()),
            wake: Arc::new(Notify::new()),
            inert: true,
        })
    }

    /// Whether the library is served from memory and never written.
    fn library_read_only(&self) -> bool {
        self.inert || self.library_store.read_only().is_some()
    }

    /// Whether the sync stamp is served from memory and never written.
    fn sync_read_only(&self) -> bool {
        self.inert || self.sync_store.read_only().is_some()
    }
}

impl Inner {
    /// Marks the library (or the sync stamp) changed per `class`, taking the pending registrant and
    /// waking the coalescer. Called with the state lock held.
    pub(crate) fn mark_library_changed(&self, st: &mut crate::owner::State, class: PersistClass) {
        if class == PersistClass::Skip {
            return;
        }
        st.change_gen += 1;
        self.hold_pending(st);
        if class == PersistClass::Coalesced {
            self.persist.wake.notify_one();
        }
    }

    pub(crate) fn mark_sync_changed(&self, st: &mut crate::owner::State) {
        st.sync_gen += 1;
        self.hold_pending(st);
        self.persist.wake.notify_one();
    }

    fn hold_pending(&self, st: &mut crate::owner::State) {
        if st.pending.is_none() {
            st.pending = Some(self.shutdown.register(REGISTRANT_NAME));
        }
    }

    /// Whether anything is waiting for a write.
    pub(crate) fn is_dirty(&self) -> bool {
        let st = self.lock();
        st.change_gen != st.persisted_gen || st.sync_gen != st.sync_persisted_gen
    }

    /// Writes what changed since the last write. `Ok(true)` when bytes were written. The state lock is
    /// held only to snapshot and to record the result: the fsyncs run outside it.
    pub(crate) fn write_now(&self) -> io::Result<bool> {
        let _serial = self
            .persist
            .write_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (games, lib_gen, sync_dirty, synced, sync_gen) = {
            let mut st = self.lock();
            let lib_dirty = st.change_gen != st.persisted_gen;
            let sync_dirty = st.sync_gen != st.sync_persisted_gen;
            if !lib_dirty && !sync_dirty {
                st.pending = None;
                return Ok(false);
            }
            let games = lib_dirty.then(|| {
                st.entries
                    .values()
                    .map(|s| s.entry.clone())
                    .collect::<Vec<Json>>()
            });
            (games, st.change_gen, sync_dirty, st.synced_at, st.sync_gen)
        };

        let mut wrote = false;
        let mut lib_landed = false;
        let mut sync_landed = false;
        let mut failure: Option<io::Error> = None;

        if let Some(games) = games {
            if self.persist.library_read_only() {
                // Served from memory, never written.
                lib_landed = true;
            } else {
                match self.persist.library.set("games", Json::Arr(games)) {
                    Ok(()) => {
                        lib_landed = true;
                        wrote = true;
                    }
                    Err(e) => failure = Some(e),
                }
            }
        }
        if failure.is_none() && sync_dirty {
            match synced {
                Some(ms) if !self.persist.sync_read_only() => {
                    match self.persist.sync.set("syncedAt", Json::Num(Num::U(ms))) {
                        Ok(()) => {
                            sync_landed = true;
                            wrote = true;
                        }
                        Err(e) => failure = Some(e),
                    }
                }
                // Read-only, or no stamp to write.
                _ => sync_landed = true,
            }
        }

        let mut st = self.lock();
        if lib_landed {
            st.persisted_gen = lib_gen;
        }
        if sync_landed {
            st.sync_persisted_gen = sync_gen;
        }
        match failure {
            None => {
                st.failure_logged.clear();
                if wrote {
                    st.writes += 1;
                }
                if st.change_gen == st.persisted_gen && st.sync_gen == st.sync_persisted_gen {
                    st.pending = None;
                }
                Ok(wrote)
            }
            Some(e) => {
                // The entries stay dirty. The exit must not wait on a store that cannot be written.
                st.pending = None;
                Err(e)
            }
        }
    }

    /// [`Inner::write_now`], logging a failure once per error kind until a write succeeds. Returns
    /// whether nothing is left waiting.
    pub(crate) fn write_logged(&self) -> bool {
        if let Err(e) = self.write_now() {
            let kind = e.kind();
            let first = self.lock().failure_logged.insert(kind);
            if first {
                self.host.log(&format!(
                    "steam_library write failed ({kind:?}); will retry"
                ));
            }
        }
        !self.is_dirty()
    }
}

/// The coalescer: waits for a change, then for the window to close, then writes once. It holds only a
/// `Weak` reference while idle, so dropping the last `Owner` ends it.
pub(crate) async fn run_coalescer(weak: Weak<Inner>, wake: Arc<Notify>, token: CancellationToken) {
    let trailing = Duration::from_millis(COALESCE_TRAILING_MS);
    let max_wait = Duration::from_millis(COALESCE_MAX_WAIT_MS);
    loop {
        tokio::select! {
            _ = wake.notified() => {}
            _ = token.cancelled() => {
                if let Some(inner) = weak.upgrade() {
                    inner.write_logged();
                }
                return;
            }
        }
        match weak.upgrade() {
            Some(inner) if inner.is_dirty() => {}
            Some(_) => continue,
            None => return,
        }
        let opened = Instant::now();
        loop {
            let left = max_wait.saturating_sub(opened.elapsed());
            if left.is_zero() {
                break;
            }
            tokio::select! {
                // Another change: the quiet period starts again, up to the maximum wait.
                _ = wake.notified() => continue,
                _ = sleep(trailing.min(left)) => break,
                _ = token.cancelled() => break,
            }
        }
        match weak.upgrade() {
            Some(inner) => {
                inner.write_logged();
            }
            None => return,
        }
        if token.is_cancelled() {
            return;
        }
    }
}
