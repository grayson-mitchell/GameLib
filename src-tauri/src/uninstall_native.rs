//! The production Rust uninstall (98.2-10, ROADMAP 98.2 SC2): `gamelib_app::uninstall` over the shell's ports.
//!
//! One body, [`uninstall_with`], runs the whole uninstall for every runner: the claim of the game in the shell's in-flight
//! set (shared with the move; a game already taken answers `BUSY`), the settings barrier, then one plain thread holding
//! the claim and a `Shutdown` registrant until the body returns, which pushes the statuses, the notices and the
//! notification itself. Every input a destructive step reads comes in through [`UninstallEnv`] (the app folder, the user
//! home, the GamesConfig folder, the census, the settings context), and every call into the rest of the shell goes
//! through [`UninstallShell`], so a test runs the whole thing over a temporary directory. [`uninstall_in_process`] builds
//! the env from the running app.
//!
//! What the guard is asked is composed here the way the TypeScript composed it:
//!
//! - a runner op that deletes an install folder gets the census `safety_dispatch::inject_census_over` builds, before
//!   the crate reads it (an in-process call skips that unless the caller runs it);
//! - the prefix pre-check, the guarded prefix removal and the per-game bottle removal carry the census of every OTHER game
//!   (`census_for(runner, appName)`) and the game's own key (`selfKey`); an unreadable census is sent as `null`, which the
//!   guard refuses;
//! - every tree removal goes through `safety_dispatch`, which runs the `gamelib-safety` guard and
//!   evicts what it deleted, except what interrupted moves of the game left behind: `gamelib_launch::move_leftover`
//!   deletes that under the same guard. This file deletes nothing itself.
//!
//! What interrupted moves left, and the save folders that may lie in it, is read before the store op, which takes away
//! what says where they were. After a finished uninstall those folders go, around the saves a GOG uninstall keeps and
//! Epic's configured save path, and their records are forgotten (quick 261230-l01).
//!
//! An uninstall handed to Steam leaves the game's settings, logs and fix file in place and is kept in [`HandedToSteam`], in
//! memory only. The uninstall poll's end takes it ([`steam_uninstall_ended`]): the files go when the poll saw the game
//! gone, and stay after a cancel, a timeout or a quit.
//!
//! No log line names a path or a title.

use super::*;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use gamelib_app::game::HostOs;
use gamelib_app::uninstall::steam::{
    BridgeRequest, PollSource, SteamRouteRequest, UninstallFailedNotice,
};
use gamelib_app::uninstall::{
    Blocked, BottleRequest, KnownInstall, Refusal, Removal, Runner, RunnerCall, SafetyRequest,
    ShownBottle, StatusUpdate, UninstallPorts, UninstallRequest,
};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{game_settings, global_settings_merged, SettingsFacts};
use gamelib_engine::ctx::EngineCtx;
use gamelib_gog::game::keep_saves::{
    locations_in_copy, plan_kept_saves, uninstall_save_locations, KeptSavesPlan,
};
use gamelib_gog::saves::SaveLocation;
use gamelib_launch::move_leftover::{
    leftover_state, remove_leftover, LeftoverGuard, LeftoverRemoval, LeftoverState,
};
use gamelib_launch::move_record::{forget_moves, unfinished_moves, HeldMove};
use gamelib_safety::census::known_install_key;
use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Item, Known, Outcome, RemoveReply, Reply};
use gamelib_shortcuts::game::{ShortcutGame, ShortcutSettings};
use gamelib_steambridge::maintenance::uninstall::ShownBottle as BridgeShownBottle;
use gamelib_steaminstall::bridge_contents::BottleContents;
use serde_json::{json, Map, Value};

use crate::game_in_flight::GamesInFlight;
use crate::game_native::{parse_get_game_info, ProdReads, RunnerReads};
use crate::move_native::{install_path_of, leftover_line, writes_move_records};
use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::safety_dispatch::{
    census_all, census_over, inject_census_over, titles_over, CensusStores,
};
use crate::safety_native::protected_roots_from;
use crate::settings_native::settings_barrier;
use crate::shortcuts_native::{shortcut_inputs, CrateOp, ReadFuture, ShortcutOp, ShortcutReads};

/// The registrant one uninstall holds from before its thread starts until the body returns.
pub(crate) const REGISTRANT: &str = "app-uninstall";

/// What an uninstall answers when the engine context is not installed yet.
const NOT_READY: &str = "uninstall:not-ready";

/// What an uninstall answers for an app name that is empty or not a plain name: it goes into file names, so nothing runs.
const BAD_APP_NAME: &str = "uninstall:bad-app-name";

/// What an uninstall answers once exit has begun: nothing destructive starts then.
const SHUTTING_DOWN: &str = "uninstall:shutting-down";

/// What an uninstall answers while another move or uninstall of the same game runs. Nothing destructive starts, and the
/// text names no path and no title.
const BUSY: &str = "uninstall:busy";

/// The uninstalls Steam was asked to do and the poll still follows, by app id. A later hand-over of the same game
/// replaces the earlier one, and with it the choice about the settings.
#[derive(Clone, Default)]
pub(crate) struct HandedToSteam(Arc<Mutex<HashMap<String, UninstallRequest>>>);

impl HandedToSteam {
    /// The running app's one. Tests never use it.
    fn global() -> HandedToSteam {
        static GLOBAL: OnceLock<HandedToSteam> = OnceLock::new();
        GLOBAL.get_or_init(HandedToSteam::default).clone()
    }

    fn keep(&self, request: &UninstallRequest) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(request.app_name.clone(), request.clone());
    }

    fn take(&self, app_id: &str) -> Option<UninstallRequest> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(app_id)
    }
}

// ---------------------------------------------------------------------------------------------
// The env
// ---------------------------------------------------------------------------------------------

/// The five stores' contexts the removal census reads.
pub(crate) trait CensusProvider: Send + Sync {
    /// Runs `f` once over the stores.
    fn with_stores(&self, f: &mut dyn FnMut(&CensusStores<'_>));
}

/// The process's installed store contexts.
pub(crate) struct InstalledStores;

impl CensusProvider for InstalledStores {
    fn with_stores(&self, f: &mut dyn FnMut(&CensusStores<'_>)) {
        crate::safety_dispatch::with_installed_stores(|stores| f(stores));
    }
}

/// What an uninstall calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls and reaches
/// nothing outside its temporary directory.
pub(crate) trait UninstallShell: Send + Sync {
    /// The runner's library entry for the game, `None` for one it lacks.
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value>;
    /// The store's `<runner>_uninstall` op.
    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
    /// `safety_check_removal`.
    fn check_removal(&self, args: &[Value]) -> Result<Value, String>;
    /// `safety_remove_tree`, with its pause and eviction.
    fn remove_tree(&self, args: &[Value]) -> Result<Value, String>;
    /// `engine_bottle_remove_per_game`.
    fn remove_game_bottle(&self, args: &[Value]) -> Result<Value, String>;
    /// The Steam poll roots, `None` when the asked root cannot be resolved.
    fn poll_roots(&self, app_id: &str, source: PollSource) -> Option<Value>;
    /// Whether the bridge copy decides this game's installed state.
    fn bridge_authoritative(&self, app_id: &str) -> bool;
    /// `steamlaunch_uninstall`.
    fn route_steam(&self, args: &[Value]) -> Result<Value, String>;
    /// `steambridge_uninstall`.
    fn remove_bridge_bottle(&self, args: &[Value]) -> Result<Value, String>;
    /// The bottle names no removal may touch.
    fn protected_bottle_names(&self) -> Vec<String>;
    /// `shortcuts_remove` or `shortcuts_steam_remove`.
    fn shortcut_op(&self, op: CrateOp, request: Value) -> Result<(), String>;
    /// Whether the uninstall poll of `app_id` runs.
    fn uninstall_poll_active(&self, app_id: &str) -> bool;
    /// Whether the renderer shows the Steam game `app_id` as playing.
    fn is_shown_playing(&self, app_id: &str) -> bool;
    /// The next Steam notice sequence number.
    fn next_notice_seq(&self) -> u64;
    /// Shows an OS notification.
    fn notify(&self, title: &str, body: &str);
}

/// Everything an uninstall reads before it deletes anything, and the sinks it answers through.
pub(crate) struct UninstallEnv {
    /// The app folder: `config.json`, `GamesConfig/` and `fixes/` live under it, and it is a protected root.
    pub(crate) app_folder: PathBuf,
    /// The user's home, a protected root with its Desktop, Documents, Downloads and Applications.
    pub(crate) user_home: PathBuf,
    /// The folder of the per-game settings and logs, the trust root of their removal.
    pub(crate) games_config_dir: PathBuf,
    /// The removal census.
    pub(crate) census: Arc<dyn CensusProvider>,
    /// The settings context: the global and per-game settings, and the notice catalogue.
    pub(crate) engine: Arc<EngineCtx>,
    /// The process facts the global settings are merged with.
    pub(crate) facts: SettingsFacts,
    /// The renderer push.
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// Every other call into the shell.
    pub(crate) shell: Arc<dyn UninstallShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
    /// The games with a move or uninstall running: `GamesInFlight::global()` in the app, shared with the move.
    pub(crate) in_flight: GamesInFlight,
    /// The uninstalls Steam does: `HandedToSteam::global()` in the app.
    pub(crate) handed_to_steam: HandedToSteam,
}

impl UninstallEnv {
    /// The env over the running app.
    fn production(engine: Arc<EngineCtx>, native: Option<Arc<NativeCtx>>) -> UninstallEnv {
        UninstallEnv {
            app_folder: engine.paths.app_folder.clone(),
            user_home: engine.paths.user_home.clone(),
            games_config_dir: engine.paths.app_folder.join("GamesConfig"),
            census: Arc::new(InstalledStores),
            facts: crate::settings_native::boot_facts(),
            emitter: Arc::clone(&engine.emitter),
            shell: Arc::new(ProdShell {
                engine: Arc::clone(&engine),
                host: native.as_ref().map(|native| Arc::clone(&native.host)),
            }),
            engine,
            native,
            shutdown: gamelib_core::shutdown::global().clone(),
            in_flight: GamesInFlight::global(),
            handed_to_steam: HandedToSteam::global(),
        }
    }

    fn with_stores<R>(&self, f: impl FnOnce(&CensusStores<'_>) -> R) -> Option<R> {
        let mut f = Some(f);
        let mut out = None;
        self.census.with_stores(&mut |stores| {
            if let Some(f) = f.take() {
                out = Some(f(stores));
            }
        });
        out
    }

    /// Every other installed game, `<runner>:<appName>` left out; `None` when a store could not be read.
    fn census_for(&self, runner: &str, app_name: &str) -> Option<Vec<Known>> {
        self.with_stores(|stores| census_over(stores, runner, app_name))
            .flatten()
    }

    fn global_settings(&self) -> Map<String, Value> {
        global_settings_merged(&self.engine, &self.facts)
    }

    fn fixes_dir(&self) -> PathBuf {
        self.app_folder.join("fixes")
    }
}

// ---------------------------------------------------------------------------------------------
// The notices
// ---------------------------------------------------------------------------------------------

/// The log line for a refused or failed removal: the op, the outcome and the check, nothing identifying.
pub(crate) fn removal_refused_line(notice: &Refusal) -> String {
    format!(
        "[safety] {} {}: {}",
        notice.kind, notice.outcome, notice.reason
    )
}

/// Writes the refusal's log line and pushes `removalRefusedNotice` (`pushRemovalRefusal`).
pub(crate) fn push_removal_refused(emitter: &dyn FrontendEmitter, notice: &Refusal) {
    shell_log(&removal_refused_line(notice));
    emitter.emit("removalRefusedNotice", vec![json!(notice)]);
}

/// Pushes `steamRequestNotice`.
pub(crate) fn push_steam_request_notice(
    emitter: &dyn FrontendEmitter,
    notice: &UninstallFailedNotice,
) {
    emitter.emit("steamRequestNotice", vec![json!(notice)]);
}

// ---------------------------------------------------------------------------------------------
// What interrupted moves left behind
// ---------------------------------------------------------------------------------------------

/// Whether save folders are compared without regard to case, as the GOG uninstall compares them.
const FOLDS_CASE: bool = !cfg!(target_os = "linux");

/// One folder an interrupted move of the game left, as read before the store uninstalled anything.
struct Leftover {
    held: HeldMove,
    /// The game's save folders: as they stand, and where they would lie in this folder.
    saves: Vec<SaveLocation>,
    /// The game's save path is the folder it was installed in (Epic, D-06): nothing of this folder is deleted.
    all_saves: bool,
    /// The library entry named no install folder, so this one cannot be shown to be apart from it.
    no_install_path: bool,
}

/// The save folders an uninstall of the game leaves on disk: GOG's as its own uninstall reads them, and Epic's
/// configured save path. GameLib knows none for Amazon.
fn save_folders(
    env: &UninstallEnv,
    request: &UninstallRequest,
    entry: &Value,
    install: &str,
) -> Vec<SaveLocation> {
    let settings = || Value::Object(game_settings(&env.engine, &env.facts, &request.app_name));
    match request.runner {
        Runner::Gog => {
            uninstall_save_locations(&settings(), entry.get("gog_save_location"), install)
        }
        Runner::Legendary => settings()
            .get("savesPath")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
            .map(|path| SaveLocation {
                name: "savesPath".to_string(),
                location: path.to_string(),
            })
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether the leftover is, holds or lies in the install folder, by the test the Install tab's line uses.
fn overlaps(held: &HeldMove, install: &str) -> bool {
    leftover_state(held, None) == LeftoverState::There
        && leftover_state(held, Some(install)) == LeftoverState::Hidden
}

/// The leftovers to delete once the store has uninstalled the game, read while the game is still installed: its uninstall
/// takes away what says where the game and its saves were. A folder that overlaps the install folder is the store's to
/// deal with, so it is not carried.
fn leftovers_of(env: &UninstallEnv, request: &UninstallRequest) -> Vec<Leftover> {
    if !writes_move_records(request.runner) {
        return Vec::new();
    }
    let mut held = unfinished_moves(&env.app_folder);
    held.retain(|held| held.runner == request.runner.as_str() && held.app_name == request.app_name);
    if held.is_empty() {
        return Vec::new();
    }
    // The inner of two leftovers first: a folder that holds another one is not deleted.
    held.sort_by(|a, b| b.to.cmp(&a.to));
    let entry = env
        .shell
        .library_entry(request.runner.as_str(), &request.app_name)
        .unwrap_or(Value::Null);
    let Some(install) = install_path_of(&entry).filter(|path| !path.is_empty()) else {
        return held
            .into_iter()
            .map(|held| Leftover {
                held,
                saves: Vec::new(),
                all_saves: false,
                no_install_path: true,
            })
            .collect();
    };
    let saves = save_folders(env, request, &entry, &install);
    held.into_iter()
        .filter(|held| !overlaps(held, &install))
        .map(|held| {
            let in_copy_of = |folder: &str| locations_in_copy(folder, &held.to, &saves, FOLDS_CASE);
            let mut all = in_copy_of(&install);
            // The game may have been moved since the save path was set.
            if held.from != install {
                all.extend(in_copy_of(&held.from));
            }
            let all_saves = request.runner == Runner::Legendary
                && all.iter().any(|save| save.location == held.to);
            all.extend(saves.iter().cloned());
            Leftover {
                held,
                saves: all,
                all_saves,
                no_install_path: false,
            }
        })
        .collect()
}

/// Whether a save folder is there or not cannot be told: something on the way to it refuses to be read.
fn unreadable_save(save: &SaveLocation) -> bool {
    let path = Path::new(&save.location);
    path.has_root()
        && std::fs::metadata(path)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied)
}

/// The answer for a folder that stayed, with its log line.
fn stayed(removal: fn(Blocked) -> Removal, outcome: &str, reason: &str) -> Removal {
    shell_log(&leftover_line(outcome, reason));
    removal(Blocked {
        reason: Some(reason.to_string()),
        other_key: None,
    })
}

// ---------------------------------------------------------------------------------------------
// The ports
// ---------------------------------------------------------------------------------------------

/// The game's library entry and the settings as they stood at one moment, as the shortcut inputs read them.
struct SnapshotReads {
    entry: Option<Value>,
    settings: Map<String, Value>,
}

impl ShortcutReads for SnapshotReads {
    fn host_os(&self) -> HostOs {
        HostOs::current()
    }

    fn library_entry(
        &self,
        _runner: &'static str,
        _app_name: &str,
    ) -> ReadFuture<Result<Option<Value>, String>> {
        let entry = self.entry.clone();
        Box::pin(async move { Ok(entry) })
    }

    fn global_settings(&self) -> ReadFuture<Result<Map<String, Value>, String>> {
        let settings = self.settings.clone();
        Box::pin(async move { Ok(settings) })
    }

    fn file_exists(&self, path: &Path) -> bool {
        path.exists()
    }

    // The three below are lookups and ops of an add; a removal's inputs ask for none of them.
    fn gog_executable(&self, _app_name: &str) -> ReadFuture<Result<Value, String>> {
        Box::pin(async { Err(NOT_READY.to_string()) })
    }

    fn gog_product_api(&self, _app_name: &str) -> ReadFuture<Result<Value, String>> {
        Box::pin(async { Err(NOT_READY.to_string()) })
    }

    fn call(&self, _op: CrateOp, _request: Value) -> ReadFuture<Result<Value, String>> {
        Box::pin(async { Err(NOT_READY.to_string()) })
    }

    fn log(&self, line: &'static str) {
        shell_log(line);
    }
}

/// `UninstallPorts` for one game over one env.
struct ProdPorts<'a> {
    env: &'a UninstallEnv,
    request: &'a UninstallRequest,
    /// What [`leftovers_of`] read before the store op.
    leftovers: Vec<Leftover>,
}

impl ProdPorts<'_> {
    fn runner(&self) -> &'static str {
        self.request.runner.as_str()
    }

    fn app_name(&self) -> &str {
        &self.request.app_name
    }

    fn entry_title(&self) -> Option<String> {
        self.env
            .shell
            .library_entry(self.runner(), self.app_name())?
            .get("title")?
            .as_str()
            .filter(|title| !title.is_empty())
            .map(str::to_string)
    }

    /// Deletes one leftover, around the saves in it; `None` when there was nothing left to delete. The game is gone, so
    /// nothing is put back.
    fn delete_leftover(&self, leftover: &Leftover) -> Option<Removal> {
        if leftover.no_install_path {
            return Some(stayed(Removal::Refused, "refused", "no-install-path"));
        }
        let there = leftover_state(&leftover.held, None) == LeftoverState::There;
        if there && (leftover.all_saves || leftover.saves.iter().any(unreadable_save)) {
            return Some(stayed(Removal::Refused, "refused", "canonicalize-failed"));
        }
        let (entries, kept) = match plan_kept_saves(&leftover.held.to, &leftover.saves, FOLDS_CASE)
        {
            KeptSavesPlan::Unreadable => {
                return Some(stayed(Removal::Refused, "refused", "canonicalize-failed"));
            }
            KeptSavesPlan::WholeTree { root_save } => {
                if root_save {
                    shell_log(
                        "[safety] move-leftover: a save location is the folder itself and cannot be kept apart from the game files",
                    );
                }
                (None, 0)
            }
            KeptSavesPlan::Around { kept, remove, .. } => (Some(remove), kept.len()),
        };
        let guard = LeftoverGuard {
            install_path: None,
            known_installs: self.env.with_stores(census_all).flatten(),
            protected_roots: self.protected_roots(),
            entries,
        };
        // Nothing is put back, so there is no long step to stop part way: a started uninstall runs to its end, as its
        // prefix removal does.
        match remove_leftover(&self.env.app_folder, &leftover.held, &guard, &|| false) {
            LeftoverRemoval::Removed => {
                if kept > 0 {
                    shell_log(&format!(
                        "[safety] move-leftover: kept {kept} save folder(s)"
                    ));
                }
                Some(Removal::Removed)
            }
            LeftoverRemoval::Gone => None,
            LeftoverRemoval::Refused(reason) => Some(stayed(Removal::Refused, "refused", &reason)),
            LeftoverRemoval::Failed(reason) => Some(stayed(Removal::Failed, "failed", &reason)),
        }
    }
}

/// The folder `path` names on disk, through links; the path itself when it is not there.
fn resolved(path: &str) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path))
}

/// What a guard request that never answered, or answered something unreadable, reads as.
fn unanswered() -> Blocked {
    Blocked {
        reason: Some("rust-invoke-failed".to_string()),
        other_key: None,
    }
}

/// The first item of a guard reply that is not `yes`.
fn blocked(items: &[Item]) -> Blocked {
    let item = items.iter().find(|item| item.verdict != Tri::Yes);
    Blocked {
        reason: item.and_then(|item| {
            serde_json::to_value(item.reason)
                .ok()
                .and_then(|word| word.as_str().map(str::to_string))
        }),
        other_key: item.and_then(|item| item.other_key.clone()),
    }
}

impl UninstallPorts for ProdPorts<'_> {
    /// The shortcut inputs of the game as the library held it; `None` when they could not be built.
    type Game = Option<(ShortcutGame, ShortcutSettings)>;

    fn title(&self) -> String {
        self.entry_title()
            .unwrap_or_else(|| self.app_name().to_string())
    }

    fn game(&self) -> Self::Game {
        let reads = SnapshotReads {
            entry: self.env.shell.library_entry(self.runner(), self.app_name()),
            settings: self.env.global_settings(),
        };
        tauri::async_runtime::block_on(shortcut_inputs(
            &reads,
            self.runner(),
            self.app_name(),
            ShortcutOp::Remove,
        ))
        .ok()
    }

    fn stored_settings(&self) -> Option<Value> {
        Some(Value::Object(game_settings(
            &self.env.engine,
            &self.env.facts,
            self.app_name(),
        )))
    }

    fn default_wine_prefix(&self) -> Option<String> {
        self.env
            .global_settings()
            .get("winePrefix")
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    fn known_installs(&self, excluding: Option<&str>) -> Option<Vec<KnownInstall>> {
        let known = match excluding.and_then(|key| key.split_once(':')) {
            Some((runner, app_name)) => self.env.census_for(runner, app_name),
            None => self.env.with_stores(census_all).flatten(),
        }?;
        Some(
            known
                .into_iter()
                .map(|install| KnownInstall {
                    key: install.key,
                    path: install.path,
                })
                .collect(),
        )
    }

    fn prefix_user(&self, prefix: &str, excluding: &str) -> Option<String> {
        // A census that cannot be read refuses in the guard's own check.
        let installs = self.known_installs(Some(excluding))?;
        let target = resolved(prefix);
        installs.into_iter().map(|install| install.key).find(|key| {
            let Some((_, app_name)) = key.split_once(':') else {
                return false;
            };
            let settings = game_settings(&self.env.engine, &self.env.facts, app_name);
            let other = settings.get("winePrefix").and_then(Value::as_str);
            other
                .filter(|other| !other.is_empty())
                .is_some_and(|other| {
                    let other = resolved(other);
                    other.starts_with(&target) || target.starts_with(&other)
                })
        })
    }

    fn protected_roots(&self) -> Vec<String> {
        protected_roots_from(
            &self.env.user_home,
            &self.env.app_folder,
            Some(&Value::Object(self.env.global_settings())),
        )
    }

    fn known_title(&self, key: &str) -> Option<String> {
        let (runner, app_name) = key.split_once(':')?;
        let known = [Known {
            key: known_install_key(runner, app_name),
            path: String::new(),
        }];
        self.env
            .with_stores(|stores| titles_over(stores, &known))?
            .get(key)?
            .as_str()
            .map(str::to_string)
    }

    fn games_config_dir(&self) -> String {
        self.env.games_config_dir.to_string_lossy().into_owned()
    }

    fn fixes_dir(&self) -> String {
        self.env.fixes_dir().to_string_lossy().into_owned()
    }

    fn app_data_present(&self, path: &str) -> bool {
        Path::new(path).exists()
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.env
            .emitter
            .emit("gameStatusUpdate", vec![json!(update)]);
    }

    fn is_playing(&self) -> bool {
        self.request.runner == Runner::Steam
            && self.env.shell.is_shown_playing(&self.request.app_name)
    }

    fn push_refusal(&self, refusal: &Refusal) {
        push_removal_refused(self.env.emitter.as_ref(), refusal);
    }

    fn notify_uninstalled(&self, title: &str) {
        let body =
            self.env
                .engine
                .i18n
                .t_unescaped("notify.uninstalled", "Uninstalled", &Map::new());
        self.env.shell.notify(title, &body);
    }

    fn notify_uninstall_error(&self, title: &str) {
        let body = self.env.engine.i18n.t_unescaped(
            "notify.uninstallError",
            "Error uninstalling",
            &Map::new(),
        );
        self.env.shell.notify(title, &body);
    }

    fn warn(&self, line: &str) {
        shell_log(line);
    }

    fn check_removal(&self, request: &SafetyRequest) -> Result<(), Blocked> {
        let reply = self
            .env
            .shell
            .check_removal(&[json!(request)])
            .ok()
            .and_then(|reply| serde_json::from_value::<Reply>(reply).ok())
            .ok_or_else(unanswered)?;
        match reply.overall {
            Tri::Yes => Ok(()),
            _ => Err(blocked(&reply.items)),
        }
    }

    fn remove_tree(&self, request: &SafetyRequest) -> Removal {
        let Some(reply) = self
            .env
            .shell
            .remove_tree(&[json!(request)])
            .ok()
            .and_then(|reply| serde_json::from_value::<RemoveReply>(reply).ok())
        else {
            return Removal::Failed(unanswered());
        };
        match reply.outcome {
            Outcome::Removed => Removal::Removed,
            Outcome::Refused => Removal::Refused(blocked(&reply.items)),
            Outcome::Failed => Removal::Failed(blocked(&reply.items)),
        }
    }

    fn remove_move_leftovers(&self) -> Vec<Removal> {
        let answers = self
            .leftovers
            .iter()
            .filter_map(|leftover| self.delete_leftover(leftover))
            .collect();
        // D-03: the records go either way, also when saves or a whole folder stayed.
        forget_moves(&self.env.app_folder, self.runner(), self.app_name());
        answers
    }

    fn remove_game_bottle(&self, request: &BottleRequest) -> Result<Value, String> {
        self.env.shell.remove_game_bottle(&[json!(request)])
    }

    fn poll_roots(&self, source: PollSource) -> Option<Value> {
        self.env.shell.poll_roots(self.app_name(), source)
    }

    fn bridge_authoritative(&self) -> bool {
        self.env.shell.bridge_authoritative(self.app_name())
    }

    fn route_steam(&self, request: &SteamRouteRequest) -> Result<Value, String> {
        self.env.shell.route_steam(&[json!(request)])
    }

    fn remove_bridge_bottle(&self, request: &BridgeRequest) -> Result<Value, String> {
        let mut payload = json!(request);
        // The op requires the report. With none shown it is the empty, complete one, so only a bottle that holds
        // nothing beyond the game is deleted, and nothing asked to keep it.
        if request.bottle.is_none() {
            payload["bottle"] = json!({ "contents": BottleContents::nothing(), "keep": false });
        }
        self.env.shell.remove_bridge_bottle(&[payload])
    }

    fn protected_bottle_names(&self) -> Vec<String> {
        self.env.shell.protected_bottle_names()
    }

    fn library_title(&self) -> Option<String> {
        self.entry_title()
    }

    fn next_notice_seq(&self) -> u64 {
        self.env.shell.next_notice_seq()
    }

    fn push_uninstall_failed(&self, notice: &UninstallFailedNotice) {
        push_steam_request_notice(self.env.emitter.as_ref(), notice);
    }

    fn run_uninstall(&self, call: &RunnerCall) -> Result<Value, String> {
        let (op, args) = match call {
            RunnerCall::Legendary { app_name } => {
                ("legendary_uninstall", vec![json!({ "appName": app_name })])
            }
            RunnerCall::Gog {
                app_name,
                should_remove_prefix,
                protected_roots,
            } => (
                "gog_uninstall",
                vec![
                    json!(app_name),
                    json!({ "shouldRemovePrefix": should_remove_prefix }),
                    json!({ "protectedRoots": protected_roots }),
                ],
            ),
            RunnerCall::Nile { app_name } => ("nile_uninstall", vec![json!(app_name)]),
            RunnerCall::Sideload {
                app_name,
                protected_roots,
            } => (
                "sideload_uninstall",
                vec![json!({ "appName": app_name, "protectedRoots": protected_roots })],
            ),
        };
        // T-98.2-23: an op that deletes under the census guard gets the census here, as its `rustInvoke` arm would.
        let args = self
            .env
            .with_stores(|stores| inject_census_over(stores, op, &args))
            .flatten()
            .unwrap_or(args);
        self.env.shell.run_store_op(op, &args)
    }

    fn remove_shortcuts(&self, game: &Self::Game) -> Result<(), String> {
        let (game, _) = game.as_ref().ok_or_else(|| NOT_READY.to_string())?;
        self.env
            .shell
            .shortcut_op(CrateOp::Remove, json!({ "game": game, "notify": false }))
    }

    fn remove_steam_shortcut(&self, game: &Self::Game) -> Result<(), String> {
        let (game, settings) = game.as_ref().ok_or_else(|| NOT_READY.to_string())?;
        self.env.shell.shortcut_op(
            CrateOp::SteamRemove,
            json!({ "game": game, "settings": settings }),
        )
    }

    // The shell holds no per-game settings object: every read goes to the store host, which the eviction cleared.
    fn forget_game_config(&self, _app_name: &str) {}

    fn await_steam(&self, request: &UninstallRequest) {
        self.env.handed_to_steam.keep(request);
        // Kept before this read, so a poll that ends in between has taken it; with no poll nothing would.
        if !self.env.shell.uninstall_poll_active(&request.app_name)
            && self.env.handed_to_steam.take(&request.app_name).is_some()
        {
            shell_log("uninstall: no poll follows the uninstall in Steam; the game's settings and fix file stay");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------------------------

/// One uninstall over `env`: the game is claimed in the shell's in-flight set, shared with the move (`BUSY` if a move or
/// uninstall of it already runs), then the settings barrier, then the whole orchestration on a plain thread (the crate
/// ops refuse a tokio runtime context) holding the claim and a registrant until it returns.
pub(crate) async fn uninstall_with(
    env: UninstallEnv,
    request: UninstallRequest,
) -> Result<(), String> {
    // Every caller passes here, the renderer's channel and the in-process recovery offers, whose names come from a
    // verdict frame or a library file. The app name goes into file names that are removed.
    if request.app_name.is_empty() || !is_plain_app_name(&request.app_name) {
        return Err(BAD_APP_NAME.to_string());
    }
    let Some(claim) = env.in_flight.claim(request.runner, &request.app_name) else {
        shell_log("uninstall: refused, the game has a move or uninstall running");
        return Err(BUSY.to_string());
    };
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("uninstall", move || {
        let _held = (registrant, claim);
        let leftovers = leftovers_of(&env, &request);
        gamelib_app::uninstall::uninstall(
            &request,
            &ProdPorts {
                env: &env,
                request: &request,
                leftovers,
            },
        );
    })
    .await
}

/// The rest of an uninstall Steam did, once the game is gone. Same shape as [`uninstall_with`]: the settings barrier, then
/// a plain thread under a registrant; nothing is removed once exit has begun.
async fn finish_with(env: UninstallEnv, request: UninstallRequest) -> Result<(), String> {
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("uninstall-finish", move || {
        let _held = registrant;
        gamelib_app::uninstall::finish_steam_uninstall(
            &request,
            &ProdPorts {
                env: &env,
                request: &request,
                // Steam's moves leave no record.
                leftovers: Vec::new(),
            },
        );
    })
    .await
}

/// The kept request of a poll that ended, when there is something left to remove for it. Taken either way.
fn ended_request(kept: &HandedToSteam, app_id: &str, gone: bool) -> Option<UninstallRequest> {
    kept.take(app_id).filter(|_| gone)
}

/// The uninstall poll of `app_id` ended (`PollHost::uninstall_ended`). Returns at once.
pub(crate) fn steam_uninstall_ended(app_id: &str, gone: bool) {
    let Some(request) = ended_request(&HandedToSteam::global(), app_id, gone) else {
        return;
    };
    let Some(engine) = engine_dispatch::engine_ctx().cloned() else {
        return;
    };
    let env = UninstallEnv::production(engine, NATIVE.get().cloned());
    tauri::async_runtime::spawn(async move {
        if finish_with(env, request).await.is_err() {
            shell_log(
                "uninstall: the settings and fix file of a game Steam uninstalled were not removed",
            );
        }
    });
}

/// The native context the boot built, for a caller that has none of its own.
static NATIVE: OnceLock<Arc<NativeCtx>> = OnceLock::new();

/// Keeps the native context for [`uninstall_in_process`]. Called once from `run_setup`; a second call is ignored.
pub(crate) fn install(native: Arc<NativeCtx>) {
    let _ = NATIVE.set(native);
}

/// [`uninstall_with`] over the running app.
pub(crate) async fn uninstall_in_process(request: UninstallRequest) -> Result<(), String> {
    let engine = engine_dispatch::engine_ctx()
        .cloned()
        .ok_or_else(|| NOT_READY.to_string())?;
    uninstall_with(
        UninstallEnv::production(engine, NATIVE.get().cloned()),
        request,
    )
    .await
}

// ---------------------------------------------------------------------------------------------
// The renderer channel
// ---------------------------------------------------------------------------------------------

/// The path and code of an argument the `uninstall` channel refuses.
type Rejection = (&'static str, &'static str);

/// Whether an app name is a plain name: no path separator or NUL byte, not `.` or `..`. It goes into file names, so both
/// decoders of an uninstall ask, and `repair`'s.
pub(crate) fn is_plain_app_name(name: &str) -> bool {
    !name.contains(['/', '\\', '\0']) && name != "." && name != ".."
}

/// The uninstall's sixth argument: `{ contents, keep }`, the report the box showed about the game's bridge bottle
/// and whether the bottle stays (quick 261231-cdj). The report is only ever compared with the shell's own scan
/// (T-cdj-01), so the value goes on as it came; here it is held to the op's own shape and bounds. An array where an object belongs is refused, which the
/// derived decode would take.
fn shown_bottle(value: &Value) -> Result<ShownBottle, Rejection> {
    if !value.get("contents").is_some_and(Value::is_object) {
        return Err(("5", "invalid_type"));
    }
    let read: BridgeShownBottle =
        serde_json::from_value(value.clone()).map_err(|_| ("5", "custom"))?;
    if !read.contents.within_bounds() {
        return Err(("5", "too_big"));
    }
    Ok(ShownBottle(value.clone()))
}

/// Decodes `[appName, runner, shouldRemovePrefix, shouldRemoveSetting, confirmed?, bridgeBottle?]`, strictly: the app name is a plain
/// name (1 to 4096 UTF-16 units, [`is_plain_app_name`]), the runner one of the five, both flags booleans. `confirmed`
/// says that the user accepted GameLib's own uninstall box: a boolean, and `false` when absent or `null`.
/// `bridgeBottle` is what that box showed ([`shown_bottle`]); absent or `null` is "no report shown".
fn uninstall_channel_request(args: &[Value]) -> Result<UninstallRequest, Rejection> {
    if args.len() > 6 {
        return Err(("(args)", "too_big"));
    }
    let (app_name, runner) = parse_get_game_info(&args[..args.len().min(2)])?;
    if !is_plain_app_name(&app_name) {
        return Err(("0", "custom"));
    }
    let flag = |index: usize, path: &'static str| match args.get(index) {
        Some(Value::Bool(flag)) => Ok(*flag),
        _ => Err((path, "invalid_type")),
    };
    let confirmed = match args.get(4) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(confirmed)) => *confirmed,
        Some(_) => return Err(("4", "invalid_type")),
    };
    let bottle = match args.get(5) {
        None | Some(Value::Null) => None,
        Some(value) => Some(shown_bottle(value)?),
    };
    Ok(UninstallRequest {
        app_name,
        runner: match runner {
            "gog" => Runner::Gog,
            "legendary" => Runner::Legendary,
            "nile" => Runner::Nile,
            "sideload" => Runner::Sideload,
            "steam" => Runner::Steam,
            _ => return Err(("1", "invalid_value")),
        },
        should_remove_prefix: flag(2, "2")?,
        should_remove_setting: flag(3, "3")?,
        confirmed,
        bottle,
    })
}

/// `uninstall` over the body `run`: decode, run, answer nothing.
async fn uninstall_channel<F>(
    args: &[Value],
    run: impl FnOnce(UninstallRequest) -> F,
) -> Result<Value, String>
where
    F: std::future::Future<Output = Result<(), String>>,
{
    let request = uninstall_channel_request(args)
        .map_err(|(path, code)| invalid_args("uninstall", &[path], &[code]))?;
    run(request).await?;
    Ok(Value::Null)
}

/// `uninstall`: the renderer's Uninstall (98.2-11). It resolves once the whole body has run.
pub(crate) fn uninstall(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { uninstall_channel(&args, uninstall_in_process).await })
}

// ---------------------------------------------------------------------------------------------
// The production shell
// ---------------------------------------------------------------------------------------------

/// The shell's own bodies, called in process. Every method here runs on the uninstall's plain thread.
struct ProdShell {
    engine: Arc<EngineCtx>,
    host: Option<Arc<dyn NativeHost>>,
}

impl UninstallShell for ProdShell {
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value> {
        tauri::async_runtime::block_on(ProdReads.library_entry(runner, app_name))
            .ok()
            .flatten()
    }

    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        match op {
            "legendary_uninstall" => legendary_dispatch::rpc_legendary_op(op, args),
            "gog_uninstall" => gog_dispatch::rpc_gog_op(op, args),
            "nile_uninstall" => nile_dispatch::rpc_nile_op(op, args),
            "sideload_uninstall" => sideload_dispatch::rpc_sideload_op(op, args),
            _ => Err(NOT_READY.to_string()),
        }
    }

    fn check_removal(&self, args: &[Value]) -> Result<Value, String> {
        crate::safety_dispatch::rpc_safety_check_removal(args)
    }

    fn remove_tree(&self, args: &[Value]) -> Result<Value, String> {
        crate::safety_dispatch::rpc_safety_remove_tree(args)
    }

    fn remove_game_bottle(&self, args: &[Value]) -> Result<Value, String> {
        engine_dispatch::rpc_bottle_remove_per_game(args)
    }

    fn poll_roots(&self, app_id: &str, source: PollSource) -> Option<Value> {
        let roots = crate::steamlaunch_dispatch::poll_roots_in_process(app_id)?;
        match source {
            PollSource::Native => Some(roots),
            PollSource::Bridge => roots
                .get("bridgeSteamappsRoot")?
                .is_string()
                .then_some(roots),
        }
    }

    fn bridge_authoritative(&self, app_id: &str) -> bool {
        gamelib_steamlib::dispatch::facade::current().is_some_and(|owner| {
            owner.is_bridge_authoritative(
                app_id,
                gamelib_steamlaunch::route::allowlist_is_seed(app_id),
            )
        })
    }

    fn route_steam(&self, args: &[Value]) -> Result<Value, String> {
        crate::steamlaunch_dispatch::rpc_steamlaunch_uninstall(args)
    }

    fn remove_bridge_bottle(&self, args: &[Value]) -> Result<Value, String> {
        crate::steambridge_dispatch::rpc_steambridge_uninstall(args)
    }

    fn protected_bottle_names(&self) -> Vec<String> {
        crate::steambridge_dispatch::bridge_protected_names(&self.engine.paths.user_data)
    }

    fn shortcut_op(&self, op: CrateOp, request: Value) -> Result<(), String> {
        let args = [request];
        match op {
            CrateOp::Remove => shortcuts_dispatch::rpc_shortcuts_remove(&args).map(|_| ()),
            CrateOp::SteamRemove => {
                shortcuts_dispatch::rpc_shortcuts_steam_remove(&args).map(|_| ())
            }
            _ => Err(NOT_READY.to_string()),
        }
    }

    fn uninstall_poll_active(&self, app_id: &str) -> bool {
        use gamelib_steampoll::{dispatch::facade, registry::PollKind};
        facade::current()
            .is_some_and(|facade| facade.registry.is_active(PollKind::Uninstall, app_id))
    }

    fn is_shown_playing(&self, app_id: &str) -> bool {
        crate::steamlaunch_dispatch::is_shown_playing(app_id)
    }

    fn next_notice_seq(&self) -> u64 {
        gamelib_steampoll::dispatch("steampoll_next_notice_seq", &[])
            .ok()
            .and_then(|seq| seq.as_u64())
            .unwrap_or_else(|| {
                shell_log("uninstall: the notice sequence could not be read");
                0
            })
    }

    fn notify(&self, title: &str, body: &str) {
        match (&self.host, &self.engine.ui) {
            // The `notify` send's own body: skipped in Steam Deck game mode, delivered off this thread.
            (Some(host), _) => {
                if app_shell_native::run_notify(host, title.to_string(), body.to_string()).is_err()
                {
                    shell_log("uninstall: the notification could not be shown");
                }
            }
            (None, Some(ui)) => ui.notify(title, body),
            (None, None) => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::compat_native::LibraryLists;
    use crate::legendary_dispatch::tests::launch_over;
    use crate::safety_dispatch::tests::{five_stores, Stores};
    use gamelib_launch::move_record::MoveRecord;
    use gamelib_launch::runner::RunnerName;
    use gamelib_shortcuts::game::ShortcutGame;
    use gamelib_store::json::Json;
    use gamelib_testutil::FakeHome;
    use std::fs;
    use std::sync::Mutex;

    /// Keeps every renderer push.
    #[derive(Default)]
    struct Frames(Mutex<Vec<(String, Value)>>);

    impl FrontendEmitter for Frames {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            let payload = args.into_iter().next().unwrap_or(Value::Null);
            self.0.lock().unwrap().push((channel.to_string(), payload));
        }
    }

    struct FixtureStores {
        stores: Arc<Stores>,
        /// A store that has no context, so the census is unreadable.
        hole: bool,
    }

    impl CensusProvider for FixtureStores {
        fn with_stores(&self, f: &mut dyn FnMut(&CensusStores<'_>)) {
            let mut stores = self.stores.borrowed();
            if self.hole {
                stores.sideload = None;
            }
            f(&stores);
        }
    }

    /// Sideload ports that answer nothing and touch nothing.
    fn inert_ports() -> sideload_dispatch::PortCalls {
        let inert: sideload_dispatch::PortCall = Arc::new(|_| Ok(Value::Null));
        sideload_dispatch::PortCalls {
            shortcuts_add: Arc::clone(&inert),
            shortcuts_remove: Arc::clone(&inert),
            shortcuts_steam_remove: Arc::clone(&inert),
            recent_remove: Arc::clone(&inert),
            check_removal: Arc::clone(&inert),
            remove_tree: inert,
            steam_root: Arc::new(|| None),
        }
    }

    /// Records every call. The safety ops are the real ones, after every removal target is shown to be under the
    /// temporary directory; the sideload op is the real crate over the fixture; the rest answers a scripted reply.
    struct TestShell {
        root: PathBuf,
        stores: Arc<Stores>,
        calls: Mutex<Vec<(String, Value)>>,
        store_reply: Mutex<Value>,
        bottle_reply: Mutex<Value>,
        route_reply: Mutex<Value>,
        bridge_reply: Mutex<Result<Value, String>>,
        playing: Mutex<bool>,
        poll_active: Mutex<bool>,
        shutdown: Shutdown,
        held_during_store_op: Mutex<Vec<&'static str>>,
        /// Runs once, first thing in the next store op: a test's way to act while an uninstall is mid-flight.
        mid_op: Mutex<Option<Hook>>,
        /// The entry of GOG's `g1` as the running app reads it, install overlaid. The fixture keeps none in the list the
        /// other entries come from.
        gog_entry: Mutex<Option<Value>>,
    }

    /// A one-shot action run inside a store op.
    type Hook = Box<dyn FnOnce() + Send>;

    impl TestShell {
        fn record(&self, name: &str, value: Value) {
            self.calls.lock().unwrap().push((name.to_string(), value));
        }

        fn called(&self, name: &str) -> Vec<Value> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(call, _)| call == name)
                .map(|(_, value)| value.clone())
                .collect()
        }
    }

    impl UninstallShell for TestShell {
        fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value> {
            if (runner, app_name) == ("gog", "g1") {
                if let Some(entry) = self.gog_entry.lock().unwrap().clone() {
                    return Some(entry);
                }
            }
            let runner = [
                RunnerName::Legendary,
                RunnerName::Gog,
                RunnerName::Nile,
                RunnerName::Sideload,
                RunnerName::Steam,
            ]
            .into_iter()
            .find(|candidate| candidate.as_str() == runner)?;
            self.stores
                .borrowed()
                .entries(runner)?
                .into_iter()
                .find(|entry| entry["app_name"] == app_name)
        }

        fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            let hook = self.mid_op.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
            self.record(op, Value::Array(args.to_vec()));
            *self.held_during_store_op.lock().unwrap() = self.shutdown.drain(Duration::ZERO);
            if op == "sideload_uninstall" {
                // The real crate over the fixture's library, with ports that reach nothing: the fixture's own context holds
                // the shell's real dispatchers (shortcuts among them).
                let ctx = Arc::new(sideload_dispatch::build_ctx_with(
                    launch_over(&self.root),
                    gamelib_sideload::ctx::Platform::Linux,
                    inert_ports(),
                ));
                return sideload_dispatch::rpc_sideload_op_over(Some(&ctx), op, args, || {
                    panic!("an uninstall takes no host")
                });
            }
            Ok(self.store_reply.lock().unwrap().clone())
        }

        fn check_removal(&self, args: &[Value]) -> Result<Value, String> {
            self.record("check", args[0].clone());
            crate::safety_dispatch::rpc_safety_check_removal(args)
        }

        fn remove_tree(&self, args: &[Value]) -> Result<Value, String> {
            for target in args[0]["targets"].as_array().unwrap() {
                let path = Path::new(target["path"].as_str().unwrap());
                assert!(
                    path.starts_with(&self.root),
                    "a removal target outside the temporary directory: {}",
                    path.display()
                );
            }
            self.record("remove", args[0].clone());
            crate::safety_dispatch::rpc_safety_remove_tree(args)
        }

        fn remove_game_bottle(&self, args: &[Value]) -> Result<Value, String> {
            self.record("bottle", args[0].clone());
            Ok(self.bottle_reply.lock().unwrap().clone())
        }

        fn poll_roots(&self, _app_id: &str, _source: PollSource) -> Option<Value> {
            Some(json!({ "steamRoot": self.root.join("steam"), "bridgeSteamappsRoot": null }))
        }

        fn bridge_authoritative(&self, _app_id: &str) -> bool {
            false
        }

        fn route_steam(&self, args: &[Value]) -> Result<Value, String> {
            self.record("route", args[0].clone());
            *self.held_during_store_op.lock().unwrap() = self.shutdown.held();
            Ok(self.route_reply.lock().unwrap().clone())
        }

        fn remove_bridge_bottle(&self, args: &[Value]) -> Result<Value, String> {
            self.record("bridge", args[0].clone());
            self.bridge_reply.lock().unwrap().clone()
        }

        fn protected_bottle_names(&self) -> Vec<String> {
            vec!["Steam".to_string()]
        }

        fn shortcut_op(&self, op: CrateOp, request: Value) -> Result<(), String> {
            self.record(op.name(), request);
            Ok(())
        }

        fn uninstall_poll_active(&self, _app_id: &str) -> bool {
            *self.poll_active.lock().unwrap()
        }

        fn is_shown_playing(&self, _app_id: &str) -> bool {
            *self.playing.lock().unwrap()
        }

        fn next_notice_seq(&self) -> u64 {
            41
        }

        fn notify(&self, title: &str, body: &str) {
            self.record("notify", json!([title, body]));
        }
    }

    /// One temporary profile: the five stores of the safety fixtures, settings files and a recording shell.
    pub(crate) struct Rig {
        home: FakeHome,
        stores: Arc<Stores>,
        shell: Arc<TestShell>,
        frames: Arc<Frames>,
        hole: bool,
        in_flight: GamesInFlight,
        handed_to_steam: HandedToSteam,
    }

    impl Rig {
        pub(crate) fn new() -> Rig {
            Rig::with(|_| "/games/gog/g1".to_string())
        }

        /// The rig with the GOG install at `gog_folder(root)`. The sideloaded game's folder is `Games/Side` under the root.
        fn with(gog_folder: impl FnOnce(&Path) -> String) -> Rig {
            let home = FakeHome::new("gamelib-uninstall-");
            let root = home.root().to_path_buf();
            let side = root.join("Games").join("Side");
            fs::create_dir_all(&side).unwrap();
            fs::write(side.join("run.sh"), b"#!/bin/sh\n").unwrap();
            fs::create_dir_all(root.join("home")).unwrap();
            fs::write(
                root.join("config.json"),
                json!({
                    "defaultSettings": {
                        "winePrefix": root.join("home/Games/GameLib/Prefixes/default"),
                        "defaultInstallPath": root.join("home/Games/GameLib"),
                    },
                    "version": "v0"
                })
                .to_string(),
            )
            .unwrap();
            let stores = Arc::new(five_stores(
                &home,
                &gog_folder(&root),
                &side.join("run.sh").to_string_lossy(),
            ));
            let shell = Arc::new(TestShell {
                root,
                stores: Arc::clone(&stores),
                calls: Mutex::new(Vec::new()),
                store_reply: Mutex::new(json!({ "stdout": "", "stderr": "" })),
                bottle_reply: Mutex::new(json!({ "outcome": "not-bottle-backed" })),
                route_reply: Mutex::new(json!({ "result": { "stdout": "", "stderr": "" } })),
                bridge_reply: Mutex::new(Ok(json!({ "outcome": "removed" }))),
                playing: Mutex::new(false),
                poll_active: Mutex::new(true),
                shutdown: Shutdown::new(),
                held_during_store_op: Mutex::new(Vec::new()),
                mid_op: Mutex::new(None),
                gog_entry: Mutex::new(None),
            });
            Rig {
                home,
                stores,
                shell,
                frames: Arc::default(),
                hole: false,
                in_flight: GamesInFlight::default(),
                handed_to_steam: HandedToSteam::default(),
            }
        }

        fn root(&self) -> &Path {
            self.home.root()
        }

        pub(crate) fn env(&self) -> UninstallEnv {
            UninstallEnv {
                app_folder: self.root().to_path_buf(),
                user_home: self.root().join("home"),
                games_config_dir: self.root().join("GamesConfig"),
                census: Arc::new(FixtureStores {
                    stores: Arc::clone(&self.stores),
                    hole: self.hole,
                }),
                engine: Arc::clone(&launch_over(self.root()).engine),
                facts: SettingsFacts::default(),
                emitter: Arc::clone(&self.frames) as Arc<dyn FrontendEmitter>,
                shell: Arc::clone(&self.shell) as Arc<dyn UninstallShell>,
                native: None,
                shutdown: self.shell.shutdown.clone(),
                in_flight: self.in_flight.clone(),
                handed_to_steam: self.handed_to_steam.clone(),
            }
        }

        /// [`Rig::env`] with a shutdown that has not begun: for a run after a store op drained the rig's own.
        pub(crate) fn fresh_env(&self) -> UninstallEnv {
            UninstallEnv {
                shutdown: Shutdown::new(),
                ..self.env()
            }
        }

        /// `hook` runs on the plain thread of the next uninstall, first thing in its store op.
        pub(crate) fn on_store_op(&self, hook: impl FnOnce() + Send + 'static) {
            *self.shell.mid_op.lock().unwrap() = Some(Box::new(hook));
        }

        fn run(&self, runner: Runner, app_name: &str, prefix: bool, settings: bool) {
            let request = UninstallRequest {
                app_name: app_name.to_string(),
                runner,
                should_remove_prefix: prefix,
                should_remove_setting: settings,
                confirmed: false,
                bottle: None,
            };
            tauri::async_runtime::block_on(uninstall_with(self.env(), request))
                .expect("the uninstall ran");
        }

        /// A stored Wine prefix of the game's own, holding one file.
        fn prefix(&self, app_name: &str) -> PathBuf {
            let prefix = self
                .root()
                .join("home/Games/GameLib/Prefixes")
                .join(app_name);
            fs::create_dir_all(prefix.join("drive_c")).unwrap();
            fs::write(prefix.join("drive_c/save.dat"), b"x").unwrap();
            self.settings(app_name, json!({ "winePrefix": prefix }));
            prefix
        }

        fn settings(&self, app_name: &str, own: Value) {
            let dir = self.root().join("GamesConfig");
            fs::create_dir_all(&dir).unwrap();
            let mut doc = Map::new();
            doc.insert(app_name.to_string(), own);
            doc.insert("version".to_string(), json!("v0"));
            doc.insert("explicit".to_string(), json!(true));
            fs::write(
                dir.join(format!("{app_name}.json")),
                Value::Object(doc).to_string(),
            )
            .unwrap();
        }

        fn pushed(&self, channel: &str) -> Vec<Value> {
            self.frames
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|(c, _)| c == channel)
                .map(|(_, payload)| payload.clone())
                .collect()
        }

        pub(crate) fn statuses(&self) -> Vec<String> {
            self.pushed("gameStatusUpdate")
                .iter()
                .map(|p| p["status"].as_str().unwrap().to_string())
                .collect()
        }

        fn census(&self, runner: &str, app_name: &str) -> Value {
            serde_json::to_value(census_over(&self.stores.borrowed(), runner, app_name).unwrap())
                .unwrap()
        }

        fn roots(&self) -> Value {
            let config: Value =
                serde_json::from_str(&fs::read_to_string(self.root().join("config.json")).unwrap())
                    .unwrap();
            let merged =
                global_settings_merged(&launch_over(self.root()).engine, &SettingsFacts::default());
            assert_eq!(
                merged["defaultInstallPath"],
                config["defaultSettings"]["defaultInstallPath"]
            );
            json!(protected_roots_from(
                &self.root().join("home"),
                self.root(),
                Some(&Value::Object(merged))
            ))
        }
    }

    #[test]
    fn uninstall_native_the_in_process_body_refuses_a_malformed_app_name_and_runs_nothing() {
        for bad in ["../x", "a/b", "a\\b", "a\0b", ".", "..", ""] {
            let rig = Rig::new();
            let request = UninstallRequest {
                app_name: bad.to_string(),
                runner: Runner::Legendary,
                should_remove_prefix: true,
                should_remove_setting: true,
                confirmed: false,
                bottle: None,
            };
            assert_eq!(
                tauri::async_runtime::block_on(uninstall_with(rig.env(), request)),
                Err(BAD_APP_NAME.to_string()),
                "{bad:?}"
            );
            assert!(
                rig.shell.called("legendary_uninstall").is_empty(),
                "{bad:?}"
            );
            assert!(rig.statuses().is_empty(), "{bad:?}");
        }
    }

    #[test]
    fn uninstall_native_sideload_sends_the_census_and_every_protected_root_and_keeps_the_folder() {
        let rig = Rig::new();
        rig.run(Runner::Sideload, "s1", false, false);

        let sent = rig.shell.called("sideload_uninstall");
        assert_eq!(sent.len(), 1);
        let args = &sent[0][0];
        assert_eq!(args["appName"], "s1");
        assert_eq!(args["knownInstalls"], rig.census("sideload", "s1"));
        assert_eq!(args["knownTitles"]["gog:g1"], "GOG One");
        assert_eq!(args["protectedRoots"], rig.roots());
        // The renderer offers no "delete files" for a sideloaded game, so none is asked for and the folder stays.
        assert!(args.get("deleteFiles").is_none());
        assert!(rig.root().join("Games/Side/run.sh").is_file());
        let library: Value = serde_json::from_str(
            &fs::read_to_string(rig.root().join("userData/sideload_apps/library.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(library["games"], json!([]), "the library entry is gone");
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert_eq!(rig.pushed("gameStatusUpdate")[0]["appName"], "s1");
        assert_eq!(rig.shell.called("notify").len(), 1);
    }

    #[test]
    fn uninstall_native_gog_census_is_at_slot_two_and_a_refusal_removes_nothing() {
        let rig = Rig::new();
        let prefix = rig.prefix("g1");
        *rig.shell.store_reply.lock().unwrap() =
            json!({ "stdout": "", "stderr": "", "refused": true });
        rig.run(Runner::Gog, "g1", true, true);

        let sent = rig.shell.called("gog_uninstall");
        assert_eq!(sent[0][0], "g1");
        assert_eq!(sent[0][1], json!({ "shouldRemovePrefix": true }));
        assert_eq!(sent[0][2]["knownInstalls"], rig.census("gog", "g1"));
        assert_eq!(sent[0][2]["protectedRoots"], rig.roots());
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert!(rig.shell.called("remove").is_empty());
        assert!(rig.shell.called("shortcuts_remove").is_empty());
        assert!(prefix.join("drive_c/save.dat").is_file());
        assert!(rig.root().join("GamesConfig/g1.json").is_file());
    }

    #[test]
    fn uninstall_native_the_prefix_requests_carry_the_census_and_the_self_key() {
        let rig = Rig::new();
        let prefix = rig.prefix("l1");
        rig.run(Runner::Legendary, "l1", true, false);

        let census = rig.census("legendary", "l1");
        let checks = rig.shell.called("check");
        let removes = rig.shell.called("remove");
        // The pre-check, the check before the removal, and the removal.
        assert_eq!(checks.len(), 2);
        assert_eq!(removes.len(), 1);
        for request in checks.iter().chain(&removes) {
            assert_eq!(request["knownInstalls"], census);
            assert_eq!(request["selfKey"], "legendary:l1");
            assert_eq!(request["protectedRoots"], rig.roots());
        }
        // The bottle removal is asked first, with the same.
        let bottle = &rig.shell.called("bottle")[0];
        assert_eq!(bottle["knownInstalls"], census);
        assert_eq!(bottle["selfKey"], "legendary:l1");
        assert!(!prefix.exists(), "the prefix is gone");
        assert!(rig.shell.called("shortcuts_remove")[0]["game"]["title"] == "Epic One");
        assert_eq!(rig.shell.called("shortcuts_steam_remove").len(), 1);
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert!(rig.pushed("removalRefusedNotice").is_empty());
    }

    #[test]
    fn uninstall_native_an_unreadable_census_is_sent_as_null_and_nothing_is_removed() {
        let mut rig = Rig::new();
        rig.hole = true;
        let prefix = rig.prefix("l1");
        rig.run(Runner::Legendary, "l1", true, true);

        let checks = rig.shell.called("check");
        assert_eq!(checks.len(), 1);
        assert!(checks[0]["knownInstalls"].is_null());
        assert_eq!(checks[0]["selfKey"], "legendary:l1");
        let notice = &rig.pushed("removalRefusedNotice")[0];
        assert_eq!(notice["reason"], "known-installs-unreadable");
        assert!(rig.shell.called("legendary_uninstall").is_empty());
        assert!(prefix.join("drive_c/save.dat").is_file());
        assert!(rig.root().join("GamesConfig/l1.json").is_file());
    }

    #[test]
    fn uninstall_native_another_install_inside_the_prefix_refuses_and_removes_nothing() {
        let rig = Rig::with(|root| {
            root.join("home/Games/GameLib/Prefixes/l1/drive_c/g1")
                .to_string_lossy()
                .into_owned()
        });
        let prefix = rig.prefix("l1");
        fs::create_dir_all(prefix.join("drive_c/g1")).unwrap();
        fs::write(prefix.join("drive_c/g1/game.bin"), b"x").unwrap();
        rig.run(Runner::Legendary, "l1", true, true);

        let notice = &rig.pushed("removalRefusedNotice")[0];
        assert_eq!(notice["kind"], "uninstall");
        assert_eq!(notice["outcome"], "refused");
        assert_eq!(notice["title"], "Epic One");
        assert_eq!(notice["otherTitle"], "GOG One");
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert!(rig.shell.called("legendary_uninstall").is_empty());
        assert!(rig.shell.called("remove").is_empty());
        assert!(prefix.join("drive_c/g1/game.bin").is_file());
        assert!(prefix.join("drive_c/save.dat").is_file());
        assert!(rig.root().join("GamesConfig/l1.json").is_file());
    }

    #[test]
    fn uninstall_native_a_prefix_another_game_runs_in_is_kept_and_nothing_is_uninstalled() {
        let rig = Rig::new();
        let prefix = rig.prefix("l1");
        rig.settings("g1", json!({ "winePrefix": prefix }));
        rig.run(Runner::Legendary, "l1", true, true);

        let notice = &rig.pushed("removalRefusedNotice")[0];
        assert_eq!(notice["kind"], "uninstall");
        assert_eq!(notice["reason"], "prefix-of-another-game");
        assert_eq!(notice["otherTitle"], "GOG One");
        assert!(rig.shell.called("legendary_uninstall").is_empty());
        assert!(rig.shell.called("remove").is_empty());
        assert!(prefix.join("drive_c/save.dat").is_file());
    }

    #[test]
    fn uninstall_native_a_per_game_bottle_removal_replaces_the_prefix_removal() {
        let rig = Rig::new();
        let prefix = rig.prefix("n1");
        *rig.shell.bottle_reply.lock().unwrap() = json!({ "outcome": "removed" });
        rig.run(Runner::Nile, "n1", true, false);

        let bottle = &rig.shell.called("bottle")[0];
        assert_eq!(bottle["runner"], "nile");
        assert_eq!(bottle["knownInstalls"], rig.census("nile", "n1"));
        assert_eq!(bottle["selfKey"], "nile:n1");
        assert_eq!(bottle["stored"]["winePrefix"], json!(prefix));
        assert!(rig.shell.called("remove").is_empty());
        // Nile's shortcut inputs are those of the game before the run.
        assert_eq!(
            rig.shell.called("shortcuts_remove")[0]["game"]["title"],
            "Amazon One"
        );
    }

    #[test]
    fn uninstall_native_remove_settings_takes_the_three_files_and_the_fix_and_nothing_else() {
        let rig = Rig::new();
        rig.settings("l1", json!({}));
        let games = rig.root().join("GamesConfig");
        fs::write(games.join("l1.log"), b"x").unwrap();
        fs::write(games.join("l1-lastPlay.log"), b"x").unwrap();
        fs::write(games.join("other.json"), b"{}").unwrap();
        fs::write(games.join("l1.log.bak"), b"x").unwrap();
        let fixes = rig.root().join("fixes");
        fs::create_dir_all(&fixes).unwrap();
        fs::write(fixes.join("l1-epic.json"), b"{}").unwrap();
        fs::write(fixes.join("l1-gog.json"), b"{}").unwrap();
        rig.run(Runner::Legendary, "l1", false, true);

        let mut left: Vec<String> = fs::read_dir(&games)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["l1.log.bak", "other.json"]);
        assert!(!fixes.join("l1-epic.json").exists());
        assert!(fixes.join("l1-gog.json").is_file());
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
    }

    /// A Steam game with settings, a log and a fix file, whose uninstall Steam was asked to do.
    fn handed_over(settings: bool) -> (Rig, [PathBuf; 3]) {
        let rig = Rig::new();
        *rig.shell.route_reply.lock().unwrap() =
            json!({ "result": { "stdout": "", "stderr": "", "handedOffToSteam": true } });
        let config = rig.root().join("GamesConfig");
        let files = [
            config.join("440.json"),
            config.join("440.log"),
            rig.root().join("fixes/440-steam.json"),
        ];
        for file in &files {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"{}").unwrap();
        }
        rig.run(Runner::Steam, "440", false, settings);
        assert_eq!(files.each_ref().map(|file| file.exists()), [true; 3]);
        assert!(rig.shell.called("remove").is_empty());
        (rig, files)
    }

    /// What `steam_uninstall_ended` does, over the rig.
    fn end_poll(rig: &Rig, gone: bool) {
        if let Some(request) = ended_request(&rig.handed_to_steam, "440", gone) {
            tauri::async_runtime::block_on(finish_with(rig.env(), request)).unwrap();
        }
    }

    #[test]
    fn uninstall_native_a_steam_hand_over_removes_the_files_only_when_the_game_is_gone() {
        for (settings, left) in [(true, [false; 3]), (false, [true, true, false])] {
            let (rig, files) = handed_over(settings);
            end_poll(&rig, true);
            assert_eq!(files.each_ref().map(|file| file.exists()), left);
        }
    }

    #[test]
    fn uninstall_native_a_cancelled_steam_uninstall_keeps_the_files_for_good() {
        let (rig, files) = handed_over(true);
        end_poll(&rig, false);
        // A later poll does not find the old request.
        end_poll(&rig, true);
        assert_eq!(files.each_ref().map(|file| file.exists()), [true; 3]);
    }

    #[test]
    fn uninstall_native_a_later_hand_over_replaces_the_choice_about_the_settings() {
        let (rig, files) = handed_over(true);
        rig.run(Runner::Steam, "440", false, false);
        end_poll(&rig, true);
        assert_eq!(
            files.each_ref().map(|file| file.exists()),
            [true, true, false]
        );
    }

    #[test]
    fn uninstall_native_a_hand_over_no_poll_follows_is_not_kept() {
        let (rig, files) = handed_over(true);
        *rig.shell.poll_active.lock().unwrap() = false;
        rig.run(Runner::Steam, "440", false, true);
        end_poll(&rig, true);
        assert_eq!(files.each_ref().map(|file| file.exists()), [true; 3]);
    }

    #[test]
    fn uninstall_native_a_steam_uninstall_that_ends_at_exit_removes_nothing() {
        let (rig, files) = handed_over(true);
        rig.shell.shutdown.drain(Duration::ZERO);
        let request = ended_request(&rig.handed_to_steam, "440", true).unwrap();
        assert_eq!(
            tauri::async_runtime::block_on(finish_with(rig.env(), request)),
            Err(SHUTTING_DOWN.to_string())
        );
        assert_eq!(files.each_ref().map(|file| file.exists()), [true; 3]);
    }

    #[test]
    fn uninstall_native_a_bridge_error_pushes_a_steam_request_notice_with_a_seq() {
        let rig = Rig::new();
        *rig.shell.route_reply.lock().unwrap() =
            json!({ "route": "bridge", "bottle": "GameLibSteamBridge-440" });
        *rig.shell.bridge_reply.lock().unwrap() = Err("steambridge_uninstall:panic".to_string());
        rig.run(Runner::Steam, "440", true, false);

        let facts = &rig.shell.called("route")[0]["facts"];
        assert_eq!(facts["protectedRoots"], rig.roots());
        assert_eq!(facts["knownInstalls"].as_array().unwrap().len(), 4);
        let removal = &rig.shell.called("bridge")[0]["removal"];
        assert_eq!(removal["selfKey"], "steam:440");
        assert_eq!(removal["knownInstalls"], rig.census("steam", "440"));
        assert_eq!(
            rig.pushed("steamRequestNotice"),
            [
                json!({ "appId": "440", "title": "Steam One", "kind": "uninstall-failed", "seq": 41 })
            ]
        );
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert!(rig.shell.called("remove").is_empty());
    }

    /// A `done` would end the Playing status of a game that still runs.
    #[test]
    fn uninstall_native_a_refusal_of_a_game_shown_playing_sends_no_done() {
        let refused = json!({ "result": { "stdout": "", "stderr": "running", "refused": true } });
        let bridge = json!({ "route": "bridge", "bottle": "GameLibSteamBridge-440" });
        for route in [refused, bridge] {
            for (playing, statuses) in [
                (true, vec!["uninstalling"]),
                (false, vec!["uninstalling", "done"]),
            ] {
                let rig = Rig::new();
                *rig.shell.playing.lock().unwrap() = playing;
                *rig.shell.route_reply.lock().unwrap() = route.clone();
                *rig.shell.bridge_reply.lock().unwrap() =
                    Err("steambridge_uninstall:running".to_string());
                rig.run(Runner::Steam, "440", false, false);
                assert_eq!(rig.statuses(), statuses, "{route} {playing}");
            }
        }
    }

    #[test]
    fn uninstall_native_a_busy_bridge_uninstall_says_why_and_is_not_a_failed_removal() {
        let rig = Rig::new();
        *rig.shell.route_reply.lock().unwrap() =
            json!({ "route": "bridge", "bottle": "GameLibSteamBridge-440" });
        *rig.shell.bridge_reply.lock().unwrap() = Err("steambridge_uninstall:busy".to_string());
        rig.run(Runner::Steam, "440", true, false);

        assert_eq!(
            rig.pushed("steamRequestNotice"),
            [
                json!({ "appId": "440", "title": "Steam One", "kind": "uninstall-refused-installing", "seq": 41 })
            ]
        );
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert!(rig.shell.called("remove").is_empty());
    }

    #[test]
    fn uninstall_native_the_body_holds_its_registrant_until_it_answers() {
        let rig = Rig::new();
        rig.run(Runner::Legendary, "l1", false, false);
        assert_eq!(
            *rig.shell.held_during_store_op.lock().unwrap(),
            [REGISTRANT]
        );
        assert!(rig.shell.shutdown.drain(Duration::ZERO).is_empty());
    }

    /// The native delete and the bottle removals run inside this op, so a quit asks about them too.
    #[test]
    fn uninstall_native_a_steam_uninstall_holds_the_registrant_during_its_route() {
        let rig = Rig::new();
        rig.run(Runner::Steam, "440", false, false);
        assert_eq!(rig.shell.called("route").len(), 1);
        assert_eq!(
            *rig.shell.held_during_store_op.lock().unwrap(),
            [REGISTRANT]
        );
    }

    #[test]
    fn uninstall_native_nothing_starts_once_exit_has_begun() {
        let rig = Rig::new();
        rig.shell.shutdown.drain(Duration::ZERO);
        let request = UninstallRequest {
            app_name: "l1".to_string(),
            runner: Runner::Legendary,
            should_remove_prefix: false,
            should_remove_setting: true,
            confirmed: false,
            bottle: None,
        };
        assert_eq!(
            tauri::async_runtime::block_on(uninstall_with(rig.env(), request)),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(rig.shell.called("legendary_uninstall").is_empty());
        assert!(rig.statuses().is_empty());
        assert!(!rig.in_flight.is_held(Runner::Legendary, "l1"));
    }

    fn request_of(runner: Runner, app_name: &str) -> UninstallRequest {
        UninstallRequest {
            app_name: app_name.to_string(),
            runner,
            should_remove_prefix: false,
            should_remove_setting: false,
            confirmed: false,
            bottle: None,
        }
    }

    /// The `appName`'s status frames, in order.
    fn statuses_of(rig: &Rig, app_name: &str) -> Vec<String> {
        rig.pushed("gameStatusUpdate")
            .iter()
            .filter(|p| p["appName"] == app_name)
            .map(|p| p["status"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn uninstall_native_a_second_uninstall_of_the_same_game_is_refused_while_the_first_runs() {
        // What a lone `l1` uninstall pushes: the refused one must add nothing to it.
        let lone = Rig::new();
        lone.run(Runner::Legendary, "l1", false, false);
        let lone_frames = statuses_of(&lone, "l1");

        let rig = Rig::new();
        let answers: Arc<Mutex<Vec<Result<(), String>>>> = Arc::default();
        let same_env = rig.fresh_env();
        let other_env = rig.fresh_env();
        let seen = Arc::clone(&answers);
        rig.on_store_op(move || {
            let mut seen = seen.lock().unwrap();
            seen.push(tauri::async_runtime::block_on(uninstall_with(
                same_env,
                request_of(Runner::Legendary, "l1"),
            )));
            seen.push(tauri::async_runtime::block_on(uninstall_with(
                other_env,
                request_of(Runner::Sideload, "s1"),
            )));
        });
        rig.run(Runner::Legendary, "l1", false, false);

        assert_eq!(
            *answers.lock().unwrap(),
            [Err(BUSY.to_string()), Ok(())],
            "the second l1 uninstall is refused and the s1 uninstall runs"
        );
        assert_eq!(rig.shell.called("legendary_uninstall").len(), 1);
        assert_eq!(rig.shell.called("sideload_uninstall").len(), 1);
        assert_eq!(statuses_of(&rig, "l1"), lone_frames);
        assert!(!rig.in_flight.is_held(Runner::Legendary, "l1"));
        assert!(!rig.in_flight.is_held(Runner::Sideload, "s1"));

        let third = tauri::async_runtime::block_on(uninstall_with(
            rig.fresh_env(),
            request_of(Runner::Legendary, "l1"),
        ));
        assert_eq!(third, Ok(()));
    }

    #[test]
    fn uninstall_native_an_uninstall_that_unwinds_frees_the_game() {
        let rig = Rig::new();
        rig.on_store_op(|| panic!("the store op unwinds"));
        let unwound = tauri::async_runtime::block_on(uninstall_with(
            rig.fresh_env(),
            request_of(Runner::Legendary, "l1"),
        ));
        assert_eq!(unwound, Err("uninstall: panic".to_string()));
        assert!(!rig.in_flight.is_held(Runner::Legendary, "l1"));

        let after = tauri::async_runtime::block_on(uninstall_with(
            rig.fresh_env(),
            request_of(Runner::Legendary, "l1"),
        ));
        assert_eq!(after, Ok(()));
    }

    #[test]
    fn uninstall_native_shortcut_inputs_read_the_stored_library_and_settings_files() {
        let rig = Rig::new();
        let env = rig.env();
        let request = UninstallRequest {
            app_name: "s1".to_string(),
            runner: Runner::Sideload,
            should_remove_prefix: false,
            should_remove_setting: false,
            confirmed: false,
            bottle: None,
        };
        let (game, settings): (ShortcutGame, ShortcutSettings) = ProdPorts {
            env: &env,
            request: &request,
            leftovers: Vec::new(),
        }
        .game()
        .expect("the inputs of a stored game");
        assert_eq!(game.app_name, "s1");
        assert_eq!(game.runner, "sideload");
        assert_eq!(game.title, "Sideload One");
        assert_eq!(
            game.executable,
            // Joined a part at a time, as the rig stores it: the text holds the host's separators.
            Some(
                rig.root()
                    .join("Games")
                    .join("Side")
                    .join("run.sh")
                    .to_string_lossy()
                    .into_owned()
            )
        );
        assert!(game.can_add_steam_shortcut);
        let settings = serde_json::to_value(settings).unwrap();
        assert!(settings.is_object());
    }

    #[test]
    fn uninstall_native_the_channel_refuses_a_bad_argument_and_runs_nothing() {
        let good = || vec![json!("g1"), json!("gog"), json!(false), json!(false)];
        let with = |index: usize, value: Value| {
            let mut args = good();
            args[index] = value;
            args
        };
        let mut long = good();
        long.extend([json!(true), Value::Null, Value::Null]);
        let shown = |value: Value| [good(), vec![json!(true), value]].concat();
        let report = |found: Value| {
            shown(json!({ "contents": { "found": found, "complete": true }, "keep": false }))
        };
        for (args, path, code) in [
            (vec![], "0", "invalid_type"),
            (long, "(args)", "too_big"),
            (with(0, json!(7)), "0", "invalid_type"),
            (with(0, json!("")), "0", "too_small"),
            (with(0, json!("a".repeat(4097))), "0", "too_big"),
            (with(0, json!("../g1")), "0", "custom"),
            (with(0, json!("a\\b")), "0", "custom"),
            (with(0, json!("a\0b")), "0", "custom"),
            (with(0, json!(".")), "0", "custom"),
            (with(0, json!("..")), "0", "custom"),
            (with(1, json!("itch")), "1", "invalid_value"),
            (with(2, json!("false")), "2", "invalid_type"),
            (with(3, Value::Null), "3", "invalid_type"),
            (good()[..3].to_vec(), "3", "invalid_type"),
            ([good(), vec![json!("yes")]].concat(), "4", "invalid_type"),
            ([good(), vec![json!(1)]].concat(), "4", "invalid_type"),
            (shown(json!(true)), "5", "invalid_type"),
            (shown(json!({})), "5", "invalid_type"),
            (
                shown(json!([{ "found": [], "complete": true }])),
                "5",
                "invalid_type",
            ),
            (
                shown(json!({ "contents": [[], true] })),
                "5",
                "invalid_type",
            ),
            (
                shown(json!({ "contents": { "found": [] }, "keep": false })),
                "5",
                "custom",
            ),
            (
                shown(json!({ "contents": { "found": [], "complete": true } })),
                "5",
                "custom",
            ),
            (
                shown(json!({ "contents": { "found": [], "complete": true }, "keep": "no" })),
                "5",
                "custom",
            ),
            (
                shown(
                    json!({ "contents": { "found": [], "complete": true }, "keep": false, "name": "x" }),
                ),
                "5",
                "custom",
            ),
            (
                shown(
                    json!({ "contents": { "found": [], "complete": true, "path": "/x" }, "keep": false }),
                ),
                "5",
                "custom",
            ),
            (report(json!("drive_c/A")), "5", "custom"),
            (report(json!([7])), "5", "custom"),
            (report(json!(vec!["drive_c/A"; 51])), "5", "too_big"),
            (report(json!(["p".repeat(1025)])), "5", "too_big"),
        ] {
            let answer = tauri::async_runtime::block_on(uninstall_channel(&args, |_| async {
                panic!("a refused request ran")
            }));
            assert_eq!(
                answer,
                Err(invalid_args("uninstall", &[path], &[code])),
                "{args:?}"
            );
        }
    }

    #[test]
    fn uninstall_native_the_channel_reads_the_confirmation_and_absent_is_not_confirmed() {
        let confirmed = |fifth: Option<Value>| {
            let mut args = vec![json!("440"), json!("steam"), json!(false), json!(false)];
            args.extend(fifth);
            uninstall_channel_request(&args)
                .expect("a good request")
                .confirmed
        };
        assert!(!confirmed(None));
        assert!(confirmed(Some(json!(true))));
        assert!(!confirmed(Some(json!(false))));
        assert!(!confirmed(Some(Value::Null)));
    }

    /// quick 261231-cdj: the sixth argument is the report the box showed, and the bridge op gets it as it came.
    /// Without one it gets the empty, complete report.
    #[test]
    fn uninstall_native_the_shown_bottle_report_reaches_the_bridge_op() {
        let bridge_call = |sixth: Option<Value>| {
            let rig = Rig::new();
            *rig.shell.route_reply.lock().unwrap() =
                json!({ "route": "bridge", "bottle": "GameLibSteamBridge-440" });
            let mut args = vec![
                json!("440"),
                json!("steam"),
                json!(false),
                json!(false),
                json!(true),
            ];
            args.extend(sixth);
            let answer = tauri::async_runtime::block_on(uninstall_channel(&args, |request| {
                uninstall_with(rig.env(), request)
            }));
            assert_eq!(answer, Ok(Value::Null));
            rig.shell.called("bridge")[0]["bottle"].clone()
        };
        let report =
            json!({ "contents": { "found": ["drive_c/Games"], "complete": false }, "keep": true });
        assert_eq!(bridge_call(Some(report.clone())), report);
        let none = json!({ "contents": { "found": [], "complete": true }, "keep": false });
        for sixth in [None, Some(Value::Null)] {
            assert_eq!(bridge_call(sixth), none);
        }
    }

    /// From the renderer's arguments to the Steam route call: only a fifth `true` reaches it, and the
    /// request is otherwise the one that was sent before the argument existed.
    #[test]
    fn uninstall_native_the_steam_route_is_told_of_a_confirmation_and_of_nothing_else() {
        let route_call = |fifth: Option<Value>| {
            let rig = Rig::new();
            let mut args = vec![json!("440"), json!("steam"), json!(false), json!(false)];
            args.extend(fifth);
            let answer = tauri::async_runtime::block_on(uninstall_channel(&args, |request| {
                uninstall_with(rig.env(), request)
            }));
            assert_eq!(answer, Ok(Value::Null));
            let sent = rig.shell.called("route");
            assert_eq!(sent.len(), 1);
            sent[0].clone()
        };
        let confirmed = route_call(Some(json!(true)));
        assert_eq!(confirmed["confirmed"], true, "{confirmed}");
        for fifth in [None, Some(json!(false)), Some(Value::Null)] {
            let sent = route_call(fifth.clone());
            assert_eq!(sent["appId"], "440");
            assert!(sent.get("confirmed").is_none(), "{fifth:?}: {sent}");
        }
    }

    #[test]
    fn uninstall_native_the_channel_runs_the_body_once_and_answers_null() {
        let args = [json!("g1"), json!("legendary"), json!(true), json!(false)];
        let ran = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&ran);
        let answer =
            tauri::async_runtime::block_on(uninstall_channel(&args, move |request| async move {
                seen.lock().unwrap().push(request);
                Ok(())
            }));
        assert_eq!(answer, Ok(Value::Null));
        let ran = ran.lock().unwrap();
        assert_eq!(ran.len(), 1);
        assert_eq!(ran[0].app_name, "g1");
        assert_eq!(ran[0].runner, Runner::Legendary);
        assert!(ran[0].should_remove_prefix);
        assert!(!ran[0].should_remove_setting);

        let failed = tauri::async_runtime::block_on(uninstall_channel(&args, |_| async {
            Err(SHUTTING_DOWN.to_string())
        }));
        assert_eq!(failed, Err(SHUTTING_DOWN.to_string()));
        // Without an installed engine context the production body refuses before anything runs.
        let unready =
            tauri::async_runtime::block_on(uninstall_channel(&args, uninstall_in_process));
        assert_eq!(unready, Err(NOT_READY.to_string()));
    }

    // What interrupted moves left behind (quick 261230-l01).

    /// The rig with its Epic, GOG and Amazon games installed in folders under the temporary directory.
    fn installed_rig() -> Rig {
        let rig = Rig::with(|root| root.join("Games/GOG One").to_string_lossy().into_owned());
        let entry = |app: &str, title: &str| {
            Json::from(
                json!({ "app_name": app, "title": title, "is_installed": true,
                               "install": { "install_path": install_of(&rig, title) } }),
            )
        };
        rig.stores
            .legendary
            .library()
            .library
            .insert("l1".to_string(), entry("l1", "Epic One"));
        rig.stores
            .nile
            .library()
            .lock()
            .library
            .insert("n1".to_string(), entry("n1", "Amazon One"));
        for title in ["Epic One", "GOG One", "Amazon One"] {
            put(&install_of(&rig, title).join("game.bin"));
        }
        gog_entry(&rig, None);
        rig
    }

    fn install_of(rig: &Rig, title: &str) -> PathBuf {
        rig.root().join("Games").join(title)
    }

    fn put(file: &Path) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"x").unwrap();
    }

    /// GOG's entry for `g1`, with a cached save template when `template` names one.
    fn gog_entry(rig: &Rig, template: Option<&str>) {
        let templates: Vec<Value> = template
            .into_iter()
            .map(|location| json!({ "name": "__default", "location": location }))
            .collect();
        *rig.shell.gog_entry.lock().unwrap() = Some(json!({
            "app_name": "g1", "title": "GOG One",
            "install": { "install_path": install_of(rig, "GOG One") },
            "gog_save_location": templates
        }));
    }

    /// What an interrupted move of the game titled `title` left in `to`: the files, and its record.
    fn leftover(
        rig: &Rig,
        runner: &str,
        app_name: &str,
        title: &str,
        to: &str,
        files: &[&str],
    ) -> PathBuf {
        let to = rig.root().join(to);
        fs::create_dir_all(&to).unwrap();
        for file in files {
            put(&to.join(file));
        }
        record(rig, runner, app_name, &install_of(rig, title), &to);
        to
    }

    fn record(rig: &Rig, runner: &str, app_name: &str, from: &Path, to: &Path) {
        MoveRecord {
            app_folder: rig.root(),
            runner,
            app_name,
            from: &from.to_string_lossy(),
            to: &to.to_string_lossy(),
        }
        .write()
        .unwrap();
    }

    fn records(rig: &Rig) -> usize {
        unfinished_moves(rig.root()).len()
    }

    /// Every file under `dir`, relative to it, with `/`.
    fn files_under(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(folder) = pending.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let relative = path.strip_prefix(dir).unwrap();
                    out.push(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        out.sort();
        out
    }

    /// The reasons of the leftover notices, each of which says the folder stayed.
    fn leftover_notices(rig: &Rig) -> Vec<String> {
        rig.pushed("removalRefusedNotice")
            .iter()
            .inspect(|notice| assert_eq!(notice["kind"], "remove-move-leftover"))
            .map(|notice| notice["reason"].as_str().unwrap().to_string())
            .collect()
    }

    /// The store's own uninstall takes the whole install folder, as GOG's does.
    fn store_takes(rig: &Rig, folder: PathBuf) {
        rig.on_store_op(move || fs::remove_dir_all(folder).unwrap());
    }

    const GOG_FILES: [&str; 4] = [
        "Saves/slot1.sav",
        "profiles/me/save.dat",
        "data/a.bin",
        "profiles/readme.txt",
    ];

    #[test]
    fn uninstall_native_gog_leftovers_keep_the_save_folders_and_nothing_else() {
        for (remove_settings, saves_still_installed) in
            [(false, true), (true, true), (false, false)]
        {
            let rig = installed_rig();
            let install = install_of(&rig, "GOG One");
            gog_entry(&rig, Some("<?INSTALL?>/Saves"));
            rig.settings(
                "g1",
                json!({ "gogSaves": [{ "name": "mine", "location": install.join("profiles/me") }] }),
            );
            if saves_still_installed {
                put(&install.join("Saves/slot1.sav"));
                put(&install.join("profiles/me/save.dat"));
            }
            let left = leftover(&rig, "gog", "g1", "GOG One", "other/GOG One", &GOG_FILES);
            store_takes(&rig, install);

            rig.run(Runner::Gog, "g1", false, remove_settings);

            let case = (remove_settings, saves_still_installed);
            assert_eq!(
                files_under(&left),
                ["Saves/slot1.sav", "profiles/me/save.dat"],
                "{case:?}"
            );
            assert!(!left.join("data").exists(), "{case:?}");
            assert_eq!(leftover_notices(&rig), Vec::<String>::new(), "{case:?}");
            assert_eq!(rig.statuses(), ["uninstalling", "done"], "{case:?}");
            assert_eq!(records(&rig), 0, "{case:?}");
            assert_eq!(
                rig.root().join("GamesConfig/g1.json").exists(),
                !remove_settings
            );
        }
    }

    #[test]
    fn uninstall_native_a_gog_leftover_with_no_save_folder_in_it_goes_whole() {
        for template in [None, Some("<?INSTALL?>/NeverMade")] {
            let rig = installed_rig();
            gog_entry(&rig, template);
            let left = leftover(&rig, "gog", "g1", "GOG One", "other/GOG One", &GOG_FILES);
            store_takes(&rig, install_of(&rig, "GOG One"));

            rig.run(Runner::Gog, "g1", false, false);

            assert!(!left.exists(), "{template:?}");
            assert_eq!(leftover_notices(&rig), Vec::<String>::new());
            assert_eq!(records(&rig), 0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_native_a_leftover_with_a_save_behind_a_locked_folder_is_not_touched() {
        use std::os::unix::fs::PermissionsExt;
        for mode in [0o000, 0o100] {
            let rig = installed_rig();
            let install = install_of(&rig, "GOG One");
            rig.settings(
                "g1",
                json!({ "gogSaves": [{ "name": "mine", "location": install.join("profiles/me") }] }),
            );
            let left = leftover(&rig, "gog", "g1", "GOG One", "other/GOG One", &GOG_FILES);
            let before = files_under(&left);
            let locked = left.join("profiles");
            fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
            store_takes(&rig, install);

            rig.run(Runner::Gog, "g1", false, false);

            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(files_under(&left), before, "{mode:o}");
            assert_eq!(leftover_notices(&rig), ["canonicalize-failed"], "{mode:o}");
            assert_eq!(rig.statuses(), ["uninstalling", "done"]);
            assert_eq!(records(&rig), 0);
        }
    }

    #[test]
    fn uninstall_native_a_record_that_names_the_install_folder_leaves_it_to_the_store() {
        let rig = installed_rig();
        let install = install_of(&rig, "GOG One");
        record(&rig, "gog", "g1", &rig.root().join("was/GOG One"), &install);

        rig.run(Runner::Gog, "g1", false, false);

        assert_eq!(files_under(&install), ["game.bin"]);
        assert_eq!(leftover_notices(&rig), Vec::<String>::new());
        assert_eq!(records(&rig), 0);
    }

    #[test]
    fn uninstall_native_an_epic_leftover_keeps_the_configured_save_path() {
        let rig = installed_rig();
        let install = install_of(&rig, "Epic One");
        rig.settings("l1", json!({ "savesPath": install.join("Saves") }));
        put(&install.join("Saves/slot1.sav"));
        let left = leftover(
            &rig,
            "legendary",
            "l1",
            "Epic One",
            "other/Epic One",
            &GOG_FILES,
        );
        store_takes(&rig, install);

        rig.run(Runner::Legendary, "l1", false, false);

        assert_eq!(files_under(&left), ["Saves/slot1.sav"]);
        assert_eq!(leftover_notices(&rig), Vec::<String>::new());
        assert_eq!(records(&rig), 0);
    }

    #[test]
    fn uninstall_native_an_epic_save_path_that_is_the_install_folder_keeps_the_whole_leftover() {
        let rig = installed_rig();
        let install = install_of(&rig, "Epic One");
        rig.settings("l1", json!({ "savesPath": install }));
        let left = leftover(
            &rig,
            "legendary",
            "l1",
            "Epic One",
            "other/Epic One",
            &GOG_FILES,
        );
        let before = files_under(&left);

        rig.run(Runner::Legendary, "l1", false, false);

        assert_eq!(files_under(&left), before);
        assert_eq!(leftover_notices(&rig), ["canonicalize-failed"]);
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert_eq!(records(&rig), 0);
    }

    #[test]
    fn uninstall_native_an_epic_save_path_outside_the_install_folder_changes_nothing() {
        let rig = installed_rig();
        let outside = rig.root().join("home/Documents/Epic Saves");
        put(&outside.join("slot1.sav"));
        rig.settings("l1", json!({ "savesPath": outside }));
        let left = leftover(
            &rig,
            "legendary",
            "l1",
            "Epic One",
            "other/Epic One",
            &GOG_FILES,
        );

        rig.run(Runner::Legendary, "l1", false, false);

        assert!(!left.exists());
        assert_eq!(files_under(&outside), ["slot1.sav"]);
        assert_eq!(records(&rig), 0);
    }

    #[test]
    fn uninstall_native_every_leftover_of_the_game_goes_and_no_other_games() {
        let rig = installed_rig();
        let outer = leftover(&rig, "legendary", "l1", "Epic One", "other", &["a.bin"]);
        // One move was picked into what another had left.
        let inner = leftover(
            &rig,
            "legendary",
            "l1",
            "Epic One",
            "other/sub/Epic One",
            &["b.bin"],
        );
        let second = leftover(
            &rig,
            "legendary",
            "l1",
            "Epic One",
            "more/Epic One",
            &["c.bin"],
        );
        let theirs = leftover(
            &rig,
            "nile",
            "n1",
            "Amazon One",
            "third/Amazon One",
            &["d.bin"],
        );

        rig.run(Runner::Legendary, "l1", false, false);

        for gone in [&outer, &inner, &second] {
            assert!(!gone.exists(), "{gone:?}");
        }
        assert_eq!(files_under(&theirs), ["d.bin"]);
        assert_eq!(leftover_notices(&rig), Vec::<String>::new());
        let held = unfinished_moves(rig.root());
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].app_name, "n1");
    }

    #[test]
    fn uninstall_native_an_uninstall_that_did_not_happen_keeps_the_leftover_and_its_record() {
        for reply in [
            json!({ "stdout": "", "stderr": "", "error": "failed" }),
            json!({ "stdout": "", "stderr": "", "refused": true }),
        ] {
            let rig = installed_rig();
            let left = leftover(&rig, "nile", "n1", "Amazon One", "other/Amazon One", &["a"]);
            *rig.shell.store_reply.lock().unwrap() = reply.clone();

            rig.run(Runner::Nile, "n1", false, false);

            assert_eq!(files_under(&left), ["a"], "{reply}");
            assert_eq!(records(&rig), 1, "{reply}");
        }
    }

    #[test]
    fn uninstall_native_a_leftover_in_another_games_folder_stays_and_the_record_goes() {
        let rig = installed_rig();
        // The sideloaded game is installed in `Games/Side`.
        let left = leftover(&rig, "nile", "n1", "Amazon One", "Games/Side/old", &["a"]);

        rig.run(Runner::Nile, "n1", false, false);

        assert_eq!(files_under(&left), ["a"]);
        assert_eq!(leftover_notices(&rig), ["inside-known-install"]);
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert_eq!(records(&rig), 0);
    }

    #[test]
    fn uninstall_native_an_unreadable_census_deletes_no_leftover() {
        let mut rig = installed_rig();
        rig.hole = true;
        let left = leftover(&rig, "nile", "n1", "Amazon One", "other/Amazon One", &["a"]);

        rig.run(Runner::Nile, "n1", false, false);

        assert_eq!(files_under(&left), ["a"]);
        assert_eq!(leftover_notices(&rig), ["known-installs-unreadable"]);
        assert_eq!(rig.statuses(), ["uninstalling", "done"]);
        assert_eq!(records(&rig), 0);
    }

    #[test]
    fn uninstall_native_a_leftover_that_is_gone_only_loses_its_record() {
        let rig = installed_rig();
        fs::create_dir_all(rig.root().join("other")).unwrap();
        record(
            &rig,
            "nile",
            "n1",
            &install_of(&rig, "Amazon One"),
            &rig.root().join("other/Amazon One"),
        );

        rig.run(Runner::Nile, "n1", false, false);

        assert_eq!(leftover_notices(&rig), Vec::<String>::new());
        assert_eq!(records(&rig), 0);
    }

    #[test]
    fn uninstall_native_without_an_install_folder_no_leftover_is_deleted() {
        let rig = installed_rig();
        let left = leftover(&rig, "nile", "n1", "Amazon One", "other/Amazon One", &["a"]);
        rig.stores.nile.library().lock().library.insert(
            "n1".to_string(),
            Json::from(
                json!({ "app_name": "n1", "title": "Amazon One", "is_installed": true,
                               "install": {} }),
            ),
        );

        rig.run(Runner::Nile, "n1", false, false);

        assert_eq!(files_under(&left), ["a"]);
        // A word the notice does not know.
        assert_eq!(leftover_notices(&rig), ["bad-reply"]);
        assert_eq!(records(&rig), 0);
    }
}
