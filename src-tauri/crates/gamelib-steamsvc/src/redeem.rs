//! Redeeming a product key over [`crate::ports::CmPort`] (Phase 90, STM-02, D-11): a port of `userRedeem.ts`
//! (`redeemKey`, `classifyPurchaseResult`) and the handler boundary of `redeemSteamKey`
//! (`steamAuthFlowRegistration.ts`), replayed against `tests/fixtures/golden/redeem`.
//!
//! The key is a one-shot credential. It is never logged, never in an error and never in a `Debug` line
//! (T-28-04, Pitfall 7): [`RedeemPayload`] redacts it, and every log line here names the store, the outcome
//! and the purchase-result number only.
//!
//! The session is [`SessionPolicy`]'s: a lease with reason `redeem`, whose licence list rides on the acquire
//! reply (90-08) and is the pre-redeem snapshot.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;
use serde_json::Value;

use crate::ports::CmPort;
use crate::session::{AcquireReply, SessionPolicy};

/// The reason every redeem lease is acquired under.
const REDEEM_REASON: &str = "redeem";

/// The 8-value `EPurchaseResult` enum of `userRedeem.ts` (a plain table, never the 84-value
/// `EPurchaseResultDetail` enum, which collides on 53 but means something else).
pub struct EPurchaseResult;

impl EPurchaseResult {
    pub const UNKNOWN: i64 = -1;
    pub const OK: i64 = 0;
    pub const ALREADY_OWNED: i64 = 9;
    pub const REGION_LOCKED_KEY: i64 = 13;
    pub const INVALID_KEY: i64 = 14;
    pub const DUPLICATED_KEY: i64 = 15;
    pub const BASE_GAME_REQUIRED: i64 = 24;
    pub const ON_COOLDOWN: i64 = 53;
}

/// The only store a redeem is wired for today (REQ-26-06's store-aware-ready parameter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RedeemStore {
    #[serde(rename = "steam")]
    Steam,
}

/// `RedeemKeyOutcome`: the five words the renderer branches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RedeemOutcome {
    Success,
    AlreadyOwned,
    RateLimited,
    Invalid,
    Error,
}

impl RedeemOutcome {
    /// The wire word, for a log line.
    pub fn as_str(self) -> &'static str {
        match self {
            RedeemOutcome::Success => "success",
            RedeemOutcome::AlreadyOwned => "already-owned",
            RedeemOutcome::RateLimited => "rate-limited",
            RedeemOutcome::Invalid => "invalid",
            RedeemOutcome::Error => "error",
        }
    }
}

/// `RedeemKeyResult`, in the TS field order: `{ store, outcome, message?, packageList? }`. Never carries the key.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RedeemReply {
    pub store: RedeemStore,
    pub outcome: RedeemOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<&'static str>,
    #[serde(rename = "packageList", skip_serializing_if = "Option::is_none")]
    pub package_list: Option<BTreeMap<String, String>>,
}

impl RedeemReply {
    fn error(message: &'static str) -> RedeemReply {
        RedeemReply {
            store: RedeemStore::Steam,
            outcome: RedeemOutcome::Error,
            message: Some(message),
            package_list: None,
        }
    }

    /// The wire object the renderer receives.
    pub fn to_wire(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// What the renderer sent, after the boundary check. `Debug` redacts the key.
pub struct RedeemPayload {
    pub store: RedeemStore,
    key: String,
}

impl RedeemPayload {
    pub fn new(key: String) -> RedeemPayload {
        RedeemPayload {
            store: RedeemStore::Steam,
            key,
        }
    }

    /// The handler's own check (`redeemSteamKey` in `steamAuthFlowRegistration.ts`, WR-03): a payload whose
    /// `store` is not the string `steam`, or whose `key` is not a non-empty string, is refused. No length check
    /// (the zod schema's, [`RedeemPayload::validate`]). Reads the value without echoing any of it.
    pub fn from_untrusted(args0: &Value) -> Option<RedeemPayload> {
        let store = args0.get("store")?.as_str()?;
        let key = args0.get("key")?.as_str()?;
        (store == "steam" && !key.is_empty()).then(|| RedeemPayload::new(key.to_string()))
    }

    fn into_key(self) -> String {
        self.key
    }
}

impl fmt::Debug for RedeemPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedeemPayload")
            .field("store", &self.store)
            .field("key", &"<redacted>")
            .finish()
    }
}

/// `classifyPurchaseResult`: one of the four SPEC buckets for an `EPurchaseResult`, with the package list as
/// received. Status-only logging.
pub fn classify_purchase_result(
    details: i64,
    package_list: BTreeMap<String, String>,
) -> RedeemReply {
    let outcome = match details {
        EPurchaseResult::OK => RedeemOutcome::Success,
        EPurchaseResult::ALREADY_OWNED => RedeemOutcome::AlreadyOwned,
        EPurchaseResult::ON_COOLDOWN => RedeemOutcome::RateLimited,
        // InvalidKey, DuplicatedKey, RegionLockedKey, BaseGameRequired, Unknown and every other code.
        _ => RedeemOutcome::Invalid,
    };
    log::info!(
        "Steam redeemKey: store=steam outcome={} purchaseResultDetails={details}",
        outcome.as_str()
    );
    RedeemReply {
        store: RedeemStore::Steam,
        outcome,
        message: None,
        package_list: Some(package_list),
    }
}

/// The package list of a CM reply: `{ "<id>": "<name>" }`.
fn package_list_of(value: &Value) -> BTreeMap<String, String> {
    value
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(id, name)| (id.clone(), name.as_str().unwrap_or_default().to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Redeems one key on a `redeem` lease and classifies the answer. Never errors across the boundary: every
/// failure is a [`RedeemReply`].
pub async fn redeem(
    policy: &SessionPolicy,
    cm: &dyn CmPort,
    payload: RedeemPayload,
) -> RedeemReply {
    let grant = match policy.acquire(REDEEM_REASON).await {
        AcquireReply::Granted(grant) => grant,
        AcquireReply::Refused(_) => {
            log::warn!("Steam redeemKey: not connected - skipping redeemKey call");
            return RedeemReply::error("not-connected");
        }
    };
    let lease_id = grant.lease_id;
    let reply = cm.redeem_key(lease_id, payload.into_key()).await;
    let answer = match reply {
        Ok(reply) if reply["ok"].as_bool() == Some(true) => {
            let result = &reply["result"];
            let details = result["purchaseResultDetails"]
                .as_i64()
                .unwrap_or(EPurchaseResult::UNKNOWN);
            classify_purchase_result(details, package_list_of(&result["packageList"]))
        }
        _ => RedeemReply::error("redeem-failed"),
    };
    policy.release(lease_id).await;
    answer
}

/// The handler: the boundary check, then [`redeem`]. A payload that fails the check answers `invalid-request`
/// before any acquire.
pub async fn redeem_untrusted(
    policy: &SessionPolicy,
    cm: &dyn CmPort,
    args0: &Value,
) -> RedeemReply {
    match RedeemPayload::from_untrusted(args0) {
        Some(payload) => redeem(policy, cm, payload).await,
        None => RedeemReply::error("invalid-request"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_debug_output_does_not_hold_the_key() {
        let payload = RedeemPayload::new("AAAAA-BBBBB-CCCCC".to_string());
        let debug = format!("{payload:?}");
        assert!(!debug.contains("AAAAA"), "{debug}");
        assert!(debug.contains("redacted"), "{debug}");
        assert!(format!("{payload:#?}").find("CCCCC").is_none());
    }
}
