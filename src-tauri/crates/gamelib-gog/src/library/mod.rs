//! The `library` op slice: the library read and refresh ops (owned by 92-18 and 92-19). A name is in `ops` once it has an
//! app channel and in `cli_only_ops` until then; it moves across in the commit that gives it the channel.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! 92-18 owns the in-memory library ([`LibraryState`]), the single-flight refresh ([`refresh`]), the installed overlay
//! ([`overlay`]), the gamesdb and galaxy reads ([`gamesdb`]) and the `goggame-*.info` reader ([`info_file`]); every write ends
//! in [`LibraryInner::commit`]. 92-19 adds the library reads beside them, in files of its own: install info
//! ([`install_info`]), builds, branches and the private branch password ([`branches`]), update checks and the pinned flag
//! ([`updates`]), the small reads ([`reads`]), the offline-installer check ([`offline_installer`]) and the gogdl manifest
//! restore ([`manifest`]).

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use indexmap::{IndexMap, IndexSet};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::GogdlCommand;
use crate::command::Secret;
use crate::ctx::GogCtx;
use crate::runner::{run_gogdl, RunOptions};
use crate::stores::{cache, store, GogCache, GogStore};
use crate::{decode, decode_one, OpSlice, RouteFuture};

pub mod branches;
pub mod clear_cache;
pub mod gamesdb;
pub mod info_file;
pub mod install_info;
pub mod manifest;
pub mod offline_installer;
pub mod overlay;
pub mod reads;
pub mod refresh;
pub mod updates;

pub const SLICE: OpSlice = OpSlice {
    module: "library",
    ops: &[
        "gog_apply_mac_arch",
        "gog_branch_password_get",
        "gog_branch_password_set",
        "gog_change_pinned_status",
        "gog_check_offline_installer",
        "gog_clear_cache",
        "gog_executable",
        "gog_extra_info",
        "gog_install_info",
        "gog_launch_options",
        "gog_library_snapshot",
        "gog_linux_installer_languages",
        "gog_list_updateable",
        "gog_product_api",
        "gog_refresh",
        "gog_refresh_installed",
        "gog_version",
    ],
    cli_only_ops: &["gog_game_info", "gog_games_list", "gog_is_native"],
    runner_host_ops: &[
        "gog_check_offline_installer",
        "gog_install_info",
        "gog_list_updateable",
        "gog_refresh",
        "gog_version",
    ],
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
    /// A write to a store under a key only the call knows (an install-info key, an app name): the store's name and the key.
    StoreSetKeyed(&'static str, String),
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
/// `installed_games`) is computed whenever an entry is read or pushed ([`LibraryInner::game_overlaid`]), never stored, so
/// a read can never be older than the installed map.
#[derive(Debug, Default)]
pub struct LibraryInner {
    /// The owner revision: every write that changed the state moves it by one, in [`LibraryInner::commit`], the one place a
    /// writer ends. The snapshot carries it.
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

    /// Every library writer ends here: moves `rev` when the write changed something. The caller holds the library lock.
    pub(crate) fn commit(&mut self, changed: bool) {
        if changed {
            self.rev += 1;
        }
    }

    /// `library.set(name, entry)`: the entry is added or replaced, and a change of it (a new name, or an entry that is not what
    /// was there) sets `changed`. A replaced entry keeps its place, as a JavaScript `Map` keeps it.
    pub(crate) fn set_game(&mut self, changed: &mut bool, name: &str, entry: Json) {
        if self.library.get(name) == Some(&entry) {
            return;
        }
        self.library.insert(name.to_string(), entry);
        *changed = true;
    }
}

/// What `gog_library_snapshot` answers: the whole state at one `rev`, in [`LibraryInner`] order.
#[derive(Debug, Clone, PartialEq)]
pub struct GogSnapshot {
    pub rev: u64,
    pub games: Vec<Json>,
    pub installed: Vec<(String, Json)>,
    /// D-09: the installed games whose install folder is not on disk.
    pub missing_install_folders: Vec<String>,
}

impl GogSnapshot {
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "games": self.games.iter().map(Json::to_value).collect::<Vec<_>>(),
            "installed": self
                .installed
                .iter()
                .map(|(name, info)| json!({ "appName": name, "info": info.to_value() }))
                .collect::<Vec<_>>(),
            "missingInstallFolders": self.missing_install_folders,
        })
    }
}

/// The whole library and what rides with it, at one `rev` (`gog_library_snapshot`). An installed entry that is not a JSON
/// object is left out.
pub fn snapshot(ctx: &GogCtx) -> GogSnapshot {
    let state = ctx.library().lock();
    GogSnapshot {
        rev: state.rev,
        games: state.games_overlaid(),
        installed: state
            .installed_games
            .iter()
            .filter(|(_, info)| matches!(info, Json::Obj(_)))
            .map(|(name, info)| (name.clone(), info.clone()))
            .collect(),
        missing_install_folders: state.missing.iter().cloned().collect(),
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

/// `loadLocalLibrary`: every persisted game becomes the in-memory entry of its name (the overlay is computed on read, so the
/// entry is the persisted one), and the installed list is written back from the installed map (an entry with no app name is
/// dropped there, as the TS did). Called by a refresh pass with the pass's `changed`; the caller commits it.
pub(crate) async fn load_local(ctx: &GogCtx, host: &RunnerHost, changed: &mut bool) {
    for game in stored_games(ctx) {
        let Some(name) = app_name_of(&game).map(str::to_string) else {
            continue;
        };
        let installed = ctx.library().lock().installed_games.contains_key(&name);
        if installed && is_online(ctx) {
            // library.ts:465-467: the game may have been changed outside GameLib; the check is its own file (92-19).
            offline_installer::check_into(ctx, host, &name, changed).await;
        }
        ctx.library().lock().set_game(changed, &name, game);
    }
    let _edit = installed_edit();
    // An install or uninstall may have finished during the checks above, or be between its write and its own refresh.
    let installed: Vec<Json> = {
        let mut state = ctx.library().lock();
        overlay::refresh_installed_inner(ctx, &mut state, changed);
        state.installed_games.values().cloned().collect()
    };
    write_installed(ctx, installed);
}

/// Held from the read of `installed.json` to its write, so two games' operations never write over each other's record. Never
/// held across an await, and taken before the library's own lock.
static INSTALLED_EDIT: Mutex<()> = Mutex::new(());

pub(crate) fn installed_edit() -> MutexGuard<'static, ()> {
    INSTALLED_EDIT.lock().unwrap_or_else(|e| e.into_inner())
}

/// `installedGamesStore.set('installed', ..)`, answering whether `installed.json` holds the list. A store that refuses the
/// write is one fixed warning, never the entries, and no `StoreSet` event.
pub(crate) fn write_installed(ctx: &GogCtx, installed: Vec<Json>) -> bool {
    let written = store(ctx, GogStore::Installed)
        .ok()
        .is_some_and(|store| store.set("installed", Json::Arr(installed)).is_ok());
    if written {
        ctx.library()
            .emit(LibraryEvent::StoreSet("installedGamesStore", "installed"));
    } else {
        write_failed(ctx, "the installed games");
    }
    written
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

/// The length of `text` in UTF-16 code units, what a JavaScript `string.length` counts.
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The renderer's `nonEmptyString(max)`: at least one and at most `max` UTF-16 units.
fn is_non_empty_string(text: &str, max: usize) -> bool {
    let length = utf16_len(text);
    length >= 1 && length <= max
}

/// An app name that becomes part of a URL, a path or an argv: a plain name, or the fixed `<op>:bad-args` (the name is never
/// echoed).
fn plain_app_name(op: &str, app_name: &str) -> Result<(), String> {
    if reads::is_plain_app_name(app_name) {
        Ok(())
    } else {
        Err(format!("{op}:bad-args"))
    }
}

/// An op whose arguments end in the runner host and whose middle ones may be left out: the missing ones become `null`, so the
/// strict decode sees `[app, platform, options, host]`. Fewer than two or more than four is `bad-args`.
fn pad_host_args(args: &[Value], op: &str) -> Result<Vec<Value>, String> {
    if !(2..=4).contains(&args.len()) {
        return Err(format!("{op}:bad-args"));
    }
    let mut padded = args.to_vec();
    let Some(host) = padded.pop() else {
        return Err(format!("{op}:bad-args"));
    };
    while padded.len() < 3 {
        padded.push(Value::Null);
    }
    padded.push(host);
    Ok(padded)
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
            // `clearCache(deps, 'gog', { keepInstalled })`: the four gog caches (api info, library, install info, achievements), the
            // installed games' library entries written back when asked. Arguments `[{ keepInstalled? }]`. Answers null; a cache that
            // could not be emptied is the fixed `gog_clear_cache:failed`.
            "gog_clear_cache" => {
                let args = decode_one::<clear_cache::ClearCacheArgs>(op, args)?;
                clear_cache::clear_cache(ctx, args.keep_installed).map(|()| Value::Null)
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
            // The whole in-memory library and installed map at one `rev`. No arguments.
            "gog_library_snapshot" => {
                no_args(op, args)?;
                Ok(snapshot(ctx).to_value())
            }
            // `getInstallInfo(appName, installPlatform?, { branch?, build? }?)`: the install info of a game from `gogdl info`,
            // cached. Arguments `[appName, platform?, options?, host]` (a missing middle one is `null`). Answers the info, or
            // null when it cannot be had; a run that gave no answer for a refused server certificate is the error
            // `gog_install_info:certificate-rejected` (quick 261231-dm2). The branch password is never an argument and never
            // in the answer.
            "gog_install_info" => {
                let padded = pad_host_args(args, op)?;
                let args = &padded[..];
                let (app_name, platform, options, host) = decode::<(
                    String,
                    Option<String>,
                    Option<install_info::InstallOptions>,
                    RunnerHost,
                )>(op, args)?;
                plain_app_name(op, &app_name)?;
                match install_info::read_install_info(
                    ctx,
                    &host,
                    &app_name,
                    platform.as_deref(),
                    options.as_ref(),
                    &install_info::ui_languages(ctx),
                    &install_info::page_read_abort_id(&app_name),
                )
                .await
                {
                    Ok(info) => Ok(info.to_value()),
                    Err(install_info::NoInstallInfo::Nothing) => Ok(Value::Null),
                    Err(install_info::NoInstallInfo::CertificateRejected) => {
                        Err("gog_install_info:certificate-rejected".to_string())
                    }
                }
            }
            // `listUpdateableGames`: the games with an update, each `{ appName, target }`, the version on offer or null.
            // Arguments `[host]`.
            "gog_list_updateable" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                match updates::list_updateable(ctx, &host).await {
                    Ok(games) => serde_json::to_value(games).map_err(|error| error.to_string()),
                    Err(_) => Err(format!("{op}:builds-unavailable")),
                }
            }
            // `changeVersionPinnedStatus(appName, status)`: answers null.
            "gog_change_pinned_status" => {
                let (app_name, status) = decode::<(String, bool)>(op, args)?;
                plain_app_name(op, &app_name)?;
                updates::change_pinned_status(ctx, &app_name, status);
                Ok(Value::Null)
            }
            // `getBranchPassword`: the stored password, `""` for none. The one op that answers a password (D-21).
            "gog_branch_password_get" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                if !is_non_empty_string(&app_name, 4096) {
                    return Err(format!("{op}:bad-args"));
                }
                Ok(Value::String(branches::branch_password(ctx, &app_name)))
            }
            // `setBranchPassword(appName, password)`: the app name is a non-empty string, the password at most 1024 units
            // (the renderer's schema); anything else is the fixed `bad-args` and nothing is stored. Answers null.
            "gog_branch_password_set" => {
                let (app_name, password) = decode::<(String, String)>(op, args)?;
                if !is_non_empty_string(&app_name, 4096) || utf16_len(&password) > 1024 {
                    return Err(format!("{op}:bad-args"));
                }
                branches::set_branch_password(ctx, &app_name, &Secret::new(password));
                Ok(Value::Null)
            }
            // `GOGGame.isNative`: whether this host runs the installed game natively.
            "gog_is_native" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                plain_app_name(op, &app_name)?;
                Ok(Value::Bool(reads::is_native(ctx, &app_name)))
            }
            // `getLaunchOptions(appName)`: `[{ name, parameters }]`, empty with fewer than two.
            "gog_launch_options" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                plain_app_name(op, &app_name)?;
                Ok(Value::Array(
                    reads::launch_options(ctx, &app_name)
                        .iter()
                        .map(Json::to_value)
                        .collect(),
                ))
            }
            // `getExecutable(appName)`: the primary play task's path; the error is the text the TS threw.
            "gog_executable" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                plain_app_name(op, &app_name)?;
                reads::executable(ctx, &app_name).map(Value::String)
            }
            // `getProductApi(appName, expand)`: `{ status, data }`, or null for any failure. The token is a parameter of the
            // function, never an argument here.
            "gog_product_api" => {
                let (app_name, expand) = decode::<(String, Vec<String>)>(op, args)?;
                plain_app_name(op, &app_name)?;
                let expand: Vec<&str> = expand.iter().map(String::as_str).collect();
                Ok(reads::product_api(ctx, &app_name, &expand, None)
                    .await
                    .map_or(Value::Null, |response| response.to_json().to_value()))
            }
            // `getLinuxInstallersLanguages(appName)`: the Linux installers' languages, `["en-US"]` when GOG did not answer.
            "gog_linux_installer_languages" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                plain_app_name(op, &app_name)?;
                Ok(Value::Array(
                    reads::linux_installer_languages(ctx, &app_name)
                        .await
                        .iter()
                        .map(Json::to_value)
                        .collect(),
                ))
            }
            // `checkForOfflineInstallerChanges(appName)`: arguments `[appName, host]`; answers null.
            "gog_check_offline_installer" => {
                let (app_name, host) = decode::<(String, RunnerHost)>(op, args)?;
                plain_app_name(op, &app_name)?;
                offline_installer::check_for_offline_installer_changes(ctx, &host, &app_name).await;
                Ok(Value::Null)
            }
            // `GOGGame.getExtraInfo`: `{ about, reqs, releaseDate?, storeUrl?, changelog? }`.
            "gog_extra_info" => {
                let (app_name,) = decode::<(String,)>(op, args)?;
                plain_app_name(op, &app_name)?;
                Ok(reads::extra_info(ctx, &app_name).await.to_value())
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
