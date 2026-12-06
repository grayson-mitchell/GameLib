//! The gift-link record (D-59, D-57, REQ-34.4-07), ported from `recordGiftLinkOpened` in `library.ts` and
//! the registration handler that guarded it.
//!
//! GameLib never possesses a gift-link value (the deep link is static): this records only that the user
//! confirmed the "Open Humble" gift action for a giftable-spares key, keyed by machine name, so the
//! Spares view can show the double-gift guard. Gifting does not affect ownership or classification, so
//! there is no recompute.
//!
//! ASVS V4: the renderer is never trusted to have shown the gift button only on an eligible row, so the
//! rule lives HERE: the key must be owned elsewhere AND still UNREVEALED, or the request is refused and
//! nothing is written. (The TypeScript wrote no audit line for a gift link, and neither does this.)

use gamelib_store::json::Json;

use super::find_key;
use crate::ctx::HumbleCtx;
use crate::stores::{put_stamp, StampStore, WriteError};

/// `humbleRecordGiftLinkOpened(machineName)`. `Ok(false)` when the request was refused.
pub fn record_gift_link_opened(ctx: &HumbleCtx, machine_name: &str) -> Result<bool, WriteError> {
    let eligible = find_key(ctx, None, machine_name).is_some_and(|key| {
        key.get("ownedElsewhere").and_then(Json::as_bool) == Some(true)
            && key.get("state").and_then(Json::as_str) == Some("UNREVEALED")
    });
    if !eligible {
        ctx.warn("Humble gift link: rejected for an ineligible key");
        return Ok(false);
    }
    let now = ctx.clock.now_ms();
    put_stamp(ctx, StampStore::GiftedAt, machine_name, now, now)?;
    Ok(true)
}
