//! `getInstallInfo` (library.ts 827-1073): what installing a game on a platform needs to show (sizes, languages, branches,
//! builds, DLC), from `gogdl info`, cached per game, platform, branch and build.
//!
//! The flow is the TS order: the cache, offline, signed out, no game data, then one `gogdl info` run; the library entry learns
//! the game's `folder_name` and cloud-save location (one library refresh first when the library does not hold the game); the
//! answer is cached and returned.
//!
//! **The branch password** is a [`Secret`] throughout: it reaches `gogdl` after `--password` (the runner redacts that value in
//! its own log) and nothing else (T-92-97). The cache key does not carry it (delta
//! `gog-install-info-key-omits-branch-password`); setting a password drops the app's cached install info instead.
//!
//! `gogdl info` has no idle bound (Decision 5): the TS had none, and `guarded` ends the op at exit.
//!
//! **A refused certificate** (quick 261231-dm2) is the one failure that is told apart: a run with nothing on stdout that
//! said it refused a server's certificate lets the op name the cause (`read_install_info`). Only the fact leaves the
//! stream: gogdl's text, which can quote a request URL with the branch password, is kept nowhere.

use std::sync::Arc;

use gamelib_core::helper_output::Helper;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{self, Json, Obj};
use serde::Deserialize;

use super::branches::password_of;
use super::gamesdb::get_save_sync_location;
use super::info_file::is_truthy;
use super::overlay::{game_info, object};
use super::reads::{gog_locale, num_json, number_or_zero, object_of};
use super::refresh::{self, RefreshEnd, RefreshOptions};
use super::{app_name_of, is_online, log, stored_games, write_failed, LibraryEvent};
use crate::auth::user;
use crate::command::{GogdlCommand, InfoArgs};
use crate::ctx::GogCtx;
use crate::parse::output::{self, InstallInfo};
use crate::runner::{run_gogdl, RunOptions};
use crate::stores::{cache, GogCache};

/// The `{ branch?, build? }` of `getInstallInfo`'s third argument.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallOptions {
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub build: Option<String>,
}

/// Why [`read_install_info`] had no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoInstallInfo {
    /// There is no answer to give.
    Nothing,
    /// The run had no answer and gogdl said it refused a server's certificate.
    CertificateRejected,
}

/// The key an install info is cached under: `${appName}_${platform}_${branch}_${build}_`, `undefined` for no build. The TS key
/// ended with the branch password; this one ends where an empty password would (so a key without a password is the same text
/// it always was) and holds none (delta `gog-install-info-key-omits-branch-password`).
pub fn install_info_key(
    app_name: &str,
    platform: &str,
    branch: &str,
    build: Option<&str>,
) -> String {
    format!(
        "{app_name}_{platform}_{branch}_{}_",
        build.unwrap_or("undefined")
    )
}

/// The abort id of the read the game page starts: one of its own beside the game's, which every op on the game claims. Under
/// the game's, an uninstall pressed while the page loads was refused as already running (delta
/// `gog-install-info-has-its-own-abort-id`). No app name holds a `/`.
pub(crate) fn page_read_abort_id(app_name: &str) -> String {
    format!("{app_name}/install-info")
}

/// What one `gogdl info` run left: its stdout, its stderr, the error the runner named, whether it was aborted.
struct Ran {
    stdout: String,
    stderr: String,
    error: Option<String>,
    aborted: bool,
}

/// The `getInstallInfo` answer for a game that has no content-system API (an offline-installer-only title): the shape with
/// every size zero.
fn content_system_stub(app_name: &str, title: Option<&Json>) -> Json {
    let zero_sizes = object(vec![(
        "*",
        object(vec![
            ("download_size", num_json(0.0)),
            ("disk_size", num_json(0.0)),
        ]),
    )]);
    object(vec![
        (
            "game",
            object_of(vec![
                ("app_name", Some(Json::Str(app_name.to_string()))),
                ("title", title.cloned()),
                ("launch_options", Some(Json::Arr(Vec::new()))),
                ("owned_dlc", Some(Json::Arr(Vec::new()))),
                ("version", Some(Json::Str(String::new()))),
                ("branches", Some(Json::Arr(Vec::new()))),
                ("buildId", Some(Json::Str(String::new()))),
            ]),
        ),
        (
            "manifest",
            object(vec![
                ("app_name", Json::Str(app_name.to_string())),
                ("disk_size", num_json(0.0)),
                ("download_size", num_json(0.0)),
                ("languages", Json::Arr(Vec::new())),
                ("versionEtag", Json::Str(String::new())),
                ("dependencies", Json::Arr(Vec::new())),
                ("perLangSize", zero_sizes),
            ]),
        ),
    ])
}

/// `obj[key] = value`, where `undefined` leaves no key once the object is written.
fn assign(fields: &mut Obj, key: &str, value: Option<Json>) {
    match value {
        Some(value) => {
            fields.insert_js(key, value);
        }
        None => {
            fields.remove(key);
        }
    }
}

/// The size of one depot map under `key`: `size[key]?.<field> || 0`.
fn depot_size(sizes: Option<&Json>, key: &str, field: &str) -> f64 {
    number_or_zero(sizes.and_then(|s| s.get(key)).and_then(|e| e.get(field)))
}

/// The highest size to show (with every DLC): the universal depot, the language depot, and the same of each DLC. gogdl's own
/// total wins when it gives one.
fn total_size(info: &Json, field: &str, language: Option<&str>) -> Json {
    if let Some(given) = info.get(field).filter(|value| is_truthy(value)) {
        return given.clone();
    }
    let sizes = info.get("size");
    let mut total = depot_size(sizes, "*", field);
    if let Some(language) = language {
        total += depot_size(sizes, language, field);
    }
    for dlc in info.get("dlcs").and_then(Json::as_array).unwrap_or(&[]) {
        let dlc_sizes = dlc.get("size");
        total += depot_size(dlc_sizes, "*", field);
        if let Some(language) = language {
            total += depot_size(dlc_sizes, language, field);
        }
    }
    num_json(total)
}

/// The languages the UI would like, best first: the catalog's language (`i18next.language`) as GOG spells it
/// ([`super::reads::gog_locale`]), then English (`i18next.languages` ended with its fallback; Decision 2).
pub fn ui_languages(ctx: &GogCtx) -> Vec<String> {
    vec![gog_locale(ctx), "en".to_string()]
}

/// The language the sizes are counted for: the first of `wanted` that GOG lists a language of, and that language, else the
/// first GOG lists.
fn pick_language<'a>(wanted: &[String], available: &[&'a str]) -> Option<&'a str> {
    let mut language = available.first().copied();
    if let Some(found) = wanted
        .iter()
        .find(|wanted| available.iter().any(|a| a.starts_with(wanted.as_str())))
    {
        if let Some(matching) = available.iter().find(|a| a.starts_with(found.as_str())) {
            language = Some(matching);
        }
    }
    language
}

/// `getInstallInfo(appName, installPlatform, options)`: the install info of a game, or `None` when it cannot be had (offline
/// with nothing cached, signed out, an unknown game, a failed run). For an install, update or import of the game: the run has
/// the game's abort id, which the op holds, so that a cancel of the op ends it.
pub async fn install_info(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    platform: Option<&str>,
    options: Option<&InstallOptions>,
) -> Option<Json> {
    let languages = ui_languages(ctx);
    read_install_info(ctx, host, app_name, platform, options, &languages, app_name)
        .await
        .ok()
}

/// The game page's read with the languages the UI prefers given (best first), so a test pins them.
pub async fn install_info_for(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    platform: Option<&str>,
    options: Option<&InstallOptions>,
    wanted_languages: &[String],
) -> Option<Json> {
    read_install_info(
        ctx,
        host,
        app_name,
        platform,
        options,
        wanted_languages,
        &page_read_abort_id(app_name),
    )
    .await
    .ok()
}

/// [`install_info_for`] under `abort_id`, saying why there is no answer.
pub(crate) async fn read_install_info(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    platform: Option<&str>,
    options: Option<&InstallOptions>,
    wanted_languages: &[String],
    abort_id: &str,
) -> Result<Json, NoInstallInfo> {
    let branch = options
        .and_then(|o| o.branch.as_deref())
        .filter(|b| !b.is_empty())
        .unwrap_or("null");
    let build = options.and_then(|o| o.build.as_deref());
    let mut platform = platform.unwrap_or("windows").to_lowercase();
    if platform == "mac" {
        platform = "osx".to_string();
    }

    let password = password_of(ctx, app_name);
    let key = install_info_key(app_name, &platform, branch, build);

    if let Some(cached) = cache(ctx, GogCache::InstallInfo)
        .ok()
        .and_then(|view| view.get_opt(&key))
        .filter(is_truthy)
    {
        log(
            ctx,
            Prefix::Gog,
            Level::Info,
            &format!("Got install info from cache for {app_name} on {platform} platform"),
        );
        return Ok(cached);
    }

    if !is_online(ctx) {
        log(
            ctx,
            Prefix::Gog,
            Level::Warning,
            "App offline, unable to get install info",
        );
        return Err(NoInstallInfo::Nothing);
    }

    // Login gate only: a local config read, no `gogdl auth` run.
    if !user::is_logged_in(ctx) {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "Not logged in, cannot get install info",
        );
        return Err(NoInstallInfo::Nothing);
    }
    let Some(game_data) = game_info(ctx, app_name) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            "Game data falsy in getInstallInfo",
        );
        return Err(NoInstallInfo::Nothing);
    };

    let command = GogdlCommand::Info(InfoArgs {
        app: app_name.to_string(),
        os: platform.clone(),
        branch: (branch != "null").then(|| branch.to_string()),
        build: build.filter(|b| !b.is_empty()).map(str::to_string),
        password: password.clone(),
    });
    let run_options = RunOptions {
        abort_id: Some(abort_id.to_string()),
        log_message_prefix: Some("Getting game metadata".to_string()),
        ..RunOptions::default()
    };
    // The result of a failed run holds none of gogdl's text: only the stream does. The run does not observe, so one that
    // joined an identical run already in flight hears nothing and has no cause to name.
    let heard = WatchedSink::new(Helper::Gogdl, Arc::new(NullSink));
    let ran = match run_gogdl(ctx, &command, run_options, host, heard.clone()).await {
        Ok(result) => Ran {
            stdout: result.stdout,
            stderr: result.stderr,
            error: result.error,
            aborted: result.abort == Some(true),
        },
        Err(error) => Ran {
            stdout: String::new(),
            stderr: String::new(),
            error: Some(error.text().to_string()),
            aborted: false,
        },
    };

    if ran.stdout.is_empty() || ran.aborted {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            &format!(
                "stdout = {} and res.abort = {} in getInstallInfo",
                !ran.stdout.is_empty(),
                ran.aborted
            ),
        );
        if ran
            .stderr
            .contains("Game doesn't support content system api")
        {
            return Ok(content_system_stub(app_name, game_data.get("title")));
        }
        if !ran.aborted && heard.heard().certificate {
            return Err(NoInstallInfo::CertificateRejected);
        }
        return Err(NoInstallInfo::Nothing);
    }
    if let Some(error) = &ran.error {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            &format!("Failed to get game metadata for {app_name}: {error}"),
        );
    }

    let gog_info = match output::install_info(&ran.stdout) {
        InstallInfo::Parsed(_) => {
            json::parse(ran.stdout.as_bytes()).map_err(|_| NoInstallInfo::Nothing)?
        }
        InstallInfo::Unparsed(failure) => {
            log(
                ctx,
                Prefix::Gog,
                Level::Error,
                &format!(
                    "Error when parsing JSON file on getInstallInfo {}",
                    parse_failure_text(failure.utf16_len)
                ),
            );
            return Err(NoInstallInfo::Nothing);
        }
        InstallInfo::NoOutput => return Err(NoInstallInfo::Nothing),
    };
    if !matches!(gog_info, Json::Obj(_)) {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            &format!("Failed to get game metadata for {app_name}: unexpected answer"),
        );
        return Err(NoInstallInfo::Nothing);
    }

    // The library must hold the game: one refresh when it does not.
    let find = |ctx: &GogCtx| {
        stored_games(ctx)
            .into_iter()
            .find(|game| app_name_of(game) == Some(app_name))
    };
    let mut library_entry = find(ctx);
    if library_entry.is_none() {
        if refresh::refresh(ctx, host, &RefreshOptions::default()).await == RefreshEnd::Cancelled {
            return Err(NoInstallInfo::Nothing);
        }
        library_entry = find(ctx);
    }
    let Some(library_entry) = library_entry else {
        log(
            ctx,
            Prefix::Gog,
            Level::Warning,
            &format!("getInstallInfo: {app_name} not found in libraryStore"),
        );
        return Err(NoInstallInfo::Nothing);
    };

    // The cloud-save location, once, for an installed game that is not a Linux one.
    let mut save_location = game_data.get("gog_save_location").cloned();
    let installed = ctx.library().lock().installed_games.get(app_name).cloned();
    if !library_entry
        .get("gog_save_location")
        .is_some_and(is_truthy)
    {
        if let Some(installed) = installed
            .as_ref()
            .filter(|i| i.get("platform").and_then(Json::as_str) != Some("linux"))
        {
            // An unread remote config is "no locations" here: the install info is still answered.
            save_location = get_save_sync_location(ctx, app_name, installed)
                .await
                .ok()
                .flatten();
        }
    }

    let folder_name = gog_info.get("folder_name").cloned();
    let mut games = stored_games(ctx);
    if let Some(Json::Obj(fields)) = games
        .iter_mut()
        .find(|game| app_name_of(game) == Some(app_name))
    {
        assign(fields, "folder_name", folder_name.clone());
        assign(fields, "gog_save_location", save_location.clone());
    }
    let written = cache(ctx, GogCache::Library)
        .ok()
        .is_some_and(|view| view.set("games", Json::Arr(games)).is_ok());
    if !written {
        write_failed(ctx, "the library");
    }
    ctx.library()
        .emit(LibraryEvent::StoreSet("libraryStore", "games"));
    {
        let mut state = ctx.library().lock();
        let mut entry = state
            .library
            .get(app_name)
            .cloned()
            .unwrap_or_else(|| library_entry.clone());
        if let Json::Obj(fields) = &mut entry {
            assign(fields, "folder_name", folder_name);
            assign(fields, "gog_save_location", save_location);
        }
        let mut changed = false;
        state.set_game(&mut changed, app_name, entry);
        state.commit(changed);
    }

    let available: Vec<&str> = gog_info
        .get("languages")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(Json::as_str)
        .collect();
    let language = pick_language(wanted_languages, &available);

    let owned_dlc: Vec<Json> = gog_info
        .get("dlcs")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|dlc| {
            object_of(vec![
                ("app_name", dlc.get("id").cloned()),
                ("title", dlc.get("title").cloned()),
                ("perLangSize", dlc.get("size").cloned()),
            ])
        })
        .collect();
    let info = object(vec![
        (
            "game",
            object_of(vec![
                ("app_name", Some(Json::Str(app_name.to_string()))),
                ("title", game_data.get("title").cloned()),
                ("owned_dlc", Some(Json::Arr(owned_dlc))),
                ("version", gog_info.get("versionName").cloned()),
                ("launch_options", Some(Json::Arr(Vec::new()))),
                ("branches", gog_info.get("available_branches").cloned()),
                ("buildId", gog_info.get("buildId").cloned()),
            ]),
        ),
        (
            "manifest",
            object_of(vec![
                (
                    "download_size",
                    Some(total_size(&gog_info, "download_size", language)),
                ),
                (
                    "disk_size",
                    Some(total_size(&gog_info, "disk_size", language)),
                ),
                ("perLangSize", gog_info.get("size").cloned()),
                ("app_name", Some(Json::Str(app_name.to_string()))),
                ("languages", gog_info.get("languages").cloned()),
                ("versionEtag", gog_info.get("versionEtag").cloned()),
                (
                    "builds",
                    gog_info.get("builds").and_then(|b| b.get("items")).cloned(),
                ),
                ("dependencies", gog_info.get("dependencies").cloned()),
            ]),
        ),
    ]);
    let stored = cache(ctx, GogCache::InstallInfo)
        .ok()
        .is_some_and(|view| view.set(&key, info.clone()).is_ok());
    if !stored {
        write_failed(ctx, "the install info");
    }
    ctx.library()
        .emit(LibraryEvent::StoreSetKeyed("installInfoStore", key));
    Ok(info)
}

/// What a failed parse of gogdl's stdout is told as: its length and nothing of the text (the text can quote a token).
fn parse_failure_text(utf16_len: usize) -> String {
    format!("stdoutLength: {utf16_len}")
}
