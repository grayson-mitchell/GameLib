//! The ownership recompute (HDEDUP-01, D-42, D-44, D-45, D-48), ported from `recomputeOwnership` in
//! `library.ts`: recomputes the `ownedElsewhere` / `matchConfidence` overlay of every cached key against the
//! current Steam library, auto-settles an exact-owned REVEALED key to REDEEMED, and re-pushes the key
//! inventory.
//!
//! Called as the end of every sync and as the op the Steam refresh calls (`humble_recompute_ownership`), so
//! a Steam library sync refreshes Humble's flags without waiting for the next Humble sync.

use gamelib_store::json::{Json, Obj};

use super::{
    composite, emit_keys_updated, entry_keys, has_record, keys_json, set_overlay, steam_gate,
    typed_key,
};
use crate::classify::{
    is_freeze_eligible, is_terminal, FreezeKey, HumbleKeyState, MatchConfidence,
};
use crate::ctx::HumbleCtx;
use crate::dedup::recompute_ownership as dedup_recompute_ownership;
use crate::stores::{
    append_audit, load_library, put_library_entry, put_local_redeemed, AuditRecord, HumbleStore,
    RedeemSource, StoreRead, WriteError,
};

/// The audit event an auto-settle writes (D-76: never a key value, only title and platform).
const SETTLED_EVENT: &str = "ownership_settled";

/// `recomputeOwnership()`.
///
/// Double-gated (T-12-02, Pitfall 3 / Assumption A3) through [`steam_gate`]: when Steam is not signed in OR
/// its library is empty this is a COMPLETE no-op, with no store write and no push, so a Steam hiccup can
/// never zero out a previously computed `ownedElsewhere: true` (D-48, keep-last-known). Otherwise every
/// cached order is rewritten (the TypeScript rewrote each one, settled or not, and stamped each) and the
/// inventory is pushed once, as a distinct final push.
pub fn recompute_ownership(ctx: &HumbleCtx) -> Result<(), WriteError> {
    let gate = steam_gate(ctx);
    if !gate.open {
        return Ok(());
    }
    let entries = match load_library(ctx) {
        StoreRead::Ok(entries) => entries,
        StoreRead::Unreadable(unreadable) => return Err(WriteError::Unreadable(unreadable)),
        StoreRead::Unavailable(store) => return Err(WriteError::Unavailable(store)),
    };
    let is_overridden =
        |machine_name: &str| has_record(ctx, HumbleStore::OwnershipOverride, machine_name);

    for (gamekey, entry) in entries {
        let mut keys = entry_keys(&entry);
        // The typed view of each key `dedup` reads; a stored object that is not a key is left as it is.
        let typed: Vec<(usize, _)> = keys
            .iter()
            .enumerate()
            .filter_map(|(at, key)| typed_key(key).map(|typed| (at, typed)))
            .collect();
        let before: Vec<_> = typed.iter().map(|(_, key)| key.clone()).collect();
        let after = dedup_recompute_ownership(&before, &gate.games, &is_overridden);

        let mut settled_any = false;
        for ((at, _), key) in typed.iter().zip(after.iter()) {
            set_overlay(&mut keys[*at], key.owned_elsewhere, key.match_confidence);
            if !should_settle(ctx, &gamekey, key) {
                continue;
            }
            let now = ctx.clock.now_ms();
            let composite = composite(&gamekey, &key.machine_name);
            put_local_redeemed(
                ctx,
                &composite,
                now,
                Some(RedeemSource::OwnershipExact),
                now,
            )?;
            append_audit(
                ctx,
                &composite,
                &AuditRecord {
                    event: SETTLED_EVENT.to_string(),
                    at: now,
                    outcome: None,
                    title: key.title.clone(),
                    platform: key.platform.clone(),
                },
                now,
            )?;
            keys[*at].insert_js("state", Json::Str("REDEEMED".to_string()));
            settled_any = true;
        }

        let written = if settled_any {
            // WR-01: allTerminal and freezeEligible are RECOMPUTED from the settled keys, never spread
            // forward. An order that freezes is skipped by every later sync; an Undo that flips the
            // settled key back to REVEALED must unfreeze it, or the order can never be reached again.
            let all_terminal = !keys.is_empty() && keys.iter().all(is_terminal_key);
            let freezable = !keys.is_empty() && keys.iter().all(is_freezable_key);
            entry
                .with("keys", keys_json(keys))
                .with("allTerminal", Json::Bool(all_terminal))
                .with("freezeEligible", Json::Bool(freezable))
        } else {
            // No settle fired for this order: byte-for-byte today's entry, with its own flags.
            entry.with("keys", keys_json(keys))
        };
        put_library_entry(ctx, &gamekey, &written, ctx.clock.now_ms())?;
    }

    emit_keys_updated(ctx);
    Ok(())
}

/// The settle guards, in the TypeScript's order (D-42-01, D-42-02): the key must be owned, the match must be
/// the ground-truth exact one (a fuzzy match is sometimes wrong, which is what the D-42 override is for),
/// the key must be REVEALED (it has nowhere to go), and no local-redeemed record or declined settle may
/// exist for it (an Undo of an auto-settle must not be reverted by the next recompute).
fn should_settle(ctx: &HumbleCtx, gamekey: &str, key: &crate::classify::HumbleKey) -> bool {
    if !key.owned_elsewhere || key.match_confidence != MatchConfidence::Exact {
        return false;
    }
    if key.state != HumbleKeyState::Revealed {
        return false;
    }
    let composite = composite(gamekey, &key.machine_name);
    !has_record(ctx, HumbleStore::LocalRedeemed, &composite)
        && !has_record(ctx, HumbleStore::SettleDeclined, &composite)
}

fn state_of(key: &Obj) -> Option<HumbleKeyState> {
    key.get("state")
        .and_then(Json::as_str)
        .and_then(|word| serde_json::from_value(serde_json::Value::String(word.to_string())).ok())
}

pub(crate) fn is_terminal_key(key: &Obj) -> bool {
    state_of(key).is_some_and(is_terminal)
}

/// `isFreezeEligible` over a stored key: its state, its expiration, and whether a revealed value is held.
pub(crate) fn is_freezable_key(key: &Obj) -> bool {
    let Some(state) = state_of(key) else {
        return false;
    };
    is_freeze_eligible(&FreezeKey {
        state,
        expiration: key
            .get("expiration")
            .and_then(Json::as_str)
            .map(str::to_string),
        revealed_key_value_present: Some(key.get("revealedKeyValue").is_some()),
    })
}
