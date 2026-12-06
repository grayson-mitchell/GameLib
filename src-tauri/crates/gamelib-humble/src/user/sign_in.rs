//! The Humble sign-in state, with one owner (D-24): the epoch, the `humbleSignInChanged` frame to the
//! sidecar and the Humble verdict.
//!
//! Rust is the only writer of the `expired` flag, `userData` and the epoch. The epoch is bumped on a
//! completed sign-in and on a disconnect (the TypeScript's `noteSignInSucceeded` and `noteSignedOut`),
//! and each bump sends one frame so the TypeScript pass, which still owns the other four stores, hears
//! that Humble's state moved. A probe captures the epoch before it starts and applies its verdict only
//! while the epoch is the same: a probe that began before a sign-in finished must not re-latch `expired`
//! on the fresh session (T-49-10).
//!
//! The verdict is `applySignInVerdict`'s Humble arm: `expired` latches the flag, `healthy` deletes it,
//! `unknown` never writes ("we could not tell" is not evidence of a signed-out store). The push is the
//! display-safe `humbleAuthState` shape: no cookie, no token (T-94-53).

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Map, Value};

use super::probe::{probe_session, ProbeOutcome, ProbeTrigger};
use crate::ctx::HumbleCtx;
use crate::stores::{clear_config_flag, load_config, set_config_flag, ConfigFlag};

/// The channel the frame travels on to the sidecar.
pub const SIGN_IN_FRAME_CHANNEL: &str = "humbleSignInChanged";

/// The channel the display-safe state is pushed to the renderer on.
pub const AUTH_STATE_CHANNEL: &str = "humbleAuthState";

/// The counter fencing a probe against a sign-in or a sign-out that lands while it runs.
#[derive(Debug, Default)]
pub struct HumbleSignIn {
    epoch: AtomicU64,
}

impl HumbleSignIn {
    /// The epoch a probe captures before it starts.
    pub fn capture(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    /// Whether `epoch` is still the current one.
    pub fn is_current(&self, epoch: u64) -> bool {
        self.capture() == epoch
    }

    fn bump(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }
}

/// What a bump tells the sidecar's outcome owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInNote {
    SignedIn,
    SignedOut,
}

impl SignInNote {
    pub fn word(self) -> &'static str {
        match self {
            SignInNote::SignedIn => "signedIn",
            SignInNote::SignedOut => "signedOut",
        }
    }
}

/// The frame's argument: `{ isLoggedIn, note }`, the note `null` for a state change that is neither.
/// Nothing else rides in it: no cookie, no token, no name.
pub fn frame_args(is_logged_in: bool, note: Option<SignInNote>) -> Value {
    json!({
        "isLoggedIn": is_logged_in,
        "note": note.map(SignInNote::word),
    })
}

fn send_frame(ctx: &HumbleCtx, is_logged_in: bool, note: Option<SignInNote>) {
    if let Some(ui) = &ctx.ui {
        ui.send_to_sidecar(SIGN_IN_FRAME_CHANNEL, vec![frame_args(is_logged_in, note)]);
    }
}

/// A completed sign-in outranks any probe that began earlier: bumps the epoch and sends the frame.
pub fn note_signed_in(ctx: &HumbleCtx) {
    ctx.sign_in.bump();
    send_frame(ctx, true, Some(SignInNote::SignedIn));
}

/// A disconnect fences any probe that began before it: bumps the epoch and sends the frame.
pub fn note_signed_out(ctx: &HumbleCtx) {
    ctx.sign_in.bump();
    send_frame(ctx, false, Some(SignInNote::SignedOut));
}

/// The cookie-free `humbleAuthState` shape: `username` only when `userData` holds one.
pub fn auth_state_value(username: Option<&str>, expired: bool) -> Value {
    let mut state = Map::new();
    state.insert("isLoggedIn".to_string(), Value::Bool(true));
    if let Some(username) = username {
        state.insert("username".to_string(), Value::String(username.to_string()));
    }
    state.insert("expired".to_string(), Value::Bool(expired));
    Value::Object(state)
}

/// Pushes `humbleAuthState` for a signed-in account, with the stored username when there is one.
pub fn push_auth_state(ctx: &HumbleCtx, expired: bool) {
    let username = load_config(ctx).ok().and_then(|config| config.username);
    ctx.emitter.emit(
        AUTH_STATE_CHANNEL,
        vec![auth_state_value(username.as_deref(), expired)],
    );
}

/// What applying a verdict did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdictResult {
    Latched,
    Cleared,
    Unchanged,
    /// The epoch moved since the probe began: nothing was written or pushed.
    Stale,
}

impl VerdictResult {
    pub fn word(self) -> &'static str {
        match self {
            VerdictResult::Latched => "latched",
            VerdictResult::Cleared => "cleared",
            VerdictResult::Unchanged => "unchanged",
            VerdictResult::Stale => "stale",
        }
    }
}

/// `applySignInVerdict` for Humble. Order of checks: a moved epoch is `stale` first, then `unknown` is
/// `unchanged`, then write-if-changed (a second identical verdict writes and pushes nothing).
pub fn apply_verdict(ctx: &HumbleCtx, outcome: ProbeOutcome, epoch_at_start: u64) -> VerdictResult {
    let result = decide(ctx, outcome, epoch_at_start);
    ctx.info(&format!("[signInProbe] humble verdict={}", result.word()));
    result
}

fn decide(ctx: &HumbleCtx, outcome: ProbeOutcome, epoch_at_start: u64) -> VerdictResult {
    if !ctx.sign_in.is_current(epoch_at_start) {
        return VerdictResult::Stale;
    }
    if outcome == ProbeOutcome::Unknown {
        return VerdictResult::Unchanged;
    }
    // A config file this host cannot read is never overwritten: no verdict is applied to it.
    let Some(config) = load_config(ctx).ok() else {
        ctx.warn("humble verdict: the config store is unreadable");
        return VerdictResult::Unchanged;
    };
    let latched = config.expired == Some(true);
    match outcome {
        ProbeOutcome::Expired => {
            if latched {
                return VerdictResult::Unchanged;
            }
            if set_config_flag(ctx, ConfigFlag::Expired, true).is_err() {
                ctx.warn("humble verdict: the expired flag could not be written");
                return VerdictResult::Unchanged;
            }
            push_auth_state(ctx, true);
            VerdictResult::Latched
        }
        ProbeOutcome::Healthy => {
            if !latched {
                return VerdictResult::Unchanged;
            }
            if clear_config_flag(ctx, ConfigFlag::Expired).is_err() {
                ctx.warn("humble verdict: the expired flag could not be cleared");
                return VerdictResult::Unchanged;
            }
            push_auth_state(ctx, false);
            VerdictResult::Cleared
        }
        ProbeOutcome::Unknown => VerdictResult::Unchanged,
    }
}

/// The answer of `humble_sign_in_probe`: the probe's outcome, and whether its verdict was applied
/// (`false` when a sign-in or a sign-out landed while the probe ran).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInProbeAnswer {
    pub outcome: ProbeOutcome,
    pub applied: bool,
}

impl SignInProbeAnswer {
    pub fn to_value(self) -> Value {
        json!({ "outcome": self.outcome.word(), "applied": self.applied })
    }
}

/// The sign-in probe the TypeScript pass asks Rust to run (D-24): captures the epoch, reads the stored
/// session through the three-state read under `trigger`, decides from `session-status` and applies the
/// verdict. The read and the request are bounded by the adapter; this adds no unbounded work.
pub async fn sign_in_probe(ctx: &HumbleCtx, trigger: ProbeTrigger) -> SignInProbeAnswer {
    let epoch = ctx.sign_in.capture();
    let outcome = probe_session(ctx, trigger).await;
    let result = apply_verdict(ctx, outcome, epoch);
    SignInProbeAnswer {
        outcome,
        applied: result != VerdictResult::Stale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_carries_a_flag_and_a_note_and_nothing_else() {
        assert_eq!(
            frame_args(true, Some(SignInNote::SignedIn)),
            json!({ "isLoggedIn": true, "note": "signedIn" })
        );
        assert_eq!(
            frame_args(false, Some(SignInNote::SignedOut)),
            json!({ "isLoggedIn": false, "note": "signedOut" })
        );
        assert_eq!(
            frame_args(true, None),
            json!({ "isLoggedIn": true, "note": null })
        );
    }

    #[test]
    fn the_epoch_fences_a_capture_taken_before_a_bump() {
        let sign_in = HumbleSignIn::default();
        let before = sign_in.capture();
        assert!(sign_in.is_current(before));
        sign_in.bump();
        assert!(!sign_in.is_current(before));
        assert!(sign_in.is_current(sign_in.capture()));
    }

    #[test]
    fn the_auth_state_has_a_username_only_when_one_is_stored() {
        assert_eq!(
            auth_state_value(None, true),
            json!({ "isLoggedIn": true, "expired": true })
        );
        assert_eq!(
            auth_state_value(Some("a"), false),
            json!({ "isLoggedIn": true, "username": "a", "expired": false })
        );
    }
}
