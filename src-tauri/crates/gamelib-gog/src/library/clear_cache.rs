//! `clearCache(deps, 'gog', { keepInstalled })` in Rust (92.1-02, D-12, the 92-20 `clearCache` owed line): the four gog caches the
//! TS emptied (`apiInfoCache`, `libraryStore`, `installInfoStore`, `achievementStore`; not the playtime queue), as one op the
//! sidecar's Clear Cache, version-change and language paths reach over `rustInvoke`.
//!
//! **Order (the TS's, kept).** The installed games' library entries are read first when asked (`keepInstalled`), each cache is
//! cleared through [`crate::stores::cache`], and the kept entries are written back after the library clear. The clear still runs
//! whole, because the clear generation (see [`super::refresh`]) counts the clears the store host applies to `gog_library` and
//! `gog_api_info`, and a refresh pass that began earlier checks it before it commits: a clear that was skipped would let that
//! pass write what it fetched before the clear.
//!
//! **Failure.** Every cache is tried even when an earlier one fails (the TS threw on the first), and a failed write-back counts
//! too: the caller asked for those entries to be kept. Any failure is one fixed line in the log (no path, no key) and the fixed
//! answer [`FAILED`]. Clearing an empty cache is a success, so the op is idempotent: a second call leaves the same empty caches and
//! answers `null` again.

use std::collections::HashSet;

use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde::Deserialize;

use super::log;
use crate::ctx::GogCtx;
use crate::stores::{cache, store, GogCache, GogStore};

/// The fixed answer when a cache could not be emptied (or the kept entries could not be written back): never a path.
pub const FAILED: &str = "gog_clear_cache:failed";

/// The one line logged for a failure: no path, no cache name, no entry.
pub const FAILED_LOG: &str = "GOG clear cache: a cache could not be cleared";

/// `gog_clear_cache`'s one argument. `keep_installed` is the sign-outs' flag (`ClearCacheOptions.keepInstalled`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClearCacheArgs {
    #[serde(default)]
    pub keep_installed: bool,
}

/// `installedGogLibrary`: the library entries whose game is installed. The cache keeps no install data of its own, so the
/// installed-games store names them (`installed.json`, `installed[].appName`; the library's `games[].app_name`), in the library's
/// own order. Shared with the sign-out's cache clear.
pub(crate) fn installed_library_entries(ctx: &GogCtx) -> Vec<Json> {
    let installed: HashSet<String> = store(ctx, GogStore::Installed)
        .ok()
        .and_then(|installed| installed.get("installed"))
        .map(|list| match list {
            Json::Arr(games) => games
                .iter()
                .filter_map(|game| match game {
                    Json::Obj(fields) => fields
                        .get("appName")
                        .and_then(Json::as_str)
                        .map(str::to_string),
                    _ => None,
                })
                .collect(),
            _ => HashSet::new(),
        })
        .unwrap_or_default();
    let stored = cache(ctx, GogCache::Library)
        .ok()
        .and_then(|library| library.get_opt("games"));
    match stored {
        Some(Json::Arr(games)) => games
            .into_iter()
            .filter(|game| match game {
                Json::Obj(fields) => fields
                    .get("app_name")
                    .and_then(Json::as_str)
                    .is_some_and(|name| installed.contains(name)),
                _ => false,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `cache.clear()` of one gog cache.
fn clear_one(ctx: &GogCtx, which: GogCache) -> bool {
    cache(ctx, which).is_ok_and(|view| view.clear().is_ok())
}

/// Empties `gog_api_info`, `gog_library`, `gog_install_info` and `gog_achievements`; with `keep_installed` the installed games'
/// library entries (read before the clear) are written back after the library clear. `Err` is [`FAILED`], after one fixed log line.
pub fn clear_cache(ctx: &GogCtx, keep_installed: bool) -> Result<(), String> {
    let kept = if keep_installed {
        installed_library_entries(ctx)
    } else {
        Vec::new()
    };
    let mut ok = clear_one(ctx, GogCache::ApiInfo);
    ok &= clear_one(ctx, GogCache::Library);
    if !kept.is_empty() {
        ok &= cache(ctx, GogCache::Library)
            .is_ok_and(|view| view.set("games", Json::Arr(kept)).is_ok());
    }
    ok &= clear_one(ctx, GogCache::InstallInfo);
    ok &= clear_one(ctx, GogCache::Achievements);
    if ok {
        Ok(())
    } else {
        log(ctx, Prefix::Gog, Level::Error, FAILED_LOG);
        Err(FAILED.to_string())
    }
}
