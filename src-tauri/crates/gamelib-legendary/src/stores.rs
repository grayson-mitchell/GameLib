//! The two persisted stores the runner-backed reads write: `legendary_install_info` (the install info `legendary
//! info` answers, per app name) and `legendary_library` (the game list a refresh persists), the TS `CacheStore`s of
//! `legendary/stores.ts`.
//!
//! Both go through [`gamelib_info::cache_view::CacheView`], the 86 port of the `CacheStore` semantics over the one
//! store owner (per-key timestamps and lifespans, dot-path keys), so the bytes and the expiry match what the TS
//! wrote. A write is per key through the host with `Origin::Rust`, which is what makes the shell send the
//! sidecar's mirror a `changed` event (85-17); the mirror's own writes are per key too, so neither rewrites the
//! other's key (T-91-30).
//!
//! The two stores the extra-info fetches use sit here too: `legendary_gameinfo` (the `ExtraInfo` a game page shows,
//! keyed by namespace) and `legendary_games_override` (the overrides document, one key, seven days).
//!
//! The TS store parameters: `legendary_install_info` is `new CacheStore(name, undefined, { kind: 'cache' })`, and
//! `undefined` takes the constructor's default of six hours (the plan's note said "no lifespan"; the default
//! parameter makes it 360 minutes, which `library::cached_install_info` already read). `legendary_library` is
//! `new CacheStore(name, null, { kind: 'user-state' })`: no expiry.

use gamelib_info::cache_view::{CacheParams, CacheView, InvalidateCheck};
use gamelib_store::json::Json;

use crate::ctx::LegendaryCtx;

/// `legendary_install_info`: six hours (the `CacheStore` default for an `undefined` lifespan), the default check.
pub const INSTALL_INFO: CacheParams = CacheParams {
    store: "legendary_install_info",
    lifespan_min: Some(60 * 6),
    invalidate: InvalidateCheck::Always,
};

/// `legendary_library`: no lifespan.
pub const LIBRARY: CacheParams = CacheParams {
    store: "legendary_library",
    lifespan_min: None,
    invalidate: InvalidateCheck::Always,
};

/// `legendary_gameinfo`: `new CacheStore<ExtraInfo>('legendary_gameinfo', undefined, { kind: 'cache' })`, so six hours
/// like `legendary_install_info`.
pub const GAME_INFO: CacheParams = CacheParams {
    store: "legendary_gameinfo",
    lifespan_min: Some(60 * 6),
    invalidate: InvalidateCheck::Always,
};

/// `legendary_games_override`: `new CacheStore('legendary_games_override', 60 * 24 * 7, { kind: 'cache' })`, seven
/// days, the default check.
pub const GAMES_OVERRIDE: CacheParams = CacheParams {
    store: "legendary_games_override",
    lifespan_min: Some(60 * 24 * 7),
    invalidate: InvalidateCheck::Always,
};

/// The one key of the overrides store (`gamesOverrideStore.get('gamesOverride')`).
pub const GAMES_OVERRIDE_KEY: &str = "gamesOverride";

/// `store.set` failed or the file could not be opened; nothing else is said (a store failure is never worded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreUnavailable;

fn open(ctx: &LegendaryCtx, params: CacheParams) -> Result<CacheView, StoreUnavailable> {
    let engine = &ctx.launch.engine;
    CacheView::open(
        &engine.host,
        &engine.paths.user_data,
        params,
        engine.clock.clone(),
    )
    .map_err(|_| StoreUnavailable)
}

/// `store.clear()` of one of the stores above: every entry and its timestamp go, as `CacheStore.clear` removes them. The
/// store file is emptied through the host as `Origin::Rust`, so the sidecar's mirror is told.
pub fn clear(ctx: &LegendaryCtx, params: CacheParams) -> Result<(), StoreUnavailable> {
    open(ctx, params)?.clear().map_err(|_| StoreUnavailable)
}

/// The library entries of the titles that are installed now (debug/signed-out-installed-games-hidden). `installed_games`
/// (`installed.json`, kept fresh by the watcher) is what says a title is installed; the persisted list only lags it, because
/// it is written at a refresh. So an entry is kept when its app name is in `installed_games`, and the in-memory entry (the
/// current one) stands in for the stored one when the library has loaded it. A title with neither entry has nothing to show
/// and is left out.
fn installed_library_entries(ctx: &LegendaryCtx) -> Vec<Json> {
    let stored = get_library(ctx);
    let state = ctx.library();
    state
        .installed_games
        .keys()
        .filter_map(|app_name| {
            state.library.get(app_name).cloned().or_else(|| {
                stored
                    .iter()
                    .find(|game| {
                        matches!(game, Json::Obj(fields)
                            if matches!(fields.get("app_name"), Some(Json::Str(name)) if name == app_name))
                    })
                    .cloned()
            })
        })
        .collect()
}

/// `libraryStore.clear()` for a sign-out, then the INSTALLED titles' entries written back (debug/signed-out-installed-games-hidden).
/// An installed game needs no account to launch and this list is where its title and art live, so a sign-out that emptied the
/// list left the library nothing to show. The clear still runs first and whole, and every other cache a sign-out empties stays
/// empty. `Err` is the clear failing (the list may remain), which the caller treats as a sign-out that did not hold; a
/// write-back that fails after a held clear is [`LibraryKept::WriteBackFailed`] (the list is empty, as before this change).
pub fn clear_library_keeping_installed(
    ctx: &LegendaryCtx,
) -> Result<LibraryKept, StoreUnavailable> {
    let kept = installed_library_entries(ctx);
    clear(ctx, LIBRARY)?;
    if kept.is_empty() {
        return Ok(LibraryKept::Written);
    }
    Ok(match set_library(ctx, kept) {
        Ok(()) => LibraryKept::Written,
        Err(_) => LibraryKept::WriteBackFailed,
    })
}

/// How [`clear_library_keeping_installed`] ended once the clear held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryKept {
    /// The installed titles' entries are in the list (or there were none to write).
    Written,
    /// The list was cleared but the installed entries could not be written back: the library has none until the next sign-in.
    WriteBackFailed,
}

/// `installStore.get(appName)`: the cached entry, read as `CacheStore.get` reads it. An entry older than six hours
/// is deleted (both its keys) and reads as absent. `None` too when the store cannot be opened.
pub fn get_install_info(ctx: &LegendaryCtx, app_name: &str) -> Option<Json> {
    open(ctx, INSTALL_INFO).ok()?.get_opt(app_name)
}

/// `installStore.set(appName, info)`.
pub fn set_install_info(
    ctx: &LegendaryCtx,
    app_name: &str,
    info: Json,
) -> Result<(), StoreUnavailable> {
    open(ctx, INSTALL_INFO)?
        .set(app_name, info)
        .map_err(|_| StoreUnavailable)
}

/// `libraryStore.get('library', [])`: the game list a refresh persisted, empty when there is none or the store cannot
/// be opened. A stored value that is not a list reads as empty too (the TS would throw on it; nothing writes one).
pub fn get_library(ctx: &LegendaryCtx) -> Vec<Json> {
    match open(ctx, LIBRARY).ok().and_then(|v| v.get_opt("library")) {
        Some(Json::Arr(games)) => games,
        _ => Vec::new(),
    }
}

/// `libraryStore.set('library', games)`.
pub fn set_library(ctx: &LegendaryCtx, games: Vec<Json>) -> Result<(), StoreUnavailable> {
    open(ctx, LIBRARY)?
        .set("library", Json::Arr(games))
        .map_err(|_| StoreUnavailable)
}

/// `gameInfoStore.get(namespace)`: the cached extra info, read as `CacheStore.get` reads it (an entry older than six
/// hours is deleted and reads as absent). `None` too when the store cannot be opened.
pub fn get_game_info(ctx: &LegendaryCtx, namespace: &str) -> Option<Json> {
    open(ctx, GAME_INFO).ok()?.get_opt(namespace)
}

/// `gameInfoStore.set(namespace, info)`.
pub fn set_game_info(
    ctx: &LegendaryCtx,
    namespace: &str,
    info: Json,
) -> Result<(), StoreUnavailable> {
    open(ctx, GAME_INFO)?
        .set(namespace, info)
        .map_err(|_| StoreUnavailable)
}

/// `gamesOverrideStore.get('gamesOverride')`: the cached overrides, absent once seven days old. `None` too when the
/// store cannot be opened.
pub fn get_games_override(ctx: &LegendaryCtx) -> Option<Json> {
    open(ctx, GAMES_OVERRIDE).ok()?.get_opt(GAMES_OVERRIDE_KEY)
}

/// `gamesOverrideStore.set('gamesOverride', overrides)`.
pub fn set_games_override(ctx: &LegendaryCtx, overrides: Json) -> Result<(), StoreUnavailable> {
    open(ctx, GAMES_OVERRIDE)?
        .set(GAMES_OVERRIDE_KEY, overrides)
        .map_err(|_| StoreUnavailable)
}
