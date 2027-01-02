//! The install side of `NileLibraryManager` (library.ts 244-296, 396-552), 92.2-17, D-13: the install info nile reports and
//! its cache, the install state of one game, the install path, and the pinned-version no-op.
//!
//! - [`install_info`] (`getInstallInfo`): the cached answer, else `nile install --info --json <app>` (an abort id of its own)
//!   joined with the game's entry and installed record, cached in `nile_install_info`. A game the library does not know
//!   answers the empty shape and logs the error, caching nothing.
//! - [`install_state`] (`installState`): after an install or an uninstall, the game's installed record and its in-memory entry
//!   and its entry in the stored list are brought in step ([`sync_entry_install_fields`]).
//! - [`change_install_path`] (`changeGameInstallPath`): the entry's install path and `installed.json`'s record move.
//! - [`change_version_pinned_status`] (`changeVersionPinnedStatus`): a warning and nothing else, as the TS.
//!
//! **Delta `nile-install-info-errors-are-fixed-words`.** A nile that could not run, or whose output was not the JSON the
//! parse wants, made the TS reject with whatever `JSON.parse` threw (`Unexpected end of JSON input`, a V8 text that quotes the
//! start of what it could not parse). Rust answers the fixed `nile_install_info:not-run` or `nile_install_info:bad-output`,
//! or `nile_install_info:certificate-rejected` when such a run also said it refused a server's certificate (quick
//! 261231-dm2), and logs nothing of nile's output. Differs on `install-info-error--*`: the recording throws, Rust errors
//! (both threw).

use std::sync::Arc;

use gamelib_core::helper_output::Helper;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::NullSink;
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{Json, Obj};

use super::load::{
    deep_equal, get_install_metadata, nile_install_fields, read_installed_file, record_id,
    refresh_installed, refresh_installed_inner, text, write_installed_file, InstalledFile,
    CORRUPT_INSTALLED,
};
use super::stores::{self, NileCache};
use super::{commit, log};
use crate::command::NileCommand;
use crate::ctx::NileCtx;
use crate::parse::json::parse_install_info;
use crate::runner::{run_nile, RunOptions};

/// Why [`install_info`] had no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallInfoError {
    /// nile could not be run.
    NotRun,
    /// nile's output was not a JSON object.
    BadOutput,
    /// The same, and nile said it refused a server's certificate.
    CertificateRejected,
}

impl InstallInfoError {
    /// The fixed text the op answers.
    pub fn text(self) -> &'static str {
        match self {
            InstallInfoError::NotRun => "nile_install_info:not-run",
            InstallInfoError::BadOutput => "nile_install_info:bad-output",
            InstallInfoError::CertificateRejected => "nile_install_info:certificate-rejected",
        }
    }
}

fn list() -> Json {
    Json::Arr(Vec::new())
}

fn num(value: u64) -> Json {
    Json::Num(gamelib_store::json::Num::U(value))
}

/// The answer for a game the library does not know.
fn unknown_game_info() -> Json {
    let mut game = Obj::new();
    game.insert_js("app_name", text(""));
    game.insert_js("cloud_saves_supported", Json::Bool(false));
    game.insert_js("external_activation", text(""));
    game.insert_js("id", text(""));
    game.insert_js("is_dlc", Json::Bool(false));
    game.insert_js("launch_options", list());
    game.insert_js("owned_dlc", list());
    game.insert_js("path", text(""));
    let mut versions = Obj::new();
    versions.insert_js("Windows", text(""));
    game.insert_js("platform_versions", Json::Obj(versions));
    game.insert_js("title", text(""));
    game.insert_js("version", text(""));
    let mut manifest = Obj::new();
    manifest.insert_js("disk_size", num(0));
    manifest.insert_js("download_size", num(0));
    let mut info = Obj::new();
    info.insert_js("game", Json::Obj(game));
    info.insert_js("manifest", Json::Obj(manifest));
    Json::Obj(info)
}

/// `getInstallInfo`: see the module comment. `host` is the runner host (the shell's spawn seam arguments).
pub async fn install_info(
    ctx: &NileCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<Json, InstallInfoError> {
    let cached = stores::cache(ctx, NileCache::InstallInfo)
        .ok()
        .and_then(|view| view.get_opt(app_name));
    // `if (cache)`: a stored value that is JS-falsy is no cache.
    if let Some(cached) = cached.filter(|value| !matches!(value, Json::Null | Json::Bool(false))) {
        log(ctx, Level::Debug, "Using cached install info");
        return Ok(cached);
    }

    log(ctx, Level::Info, "Getting more details");
    refresh_installed(ctx);

    let game = ctx.library().lock().library.get(app_name).cloned();
    let Some(game) = game else {
        log(
            ctx,
            Level::Error,
            &format!("Could not find game with id {app_name}"),
        );
        return Ok(unknown_game_info());
    };
    let metadata = ctx.library().lock().installed.get(app_name).cloned();
    // The result of a failed run holds none of nile's text: only the stream does.
    let heard = WatchedSink::new(Helper::Nile, Arc::new(NullSink));
    let result = run_nile(
        ctx,
        &NileCommand::InstallInfo {
            app: app_name.to_string(),
        },
        RunOptions::default(),
        host,
        heard.clone(),
    )
    .await
    .map_err(|_| InstallInfoError::NotRun)?;
    // `const { download_size } = JSON.parse(output)`: an object has it or has not; `null` cannot be destructured.
    let download_size = parse_install_info(&result.stdout).map_err(|_| {
        if heard.heard().certificate {
            InstallInfoError::CertificateRejected
        } else {
            InstallInfoError::BadOutput
        }
    })?;

    let mut game_info = Obj::new();
    game_info.insert_js("id", text(app_name));
    game_info.insert_js("path", text(""));
    game_info.insert_js("version", text(""));
    game_info.insert_js("launch_options", list());
    game_info.insert_js("owned_dlc", list());
    game_info.insert_js(
        "app_name",
        game.get("app_name").cloned().unwrap_or(Json::Null),
    );
    game_info.insert_js("cloud_saves_supported", Json::Bool(false));
    game_info.insert_js("external_activation", text(""));
    game_info.insert_js("is_dlc", Json::Bool(false));
    let mut versions = Obj::new();
    versions.insert_js(
        "Windows",
        metadata
            .as_ref()
            .and_then(|m| m.get("version"))
            .cloned()
            .unwrap_or_else(|| text("")),
    );
    game_info.insert_js("platform_versions", Json::Obj(versions));
    if let Some(title) = game.get("title") {
        game_info.insert_js("title", title.clone());
    }
    // `...metadata`: its keys land in place where the literal already has them, the rest go after.
    if let Some(Json::Obj(fields)) = &metadata {
        for (key, value) in fields.iter() {
            game_info.insert_js(key.clone(), value.clone());
        }
    }
    let mut manifest = Obj::new();
    // `download_size` is `undefined` for output that has none, and `JSON.stringify` drops such a key.
    if let Some(size) = download_size {
        manifest.insert_js("download_size", size.clone());
        manifest.insert_js("disk_size", size);
    }
    let mut info = Obj::new();
    info.insert_js("game", Json::Obj(game_info));
    info.insert_js("manifest", Json::Obj(manifest));
    let info = Json::Obj(info);
    if let Ok(view) = stores::cache(ctx, NileCache::InstallInfo) {
        let _ = view.set(app_name, info.clone());
        // An uninstall or a move can end while nile runs, and clears this cache before the line above fills it. Looked at
        // after the write, so that one ending in between is seen too.
        if ctx.library().lock().installed.get(app_name) != metadata.as_ref() {
            let _ = view.delete(app_name);
        }
    }
    Ok(info)
}

/// `syncEntryInstallFields`: see [`sync_entry_inner`]. One commit.
pub fn sync_entry_install_fields(ctx: &NileCtx, app_name: &str) {
    commit(ctx, sync_entry_inner(ctx, app_name));
}

/// [`sync_entry_install_fields`] without the commit: replaces the install fields of one game's in-memory entry and of its entry in the stored list.
/// The stored list is read, patched on a copy and written back only when the game is in it and its fields differ. The
/// in-memory map is never written to the store: it is empty or partial until the first refresh ends, and writing it would
/// shrink the stored list.
pub(crate) fn sync_entry_inner(ctx: &NileCtx, app_name: &str) -> bool {
    let mut changed = false;
    let (install, is_installed) = {
        let state = ctx.library().lock();
        nile_install_fields(state.installed.get(app_name))
    };

    {
        let mut state = ctx.library().lock();
        if let Some(Json::Obj(entry)) = state.library.get_mut(app_name) {
            let before = entry.clone();
            entry.insert_js("install", install.clone());
            entry.insert_js("is_installed", Json::Bool(is_installed));
            if *entry != before {
                changed = true;
            }
        }
    }

    let mut stored = stores::stored_library(ctx);
    let Some(index) = stored.iter().position(|game| {
        game.get("app_name")
            .and_then(Json::as_str)
            .is_some_and(|name| name == app_name)
    }) else {
        return changed;
    };
    let same = {
        let entry = &stored[index];
        entry.get("is_installed") == Some(&Json::Bool(is_installed))
            && entry
                .get("install")
                .is_some_and(|stored_install| deep_equal(stored_install, &install))
    };
    if same {
        return changed;
    }
    if let Json::Obj(entry) = &mut stored[index] {
        entry.insert_js("install", install);
        entry.insert_js("is_installed", Json::Bool(is_installed));
    }
    let _ = stores::write_library(ctx, stored);
    changed
}

/// `installState`: see the module comment. `state` is true once the game is installed, false once it is gone.
pub fn install_state(ctx: &NileCtx, app_name: &str, state: bool) {
    let mut changed = false;
    if !state {
        if ctx
            .library()
            .lock()
            .installed
            .shift_remove(app_name)
            .is_some()
        {
            changed = true;
        }
        if let Ok(view) = stores::cache(ctx, NileCache::InstallInfo) {
            let _ = view.delete(app_name);
        }
        changed |= sync_entry_inner(ctx, app_name);
        commit(ctx, changed);
        return;
    }

    let Some(metadata) = get_install_metadata(ctx, app_name) else {
        log(
            ctx,
            Level::Error,
            &format!("Could not find install metadata for {app_name}"),
        );
        return;
    };
    {
        let mut inner = ctx.library().lock();
        if inner.installed.get(app_name) != Some(&metadata) {
            changed = true;
        }
        inner.installed.insert(app_name.to_string(), metadata);
    }
    changed |= sync_entry_inner(ctx, app_name);
    commit(ctx, changed);
}

/// `changeGameInstallPath`: see the module comment.
pub fn change_install_path(ctx: &NileCtx, app_name: &str, new_app_path: &str) {
    let mut changed = false;
    {
        let mut inner = ctx.library().lock();
        match inner.library.get_mut(app_name) {
            Some(Json::Obj(entry)) => {
                let before = entry.clone();
                match entry.get_mut("install") {
                    Some(Json::Obj(install)) => {
                        install.insert_js("install_path", text(new_app_path));
                    }
                    _ => {
                        // The TS would throw reading `install.install_path` of nothing; every entry holds an `install`.
                        let mut install = Obj::new();
                        install.insert_js("install_path", text(new_app_path));
                        entry.insert_js("install", Json::Obj(install));
                    }
                }
                if *entry != before {
                    changed = true;
                }
            }
            _ => log(
                ctx,
                Level::Warning,
                &format!("library game info not found in changeGameInstallPath for {app_name}"),
            ),
        }
    }
    changed |= update_installed_path(ctx, app_name, new_app_path);
    commit(ctx, changed);
}

/// `updateInstalledPathInJSON`: `installed.json` takes the game's new path.
///
/// **Delta `nile-change-install-path-never-rewrites-an-unread-installed-json`.** The TS refreshed its installed map and then
/// wrote that whole map over `installed.json`. When the file could not be read (a parse failure, a permission error, a
/// sharing violation while nile writes it on Windows) the refresh left the map empty, so the move wrote `[]` and nile lost
/// every installed-game record; an app with no record rewrote the file from the map all the same, dropping any record with
/// no string `id` and collapsing duplicate ids. Rust writes only when the file read as a list and holds the app's record,
/// and then edits that record in the file as read (every other record kept byte for byte, in place). Differs on
/// `change-install-path-unknown-game--*`: no write, so no `Updated install path` line.
fn update_installed_path(ctx: &NileCtx, app_name: &str, new_app_path: &str) -> bool {
    // Make sure we get the latest installed info.
    let mut changed = refresh_installed_inner(ctx);
    let found = {
        let mut inner = ctx.library().lock();
        match inner.installed.get_mut(app_name) {
            Some(Json::Obj(record)) => {
                record.insert_js("path", text(new_app_path));
                changed = true;
                true
            }
            _ => {
                log(
                    ctx,
                    Level::Warning,
                    &format!(
                        "installed game info not found in changeGameInstallPath for {app_name}"
                    ),
                );
                false
            }
        }
    };
    let path = &ctx.paths.installed_json;
    if !path.exists() {
        log(
            ctx,
            Level::Error,
            &format!("Could not find installed.json in {}", path.display()),
        );
        return changed;
    }
    if !found {
        // Nothing to move: the file is left as it is (an unreadable file reaches here too, its map being empty).
        return changed;
    }
    // The file as it is now, edited in place: never a rewrite from memory, never over a file that did not read as a list.
    let InstalledFile::Records(mut records) = read_installed_file(path) else {
        log(ctx, Level::Error, CORRUPT_INSTALLED);
        return changed;
    };
    for record in &mut records {
        if record_id(record) == Some(app_name) {
            if let Json::Obj(fields) = record {
                fields.insert_js("path", text(new_app_path));
            }
        }
    }
    if !write_installed_file(ctx, records) {
        return changed;
    }
    log(
        ctx,
        Level::Info,
        &format!("Updated install path for {app_name} in {}", path.display()),
    );
    changed
}

/// `changeVersionPinnedStatus`: not implemented for nile, as the TS says (under no log prefix).
pub fn change_version_pinned_status(ctx: &NileCtx, _app_name: &str, _status: bool) {
    ctx.launch.log_sink.general(
        Prefix::General,
        Level::Warning,
        "changeVersionPinnedStatus not implemented on Nile Library Manager",
    );
}
