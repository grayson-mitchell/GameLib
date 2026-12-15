//! The store handles over `gamelib-store`: the five `CacheStore`s of `gog/stores.ts` and its four `gog_store` files
//! (Phase 92, T-92-70). Part of the layout 92-03 fixed so later plans add code without editing `lib.rs`, `ctx.rs` or
//! `Cargo.toml`.
//!
//! **Caches.** [`cache`] opens one of the five as a [`CacheView`], the 86 port of the `CacheStore` semantics (per-key
//! timestamps and lifespans, dot-path keys) over the one store owner, so the bytes and the expiry match what the TS
//! wrote. The lifespans are the TS constructor arguments: `new CacheStore(name, undefined, ..)` takes the default of 360
//! minutes (`gog_api_info`, `gog_install_info`, `gog_playtime_sync_queue`), `null` is no expiry (`gog_library`,
//! `gog_achievements`). The TS read the playtime queue's `lock` key with `has`, which ignores expiry, so a stranded
//! lock never aged out; a Rust read of that key through [`CacheView::get_opt`] does expire after 360 minutes (the
//! 92-20 plan owns that behaviour).
//!
//! **Files.** [`store`] opens one of the four `gog_store` files through its row in the shared store table (so the
//! host applies the kind, family and dot-path rules the TS `TypeCheckedStoreBackend` used). `auth.json` is gogdl's own
//! file and never a store: this crate never opens it.
//!
//! **Writes** are per key through the host with `Origin::Rust` (what makes the shell send the sidecar's mirror a
//! `changed` event, 85-17); the mirror's own writes are per key too, so neither rewrites the other's key.

use std::sync::Arc;

use gamelib_info::cache_view::{CacheParams, CacheView, InvalidateCheck};
use gamelib_store::host::Store;
use gamelib_store::table::row_for_key;

use crate::ctx::GogCtx;

/// `gog_api_info`: `new CacheStore<GamesDBData>('gog_api_info', undefined, { kind: 'cache' })`, the default 360 minutes.
pub const API_INFO: CacheParams = CacheParams {
    store: "gog_api_info",
    lifespan_min: Some(60 * 6),
    invalidate: InvalidateCheck::Always,
};

/// `gog_library`: `new CacheStore(.., null, { kind: 'user-state' })`, no expiry.
pub const LIBRARY: CacheParams = CacheParams {
    store: "gog_library",
    lifespan_min: None,
    invalidate: InvalidateCheck::Always,
};

/// `gog_achievements`: `new CacheStore(.., null, { kind: 'cache' })`, no expiry.
pub const ACHIEVEMENTS: CacheParams = CacheParams {
    store: "gog_achievements",
    lifespan_min: None,
    invalidate: InvalidateCheck::Always,
};

/// `gog_install_info`: `undefined`, the default 360 minutes.
pub const INSTALL_INFO: CacheParams = CacheParams {
    store: "gog_install_info",
    lifespan_min: Some(60 * 6),
    invalidate: InvalidateCheck::Always,
};

/// `gog_playtime_sync_queue`: `undefined`, the default 360 minutes (`kind: 'user-state'`).
pub const PLAYTIME_SYNC_QUEUE: CacheParams = CacheParams {
    store: "gog_playtime_sync_queue",
    lifespan_min: Some(60 * 6),
    invalidate: InvalidateCheck::Always,
};

/// `store.set` failed or the file could not be opened; nothing else is said (a store failure is never worded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreUnavailable;

/// The five `CacheStore`s, in the order `gog/stores.ts` creates them (`installedGamesStore` and `configStore`, which
/// come first there, are [`GogStore`]s).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GogCache {
    /// `apiInfoCache`.
    ApiInfo,
    /// `libraryStore`.
    Library,
    /// `achievementStore`.
    Achievements,
    /// `installInfoStore`.
    InstallInfo,
    /// `playtimeSyncQueue`.
    PlaytimeSyncQueue,
}

impl GogCache {
    pub const ALL: [GogCache; 5] = [
        GogCache::ApiInfo,
        GogCache::Library,
        GogCache::Achievements,
        GogCache::InstallInfo,
        GogCache::PlaytimeSyncQueue,
    ];

    /// The name, lifespan and invalidate check of this cache.
    pub fn params(self) -> CacheParams {
        match self {
            GogCache::ApiInfo => API_INFO,
            GogCache::Library => LIBRARY,
            GogCache::Achievements => ACHIEVEMENTS,
            GogCache::InstallInfo => INSTALL_INFO,
            GogCache::PlaytimeSyncQueue => PLAYTIME_SYNC_QUEUE,
        }
    }
}

/// One of the five caches, opened through the host under `<user data>/store_cache`. A file that is not a JSON object is
/// never overwritten (the host copies its bytes aside).
pub fn cache(ctx: &GogCtx, which: GogCache) -> Result<CacheView, StoreUnavailable> {
    let engine = &ctx.launch.engine;
    CacheView::open(
        &engine.host,
        &engine.paths.user_data,
        which.params(),
        engine.clock.clone(),
    )
    .map_err(|_| StoreUnavailable)
}

/// The four files of `<user data>/gog_store` the TS opens as `TypeCheckedStoreBackend`s. `auth.json` is not one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GogStore {
    /// `configStore` (`config.json`: `userData`, the stored account).
    Config,
    /// `installedGamesStore` (`installed.json`).
    Installed,
    /// `syncStore` (`saveTimestamps.json`, `clearInvalidConfig`).
    SaveTimestamps,
    /// `privateBranchesStore` (`privateBranches.json`, `clearInvalidConfig`).
    PrivateBranches,
}

impl GogStore {
    pub const ALL: [GogStore; 4] = [
        GogStore::Config,
        GogStore::Installed,
        GogStore::SaveTimestamps,
        GogStore::PrivateBranches,
    ];

    /// The file name without `.json` (electron-store's default `config` for the config store).
    pub fn name(self) -> &'static str {
        match self {
            GogStore::Config => "config",
            GogStore::Installed => "installed",
            GogStore::SaveTimestamps => "saveTimestamps",
            GogStore::PrivateBranches => "privateBranches",
        }
    }

    /// The store table's key, `gog_store/<name>`.
    pub fn row_key(self) -> String {
        format!("gog_store/{}", self.name())
    }
}

/// One `gog_store` file, opened through its table row. A file the host cannot read opens read-only (its bytes copied
/// aside, never overwritten); writes through it are refused until it is readable again.
pub fn store(ctx: &GogCtx, which: GogStore) -> Result<Arc<Store>, StoreUnavailable> {
    let row = row_for_key(&which.row_key()).ok_or(StoreUnavailable)?;
    let path = ctx.paths.store_dir.join(format!("{}.json", which.name()));
    ctx.launch
        .engine
        .host
        .open_row(row, path)
        .map_err(|_| StoreUnavailable)
}
