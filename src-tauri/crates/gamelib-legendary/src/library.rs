//! The in-memory Epic library: the TypeScript `LegendaryLibraryManager` of `legendary/library.ts`, the parts that
//! read legendary's files (`loadGamesInAccount`, `refreshInstalled`, `getGameInfo`, `loadFile`). The state is
//! [`crate::ctx::LibraryState`] inside the context; the file readers are in [`crate::disk`].
//!
//! The library is parsed from legendary's JSON files, not from its stdout (RESEARCH Pattern 2), so what the
//! renderer reads is exactly the `LegendaryGameInfo` of [`crate::disk::metadata::load_file`]. This module
//! writes no store: it reads the Mac arch verdicts and the cached install info through the one store owner
//! (`gamelib_store::host::StoreHost`, through the engine context), as a reader.
//!
//! Quirks copied as recorded (D-15, filed as todos; case ids of golden/library in brackets):
//! - a forced reload of a title whose file is unreadable, or is now skipped, keeps the OLD entry
//!   (`library--getgameinfo--force-reload-of-unreadable-file-keeps-old-entry`, `...of-skipped-title-keeps-old-entry`);
//! - a reload merges the install fields from the in-memory `installed_games`, so a changed `save_path` is stale
//!   until `refresh_installed` runs (`library--staleness--save-path-stale-until-refresh-installed`);
//! - a file named `.json` in the metadata folder adds the empty app name, and `dotted.app.name.json` adds
//!   `dotted.app.name` (`library--loadgamesinaccount--filenames`).

use gamelib_log::Level;
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;

use crate::ctx::{LegendaryCtx, LibraryState};
use crate::disk::{self, opt_member, Thrown};

/// `loadGamesInAccount`: the app name of every `metadata/*.json` into `allGames`.
///
/// The names are taken in byte order, which is the order Node's `readdirSync` answers (libuv sorts the entries
/// of a directory; a test pins this). Whatever order the directory returns them in, the set is filled the same.
pub fn load_games_in_account(ctx: &LegendaryCtx) {
    let dir = &ctx.paths.metadata_dir;
    if !dir.exists() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let mut state = ctx.library();
    for name in app_names_of(names) {
        state.all_games.insert(name);
    }
}

/// The app names the file names of the metadata folder give, in the order `readdirSync` lists them (byte
/// order): a name that does not end in `.json` is not one, and the name is the file name without that suffix.
pub fn app_names_of(mut file_names: Vec<String>) -> Vec<String> {
    file_names.sort();
    file_names
        .into_iter()
        .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
        .collect()
}

/// `refreshInstalled`: `installed_games` becomes `installed.json`'s entries followed by the third-party ones.
pub fn refresh_installed(ctx: &LegendaryCtx) {
    let installed = disk::installed::read_installed(ctx);
    ctx.library().installed_games = installed;
}

/// The boot sequence `init()` runs before it schedules the Mac arch sweep: the account, then the installed set.
pub fn init(ctx: &LegendaryCtx) {
    load_games_in_account(ctx);
    refresh_installed(ctx);
}

/// `recordedMacArch(deps, 'legendary', appName)`: the verdict the Mac arch store holds for this title, if any.
/// Any failure to read it is "no verdict", as in the TS.
pub fn recorded_mac_arch(ctx: &LegendaryCtx, app_name: &str) -> Option<Json> {
    let row = row_for_key("store/mac-arch")?;
    let path = ctx
        .launch
        .engine
        .paths
        .user_data
        .join(&row.dir)
        .join(format!("{}.json", row.name.as_deref()?));
    let store = ctx.launch.engine.host.open_row(row, path).ok()?;
    let verdicts = store.get("verdicts")?;
    let entry = opt_member(Some(&verdicts), &format!("legendary:{app_name}"))?;
    opt_member(Some(entry), "mac_arch").cloned()
}

/// `loadFile` into the state: the entry the metadata makes replaces (or adds) the library's. `Ok(false)` is the
/// TS's `false` (a title it skips, or a file it could not parse and logged), and leaves the library as it was.
fn load_file_into(
    ctx: &LegendaryCtx,
    state: &mut LibraryState,
    app_name: &str,
) -> Result<bool, Thrown> {
    let mac_arch = recorded_mac_arch(ctx, app_name);
    match disk::metadata::load_file(ctx, &state.installed_games, mac_arch.as_ref(), app_name)? {
        Some(entry) => {
            state.library.insert(app_name.to_string(), entry);
            Ok(true)
        }
        None => Ok(false),
    }
}

/// `getGameInfo(appName, forceReload)`: `Ok(None)` when the title is not in the account (with the warning) or
/// has no loaded entry (a skipped or unreadable file). It loads the file on a miss, or when forced.
pub fn game_info(
    ctx: &LegendaryCtx,
    app_name: &str,
    force_reload: bool,
) -> Result<Option<Json>, Thrown> {
    let mut state = ctx.library();
    if !state.all_games.contains(app_name) {
        ctx.log(
            Level::Warning,
            &format!("Requested game {app_name} was not found in library"),
        );
        return Ok(None);
    }
    // We have the game, but info wasn't loaded yet.
    if !state.library.contains_key(app_name) || force_reload {
        load_file_into(ctx, &mut state, app_name)?;
    }
    Ok(state.library.get(app_name).cloned())
}
