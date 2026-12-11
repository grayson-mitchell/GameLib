//! The sign-in probe for Epic (`probeLegendarySession`, `signInProbe/runnerProbes.ts`, and `classifyLegendaryStatus`,
//! `signInProbe/classify.ts`) in Rust (91.1-10, D-11): `legendary status --json`, its output captured and classified.
//!
//! The run has the abort id `signin-probe-legendary` (the TS bound-abort at `SIGN_IN_PROBE_BOUND_MS` ends it by that id),
//! the message prefix `Sign-in probe`, the caller watching the stream (`observe`: the capture is the evidence, never
//! `ExecResult.stderr`, which the runner replaces with `Process exited with code N`) and the runner's error handler
//! skipped. The verdict is `expired` only for a proven authentication failure; every network error, abort, joined spawn,
//! failed run and unparseable output is `unknown`; `healthy` needs positive evidence and is decided last.
//!
//! This module logs nothing: captured output can carry account data, and the classifier has no log path (T-49-09).

use std::sync::{Arc, Mutex};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::OutputSink;
use serde::Serialize;

use crate::command::LegendaryCommand;
use crate::ctx::LegendaryCtx;
use crate::runner::{run_legendary, RunOptions};

/// The abort id of the probe run (`SIGN_IN_PROBE_ABORT_IDS.legendary`).
pub const PROBE_ABORT_ID: &str = "signin-probe-legendary";
/// `EPIC_AUTH_FAILURE_MARKER`: the one evidence shape of `expired`.
pub const AUTH_FAILURE_MARKER: &str = "Stored credentials are no longer valid";
/// `EPIC_NETWORK_FAILURE_MARKER`: a network error is `unknown`, whatever else the output says.
pub const NETWORK_FAILURE_MARKER: &str = "HTTP request for login failed";
/// `SIGN_IN_PROBE_OUTPUT_CAP`: the most output the capture holds, in UTF-16 code units (a JS string's length).
pub const OUTPUT_CAP: usize = 64_000;

/// `SignInProbeOutcome`: what the probe concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProbeVerdict {
    Healthy,
    Expired,
    Unknown,
}

/// `createBoundedOutputCapture`: the run's output, stdout and stderr interleaved as they arrived, bounded; and whether any
/// chunk arrived at all (none means a joined in-flight spawn: the probe did not see it).
#[derive(Default)]
struct Capture {
    held: Mutex<(String, usize, bool)>,
}

impl Capture {
    /// The text, and whether a chunk was seen.
    fn take(&self) -> (String, bool) {
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        (held.0.clone(), held.2)
    }
}

impl OutputSink for Capture {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        held.2 = true;
        for c in text.chars() {
            let units = c.len_utf16();
            if held.1 + units > OUTPUT_CAP {
                break;
            }
            held.0.push(c);
            held.1 += units;
        }
    }
}

/// JavaScript white space, for the `\s` of the classifier's pattern.
fn is_js_space(c: char) -> bool {
    // The set `\s` takes in JavaScript (and `auth::JS_WS` spells as a regex class), here as a `char` test.
    matches!(
        c,
        ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `/"account"\s*:\s*"(?!<not logged in>)[^"]+"/.test(output)`: an `account` member with a non-empty string value that is
/// not `<not logged in>` (which means the credentials vanished mid-probe). Written by hand: the lookahead is not in the
/// `regex` crate, and the match is a scan anyway.
fn has_signed_in_account(output: &str) -> bool {
    let mut from = 0;
    while let Some(found) = output[from..].find("\"account\"") {
        let key_end = from + found + "\"account\"".len();
        let rest = output[key_end..].trim_start_matches(is_js_space);
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start_matches(is_js_space);
            if let Some(value) = rest.strip_prefix('"') {
                if !value.starts_with("<not logged in>")
                    && value.find('"').is_some_and(|end| end > 0)
                {
                    return true;
                }
            }
        }
        // The pattern may match later: go on one byte (the opening quote is ASCII).
        from += found + 1;
    }
    false
}

/// `classifyLegendaryStatus`: first match wins, `aborted` first. `observed` is false when the capture saw no chunk (a
/// joined spawn). Both legendary failure branches (stale credentials, a network error) exit 1 with the same trailing
/// `Log in failed!`, so the exit code cannot tell them apart; the line before it does.
pub fn classify_status(output: &str, observed: bool, errored: bool, aborted: bool) -> ProbeVerdict {
    if aborted || !observed {
        return ProbeVerdict::Unknown;
    }
    if output.contains(AUTH_FAILURE_MARKER) {
        return ProbeVerdict::Expired;
    }
    if output.contains(NETWORK_FAILURE_MARKER) || errored {
        return ProbeVerdict::Unknown;
    }
    if has_signed_in_account(output) {
        return ProbeVerdict::Healthy;
    }
    ProbeVerdict::Unknown
}

/// `probeLegendarySession`: runs `status --json` and classifies what it printed. A run that could not start is `unknown`
/// (the TS `catch`). The bound on the run is the caller's: it ends the run by [`PROBE_ABORT_ID`].
pub async fn probe(ctx: &LegendaryCtx, host: &RunnerHost) -> ProbeVerdict {
    let _registrant = ctx
        .launch
        .engine
        .shutdown
        .register("legendary-signin-probe");
    let capture = Arc::new(Capture::default());
    let command = LegendaryCommand::plain("status").flag("--json");
    let ran = run_legendary(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(PROBE_ABORT_ID.to_string()),
            log_message_prefix: Some("Sign-in probe".to_string()),
            observe: true,
            skip_error_handler: true,
            ..RunOptions::default()
        },
        host,
        capture.clone(),
    )
    .await;
    let Ok(res) = ran else {
        return ProbeVerdict::Unknown;
    };
    let (output, observed) = capture.take();
    classify_status(
        &output,
        observed,
        res.error.is_some(),
        res.abort == Some(true),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(output: &str) -> ProbeVerdict {
        classify_status(output, true, false, false)
    }

    #[test]
    fn a_signed_in_account_is_healthy() {
        assert_eq!(
            verdict(r#"{"account": "Oracle Player"}"#),
            ProbeVerdict::Healthy
        );
        // `\s*` around the colon is any JS white space, newlines included.
        assert_eq!(
            verdict("\"account\"\n\t:\u{A0}\"x\""),
            ProbeVerdict::Healthy
        );
    }

    #[test]
    fn the_account_pattern_needs_a_non_empty_value_that_is_not_the_signed_out_text() {
        assert_eq!(
            verdict(r#"{"account": "<not logged in>"}"#),
            ProbeVerdict::Unknown
        );
        // The lookahead is a prefix test, as in the TS pattern.
        assert_eq!(
            verdict(r#"{"account": "<not logged in> as well"}"#),
            ProbeVerdict::Unknown
        );
        assert_eq!(verdict(r#"{"account": ""}"#), ProbeVerdict::Unknown);
        assert_eq!(verdict(r#"{"account": 5}"#), ProbeVerdict::Unknown);
        assert_eq!(verdict(r#"{"accounts": "x"}"#), ProbeVerdict::Unknown);
        // A later member can still match when an earlier one does not.
        assert_eq!(
            verdict(r#"{"account": "<not logged in>", "account": "Real"}"#),
            ProbeVerdict::Healthy
        );
    }

    #[test]
    fn the_checks_run_in_the_order_the_ts_has() {
        let expired = format!("{AUTH_FAILURE_MARKER}! {NETWORK_FAILURE_MARKER}");
        // Aborted first, then not observed, then the auth marker even with the network marker and a failed run.
        assert_eq!(
            classify_status(&expired, true, true, true),
            ProbeVerdict::Unknown
        );
        assert_eq!(
            classify_status(&expired, false, false, false),
            ProbeVerdict::Unknown
        );
        assert_eq!(
            classify_status(&expired, true, true, false),
            ProbeVerdict::Expired
        );
        // A network error beats a signed-in account; a failed run beats it too.
        let network = format!("{NETWORK_FAILURE_MARKER} {{\"account\": \"x\"}}");
        assert_eq!(verdict(&network), ProbeVerdict::Unknown);
        assert_eq!(
            classify_status(r#"{"account": "x"}"#, true, true, false),
            ProbeVerdict::Unknown
        );
    }

    #[test]
    fn the_capture_is_bounded_in_utf16_units_and_knows_whether_it_saw_anything() {
        let capture = Capture::default();
        assert_eq!(capture.take(), (String::new(), false));
        capture.chunk(Pipe::Stdout, &"a".repeat(OUTPUT_CAP - 1));
        // A character of two units does not fit in the one unit left, and ends the capture's growth.
        capture.chunk(Pipe::Stderr, "\u{1F600}b");
        let (text, observed) = capture.take();
        assert!(observed);
        assert_eq!(text.encode_utf16().count(), OUTPUT_CAP - 1);
        capture.chunk(Pipe::Stderr, "c");
        assert!(capture.take().0.ends_with('c'));
        assert_eq!(capture.take().0.encode_utf16().count(), OUTPUT_CAP);
    }
}
