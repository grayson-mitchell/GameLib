//! The builds list of a game and its private branch password (library.ts `getBuilds`, games.ts `getBranchPassword` and
//! `setBranchPassword`).
//!
//! **The password is a [`Secret`] from the moment it leaves the store.** Its `Debug` is `<redacted>`; the text is reached by
//! [`Secret::expose`] in exactly four places: the builds request's query, the `--password` of `gogdl info` (92-19's install
//! info), the install-info cache key and [`branch_password`], the one op that answers it (D-21: the renderer's branch field).
//! It is in no log line and no error.
//!
//! **A token is a parameter, never an op argument** (Decision 3): `get_builds` takes the access token its caller already
//! fetched through `auth::credentials::get`.

use gamelib_store::json::{self, Json};

use super::{write_failed, LibraryEvent};
use crate::command::Secret;
use crate::ctx::GogCtx;
use crate::http::{builds_request, send, Accept, GogHttpError};
use crate::stores::{store, GogStore};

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

/// `GOGGame.setBranchPassword`: stores the password (an empty one is stored as the empty text, which reads as none).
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
}
