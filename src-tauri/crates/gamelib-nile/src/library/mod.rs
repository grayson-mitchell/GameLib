//! The `library` op slice: the Amazon library, its refresh and the installed map (92.2-17, D-13). In 92.2 every op here is
//! CLI-only (D-20): a name goes in `cli_only_ops` until 92.3 gives it a shell arm and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host), each list
//! sorted and `nile_`-prefixed, and add its `"nile_..." => {` arm to [`route`]. Nothing outside this module changes: `lib.rs`
//! already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! - [`stores`]: `nile_library`, `nile_install_info` and `nileConfigStore` over `gamelib-store`;
//! - [`load`]: nile's `library.json` and `installed.json` into library entries and the installed map.
//!
//! **State.** [`LibraryState`] is the TypeScript manager's two maps (`library`, `installedGames`) and nothing else, shared by
//! every clone of the [`NileCtx`] (one per boot). It is one `Mutex` held only for a read or a write of the maps, never across an
//! `.await` and never while a file is read.

use std::sync::{Mutex, MutexGuard};

use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use indexmap::IndexMap;
use serde_json::Value;

use crate::ctx::NileCtx;
use crate::{OpSlice, RouteFuture};

pub mod load;
pub mod stores;

/// The in-memory library state, shared by every clone of the [`NileCtx`] (one per boot).
#[derive(Debug, Default)]
pub struct LibraryState {
    inner: Mutex<LibraryInner>,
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
}

/// What one write moved, by app name: the mirror's cue (92.2-17 task 3).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Change {
    /// Library entries added or replaced.
    pub games: Vec<String>,
    /// Installed records added or replaced.
    pub installed: Vec<String>,
    /// Installed records that went.
    pub removed_installed: Vec<String>,
    /// The write moved things an incremental frame cannot say (an order, an add and a removal together): send the whole picture.
    pub full: bool,
}

fn push_unique(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|n| n == name) {
        list.push(name.to_string());
    }
}

impl Change {
    pub fn game(&mut self, name: &str) {
        push_unique(&mut self.games, name);
    }

    pub fn installed(&mut self, name: &str) {
        push_unique(&mut self.installed, name);
    }

    pub fn removed_installed(&mut self, name: &str) {
        push_unique(&mut self.removed_installed, name);
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
            && self.installed.is_empty()
            && self.removed_installed.is_empty()
            && !self.full
    }

    /// This change and `other`, as one.
    pub fn merge(&mut self, other: Change) {
        for name in &other.games {
            self.game(name);
        }
        for name in &other.installed {
            self.installed(name);
        }
        for name in &other.removed_installed {
            self.removed_installed(name);
        }
        self.full |= other.full;
    }
}

pub const SLICE: OpSlice = OpSlice {
    module: "library",
    ops: &[],
    cli_only_ops: &["nile_library_load"],
    runner_host_ops: &[],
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

/// `refreshInstalled(); loadGamesInAccount();`: the two reads every library read starts from.
pub fn reload(ctx: &NileCtx) -> Change {
    let mut change = load::refresh_installed(ctx);
    change.merge(load::load_games_in_account(ctx));
    change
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

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `refreshInstalled()` then `loadGamesInAccount()`: the library entries nile's `library.json` holds, built with
            // the installed records of `installed.json`. No arguments. Answers the library entries.
            "nile_library_load" => {
                no_args(op, args)?;
                reload(ctx);
                Ok(entries_value(ctx))
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
