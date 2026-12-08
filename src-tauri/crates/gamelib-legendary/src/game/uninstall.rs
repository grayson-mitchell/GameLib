//! `LegendaryGame.uninstall` (games.ts 798-831) and `LegendaryGame.forceUninstall` (1196-1221).
//!
//! Rust passes legendary only the app name: legendary resolves and deletes the install it recorded, and nothing here
//! deletes a file (T-91-34).
//!
//! `uninstall`: a third-party title (EA, Ubisoft) is dropped from `third-party-installed.json` and answers the empty
//! result. Any other title runs `legendary uninstall <app> -y` under the app name's abort id, with the message prefix
//! `Uninstalling <app>` and no log writer. A failed run is logged (`Failed to uninstall <app>: <error>`); a run that
//! neither failed nor was aborted marks the title not installed in the library. The renderer is then told to refresh
//! the library, whatever the run did. The result is the run's own.
//!
//! A title the library never loaded (its metadata file is not there, so there is no entry to mark) has the TS reject
//! after the run: `installState(app, false)` sets a property of `undefined`, so legendary has removed the install and
//! the renderer is never told to refresh (91.1-18, `golden/flows/deltas.json`,
//! `legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it`). Rust treats such a title as
//! already not installed: it drops it from the installed set, through the mirror-committing write, and carries on to
//! the refresh.
//!
//! What the TS did after that mark stays in the TS caller until 91.1 (`golden/flows/deltas.json`,
//! `uninstall-post-steps-run-in-ts`): removing the desktop and Start menu shortcuts and the Steam non-Steam entry.
//! They act on TS-owned state, and the TS ran them before the refresh message.
//!
//! `force_uninstall`: `legendary uninstall <app> -y --keep-files` under the abort id, then the library refresh message,
//! for a run that worked. A run that failed is logged as `Failed to remove <app> from installed.json: <error>` and
//! sends no refresh, and an aborted run sends none either; the TypeScript read no result, so it logged any rejection as
//! an `installed.json` read error and refreshed after a run that exited non-zero (91.1-16, `golden/flows/deltas.json`,
//! `legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error`). A run that could not be started
//! keeps its own line, which names the start failure.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{ExecResult, RunnerHost};
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_log::Level;
use serde_json::json;

use super::{empty_exec, game_view};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::disk::third_party;
use crate::library;
use crate::mirror::{self, Change};
use crate::runner::{run_legendary, RunOptions};

/// The fixed text of an uninstall the TS would have thrown out of: a metadata file it could not read, a third-party
/// list with a `null` entry.
const FAILED: &str = "legendary_uninstall:failed";

/// `sendFrontendMessage('refreshLibrary', 'legendary')`.
fn refresh_library(ctx: &LegendaryCtx) {
    ctx.launch
        .engine
        .emitter
        .emit("refreshLibrary", vec![json!("legendary")]);
}

/// A title the library never loaded, uninstalled: there is no entry to mark `is_installed: false`, so the installed
/// set is all there is to change. The write goes through [`mirror::commit`], so the mirror feed hears of it.
fn forget_installed(ctx: &LegendaryCtx, app_name: &str) {
    let mut state = ctx.library();
    let mut change = Change::default();
    if state.installed_games.shift_remove(app_name).is_some() {
        change.removed_installed.push(app_name.to_string());
    }
    mirror::commit(ctx, &mut state, change);
}

/// `LegendaryGame.uninstall`. `Err` is where the TS rejected (see [`FAILED`]) or a run that could not start (a fixed
/// text); the renderer is not told to refresh then.
pub async fn uninstall(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<ExecResult, String> {
    let game = game_view(ctx, app_name).map_err(|_| FAILED.to_string())?;
    if game.third_party.is_some() {
        third_party::remove_installed_game(ctx, app_name).map_err(|_| FAILED.to_string())?;
        return Ok(empty_exec());
    }

    let command = LegendaryCommand::uninstall(app_name).flag("-y");
    let sink: Arc<dyn OutputSink> = Arc::new(NullSink);
    let res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: Some(format!("Uninstalling {app_name}")),
            log_targets: Vec::new(),
            observe: false,
            skip_error_handler: false,
            ..Default::default()
        },
        host,
        sink,
    )
    .await
    .map_err(|e| e.text().to_string())?;

    if let Some(error) = &res.error {
        ctx.log(
            Level::Error,
            &format!("Failed to uninstall {app_name}: {error}"),
        );
    } else if res.abort != Some(true) {
        // `install_state(.., false)` answers `Err` only for a title with no loaded entry: the TS rejected there, after
        // legendary had removed the install; the title is already not installed, so it leaves the installed set.
        if library::install_state(ctx, app_name, false).is_err() {
            forget_installed(ctx, app_name);
        }
    }
    refresh_library(ctx);
    Ok(res)
}

/// `LegendaryGame.forceUninstall`. It answers nothing and never fails: a failed run and one that could not start are
/// logged, as the TS `catch` did for the second, and the caller goes on.
pub async fn force_uninstall(ctx: &LegendaryCtx, host: &RunnerHost, app_name: &str) {
    let command = LegendaryCommand::uninstall(app_name)
        .flag("-y")
        .flag("--keep-files");
    let sink: Arc<dyn OutputSink> = Arc::new(NullSink);
    match run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: None,
            log_targets: Vec::new(),
            observe: false,
            skip_error_handler: false,
            ..Default::default()
        },
        host,
        sink,
    )
    .await
    {
        // The run's own result decides: only a run that worked changed the installed list.
        Ok(res) => match &res.error {
            Some(error) => ctx.log(
                Level::Error,
                &format!("Failed to remove {app_name} from installed.json: {error}"),
            ),
            None if res.abort == Some(true) => {}
            None => refresh_library(ctx),
        },
        // The TS `catch` named `installed.json` for any rejection; the cause here is a fixed text, never a path.
        Err(error) => ctx.log(
            Level::Error,
            &format!(
                "Error reading installed.json, could not complete operation: {}",
                error.text()
            ),
        ),
    }
}
