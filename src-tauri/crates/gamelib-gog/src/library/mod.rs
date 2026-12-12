//! The `library` op slice: the library read and refresh ops (owned by 92-18 and 92-19). In 92 every op here is CLI-only (D-20): a name goes in
//! `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! 92-18 owns the in-memory library ([`LibraryState`]), the single-flight refresh ([`refresh`]), the installed overlay
//! ([`overlay`]), the gamesdb and galaxy reads ([`gamesdb`]) and the `goggame-*.info` reader ([`info_file`]); every write goes
//! through [`crate::mirror::commit`]. 92-19 adds the library reads (install info, updates, builds, branches, extra info) beside
//! them, in files of its own.

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use indexmap::{IndexMap, IndexSet};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::GogdlCommand;
use crate::ctx::GogCtx;
use crate::mirror::{self, Change};
use crate::runner::{run_gogdl, RunOptions};
use crate::stores::{cache, store, GogCache, GogStore};
use crate::{decode, OpSlice, RouteFuture};

pub mod gamesdb;
pub mod info_file;
pub mod overlay;
pub mod refresh;

pub const SLICE: OpSlice = OpSlice {
    module: "library",
    ops: &[],
    cli_only_ops: &[
        "gog_apply_mac_arch",
        "gog_game_info",
        "gog_games_list",
        "gog_library_snapshot",
        "gog_refresh",
        "gog_refresh_installed",
        "gog_version",
    ],
    runner_host_ops: &["gog_refresh", "gog_version"],
    route,
};

/// One thing the library did, told to the observer a test registers ([`LibraryState::observe`]). It is the recorded timeline's
/// vocabulary for the steps that have no other trace in a Rust run: the api-info batch, the retry sleeps, the two stores the
/// pass writes. A shipped build has no observer, so none of this runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryEvent {
    /// A refresh flight began (not a call that joined one).
    Flight,
    /// `apiInfoCache.use_in_memory()`.
    BatchOpen,
    /// `apiInfoCache.set(<key>)` on the batch.
    BatchSet(String),
    /// `apiInfoCache.commit()`.
    BatchCommit,
    /// `apiInfoCache.discard()`.
    BatchDiscard,
    /// A retry wait of this many milliseconds.
    Sleep(u64),
    /// A write to a store: the TS store's name and the key.
    StoreSet(&'static str, &'static str),
}

type Observer = Arc<dyn Fn(&LibraryEvent) + Send + Sync>;

/// The in-memory library and installed map, shared by every clone of the [`GogCtx`] (one per boot): the `libraryState` of the TS
/// `gogRuntime`, its refresh flight and the clear count the flight watches.
#[derive(Default)]
pub struct LibraryState {
    inner: Mutex<LibraryInner>,
    /// The refresh in flight, if any.
    pub(crate) flight: Mutex<Option<refresh::Flight>>,
    /// How many refresh flights this boot has started; a flight's id.
    pub(crate) flights_started: AtomicU64,
    /// How many clears of `gog_library` or `gog_api_info` the host has applied (one listener, see [`refresh`]).
    pub(crate) clears: Arc<AtomicU64>,
    /// Whether that listener is registered on the host.
    pub(crate) listening: AtomicBool,
    observer: Mutex<Option<Observer>>,
}

impl std::fmt::Debug for LibraryState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibraryState").finish_non_exhaustive()
    }
}

impl LibraryState {
    /// The library under its lock. Never held across an await.
    pub fn lock(&self) -> MutexGuard<'_, LibraryInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registers the observer a test reads the library's steps through (the replay's timeline). Replaces an earlier one.
    #[cfg(feature = "testing")]
    pub fn observe(&self, observer: Observer) {
        *self.observer.lock().unwrap_or_else(|e| e.into_inner()) = Some(observer);
    }

    /// Tells the observer, if there is one, with no lock held (an observer may call back into the library).
    pub(crate) fn emit(&self, event: LibraryEvent) {
        let observer = self
            .observer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(observer) = observer {
            observer(&event);
        }
    }
}

/// The library as the TS `libraryState` holds it, in the order the TS `Map`s do. Entries are the store crate's ordered
/// [`Json`], so a `GogGameInfo` keeps the key order of the TS object literal and a number keeps its JS text.
///
/// `library` holds each game **without** the installed overlay: the overlay (`is_installed` and `install` from
/// `installed_games`) is computed whenever an entry is read, framed or pushed ([`LibraryInner::game_overlaid`]), never stored, so
/// a read can never be older than the installed map.
#[derive(Debug, Default)]
pub struct LibraryInner {
    /// The owner revision: every write that changed the state moves it by one, in [`mirror::commit`], the one place a writer
    /// ends. The mirror's frames and the snapshot carry it.
    pub rev: u64,
    /// `library`: the `GogGameInfo` of every game the last loads and passes saw, by app name.
    pub library: IndexMap<String, Json>,
    /// `installedGames`: the `installed.json` entries that name an app, in file order.
    pub installed_games: IndexMap<String, Json>,
    /// D-09: the installed games whose install folder is not on disk, by app name. Their entries are kept as the file has them
    /// (the path is never rewritten); the renderer's `isGameAvailable` state shows them (D-14).
    pub missing: IndexSet<String>,
}

impl LibraryInner {
    /// The game as a read answers it: the entry with the installed overlay applied. `None` when the library has no such game.
    pub fn game_overlaid(&self, name: &str) -> Option<Json> {
        self.library
            .get(name)
            .map(|entry| overlay::overlay_entry(entry, &self.installed_games))
    }

    /// Every game as a read answers it, in library order.
    pub fn games_overlaid(&self) -> Vec<Json> {
        self.library
            .values()
            .map(|entry| overlay::overlay_entry(entry, &self.installed_games))
            .collect()
    }

    /// `library.set(name, entry)`: the entry is added or replaced, and a change of it (a new name, or an entry that is not what
    /// was there) is told to `change`. A replaced entry keeps its place, as a JavaScript `Map` keeps it.
    pub(crate) fn set_game(&mut self, change: &mut Change, name: &str, entry: Json) {
        if self.library.get(name) == Some(&entry) {
            return;
        }
        self.library.insert(name.to_string(), entry);
        change.game(name);
    }
}

/// The text a log line is given for a failed write; never what was being written.
pub(crate) fn log(ctx: &GogCtx, prefix: Prefix, level: Level, message: &str) {
    ctx.launch.log_sink.general(prefix, level, message);
}

/// One fixed warning for a store that refused a write: what was being written is named, never its content.
pub(crate) fn write_failed(ctx: &GogCtx, what: &str) {
    log(
        ctx,
        Prefix::Gog,
        Level::Warning,
        &format!("GOG library: {what} could not be saved"),
    );
}

/// `libraryStore.get('games', [])`: the persisted list, in file order. A cache that is not readable, or whose `games` is not a
/// list, is an empty one.
pub(crate) fn stored_games(ctx: &GogCtx) -> Vec<Json> {
    match cache(ctx, GogCache::Library)
        .ok()
        .and_then(|view| view.get_opt("games"))
    {
        Some(Json::Arr(games)) => games,
        _ => Vec::new(),
    }
}

/// `game.app_name` of a persisted or in-memory entry, when it is a string.
pub(crate) fn app_name_of(entry: &Json) -> Option<&str> {
    entry.get("app_name").and_then(Json::as_str)
}

/// `isOnline()`: the engine's own answer.
pub(crate) fn is_online(ctx: &GogCtx) -> bool {
    ctx.launch.engine.is_online()
}

/// `checkForOfflineInstallerChanges(appName)`, called at the head of each installed game's load (library.ts:465-467) when the
/// app is online. 92-19 ports it into a file of its own and replaces this body; it changes nothing in 92-18's cases (their
/// installed games either have no folder or a current one).
async fn check_for_offline_installer_changes(_ctx: &GogCtx, _host: &RunnerHost, _app_name: &str) {}

/// `loadLocalLibrary`: every persisted game becomes the in-memory entry of its name (the overlay is computed on read, so the
/// entry is the persisted one), and the installed list is written back from the installed map (an entry with no app name is
/// dropped there, as the TS did). Called by a refresh pass with the pass's `change`; the caller commits it.
pub(crate) async fn load_local(ctx: &GogCtx, host: &RunnerHost, change: &mut Change) {
    for game in stored_games(ctx) {
        let Some(name) = app_name_of(&game).map(str::to_string) else {
            continue;
        };
        let installed = ctx.library().lock().installed_games.contains_key(&name);
        if installed && is_online(ctx) {
            check_for_offline_installer_changes(ctx, host, &name).await;
        }
        ctx.library().lock().set_game(change, &name, game);
    }
    let installed: Vec<Json> = ctx
        .library()
        .lock()
        .installed_games
        .values()
        .cloned()
        .collect();
    write_installed(ctx, installed);
}

/// `installedGamesStore.set('installed', ..)`. A store that refuses the write is one fixed warning, never the entries.
pub(crate) fn write_installed(ctx: &GogCtx, installed: Vec<Json>) {
    let written = store(ctx, GogStore::Installed)
        .ok()
        .is_some_and(|store| store.set("installed", Json::Arr(installed)).is_ok());
    if !written {
        write_failed(ctx, "the installed games");
    }
    ctx.library()
        .emit(LibraryEvent::StoreSet("installedGamesStore", "installed"));
}

/// `gog_refresh`'s one optional argument.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RefreshArgs {
    /// The global `disableLogs` setting the TS read when it wrote the `Games List` log.
    #[serde(default)]
    disable_logs: bool,
}

/// An op that takes no arguments: anything sent is the fixed `<op>:bad-args`.
fn no_args(op: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("{op}:bad-args"))
    }
}

/// What a refresh answers: the TS `defaultExecResult`, whatever the pass did.
pub(crate) fn exec_result() -> Value {
    json!({ "stderr": "", "stdout": "" })
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `GOGLibraryManager.refresh`: the single-flight library refresh (one in flight, at most three passes). Arguments
            // `[{ disableLogs? }, host]`. Answers the TS `ExecResult`, `{ stderr: "", stdout: "" }`, however the pass ended.
            "gog_refresh" => {
                let (options, host) = decode::<(RefreshArgs, RunnerHost)>(op, args)?;
                let options = refresh::RefreshOptions {
                    disable_logs: options.disable_logs,
                };
                match refresh::refresh(ctx, &host, &options).await {
                    refresh::RefreshEnd::Done => Ok(exec_result()),
                    refresh::RefreshEnd::Cancelled => Err(format!("{op}:shutdown")),
                }
            }
            // `refreshInstalled`: loads `installed.json` into the installed map. No arguments; answers null.
            "gog_refresh_installed" => {
                no_args(op, args)?;
                overlay::refresh_installed(ctx);
                Ok(Value::Null)
            }
            // `getListOfGames`: the persisted list with the installed overlay. No arguments.
            "gog_games_list" => {
                no_args(op, args)?;
                Ok(Value::Array(
                    overlay::games_list(ctx)
                        .iter()
                        .map(Json::to_value)
                        .collect(),
                ))
            }
            // `getGameInfo(slug)`: the in-memory entry, else the persisted one, with the installed overlay; null when unknown.
            "gog_game_info" => {
                let (slug,) = decode::<(String,)>(op, args)?;
                Ok(overlay::game_info(ctx, &slug).map_or(Value::Null, |game| game.to_value()))
            }
            // `applyGogMacArch(appName, verdict)`: the verdict lands on the in-memory entry and the persisted list, and the
            // overlaid game is pushed (`pushGameToLibrary`). The verdict is an argument: this crate never reads `macArchStore`.
            "gog_apply_mac_arch" => {
                let (app_name, verdict) = decode::<(String, MacArch)>(op, args)?;
                overlay::apply_mac_arch(ctx, &app_name, verdict.as_str());
                Ok(Value::Null)
            }
            // The whole in-memory library and installed map at one `rev`, as the mirror frames carry them. No arguments.
            "gog_library_snapshot" => {
                no_args(op, args)?;
                Ok(mirror::snapshot(ctx).to_value())
            }
            // `getGogdlVersion`: `gogdl --version`, under the abort id `gogdl-version`. Arguments `[host]`. Answers
            // gogdl's trimmed stdout, or `"invalid"` when the run failed or could not start (no binary, a refusal).
            // It logs nothing of its own and never the output.
            "gog_version" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let options = RunOptions {
                    abort_id: Some("gogdl-version".to_string()),
                    ..RunOptions::default()
                };
                let answer = match run_gogdl(
                    ctx,
                    &GogdlCommand::Version,
                    options,
                    &host,
                    Arc::new(gamelib_launch::runner::stream::NullSink),
                )
                .await
                {
                    Ok(result) if result.error.is_none() => result.stdout,
                    _ => "invalid".to_string(),
                };
                Ok(Value::String(answer))
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}

/// The two arch verdicts `applyGogMacArch` takes (`'32' | '64'`).
#[derive(Debug, Clone, Copy, Deserialize)]
enum MacArch {
    #[serde(rename = "32")]
    Bits32,
    #[serde(rename = "64")]
    Bits64,
}

impl MacArch {
    fn as_str(self) -> &'static str {
        match self {
            MacArch::Bits32 => "32",
            MacArch::Bits64 => "64",
        }
    }
}
