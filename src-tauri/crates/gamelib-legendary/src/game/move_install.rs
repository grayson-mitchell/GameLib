//! `LegendaryGame.moveInstall` (games.ts 353-377): the runner-agnostic mover of `gamelib-launch`
//! (`move_install`, which 92's gog and nile reuse) over this title, then `changeGameInstallPath` (91-15).
//!
//! The title's recorded install path and the parent folder the caller chose go to `move_on_unix` (rsync, with `mv -f`
//! as the fallback) or `move_on_windows` (robocopy). A move that failed answers `{ status: "error", error }` and logs
//! `Error moving <title> to <path> <error>`. One that worked records the new path (`library::change_install_path`:
//! the library entry, the installed record, and `legendary move <app> <dirname> --skip-move`) and answers `{ status:
//! "done" }`. The renderer is sent `progressUpdate` messages with status `moving` while rsync or robocopy runs.
//!
//! The first line, `Moving <title> to <path>`, is logged under the Legendary prefix (the TS copied it from the GOG
//! manager and logged it as GOG's; `golden/move/deltas.json`, `legendary-move-logs-under-legendary`).
//!
//! When legendary cannot record the new path (`move --skip-move` fails) the files are moved back through the same mover
//! and the record is put back, and the op answers `error` (`legendary-move-undoes-when-the-record-fails`): a move never
//! leaves the record pointing at an empty folder.
//!
//! **D-30**: the old folder is removed through `gamelib-safety`, not `rm -rf` (`golden/move/deltas.json`,
//! `move-old-folder-delete-through-safety`). What the safety request sees is the legendary installs this crate holds
//! (`installed_games`, the third-party ones too) joined with the caller's list of every store's installs
//! (`known_installs`, `legendary-move-delete-sees-every-store`); a caller that could not read that list sends `None`
//! and the delete is refused.

use std::collections::BTreeMap;
use std::sync::Arc;

use gamelib_launch::move_install::{
    move_on_unix, move_on_windows, Known, MoveInput, MoveOutcome, MoveSink, RemovalGuard,
};
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde_json::Value;

use super::{game_view, Status};
use crate::ctx::{LegendaryCtx, Platform};
use crate::disk::opt_member;
use crate::library;
use gamelib_launch::runner::call_runner::RunnerHost;

/// The fixed text of a move the TS would have thrown out of (a metadata file it could not read).
const FAILED: &str = "legendary_move_install:failed";

/// The fixed text of an rsync, mv or robocopy that could not be started (the TS rejected with the OS's text).
const COULD_NOT_START: &str = "legendary_move_install:could-not-start";

/// The mover's log lines and renderer messages, written through the context.
struct CtxMoveSink {
    ctx: LegendaryCtx,
}

impl MoveSink for CtxMoveSink {
    fn log(&self, level: Level, prefix: Prefix, text: &str) {
        self.ctx.log_as(prefix, level, text);
    }

    fn progress(&self, payload: Value) {
        self.ctx
            .launch
            .engine
            .emitter
            .emit(gamelib_launch::move_install::PROGRESS_UPDATE, vec![payload]);
    }
}

/// Every install this crate knows, keyed `legendary:<app>`: what the delete must not take or contain.
fn known_installs(ctx: &LegendaryCtx) -> Vec<Known> {
    ctx.library()
        .installed_games
        .iter()
        .filter_map(|(app, entry)| {
            let path = opt_member(Some(entry), "install_path")?.as_str()?;
            Some(Known {
                key: format!("legendary:{app}"),
                path: path.to_string(),
            })
        })
        .collect()
}

/// The installed records that are this title's DLC: legendary installs a DLC into its base game's folder and records it
/// on its own.
fn dlc_of(ctx: &LegendaryCtx, app_name: &str, install_path: Option<&str>) -> Vec<String> {
    let Some(install_path) = install_path.filter(|path| !path.is_empty()) else {
        return Vec::new();
    };
    ctx.library()
        .installed_games
        .iter()
        .filter(|(app, entry)| {
            app.as_str() != app_name
                && matches!(opt_member(Some(entry), "is_dlc"), Some(Json::Bool(true)))
                && opt_member(Some(entry), "install_path").and_then(Json::as_str)
                    == Some(install_path)
        })
        .map(|(app, _)| format!("legendary:{app}"))
        .collect()
}

/// The caller's list of every store's installs joined with this crate's own: `None` (the caller could not read a
/// store) stays `None`, which the guard answers by refusing the delete.
fn joined_known(ctx: &LegendaryCtx, from_caller: Option<Vec<Known>>) -> Option<Vec<Known>> {
    let mut out = from_caller?;
    for own in known_installs(ctx) {
        if !out
            .iter()
            .any(|known| known.key == own.key && known.path == own.path)
        {
            out.push(own);
        }
    }
    Some(out)
}

/// One run of the platform's mover.
async fn run_mover(
    ctx: &LegendaryCtx,
    sink: &Arc<dyn MoveSink>,
    input: &MoveInput<'_>,
) -> Result<MoveOutcome, String> {
    if ctx.platform == Platform::Windows {
        move_on_windows(ctx.mover(), sink, input).await
    } else {
        move_on_unix(ctx.mover(), sink, input).await
    }
    .map_err(|_| COULD_NOT_START.to_string())
}

/// `LegendaryGame.moveInstall(newInstallPath)`: `new_install_path` is the parent folder the files move into.
/// `known_installs` is every store's installs but this title's own (`None`: the caller could not list them),
/// `known_titles` their titles by key, and `protected_roots` the folders the caller protects beyond the home and app
/// folders. `Err` is where the TS rejected (a fixed text); the files may then have moved.
pub async fn move_install(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    new_install_path: &str,
    known_installs: Option<Vec<Known>>,
    known_titles: BTreeMap<String, String>,
    protected_roots: Vec<String>,
) -> Result<Status, String> {
    let game = game_view(ctx, app_name).map_err(|_| FAILED.to_string())?;
    ctx.log(Level::Info, &format!("Moving {} to <path>", game.title));

    // What the delete may not take: the user's home, the app's own folder, the caller's protected roots, the other
    // legendary installs. The mover adds the destination and the folder the user chose.
    let engine_paths = &ctx.launch.engine.paths;
    let mut roots = vec![
        engine_paths.user_home.to_string_lossy().into_owned(),
        engine_paths.app_folder.to_string_lossy().into_owned(),
    ];
    for root in protected_roots {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    let guard = RemovalGuard {
        self_key: format!("legendary:{app_name}"),
        same_game: dlc_of(ctx, app_name, game.install_path.as_deref()),
        known_installs: joined_known(ctx, known_installs),
        known_titles,
        protected_roots: roots,
        trust_root: None,
    };
    let input = MoveInput {
        app_name,
        runner: "legendary",
        title: &game.title,
        install_path: game.install_path.as_deref(),
        new_install_path,
        guard: &guard,
        app_folder: &ctx.launch.engine.paths.app_folder,
        putting_back: false,
    };
    let sink: Arc<dyn MoveSink> = Arc::new(CtxMoveSink { ctx: ctx.clone() });
    let outcome = run_mover(ctx, &sink, &input).await?;

    match outcome {
        MoveOutcome::Error { error } => {
            let old = game.install_path.as_deref().unwrap_or_default();
            let scrubbed =
                gamelib_launch::move_install::scrub_paths(&error, &[old, new_install_path]);
            ctx.log(
                Level::Error,
                &format!("Error moving {} to <path> {scrubbed}", game.title),
            );
            Ok(Status::error(Some(error)))
        }
        MoveOutcome::Done { install_path } => {
            let failed = library::change_install_path_checked(ctx, host, app_name, &install_path)
                .await
                .map_err(|e| e.text().to_string())?;
            match failed {
                None => Ok(Status::done()),
                Some(record_error) => {
                    let old = game.install_path.as_deref().unwrap_or_default();
                    Ok(undo_move(
                        ctx,
                        &sink,
                        &guard,
                        &game.title,
                        (app_name, old, &install_path),
                        &record_error,
                    )
                    .await)
                }
            }
        }
    }
}

/// Legendary could not record the new path: the files go back to `old` through the same mover (the new folder is now
/// the source, and the old folder's parent the chosen folder), the record is put back, and the answer is an error. When
/// the files cannot be moved back either, the error names both folders so the user knows where they are.
async fn undo_move(
    ctx: &LegendaryCtx,
    sink: &Arc<dyn MoveSink>,
    guard: &RemovalGuard,
    title: &str,
    (app_name, old, new): (&str, &str, &str),
    record_error: &str,
) -> Status {
    let back_parent = library::dirname(ctx.platform == Platform::Windows, old);
    let input = MoveInput {
        app_name,
        runner: "legendary",
        title,
        install_path: Some(new),
        new_install_path: &back_parent,
        guard,
        app_folder: &ctx.launch.engine.paths.app_folder,
        putting_back: true,
    };
    let back = run_mover(ctx, sink, &input).await;
    // Legendary's own record never moved (its `--skip-move` failed), so ours goes back to the old folder too.
    library::record_install_path(ctx, app_name, old);
    let paths = [old, new, back_parent.as_str()];
    match back {
        Ok(MoveOutcome::Done { .. }) => {
            ctx.log(
                Level::Error,
                &format!("Error moving {title} to <path> legendary could not record the new install path; the files were moved back"),
            );
            Status::error(Some(format!(
                "Could not record the new install path ({record_error}); the files are back in the old folder"
            )))
        }
        failed => {
            let why = match failed {
                Ok(MoveOutcome::Error { error }) => error,
                Err(text) => text,
                Ok(MoveOutcome::Done { .. }) => String::new(),
            };
            let scrubbed = gamelib_launch::move_install::scrub_paths(&why, &paths);
            ctx.log(
                Level::Error,
                &format!("Error moving {title} to <path> legendary could not record the new install path and the files could not be moved back: {scrubbed}"),
            );
            Status::error(Some(format!(
                "Could not record the new install path ({record_error}) and could not move the files back: they are in {new} (the old folder was {old})"
            )))
        }
    }
}
