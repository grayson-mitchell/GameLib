//! Persistence of the library and the sync stamp (D-12).
//!
//! The entries are written through `CacheView::set("games", ...)`, so the value, `__timestamp.games` and
//! the version envelope are the bytes the TS `CacheStore` wrote.

use std::io;
use std::path::Path;
use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_info::cache_view::{CacheParams, CacheView, InvalidateCheck};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;

use crate::owner::Inner;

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
    /// Written before the op returns (the resume breadcrumb start: a `kill -9` leaves no ACF).
    Immediate,
    /// Marks the store dirty; the coalescer writes it once the window closes.
    Coalesced,
    /// Pushed to the renderer, never persisted (the TS sites that push without a store write).
    Skip,
}

/// The cache views the owner writes through.
pub(crate) struct Persist {
    pub(crate) library: CacheView,
}

impl Persist {
    pub(crate) fn open(
        host: &StoreHost,
        user_data: &Path,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Persist> {
        Ok(Persist {
            library: CacheView::open(host, user_data, STEAM_LIBRARY, clock)?,
        })
    }
}

impl Inner {
    /// Writes the entries if they changed since the last write. `Ok(true)` when bytes were written.
    pub(crate) fn write_now(&self) -> io::Result<bool> {
        let (games, generation) = {
            let st = self.lock();
            if st.change_gen == st.persisted_gen {
                return Ok(false);
            }
            let games: Vec<Json> = st.entries.values().map(|s| s.entry.clone()).collect();
            (games, st.change_gen)
        };
        // The lock is released: the write fsyncs.
        self.persist.library.set("games", Json::Arr(games))?;
        self.lock().persisted_gen = generation;
        Ok(true)
    }
}
