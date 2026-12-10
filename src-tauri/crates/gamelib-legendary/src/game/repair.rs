//! `LegendaryGame.repair` (games.ts 837-874): `legendary repair <app> -y --skip-sdl`.
//!
//! The run is under the app name's abort id with the per-game `repair` log writer and the message prefix `Repairing
//! <app>`; it is not observed (nothing reads its output). The settings add `--max-workers` and `--no-https` as for
//! an install. The result is the run's own: a failed run is logged (`Failed to repair <app>: <error>`) and returned
//! with its `error`, an aborted one is returned as is, and one that ended well logs `Finished repairing <app>`.
//!
//! The run does not check for connectivity (the TS comment), and it reads no game info: a repair of an app the
//! library does not hold runs legendary all the same.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{ExecResult, RunnerHost};
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_log::Level;

use super::{log_writer, run_settings};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::runner::{run_legendary, RunOptions};

/// The fixed text of a repair the TS would have thrown out of (a `maxWorkers` that is not a positive integer).
const FAILED: &str = "legendary_repair:failed";

/// `LegendaryGame.repair`. `Err` is where the TS rejected: a `maxWorkers` setting that is not a positive integer, or
/// a run that could not start (a fixed text).
pub async fn repair(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
) -> Result<ExecResult, String> {
    let settings = run_settings(ctx).map_err(|_| FAILED.to_string())?;
    let mut command = LegendaryCommand::repair(app_name)
        .flag("-y")
        .flag("--skip-sdl");
    if let Some(workers) = settings.max_workers {
        command = command.number("--max-workers", workers);
    }
    if settings.download_no_https {
        command = command.flag("--no-https");
    }

    let sink: Arc<dyn OutputSink> = Arc::new(NullSink);
    let res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: Some(format!("Repairing {app_name}")),
            log_targets: vec![log_writer(app_name, "repair", settings.disable_logs, true)],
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
            &format!("Failed to repair {app_name}: {error}"),
        );
    } else if res.abort != Some(true) {
        // The line the live gate's evidence scan looks for (`legendary-repair-logs-its-end`, D-40).
        ctx.log(Level::Info, &format!("Finished repairing {app_name}"));
    }
    Ok(res)
}
