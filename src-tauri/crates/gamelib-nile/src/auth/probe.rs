//! `probeNileSession` (`signInProbe/runnerProbes.ts`) in Rust (92.2-16, D-22): `nile list-updates --json` under the abort id
//! `signin-probe-nile`, its output captured (bounded) and classified, and the answer `{ outcome, epoch }` with the sign-in
//! epoch captured before the run, so the shell's probe pass (answering `WithEpoch`) can tell a probe that a sign-out or a
//! sign-in overtook. The pass applies the answer; the probe sends no frame (delta `nile-probe-answers-only`).
//!
//! The run is [`NileCommand::SignInProbe`]: the same argv as `list-updates`, with the `Sign-in probe` log prefix, an
//! observed stream and the error handler skipped, as `golden/parsers` records the probe's call. The classifier is
//! `classify_nile_output` over the captured output, never over the result's stderr (the runner replaces stderr with
//! `Process exited with code N` on a non-zero exit). A run that could not start or was aborted is `unknown`; the pass ends
//! a probe that overruns its bound by the abort id.
//!
//! The probe logs nothing: captured output can carry tokens, and the TS classifier had no log path either (T-49-09).
//!
//! **Delta `nile-probe-undecryptable-token-is-expired`.** The real `auth-expired` capture (`Traceback`, `ValueError:
//! Padding is incorrect.`, exit 1: nile's stored token cannot be decrypted) classifies `unknown` in the TS, because it holds
//! no `Failed to refresh the token` line, and `unknown` never latches the expiry flag, so the user was never offered a
//! new sign-in. A token nile cannot decrypt is proven unusable by nile itself (the decrypt runs before any request, so it
//! is not a connection problem), and the way out is signing in again. [`classify_probe_output`] answers `expired` for a run
//! that crashed inside nile's `is_token_expired` on bad data ([`token_is_undecryptable`]), whatever the wording: a token
//! scrambled on 2026-12-23 said `PKCS#7 padding is incorrect.` where the capture says `Padding is incorrect.`. It sits above `classify_nile_output`, which stays byte for byte the TS classifier `golden/classify` pins.
//!
//! **Delta `nile-probe-missing-token-is-expired`.** An account file with no token file cannot work, and what nile says
//! then depends on the run: some exit before they need a token, others crash on the empty values. So after the run the
//! probe looks for the file (`user::token_file_missing`) and answers `expired` when it is not there, whatever the output
//! said.
//!
//! **Delta `nile-probe-answers-only`.** The TS pass applied its own answer; 92.2-16 also sent a `verdict` frame. 92.3 keeps
//! only the answer: a probe a sign-in or sign-out overtook is stale, and the caller fences on the epoch it is handed.

use std::sync::{Arc, Mutex};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_signin::SignInProbeOutcome;

use super::{epoch, user};
use crate::command::NileCommand;
use crate::ctx::NileCtx;
use crate::parse::classify::{classify_nile_output, ClassifierInput, OutputCapture};
use crate::runner::{run_nile, RunOptions};

/// The header of a Python traceback (the same literal the transcript recorder counts).
pub const TRACEBACK_MARKER: &str = "Traceback (most recent call last)";
/// The traceback frame of nile's `is_token_expired` (`nile/api/authorization.py`). It reads the account's user id, which the
/// caller has just read, then decrypts and parses the stored token, and makes no request.
pub const TOKEN_READ_FRAME: &str = ", in is_token_expired";
/// How a Python traceback names data that does not decrypt or parse. `ValueError` covers every wording nile 1.2.0 gives for
/// a damaged token file (`Padding is incorrect.`, `PKCS#7 padding is incorrect.`, `Incorrect IV length ...`, `Data must be
/// padded ...`, `Data must be aligned ...`). An `OSError` such as `PermissionError` is not here: the file may be fine.
pub const BAD_DATA_ERRORS: [&str; 3] = [
    "ValueError:",
    "UnicodeDecodeError:",
    "json.decoder.JSONDecodeError:",
];

/// What the probe concluded and the epoch it began under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeAnswer {
    pub outcome: SignInProbeOutcome,
    pub epoch: u64,
}

/// The probe's verdict: `classify_nile_output`, then the undecryptable-token delta (see the module comment).
pub fn classify_probe_output(input: ClassifierInput<'_>) -> SignInProbeOutcome {
    let outcome = classify_nile_output(input);
    if outcome == SignInProbeOutcome::Unknown && token_is_undecryptable(input) {
        return SignInProbeOutcome::Expired;
    }
    outcome
}

/// Whether a run ended because nile could not decrypt its stored token: an observed, errored, un-aborted run whose output
/// holds a traceback through [`TOKEN_READ_FRAME`] that ends in one of [`BAD_DATA_ERRORS`]. Shared by the probe and the library sync, which is the only run
/// that reaches the token when no Amazon game is installed.
pub(crate) fn token_is_undecryptable(input: ClassifierInput<'_>) -> bool {
    if !input.observed || !input.errored || input.aborted {
        return false;
    }
    let Some((_, trace)) = input.output.split_once(TRACEBACK_MARKER) else {
        return false;
    };
    let Some((_, below)) = trace.split_once(TOKEN_READ_FRAME) else {
        return false;
    };
    below
        .lines()
        .any(|line| BAD_DATA_ERRORS.iter().any(|error| line.starts_with(error)))
}

/// `createBoundedOutputCapture` as an output sink: stdout and stderr interleaved as they arrive, bounded.
#[derive(Default)]
pub(crate) struct ProbeCapture {
    held: Mutex<OutputCapture>,
}

impl ProbeCapture {
    /// The text held so far and whether a chunk was seen (none means a joined spawn).
    pub(crate) fn take(&self) -> (String, bool) {
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        (held.text().to_string(), held.observed())
    }
}

impl OutputSink for ProbeCapture {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        self.held
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .on_output(text);
    }
}

/// `probeNileSession`: see the module comment. Never fails: a run that could not start is `unknown`.
pub async fn probe_session(ctx: &NileCtx, host: &RunnerHost) -> ProbeAnswer {
    let began_at = epoch(ctx);
    let capture = Arc::new(ProbeCapture::default());
    let outcome = match run_nile(
        ctx,
        &NileCommand::SignInProbe,
        RunOptions::default(),
        host,
        capture.clone(),
    )
    .await
    {
        Err(_) => SignInProbeOutcome::Unknown,
        Ok(res) => {
            let (output, observed) = capture.take();
            classify_probe_output(ClassifierInput {
                output: &output,
                observed,
                errored: res.error.is_some(),
                aborted: res.abort == Some(true),
            })
        }
    };
    // delta nile-probe-missing-token-is-expired
    let outcome = if user::token_file_missing(ctx) {
        SignInProbeOutcome::Expired
    } else {
        outcome
    };
    ProbeAnswer {
        outcome,
        epoch: began_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACE: &str = "Traceback (most recent call last):\n  File \"cli.py\", line 148, in handle_library\n  File \"nile/api/authorization.py\", line 171, in is_token_expired\n  File \"nile/utils/config.py\", line 152, in get\nValueError: Padding is incorrect.\n[PYI-1:ERROR] Failed to execute script 'cli' due to unhandled exception!\n";

    fn input(output: &str) -> ClassifierInput<'_> {
        ClassifierInput {
            output,
            observed: true,
            errored: true,
            aborted: false,
        }
    }

    #[test]
    fn an_undecryptable_token_is_expired_only_for_an_observed_errored_run() {
        assert_eq!(
            classify_nile_output(input(TRACE)),
            SignInProbeOutcome::Unknown
        );
        assert_eq!(
            classify_probe_output(input(TRACE)),
            SignInProbeOutcome::Expired
        );
        let mut aborted = input(TRACE);
        aborted.aborted = true;
        assert_eq!(classify_probe_output(aborted), SignInProbeOutcome::Unknown);
        let mut joined = input(TRACE);
        joined.observed = false;
        assert_eq!(classify_probe_output(joined), SignInProbeOutcome::Unknown);
        let mut clean_exit = input(TRACE);
        clean_exit.errored = false;
        assert_eq!(
            classify_probe_output(clean_exit),
            SignInProbeOutcome::Healthy
        );
    }

    fn token_read_crash(error: &str) -> String {
        format!("Traceback (most recent call last):\n  File \"cli.py\", line 148, in handle_library\n  File \"nile/api/authorization.py\", line 171, in is_token_expired\n  File \"nile/utils/config.py\", line 152, in get\n{error}\n")
    }

    /// The errors nile 1.2.0 gave on 2026-12-23 for token files damaged in different ways, plus the two its source can raise
    /// after a decrypt that happens to unpad.
    #[test]
    fn every_way_a_damaged_token_fails_to_read_is_expired() {
        for error in [
            "ValueError: Padding is incorrect.",
            "ValueError: PKCS#7 padding is incorrect.",
            "ValueError: Incorrect IV length (it must be 16 bytes long)",
            "ValueError: Data must be padded to 16 byte boundary in CBC mode",
            "ValueError: Data must be aligned to block boundary in ECB mode",
            "UnicodeDecodeError: 'utf-8' codec can't decode byte 0xff in position 0: invalid start byte",
            "json.decoder.JSONDecodeError: Expecting value: line 1 column 1 (char 0)",
        ] {
            for crash in [token_read_crash(error), token_read_crash(error).replace('\n', "\r\n")] {
                assert_eq!(
                    classify_probe_output(input(&crash)),
                    SignInProbeOutcome::Expired,
                    "{error}"
                );
            }
        }
    }

    /// A token file another process holds, or that a permission hides, may be a good one.
    #[test]
    fn a_token_file_that_could_not_be_opened_is_not_proof() {
        let crash = token_read_crash("PermissionError: [Errno 13] Permission denied: 'x'");
        assert_eq!(
            classify_probe_output(input(&crash)),
            SignInProbeOutcome::Unknown
        );
    }

    #[test]
    fn a_traceback_alone_or_a_padding_line_alone_is_not_proof() {
        for output in [
            "Traceback (most recent call last):\n  File \"x\"\nKeyError: 'y'\n",
            "ValueError: Padding is incorrect.\n",
            // Another file nile reads is damaged, not the token.
            "Traceback (most recent call last):\n  File \"nile/utils/config.py\", line 136, in get\njson.decoder.JSONDecodeError: Expecting value: line 1 column 1 (char 0)\n",
            "",
        ] {
            assert_eq!(
                classify_probe_output(input(output)),
                classify_nile_output(input(output)),
                "{output:?}"
            );
        }
    }

    #[test]
    fn every_other_verdict_is_the_ts_classifiers() {
        let refused = "Failed to refresh the token <Response [401]>";
        assert_eq!(
            classify_probe_output(input(refused)),
            SignInProbeOutcome::Expired
        );
        let transient = "Failed to refresh the token <Response [503]>";
        assert_eq!(
            classify_probe_output(input(transient)),
            SignInProbeOutcome::Unknown
        );
    }
}
