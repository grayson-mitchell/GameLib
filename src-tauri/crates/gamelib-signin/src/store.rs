//! The vocabulary shared by the three modules: the stores, the probe outcome and the flag seam.

use serde::{Deserialize, Serialize};

/// Every store that signs in (`common/signInState` `SignInStore`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignInStore {
    Legendary,
    Gog,
    Nile,
    Humble,
    Steam,
}

impl SignInStore {
    pub const ALL: [SignInStore; 5] = [
        SignInStore::Legendary,
        SignInStore::Gog,
        SignInStore::Nile,
        SignInStore::Humble,
        SignInStore::Steam,
    ];
}

/// The stores whose verdict the decide table writes: every store but Humble, whose verdict is Rust's own
/// (94-29, D-24), as `verdict.ts` has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerdictStore {
    Legendary,
    Gog,
    Nile,
    Steam,
}

impl From<VerdictStore> for SignInStore {
    fn from(store: VerdictStore) -> Self {
        match store {
            VerdictStore::Legendary => SignInStore::Legendary,
            VerdictStore::Gog => SignInStore::Gog,
            VerdictStore::Nile => SignInStore::Nile,
            VerdictStore::Steam => SignInStore::Steam,
        }
    }
}

impl TryFrom<SignInStore> for VerdictStore {
    type Error = SignInStore;

    /// Humble is not a verdict store; it comes back as the error.
    fn try_from(store: SignInStore) -> Result<Self, SignInStore> {
        match store {
            SignInStore::Legendary => Ok(VerdictStore::Legendary),
            SignInStore::Gog => Ok(VerdictStore::Gog),
            SignInStore::Nile => Ok(VerdictStore::Nile),
            SignInStore::Steam => Ok(VerdictStore::Steam),
            SignInStore::Humble => Err(SignInStore::Humble),
        }
    }
}

/// What one probe answered (`common/signInState` `SignInProbeOutcome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignInProbeOutcome {
    Healthy,
    Expired,
    Unknown,
}

/// The persisted "signed out" flag of each verdict store: `expired` for Epic, GOG and Amazon, `credentialsMissing`
/// for Steam (see [`crate::verdict::flag_key`]). The real stores arrive in 92.3.
pub trait FlagStore: Send + Sync {
    /// The flag as stored; `None` when it was never written (or was cleared). Only `Some(true)` counts as set.
    fn expired(&self, store: VerdictStore) -> Option<bool>;
    /// `true` latches the flag; `false` deletes it (the TypeScript deletes, it never stores `false`).
    fn set_expired(&self, store: VerdictStore, expired: bool);
}
