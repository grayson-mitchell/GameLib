//! Update checks and the pinned flag (library.ts `listUpdateableGames`, `getMetaResponse`, `checkForGameUpdate`,
//! `checkForLinuxInstallerUpdate`, `changeVersionPinnedStatus`).
//!
//! A Windows or macOS install is updateable when the build manifest GOG serves now has another etag than the one the install
//! recorded; a Linux install is compared with the version of GOG's Linux installer. The access token is fetched once through
//! `auth::credentials::get` and passed down as a parameter (Decision 3).

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde::Serialize;

use super::branches::get_builds;
use super::info_file::is_truthy;
use super::overlay::overlay_entry;
use super::reads::{installers_of, product_api};
use super::{installed_edit, is_online, log, write_installed};
use crate::auth::{credentials, user};
use crate::command::Secret;
use crate::ctx::GogCtx;
use crate::http::{meta_request, send, Accept, GogHttpError};
use crate::stores::{store, GogStore};

/// The update check of a game could not ask GOG for its builds (the TS threw out of `listUpdateableGames`). A category, never
/// the URL: the builds query can carry a branch password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildsUnavailable(pub GogHttpError);

/// What `getMetaResponse` answers: the status of the manifest request and the etag the manifest carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaResponse {
    pub status: u16,
    pub etag: Option<String>,
}

/// One game of the update list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Updateable {
    pub app_name: String,
    /// The version on offer: the etag of the served manifest, or the Linux installer's version. `None` where neither is
    /// text.
    pub target: Option<String>,
}

/// The answer of the Linux installer check. Only [`LinuxInstaller::Differs`] is an update: the TS counted an unanswered check
/// (`false`) as one (delta `gog-linux-update-unknown-is-not-an-update`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinuxInstaller {
    /// GOG's Linux installer has the version the install has.
    Current,
    /// GOG's Linux installer has another version: that version, when it is text.
    Differs(Option<String>),
    /// GOG did not answer, or lists no Linux installer.
    Unknown,
}

/// `getHeader(response, 'etag')`: a header, whatever its case.
fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// `getMetaResponse(appName, platform, etag, access_token)`: asks the CDN for the manifest of the current build with the
/// install's etag, trying each URL the build lists; the first 200 or 304 answers. A URL that fails is one Debug line and the
/// next is tried; none answering is `304` with the caller's etag (no update).
pub async fn meta_response(
    ctx: &GogCtx,
    app_name: &str,
    platform: &str,
    etag: Option<&str>,
    token: Option<&Secret>,
) -> Result<MetaResponse, GogHttpError> {
    let builds = get_builds(ctx, app_name, platform, token).await?;
    let items = builds.get("items").and_then(Json::as_array).unwrap_or(&[]);
    let urls_of = |item: &Json| item.get("urls").filter(|u| is_truthy(u)).cloned();
    let urls = items
        .iter()
        .find(|build| !build.get("branch").is_some_and(is_truthy))
        .and_then(urls_of)
        .or_else(|| items.first().and_then(urls_of));
    let urls: Vec<String> = urls
        .as_ref()
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|entry| entry.get("url").and_then(Json::as_str).map(str::to_string))
        .collect();
    for url in urls {
        match send(ctx, meta_request(ctx, &url, etag), Accept::OkOrNotModified).await {
            Ok(response) => {
                return Ok(MetaResponse {
                    status: response.status,
                    etag: header(&response.headers, "etag").map(str::to_string),
                })
            }
            Err(error) => log(
                ctx,
                Prefix::Gog,
                Level::Debug,
                &format!(
                    "Failed to obtain manifest from CDN for {app_name}, ignoring AxiosError: {}",
                    error.axios_message()
                ),
            ),
        }
    }
    Ok(MetaResponse {
        status: 304,
        etag: etag.map(str::to_string),
    })
}

/// `checkForGameUpdate`: the manifest answered 200 with an etag other than the install's. That answer is the update;
/// `None` is none.
pub async fn check_for_game_update(
    ctx: &GogCtx,
    app_name: &str,
    platform: &str,
    etag: Option<&str>,
    token: Option<&Secret>,
) -> Result<Option<MetaResponse>, GogHttpError> {
    let meta = meta_response(ctx, app_name, platform, etag, token).await?;
    Ok((meta.status == 200 && meta.etag.as_deref() != etag).then_some(meta))
}

/// `checkForLinuxInstallerUpdate(appName, version)`: whether GOG's first Linux installer has the install's version.
pub async fn check_for_linux_installer_update(
    ctx: &GogCtx,
    app_name: &str,
    version: Option<&Json>,
) -> LinuxInstaller {
    let Some(response) = product_api(ctx, app_name, &["downloads"], None).await else {
        return LinuxInstaller::Unknown;
    };
    for installer in installers_of(&response) {
        if installer.get("os").and_then(Json::as_str) == Some("linux") {
            let offered = installer.get("version");
            return if offered == version {
                LinuxInstaller::Current
            } else {
                LinuxInstaller::Differs(offered.and_then(Json::as_str).map(str::to_string))
            };
        }
    }
    LinuxInstaller::Unknown
}

/// `listUpdateableGames()`: the installed games with an update, in installed order. Nothing when offline or signed out.
pub async fn list_updateable(
    ctx: &GogCtx,
    host: &RunnerHost,
) -> Result<Vec<Updateable>, BuildsUnavailable> {
    if !is_online(ctx) || !user::is_logged_in(ctx) {
        return Ok(Vec::new());
    }
    let credentials = credentials::get(ctx, host).await;
    let token = credentials
        .as_ref()
        .and_then(|c| c.access_token())
        .map(Secret::new);
    let installed: Vec<(String, Json)> = ctx
        .library()
        .lock()
        .installed_games
        .iter()
        .map(|(name, info)| (name.clone(), info.clone()))
        .collect();
    let mut updateable = Vec::new();
    for (app_name, game) in installed {
        if game.get("pinnedVersion").is_some_and(is_truthy) {
            log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                &format!("Game {app_name} has pinned version, update check skipped"),
            );
            continue;
        }
        let platform = game.get("platform").and_then(Json::as_str);
        // Linux installs are checked against the installer's version. GOG not answering, or listing no Linux installer, is not
        // an update (delta `gog-linux-update-unknown-is-not-an-update`).
        if platform == Some("linux") {
            let check = check_for_linux_installer_update(ctx, &app_name, game.get("version")).await;
            if let LinuxInstaller::Differs(target) = check {
                updateable.push(Updateable { app_name, target });
            }
            continue;
        }
        let update = check_for_game_update(
            ctx,
            &app_name,
            platform.unwrap_or("undefined"),
            game.get("versionEtag").and_then(Json::as_str),
            token.as_ref(),
        )
        .await
        .map_err(BuildsUnavailable)?;
        if let Some(meta) = update {
            updateable.push(Updateable {
                app_name,
                target: meta.etag,
            });
        }
    }
    log(
        ctx,
        Prefix::Gog,
        Level::Info,
        &format!("Found {} game(s) to update", updateable.len()),
    );
    Ok(updateable)
}

/// `changeVersionPinnedStatus(appName, status)`: sets `pinnedVersion` on the installed record, writes the installed list and
/// pushes the game to the renderer. A game the library or the installed list does not hold changes nothing.
pub fn change_pinned_status(ctx: &GogCtx, app_name: &str, status: bool) {
    let pushed = {
        let _edit = installed_edit();
        let mut state = ctx.library().lock();
        if !state.library.contains_key(app_name) {
            return;
        }
        let Some(Json::Obj(record)) = state.installed_games.get(app_name).cloned() else {
            return;
        };
        let mut record = record;
        record.insert_js("pinnedVersion", Json::Bool(status));
        let record = Json::Obj(record);
        state
            .installed_games
            .insert(app_name.to_string(), record.clone());

        // `installedArray.splice(index, 1, installed)` over the stored list, then the whole list is written.
        let mut stored = match store(ctx, GogStore::Installed)
            .ok()
            .and_then(|installed| installed.get("installed"))
        {
            Some(Json::Arr(list)) => list,
            _ => Vec::new(),
        };
        if let Some(at) = stored
            .iter()
            .position(|entry| entry.get("appName").and_then(Json::as_str) == Some(app_name))
        {
            stored[at] = record;
        }
        write_installed(ctx, stored);
        let pushed = state
            .library
            .get(app_name)
            .map(|entry| overlay_entry(entry, &state.installed_games));
        state.commit(true);
        pushed
    };
    if let Some(game) = pushed {
        ctx.emitter()
            .emit("pushGameToLibrary", vec![game.to_value()]);
    }
}
