//! Whether GOG answers what an update of a native Linux game needs, asked before gogdl is started.
//!
//! gogdl 1.4.1 deletes every file of `.gogdl-linux-manifest` that the answers of this run do not list
//! (`gogdl/dl/managers/linux.py`). An HTTP error for the product counts there as a product with no files, so the whole
//! game is deleted; an empty list of owned products makes the DLC count as not owned, so its files are. Both were
//! reproduced against a local server (2026-12-29).
//!
//! These are the same two requests with the same token. gogdl asks again right after; an error that starts in
//! between is what [`super::linux_update_keep`] is for.

use gamelib_store::json::Json;

use crate::command::Secret;
use crate::ctx::GogCtx;
use crate::http::{owned_products_request, send, Accept};
use crate::library::branches::body_json;
use crate::library::reads::{installers_of, product_api};

/// `Err` is the reason the update must not start: a fixed text.
pub(crate) async fn gog_answers(
    ctx: &GogCtx,
    app: &str,
    token: Option<&Secret>,
    with_dlcs: bool,
) -> Result<(), &'static str> {
    let product = product_api(ctx, app, &["downloads", "expanded_dlcs"], token)
        .await
        .ok_or("GOG did not answer the game data")?;
    let has_linux = installers_of(&product)
        .iter()
        .any(|installer| installer.get("os").and_then(Json::as_str) == Some("linux"));
    if !has_linux {
        return Err("GOG lists no Linux installer");
    }
    if with_dlcs && !owns_anything(ctx, token).await {
        return Err("GOG did not answer the owned games");
    }
    Ok(())
}

/// Whether GOG lists any owned product for this sign-in. The user owns at least the game being updated, so an empty
/// list is a failed answer.
async fn owns_anything(ctx: &GogCtx, token: Option<&Secret>) -> bool {
    let request = owned_products_request(ctx, token.map(Secret::expose));
    let Ok(response) = send(ctx, request, Accept::Axios2xx).await else {
        return false;
    };
    body_json(&response.body)
        .get("owned")
        .and_then(Json::as_array)
        .is_some_and(|owned| !owned.is_empty())
}
