//! `getKeys()` and `getSyncState()` (HSYNC-02, D-25), the two reads the renderer's cache-then-sync render
//! starts from. Both are pure reads of the stores: no network, no write.

use gamelib_store::json::{Json, Obj};
use serde_json::{json, Value};

use super::display_keys;
use crate::ctx::HumbleCtx;
use crate::stores::HumbleStore;

/// `getKeys()`: every cached key of every order, with the two internal-only fields (`keyindex`,
/// `revealedKeyValue`) stripped, in store order. Never a plaintext key value (C4, T-14-02).
pub fn get_keys(ctx: &HumbleCtx) -> Value {
    Value::Array(display_keys(ctx).iter().map(Json::to_value).collect())
}

/// `getSyncState()`: the stored sync state, or `{ syncedAt: null, syncError: 'none' }` for a store with
/// none (a stored value that is not an object reads as none too).
pub fn get_sync_state(ctx: &HumbleCtx) -> Value {
    let stored = HumbleStore::Sync
        .open(ctx)
        .and_then(|store| store.get("state"));
    match stored {
        Some(Json::Obj(state)) => state_value(&state),
        _ => json!({ "syncedAt": null, "syncError": "none" }),
    }
}

fn state_value(state: &Obj) -> Value {
    Json::Obj(state.clone()).to_value()
}
