//! The `gogSignInChanged` one-way frame (D-22): Rust tells the TypeScript sign-in owner that the GOG sign-in state moved.
//!
//! The owner of the sign-in notes (`noteSignInSucceeded`, `noteSignedOut`, `applySignInVerdict`) is still TS until Phase 94,
//! so a change goes to the sidecar as one ack-less frame, in the `steamSignInChanged` shape (`steamsvc_dispatch.rs`):
//! `{kind: "signedIn" | "signedOut" | "verdict", outcome?}`. The payload is labels only: a kind and, for a verdict, one of
//! the three outcome words. Nothing in it is a token, an account name or an id (T-92-88).
//!
//! A frame sent while no UI is installed (the CLI, a headless run) is dropped, which costs a status push and never a state:
//! the next probe re-derives the verdict, and the Rust sign-in epoch has already fenced a stale one (T-92-89). Sending never
//! logs.

use serde_json::{json, Value};

use super::probe::ProbeVerdict;
use crate::ctx::GogCtx;

/// The channel the sign-in changes reach the sidecar on (`sidecarInternal.ts`).
pub const GOG_SIGN_IN_FRAME_CHANNEL: &str = "gogSignInChanged";

/// What changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GogSignInChange {
    /// A sign-in completed: the TS `noteSignInSucceeded('gog')`.
    SignedIn,
    /// A sign-out ran: the TS `noteSignedOut('gog')`.
    SignedOut,
    /// A probe concluded: the TS `applySignInVerdict`. The Rust emitter lands with the probe-pass port (D-22).
    Verdict(ProbeVerdict),
}

/// The outcome word of a verdict, as the TS `SignInProbeOutcome` spells it.
fn outcome_word(verdict: ProbeVerdict) -> &'static str {
    match verdict {
        ProbeVerdict::Healthy => "healthy",
        ProbeVerdict::Expired => "expired",
        ProbeVerdict::Unknown => "unknown",
    }
}

/// The frame payload of one change. Labels only.
pub fn sign_in_payload(change: GogSignInChange) -> Value {
    match change {
        GogSignInChange::SignedIn => json!({ "kind": "signedIn" }),
        GogSignInChange::SignedOut => json!({ "kind": "signedOut" }),
        GogSignInChange::Verdict(verdict) => {
            json!({ "kind": "verdict", "outcome": outcome_word(verdict) })
        }
    }
}

/// Sends one change to the sidecar through the context's UI. With no UI nothing is sent. It never logs.
pub fn send_sign_in_change(ctx: &GogCtx, change: GogSignInChange) {
    if let Some(ui) = ctx.ui() {
        ui.send_to_sidecar(GOG_SIGN_IN_FRAME_CHANNEL, vec![sign_in_payload(change)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_in_or_out_frame_is_its_kind_and_nothing_else() {
        assert_eq!(
            sign_in_payload(GogSignInChange::SignedIn),
            json!({ "kind": "signedIn" })
        );
        assert_eq!(
            sign_in_payload(GogSignInChange::SignedOut),
            json!({ "kind": "signedOut" })
        );
    }

    #[test]
    fn a_verdict_frame_carries_one_of_three_outcome_words() {
        for (verdict, word) in [
            (ProbeVerdict::Healthy, "healthy"),
            (ProbeVerdict::Expired, "expired"),
            (ProbeVerdict::Unknown, "unknown"),
        ] {
            assert_eq!(
                sign_in_payload(GogSignInChange::Verdict(verdict)),
                json!({ "kind": "verdict", "outcome": word })
            );
        }
    }

    #[test]
    fn the_outcome_words_are_the_serialised_verdicts() {
        for verdict in [
            ProbeVerdict::Healthy,
            ProbeVerdict::Expired,
            ProbeVerdict::Unknown,
        ] {
            assert_eq!(json!(verdict), json!(outcome_word(verdict)));
        }
    }
}
