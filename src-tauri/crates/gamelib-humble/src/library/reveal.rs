//! The key reveal (HCLAIM, D-08, D-26 as re-decided in 94-26), ported from `revealKey` and `doRevealKey` in
//! `library.ts`, and `getRevealedKeyValue`.
//!
//! The reveal is the one irreversible write the app makes against Humble (it consumes the key server-side),
//! so the order of steps is load-bearing, not stylistic:
//!
//! 1. eligibility: a cached key that is UNREVEALED;
//! 2. the C2 re-check (D-69, D-70): the backend re-reads `ownedElsewhere` from its own cache, a fuzzy match
//!    blocks exactly like an exact one (the one escape hatch is the D-42 override, which clears the flag
//!    upstream of this check), and a blocked reveal opens no action session and makes no request;
//! 3. the D-79 cooldown, shared with the sync (no reveal timer of its own);
//! 4. the keyindex (Pitfall C): a cached row with none is never sent;
//! 5. a stored session;
//! 6. the WRITE-AHEAD (SC4): the audit line and the revealed stamp are written BEFORE the post, so an
//!    unexpected stop right after it leaves the flag set rather than silently losing that the key may
//!    already have been consumed. A write-ahead that cannot be written sends nothing;
//! 7. the single redeem through the adapter, on the one route that passes the edge: the action transport,
//!    posted from the hidden Humble webview (D-26). There is no loop, no retry and no second route;
//! 8. reconciliation (D-78): a definitive failure rolls the write-ahead flag back, an ambiguous one (the
//!    adapter threw) keeps it and never resubmits (T-14-05).
//!
//! WR-01: the cached state only flips to REVEALED after the post resolves, so the eligibility check alone
//! cannot stop a second call that arrives in the meantime. [`RevealFlight`] is the backend's own in-flight
//! set, keyed by `gamekey:machineName` (the renderer's `busy` flag is untrusted, T-14-03).
//!
//! C4: this module's log lines are fixed text. A line never carries a key value, a gamekey, a machine name
//! or an error's own text. The revealed value is returned to the caller in [`RevealOutcome::Revealed`] and
//! stored on the cached key; it is read back only by [`get_revealed_key_value`].

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use gamelib_store::json::Json;
use serde_json::{json, Value};

use super::sync::HUMBLE_COOLDOWN_MS;
use super::{audit, composite, entry_key, find_key, patch_cached_state};
use crate::adapter::redeem::{redeem_entitlement, RedeemResult};
use crate::ctx::HumbleCtx;
use crate::secrets::HumbleSlot;
use crate::stores::{
    delete_stamp, load_sync_state, patch_sync_state, put_stamp, StampStore, SyncPatch,
};
use crate::user::probe::{flag_expired_and_push, ExpiryOrigin};

/// What a reveal answered (`RevealOutcome`). It can hold a key value, so nothing here derives `Debug`.
pub enum RevealOutcome {
    Revealed {
        key: String,
    },
    /// C2: the key's game is owned elsewhere. Nothing was sent.
    OwnedBlocked,
    Failed,
    Ambiguous,
    /// A well-formed `success: false` answer: a definitive server denial.
    RejectedByServer,
    Ineligible,
    Cooldown {
        retry_at_ms: u64,
    },
}

impl RevealOutcome {
    /// The renderer's `RevealOutcome` shape. The only value-bearing arm is `revealed`, as in the
    /// TypeScript (the guided claim flow shows the key from it).
    pub fn to_value(&self) -> Value {
        match self {
            RevealOutcome::Revealed { key } => json!({ "status": "revealed", "key": key }),
            RevealOutcome::OwnedBlocked => json!({ "status": "owned_blocked" }),
            RevealOutcome::Failed => json!({ "status": "failed" }),
            RevealOutcome::Ambiguous => json!({ "status": "ambiguous" }),
            RevealOutcome::RejectedByServer => json!({ "status": "rejected_by_server" }),
            RevealOutcome::Ineligible => json!({ "status": "ineligible" }),
            RevealOutcome::Cooldown { retry_at_ms } => {
                json!({ "status": "cooldown", "retryAtMs": retry_at_ms })
            }
        }
    }

    /// The status word alone: safe for a log line or a test message.
    pub fn word(&self) -> &'static str {
        match self {
            RevealOutcome::Revealed { .. } => "revealed",
            RevealOutcome::OwnedBlocked => "owned_blocked",
            RevealOutcome::Failed => "failed",
            RevealOutcome::Ambiguous => "ambiguous",
            RevealOutcome::RejectedByServer => "rejected_by_server",
            RevealOutcome::Ineligible => "ineligible",
            RevealOutcome::Cooldown { .. } => "cooldown",
        }
    }
}

impl std::fmt::Debug for RevealOutcome {
    /// The status word only: `Revealed` would otherwise print the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.word())
    }
}

/// The reveals in flight, by `gamekey:machineName` (`revealsInFlight`).
#[derive(Default)]
pub struct RevealFlight(Mutex<HashSet<String>>);

/// One claimed key. The key is free again when this drops, whether the reveal finished or its future was
/// dropped at an await.
pub struct RevealSlot {
    flight: Arc<RevealFlight>,
    composite: String,
}

impl RevealFlight {
    /// Claims `composite`, or `None` when a reveal of it is already running. Synchronous, so two callers
    /// polled in turn cannot both pass.
    pub fn claim(self: &Arc<Self>, composite: &str) -> Option<RevealSlot> {
        let mut set = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !set.insert(composite.to_string()) {
            return None;
        }
        Some(RevealSlot {
            flight: Arc::clone(self),
            composite: composite.to_string(),
        })
    }
}

impl Drop for RevealSlot {
    fn drop(&mut self) {
        self.flight
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.composite);
    }
}

/// `revealKey(gamekey, machineName)`: one reveal, single flight per key, holding a shutdown registrant
/// for as long as it runs so an exit waits for it within the one exit budget instead of cutting a reveal
/// off between the post and its record (D-21).
pub async fn reveal_key(ctx: &HumbleCtx, gamekey: &str, machine_name: &str) -> RevealOutcome {
    let Some(_slot) = ctx.reveal_flight.claim(&composite(gamekey, machine_name)) else {
        ctx.warn("Humble reveal: rejected concurrent duplicate (reveal already in flight)");
        return RevealOutcome::Failed;
    };
    let _registrant = ctx.shutdown.register("humble-reveal");
    do_reveal_key(ctx, gamekey, machine_name).await
}

/// The cached key's `keyindex` (the integration id the redeem names), as the text the post carries (a
/// number is posted as its JavaScript string). `None` for a row with no usable one (Pitfall C).
fn lookup_keyindex(ctx: &HumbleCtx, gamekey: &str, machine_name: &str) -> Option<String> {
    match entry_key(ctx, gamekey, machine_name)?.get("keyindex")? {
        Json::Str(text) => Some(text.clone()),
        number @ Json::Num(_) => number.as_f64().map(crate::js_value::js_number_to_string),
        _ => None,
    }
}

async fn do_reveal_key(ctx: &HumbleCtx, gamekey: &str, machine_name: &str) -> RevealOutcome {
    // CR-01: the sign-in epoch this reveal began under, so a session-expired answer cannot flag a session
    // a sign-in or a disconnect replaced while the post was in flight.
    let epoch_at_start = ctx.sign_in.capture();
    let target = find_key(ctx, Some(gamekey), machine_name);
    let Some(target) =
        target.filter(|key| key.get("state").and_then(Json::as_str) == Some("UNREVEALED"))
    else {
        // Never silent: an early return here would otherwise be indistinguishable from a live 403.
        ctx.warn("Humble reveal: ineligible (target missing or not UNREVEALED)");
        return RevealOutcome::Ineligible;
    };

    // C2 (D-69, D-70): the backend is the sole authority. The renderer's view of `ownedElsewhere` is
    // never trusted, and a blocked reveal opens no session and makes no request.
    if target.get("ownedElsewhere").and_then(Json::as_bool) == Some(true) {
        if audit(ctx, gamekey, machine_name, "c2_block", &target, None).is_err() {
            ctx.warn("Humble reveal: the c2_block audit line could not be written");
        }
        return RevealOutcome::OwnedBlocked;
    }

    // D-79: the sync's own cooldown (D-33), no reveal-specific timer.
    let state = load_sync_state(ctx).ok().unwrap_or_default();
    if let Some(until) = state.cooldown_until {
        if until != 0.0 && until > ctx.clock.now_ms() as f64 {
            ctx.warn("Humble reveal: blocked by the denial cooldown");
            return RevealOutcome::Cooldown {
                retry_at_ms: until as u64,
            };
        }
    }

    let Some(keyindex) = lookup_keyindex(ctx, gamekey, machine_name) else {
        ctx.warn("Humble reveal: ineligible (keyindex unresolved)");
        return RevealOutcome::Ineligible;
    };

    let cookie = ctx.secrets.get(ctx, HumbleSlot::Session).await;
    if cookie.is_empty() {
        ctx.warn("Humble reveal: failed (no stored credentials)");
        return RevealOutcome::Failed;
    }

    // WRITE-AHEAD (SC4): the audit line and the REVEALED flag are persisted BEFORE the post. If either
    // cannot be written nothing is sent: a key consumed with no record of it is the one outcome this
    // order exists to prevent.
    let now = ctx.clock.now_ms();
    if audit(ctx, gamekey, machine_name, "reveal_attempt", &target, None).is_err()
        || put_stamp(ctx, StampStore::Revealed, machine_name, now, now).is_err()
    {
        ctx.warn("Humble reveal: failed (the write-ahead record could not be written)");
        return RevealOutcome::Failed;
    }

    ctx.info("Humble reveal: calling adapter (redeemEntitlementAction server action)");
    match redeem_entitlement(ctx, &cookie, gamekey, machine_name, &keyindex).await {
        Ok(RedeemResult::Ok { key }) => {
            // D-74: the plaintext lands on the existing cache entry's internal field, no new store.
            if patch_cached_state(ctx, gamekey, machine_name, "REVEALED", Some(&key)).is_err() {
                // The key is consumed server-side. The caller still gets it; only the cache lags.
                ctx.warn("Humble reveal: the revealed key could not be cached");
            }
            if audit(
                ctx,
                gamekey,
                machine_name,
                "reveal_success",
                &target,
                Some("ok"),
            )
            .is_err()
            {
                ctx.warn("Humble reveal: the reveal_success audit line could not be written");
            }
            RevealOutcome::Revealed { key }
        }
        Ok(RedeemResult::RejectedByServer) => {
            // DD-1: a denial is not "already redeemed upstream" (measured, Phase 43), so the write-ahead
            // flag is rolled back and the key stays claimable. Never auto-resubmitted (T-14-05).
            roll_back(ctx, machine_name);
            if audit(
                ctx,
                gamekey,
                machine_name,
                "reveal_rejected",
                &target,
                Some("rejected_by_server"),
            )
            .is_err()
            {
                ctx.warn("Humble reveal: the reveal_rejected audit line could not be written");
            }
            ctx.warn(
                "Humble reveal: rejected by server (definitive denial, rolled back REVEALED flag)",
            );
            RevealOutcome::RejectedByServer
        }
        Ok(failure) => {
            // D-78: a definitive failure. This key was never revealed server-side.
            let status = match failure {
                RedeemResult::SessionExpired => "session_expired",
                RedeemResult::AccessDenied => "access_denied",
                _ => "schema_error",
            };
            roll_back(ctx, machine_name);
            if audit(
                ctx,
                gamekey,
                machine_name,
                "reveal_failed",
                &target,
                Some(status),
            )
            .is_err()
            {
                ctx.warn("Humble reveal: the reveal_failed audit line could not be written");
            }
            ctx.warn(&format!(
                "Humble reveal: definitive failure, status={status}"
            ));
            if status == "access_denied" {
                // D-79: the shared D-33 cooldown.
                let until = ctx.clock.now_ms() + HUMBLE_COOLDOWN_MS;
                let denied = SyncPatch::new().sync_error("denied").cooldown_until(until);
                if patch_sync_state(ctx, &denied, ctx.clock.now_ms()).is_err() {
                    ctx.warn("Humble reveal: the denial cooldown could not be written");
                }
            }
            if status == "session_expired" {
                // CR-01: a session Humble no longer honours is the session owner's to report, through the
                // same fenced helper the sync uses. Nothing is retried or re-posted.
                flag_expired_and_push(ctx, epoch_at_start, ExpiryOrigin::Reveal);
            }
            RevealOutcome::Failed
        }
        Err(_) => {
            // D-78: ambiguous. The adapter threw (a network, timeout or 5xx class failure), so Humble
            // may have processed it. KEEP the write-ahead flag, store no value, never resubmit.
            ctx.warn("Humble reveal: adapter threw (ambiguous), keeping REVEALED flag");
            if audit(
                ctx,
                gamekey,
                machine_name,
                "reveal_ambiguous",
                &target,
                None,
            )
            .is_err()
            {
                ctx.warn("Humble reveal: the reveal_ambiguous audit line could not be written");
            }
            RevealOutcome::Ambiguous
        }
    }
}

/// Rolls the write-ahead REVEALED flag back after a definitive failure or denial.
fn roll_back(ctx: &HumbleCtx, machine_name: &str) {
    if delete_stamp(ctx, StampStore::Revealed, machine_name).is_err() {
        ctx.warn("Humble reveal: the write-ahead flag could not be rolled back");
    }
}

/// `getRevealedKeyValue(gamekey, machineName)`: the persisted plaintext of a revealed key, or `None` for
/// a key never revealed AND for one whose reveal was ambiguous (Pitfall B: the two are indistinguishable
/// to a caller and both read as "not confirmed yet").
///
/// The ONLY function that surfaces a stored key value, and only on an explicit on-demand read: never
/// broadcast, never logged (C4, T-14-02).
pub fn get_revealed_key_value(
    ctx: &HumbleCtx,
    gamekey: &str,
    machine_name: &str,
) -> Option<String> {
    entry_key(ctx, gamekey, machine_name)?
        .get("revealedKeyValue")
        .and_then(Json::as_str)
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_claimed_once_and_free_again_when_the_slot_drops() {
        let flight = Arc::new(RevealFlight::default());
        let first = flight.claim("g:m").expect("the first claim");
        assert!(flight.claim("g:m").is_none(), "a duplicate is refused");
        assert!(flight.claim("g:other").is_some(), "another key is free");
        drop(first);
        assert!(flight.claim("g:m").is_some(), "free again after the drop");
    }

    #[test]
    fn an_outcome_prints_its_status_and_never_the_key() {
        let revealed = RevealOutcome::Revealed {
            key: "SECRET-KEY".to_string(),
        };
        assert!(!format!("{revealed:?}").contains("SECRET"));
        assert_eq!(revealed.word(), "revealed");
        assert_eq!(
            RevealOutcome::Cooldown { retry_at_ms: 7 }.to_value(),
            json!({ "status": "cooldown", "retryAtMs": 7 })
        );
        assert_eq!(
            RevealOutcome::OwnedBlocked.to_value(),
            json!({ "status": "owned_blocked" })
        );
    }
}
