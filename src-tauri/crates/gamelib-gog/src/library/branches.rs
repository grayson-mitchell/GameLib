//! The builds list of a game and its private branch password (library.ts `getBuilds`, games.ts `getBranchPassword` and
//! `setBranchPassword`).
//!
//! **The password is a [`Secret`] from the moment it leaves the store.** Its `Debug` is `<redacted>`; the text is reached by
//! [`Secret::expose`] in exactly three places: the builds request's query (GOG needs it there), the `--password` of `gogdl info`
//! (92-19's install info) and [`branch_password`], the one op that answers it (D-21: the renderer's branch field). It is in no
//! log line, no error and no cache key (delta `gog-install-info-key-omits-branch-password`).
//!
//! **A token is a parameter, never an op argument** (Decision 3): `get_builds` takes the access token its caller already
//! fetched through `auth::credentials::get`.

use gamelib_store::json::{self, Json};

use super::{write_failed, LibraryEvent};
use crate::command::Secret;
use crate::ctx::GogCtx;
use crate::http::{builds_request, send, Accept, GogHttpError};
use crate::stores::{cache, store, GogCache, GogStore};

/// `privateBranchesStore.get(appName, '')`: the stored password of a game, `None` for none (an empty one is none, as the TS
/// tested `.length`).
pub fn password_of(ctx: &GogCtx, app_name: &str) -> Option<Secret> {
    match store(ctx, GogStore::PrivateBranches).ok()?.get(app_name)? {
        Json::Str(text) if !text.is_empty() => Some(Secret::new(text)),
        _ => None,
    }
}

/// `getBuilds(appName, platform, access_token)`: the builds list of a game, with the stored branch password in the query and
/// the token as a bearer, answered as the parsed body (`response.data`). A status outside 2xx, or no answer, is the error
/// (a category, never the URL: the query holds the password).
pub async fn get_builds(
    ctx: &GogCtx,
    app_name: &str,
    platform: &str,
    token: Option<&Secret>,
) -> Result<Json, GogHttpError> {
    let password = password_of(ctx, app_name);
    let request = builds_request(
        ctx,
        app_name,
        platform,
        password.as_ref().map(Secret::expose),
        token.map(Secret::expose),
    );
    let response = send(ctx, request, Accept::Axios2xx).await?;
    Ok(body_json(&response.body))
}

/// A response body as axios hands it over: parsed JSON, else the text.
pub(crate) fn body_json(body: &[u8]) -> Json {
    json::parse(body).unwrap_or_else(|_| Json::Str(String::from_utf8_lossy(body).into_owned()))
}

/// `GOGGame.getBranchPassword`: the stored password, `""` for none. The one place a password is answered (D-21).
pub fn branch_password(ctx: &GogCtx, app_name: &str) -> String {
    password_of(ctx, app_name).map_or_else(String::new, |secret| secret.expose().to_string())
}

/// `GOGGame.setBranchPassword`: stores the password (an empty one is stored as the empty text, which reads as none), and drops the
/// install info this app has cached: the key no longer carries the password, so the info `gogdl` answered under the old one
/// would otherwise be served for the new one (delta `gog-install-info-key-omits-branch-password`). The next read runs `info`.
pub fn set_branch_password(ctx: &GogCtx, app_name: &str, password: &Secret) {
    let written = store(ctx, GogStore::PrivateBranches)
        .ok()
        .is_some_and(|store| {
            store
                .set(app_name, Json::Str(password.expose().to_string()))
                .is_ok()
        });
    if !written {
        write_failed(ctx, "the branch password");
    }
    ctx.library().emit(LibraryEvent::StoreSetKeyed(
        "privateBranchesStore",
        app_name.to_string(),
    ));
    drop_cached_install_info(ctx, app_name);
}

/// Removes every install info cached for `app_name` (its keys start with `<app>_`; another app's, whose name only begins with
/// these characters, does not: `1_` is not `10_`).
fn drop_cached_install_info(ctx: &GogCtx, app_name: &str) {
    let Ok(view) = cache(ctx, GogCache::InstallInfo) else {
        return;
    };
    let prefix = format!("{app_name}_");
    for (key, _) in view.entries() {
        if key.starts_with(&prefix) && view.delete(&key).is_err() {
            write_failed(ctx, "the install info");
        }
    }
}
