//! `LegendaryGame.update` (games.ts 493-556) up to its result.
//!
//! A second install or update of an app whose install or update is in flight is refused first (`legendary_update:already-running`).
//! The renderer is told the title is `updating`, the install info is read for the manifest's download size, then
//! `legendary update <app> -y --skip-sdl --skip-dlcs` runs under the app name's abort id, observed, with the per-game `update` log
//! writer, and the renderer is told `done` whatever happened (on every exit after `updating`, an unreadable install
//! info or settings included: `legendary-update-always-clears-updating`). The result is `abort` for an aborted run (as an install
//! does), `error` for a failed run (logged) and `done` otherwise; a `done` update logs `Finished updating <app>` first.
//!
//! legendary's exit code decides nothing on its own (quick 261228-8i2), so the run is watched as it prints, as an
//! install is. A failed run puts the record of before back ([`InstalledBefore::put_back`]): the game stays installed at
//! its old version, marked for repair, and the update stays on offer. The next update of a marked game repairs and
//! updates in one run. A run with neither a failure nor a success line keeps legendary's record and answers `done` with
//! `unconfirmed`. An abort, and a quit that drops the op, leave the record as legendary left it.
//!
//! Without `--skip-dlcs` legendary 0.21.0 installs every DLC the account owns after the game (`cli.py`, `install_game`:
//! `-y` answers its question). So the DLC that is installed ([`installed_dlc`]) is updated by its own app name after a
//! game update that did not fail, under the same claim, abort id and log. A DLC that fails puts back its own record only,
//! the other DLC are still updated, and the update answers `error`: a retry finds the game up to date and goes on to it.

use std::sync::Arc;

use gamelib_core::helper_output::{FailCause, Helper};
use gamelib_launch::runner::call_runner::{claim_abort_id, RunnerHost};
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::Level;
use gamelib_store::json::Json;

use super::{
    game_view, log_writer, manifest_download_size, run_settings, send_game_status, RunSettings,
    Status, REPORTED_FAILURE,
};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::disk::installed::InstalledBefore;
use crate::disk::metadata::read_game_metadata;
use crate::disk::opt_member;
use crate::library;
use crate::parse::progress::Action;
use crate::progress_sink::ProgressSink;
use crate::runner::{run_legendary, RunOptions};

/// The fixed text of an update the TS would have thrown out of (the update rejects).
const FAILED: &str = "legendary_update:failed";

/// The fixed text of an update of an app whose install or update is in flight (91.2-30, D-48 B).
const ALREADY_RUNNING: &str = "legendary_update:already-running";

/// The renderer's `done` for a title it was told was `updating`, sent when the update ends by any exit: a result, an
/// error text, or the future being dropped (`legendary-update-always-clears-updating`). It is created right after the
/// claim, so it drops first and the title is `done` before the claim lets a second update of the app announce itself.
struct ClearsUpdating<'a> {
    ctx: &'a LegendaryCtx,
    app_name: &'a str,
}

impl Drop for ClearsUpdating<'_> {
    fn drop(&mut self) {
        send_game_status(self.ctx, self.app_name, "done");
    }
}

/// `LegendaryGame.update`. `Err` is where the TS rejected (see the module comment).
pub async fn update(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<Status, String> {
    // One run per app (`legendary-install-refuses-an-app-in-flight`): refused before the renderer is told `updating`.
    let claim = claim_abort_id(&ctx.launch, app_name).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    // The op's own runs register under the app name; a read of the same app from anywhere else does not (WR-01).
    // `ClearsUpdating` lives inside the scoped future, so it drops before the claim does.
    claim.scope(update_claimed(ctx, host, app_name)).await
}

/// The body of `update` that runs holding the app's abort claim.
async fn update_claimed(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<Status, String> {
    send_game_status(ctx, app_name, "updating");
    let _clears = ClearsUpdating { ctx, app_name };
    let settings = run_settings(ctx).map_err(|_| FAILED.to_string())?;
    let game = game_view(ctx, app_name).map_err(|_| FAILED.to_string())?;
    // `install.platform!`: absent for a title that is not installed or has none recorded. `get_install_info` leaves
    // `--platform` out for an empty one, as the TS did for `undefined`.
    let platform = game.install_platform.unwrap_or_default();
    let info = library::get_install_info(ctx, host, app_name, &platform).await?;

    let before = InstalledBefore::read(ctx);
    let run = UpdateRun {
        ctx,
        host,
        claimed: app_name,
        settings: &settings,
        before: &before,
    };
    let mut confirmed = match run.of(app_name, manifest_download_size(&info)).await? {
        Ended::Aborted => return Ok(Status::abort()),
        Ended::Failed(cause) => return Ok(Status::error(None).with_cause(cause)),
        Ended::Done { confirmed } => confirmed,
    };
    let mut failed: Option<Option<FailCause>> = None;
    for dlc in installed_dlc(ctx, &before, app_name) {
        // Only the progress needs the size: a read that failed is logged there and stops nothing.
        let size = library::get_install_info(ctx, host, &dlc, &platform)
            .await
            .map_or(f64::NAN, |info| manifest_download_size(&info));
        match run.of(&dlc, size).await? {
            Ended::Aborted => return Ok(Status::abort()),
            Ended::Failed(cause) => failed = Some(failed.flatten().or(cause)),
            Ended::Done { confirmed: dlc } => confirmed &= dlc,
        }
    }
    if let Some(cause) = failed {
        return Ok(Status::error(None).with_cause(cause));
    }
    Ok(Status {
        unconfirmed: !confirmed,
        ..Status::done()
    })
}

/// The installed DLC of `app_name`, by the rule legendary itself goes by: the DLC's metadata names its base game. Its
/// record's folder does not tell, because a move of the game leaves the old one there; legendary updates the DLC in the
/// folder the game is in now.
fn installed_dlc(ctx: &LegendaryCtx, before: &InstalledBefore, app_name: &str) -> Vec<String> {
    before
        .dlc()
        .filter(|dlc| {
            let Ok(metadata) = read_game_metadata(&ctx.paths, dlc) else {
                return false;
            };
            let base = opt_member(opt_member(Some(&metadata), "metadata"), "mainGameItem");
            opt_member(base, "releaseInfo")
                .and_then(Json::as_array)
                .and_then(|releases| opt_member(releases.first(), "appId"))
                .and_then(Json::as_str)
                == Some(app_name)
        })
        .map(str::to_string)
        .collect()
}

/// How one run of `legendary update` ended.
enum Ended {
    Aborted,
    /// Logged, and the record of before put back.
    Failed(Option<FailCause>),
    Done {
        confirmed: bool,
    },
}

/// What the runs of one update share.
struct UpdateRun<'a> {
    ctx: &'a LegendaryCtx,
    host: &'a RunnerHost,
    /// The game the op is for: its abort id, its progress and its log.
    claimed: &'a str,
    settings: &'a RunSettings,
    before: &'a InstalledBefore,
}

impl UpdateRun<'_> {
    /// Updates `app_name`, the game or one of its DLC, of `size` bytes to download.
    async fn of(&self, app_name: &str, size: f64) -> Result<Ended, String> {
        let UpdateRun {
            ctx,
            host,
            claimed,
            settings,
            before,
        } = *self;
        let mut command = LegendaryCommand::update(app_name)
            .flag("-y")
            .flag("--skip-sdl")
            .flag("--skip-dlcs");
        // The mark is what a failed run's put-back leaves. A plain update over half-written files patches them by byte range
        // and can leave them damaged, and with the mark alone legendary only repairs the old version.
        if before.needs_verification(app_name) {
            command = command.flag("--repair-and-update");
        }
        if let Some(workers) = settings.max_workers {
            command = command.number("--max-workers", workers);
        }
        if settings.download_no_https {
            command = command.flag("--no-https");
        }

        let progress = Arc::new(ProgressSink::new(ctx, claimed, Action::Updating, size));
        let watched = WatchedSink::new(Helper::Legendary, progress.clone());
        // The first run starts the log of the update; the runs of the DLC go on in it.
        let first = app_name == claimed;
        let res = run_legendary(
            ctx,
            &command,
            RunOptions {
                abort_id: Some(claimed.to_string()),
                log_message_prefix: Some(format!("Updating {app_name}")),
                log_targets: vec![log_writer(claimed, "update", settings.disable_logs, first)],
                observe: true,
                skip_error_handler: false,
                ..Default::default()
            },
            host,
            watched.clone(),
        )
        .await;
        progress.finish();
        let res = res.map_err(|e| e.text().to_string())?;

        // The user's cancel is read before the run's error, as `install` reads it (`legendary-update-abort-answers-abort`).
        if res.abort == Some(true) {
            return Ok(Ended::Aborted);
        }
        let heard = watched.heard();
        if res.error.is_some() || heard.failed {
            before.put_back(ctx, app_name).await;
            let error = res.error.as_deref().unwrap_or(REPORTED_FAILURE);
            ctx.log(
                Level::Error,
                &format!("Failed to update {app_name}: {error}"),
            );
            return Ok(Ended::Failed(
                heard.disk_full.then_some(FailCause::DiskFull),
            ));
        }
        if heard.finished {
            // The line the live gate's evidence scan looks for (`legendary-update-logs-its-end`, D-40): only an update
            // legendary confirmed.
            ctx.log(Level::Info, &format!("Finished updating {app_name}"));
        } else {
            ctx.log(
                Level::Warning,
                &format!("Updated {app_name}, but legendary did not confirm it"),
            );
        }
        Ok(Ended::Done {
            confirmed: heard.finished,
        })
    }
}
