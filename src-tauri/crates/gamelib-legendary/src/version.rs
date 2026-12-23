//! `legendary_version` (98.1-11): `legendary --version`, the version and codename the settings page shows.
//!
//! The run goes through the crate's runner, so it is a `gamelib-proc` Helper: it dies with GameLib, and it is ended at
//! [`VERSION_TIMEOUT`], which is a bound on the whole probe and not on the child's silence. Every failure answers
//! [`INVALID`]; no log line of this op carries the output.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::OutputSink;

use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::runner::{run_legendary, RunOptions};

/// The whole probe's bound. Not the 5 s the TS copied from comet, a single static binary: legendary is a PyInstaller build, and
/// its first start after an install or an update (unpacking, a virus or Gatekeeper scan) can take longer (91.2 review WR-33).
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(20);
/// How long an ended run is given to answer before it is dropped.
const ABORT_GRACE: Duration = Duration::from_millis(500);
/// The answer for a probe that failed to start, exited non-zero, ran past its bound or printed something else.
pub const INVALID: &str = "invalid";

/// One abort id per probe, so ending one never ends another.
static ABORT_SEQ: AtomicU64 = AtomicU64::new(0);

/// The run's result carries the output; nothing watches the stream.
struct Unwatched;

impl OutputSink for Unwatched {
    fn chunk(&self, _pipe: Pipe, _text: &str) {}
}

/// `<version> <codename>` of the legendary binary, or [`INVALID`].
pub async fn version(ctx: &LegendaryCtx, host: &RunnerHost) -> String {
    version_bounded(ctx, host, VERSION_TIMEOUT).await
}

/// [`version`] under a bound of the caller's (the tests pass a short one).
pub async fn version_bounded(ctx: &LegendaryCtx, host: &RunnerHost, bound: Duration) -> String {
    let id = format!(
        "legendary-version-{}",
        ABORT_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let command = LegendaryCommand::without_subcommand().flag("--version");
    let run = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(id.clone()),
            // Never joined onto another caller's run, whose bound would not be this one.
            observe: true,
            // A failed probe is an answer, not something to tell the user about.
            skip_error_handler: true,
            ..RunOptions::default()
        },
        host,
        Arc::new(Unwatched),
    );
    tokio::pin!(run);
    tokio::select! {
        done = &mut run => match done {
            Ok(result) if result.error.is_none() && result.abort != Some(true) => {
                parse_version(&result.stdout).unwrap_or_else(|| INVALID.to_string())
            }
            _ => INVALID.to_string(),
        },
        _ = tokio::time::sleep(bound) => {
            ctx.runner().abort_run(&ctx.launch, &id);
            // The kill has been asked for; the run's own answer no longer matters.
            let _ = tokio::time::timeout(ABORT_GRACE, &mut run).await;
            INVALID.to_string()
        }
    }
}

/// The TS `/"([\d.]*)".*"(.*)"$/m` over `legendary version "0.20.33", codename "Undue Alarm"`: `<version> <codename>`
/// from the first line that matches, `None` when no line does or that line has an empty version or codename.
pub fn parse_version(stdout: &str) -> Option<String> {
    let (version, codename) = stdout
        .split(['\n', '\r', '\u{2028}', '\u{2029}'])
        .find_map(match_line)?;
    (!version.is_empty() && !codename.is_empty()).then(|| format!("{version} {codename}"))
}

/// The pattern's two groups on one line: a quoted run of digits and dots, then the last quoted text, which ends the
/// line.
fn match_line(line: &str) -> Option<(&str, &str)> {
    let body = line.strip_suffix('"')?;
    let codename_quote = body.rfind('"')?;
    body.match_indices('"').find_map(|(open, _)| {
        let rest = &body[open + 1..];
        let length = rest.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let close = open + 1 + length;
        (rest[length..].starts_with('"') && close < codename_quote)
            .then(|| (&rest[..length], &body[codename_quote + 1..]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legendary_version_parses_as_the_typescript_pattern_did() {
        let line = "legendary version \"0.20.33\", codename \"Undue Alarm\"";
        let answer = Some("0.20.33 Undue Alarm".to_string());
        assert_eq!(parse_version(line), answer);
        assert_eq!(parse_version(&format!("warning\r\n{line}\r\n")), answer);
        assert_eq!(parse_version(&format!("{line} ")), None);
        assert_eq!(
            parse_version("version \"\", codename \"Undue Alarm\""),
            None
        );
        assert_eq!(parse_version("version \"0.20.33\", codename \"\""), None);
        assert_eq!(parse_version("version \"0.20.33b\", codename \"X\""), None);
        assert_eq!(parse_version("\"0.20.33\""), None);
        assert_eq!(parse_version(""), None);
    }
}
