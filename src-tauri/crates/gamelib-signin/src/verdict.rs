//! `applySignInVerdict`: the single place the probe pass writes a verdict (`verdict.ts`).
//!
//! Order of checks: a moved epoch is `Stale` first (a probe that began before a sign-in completed must not re-set
//! `expired` on the fresh session), then `Unknown` is `Unchanged` (it never writes: "could not tell" is not evidence
//! of a signed-out store), then write-if-changed. The TypeScript pushes no frame from the verdict (the goldens'
//! `frames` are empty: the flag stores' own change notification is the renderer's signal), so neither does this.
//! This module never touches AppSettings, so a dismiss written during a pass cannot be clobbered by it.

use crate::epochs::Epochs;
use crate::store::{FlagStore, SignInProbeOutcome, VerdictStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInVerdict {
    Latched,
    Cleared,
    Unchanged,
    Stale,
}

impl SignInVerdict {
    /// The TypeScript's result label.
    pub fn label(self) -> &'static str {
        match self {
            SignInVerdict::Latched => "latched",
            SignInVerdict::Cleared => "cleared",
            SignInVerdict::Unchanged => "unchanged",
            SignInVerdict::Stale => "stale",
        }
    }
}

/// The persisted key a store's flag lives under: Steam's is `credentialsMissing`, the rest `expired`.
pub fn flag_key(store: VerdictStore) -> &'static str {
    match store {
        VerdictStore::Steam => "credentialsMissing",
        _ => "expired",
    }
}

pub fn apply_verdict(
    store: VerdictStore,
    outcome: SignInProbeOutcome,
    captured_epoch: u64,
    epochs: &Epochs,
    flags: &dyn FlagStore,
) -> SignInVerdict {
    apply_verdict_then(store, outcome, captured_epoch, epochs, flags, || ())
}

/// [`apply_verdict`], then `then` (the pass records the store's outcome there), all behind the epoch fence
/// ([`Epochs::guarded`]): the check, the flag write and `then` are one step a sign-in on another thread cannot split.
/// `then` does not run on a `Stale` verdict.
pub fn apply_verdict_then(
    store: VerdictStore,
    outcome: SignInProbeOutcome,
    captured_epoch: u64,
    epochs: &Epochs,
    flags: &dyn FlagStore,
    then: impl FnOnce(),
) -> SignInVerdict {
    epochs
        .guarded(store.into(), captured_epoch, || {
            let verdict = decide_and_write(store, outcome, flags);
            then();
            verdict
        })
        .unwrap_or(SignInVerdict::Stale)
}

fn decide_and_write(
    store: VerdictStore,
    outcome: SignInProbeOutcome,
    flags: &dyn FlagStore,
) -> SignInVerdict {
    let is_set = flags.expired(store) == Some(true);
    match outcome {
        SignInProbeOutcome::Unknown => SignInVerdict::Unchanged,
        SignInProbeOutcome::Expired if is_set => SignInVerdict::Unchanged,
        SignInProbeOutcome::Expired => {
            flags.set_expired(store, true);
            SignInVerdict::Latched
        }
        SignInProbeOutcome::Healthy if !is_set => SignInVerdict::Unchanged,
        SignInProbeOutcome::Healthy => {
            flags.set_expired(store, false);
            SignInVerdict::Cleared
        }
    }
}
