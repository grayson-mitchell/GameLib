//! `NileGame.moveInstall` (`nile/games.ts` 585-610) over `NileLibraryManager.changeGameInstallPath`: the runner-agnostic mover of
//! `gamelib-launch` (`move_on_unix`, `move_on_windows`) over this title, then the record of the new path
//! (`library::install_info::change_install_path`; 92.2-20, D-12, D-13, D-17, T-92.2-45).
//!
//! The title's recorded install path and the parent folder the caller chose go to the mover (rsync with `mv -f` as the fallback,
//! or robocopy). A move that failed answers `{ status: 'error', error }` and logs `Error moving <title> to <path> <error>`; one
//! that worked records the new path (the installed record and the library entry) and answers `{ status: 'done' }`. The renderer is
//! sent `progressUpdate` messages with status `moving` while rsync or robocopy runs. Nile runs no setup after a move.
//!
//! **Nothing here deletes or renames a folder.** The files are moved by the launch mover, and the old folder is removed through
//! `gamelib-safety` over the guard this module builds (`known_installs` below): the other Amazon installs this crate holds joined
//! with the census the caller read of every other store, the title's own record, the caller's protected roots and the home floor.
//! The mover adds the destination and the folder the user chose. A caller that could not read the census sends no list
//! (`knownInstalls: null`), and then **nothing moves**: the move is refused before the mover starts (delta
//! `nile-move-refuses-without-a-census`), where the GOG op moves and only refuses the delete. No log line names a folder
//! (`nile-move-logs-name-no-path`).
//!
//! **The census is the caller's** (D-20): the op is CLI-only in 92.2 and 92.3's shell supplies it (92.2-21).

use std::collections::BTreeMap;
use std::sync::Arc;

use gamelib_launch::move_install::{
    move_on_unix, move_on_windows, scrub_paths, Known, MoveInput, MoveOutcome, MoveSink,
    MoveSpawner, RemovalGuard, PROGRESS_UPDATE,
};
use gamelib_launch::runner::call_runner::claim_abort_id;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde::Deserialize;
use serde_json::Value;

use super::{game_info_or_stub, Status};
use crate::ctx::{NileCtx, Platform};
use crate::library::install_info::change_install_path;
use crate::library::load::{read_installed_file, record_id, InstalledFile};
use crate::library::log;

/// The fixed text of an rsync, mv or robocopy that could not be started (the TS rejected with the OS's text).
pub const COULD_NOT_START: &str = "nile_move_install:could-not-start";

/// The fixed text of a move of an app whose install, update, repair, import, move or uninstall is in flight.
pub const MOVE_ALREADY_RUNNING: &str = "nile_move_install:already-running";

/// The answer of a move whose census could not be read: nothing moved.
pub const NO_CENSUS: &str = "The other installs could not be listed, so nothing was moved";

/// What the caller knows that this crate does not: the cross-store install census and the roots no delete may take. `None` for
/// `known_installs` is a census that could not be read.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveInputs {
    #[serde(default)]
    pub known_installs: Option<Vec<Known>>,
    #[serde(default)]
    pub protected_roots: Vec<String>,
    /// The title of each known install by its key, for a refusal that names the other game.
    #[serde(default)]
    pub known_titles: BTreeMap<String, String>,
}

impl MoveInputs {
    /// A census that is read and holds nothing, and no extra root: what a test of a lone install hands.
    pub fn empty() -> MoveInputs {
        MoveInputs {
            known_installs: Some(Vec::new()),
            protected_roots: Vec::new(),
            known_titles: BTreeMap::new(),
        }
    }
}

/// The mover's log lines and renderer messages, written through the context.
struct CtxMoveSink {
    ctx: NileCtx,
}

impl MoveSink for CtxMoveSink {
    fn log(&self, level: Level, prefix: Prefix, text: &str) {
        self.ctx.launch.log_sink.general(prefix, level, text);
    }

    fn progress(&self, payload: Value) {
        self.ctx.emitter().emit(PROGRESS_UPDATE, vec![payload]);
    }
}

/// The protected roots of a request: the caller's list, then any of `<home>`, `Desktop`, `Documents`, `Downloads` and
/// `Applications` it lacks (`protectedRootsFor`'s home-derived floor), de-duplicated and never empty.
fn protected_roots(ctx: &NileCtx, given: &[String]) -> Vec<String> {
    let home = ctx.launch.engine.paths.user_home.clone();
    let floor = std::iter::once(home.to_string_lossy().into_owned()).chain(
        ["Desktop", "Documents", "Downloads", "Applications"]
            .iter()
            .map(|name| home.join(name).to_string_lossy().into_owned()),
    );
    let mut roots: Vec<String> = Vec::new();
    for root in given.iter().cloned().chain(floor) {
        if !root.is_empty() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// The caller's census joined with the Amazon installs nile records (`nile:<app>` of every record, the title's own among
/// them), read from `installed.json` now: never the in-memory map, which a force-uninstall leaves empty and nothing refreshes
/// before a move (92.2 review WR-01). `None` (the caller could not read the census, or `installed.json` could not be read)
/// is answered by the guard by refusing; no file is no Amazon install.
fn known_installs(ctx: &NileCtx, from_caller: &Option<Vec<Known>>) -> Option<Vec<Known>> {
    let own_prefix = "nile:";
    let mut out: Vec<Known> = from_caller
        .as_ref()?
        .iter()
        .filter(|known| !known.key.starts_with(own_prefix))
        .cloned()
        .collect();
    let records = match read_installed_file(&ctx.paths.installed_json) {
        InstalledFile::Missing => Vec::new(),
        InstalledFile::Corrupt => return None,
        InstalledFile::Records(records) => records,
    };
    let mut held: Vec<Known> = records
        .iter()
        .filter_map(|record| {
            let name = record_id(record)?;
            let path = record.get("path")?.as_str()?;
            Some(Known {
                key: format!("{own_prefix}{name}"),
                path: path.to_string(),
            })
        })
        .collect();
    held.sort_by(|a, b| a.key.cmp(&b.key));
    // The caller's Amazon entries are replaced by what nile records: the one source of the Amazon installs.
    out.extend(held);
    Some(out)
}

/// One run of the platform's mover.
async fn run_mover(
    ctx: &NileCtx,
    mover: &dyn MoveSpawner,
    sink: &Arc<dyn MoveSink>,
    input: &MoveInput<'_>,
) -> Result<MoveOutcome, String> {
    if ctx.platform == Platform::Windows {
        move_on_windows(mover, sink, input).await
    } else {
        move_on_unix(mover, sink, input).await
    }
    .map_err(|_| COULD_NOT_START.to_string())
}

/// `NileGame.moveInstall(newInstallPath)`: `new_install_path` is the parent folder the files move into. `Err` is where the TS
/// rejected (a fixed text), or the app is in flight; the files may then have moved.
pub async fn nile_move_install(
    ctx: &NileCtx,
    app: &str,
    new_install_path: &str,
    inputs: &MoveInputs,
    mover: &dyn MoveSpawner,
) -> Result<Status, String> {
    let claim = claim_abort_id(&ctx.launch, app).ok_or_else(|| MOVE_ALREADY_RUNNING.to_string())?;
    claim
        .scope(move_claimed(ctx, app, new_install_path, inputs, mover))
        .await
}

async fn move_claimed(
    ctx: &NileCtx,
    app: &str,
    new_install_path: &str,
    inputs: &MoveInputs,
    mover: &dyn MoveSpawner,
) -> Result<Status, String> {
    let game = game_info_or_stub(ctx, app);
    let title = match game.get("title") {
        Some(Json::Str(title)) => title.clone(),
        _ => String::new(),
    };
    let old_install_path = game
        .get("install")
        .and_then(|install| install.get("install_path"))
        .and_then(Json::as_str)
        .map(str::to_string);
    log(ctx, Level::Info, &format!("Moving {title} to <path>"));

    // What the delete may not take: the user's home, the other installs the caller knows. The mover adds the destination and
    // the folder the user chose.
    let guard = RemovalGuard {
        self_key: format!("nile:{app}"),
        same_game: Vec::new(),
        known_installs: known_installs(ctx, &inputs.known_installs),
        known_titles: inputs.known_titles.clone(),
        protected_roots: protected_roots(ctx, &inputs.protected_roots),
        trust_root: None,
    };
    // A title with an install path and no census: nothing moves (a title with none is the mover's own answer).
    if guard.known_installs.is_none() && old_install_path.as_deref().is_some_and(|p| !p.is_empty())
    {
        log(
            ctx,
            Level::Error,
            &format!("Error moving {title} to <path> {NO_CENSUS}"),
        );
        return Ok(Status::error(NO_CENSUS.to_string()));
    }
    let input = MoveInput {
        app_name: app,
        runner: "nile",
        title: &title,
        install_path: old_install_path.as_deref(),
        new_install_path,
        guard: &guard,
        app_folder: &ctx.launch.engine.paths.app_folder,
        putting_back: false,
    };
    let sink: Arc<dyn MoveSink> = Arc::new(CtxMoveSink { ctx: ctx.clone() });
    match run_mover(ctx, mover, &sink, &input).await? {
        MoveOutcome::Error { error } => {
            let old = old_install_path.as_deref().unwrap_or_default();
            let scrubbed = scrub_paths(&error, &[old, new_install_path]);
            log(
                ctx,
                Level::Error,
                &format!("Error moving {title} to <path> {scrubbed}"),
            );
            Ok(Status::error(error))
        }
        MoveOutcome::Done { install_path } => {
            change_install_path(ctx, app, &install_path);
            Ok(Status::done())
        }
    }
}
