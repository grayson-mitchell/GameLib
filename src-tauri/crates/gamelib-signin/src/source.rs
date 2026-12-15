//! What one store hands the probe pass (`VerdictSource`) and the narrowing of the Rust answers the real sources
//! will produce in 92.3 (`runnerProbes.ts`: `probeGogSession`, `probeLegendarySession`).
//!
//! The pass knows nothing of runners, keyrings or sessions: it asks a source whether the store is signed in, runs
//! its probe, and aborts it at the bound. The five real sources (legendary, GOG, nile, Humble, Steam) arrive in
//! 92.3 and answer exactly what the contract in [`ProbeAnswer`] says.

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

use crate::store::{SignInProbeOutcome, SignInStore};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A probe or a logged-in read that failed: the shell not ready, a lost reply, a throw. The pass counts a failed
/// logged-in read as signed out for that pass and a failed probe as `unknown` (never a write). Carries no text:
/// a runner's output can hold a token (T-49-15), so nothing from the failure is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SourceError;

/// What a settled probe answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeAnswer {
    /// The outcome alone (Epic, Amazon, Steam): the pass applies the verdict.
    Outcome(SignInProbeOutcome),
    /// GOG: the outcome plus the Rust-owned session epoch the run began under (`None` when Rust did not answer a
    /// usable one, which leaves the Rust fence out and keeps the pass's own). The pass observes it before the verdict.
    WithEpoch {
        outcome: SignInProbeOutcome,
        epoch: Option<u64>,
    },
    /// Humble: Rust applied the verdict itself and says whether it landed (`false` when a sign-in or sign-out
    /// moved the session while the probe ran). The pass records the outcome and applies no verdict.
    Applied {
        outcome: SignInProbeOutcome,
        applied: bool,
    },
}

impl ProbeAnswer {
    pub fn outcome(self) -> SignInProbeOutcome {
        match self {
            ProbeAnswer::Outcome(outcome)
            | ProbeAnswer::WithEpoch { outcome, .. }
            | ProbeAnswer::Applied { outcome, .. } => outcome,
        }
    }
}

/// One store's side of the pass. Held behind an `Arc` so the pass can start a probe and abort it from the bound.
pub trait VerdictSource: Send + Sync {
    fn store(&self) -> SignInStore;
    /// The store's own signed-in flag; a store that is not signed in is not probed. An `Err` counts as signed out
    /// for this pass only.
    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>>;
    /// Runs the probe. Must not spawn work the abort cannot end: the pass calls [`VerdictSource::abort`] at the bound
    /// and when the shutdown token is cancelled, and drops this future right after.
    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>>;
    /// Ends the probe's child or request (by its abort id). Best effort, idempotent, never blocks.
    fn abort(&self);
}

/// The abort id each spawn-based probe runs under (`SIGN_IN_PROBE_ABORT_IDS`): unique per probe or the existing GOG
/// id, so a bound abort can never end an unrelated runner command. Humble and Steam run no abortable child.
pub fn probe_abort_id(store: SignInStore) -> Option<&'static str> {
    match store {
        SignInStore::Legendary => Some("signin-probe-legendary"),
        SignInStore::Nile => Some("signin-probe-nile"),
        SignInStore::Gog => Some("gogdl-get-credentials"),
        SignInStore::Humble | SignInStore::Steam => None,
    }
}

/// The Rust commands the narrowing below reads (92.3 invokes them with no arguments).
pub const GOG_PROBE_COMMAND: &str = "gog_probe_session";
pub const LEGENDARY_PROBE_COMMAND: &str = "legendary_probe";

fn outcome_of(value: &Value) -> Option<SignInProbeOutcome> {
    match value.as_str()? {
        "healthy" => Some(SignInProbeOutcome::Healthy),
        "expired" => Some(SignInProbeOutcome::Expired),
        "unknown" => Some(SignInProbeOutcome::Unknown),
        _ => None,
    }
}

/// `probeGogSession`: Rust's `{ verdict, epoch }` answer, narrowed. A rejected call, a non-object, or a verdict outside
/// the three is `unknown` with no epoch; an epoch that is not a non-negative integer is dropped (the verdict stays).
pub fn narrow_gog_answer(answer: Result<Value, SourceError>) -> ProbeAnswer {
    let unanswered = ProbeAnswer::WithEpoch {
        outcome: SignInProbeOutcome::Unknown,
        epoch: None,
    };
    let Ok(Value::Object(fields)) = answer else {
        return unanswered;
    };
    let Some(outcome) = fields.get("verdict").and_then(outcome_of) else {
        return unanswered;
    };
    let epoch = fields.get("epoch").and_then(|epoch| {
        let number = epoch.as_number()?;
        number.as_u64().or_else(|| {
            // JavaScript's `Number.isInteger`: 3.0 is an integer, 1.5 and -1 are not.
            let float = number.as_f64()?;
            (float >= 0.0 && float.fract() == 0.0 && float < 9_007_199_254_740_992.0)
                .then_some(float as u64)
        })
    });
    ProbeAnswer::WithEpoch { outcome, epoch }
}

/// `probeLegendarySession`: Rust answers the verdict as a bare string; only `healthy` and `expired` count, anything
/// else (including `stale`, `unknown`, a non-string, a rejected call) is `unknown`.
pub fn narrow_legendary_answer(answer: Result<Value, SourceError>) -> ProbeAnswer {
    let outcome = match answer.ok().as_ref().and_then(outcome_of) {
        Some(outcome @ (SignInProbeOutcome::Healthy | SignInProbeOutcome::Expired)) => outcome,
        _ => SignInProbeOutcome::Unknown,
    };
    ProbeAnswer::Outcome(outcome)
}
