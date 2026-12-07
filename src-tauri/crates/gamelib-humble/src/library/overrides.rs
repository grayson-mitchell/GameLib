//! The ownership override (D-42, REQ-34.4-07), ported from `setOwnershipOverride` and
//! `clearOwnershipOverride` in `library.ts` and the registration handler that guarded the first.
//!
//! D-42, T-12-03 and ASVS V4: the ONE authoritative check that an override target is a FUZZY match lives
//! HERE, inside the op, and nowhere in a caller. The renderer is never trusted to have gated its own
//! button: a request for an exact-match key (ground truth, D-44, never overridable) or an unknown one is
//! refused and writes nothing.

use gamelib_store::json::Json;

use super::find_key;
use super::ownership::recompute_ownership;
use crate::ctx::HumbleCtx;
use crate::stores::{delete_stamp, put_stamp, StampStore, WriteError};

/// `humbleSetOwnershipOverride(machineName)`: records the user's "not the same game" correction for a
/// FUZZY match, then recomputes at once so the renderer reflects the cleared flag. `Ok(false)` when the
/// request was refused (nothing written).
pub fn set_ownership_override(ctx: &HumbleCtx, machine_name: &str) -> Result<bool, WriteError> {
    let fuzzy = find_key(ctx, None, machine_name)
        .is_some_and(|key| key.get("matchConfidence").and_then(Json::as_str) == Some("fuzzy"));
    if !fuzzy {
        ctx.warn("Humble override: rejected for a key that is not a fuzzy match");
        return Ok(false);
    }
    let now = ctx.clock.now_ms();
    put_stamp(ctx, StampStore::OwnershipOverride, machine_name, now, now)?;
    recompute_ownership(ctx)?;
    Ok(true)
}

/// `humbleClearOwnershipOverride(machineName)`: removes a recorded override, then recomputes so a
/// still-valid fuzzy match is restored. Clearing one that is not there is harmless.
pub fn clear_ownership_override(ctx: &HumbleCtx, machine_name: &str) -> Result<(), WriteError> {
    delete_stamp(ctx, StampStore::OwnershipOverride, machine_name)?;
    recompute_ownership(ctx)
}
