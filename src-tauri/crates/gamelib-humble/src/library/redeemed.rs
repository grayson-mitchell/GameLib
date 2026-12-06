//! Mark and undo redeemed (HCLAIM-04, D-77, D-42-01), ported from `markRedeemed` and `undoRedeemed` in
//! `library.ts`.
//!
//! The server has no knowledge of a Steam activation, so REDEEMED can never be derived from sync data: the
//! local mark here is the SOLE source of the state (apart from the ownership recompute's inferred settle,
//! `source: ownership-exact`), and every mark is therefore always undoable.

use serde_json::{json, Value};

use super::{audit, composite, find_key, patch_cached_state};
use crate::ctx::HumbleCtx;
use crate::stores::{
    delete_local_redeemed, load_local_redeemed, put_local_redeemed, put_stamp, RedeemSource,
    StampStore, StoreRead, WriteError,
};
use gamelib_store::json::{Json, Obj};

/// `RedeemOutcome`: `ok` records the local mark, `ineligible` is a key that is not currently REVEALED.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedeemOutcome {
    Ok,
    Ineligible,
}

impl RedeemOutcome {
    pub fn to_value(self) -> Value {
        match self {
            RedeemOutcome::Ok => json!({ "status": "ok" }),
            RedeemOutcome::Ineligible => json!({ "status": "ineligible" }),
        }
    }
}

fn state_is(key: &Obj, word: &str) -> bool {
    key.get("state").and_then(Json::as_str) == Some(word)
}

/// `markRedeemed(gamekey, machineName)`: a REVEALED key gets a local-redeemed record stamped
/// `source: user` (distinguishing it from the inferred settle), an audit line, and the cached state
/// REDEEMED.
pub fn mark_redeemed(
    ctx: &HumbleCtx,
    gamekey: &str,
    machine_name: &str,
) -> Result<RedeemOutcome, WriteError> {
    let Some(target) =
        find_key(ctx, Some(gamekey), machine_name).filter(|key| state_is(key, "REVEALED"))
    else {
        return Ok(RedeemOutcome::Ineligible);
    };
    let now = ctx.clock.now_ms();
    put_local_redeemed(
        ctx,
        &composite(gamekey, machine_name),
        now,
        Some(RedeemSource::User),
        now,
    )?;
    audit(ctx, gamekey, machine_name, "mark_redeemed", &target, None)?;
    patch_cached_state(ctx, gamekey, machine_name, "REDEEMED", None)?;
    Ok(RedeemOutcome::Ok)
}

/// `undoRedeemed(gamekey, machineName)`: reverts a REDEEMED key to REVEALED; a no-op (nothing written)
/// when the key is missing or not REDEEMED.
///
/// Plan 42-03 (D-42-01 durability): when the record being reversed is an ownership-exact settle, the undo
/// ALSO writes a decline record to the settle-declined store, which the recompute's guard reads. Without
/// it the very next recompute would settle the key right back, since the exact Steam match has not
/// changed. Undoing a user mark (or a legacy record with no `source`, which reads as a user mark) writes
/// no decline: there was never an auto-settle to decline.
pub fn undo_redeemed(ctx: &HumbleCtx, gamekey: &str, machine_name: &str) -> Result<(), WriteError> {
    let Some(target) =
        find_key(ctx, Some(gamekey), machine_name).filter(|key| state_is(key, "REDEEMED"))
    else {
        return Ok(());
    };
    let composite = composite(gamekey, machine_name);
    // The prior record's own `source`, read raw: a missing one is `None` (never `ownership-exact`).
    let was_auto_settle = match load_local_redeemed(ctx) {
        StoreRead::Ok(records) => records
            .get(&composite)
            .is_some_and(|record| record.source == Some(RedeemSource::OwnershipExact)),
        _ => false,
    };
    delete_local_redeemed(ctx, &composite)?;
    if was_auto_settle {
        let now = ctx.clock.now_ms();
        put_stamp(ctx, StampStore::SettleDeclined, &composite, now, now)?;
    }
    audit(ctx, gamekey, machine_name, "undo_redeemed", &target, None)?;
    patch_cached_state(ctx, gamekey, machine_name, "REVEALED", None)
}
