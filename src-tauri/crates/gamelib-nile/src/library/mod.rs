//! The `library` op slice: the Amazon library, its refresh and the installed map (92.2-17, D-13). In 92.2 every op here was
//! CLI-only (D-20): a name goes in `cli_only_ops` until 92.3 gives it a shell arm and moves it to `ops` (92.3-01 did, for the
//! ops the thin router calls).
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host), each list
//! sorted and `nile_`-prefixed, and add its `"nile_..." => {` arm to [`route`]. Nothing outside this module changes: `lib.rs`
//! already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! - [`stores`]: `nile_library`, `nile_install_info` and `nileConfigStore` over `gamelib-store`;
//! - [`load`]: nile's `library.json` and `installed.json` into library entries and the installed map;
//! - [`refresh`]: the single-flight library sync, `refreshInstalled` and the update list;
//! - [`install_info`]: nile's install info and its cache, the install state, the install path;
//! - [`fuel`]: a game's `fuel.json`.
//!
//! **State.** [`LibraryState`] is the TypeScript manager's two maps (`library`, `installedGames`) and nothing else, shared by
//! every clone of the [`NileCtx`] (one per boot). It is one `Mutex` held only for a read or a write of the maps, never across an
//! `.await` and never while a file is read.

use std::sync::{Mutex, MutexGuard};

use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use indexmap::IndexMap;
use serde_json::{json, Value};

use crate::ctx::NileCtx;
use crate::{decode, OpSlice, RouteFuture};
use gamelib_launch::runner::call_runner::RunnerHost;

pub mod census;
pub mod fuel;
pub mod install_info;
pub mod load;
pub mod refresh;
pub mod stores;

/// The in-memory library state, shared by every clone of the [`NileCtx`] (one per boot).
#[derive(Debug, Default)]
pub struct LibraryState {
    inner: Mutex<LibraryInner>,
    /// The refresh in flight, if any (`refresh` is single flight, T-92.2-39).
    pub(crate) refresh_flight: Mutex<Option<refresh::RefreshFlight>>,
}

impl LibraryState {
    /// The two maps. Hold the guard only for the read or write, never across an `.await`.
    pub fn lock(&self) -> MutexGuard<'_, LibraryInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// `NileLibraryManager.library` and `installedGames`: both keep insertion order, as a JS `Map` does.
#[derive(Debug, Default, Clone)]
pub struct LibraryInner {
    /// The library entries by app name (`NileGameInfo`).
    pub library: IndexMap<String, Json>,
    /// The installed records by app name (`NileInstallMetadataInfo`, a record of `installed.json`).
    pub installed: IndexMap<String, Json>,
    /// The owner revision: every write that changed the state moves it by one, in [`commit`]. The snapshot carries it.
    pub rev: u64,
}

/// Every library writer ends here, with no library lock held: moves `rev` when the write changed something.
pub(crate) fn commit(ctx: &NileCtx, changed: bool) {
    if changed {
        ctx.library().lock().rev += 1;
    }
}

/// What `nile_library_snapshot` answers: the whole state at one `rev`, in [`LibraryInner`] order.
#[derive(Debug, Clone, PartialEq)]
pub struct NileSnapshot {
    pub rev: u64,
    pub entries: Vec<Json>,
    pub installed: Vec<(String, Json)>,
}

impl NileSnapshot {
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "entries": self.entries.iter().map(Json::to_value).collect::<Vec<_>>(),
            "installed": self
                .installed
                .iter()
                .map(|(name, info)| json!({ "appName": name, "info": info.to_value() }))
                .collect::<Vec<_>>(),
        })
    }
}

/// The whole library and what rides with it, at one `rev` (`nile_library_snapshot`). An installed record that is not a
/// JSON object is left out.
pub fn snapshot(ctx: &NileCtx) -> NileSnapshot {
    let state = ctx.library().lock();
    NileSnapshot {
        rev: state.rev,
        entries: state.library.values().cloned().collect(),
        installed: state
            .installed
            .iter()
            .filter(|(_, info)| matches!(info, Json::Obj(_)))
            .map(|(name, info)| (name.clone(), info.clone()))
            .collect(),
    }
}

pub const SLICE: OpSlice = OpSlice {
    module: "library",
    ops: &[
        "nile_change_install_path",
        "nile_change_version_pinned_status",
        "nile_install_info",
        "nile_install_state",
        "nile_library_snapshot",
        "nile_list_updates",
        "nile_refresh",
        "nile_refresh_installed",
    ],
    // CLI-only by design (92.3-01): `nile_game_info`, `nile_library_list` and `nile_install_metadata` have no channel; `nile_library_load` is the shell's boot step; `nile_fuel_json` and
    // `nile_remove_from_installed_config` are steps inside other ops.
    cli_only_ops: &[
        "nile_fuel_json",
        "nile_game_info",
        "nile_install_metadata",
        "nile_library_list",
        "nile_library_load",
        "nile_remove_from_installed_config",
    ],
    runner_host_ops: &["nile_install_info", "nile_list_updates", "nile_refresh"],
    route,
};

/// A line under the Amazon prefix.
pub(crate) fn log(ctx: &NileCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Nile, level, message);
}

/// The entries of the library map, in order (`Array.from(library.values())`).
pub fn entries(ctx: &NileCtx) -> Vec<Json> {
    ctx.library().lock().library.values().cloned().collect()
}

/// The installed records of the installed map, in order.
pub fn installed_records(ctx: &NileCtx) -> Vec<Json> {
    ctx.library().lock().installed.values().cloned().collect()
}

/// `refreshInstalled(); loadGamesInAccount();`: the two reads every library read starts from. One commit.
pub fn reload(ctx: &NileCtx) {
    let mut changed = load::refresh_installed_inner(ctx);
    changed |= load::load_games_inner(ctx);
    commit(ctx, changed);
}

/// An op that takes no arguments: anything sent is the fixed `<op>:bad-args`.
pub(crate) fn no_args(op: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("{op}:bad-args"))
    }
}

/// The library entries as an answer.
fn entries_value(ctx: &NileCtx) -> Value {
    Value::Array(entries(ctx).iter().map(Json::to_value).collect())
}

/// An optional entry as an answer (`undefined` is `null`).
fn some_value(value: Option<Json>) -> Value {
    value.map_or(Value::Null, |value| value.to_value())
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `changeGameInstallPath`: the game's install path moves in memory and in `installed.json`. Arguments
            // `[appName, newAppPath]`. Answers `null`.
            "nile_change_install_path" => {
                let (app_name, new_path) = decode::<(String, String)>(op, args)?;
                install_info::change_install_path(ctx, &app_name, &new_path);
                Ok(Value::Null)
            }
            // `changeVersionPinnedStatus`: a warning, nothing else. Arguments `[appName, status]`. Answers `null`.
            "nile_change_version_pinned_status" => {
                let (app_name, status) = decode::<(String, bool)>(op, args)?;
                install_info::change_version_pinned_status(ctx, &app_name, status);
                Ok(Value::Null)
            }
            // `fetchFuelJSON`: the game's `fuel.json`, read as JSON5. Arguments `[appName, installedPath | null]`.
            // Answers the parsed file, or `null`.
            "nile_fuel_json" => {
                let (app_name, installed_path) = decode::<(String, Option<String>)>(op, args)?;
                Ok(
                    fuel::fetch_fuel_json(ctx, &app_name, installed_path.as_deref())
                        .unwrap_or(Value::Null),
                )
            }
            // `getGameInfo`: one library entry. Arguments `[appName, forceReload]`. Answers the entry or `null`.
            "nile_game_info" => {
                let (app_name, force) = decode::<(String, bool)>(op, args)?;
                Ok(some_value(load::get_game_info(ctx, &app_name, force)))
            }
            // `getInstallInfo`: nile's install info for one game, cached. Arguments `[appName, host]`. A failure is the
            // fixed `nile_install_info:not-run`, `nile_install_info:bad-output` or
            // `nile_install_info:certificate-rejected`.
            "nile_install_info" => {
                let (app_name, host) = decode::<(String, RunnerHost)>(op, args)?;
                match install_info::install_info(ctx, &host, &app_name).await {
                    Ok(info) => Ok(info.to_value()),
                    Err(error) => Err(error.text().to_string()),
                }
            }
            // `getInstallMetadata`: the game's record in `installed.json`, or `null`. Arguments `[appName]`.
            "nile_install_metadata" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                Ok(some_value(load::get_install_metadata(ctx, &app_name)))
            }
            // `installState`: the game became installed (true) or is gone (false). Arguments `[appName, state]`.
            // Answers `null`.
            "nile_install_state" => {
                let (app_name, state) = decode::<(String, bool)>(op, args)?;
                install_info::install_state(ctx, &app_name, state);
                Ok(Value::Null)
            }
            // `getListOfGames`: the stored list of library entries. No arguments.
            "nile_library_list" => {
                no_args(op, args)?;
                Ok(Value::Array(
                    stores::stored_library(ctx)
                        .iter()
                        .map(Json::to_value)
                        .collect(),
                ))
            }
            // `refreshInstalled()` then `loadGamesInAccount()`: the library entries nile's `library.json` holds, built with
            // the installed records of `installed.json`. No arguments. Answers the library entries.
            "nile_library_load" => {
                no_args(op, args)?;
                reload(ctx);
                Ok(entries_value(ctx))
            }
            // The snapshot: the in-memory library and the installed records at one `rev`. No arguments. Answers
            // `{ rev, entries, installed: [{ appName, info }] }`.
            "nile_library_snapshot" => {
                no_args(op, args)?;
                Ok(snapshot(ctx).to_value())
            }
            // `listUpdateableGames`: the app names nile reports updateable. Arguments `[host]`. A failure is the fixed
            // `nile_list_updates:not-run` or `nile_list_updates:bad-output`.
            "nile_list_updates" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                match refresh::list_updateable_games(ctx, &host).await {
                    Ok(names) => Ok(Value::from(names)),
                    Err(error) => Err(error.text().to_string()),
                }
            }
            // `refresh`: the single-flight library sync and reload. Arguments `[host]`. Answers the empty run result.
            "nile_refresh" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                Ok(refresh::refresh(ctx, &host).await)
            }
            // `refreshInstalled`: the installed map is read from `installed.json` again. No arguments. Answers `null`.
            "nile_refresh_installed" => {
                no_args(op, args)?;
                load::refresh_installed(ctx);
                Ok(Value::Null)
            }
            // `removeFromInstalledConfig`: the game's record leaves `installed.json`. Arguments `[appName]`. Answers `null`.
            "nile_remove_from_installed_config" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                load::remove_from_installed_config(ctx, &app_name);
                Ok(Value::Null)
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
