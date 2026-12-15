//! The installed overlay and the reads that carry it (library.ts `refreshInstalled`, `getListOfGames`, `getGameInfo`,
//! `getInstallAndGameInfo`, and `applyGogMacArch`).
//!
//! The persisted library (`gog_library.json` `games`) never stores install state: a game's `is_installed` and `install` come from
//! `installed.json`, joined by app name when the entry is read. The TS did the join in two places that could disagree (a stored
//! overlay in the in-memory `Map`, a second one in the renderer); here it is **computed, never stored**, at every read, frame and
//! push, from the installed map as it is then ([`overlay_entry`]). A read never mutates what it reads: each answer is a copy
//! (quirk (c) of 92-09, where `getInstallAndGameInfo` set the install fields on the object it was handed).
//!
//! **Install state is reconciled with `installed.json` both ways, and with the disk (D-09, delta
//! `gog-library-reconciles-install-state-and-marks-missing-folder`).** A game with an installed record reads installed with that
//! record; a persisted entry that still says `is_installed: true` with no record reads not installed; and an installed game whose
//! install folder is not on disk is marked missing (`LibraryInner::missing`, the frame key `missingInstallFolders`) with one
//! Warning when it becomes missing. The path is never rewritten and the record is never dropped: a folder renamed by hand (the
//! Bloody Hell case) is the user's to move back or to uninstall, and the mark is what the renderer shows (D-14).
//!
//! `appName` stays a string: an `installed.json` entry is keyed by its `appName` and the answer carries the entry as the file has it.

use gamelib_log::{Level, Prefix};
use gamelib_store::json::{Json, Obj};
use indexmap::{IndexMap, IndexSet};

use super::info_file::is_truthy;
use super::{app_name_of, log, stored_games, write_failed, LibraryEvent, LibraryInner};
use crate::ctx::GogCtx;
use crate::mirror::{self, order_survives, Change};
use crate::stores::{cache, store, GogCache, GogStore};

/// The entry every refresh adds for GOG's redistributables: installed by definition, with no `installed.json` record.
pub const REDIST_APP_NAME: &str = "gog-redist";

/// `{ ...entry, install: <installed info>, is_installed: true }` when the game is installed; a copy of `entry` that reads not
/// installed (`is_installed: false`, `install: { is_dlc }`) when the entry still says installed and no record backs it (D-09);
/// else a copy of `entry`. The redistributables entry is installed without a record and is left as it is.
pub fn overlay_entry(entry: &Json, installed: &IndexMap<String, Json>) -> Json {
    let mut out = entry.clone();
    let Some(name) = app_name_of(entry) else {
        return out;
    };
    let Json::Obj(fields) = &mut out else {
        return out;
    };
    match installed.get(name) {
        Some(info) => {
            fields.insert_js("install", info.clone());
            fields.insert_js("is_installed", Json::Bool(true));
        }
        None if name != REDIST_APP_NAME && entry.get("is_installed").is_some_and(is_truthy) => {
            let dlc = entry
                .get("install")
                .and_then(|install| install.get("is_dlc"))
                .is_some_and(is_truthy);
            fields.insert_js("is_installed", Json::Bool(false));
            fields.insert_js("install", object(vec![("is_dlc", Json::Bool(dlc))]));
        }
        None => {}
    }
    out
}

/// Whether the install folder of an installed record is on disk. A record with no path (or none that is text) names no folder,
/// so there is none to be missing.
fn install_folder_missing(info: &Json) -> bool {
    info.get("install_path")
        .and_then(Json::as_str)
        .filter(|path| !path.is_empty())
        .is_some_and(|path| !std::path::Path::new(path).exists())
}

/// The key an `installed.json` entry has in the installed map: its `appName` when that is a non-empty string or a number
/// (`if (!value.appName) return` skipped only the falsy ones). The entry itself is kept as the file has it.
fn installed_name(entry: &Json) -> Option<String> {
    match entry.get("appName")? {
        Json::Str(name) if !name.is_empty() => Some(name.clone()),
        Json::Num(number) if number.to_js_text() != "0" => Some(number.to_js_text()),
        _ => None,
    }
}

/// `installedGamesStore.get('installed', [])`.
fn installed_list(ctx: &GogCtx) -> Vec<Json> {
    match store(ctx, GogStore::Installed)
        .ok()
        .and_then(|installed| installed.get("installed"))
    {
        Some(Json::Arr(list)) => list,
        _ => Vec::new(),
    }
}

/// `refreshInstalled()` without the commit: rebuilds the installed map from `installed.json` and tells `change` what moved, so
/// a refresh pass makes one frame of everything it did. A game whose installed entry was added, replaced or removed also has
/// its overlay moved, so it is named in `change.games` when the library holds it.
pub(crate) fn refresh_installed_inner(ctx: &GogCtx, state: &mut LibraryInner, change: &mut Change) {
    let mut next: IndexMap<String, Json> = IndexMap::new();
    for entry in installed_list(ctx) {
        if let Some(name) = installed_name(&entry) {
            next.insert(name, entry);
        }
    }
    let old = std::mem::replace(&mut state.installed_games, next);
    for (name, info) in &state.installed_games {
        if old.get(name) != Some(info) {
            change.installed(name);
            if state.library.contains_key(name) {
                change.game(name);
            }
        }
    }
    for name in old.keys() {
        if !state.installed_games.contains_key(name) {
            change.removed_installed(name);
            if state.library.contains_key(name) {
                change.game(name);
            }
        }
    }
    let old_keys: Vec<&String> = old.keys().collect();
    let new_keys: Vec<&String> = state.installed_games.keys().collect();
    if !order_survives(&old_keys, &new_keys) {
        change.full = true;
    }
    mark_missing_folders(ctx, state, change);
}

/// D-09: the installed games whose install folder is not on disk. A game that becomes missing is one Warning, never one per
/// load; a game whose folder is back, or whose record is gone, leaves the set.
fn mark_missing_folders(ctx: &GogCtx, state: &mut LibraryInner, change: &mut Change) {
    let next: IndexSet<String> = state
        .installed_games
        .iter()
        .filter(|(_, info)| install_folder_missing(info))
        .map(|(name, _)| name.clone())
        .collect();
    for name in &next {
        if !state.missing.contains(name) {
            log(
                ctx,
                Prefix::Gog,
                Level::Warning,
                &format!("gog library: install folder missing for {name}"),
            );
        }
    }
    if next != state.missing {
        change.missing = true;
    }
    state.missing = next;
}

/// `refreshInstalled()`: loads `installed.json` into the installed map and sends the frame of what moved.
pub fn refresh_installed(ctx: &GogCtx) {
    let mut state = ctx.library().lock();
    let mut change = Change::default();
    refresh_installed_inner(ctx, &mut state, &mut change);
    mirror::commit(ctx, &mut state, change);
}

/// `getListOfGames()`: the persisted list, each installed game with the overlay. Copies; the store is never written.
pub fn games_list(ctx: &GogCtx) -> Vec<Json> {
    let state = ctx.library().lock();
    stored_games(ctx)
        .iter()
        .map(|game| overlay_entry(game, &state.installed_games))
        .collect()
}

/// `getInstallAndGameInfo(slug)`: the persisted entry of `slug` with the overlay, a copy, or `None` for an unknown game.
pub fn install_and_game_info(ctx: &GogCtx, slug: &str) -> Option<Json> {
    let state = ctx.library().lock();
    install_and_game_info_in(ctx, &state, slug)
}

fn install_and_game_info_in(ctx: &GogCtx, state: &LibraryInner, slug: &str) -> Option<Json> {
    stored_games(ctx)
        .into_iter()
        .find(|game| app_name_of(game) == Some(slug))
        .map(|game| overlay_entry(&game, &state.installed_games))
}

/// `getGameInfo(slug)`: the in-memory entry, else the persisted one, with the overlay.
pub fn game_info(ctx: &GogCtx, slug: &str) -> Option<Json> {
    let state = ctx.library().lock();
    state
        .game_overlaid(slug)
        .or_else(|| install_and_game_info_in(ctx, &state, slug))
}

/// `applyGogMacArch(appName, verdict)` (quick 261029-t39): the verdict lands on the in-memory entry and, in place by app name,
/// on the persisted `games` list (the list is never rebuilt from the map), and the overlaid game is pushed live
/// (`pushGameToLibrary`). A game neither holds is not pushed.
pub fn apply_mac_arch(ctx: &GogCtx, app_name: &str, verdict: &str) {
    let mut change = Change::default();
    let pushed = {
        let mut state = ctx.library().lock();
        if let Some(cached) = state.library.get(app_name).cloned() {
            let updated = with_mac_arch(cached, verdict);
            state.set_game(&mut change, app_name, updated);
        }

        let mut stored = stored_games(ctx);
        let at = stored
            .iter()
            .position(|game| app_name_of(game) == Some(app_name));
        if let Some(at) = at {
            let entry = with_mac_arch(stored[at].clone(), verdict);
            stored[at] = entry;
            let written = cache(ctx, GogCache::Library)
                .ok()
                .is_some_and(|view| view.set("games", Json::Arr(stored.clone())).is_ok());
            if !written {
                write_failed(ctx, "the library");
            }
            ctx.library()
                .emit(LibraryEvent::StoreSet("libraryStore", "games"));
        }

        let base = state
            .library
            .get(app_name)
            .cloned()
            .or_else(|| at.map(|at| stored[at].clone()));
        let pushed = base.map(|base| overlay_entry(&base, &state.installed_games));
        mirror::commit(ctx, &mut state, change);
        pushed
    };
    if let Some(game) = pushed {
        ctx.emitter()
            .emit("pushGameToLibrary", vec![game.to_value()]);
    }
}

/// `{ ...entry, mac_arch: verdict }`.
fn with_mac_arch(mut entry: Json, verdict: &str) -> Json {
    if let Json::Obj(fields) = &mut entry {
        fields.insert_js("mac_arch", Json::Str(verdict.to_string()));
    }
    entry
}

/// An object from `(key, value)` pairs in the order given (a TS object literal).
pub(crate) fn object(pairs: Vec<(&str, Json)>) -> Json {
    let mut fields = Obj::new();
    for (key, value) in pairs {
        fields.insert_js(key, value);
    }
    Json::Obj(fields)
}
