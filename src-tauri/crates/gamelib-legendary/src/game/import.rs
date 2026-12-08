//! `LegendaryGame.importGame` (games.ts 876-921): `legendary import <app> <folder> --with-dlcs --platform <platform>`.
//!
//! The run is under the app name's abort id with the per-game `import` log writer and no message prefix; it is not
//! observed. The result is the run's own, with one change: every line of its stderr that contains `ERROR:` is
//! appended to `error` with no separator between lines (and no separator from an error the run already had), and
//! `error` is then always set, an empty text when the import went well. A non-empty `error` is logged
//! (`Failed to import <app>: <error>`).
//!
//! What the TS did right after the run stays in the TS caller until 91.1 (`golden/flows/deltas.json`,
//! `import-post-steps-run-in-ts`): adding the desktop shortcuts, which it did whether or not the import worked.
//!
//! Quirks copied as the TypeScript has them (todo in `.planning/todos/pending`): the shortcuts are added even for an
//! import that failed, and `error` is the empty text rather than absent for one that did not.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{ExecResult, RunnerHost};
use gamelib_launch::runner::stream::{NullSink, OutputSink};
use gamelib_log::Level;

use super::{disable_logs, log_writer, scrub};
use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::runner::{run_legendary, RunOptions};

/// Whether `c` ends a line for a JavaScript regular expression's `^`, `$` and `.` (a multiline match).
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `text.match(/^.*ERROR:.*$/gm)?.join('')`: each line containing `ERROR:`, joined with nothing between.
pub fn error_lines(text: &str) -> String {
    text.split(is_line_terminator)
        .filter(|line| line.contains("ERROR:"))
        .collect()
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

    let error = format!(
        "{}{}",
        res.error.as_deref().unwrap_or(""),
        error_lines(&res.stderr)
    );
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
    res.error = Some(error);
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_lines_are_joined_with_nothing_between() {
        let text = "[cli] INFO: a\n[cli] ERROR: first\n\n[cli] ERROR: second\r\n[x] ERROR: third";
        assert_eq!(
            error_lines(text),
            "[cli] ERROR: first[cli] ERROR: second[x] ERROR: third"
        );
    }

    #[test]
    fn a_line_without_the_marker_or_in_other_case_is_not_one() {
        assert_eq!(error_lines("ERROR\nerror: x\nan ERROR happened"), "");
        assert_eq!(error_lines(""), "");
    }

    #[test]
    fn the_unicode_line_separators_end_a_line_as_in_js() {
        assert_eq!(
            error_lines("a ERROR: x\u{2028}b ERROR: y"),
            "a ERROR: xb ERROR: y"
        );
    }
}
