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
//! is not a connection problem), and the way out is signing in again. [`classify_probe_output`] answers `expired` for that
//! one shape: an observed, errored, un-aborted run whose output holds both the traceback header and the padding error. It
//! sits above `classify_nile_output`, which stays byte for byte the TS classifier `golden/classify` pins.
//!
//! **Delta `nile-probe-answers-only`.** The TS pass applied its own answer; 92.2-16 also sent a `verdict` frame. 92.3 keeps
//! only the answer: a probe a sign-in or sign-out overtook is stale, and the caller fences on the epoch it is handed.

use std::sync::{Arc, Mutex};

use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::OutputSink;
use gamelib_signin::SignInProbeOutcome;

use super::epoch;
use crate::command::NileCommand;
use crate::ctx::NileCtx;
use crate::parse::classify::{classify_nile_output, ClassifierInput, OutputCapture};
use crate::runner::{run_nile, RunOptions};

/// The header of a Python traceback (the same literal the transcript recorder counts).
pub const TRACEBACK_MARKER: &str = "Traceback (most recent call last)";
/// What `Crypto.Util.Padding.unpad` raises when nile's stored token does not decrypt (`ValueError: Padding is incorrect.`).
pub const UNDECRYPTABLE_TOKEN_MARKER: &str = "ValueError: Padding is incorrect";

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
/// holds both the traceback header and the padding error. Shared by the probe and the library sync, which is the only run
/// that reaches the token when no Amazon game is installed.
pub(crate) fn token_is_undecryptable(input: ClassifierInput<'_>) -> bool {
    input.observed
        && input.errored
        && !input.aborted
        && input.output.contains(TRACEBACK_MARKER)
        && input.output.contains(UNDECRYPTABLE_TOKEN_MARKER)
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
    ProbeAnswer {
        outcome,
        epoch: began_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACE: &str = "Traceback (most recent call last):\n  File \"cli.py\", line 1, in <module>\nValueError: Padding is incorrect.\n[PYI-1:ERROR] Failed to execute script 'cli' due to unhandled exception!\n";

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

    #[test]
    fn a_traceback_alone_or_a_padding_line_alone_is_not_proof() {
        for output in [
            "Traceback (most recent call last):\n  File \"x\"\nKeyError: 'y'\n",
            "ValueError: Padding is incorrect.\n",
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
