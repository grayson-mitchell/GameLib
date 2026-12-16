//! `NileGame.importGame` (`nile/games.ts` 160-221; 92.2-20, D-12, D-13, D-17): imports a game that is already on disk
//! (`nile import --path <folder> <app>`) and records it as installed.
//!
//! The run is `nile import` under the app name's abort id with the log prefix `Importing <app>` and the game's `import` log
//! writer, holding the app's abort claim for the whole op (a second install, update, repair, import, move or uninstall of the app
//! answers the fixed `nile_import:already-running`). The flow, in the TS order:
//!
//! 1. an aborted run answers as it is, and nothing else happens;
//! 2. a run that failed (a non-zero exit, or one that could not start) logs `Failed to import <app>: <error>` and answers as it is;
//! 3. an `ERROR [IMPORT]:` line on stderr is a failure on an exit-0 run, here and only here (`golden/lifecycle/import-error`): the
//!    text after the tab, up to the end of the line, is the answer's `error`, and the answer keeps the run's output;
//! 4. otherwise the install state is written `true` (the library entry, the stored entry and the installed map).
//!
//! The answer is the run's `ExecResult`. **What stays in TypeScript:** `addShortcuts`, which the TS started (not awaited) before
//! the state write; 92.3's shim runs it after a done import (`golden/lifecycle/import-done--*` names it in `postSteps`).

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{claim_abort_id, ExecResult, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use serde_json::Value;

use super::install::failed_run;
use super::{log_writer, run_settings};
use crate::command::NileCommand;
use crate::ctx::NileCtx;
use crate::library::install_info::install_state;
use crate::library::log;
use crate::parse::lines::import_error;
use crate::runner::{run_nile, RunOptions};

/// The fixed text of an import of an app whose install, update, repair, import, move or uninstall is in flight.
pub const IMPORT_ALREADY_RUNNING: &str = "nile_import:already-running";

/// `NileGame.importGame(folderPath)`. `Err` is only an app that is already in flight (a fixed text); a run that could not start
/// answers its own `error`, as `call_runner` does.
pub async fn nile_import(
    ctx: &NileCtx,
    host: &RunnerHost,
    app: &str,
    folder: &str,
) -> Result<Value, String> {
    let claim =
        claim_abort_id(&ctx.launch, app).ok_or_else(|| IMPORT_ALREADY_RUNNING.to_string())?;
    claim.scope(import_claimed(ctx, host, app, folder)).await
}

async fn import_claimed(
    ctx: &NileCtx,
    host: &RunnerHost,
    app: &str,
    folder: &str,
) -> Result<Value, String> {
    let settings = run_settings(ctx, None);
    let command = NileCommand::Import {
        path: folder.to_string(),
        app: app.to_string(),
    };
    let res = run_nile(
        ctx,
        &command,
        RunOptions {
            log_targets: vec![log_writer(app, "import", settings.disable_logs, true)],
            ..RunOptions::default()
        },
        host,
        Arc::new(NullSink),
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));
    serde_json::to_value(finish(ctx, app, res)).map_err(|_| "nile_import:failed".to_string())
}

/// Steps 1 to 4 of the module doc over the finished run.
fn finish(ctx: &NileCtx, app: &str, res: ExecResult) -> ExecResult {
    if res.abort == Some(true) {
        return res;
    }
    if let Some(error) = &res.error {
        log(
            ctx,
            Level::Error,
            &format!("Failed to import {app}: {error}"),
        );
        return res;
    }
    if let Some(reason) = import_error(&res.stderr) {
        log(
            ctx,
            Level::Error,
            &format!("Failed to import {app}: {reason}"),
        );
        return ExecResult {
            error: Some(reason),
            ..res
        };
    }
    // `addShortcuts` ran here in the TS (not awaited); the shim runs it (module doc).
    install_state(ctx, app, true);
    res
}

#[cfg(test)]
mod tests {
    use crate::parse::lines::import_error;

    fn line(stderr: &str) -> Option<String> {
        import_error(stderr)
    }

    #[test]
    fn the_error_is_the_text_after_the_mark_up_to_the_end_of_the_line() {
        assert_eq!(
            line("INFO [CLI]:\t x\nERROR [IMPORT]:\t Game not found\nINFO y").as_deref(),
            Some(" Game not found")
        );
        // A CRLF stream (the win32 twin) does not carry the carriage return, as JS `.` does not match it.
        assert_eq!(
            line("ERROR [IMPORT]:\t Game not found\r\n").as_deref(),
            Some(" Game not found")
        );
        // The first mark wins, as `String.prototype.match` without the g flag does.
        assert_eq!(
            line("ERROR [IMPORT]:\ta\nERROR [IMPORT]:\tb").as_deref(),
            Some("a")
        );
        assert_eq!(line("ERROR [IMPORT]:\t").as_deref(), Some(""));
        assert_eq!(line("ERROR [IMPORT]: no tab"), None);
        assert_eq!(line("INFO [IMPORT]:\t fine"), None);
        // U+2028 ends the line for JS `.` too.
        assert_eq!(line("ERROR [IMPORT]:\tab\u{2028}cd").as_deref(), Some("ab"));
    }
}
