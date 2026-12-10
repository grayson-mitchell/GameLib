//! `LegendaryGame.importGame` (games.ts 876-921): `legendary import <app> <folder> --with-dlcs --platform <platform>`.
//!
//! The run is under the app name's abort id with the per-game `import` log writer and no message prefix; it is not
//! observed. The result is the run's own, with one change: every line of its stderr that contains `ERROR:` is
//! appended to `error`, each after a newline (the TS joined them with no separator, so two errors ran together:
//! `legendary-import-error-lines-are-newline-joined`), and `error` is set only when the text is not empty
//! (`legendary-import-answers-no-empty-error`: the TS answered an empty text for an import that went well). A non-empty `error` is logged
//! (`Failed to import <app>: <error>`).
//!
//! What the TS did right after the run stays in the TS caller until 91.1 (`golden/flows/deltas.json`,
//! `import-post-steps-run-in-ts`): adding the desktop shortcuts, which the router's `importGame` now does only for an
//! import that answers no `error` (91.2-11).

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{ExecResult, RunnerHost};
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_log::Level;

use super::{disable_logs, log_writer, scrub};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::parse::output::import_error_text;
use crate::runner::{run_legendary, RunOptions};

/// The run's own error and the `ERROR:` lines of its stderr, each only when it has text, joined with a newline
/// (`legendary-import-error-lines-are-newline-joined`: the TS ran them together with no separator).
fn error_text(run_error: Option<&str>, stderr: &str) -> String {
    let lines = import_error_text(stderr);
    [run_error.unwrap_or(""), lines.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `LegendaryGame.importGame`. `folder_path` is an absolute path and `platform` one of `Win32`, `Windows` and `Mac`
/// (the op checked them). `Err` is a run that could not start (a fixed text).
pub async fn import_game(
    ctx: &LegendaryCtx,
    host: &RunnerHost,
    app_name: &str,
    folder_path: &str,
    platform: &str,
) -> Result<ExecResult, String> {
    let command = LegendaryCommand::import(app_name, folder_path)
        .flag("--with-dlcs")
        .text("--platform", platform);

    ctx.log(Level::Info, &format!("Importing {app_name}."));

    let sink: Arc<dyn OutputSink> = Arc::new(NullSink);
    let mut res = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app_name.to_string()),
            log_message_prefix: None,
            log_targets: vec![log_writer(app_name, "import", disable_logs(ctx), true)],
            observe: false,
            skip_error_handler: false,
            ..Default::default()
        },
        host,
        sink,
    )
    .await
    .map_err(|e| e.text().to_string())?;

    let error = error_text(res.error.as_deref(), &res.stderr);
    if !error.is_empty() {
        // The run's own lines can name the folder it was given: the log names none.
        ctx.log(
            Level::Error,
            &format!(
                "Failed to import {app_name}: {}",
                scrub(&error, &[folder_path])
            ),
        );
    }
    // `error` is set only when there is one (`legendary-import-answers-no-empty-error`): a clean import answers no key,
    // where the TS answered an empty text a caller testing `'error' in res` read as a failure.
    res.error = (!error.is_empty()).then_some(error);
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_lines_are_joined_with_a_newline() {
        let text = "[cli] INFO: a\n[cli] ERROR: first\n\n[cli] ERROR: second\r\n[x] ERROR: third";
        assert_eq!(
            error_text(None, text),
            "[cli] ERROR: first\n[cli] ERROR: second\n[x] ERROR: third"
        );
    }

    #[test]
    fn the_runs_own_error_comes_first_and_an_absent_part_adds_no_separator() {
        assert_eq!(
            error_text(
                Some("Process exited with code 1"),
                "[cli] ERROR: a\n[cli] ERROR: b"
            ),
            "Process exited with code 1\n[cli] ERROR: a\n[cli] ERROR: b"
        );
        assert_eq!(
            error_text(Some("Process exited with code 1"), "[cli] INFO: fine"),
            "Process exited with code 1"
        );
        assert_eq!(error_text(Some(""), "[cli] ERROR: a"), "[cli] ERROR: a");
        assert_eq!(error_text(None, "[cli] INFO: fine"), "");
    }

    #[test]
    fn a_line_without_the_marker_or_in_other_case_is_not_one() {
        assert_eq!(error_text(None, "ERROR\nerror: x\nan ERROR happened"), "");
        assert_eq!(error_text(None, ""), "");
    }

    #[test]
    fn the_unicode_line_separators_end_a_line_as_in_js() {
        assert_eq!(
            error_text(None, "a ERROR: x\u{2028}b ERROR: y"),
            "a ERROR: x\nb ERROR: y"
        );
    }
}
