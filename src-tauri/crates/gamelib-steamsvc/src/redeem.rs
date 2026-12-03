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

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use serde::Serialize;
use serde_json::Value;

use crate::ports::CmPort;
use crate::session::{AcquireRefusal, AcquireReply, SessionPolicy};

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

/// The longest key the schema admits (`nonEmptyString(64)`), counted in UTF-16 units as zod does.
const MAX_KEY_LEN: usize = 64;

/// Why the inbound schema refused a payload: the failing argument paths (`0`, `0.store`, `0.key`) and zod's
/// issue codes, in step. Carries no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadRejection {
    paths: Vec<&'static str>,
    codes: Vec<&'static str>,
}

impl PayloadRejection {
    fn push(&mut self, path: &'static str, code: &'static str) {
        self.paths.push(path);
        self.codes.push(code);
    }

    pub fn paths(&self) -> &[&'static str] {
        &self.paths
    }

    pub fn codes(&self) -> &[&'static str] {
        &self.codes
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

    /// The inbound schema (`redeemSteamKey` in `src/common/types/ipc/steamAuth.ts`): a strict object
    /// `{ store: 'steam', key: non-empty string of at most 64 characters }`. A refusal names the failing paths and
    /// zod's issue codes, never a value, so a rejected key is not echoed. 90-15's Args struct sits on this.
    pub fn validate(args0: &Value) -> Result<RedeemPayload, PayloadRejection> {
        let Some(object) = args0.as_object() else {
            return Err(PayloadRejection {
                paths: vec!["0"],
                codes: vec!["invalid_type"],
            });
        };
        let mut rejection = PayloadRejection {
            paths: Vec::new(),
            codes: Vec::new(),
        };
        if object.get("store").and_then(Value::as_str) != Some("steam") {
            rejection.push("0.store", "invalid_value");
        }
        let mut key = None;
        match object.get("key") {
            Some(Value::String(text)) if text.is_empty() => rejection.push("0.key", "too_small"),
            Some(Value::String(text)) if text.encode_utf16().count() > MAX_KEY_LEN => {
                rejection.push("0.key", "too_big")
            }
            Some(Value::String(text)) => key = Some(text),
            _ => rejection.push("0.key", "invalid_type"),
        }
        if object.keys().any(|name| name != "store" && name != "key") {
            rejection.push("0", "unrecognized_keys");
        }
        match key {
            Some(key) if rejection.paths.is_empty() => Ok(RedeemPayload::new(key.clone())),
            _ => Err(rejection),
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

/// What one redeem attempt came to: an answer, or an ambiguous result to verify (never to resend).
enum Attempt {
    Done(RedeemReply),
    /// The request left and the socket died before a reply. Holds the pre-redeem package ids, `None` when the
    /// licence list was unknown (nothing to verify against).
    Ambiguous(Option<HashSet<u32>>),
}

/// The package ids of a licence list as the acquire reply carries it; `None` when it is unknown. An empty list is
/// a known, empty snapshot (C1/WR-05).
fn package_ids(licenses: Option<&Value>) -> Option<HashSet<u32>> {
    let list = licenses?.as_array()?;
    Some(
        list.iter()
            .filter_map(|license| license["package_id"].as_u64())
            .filter_map(|id| u32::try_from(id).ok())
            .collect(),
    )
}

/// A CM failure kind safe to log: a short lowercase word, else `unknown`. The kind is the CM's own word, never a
/// value from the request, but nothing here trusts it to be short.
fn loggable_kind(reply: &Value) -> &str {
    reply["kind"]
        .as_str()
        .filter(|kind| {
            kind.len() <= 32 && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        })
        .unwrap_or("unknown")
}

/// Redeems one key on a `redeem` lease and classifies the answer. Never errors across the boundary: every
/// failure is a [`RedeemReply`]. An ambiguous result (the request left, the reply did not arrive) is verified by a
/// licence diff on a second lease and NEVER resent (Pitfall 5, T-90-35).
pub async fn redeem(
    policy: &SessionPolicy,
    cm: &dyn CmPort,
    payload: RedeemPayload,
) -> RedeemReply {
    match redeem_once(policy, cm, payload).await {
        Attempt::Done(reply) => reply,
        Attempt::Ambiguous(before) => verify_ambiguous(policy, before).await,
    }
}

async fn redeem_once(policy: &SessionPolicy, cm: &dyn CmPort, payload: RedeemPayload) -> Attempt {
    let grant = match policy.acquire(REDEEM_REASON).await {
        AcquireReply::Granted(grant) => grant,
        AcquireReply::Refused(refusal) => {
            log::warn!(
                "Steam redeemKey: session refused ({}) - skipping redeemKey call",
                refusal.as_str()
            );
            return Attempt::Done(RedeemReply::error(refusal_message(refusal)));
        }
    };
    let lease_id = grant.lease_id;
    // The snapshot an ambiguous redeem is verified against; unknown when the lease's licence list is.
    let before = package_ids(grant.licenses.as_ref());
    let reply = cm.redeem_key(lease_id, payload.into_key()).await;
    let attempt = match reply {
        Ok(reply) if reply["ok"].as_bool() == Some(true) => Attempt::Done(answer_of(&reply)),
        Ok(reply) if reply["kind"].as_str() == Some("ambiguous") => Attempt::Ambiguous(before),
        Ok(reply) => Attempt::Done(failed(loggable_kind(&reply))),
        // The port's own error text is a fixed category, but it is not this module's to print.
        Err(_) => Attempt::Done(failed("transport")),
    };
    policy.release(lease_id).await;
    attempt
}

/// The answer's `message` for a refused `redeem` lease (quick 261203-nwy), chosen by what ends the refusal:
/// signing in, or retrying. A signed-out session is `not-connected` (the recorded answer of
/// `golden/redeem--not-connected`); a missing or refused stored credential is `sign-in-expired` (`gamelib-steamcm`
/// reports `logon-rejected` only for a credential refusal, every other logon failure as `client-not-ready`); a
/// shutdown, a failed token read or a client that is not ready is `session-unavailable`. No refusal reaches the
/// CM, so the key was not redeemed. One exhaustive `match`, no wildcard: a new refusal does not compile until its
/// remedy is decided. Two places change in step with these words: the renderer copy
/// (`src/frontend/components/UI/RedeemSteamKeyDialog/copy.ts`) and the TS union `RedeemErrorMessage`
/// (`src/common/types/steam.ts`).
fn refusal_message(refusal: AcquireRefusal) -> &'static str {
    match refusal {
        AcquireRefusal::NotSignedIn => "not-connected",
        AcquireRefusal::TokenAbsent | AcquireRefusal::LogonRejected => "sign-in-expired",
        AcquireRefusal::ShuttingDown
        | AcquireRefusal::TokenUnreadable
        | AcquireRefusal::ClientNotReady => "session-unavailable",
    }
}

/// The reply of a redeem the CM answered (`ok: true`): the OK verdict, or a refusal that carries a numeric
/// `EPurchaseResult` (the rejection `RustCmClient.redeemKey` made of a non-OK `eresult`). A refusal with no
/// numeric verdict is a failure, never an invalid key (WR-01).
fn answer_of(reply: &Value) -> RedeemReply {
    let result = &reply["result"];
    let details = result["purchaseResultDetails"].as_i64();
    let package_list = package_list_of(&result["packageList"]);
    if result["eresult"].as_i64() == Some(1) {
        return classify_purchase_result(details.unwrap_or(EPurchaseResult::UNKNOWN), package_list);
    }
    match details {
        Some(details) => {
            log::warn!(
                "Steam redeemKey rejected with purchase result: store=steam purchaseResultDetails={details}"
            );
            classify_purchase_result(details, package_list)
        }
        None => failed("eresult"),
    }
}

/// A redeem that failed without a purchase verdict: the generic `error` outcome (connectivity copy).
fn failed(kind: &str) -> RedeemReply {
    log::warn!(
        "Steam redeemKey failed without a purchase result: store=steam outcome=error kind={kind}"
    );
    RedeemReply::error("redeem-failed")
}

/// The redeem was sent but the socket died before a reply: it is never resent (D-02). On a second `redeem` lease
/// a package absent from the pre-redeem snapshot means it took effect, so the answer is `success` naming those
/// packages (`{ "<id>": "" }`); otherwise `redeem-failed`. An unknown snapshot, a refused lease and an unknown
/// licence list each prove nothing, so each is `redeem-failed`.
pub async fn verify_ambiguous(policy: &SessionPolicy, before: Option<HashSet<u32>>) -> RedeemReply {
    let Some(before) = before else {
        log::warn!(
            "Steam redeemKey: ambiguous result and no pre-redeem licence list to verify against (key not resent): store=steam outcome=error"
        );
        return RedeemReply::error("redeem-failed");
    };
    log::warn!(
        "Steam redeemKey: ambiguous result, verifying via licence list (key not resent): store=steam"
    );
    let grant = match policy.acquire(REDEEM_REASON).await {
        AcquireReply::Granted(grant) => grant,
        AcquireReply::Refused(_) => return RedeemReply::error("redeem-failed"),
    };
    let after = package_ids(grant.licenses.as_ref());
    policy.release(grant.lease_id).await;
    let Some(after) = after else {
        return RedeemReply::error("redeem-failed");
    };
    let mut added: Vec<u32> = after.difference(&before).copied().collect();
    if added.is_empty() {
        return RedeemReply::error("redeem-failed");
    }
    added.sort_unstable();
    log::info!(
        "Steam redeemKey: store=steam outcome=success (verified via licence list, {} new package(s))",
        added.len()
    );
    RedeemReply {
        store: RedeemStore::Steam,
        outcome: RedeemOutcome::Success,
        message: None,
        package_list: Some(
            added
                .into_iter()
                .map(|id| (id.to_string(), String::new()))
                .collect(),
        ),
    }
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

    /// Quick 261203-nwy (D-01): signing in ends a missing or refused credential, retrying ends the rest, and a
    /// signed-out session keeps the recorded `not-connected`.
    #[test]
    fn every_refusal_has_the_message_of_its_remedy() {
        let cases = [
            (AcquireRefusal::NotSignedIn, "not-connected"),
            (AcquireRefusal::TokenAbsent, "sign-in-expired"),
            (AcquireRefusal::LogonRejected, "sign-in-expired"),
            (AcquireRefusal::ShuttingDown, "session-unavailable"),
            (AcquireRefusal::TokenUnreadable, "session-unavailable"),
            (AcquireRefusal::ClientNotReady, "session-unavailable"),
        ];
        for (refusal, want) in cases {
            assert_eq!(refusal_message(refusal), want, "{}", refusal.as_str());
        }
    }
}
