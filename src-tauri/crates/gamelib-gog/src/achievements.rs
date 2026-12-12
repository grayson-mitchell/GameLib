//! The comet-side achievements read of a GOG game (`GOGGame.getAchievements`, `clearAchievementCache`) in Rust (92-20): the list
//! GOG's `gameplay.gog.com/clients/<app>/users/<user>/achievements` answers in the language asked for, kept per game in the
//! `gog_achievements` cache (no expiry) until the cache or the game's entry is cleared.
//!
//! A failed request, a signed-out user, missing credentials and an answer without `items` all give an empty list, and nothing is
//! logged or stored for them (the TS caught the error silently). The token is only in the request the builder makes (T-92-104).

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_store::json::{parse, Json};

use crate::auth::{credentials, user};
use crate::ctx::GogCtx;
use crate::http::{achievements_request, send, Accept};
use crate::stores::{cache, GogCache};

/// JS truthiness of a stored value (`if (cached) return cached`).
fn truthy(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Num(_) => value.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Json::Str(text) => !text.is_empty(),
        Json::Arr(_) | Json::Obj(_) => true,
    }
}

/// `getAchievements(lang = 'en-US')`: the cached list, else GOG's, stored; `[]` when there is none to be had.
pub async fn achievements(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    lang: Option<&str>,
) -> Json {
    let empty = || Json::Arr(Vec::new());
    let store = cache(ctx, GogCache::Achievements).ok();
    if let Some(cached) = store.as_ref().and_then(|s| s.get_opt(app_name)) {
        if truthy(&cached) {
            return cached;
        }
    }
    if !user::is_logged_in(ctx) {
        return empty();
    }
    let Some(credentials) = credentials::get(ctx, host).await else {
        return empty();
    };
    let (Some(token), Some(user_id)) = (credentials.access_token(), credentials.user_id()) else {
        return empty();
    };
    let request = achievements_request(ctx, app_name, user_id, token, lang.unwrap_or("en-US"));
    let Ok(response) = send(ctx, request, Accept::Axios2xx).await else {
        return empty();
    };
    // Parsed with the key order kept: the list is stored as GOG wrote it.
    let Ok(data) = parse(&response.body) else {
        return empty();
    };
    let Some(items) = data.get("items").cloned() else {
        return empty();
    };
    if !truthy(&items) {
        return empty();
    }
    if let Some(store) = &store {
        let _ = store.set(app_name, items.clone());
    }
    items
}

/// `clearAchievementCache(app)` deletes one game's entry; without a game the whole `gog_achievements` cache is cleared.
pub fn clear(ctx: &GogCtx, app_name: Option<&str>) {
    let Ok(store) = cache(ctx, GogCache::Achievements) else {
        return;
    };
    let _ = match app_name {
        Some(app) => store.delete(app),
        None => store.clear(),
    };
}
