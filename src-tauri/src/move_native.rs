//! The production Rust move (98.2-19, ROADMAP 98.2 SC3): `gamelib_app::move_game` over the shell's ports.
//!
//! One body, [`move_with`], runs the whole move for every runner: the claim of the game in the shell's in-flight set
//! (shared with the uninstall; a game already taken answers `BUSY`), the settings barrier, then one plain thread holding
//! the claim and a `Shutdown` registrant until the body returns, which pushes the statuses, the dialog and the
//! notifications itself. Every input a destructive step reads comes in through [`MoveEnv`] (the app folder, the user
//! home, the census, the settings context), and every call into the rest of the shell goes through [`MoveShell`], so a
//! test runs the whole thing over a temporary directory. [`move_in_process`] builds the env from the running app.
//!
//! - A store's move op gets the census `safety_dispatch::inject_census_over` builds, before the
//!   crate reads it, and the protected roots of the env's app paths and settings. The op's crate copies and deletes.
//! - A Steam move is Steam's: the request goes through the bundled helper, a quit while it runs sends
//!   `steaminstall_cancel`, and a move Steam settles is followed by the in-process install-state reconcile (98.2-17).
//!
//! The same env answers what an interrupted move left behind (quick 261230-l01): [`interrupted_moves_with`] lists this
//! game's unfinished moves for the Install tab, and [`delete_leftover_with`] deletes one of them, shaped as a move: it
//! holds the same claim and registrant and reads `moving` while it runs, because it may copy files back first.
//!
//! The move's log lines are the TypeScript's, which name the destination as `gamelib.log` always did; the shell adds no
//! line of its own that names a path or a title.

use super::*;

use std::path::PathBuf;
use std::thread;

use gamelib_app::files::Flavour;
use gamelib_app::import::{DialogText, Text};
use gamelib_app::move_game::steam::{MoveAnswer, MoveAppRequest, SteamMovePorts};
use gamelib_app::move_game::{move_game, MoveLevel, MoveLine, MovePorts, MoveRequest};
use gamelib_app::uninstall::{Runner, StatusUpdate};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::config::{global_settings_merged, SettingsFacts};
use gamelib_engine::ctx::EngineCtx;
use gamelib_launch::move_install::resume_folder;
use gamelib_launch::move_leftover::{
    leftover_state, remove_leftover, LeftoverGuard, LeftoverRemoval, LeftoverState,
};
use gamelib_launch::move_record::{unfinished_moves, HeldMove};
use gamelib_log::Prefix;
use gamelib_safety::wire::Known;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::game_in_flight::GamesInFlight;
use crate::game_native::{parse_get_game_info, ProdReads, RunnerReads};
use crate::in_app_dialog::{DialogFrame, RaisePolicy};
use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::safety_dispatch::{census_all, inject_census_over, CensusStores};
use crate::safety_native::protected_roots_from;
use crate::settings_native::settings_barrier;
use crate::sideload_dispatch::{non_empty_text, short_text};
use crate::uninstall_native::{CensusProvider, InstalledStores};

/// The registrant one move holds from before its thread starts until the body returns.
pub(crate) const REGISTRANT: &str = "app-move";

/// What a move answers when the engine context is not installed yet.
const NOT_READY: &str = "moveInstall:not-ready";

/// What a move answers once exit has begun: no store move starts then.
const SHUTTING_DOWN: &str = "moveInstall:shutting-down";

/// A store's move whose census could not be put into it: it does not run.
const NO_CENSUS: &str = "moveInstall:no-census";

/// What a move answers while another move or uninstall of the same game runs. It does not start, and the text names no
/// path and no title.
const BUSY: &str = "moveInstall:busy";

/// What a move calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls and reaches nothing
/// outside its temporary directory.
pub(crate) trait MoveShell: Send + Sync {
    /// The runner's library entry for the game, `None` for one it lacks.
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value>;
    /// The store's `<runner>_move_install` op.
    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
    /// `steampoll_acf_read_update` of the game's native manifest.
    fn acf_read_update(&self, app_id: &str) -> Result<Value, String>;
    /// `steampoll_read_running_app_id`, asked about `app_id`: the answer when it is among the games running.
    fn running_app_id(&self, app_id: &str) -> Result<Value, String>;
    /// `steaminstall_library_targets`.
    fn library_targets(&self) -> Result<Value, String>;
    /// `steaminstall_helper_request`; it blocks until Steam's move settles or the request is cancelled.
    fn helper_request(&self, args: &[Value]) -> Result<Value, String>;
    /// `steaminstall_cancel`.
    fn cancel_helper(&self, args: &[Value]) -> Result<Value, String>;
    /// The install-state reconcile. Blocking, from a plain thread.
    fn reconcile(&self);
    /// Shows an OS notification.
    fn notify(&self, title: &str, body: &str);
    /// Brings the main window forward.
    fn raise_window(&self);
}

/// Everything a move reads before anything is moved, and the sinks it answers through.
pub(crate) struct MoveEnv {
    /// The app folder, a protected root.
    pub(crate) app_folder: PathBuf,
    /// The user's home, a protected root, and where the bridge bottles are.
    pub(crate) user_home: PathBuf,
    /// The removal census.
    pub(crate) census: Arc<dyn CensusProvider>,
    /// The settings context: the settings the protected roots come from, and the dialog catalogue.
    pub(crate) engine: Arc<EngineCtx>,
    /// The process facts the global settings are merged with.
    pub(crate) facts: SettingsFacts,
    /// The renderer push.
    pub(crate) emitter: Arc<dyn FrontendEmitter>,
    /// Every other call into the shell.
    pub(crate) shell: Arc<dyn MoveShell>,
    /// Whether the host is a Mac, the one host Steam games move on.
    pub(crate) mac: bool,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held, and whose token cancels a Steam request: `global()` in the app.
    pub(crate) shutdown: Shutdown,
    /// The games with a move or uninstall running: `GamesInFlight::global()` in the app, shared with the uninstall.
    pub(crate) in_flight: GamesInFlight,
}

impl MoveEnv {
    /// The env over the running app.
    fn production(engine: Arc<EngineCtx>, native: Option<Arc<NativeCtx>>) -> MoveEnv {
        MoveEnv {
            app_folder: engine.paths.app_folder.clone(),
            user_home: engine.paths.user_home.clone(),
            census: Arc::new(InstalledStores),
            facts: crate::settings_native::boot_facts(),
            emitter: Arc::clone(&engine.emitter),
            shell: Arc::new(ProdShell {
                engine: Arc::clone(&engine),
                host: native.as_ref().map(|native| Arc::clone(&native.host)),
            }),
            mac: cfg!(target_os = "macos"),
            engine,
            native,
            shutdown: gamelib_core::shutdown::global().clone(),
            in_flight: GamesInFlight::global(),
        }
    }

    /// The protected roots from the app paths and the settings, never from a game or a folder a move names.
    fn protected_roots(&self) -> Vec<String> {
        protected_roots_from(
            &self.user_home,
            &self.app_folder,
            Some(&Value::Object(global_settings_merged(
                &self.engine,
                &self.facts,
            ))),
        )
    }

    /// Every installed game, none left out; `None` when the stores were not reached or one could not be read.
    fn census_all(&self) -> Option<Vec<Known>> {
        let mut out = None;
        self.census.with_stores(&mut |stores: &CensusStores<'_>| {
            out = census_all(stores);
        });
        out
    }

    /// `op`'s arguments with the census of the other installs in them; `None` when the stores were not reached.
    fn with_census(&self, op: &str, args: &[Value]) -> Option<Vec<Value>> {
        let mut out = None;
        self.census.with_stores(&mut |stores: &CensusStores<'_>| {
            out = inject_census_over(stores, op, args);
        });
        out
    }
}

/// The install path a library entry records.
pub(crate) fn install_path_of(entry: &Value) -> Option<String> {
    entry
        .get("install")?
        .get("install_path")?
        .as_str()
        .map(str::to_string)
}

/// `MovePorts` for one game over one env.
struct ProdPorts<'a> {
    env: &'a MoveEnv,
    request: &'a MoveRequest,
}

impl ProdPorts<'_> {
    fn entry(&self) -> Option<Value> {
        self.env
            .shell
            .library_entry(self.request.runner.as_str(), &self.request.app_name)
    }
}

impl MovePorts for ProdPorts<'_> {
    fn exiting(&self) -> bool {
        self.env.shutdown.token().is_cancelled()
    }

    fn flavour(&self) -> Flavour {
        if cfg!(windows) {
            Flavour::Win32
        } else {
            Flavour::Posix
        }
    }

    fn title(&self) -> String {
        self.entry()
            .as_ref()
            .and_then(|entry| entry.get("title"))
            .and_then(Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(&self.request.app_name)
            .to_string()
    }

    fn protected_roots(&self) -> Vec<String> {
        self.env.protected_roots()
    }

    fn send_status(&self, update: &StatusUpdate) {
        self.env
            .emitter
            .emit("gameStatusUpdate", vec![json!(update)]);
    }

    fn notify(&self, title: &str, body: &Text) {
        let body = self
            .env
            .engine
            .i18n
            .t_unescaped(body.key, body.default, &Map::new());
        self.env.shell.notify(title, &body);
    }

    fn show_dialog(&self, dialog: &DialogText, error: Option<&str>) {
        let mut params = Map::new();
        params.insert("error".to_string(), json!(error.unwrap_or_default()));
        // `t`, not `t_unescaped`: an ERROR frame is HTML-decoded by the renderer.
        let text = |text: Text| self.env.engine.i18n.t(text.key, text.default, &params);
        let frame = DialogFrame::new(&text(dialog.title), &text(dialog.message), "ERROR");
        // The shared rule: the window is raised only when GameLib hid it (the TS `raiseMainWindowForInAppDialog`).
        in_app_dialog::show(
            self.env.emitter.as_ref(),
            &frame,
            RaisePolicy::IfHiddenByGameLib,
            &|| self.env.shell.raise_window(),
        );
    }

    fn log(&self, line: &MoveLine) {
        let level = match line.level {
            MoveLevel::Error => gamelib_log::Level::Error,
            MoveLevel::Warning => gamelib_log::Level::Warning,
            MoveLevel::Info => gamelib_log::Level::Info,
        };
        let prefix = if self.request.runner == Runner::Steam {
            Prefix::Steam
        } else {
            Prefix::Backend
        };
        gamelib_log::log(prefix, level, &line.message);
    }

    /// The census and, for Epic (whose arguments the orchestration builds without them), the protected roots go in here.
    fn run_move(&self, op: &'static str, args: Vec<Value>) -> Result<Value, String> {
        // T-98.2-41: an op that deletes under the census guard gets the census here, as its `rustInvoke` arm would.
        let mut args = self
            .env
            .with_census(op, &args)
            .ok_or_else(|| NO_CENSUS.to_string())?;
        if op == "legendary_move_install" {
            if let Some(first) = args.first_mut().and_then(Value::as_object_mut) {
                first.insert("protectedRoots".to_string(), json!(self.protected_roots()));
            }
        }
        self.env.shell.run_store_op(op, &args)
    }
}

impl SteamMovePorts for ProdPorts<'_> {
    fn is_mac(&self) -> bool {
        self.env.mac
    }

    fn bridge_install(&self) -> bool {
        gamelib_steaminstall::bridge_facts::find_bridge_install_bottle(
            &self.env.user_home,
            &self.request.app_name,
        )
        .is_some()
    }

    fn acf_listed(&self) -> bool {
        self.env
            .shell
            .acf_read_update(&self.request.app_name)
            .is_ok_and(|fields| !fields.is_null())
    }

    fn running_app_id(&self) -> u64 {
        self.env
            .shell
            .running_app_id(&self.request.app_name)
            .ok()
            .and_then(|app_id| app_id.as_u64())
            .unwrap_or(0)
    }

    fn library_targets(&self) -> Result<Value, String> {
        self.env.shell.library_targets()
    }

    fn install_path(&self) -> Option<String> {
        install_path_of(&self.entry()?)
    }

    fn begin_request(&self) -> Result<(), String> {
        if self.env.shutdown.token().is_cancelled() {
            return Err(SHUTTING_DOWN.to_string());
        }
        Ok(())
    }

    /// The request runs on this thread. A second one waits for the quit's token and sends the cancel while it runs; it is
    /// woken and joined when the request ends, however it ends.
    fn request_move(&self, request: &MoveAppRequest) -> MoveAnswer {
        let shell = &self.env.shell;
        let cancel = [json!({ "appId": self.request.app_name })];
        let quit = self.env.shutdown.token();
        // Cancelled by the quit, or by the end of the request.
        let wake = quit.child_token();
        let reply = thread::scope(|scope| {
            let _ended = wake.clone().drop_guard();
            let (woken, quitting) = (wake.clone(), quit.clone());
            scope.spawn(move || {
                tauri::async_runtime::block_on(woken.cancelled());
                if quitting.is_cancelled() && shell.cancel_helper(&cancel).is_err() {
                    shell_log("move: the Steam request could not be cancelled");
                }
            });
            shell.helper_request(&[json!(request)])
        });
        MoveAnswer {
            reply,
            cancelled: quit.is_cancelled(),
        }
    }

    fn reconcile(&self) {
        self.env.shell.reconcile();
    }
}

// ---------------------------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------------------------

/// One move over `env`: first the game is claimed in the shell's in-flight set, shared with the uninstall (`BUSY` if a
/// move or uninstall of it already runs), then the settings barrier, then the whole orchestration on a plain thread (the
/// store ops and the reconcile drive the runtime themselves) holding the claim and a registrant until it returns. `Err`
/// is a rejected path, a game already taken, a move that was not started, or a body that did not finish.
pub(crate) async fn move_with(env: MoveEnv, request: MoveRequest) -> Result<(), String> {
    let Some(claim) = env.in_flight.claim(request.runner, &request.app_name) else {
        shell_log("move: refused, the game has a move or uninstall running");
        return Err(BUSY.to_string());
    };
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("moveInstall", move || {
        let _held = (registrant, claim);
        move_game(
            &request,
            &ProdPorts {
                env: &env,
                request: &request,
            },
        )
    })
    .await?
}

// ---------------------------------------------------------------------------------------------
// What an interrupted move left behind
// ---------------------------------------------------------------------------------------------

/// One unfinished move of a game, as the Install tab shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InterruptedMove {
    /// Names the record to `deleteMoveLeftover`; the renderer never sends a folder to delete.
    id: String,
    /// The folder the move left behind.
    folder: String,
    /// The folder `moveInstall` is asked to move into to go on, `None` when the move cannot go on from where the game
    /// is now.
    resume_into: Option<String>,
}

/// The stores whose movers write records: a Steam game is moved by the Steam client, and a sideloaded one not at all.
pub(crate) fn writes_move_records(runner: Runner) -> bool {
    matches!(runner, Runner::Legendary | Runner::Gog | Runner::Nile)
}

/// Where the game is installed now, `None` when its library entry names no folder.
fn installed_at(env: &MoveEnv, runner: Runner, app_name: &str) -> Option<String> {
    let entry = env.shell.library_entry(runner.as_str(), app_name)?;
    install_path_of(&entry).filter(|path| !path.is_empty())
}

/// This game's own unfinished moves; none for a store whose movers write no record.
fn held_moves(env: &MoveEnv, runner: Runner, app_name: &str) -> Vec<HeldMove> {
    if !writes_move_records(runner) {
        return Vec::new();
    }
    let mut held = unfinished_moves(&env.app_folder);
    held.retain(|held| held.runner == runner.as_str() && held.app_name == app_name);
    held
}

/// The leftovers of this game's interrupted moves. It does not look at the claim, which a move holds until after its
/// `done` status: a list that answered nothing then would hide the line right after a failed move.
///
/// The record of a leftover that is gone is removed, and only under a fresh claim: a move that runs writes its record
/// before its destination exists.
pub(crate) fn interrupted_moves_with(
    env: &MoveEnv,
    runner: Runner,
    app_name: &str,
) -> Vec<InterruptedMove> {
    let Some(install) = installed_at(env, runner, app_name) else {
        return Vec::new();
    };
    held_moves(env, runner, app_name)
        .into_iter()
        .filter_map(|held| match leftover_state(&held, Some(&install)) {
            LeftoverState::There => Some(InterruptedMove {
                resume_into: (held.from == install)
                    .then(|| resume_folder(cfg!(windows), &held.from, &held.to))
                    .flatten(),
                folder: held.to,
                id: held.id,
            }),
            LeftoverState::Gone => {
                if let Some(_claim) = env.in_flight.claim(runner, app_name) {
                    // Looked at again under the claim: a move may have filled it since.
                    if leftover_state(&held, Some(&install)) == LeftoverState::Gone {
                        held.record(&env.app_folder).clear();
                    }
                }
                None
            }
            LeftoverState::Hidden => None,
        })
        .collect()
}

/// What the list answers when the engine context is not installed yet.
const LIST_NOT_READY: &str = "getInterruptedMoves:not-ready";

/// `getInterruptedMoves`: the Install tab's read of this game's unfinished moves. It takes no registrant: it starts
/// nothing that must end before exit.
pub(crate) fn get_interrupted_moves(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, word) = parse_get_game_info(&args)
            .map_err(|(path, code)| invalid_args("getInterruptedMoves", &[path], &[code]))?;
        let engine = engine_dispatch::engine_ctx()
            .cloned()
            .ok_or_else(|| LIST_NOT_READY.to_string())?;
        let env = MoveEnv::production(engine, NATIVE.get().cloned());
        // A plain thread: the library read blocks on the runtime.
        let moves = on_plain_thread("getInterruptedMoves", move || {
            Runner::parse(word)
                .map(|runner| interrupted_moves_with(&env, runner, &app_name))
                .unwrap_or_default()
        })
        .await?;
        Ok(json!(moves))
    })
}

/// Deletes the leftover `id` of this game, shaped as [`move_with`] (D-02, D-04): the claim (`BUSY`), the settings
/// barrier, the move's registrant, so a quit asks about it as it does for a move, and one plain thread holding both.
/// `true` when the leftover is no longer there.
pub(crate) async fn delete_leftover_with(
    env: MoveEnv,
    runner: Runner,
    app_name: String,
    id: String,
) -> Result<bool, String> {
    let Some(claim) = env.in_flight.claim(runner, &app_name) else {
        shell_log("move: refused, the game has a move or uninstall running");
        return Err(BUSY.to_string());
    };
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("deleteMoveLeftover", move || {
        let _held = (registrant, claim);
        delete_held_leftover(&env, runner, &app_name, &id)
    })
    .await
}

/// The body of [`delete_leftover_with`], under its claim. It reads `moving` from before the first file is copied back
/// until the folder is gone, which every other action on the game already waits for. The id is looked up among this
/// game's own records, and the folder to delete comes from the record alone.
fn delete_held_leftover(env: &MoveEnv, runner: Runner, app_name: &str, id: &str) -> bool {
    let status = |status: &'static str| {
        let update = StatusUpdate {
            app_name: app_name.to_string(),
            runner: runner.as_str(),
            status,
        };
        env.emitter.emit("gameStatusUpdate", vec![json!(update)]);
    };
    status("moving");
    let held = held_moves(env, runner, app_name)
        .into_iter()
        .find(|held| held.id == id);
    let gone = held.is_none_or(|held| {
        let outcome = match installed_at(env, runner, app_name) {
            // Without the install folder there is nowhere to put back what only the leftover holds.
            None => LeftoverRemoval::Refused("no-install-path".to_string()),
            Some(install) => {
                let guard = LeftoverGuard {
                    install_path: Some(install),
                    known_installs: env.census_all(),
                    protected_roots: env.protected_roots(),
                    entries: None,
                };
                let quit = env.shutdown.token();
                remove_leftover(&env.app_folder, &held, &guard, &|| quit.is_cancelled())
            }
        };
        match outcome {
            LeftoverRemoval::Removed | LeftoverRemoval::Gone => {
                held.record(&env.app_folder).clear();
                true
            }
            LeftoverRemoval::Refused(reason) => {
                shell_log(&leftover_line("refused", &reason));
                false
            }
            LeftoverRemoval::Failed(reason) => {
                shell_log(&leftover_line("failed", &reason));
                false
            }
        }
    });
    status("done");
    gone
}

/// The log line for a leftover that stayed: the outcome and the check, no path and no title.
pub(crate) fn leftover_line(outcome: &str, reason: &str) -> String {
    format!("[safety] move-leftover {outcome}: {reason}")
}

/// The arguments of `deleteMoveLeftover`: the game as `getInterruptedMoves` takes it, and the record's id.
fn delete_leftover_request(args: &[Value]) -> Result<(String, Runner, String), Rejection> {
    if args.len() > 3 {
        return Err(("(args)", "too_big"));
    }
    let (app_name, word) = parse_get_game_info(&args[..args.len().min(2)])?;
    let runner = Runner::parse(word).ok_or(("1", "invalid_value"))?;
    let is_id = |id: &str| {
        id.len() == 12
            && id
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    };
    match args.get(2) {
        Some(Value::String(id)) if is_id(id) => Ok((app_name, runner, id.clone())),
        Some(Value::String(_)) => Err(("2", "invalid_format")),
        _ => Err(("2", "invalid_type")),
    }
}

/// `deleteMoveLeftover`: the Install tab's "Delete leftover", after its confirmation.
pub(crate) fn delete_move_leftover(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (app_name, runner, id) = delete_leftover_request(&args)
            .map_err(|(path, code)| invalid_args("deleteMoveLeftover", &[path], &[code]))?;
        let engine = engine_dispatch::engine_ctx()
            .cloned()
            .ok_or_else(|| DELETE_NOT_READY.to_string())?;
        let env = MoveEnv::production(engine, NATIVE.get().cloned());
        delete_leftover_with(env, runner, app_name, id)
            .await
            .map(Value::Bool)
    })
}

/// What a delete answers when the engine context is not installed yet.
const DELETE_NOT_READY: &str = "deleteMoveLeftover:not-ready";

/// The native context the boot built, for a caller that has none of its own.
static NATIVE: OnceLock<Arc<NativeCtx>> = OnceLock::new();

/// Keeps the native context for [`move_in_process`]. Called once from `run_setup`; a second call is ignored.
pub(crate) fn install(native: Arc<NativeCtx>) {
    let _ = NATIVE.set(native);
}

/// [`move_with`] over the running app.
pub(crate) async fn move_in_process(request: MoveRequest) -> Result<(), String> {
    let engine = engine_dispatch::engine_ctx()
        .cloned()
        .ok_or_else(|| NOT_READY.to_string())?;
    move_with(MoveEnv::production(engine, NATIVE.get().cloned()), request).await
}

// ---------------------------------------------------------------------------------------------
// The renderer channel
// ---------------------------------------------------------------------------------------------

/// The path and code of an argument the `moveInstall` channel refuses.
type Rejection = (&'static str, &'static str);

/// The members of the renderer's `moveInstall` object; any other is refused.
const MEMBERS: [&str; 3] = ["appName", "path", "runner"];

/// Decodes the one object of `moveInstall`, strictly: a non-empty `appName` and a `path`, each of at most 4096
/// characters, and one of the five runners. `path` is deliberately not checked for shape here: the body refuses it with
/// a dialog and the `done` status (T-34.6-31).
fn move_channel_request(args: &[Value]) -> Result<MoveRequest, Rejection> {
    let object = match args {
        [Value::Object(object)] => object,
        [] | [_] => return Err(("0", "invalid_type")),
        _ => return Err(("(args)", "too_big")),
    };
    if object.keys().any(|key| !MEMBERS.contains(&key.as_str())) {
        return Err(("0", "unrecognized_keys"));
    }
    let app_name = match object.get("appName") {
        Some(value @ Value::String(name)) if non_empty_text(value) => name.clone(),
        Some(Value::String(name)) if name.is_empty() => return Err(("0.appName", "too_small")),
        Some(Value::String(_)) => return Err(("0.appName", "too_big")),
        _ => return Err(("0.appName", "invalid_type")),
    };
    let path = match object.get("path") {
        Some(value @ Value::String(path)) if short_text(value) => path.clone(),
        Some(Value::String(_)) => return Err(("0.path", "too_big")),
        _ => return Err(("0.path", "invalid_type")),
    };
    let runner = match object.get("runner").and_then(Value::as_str) {
        Some("gog") => Runner::Gog,
        Some("legendary") => Runner::Legendary,
        Some("nile") => Runner::Nile,
        Some("sideload") => Runner::Sideload,
        Some("steam") => Runner::Steam,
        _ => return Err(("0.runner", "invalid_value")),
    };
    Ok(MoveRequest {
        app_name,
        runner,
        path,
    })
}

async fn move_channel<F>(
    args: &[Value],
    run: impl FnOnce(MoveRequest) -> F,
) -> Result<Value, String>
where
    F: std::future::Future<Output = Result<(), String>>,
{
    let request = move_channel_request(args)
        .map_err(|(path, code)| invalid_args("moveInstall", &[path], &[code]))?;
    run(request).await?;
    Ok(Value::Null)
}

/// `moveInstall`: the renderer's Move (98.2-20). It resolves once the whole move has run; a rejected path rejects.
pub(crate) fn move_install(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { move_channel(&args, move_in_process).await })
}

// ---------------------------------------------------------------------------------------------
// The production shell
// ---------------------------------------------------------------------------------------------

/// The shell's own bodies, called in process. Every method here runs on a plain thread of the move's.
struct ProdShell {
    engine: Arc<EngineCtx>,
    host: Option<Arc<dyn NativeHost>>,
}

impl MoveShell for ProdShell {
    fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value> {
        tauri::async_runtime::block_on(ProdReads.library_entry(runner, app_name))
            .ok()
            .flatten()
    }

    fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        match op {
            "legendary_move_install" => legendary_dispatch::rpc_legendary_op(op, args),
            "gog_move_install" => gog_dispatch::rpc_gog_op(op, args),
            "nile_move_install" => nile_dispatch::rpc_nile_op(op, args),
            _ => Err(NOT_READY.to_string()),
        }
    }

    fn acf_read_update(&self, app_id: &str) -> Result<Value, String> {
        let roots = crate::steamlaunch_dispatch::poll_roots_in_process(app_id)
            .ok_or_else(|| NOT_READY.to_string())?;
        steampoll_dispatch::rpc_steampoll_acf_read_update(&[
            json!({ "roots": roots, "appId": app_id, "source": "native" }),
        ])
    }

    fn running_app_id(&self, app_id: &str) -> Result<Value, String> {
        steampoll_dispatch::rpc_steampoll_read_running_app_id(&[
            json!({ "strict": false, "appId": app_id }),
        ])
    }

    fn library_targets(&self) -> Result<Value, String> {
        crate::steaminstall_dispatch::rpc_steaminstall_library_targets(&[])
    }

    fn helper_request(&self, args: &[Value]) -> Result<Value, String> {
        crate::steaminstall_dispatch::rpc_steaminstall_helper_request(args)
    }

    fn cancel_helper(&self, args: &[Value]) -> Result<Value, String> {
        crate::steaminstall_dispatch::rpc_steaminstall_cancel(args)
    }

    fn reconcile(&self) {
        steam_reconcile::refresh_install_state_in_process();
    }

    fn notify(&self, title: &str, body: &str) {
        match (&self.host, &self.engine.ui) {
            // The `notify` send's own body: skipped in Steam Deck game mode, delivered off this thread.
            (Some(host), _) => {
                if app_shell_native::run_notify(host, title.to_string(), body.to_string()).is_err()
                {
                    shell_log("move: the notification could not be shown");
                }
            }
            (None, Some(ui)) => ui.notify(title, body),
            (None, None) => {}
        }
    }

    fn raise_window(&self) {
        if let Some(ui) = &self.engine.ui {
            ui.raise_main_window();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat_native::LibraryLists;
    use crate::legendary_dispatch::tests::launch_over;
    use crate::safety_dispatch::census_over;
    use crate::safety_dispatch::tests::{five_stores, Stores};
    use crate::uninstall_native::tests::Rig as UninstallRig;
    use crate::uninstall_native::uninstall_with;
    use gamelib_app::uninstall::UninstallRequest;
    use gamelib_launch::move_record::MoveRecord;
    use gamelib_launch::runner::RunnerName;
    use gamelib_testutil::FakeHome;
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    use std::sync::mpsc;
    use std::sync::Mutex;
    use std::time::Duration;

    /// The fixtures' Steam game.
    #[cfg(unix)]
    const STEAM_APP: &str = "440";

    /// Keeps every renderer push.
    #[derive(Default)]
    struct Frames(Mutex<Vec<(String, Value)>>);

    impl FrontendEmitter for Frames {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            let payload = args.into_iter().next().unwrap_or(Value::Null);
            self.0.lock().unwrap().push((channel.to_string(), payload));
        }
    }

    struct FixtureStores(Arc<Stores>);

    impl CensusProvider for FixtureStores {
        fn with_stores(&self, f: &mut dyn FnMut(&CensusStores<'_>)) {
            f(&self.0.borrowed());
        }
    }

    /// A provider that never reaches a store.
    struct NoStores;

    impl CensusProvider for NoStores {
        fn with_stores(&self, _f: &mut dyn FnMut(&CensusStores<'_>)) {}
    }

    /// Records every call and reaches nothing. Each target it is handed is shown to be under the temporary directory
    /// before it is recorded, and nothing is moved.
    struct TestShell {
        root: PathBuf,
        stores: Arc<Stores>,
        calls: Mutex<Vec<(String, Value)>>,
        /// The Steam library entry's install folder, which the reconcile rewrites to `reconciled`.
        steam_install: Mutex<Option<String>>,
        /// Install folders put into the library entries, by app name, as the store's own entry carries one.
        installs: Mutex<BTreeMap<String, String>>,
        reconciled: Mutex<Option<String>>,
        shutdown: Shutdown,
        /// Exit begins while the Steam request runs.
        quit_mid_request: Mutex<bool>,
        /// Exit begins while a store op runs, which then gives this answer.
        quit_mid_op: Mutex<Option<Result<Value, String>>>,
        cancelled: (mpsc::Sender<()>, Mutex<mpsc::Receiver<()>>),
        held: Mutex<Vec<&'static str>>,
        /// The app ids of the Steam games running.
        running: Mutex<Vec<u64>>,
        /// Runs once, first thing in the next store op: a test's way to act while a move is mid-flight.
        mid_op: Mutex<Option<Hook>>,
        /// As `mid_op`, in the next library read.
        mid_read: Mutex<Option<Hook>>,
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

        fn names(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|(name, _)| name.clone())
                .collect()
        }

        fn under_root(&self, path: &Value) {
            let path = Path::new(path.as_str().expect("a path"));
            assert!(
                path.starts_with(&self.root),
                "a move target outside the temporary directory: {}",
                path.display()
            );
        }
    }

    impl MoveShell for TestShell {
        fn library_entry(&self, runner: &'static str, app_name: &str) -> Option<Value> {
            let hook = self.mid_read.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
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
            let mut entry = self
                .stores
                .borrowed()
                .entries(runner)?
                .into_iter()
                .find(|entry| entry["app_name"] == app_name)?;
            if runner == RunnerName::Steam {
                if let Some(path) = self.steam_install.lock().unwrap().as_ref() {
                    entry["install"] = json!({ "install_path": path });
                }
            }
            if let Some(path) = self.installs.lock().unwrap().get(app_name) {
                entry["install"] = json!({ "install_path": path });
            }
            Some(entry)
        }

        fn run_store_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            let hook = self.mid_op.lock().unwrap().take();
            if let Some(hook) = hook {
                hook();
            }
            let destination = if op == "legendary_move_install" {
                &args[0]["newInstallPath"]
            } else {
                &args[1]
            };
            self.under_root(destination);
            *self.held.lock().unwrap() = self.shutdown.drain(Duration::ZERO);
            self.record(op, Value::Array(args.to_vec()));
            if let Some(answer) = self.quit_mid_op.lock().unwrap().take() {
                return answer;
            }
            Ok(json!({ "status": "done" }))
        }

        fn acf_read_update(&self, app_id: &str) -> Result<Value, String> {
            self.record("acf", json!(app_id));
            Ok(json!({ "buildid": "100" }))
        }

        /// As the macOS process scan answers: the asked game when it runs, else the lowest one running.
        fn running_app_id(&self, app_id: &str) -> Result<Value, String> {
            let running = self.running.lock().unwrap();
            let asked = running.iter().find(|id| id.to_string() == app_id);
            Ok(json!(asked.or(running.iter().min()).unwrap_or(&0)))
        }

        fn library_targets(&self) -> Result<Value, String> {
            let library = |name: &str| {
                json!({
                    "path": self.root.join(name),
                    "steamappsDir": self.root.join(name).join("steamapps"),
                    "isPrimary": name == "Steam"
                })
            };
            Ok(json!([library("Steam"), library("LibB")]))
        }

        fn helper_request(&self, args: &[Value]) -> Result<Value, String> {
            SteaminstallHelperRequestArgs::from_args(args).expect("the channel takes the request");
            self.under_root(&args[0]["libraryPath"]);
            self.record("helper", args[0].clone());
            if *self.quit_mid_request.lock().unwrap() {
                // Exit begins, as `run_exit` does it: the token is cancelled and the registrants are listed.
                *self.held.lock().unwrap() = self.shutdown.drain(Duration::ZERO);
                self.cancelled
                    .1
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(30))
                    .expect("the request was never cancelled");
                return Ok(json!({ "kind": "unavailable", "reason": "helper-failed" }));
            }
            Ok(json!({
                "kind": "ok", "tracked": true, "finished": true, "installState": 4, "folderIndex": 1
            }))
        }

        fn cancel_helper(&self, args: &[Value]) -> Result<Value, String> {
            self.record("cancel", args[0].clone());
            self.cancelled.0.send(()).unwrap();
            Ok(json!(true))
        }

        fn reconcile(&self) {
            self.record("reconcile", Value::Null);
            if let Some(moved) = self.reconciled.lock().unwrap().take() {
                *self.steam_install.lock().unwrap() = Some(moved);
            }
        }

        fn notify(&self, title: &str, body: &str) {
            self.record("notify", json!([title, body]));
        }

        fn raise_window(&self) {}
    }

    /// One temporary profile: the five stores of the safety fixtures, the global settings and a recording shell.
    struct Rig {
        home: FakeHome,
        stores: Arc<Stores>,
        shell: Arc<TestShell>,
        frames: Arc<Frames>,
        in_flight: GamesInFlight,
    }

    impl Rig {
        fn new() -> Rig {
            let home = FakeHome::new("gamelib-move-");
            // The real path, so that what the folder checks resolve still reads as under the root. Windows runs no
            // folder check, and its canonical form is not the spelling the path guard sees from the renderer.
            let root = if cfg!(unix) {
                fs::canonicalize(home.root()).unwrap()
            } else {
                home.root().to_path_buf()
            };
            fs::create_dir_all(root.join("home")).unwrap();
            fs::create_dir_all(root.join("moved")).unwrap();
            fs::write(
                root.join("config.json"),
                json!({
                    "defaultSettings": {
                        "defaultInstallPath": root.join("home/Games/GameLib"),
                        "sharedWinePrefix": root.join("home/Games/GameLib/Prefixes/shared"),
                    },
                    "version": "v0"
                })
                .to_string(),
            )
            .unwrap();
            let stores = Arc::new(five_stores(
                &home,
                &root.join("Games/gog").to_string_lossy(),
                &root.join("Games/Side/run.sh").to_string_lossy(),
            ));
            let (sent, received) = mpsc::channel();
            let shell = Arc::new(TestShell {
                root,
                stores: Arc::clone(&stores),
                calls: Mutex::new(Vec::new()),
                steam_install: Mutex::new(None),
                installs: Mutex::new(BTreeMap::new()),
                reconciled: Mutex::new(None),
                shutdown: Shutdown::new(),
                quit_mid_request: Mutex::new(false),
                quit_mid_op: Mutex::new(None),
                cancelled: (sent, Mutex::new(received)),
                held: Mutex::new(Vec::new()),
                running: Mutex::new(Vec::new()),
                mid_op: Mutex::new(None),
                mid_read: Mutex::new(None),
            });
            Rig {
                home,
                stores,
                shell,
                frames: Arc::default(),
                in_flight: GamesInFlight::default(),
            }
        }

        fn root(&self) -> &Path {
            &self.shell.root
        }

        fn env(&self) -> MoveEnv {
            MoveEnv {
                app_folder: self.home.root().to_path_buf(),
                user_home: self.root().join("home"),
                census: Arc::new(FixtureStores(Arc::clone(&self.stores))),
                engine: Arc::clone(&launch_over(self.home.root()).engine),
                facts: SettingsFacts::default(),
                emitter: Arc::clone(&self.frames) as Arc<dyn FrontendEmitter>,
                shell: Arc::clone(&self.shell) as Arc<dyn MoveShell>,
                mac: true,
                native: None,
                shutdown: self.shell.shutdown.clone(),
                in_flight: self.in_flight.clone(),
            }
        }

        /// [`Rig::env`] with a shutdown that has not begun: for a run after a store op drained the rig's own.
        fn fresh_env(&self) -> MoveEnv {
            MoveEnv {
                shutdown: Shutdown::new(),
                ..self.env()
            }
        }

        /// Puts `path` into the game's library entry as its install folder.
        fn installed_at(&self, app_name: &str, path: &Path) {
            self.shell
                .installs
                .lock()
                .unwrap()
                .insert(app_name.to_string(), path.to_string_lossy().into_owned());
        }

        /// `hook` runs on the plain thread of the next move, first thing in its store op.
        fn on_store_op(&self, hook: impl FnOnce() + Send + 'static) {
            *self.shell.mid_op.lock().unwrap() = Some(Box::new(hook));
        }

        fn request(&self, runner: Runner, app_name: &str, path: &Path) -> MoveRequest {
            assert!(path.starts_with(self.root()), "{path:?} is outside the rig");
            MoveRequest {
                app_name: app_name.to_string(),
                runner,
                path: path.to_string_lossy().into_owned(),
            }
        }

        fn run(&self, request: MoveRequest) -> Result<(), String> {
            tauri::async_runtime::block_on(move_with(self.env(), request))
        }

        /// A Steam game installed in the `Steam` library, and a second library to move it into.
        #[cfg(unix)]
        fn steam_libraries(&self) -> PathBuf {
            let game = self.root().join("Steam/steamapps/common/TeamFortress");
            fs::create_dir_all(&game).unwrap();
            fs::create_dir_all(self.root().join("LibB/steamapps/common")).unwrap();
            *self.shell.steam_install.lock().unwrap() = Some(game.to_string_lossy().into_owned());
            *self.shell.reconciled.lock().unwrap() = Some(
                self.root()
                    .join("LibB/steamapps/common/TeamFortress")
                    .to_string_lossy()
                    .into_owned(),
            );
            self.root().join("LibB")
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

        fn statuses(&self) -> Vec<String> {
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
            let settings =
                global_settings_merged(&launch_over(self.home.root()).engine, &Default::default());
            let roots = protected_roots_from(
                &self.root().join("home"),
                self.home.root(),
                Some(&Value::Object(settings)),
            );
            for setting in ["home/Games/GameLib", "home/Games/GameLib/Prefixes/shared"] {
                let folder = self.root().join(setting).to_string_lossy().into_owned();
                assert!(roots.contains(&folder), "{folder} is not protected");
            }
            json!(roots)
        }
    }

    #[test]
    fn move_native_the_channel_decodes_the_one_object_strictly() {
        let object = json!({ "appName": "abc", "path": "games/relative", "runner": "gog" });
        let request = move_channel_request(std::slice::from_ref(&object)).unwrap();
        assert_eq!(request.app_name, "abc");
        // A relative path decodes: the body refuses it, with its dialog.
        assert_eq!(request.path, "games/relative");
        assert_eq!(request.runner, Runner::Gog);

        let refused = |args: &[Value], want: Rejection| {
            assert_eq!(move_channel_request(args).unwrap_err(), want, "{args:?}");
        };
        let with = |key: &str, value: Value| {
            let mut object = object.clone();
            object[key] = value;
            vec![object]
        };
        refused(&[], ("0", "invalid_type"));
        refused(&[json!("abc")], ("0", "invalid_type"));
        refused(&[object.clone(), json!("again")], ("(args)", "too_big"));
        refused(&with("extra", json!(true)), ("0", "unrecognized_keys"));
        refused(&with("appName", json!("")), ("0.appName", "too_small"));
        refused(&with("appName", json!(7)), ("0.appName", "invalid_type"));
        refused(&with("path", Value::Null), ("0.path", "invalid_type"));
        refused(
            &with("path", json!("a".repeat(4097))),
            ("0.path", "too_big"),
        );
        refused(
            &with("runner", json!("epic")),
            ("0.runner", "invalid_value"),
        );
    }

    #[test]
    fn move_native_gog_and_nile_ops_carry_the_census_and_every_protected_root_at_slot_two() {
        for (runner, app_name, op) in [
            (Runner::Gog, "g1", "gog_move_install"),
            (Runner::Nile, "n1", "nile_move_install"),
        ] {
            let rig = Rig::new();
            let destination = rig.root().join("moved");
            rig.run(rig.request(runner, app_name, &destination))
                .unwrap();

            let sent = rig.shell.called(op);
            assert_eq!(sent.len(), 1, "{op}");
            assert_eq!(sent[0][0], app_name);
            assert_eq!(sent[0][1], json!(destination));
            assert_eq!(
                sent[0][2]["knownInstalls"],
                rig.census(runner.as_str(), app_name)
            );
            assert_eq!(sent[0][2]["protectedRoots"], rig.roots(), "{op}");
            assert!(sent[0][2].get("knownTitles").is_some(), "{op}");
            assert_eq!(rig.statuses(), ["moving", "done"]);
            assert_eq!(rig.shell.called("notify").len(), 2);
            assert!(rig.pushed("showDialog").is_empty());
        }
    }

    #[test]
    fn move_native_the_epic_op_carries_the_census_and_every_protected_root_at_slot_zero() {
        let rig = Rig::new();
        let destination = rig.root().join("moved");
        rig.run(rig.request(Runner::Legendary, "l1", &destination))
            .unwrap();

        let sent = rig.shell.called("legendary_move_install");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].as_array().unwrap().len(), 1);
        assert_eq!(sent[0][0]["appName"], "l1");
        assert_eq!(sent[0][0]["newInstallPath"], json!(destination));
        assert_eq!(sent[0][0]["knownInstalls"], rig.census("legendary", "l1"));
        assert_eq!(sent[0][0]["protectedRoots"], rig.roots());
        assert_eq!(*rig.shell.held.lock().unwrap(), [REGISTRANT]);
        assert_eq!(rig.statuses(), ["moving", "done"]);
    }

    #[test]
    fn move_native_a_move_whose_census_cannot_be_put_in_does_not_run() {
        let rig = Rig::new();
        let mut env = rig.env();
        env.census = Arc::new(NoStores);
        let request = rig.request(Runner::Gog, "g1", &rig.root().join("moved"));
        tauri::async_runtime::block_on(move_with(env, request)).unwrap();

        assert!(rig.shell.called("gog_move_install").is_empty());
        assert_eq!(rig.pushed("showDialog").len(), 1);
        assert_eq!(rig.statuses(), ["moving", "done"]);
    }

    #[test]
    fn move_native_a_rejected_path_shows_the_dialog_and_runs_no_op() {
        let rig = Rig::new();
        let answer = rig.run(MoveRequest {
            app_name: "g1".to_string(),
            runner: Runner::Gog,
            path: "moved".to_string(),
        });

        assert_eq!(
            answer,
            Err("moveInstall: rejected path (not absolute)".to_string())
        );
        let dialogs = rig.pushed("showDialog");
        assert_eq!(dialogs.len(), 1);
        assert_eq!(rig.statuses(), ["done"]);
        assert!(rig.shell.names().is_empty(), "{:?}", rig.shell.names());
    }

    #[cfg(unix)]
    #[test]
    fn move_native_a_settled_steam_move_reconciles_and_is_done() {
        let rig = Rig::new();
        let library = rig.steam_libraries();
        rig.run(rig.request(Runner::Steam, STEAM_APP, &library))
            .unwrap();

        assert_eq!(
            rig.shell.called("helper"),
            [json!({ "kind": "move", "appId": STEAM_APP, "libraryPath": library, "wait": true })]
        );
        assert_eq!(
            rig.shell.names(),
            ["notify", "acf", "helper", "reconcile", "notify"]
        );
        assert!(rig.pushed("showDialog").is_empty());
        assert_eq!(rig.statuses(), ["moving", "done"]);
        assert!(rig.shell.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn move_native_a_quit_during_a_steam_move_cancels_the_request_and_the_body_answers() {
        let rig = Rig::new();
        let library = rig.steam_libraries();
        *rig.shell.quit_mid_request.lock().unwrap() = true;
        rig.run(rig.request(Runner::Steam, STEAM_APP, &library))
            .unwrap();

        assert_eq!(*rig.shell.held.lock().unwrap(), [REGISTRANT]);
        assert_eq!(rig.shell.called("cancel"), [json!({ "appId": STEAM_APP })]);
        assert!(rig.shell.called("reconcile").is_empty());
        assert!(rig.pushed("showDialog").is_empty());
        // The start's notification only: an aborted move says nothing more.
        assert_eq!(rig.shell.called("notify").len(), 1);
        assert_eq!(rig.statuses(), ["moving", "done"]);
    }

    #[cfg(unix)]
    #[test]
    fn move_native_a_running_steam_game_is_refused_while_a_lower_app_id_also_runs() {
        for (running, moves) in [(vec![70, 440], false), (vec![70, 80], true)] {
            let rig = Rig::new();
            let library = rig.steam_libraries();
            *rig.shell.running.lock().unwrap() = running;
            rig.run(rig.request(Runner::Steam, STEAM_APP, &library))
                .unwrap();
            assert_eq!(rig.shell.called("helper").len(), usize::from(moves));
            assert_eq!(rig.pushed("showDialog").len(), usize::from(!moves));
        }
    }

    #[cfg(unix)]
    #[test]
    fn move_native_a_bridge_install_is_refused_before_steam_is_asked() {
        let rig = Rig::new();
        let library = rig.steam_libraries();
        let bottle = rig.root().join(format!(
            "home/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-{STEAM_APP}"
        ));
        let steamapps = bottle.join("drive_c/Program Files (x86)/Steam/steamapps");
        fs::create_dir_all(&steamapps).unwrap();
        fs::write(bottle.join("cxbottle.conf"), "").unwrap();
        fs::write(steamapps.join(format!("appmanifest_{STEAM_APP}.acf")), "").unwrap();
        rig.run(rig.request(Runner::Steam, STEAM_APP, &library))
            .unwrap();

        assert!(rig.shell.called("helper").is_empty());
        assert_eq!(rig.pushed("showDialog").len(), 1);
        assert_eq!(rig.statuses(), ["moving", "done"]);
    }

    /// The user chose to quit, so the move did not fail: no notification of an error and no error box (live check D1).
    #[test]
    fn move_native_a_quit_during_a_store_move_is_not_reported_as_a_failure() {
        for (runner, app_name, op) in [
            (Runner::Gog, "g1", "gog_move_install"),
            (Runner::Legendary, "l1", "legendary_move_install"),
            (Runner::Nile, "n1", "nile_move_install"),
        ] {
            // Both were seen live: the exit ends the op first, or the copy under it first.
            let copy_ended =
                json!({ "status": "error", "error": "robocopy exited with code null" });
            for answer in [Err(format!("{op}:shutdown")), Ok(copy_ended)] {
                let rig = Rig::new();
                *rig.shell.quit_mid_op.lock().unwrap() = Some(answer);
                rig.run(rig.request(runner, app_name, &rig.root().join("moved")))
                    .unwrap();

                // The one notification is the move's start.
                assert_eq!(rig.shell.names(), ["notify", op]);
                assert!(rig.pushed("showDialog").is_empty());
                assert_eq!(rig.statuses(), ["moving", "done"]);
            }
        }
    }

    #[test]
    fn move_native_nothing_starts_once_exit_has_begun() {
        let rig = Rig::new();
        rig.shell.shutdown.drain(Duration::ZERO);
        let request = rig.request(Runner::Gog, "g1", &rig.root().join("moved"));

        assert_eq!(rig.run(request), Err(SHUTTING_DOWN.to_string()));
        assert!(rig.shell.names().is_empty());
        assert!(rig.statuses().is_empty());
        assert!(!rig.in_flight.is_held(Runner::Gog, "g1"));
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
    fn move_native_a_second_move_of_the_same_game_is_refused_while_the_first_runs() {
        let rig = Rig::new();
        let destination = rig.root().join("moved");
        let answers: Arc<Mutex<Vec<Result<(), String>>>> = Arc::default();
        let (same_env, same_request) = (
            rig.fresh_env(),
            rig.request(Runner::Gog, "g1", &destination),
        );
        let (other_env, other_request) = (
            rig.fresh_env(),
            rig.request(Runner::Nile, "n1", &destination),
        );
        let seen = Arc::clone(&answers);
        rig.on_store_op(move || {
            let mut seen = seen.lock().unwrap();
            seen.push(tauri::async_runtime::block_on(move_with(
                same_env,
                same_request,
            )));
            seen.push(tauri::async_runtime::block_on(move_with(
                other_env,
                other_request,
            )));
        });

        rig.run(rig.request(Runner::Gog, "g1", &destination))
            .unwrap();

        assert_eq!(
            *answers.lock().unwrap(),
            [Err(BUSY.to_string()), Ok(())],
            "the second g1 move is refused and the n1 move runs"
        );
        assert_eq!(rig.shell.called("gog_move_install").len(), 1);
        assert_eq!(rig.shell.called("nile_move_install").len(), 1);
        assert_eq!(statuses_of(&rig, "g1"), ["moving", "done"]);
        assert_eq!(statuses_of(&rig, "n1"), ["moving", "done"]);
        assert!(rig.pushed("showDialog").is_empty());
        assert!(!rig.in_flight.is_held(Runner::Gog, "g1"));
        assert!(!rig.in_flight.is_held(Runner::Nile, "n1"));

        let third = tauri::async_runtime::block_on(move_with(
            rig.fresh_env(),
            rig.request(Runner::Gog, "g1", &destination),
        ));
        assert_eq!(third, Ok(()));
        assert_eq!(rig.shell.called("gog_move_install").len(), 2);
    }

    #[test]
    fn move_native_a_move_and_an_uninstall_of_the_same_game_exclude_each_other() {
        let destination = |rig: &Rig| rig.root().join("moved");

        // An uninstall of a game that is moving is refused.
        let moving = Rig::new();
        let uninstalls = UninstallRig::new();
        let mut env = uninstalls.fresh_env();
        env.in_flight = moving.in_flight.clone();
        let answer: Arc<Mutex<Option<Result<(), String>>>> = Arc::default();
        let seen = Arc::clone(&answer);
        moving.on_store_op(move || {
            *seen.lock().unwrap() = Some(tauri::async_runtime::block_on(uninstall_with(
                env,
                UninstallRequest {
                    app_name: "g1".to_string(),
                    runner: Runner::Gog,
                    should_remove_prefix: false,
                    should_remove_setting: false,
                    confirmed: false,
                    bottle: None,
                },
            )));
        });
        moving
            .run(moving.request(Runner::Gog, "g1", &destination(&moving)))
            .unwrap();
        assert_eq!(
            answer.lock().unwrap().take(),
            Some(Err("uninstall:busy".to_string()))
        );
        assert!(uninstalls.statuses().is_empty());
        assert!(!moving.in_flight.is_held(Runner::Gog, "g1"));

        // A move of a game that is uninstalling is refused.
        let moves = Rig::new();
        let uninstalling = UninstallRig::new();
        let mut env = uninstalling.env();
        env.in_flight = moves.in_flight.clone();
        let move_env = moves.fresh_env();
        let move_request = moves.request(Runner::Legendary, "l1", &destination(&moves));
        let answer: Arc<Mutex<Option<Result<(), String>>>> = Arc::default();
        let seen = Arc::clone(&answer);
        uninstalling.on_store_op(move || {
            *seen.lock().unwrap() = Some(tauri::async_runtime::block_on(move_with(
                move_env,
                move_request,
            )));
        });
        tauri::async_runtime::block_on(uninstall_with(
            env,
            UninstallRequest {
                app_name: "l1".to_string(),
                runner: Runner::Legendary,
                should_remove_prefix: false,
                should_remove_setting: false,
                confirmed: false,
                bottle: None,
            },
        ))
        .unwrap();
        assert_eq!(
            answer.lock().unwrap().take(),
            Some(Err("moveInstall:busy".to_string()))
        );
        assert!(moves.shell.called("legendary_move_install").is_empty());
        assert!(statuses_of(&moves, "l1").is_empty());
        assert!(!moves.in_flight.is_held(Runner::Legendary, "l1"));
    }

    #[test]
    fn move_native_a_move_that_ends_in_error_or_unwinds_frees_the_game() {
        let rig = Rig::new();
        let rejected = rig.run(MoveRequest {
            app_name: "g1".to_string(),
            runner: Runner::Gog,
            path: "moved".to_string(),
        });
        assert_eq!(
            rejected,
            Err("moveInstall: rejected path (not absolute)".to_string())
        );
        assert!(!rig.in_flight.is_held(Runner::Gog, "g1"));
        rig.run(rig.request(Runner::Gog, "g1", &rig.root().join("moved")))
            .unwrap();

        let rig = Rig::new();
        rig.on_store_op(|| panic!("the store op unwinds"));
        let unwound = rig.run(rig.request(Runner::Gog, "g1", &rig.root().join("moved")));
        assert_eq!(unwound, Err("moveInstall: panic".to_string()));
        assert!(!rig.in_flight.is_held(Runner::Gog, "g1"));
        let after = tauri::async_runtime::block_on(move_with(
            rig.fresh_env(),
            rig.request(Runner::Gog, "g1", &rig.root().join("moved")),
        ));
        assert_eq!(after, Ok(()));
    }

    /// One record of an unfinished move, in the rig's app folder.
    fn unfinished(rig: &Rig, runner: &str, app_name: &str, from: &Path, to: &Path) -> HeldMove {
        let app_folder = rig.home.root();
        MoveRecord {
            app_folder,
            runner,
            app_name,
            from: &from.to_string_lossy(),
            to: &to.to_string_lossy(),
        }
        .write()
        .unwrap();
        let to = to.to_string_lossy();
        unfinished_moves(app_folder)
            .into_iter()
            .find(|held| held.to == to && held.app_name == app_name && held.runner == runner)
            .expect("the record just written")
    }

    /// The rig's Amazon game `n1`, installed, with a leftover of the same folder name in `moved`.
    fn interrupted_n1(rig: &Rig) -> (PathBuf, PathBuf, HeldMove) {
        let install = rig.root().join("Games/n1");
        // Joined name by name: a move writes its destination with the platform's own separator, and the folder to
        // resume into is only answered for a destination spelled that way.
        let leftover = rig.root().join("moved").join("n1");
        fs::create_dir_all(&install).unwrap();
        fs::create_dir_all(&leftover).unwrap();
        rig.installed_at("n1", &install);
        let held = unfinished(rig, "nile", "n1", &install, &leftover);
        (install, leftover, held)
    }

    fn listed(rig: &Rig, runner: Runner, app_name: &str) -> Value {
        json!(interrupted_moves_with(&rig.env(), runner, app_name))
    }

    #[test]
    fn move_native_the_list_answers_a_leftover_with_the_folder_to_resume_into() {
        let rig = Rig::new();
        let (_, leftover, held) = interrupted_n1(&rig);
        assert_eq!(
            listed(&rig, Runner::Nile, "n1"),
            json!([{ "id": held.id, "folder": leftover, "resumeInto": rig.root().join("moved") }])
        );

        // The game is somewhere else than where that move took it from: it cannot go on.
        let elsewhere = rig.root().join("was/n1");
        let moved_since = unfinished(&rig, "nile", "n1", &elsewhere, &leftover);
        assert_eq!(
            listed(&rig, Runner::Nile, "n1"),
            json!([{ "id": moved_since.id, "folder": leftover, "resumeInto": null }])
        );
    }

    #[test]
    fn move_native_the_list_is_empty_without_records_to_show_and_names_no_other_game() {
        let rig = Rig::new();
        let (install, leftover, _) = interrupted_n1(&rig);
        // Another game's record, a Steam and a sideload one, and one of a game the library does not know.
        for (runner, app_name) in [
            ("gog", "g1"),
            ("steam", "440"),
            ("sideload", "s1"),
            ("nile", "nope"),
        ] {
            unfinished(&rig, runner, app_name, &install, &leftover);
        }

        assert_eq!(listed(&rig, Runner::Steam, "440"), json!([]));
        assert_eq!(listed(&rig, Runner::Sideload, "s1"), json!([]));
        assert_eq!(listed(&rig, Runner::Nile, "nope"), json!([]));
        assert_eq!(
            listed(&rig, Runner::Nile, "n1").as_array().unwrap().len(),
            1
        );
    }

    #[test]
    fn move_native_a_leftover_that_is_gone_loses_its_record_but_not_while_the_game_is_claimed() {
        let rig = Rig::new();
        let install = rig.root().join("Games/n1");
        fs::create_dir_all(&install).unwrap();
        rig.installed_at("n1", &install);
        let gone = unfinished(&rig, "nile", "n1", &install, &rig.root().join("moved/n1"));
        let unplugged = unfinished(
            &rig,
            "nile",
            "n1",
            &install,
            &rig.root().join("unplugged/Games/n1"),
        );
        let file = |held: &HeldMove| held.record(rig.home.root()).file();

        let claim = rig.in_flight.claim(Runner::Nile, "n1").unwrap();
        assert_eq!(listed(&rig, Runner::Nile, "n1"), json!([]));
        assert!(file(&gone).exists(), "cleared under a running operation");

        drop(claim);
        assert_eq!(listed(&rig, Runner::Nile, "n1"), json!([]));
        assert!(!file(&gone).exists());
        assert!(file(&unplugged).exists(), "an unplugged disk's record went");
        assert!(!rig.in_flight.is_held(Runner::Nile, "n1"));
    }

    #[test]
    fn move_native_the_list_answers_while_the_game_is_claimed() {
        let rig = Rig::new();
        interrupted_n1(&rig);
        let _claim = rig.in_flight.claim(Runner::Nile, "n1").unwrap();

        assert_eq!(
            listed(&rig, Runner::Nile, "n1").as_array().unwrap().len(),
            1
        );
    }

    fn delete_with(env: MoveEnv, runner: Runner, app_name: &str, id: &str) -> Result<bool, String> {
        tauri::async_runtime::block_on(delete_leftover_with(
            env,
            runner,
            app_name.to_string(),
            id.to_string(),
        ))
    }

    fn delete(rig: &Rig, app_name: &str, id: &str) -> Result<bool, String> {
        delete_with(rig.env(), Runner::Nile, app_name, id)
    }

    fn record_of(rig: &Rig, held: &HeldMove) -> PathBuf {
        held.record(rig.home.root()).file()
    }

    #[test]
    fn move_native_a_deleted_leftover_takes_its_own_record_only() {
        let rig = Rig::new();
        let (install, leftover, held) = interrupted_n1(&rig);
        fs::write(leftover.join("moved.bin"), "only here").unwrap();
        let second = rig.root().join("third/n1");
        fs::create_dir_all(&second).unwrap();
        fs::write(second.join("other.bin"), "another copy").unwrap();
        let other = unfinished(&rig, "nile", "n1", &install, &second);

        assert_eq!(delete(&rig, "n1", &held.id), Ok(true));

        assert!(!leftover.exists());
        assert_eq!(
            fs::read_to_string(install.join("moved.bin")).unwrap(),
            "only here"
        );
        assert!(!record_of(&rig, &held).exists());
        assert!(second.join("other.bin").is_file());
        assert!(record_of(&rig, &other).exists());
        assert_eq!(rig.statuses(), ["moving", "done"]);
        assert!(!rig.in_flight.is_held(Runner::Nile, "n1"));
        assert!(rig.shell.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn move_native_a_refused_delete_keeps_the_folder_and_its_record() {
        let rig = Rig::new();
        let (install, leftover, held) = interrupted_n1(&rig);
        fs::write(leftover.join("moved.bin"), "only here").unwrap();
        let other = rig.root().join("third/n1");
        fs::create_dir_all(&other).unwrap();
        let second = unfinished(&rig, "gog", "g1", &install, &other);
        let inside = unfinished(
            &rig,
            "nile",
            "n1",
            &install,
            &rig.root().join("Games/gog/n1"),
        );
        fs::create_dir_all(rig.root().join("Games/gog/n1")).unwrap();

        // Inside the folder the census has GOG's game installed in.
        assert_eq!(delete(&rig, "n1", &inside.id), Ok(false));

        assert!(leftover.join("moved.bin").is_file());
        assert!(!install.join("moved.bin").exists());
        assert!(rig.root().join("Games/gog/n1").is_dir());
        assert!(record_of(&rig, &inside).exists());
        assert!(record_of(&rig, &held).exists());
        assert!(record_of(&rig, &second).exists());
        assert_eq!(rig.statuses(), ["moving", "done"]);
    }

    #[test]
    fn move_native_a_delete_without_an_install_folder_or_a_census_deletes_nothing() {
        let rig = Rig::new();
        let (_, leftover, held) = interrupted_n1(&rig);
        let mut env = rig.env();
        env.census = Arc::new(NoStores);
        assert_eq!(delete_with(env, Runner::Nile, "n1", &held.id), Ok(false));

        rig.installed_at("n1", Path::new(""));
        assert_eq!(delete(&rig, "n1", &held.id), Ok(false));

        assert!(leftover.is_dir());
        assert!(record_of(&rig, &held).exists());
    }

    #[test]
    fn move_native_an_id_the_game_does_not_hold_deletes_nothing() {
        let rig = Rig::new();
        let (install, leftover, held) = interrupted_n1(&rig);
        // Another game's record, and one whose fields do not compute its name.
        let theirs = rig.root().join("third/gog");
        fs::create_dir_all(&theirs).unwrap();
        let other = unfinished(&rig, "gog", "g1", &install, &theirs);
        let steam = unfinished(&rig, "steam", "440", &install, &theirs);
        let hand_made = rig
            .home
            .root()
            .join("moves-in-progress/nile-n1-000000000000.json");
        fs::write(
            &hand_made,
            json!({ "runner": "nile", "appName": "n1", "from": install, "to": theirs }).to_string(),
        )
        .unwrap();

        for id in [other.id.as_str(), "000000000000"] {
            assert_eq!(delete(&rig, "n1", id), Ok(true), "{id}");
        }
        assert_eq!(
            delete_with(rig.env(), Runner::Steam, "440", &steam.id),
            Ok(true)
        );

        assert!(theirs.is_dir());
        assert!(leftover.is_dir());
        assert!(record_of(&rig, &held).exists());
        assert!(record_of(&rig, &other).exists());
        assert!(record_of(&rig, &steam).exists());
        assert!(hand_made.exists());
    }

    #[test]
    fn move_native_a_delete_and_a_move_of_one_game_exclude_each_other() {
        let rig = Rig::new();
        let (_, leftover, held) = interrupted_n1(&rig);
        let claim = rig.in_flight.claim(Runner::Nile, "n1").unwrap();
        assert_eq!(delete(&rig, "n1", &held.id), Err(BUSY.to_string()));
        assert!(leftover.is_dir());
        assert!(rig.statuses().is_empty());
        drop(claim);

        // A move of the game asked while the delete runs: the delete reads the library, and the move is tried then.
        let answer: Arc<Mutex<Option<Result<(), String>>>> = Arc::default();
        let (seen, env, request) = (
            Arc::clone(&answer),
            rig.fresh_env(),
            rig.request(Runner::Nile, "n1", &rig.root().join("moved")),
        );
        *rig.shell.mid_read.lock().unwrap() = Some(Box::new(move || {
            *seen.lock().unwrap() = Some(tauri::async_runtime::block_on(move_with(env, request)));
        }));
        assert_eq!(delete(&rig, "n1", &held.id), Ok(true));
        assert_eq!(answer.lock().unwrap().take(), Some(Err(BUSY.to_string())));
        assert!(rig.shell.called("nile_move_install").is_empty());
    }

    #[test]
    fn move_native_no_delete_starts_once_exit_has_begun() {
        let rig = Rig::new();
        let (_, leftover, held) = interrupted_n1(&rig);
        rig.shell.shutdown.drain(Duration::ZERO);

        assert_eq!(delete(&rig, "n1", &held.id), Err(SHUTTING_DOWN.to_string()));

        assert!(leftover.is_dir());
        assert!(record_of(&rig, &held).exists());
        assert!(rig.statuses().is_empty());
        assert!(!rig.in_flight.is_held(Runner::Nile, "n1"));
    }

    #[test]
    fn move_native_a_delete_takes_a_game_and_an_id_of_twelve_hex_digits() {
        let args = |id: Value| vec![json!("abc"), json!("gog"), id];
        assert_eq!(
            delete_leftover_request(&args(json!("0123456789ab"))),
            Ok(("abc".to_string(), Runner::Gog, "0123456789ab".to_string()))
        );
        for id in [
            json!("0123456789a"),
            json!("0123456789abc"),
            json!("0123456789AB"),
            json!("../../../etc"),
            json!(""),
        ] {
            assert_eq!(
                delete_leftover_request(&args(id.clone())),
                Err(("2", "invalid_format")),
                "{id}"
            );
        }
        assert_eq!(
            delete_leftover_request(&args(json!(12))),
            Err(("2", "invalid_type"))
        );
        let mut extra = args(json!("0123456789ab"));
        extra.push(json!(true));
        assert_eq!(delete_leftover_request(&extra), Err(("(args)", "too_big")));
    }

    #[test]
    fn move_native_the_running_app_move_refuses_before_the_engine_is_installed() {
        // `engine_dispatch::install` needs an `AppHandle`, so no test installs the context.
        let rig = Rig::new();
        let request = rig.request(Runner::Gog, "g1", &rig.root().join("moved"));
        assert_eq!(
            tauri::async_runtime::block_on(move_in_process(request)),
            Err(NOT_READY.to_string())
        );
    }
}
