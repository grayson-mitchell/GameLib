//! `LegendaryGame.moveInstall` (games.ts 353-377): the runner-agnostic mover of `gamelib-launch`
//! (`move_install`, which 92's gog and nile reuse) over this title, then `changeGameInstallPath` (91-15).
//!
//! The title's recorded install path and the parent folder the caller chose go to `move_on_unix` (rsync, with `mv -f`
//! as the fallback) or `move_on_windows` (robocopy). A move that failed answers `{ status: "error", error }` and logs
//! `Error moving <title> to <path> <error>`. One that worked records the new path (`library::change_install_path`:
//! the library entry, the installed record, and `legendary move <app> <dirname> --skip-move`) and answers `{ status:
//! "done" }`. The renderer is sent `progressUpdate` messages with status `moving` while rsync or robocopy runs.
//!
//! The first line, `Moving <title> to <path>`, is logged under the GOG prefix: the TS copied it from the GOG manager
//! and the golden records it so (copied quirk, D-15).
//!
//! **D-30**: the old folder is removed through `gamelib-safety`, not `rm -rf` (`golden/move/deltas.json`,
//! `move-old-folder-delete-through-safety`). What the safety request can see in 91 is the legendary installs
//! (`installed_games`, the third-party ones too); the other stores' install roots are not known to this crate yet, so a
//! folder another store's game sits in is only protected by the home and app folders and by the destination
//! (`.planning/todos/pending`).

use std::sync::Arc;

use gamelib_launch::move_install::{
    move_on_unix, move_on_windows, Known, MoveInput, MoveOutcome, MoveSink, RemovalGuard,
};
use gamelib_log::{Level, Prefix};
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

/// `LegendaryGame.moveInstall(newInstallPath)`: `new_install_path` is the parent folder the files move into. `Err` is
/// where the TS rejected (a fixed text); the files may then have moved.
pub async fn move_install(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    new_install_path: &str,
) -> Result<Status, String> {
    let game = game_view(ctx, app_name).map_err(|_| FAILED.to_string())?;
    ctx.log_as(
        Prefix::Gog,
        Level::Info,
        &format!("Moving {} to <path>", game.title),
    );

    // What the delete may not take: the user's home, the app's own folder, the other legendary installs. The mover
    // adds the destination and the folder the user chose.
    let engine_paths = &ctx.launch.engine.paths;
    let guard = RemovalGuard {
        self_key: format!("legendary:{app_name}"),
        known_installs: Some(known_installs(ctx)),
        protected_roots: vec![
            engine_paths.user_home.to_string_lossy().into_owned(),
            engine_paths.app_folder.to_string_lossy().into_owned(),
        ],
        trust_root: None,
    };
    let input = MoveInput {
        app_name,
        runner: "legendary",
        title: &game.title,
        install_path: game.install_path.as_deref(),
        new_install_path,
        guard: &guard,
    };
    let sink: Arc<dyn MoveSink> = Arc::new(CtxMoveSink { ctx: ctx.clone() });
    let outcome = if ctx.platform == Platform::Windows {
        move_on_windows(ctx.mover(), &sink, &input).await
    } else {
        move_on_unix(ctx.mover(), &sink, &input).await
    }
    .map_err(|_| COULD_NOT_START.to_string())?;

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
            library::change_install_path(ctx, host, app_name, &install_path)
                .await
                .map_err(|e| e.text().to_string())?;
            Ok(Status::done())
        }
    }
}
