//! The nile store handles over `gamelib-store` (`storeManagers/nile/stores.ts`, 92.2-17, T-92.2-38): the two caches the
//! Amazon library keeps and `nileConfigStore`, with the TypeScript's names and kinds, so a TS build and this crate read each
//! other's files.
//!
//! **Caches.** [`cache`] opens one of the two as a [`CacheView`], the port of the `CacheStore` semantics (per-key timestamps
//! and lifespans) over the one store owner. The lifespans are the TS constructor arguments: `nile_install_info` takes the
//! default 360 minutes (`new CacheStore(name, undefined, { kind: 'cache' })`), `nile_library` has none
//! (`new CacheStore(name, null, { kind: 'user-state' })`).
//!
//! **Config store.** [`config_store`] opens `nile_store/config.json` through its row in the shared store table (the TS
//! `TypeCheckedStoreBackend('nileConfigStore', { cwd: 'nile_store' })`, `kind: 'user-state'`). It holds `userData` (the
//! account copy the app reads after a restart: exactly `{ name, user_id }`, written by [`write_user_data`] when a sign-in
//! stores the account it just made, 92.3-02, delta `nile-user-data-stores-name-and-user-id-only`; a read never writes it) and `expired` (the sign-in expiry latch this
//! crate clears and the TS owner sets).
//!
//! **Writes** go per key through the host with `Origin::Rust`. A store that cannot be opened or written is the fixed
//! [`StoreUnavailable`]; nothing here words a path.

use std::sync::Arc;

use gamelib_info::cache_view::{CacheParams, CacheView, InvalidateCheck};
use gamelib_store::host::Store;
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;

use crate::ctx::NileCtx;

/// `nile_install_info`: the default 360 minutes, `kind: 'cache'`.
pub const INSTALL_INFO: CacheParams = CacheParams {
    store: "nile_install_info",
    lifespan_min: Some(60 * 6),
    invalidate: InvalidateCheck::Always,
};

/// `nile_library`: no expiry, `kind: 'user-state'`. It holds one key, [`LIBRARY_KEY`].
pub const LIBRARY: CacheParams = CacheParams {
    store: "nile_library",
    lifespan_min: None,
    invalidate: InvalidateCheck::Always,
};

/// The one key of `nile_library`: the whole list of library entries (`libraryStore.set('library', arr)`).
pub const LIBRARY_KEY: &str = "library";

/// The sign-in expiry latch in `nileConfigStore` (`configStore.get('expired')`). Only `true` is ever stored.
pub const EXPIRED_KEY: &str = "expired";

/// The signed-in account copy (`configStore.get('userData')`): `{ name, user_id }` and nothing else.
pub const USER_DATA_KEY: &str = "userData";

/// The `nile_store` folder's row in the store table (`nileConfigStore` is its `config` file).
const CONFIG_ROW: &str = "nile_store/config";

/// A store could not be opened or written. Nothing else is said: a store failure is never worded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreUnavailable;

/// The two caches, in the order `stores.ts` creates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NileCache {
    /// `installStore`.
    InstallInfo,
    /// `libraryStore`.
    Library,
}

impl NileCache {
    pub const ALL: [NileCache; 2] = [NileCache::InstallInfo, NileCache::Library];

    /// The name, lifespan and invalidate check of this cache.
    pub fn params(self) -> CacheParams {
        match self {
            NileCache::InstallInfo => INSTALL_INFO,
            NileCache::Library => LIBRARY,
        }
    }
}

/// One of the two caches, opened through the host under `<user data>/store_cache`. A file that is not a JSON object is
/// never overwritten (the host copies its bytes aside).
pub fn cache(ctx: &NileCtx, which: NileCache) -> Result<CacheView, StoreUnavailable> {
    let engine = &ctx.launch.engine;
    CacheView::open(
        &engine.host,
        &ctx.paths.user_data,
        which.params(),
        engine.clock.clone(),
    )
    .map_err(|_| StoreUnavailable)
}

/// `nileConfigStore`, opened through its table row (`<user data>/nile_store/config.json`).
pub fn config_store(ctx: &NileCtx) -> Result<Arc<Store>, StoreUnavailable> {
    let row = row_for_key(CONFIG_ROW).ok_or(StoreUnavailable)?;
    let path = ctx.paths.user_data.join("nile_store").join("config.json");
    ctx.launch
        .engine
        .host
        .open_row(row, path)
        .map_err(|_| StoreUnavailable)
}

/// `libraryStore.get('library', [])`: the stored list, empty when there is none or it is not a list.
pub fn stored_library(ctx: &NileCtx) -> Vec<Json> {
    match cache(ctx, NileCache::Library).map(|view| view.get_opt(LIBRARY_KEY)) {
        Ok(Some(Json::Arr(entries))) => entries,
        _ => Vec::new(),
    }
}

/// `libraryStore.set('library', entries)`.
pub fn write_library(ctx: &NileCtx, entries: Vec<Json>) -> Result<(), StoreUnavailable> {
    cache(ctx, NileCache::Library)?
        .set(LIBRARY_KEY, Json::Arr(entries))
        .map_err(|_| StoreUnavailable)
}

/// Whether the expiry latch is set (only `true` counts, as the verdict's `is_set`).
pub fn expired(ctx: &NileCtx) -> bool {
    config_store(ctx)
        .ok()
        .and_then(|store| store.get(EXPIRED_KEY))
        .is_some_and(|flag| flag == Json::Bool(true))
}

/// `configStore.set('userData', ...)`: the account copy a sign-in stores, exactly `name` and `user_id` (T-92.2-36, T-92.3-05). Nothing else
/// of `current_user.json` (a token, an email) ever reaches the store. An identical copy is not written again. Never logs.
pub fn write_user_data(ctx: &NileCtx, name: &str, user_id: &str) -> Result<(), StoreUnavailable> {
    let copy = Json::from(serde_json::json!({ "name": name, "user_id": user_id }));
    let store = config_store(ctx)?;
    if store.get(USER_DATA_KEY).as_ref() == Some(&copy) {
        return Ok(());
    }
    store.set(USER_DATA_KEY, copy).map_err(|_| StoreUnavailable)
}

/// `configStore.delete(key)`: removes `key` when it is there. `true` when something was removed. A store that cannot be
/// written leaves the key and answers `false`.
pub fn delete_config_key(ctx: &NileCtx, key: &str) -> bool {
    config_store(ctx)
        .and_then(|store| store.remove(key).map_err(|_| StoreUnavailable))
        .unwrap_or(false)
}

/// `clearCache('nile', { keepInstalled })`: `nile_install_info` and `nile_library` are emptied; with `keep_installed` the
/// library entries marked installed (read before the clear) are written back after it. Every cache is tried even when an
/// earlier one fails; `false` when any could not be written.
pub fn clear_cache(ctx: &NileCtx, keep_installed: bool) -> bool {
    let kept: Vec<Json> = if keep_installed {
        stored_library(ctx)
            .into_iter()
            .filter(|game| game.get("is_installed") == Some(&Json::Bool(true)))
            .collect()
    } else {
        Vec::new()
    };
    let mut ok = cache(ctx, NileCache::InstallInfo).is_ok_and(|view| view.clear().is_ok());
    ok &= cache(ctx, NileCache::Library).is_ok_and(|view| view.clear().is_ok());
    if !kept.is_empty() {
        ok &= write_library(ctx, kept).is_ok();
    }
    ok
}
