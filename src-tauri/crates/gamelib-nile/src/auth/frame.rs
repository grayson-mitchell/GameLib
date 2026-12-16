//! The `nileSignInChanged` one-way frame (D-14, D-22): Rust tells the TypeScript sign-in owner that the Amazon sign-in
//! state moved.
//!
//! The owner of the sign-in notes (`noteSignInSucceeded`, `noteSignedOut`, `applySignInVerdict`) is the shell's sign-in
//! owner (92.3-08, 92.3-14, delta `nile-sign-in-outcome-notes-are-the-shells`): a change goes to the sidecar as one ack-less
//! frame, in `gogSignInChanged`'s shape: `{kind: "signedIn" | "signedOut" | "verdict", outcome?}`. The sign-in and the
//! sign-out send theirs; the probe sends none and answers (delta `nile-probe-answers-only`), and a library refresh that proves
//! the credential sends the `verdict`. The payload is labels only: a kind and, for a verdict, one of the three outcome
//! words. Nothing in it is a token, an account name or an id.
//!
//! A frame sent while no UI is installed (the CLI, a headless run) is dropped, which costs a status push and never a
//! state: the next probe re-derives the verdict, and the Rust sign-in epoch has already fenced a stale one. Sending
//! never logs. The TS listener and its entry in the sidecar's channel contract are 92.3's.

use gamelib_signin::SignInProbeOutcome;
use serde_json::{json, Value};

use crate::ctx::NileCtx;

/// The channel the sign-in changes reach the sidecar on.
pub const NILE_SIGN_IN_FRAME_CHANNEL: &str = "nileSignInChanged";

/// What changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NileSignInChange {
    /// A sign-in completed: the TS `noteSignInSucceeded('nile')`.
    SignedIn,
    /// A sign-out ran, or a stale account was removed: the TS `noteSignedOut('nile')`.
    SignedOut,
    /// A library refresh proved the credential: the TS `applySignInVerdict`. The probe op does not send it.
    Verdict(SignInProbeOutcome),
}

/// The outcome word of a verdict, as the TS `SignInProbeOutcome` spells it.
pub fn outcome_word(outcome: SignInProbeOutcome) -> &'static str {
    match outcome {
        SignInProbeOutcome::Healthy => "healthy",
        SignInProbeOutcome::Expired => "expired",
        SignInProbeOutcome::Unknown => "unknown",
    }
}

/// The frame payload of one change. Labels only.
pub fn sign_in_payload(change: NileSignInChange) -> Value {
    match change {
        NileSignInChange::SignedIn => json!({ "kind": "signedIn" }),
        NileSignInChange::SignedOut => json!({ "kind": "signedOut" }),
        NileSignInChange::Verdict(outcome) => {
            json!({ "kind": "verdict", "outcome": outcome_word(outcome) })
        }
    }
}

/// Sends one change to the sidecar through the context's UI. With no UI nothing is sent. It never logs.
pub fn send_sign_in_change(ctx: &NileCtx, change: NileSignInChange) {
    if let Some(ui) = ctx.ui() {
        ui.send_to_sidecar(NILE_SIGN_IN_FRAME_CHANNEL, vec![sign_in_payload(change)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_in_or_out_frame_is_its_kind_and_nothing_else() {
        assert_eq!(
            sign_in_payload(NileSignInChange::SignedIn),
            json!({ "kind": "signedIn" })
        );
        assert_eq!(
            sign_in_payload(NileSignInChange::SignedOut),
            json!({ "kind": "signedOut" })
        );
    }

    #[test]
    fn a_verdict_frame_carries_one_of_three_outcome_words() {
        for (outcome, word) in [
            (SignInProbeOutcome::Healthy, "healthy"),
            (SignInProbeOutcome::Expired, "expired"),
            (SignInProbeOutcome::Unknown, "unknown"),
        ] {
            assert_eq!(
                sign_in_payload(NileSignInChange::Verdict(outcome)),
                json!({ "kind": "verdict", "outcome": word })
            );
        }
    }
}
