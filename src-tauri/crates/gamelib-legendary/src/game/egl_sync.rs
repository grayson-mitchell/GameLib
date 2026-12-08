//! `LegendaryLibraryManager.toggleGamesSync` (library.ts 873-919), the TS `egsSync`: `legendary egl-sync -y` with
//! `--unlink`, or with `--enable-sync` and, off Windows, `--egl-wine-prefix <path>`.
//!
//! `egsSync` is Epic-only and in scope for 91; its native channel is 91.1 (D-22). On Windows the Epic Games Launcher's
//! manifests folder is created first when it is absent, for the enable action only (the TS created it for `unlink` too,
//! which has no use for it). Off Windows, enabling the sync with a path that is not absolute answers `Error` without
//! running anything.
//!
//! The run is under the abort id `toggle-sync` with no message prefix and no log writer, and is not observed. A failed
//! run is logged (`Failed to toggle EGS-Sync <error>`) and answers `Error`. Otherwise its stdout is logged as an info
//! line; a stderr holding an error-level record of legendary's (`[cli] ERROR: ...`, not the bare word) is logged as an
//! error line and answers `Error`; anything else answers `<stdout> - <stderr>`. The log lines name no wine prefix (Prohibition 1); the answer is the run's text as it is.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_log::Level;

use super::{is_rooted, scrub};
use crate::command::LegendaryCommand;
use crate::ctx::{LegendaryCtx, Platform};
use crate::parse::output::egl_sync_failed;
use crate::runner::{run_legendary, RunOptions};

/// The abort id of the sync run.
pub const ABORT_ID: &str = "toggle-sync";

/// What the flow answers when it fails or refuses.
pub const ERROR: &str = "Error";

/// The fixed text of a sync the TS would have thrown out of (the manifests folder could not be created).
const FAILED: &str = "legendary_egl_sync:failed";

/// `toggleGamesSync`. `path_or_action` is `unlink`, or on Windows any other word, or off Windows a path to a wine
/// prefix. `Err` is where the TS rejected (the manifests folder) or a run that could not start (a fixed text).
pub async fn egl_sync(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    path_or_action: &str,
) -> Result<String, String> {
    let windows = ctx.platform == Platform::Windows;
    // Only enabling the sync reads the manifests folder, so only it makes one.
    if windows && path_or_action != "unlink" && !ctx.paths.egl_manifests_dir.exists() {
        std::fs::create_dir_all(&ctx.paths.egl_manifests_dir).map_err(|_| FAILED.to_string())?;
    }

    let mut command = LegendaryCommand::plain("egl-sync").flag("-y");
    if path_or_action == "unlink" {
        command = command.flag("--unlink");
    } else {
        command = command.flag("--enable-sync");
        if !windows {
            if !is_rooted(path_or_action) {
                return Ok(ERROR.to_string());
            }
            command = command.text("--egl-wine-prefix", path_or_action);
        }
    }

    let sink: Arc<dyn OutputSink> = Arc::new(NullSink);
    let res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(ABORT_ID.to_string()),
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
    .map_err(|e| e.text().to_string())?;

    // Only a wine prefix is a path; `unlink` and `windows` are words the output may well repeat.
    let named: Vec<&str> = if windows || path_or_action == "unlink" {
        Vec::new()
    } else {
        vec![path_or_action]
    };
    if let Some(error) = &res.error {
        ctx.log(
            Level::Error,
            &format!("Failed to toggle EGS-Sync {}", scrub(error, &named)),
        );
        return Ok(ERROR.to_string());
    }
    ctx.log(Level::Info, &scrub(&res.stdout, &named));
    if egl_sync_failed(&res.stderr) {
        ctx.log(Level::Error, &scrub(&res.stderr, &named));
        return Ok(ERROR.to_string());
    }
    Ok(format!("{} - {}", res.stdout, res.stderr))
}
