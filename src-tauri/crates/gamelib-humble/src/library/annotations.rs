//! `getClaimAnnotations()`: the per-key row annotations the guided claim flow reads.
//!
//! One entry for EVERY cached key, keyed `gamekey:machineName`, even a key with no timestamps at all,
//! because the renderer needs `keyindexResolved` to show the Pitfall C disabled state for a row that has
//! not yet been backfilled with a keyindex. A pure read: no network, no write, and never a key value.
//!
//! - `revealedAt`: the revealed stamp (machine-name keyed, an accepted pre-existing limitation, Open Q4);
//! - `revealRefusedAt` (DD-3): DERIVED from the audit trail, never stored: walk it backwards to the first
//!   reveal OUTCOME event (`reveal_attempt` is the write-ahead marker and is excluded) and report its time
//!   only when that outcome is `reveal_rejected`. A later success, failure or ambiguity supersedes an
//!   earlier refusal with no second writer to keep in sync;
//! - `redeemedAt` and `redeemedSource`: the composite-keyed local-redeemed record; a missing `source` on an
//!   existing record reads as `user` (every record before Phase 42 was an explicit action), never as
//!   `ownership-exact`. The Undo affordance fires on `redeemedAt` whatever the source (D-42-01);
//! - `keyindexResolved`: the cached key holds a keyindex.

use gamelib_store::json::Json;
use serde_json::{Map, Value};

use super::{cached_orders, composite, entry_keys};
use crate::ctx::HumbleCtx;
use crate::stores::HumbleStore;

/// The audit events that are a reveal's OUTCOME. Deliberately without `reveal_attempt`, which is always
/// present the instant a reveal is tried and says nothing about how it ended.
const REVEAL_OUTCOME_EVENTS: [&str; 4] = [
    "reveal_success",
    "reveal_rejected",
    "reveal_failed",
    "reveal_ambiguous",
];

/// The time of the last reveal attempt when Humble's server refused it and nothing later superseded it.
fn derive_reveal_refused_at(trail: &[Json]) -> Option<Value> {
    for record in trail.iter().rev() {
        let event = record.get("event").and_then(Json::as_str)?;
        if REVEAL_OUTCOME_EVENTS.contains(&event) {
            return (event == "reveal_rejected")
                .then(|| record.get("at").map(Json::to_value))
                .flatten();
        }
    }
    None
}

/// `getClaimAnnotations()`.
pub fn get_claim_annotations(ctx: &HumbleCtx) -> Value {
    let revealed = HumbleStore::Revealed.open(ctx);
    let redeemed = HumbleStore::LocalRedeemed.open(ctx);
    let audit = HumbleStore::Audit.open(ctx);
    let mut result = Map::new();
    for (gamekey, entry) in cached_orders(ctx) {
        for key in entry_keys(&entry) {
            let Some(machine_name) = key.get("machineName").and_then(Json::as_str) else {
                continue;
            };
            let composite = composite(&gamekey, machine_name);
            let mut annotation = Map::new();
            if let Some(at) = revealed
                .as_ref()
                .and_then(|store| store.get(machine_name))
                .and_then(|record| record.get("revealedAt").map(Json::to_value))
            {
                annotation.insert("revealedAt".to_string(), at);
            }
            if let Some(Json::Arr(trail)) = audit.as_ref().and_then(|store| store.get(&composite)) {
                if let Some(at) = derive_reveal_refused_at(&trail) {
                    annotation.insert("revealRefusedAt".to_string(), at);
                }
            }
            if let Some(record) = redeemed.as_ref().and_then(|store| store.get(&composite)) {
                if let Some(at) = record.get("redeemedAt") {
                    annotation.insert("redeemedAt".to_string(), at.to_value());
                }
                let source = record
                    .get("source")
                    .map_or_else(|| Value::String("user".to_string()), Json::to_value);
                annotation.insert("redeemedSource".to_string(), source);
            }
            annotation.insert(
                "keyindexResolved".to_string(),
                Value::Bool(key.get("keyindex").is_some()),
            );
            result.insert(composite, Value::Object(annotation));
        }
    }
    Value::Object(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_store::json::Obj;

    fn record(event: &str, at: u64) -> Json {
        let mut obj = Obj::new();
        obj.insert_js("event", Json::Str(event.to_string()));
        obj.insert_js("at", Json::Num(gamelib_store::json::Num::U(at)));
        Json::Obj(obj)
    }

    #[test]
    fn a_refusal_is_reported_until_a_later_outcome_supersedes_it() {
        let attempt = record("reveal_attempt", 1);
        let rejected = record("reveal_rejected", 2);
        // The write-ahead marker alone is no outcome.
        assert_eq!(
            derive_reveal_refused_at(std::slice::from_ref(&attempt)),
            None
        );
        // A refusal after its own attempt.
        assert_eq!(
            derive_reveal_refused_at(&[attempt.clone(), rejected.clone()]),
            Some(Value::from(2))
        );
        // A later attempt (no outcome yet) does not hide it.
        assert_eq!(
            derive_reveal_refused_at(&[attempt.clone(), rejected.clone(), attempt.clone()]),
            Some(Value::from(2))
        );
        // A later success, failure or ambiguity supersedes it.
        for later in ["reveal_success", "reveal_failed", "reveal_ambiguous"] {
            assert_eq!(
                derive_reveal_refused_at(&[rejected.clone(), record(later, 3)]),
                None,
                "{later}"
            );
        }
        assert_eq!(derive_reveal_refused_at(&[]), None);
    }
}
