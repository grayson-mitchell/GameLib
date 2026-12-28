//! `LegendaryGame.update` (games.ts 493-556) up to its result.
//!
//! A second install or update of an app whose install or update is in flight is refused first (`legendary_update:already-running`).
//! The renderer is told the title is `updating`, the install info is read for the manifest's download size, then
//! `legendary update <app> -y --skip-sdl` runs under the app name's abort id, observed, with the per-game `update` log
//! writer, and the renderer is told `done` whatever happened (on every exit after `updating`, an unreadable install
//! info or settings included: `legendary-update-always-clears-updating`). The result is `abort` for an aborted run (as an install
//! does), `error` for a failed run (logged) and `done` otherwise; a `done` update logs `Finished updating <app>` first.
//!
//! legendary's exit code decides nothing on its own (quick 261228-8i2), so the run is watched as it prints, as an
//! install is. A failed run puts the record of before back ([`InstalledBefore::put_back`]): the game stays installed at
//! its old version, marked for repair, and the update stays on offer. The next update of a marked game repairs and
//! updates in one run. A run with neither a failure nor a success line keeps legendary's record and answers `done` with
//! `unconfirmed`. An abort, and a quit that drops the op, leave the record as legendary left it.

use std::sync::Arc;

use gamelib_core::helper_output::{FailCause, Helper};
use gamelib_launch::runner::call_runner::{claim_abort_id, RunnerHost};
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::Level;

use super::{
    game_view, log_writer, manifest_download_size, run_settings, send_game_status, Status,
    REPORTED_FAILURE,
};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::disk::installed::InstalledBefore;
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
    let mut command = LegendaryCommand::update(app_name)
        .flag("-y")
        .flag("--skip-sdl");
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

    let progress = Arc::new(ProgressSink::new(
        ctx,
        app_name,
        Action::Updating,
        manifest_download_size(&info),
    ));
    let watched = WatchedSink::new(Helper::Legendary, progress.clone());
    let res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: Some(format!("Updating {app_name}")),
            log_targets: vec![log_writer(app_name, "update", settings.disable_logs, true)],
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
        return Ok(Status::abort());
    }
    let heard = watched.heard();
    if res.error.is_some() || heard.failed {
        before.put_back(ctx, app_name).await;
        let error = res.error.as_deref().unwrap_or(REPORTED_FAILURE);
        ctx.log(
            Level::Error,
            &format!("Failed to update {app_name}: {error}"),
        );
        let cause = heard.disk_full.then_some(FailCause::DiskFull);
        return Ok(Status::error(None).with_cause(cause));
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
    Ok(Status {
        unconfirmed: !heard.finished,
        ..Status::done()
    })
}
