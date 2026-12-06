//! The Humble library (Phase 94, plan 25, D-06, D-17, D-21): the sync, the ownership recompute and the
//! key and sync-state reads, ported from `src/backend/humble/library.ts`.
//!
//! - [`sync`]: the fence, the cooldown, paging through the adapter, classify and dedup, the Steam
//!   cross-reference, the three events, and the hooks that follow a sync (the expiry digest and the
//!   Steam app-id pass).
//! - [`ownership`]: the ownership overlay recompute (the op the Steam refresh calls) and its auto-settle.
//! - [`keys`]: `getKeys` and `getSyncState`.
//!
//! A cached key is an ordered JSON object, not a struct: its key order is part of the bytes of
//! `humble_library.json`, and the file also holds the internal-only `keyindex` and `revealedKeyValue`
//! and any field a newer writer added. The typed [`HumbleKey`] is only what `dedup` and the digest read;
//! every write goes back onto the object in place.
//!
//! Nothing here is wired to a renderer channel or to a TypeScript caller: the TypeScript library still
//! owns sync until the one-commit switch in 94-29, so each file has one writer at every commit.

pub mod keys;
pub mod ownership;
pub mod sync;

use std::sync::Arc;

use gamelib_store::host::Store;
use gamelib_store::json::{Json, Obj};
use gamelib_store::table::row_for_key;
use serde_json::{json, Value};

use crate::classify::{HumbleKey, HumbleKeyState, MatchConfidence};
use crate::ctx::HumbleCtx;
use crate::dedup::SteamGame;
use crate::stores::{self, Entry, HumbleStore, StoreRead};

/// The two fields of a cached key that never reach the renderer (C4, T-14-02): the reveal's `keyindex` and
/// the plaintext of a revealed key.
pub(crate) const INTERNAL_FIELDS: [&str; 2] = ["keyindex", "revealedKeyValue"];

/// `gamekey:machineName`, the composite every per-key store is keyed by (a machine name alone collides
/// across two orders).
pub(crate) fn composite(gamekey: &str, machine_name: &str) -> String {
    format!("{gamekey}:{machine_name}")
}

/// The wire word of a key state, as `HumbleKeyState` serialises it.
pub(crate) fn state_word(state: HumbleKeyState) -> &'static str {
    match state {
        HumbleKeyState::Unpicked => "UNPICKED",
        HumbleKeyState::Unrevealed => "UNREVEALED",
        HumbleKeyState::Revealed => "REVEALED",
        HumbleKeyState::Redeemed => "REDEEMED",
        HumbleKeyState::Unredeemable => "UNREDEEMABLE",
    }
}

pub(crate) fn confidence_word(confidence: MatchConfidence) -> &'static str {
    match confidence {
        MatchConfidence::Exact => "exact",
        MatchConfidence::Fuzzy => "fuzzy",
        MatchConfidence::None => "none",
    }
}

fn parse_confidence(word: &str) -> Option<MatchConfidence> {
    match word {
        "exact" => Some(MatchConfidence::Exact),
        "fuzzy" => Some(MatchConfidence::Fuzzy),
        "none" => Some(MatchConfidence::None),
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------------
// The Steam gate
// ------------------------------------------------------------------------------------------------

/// WR-01: the D-48/T-12-02 Steam connectivity double gate, ONE helper for both of its readers (the
/// commit-time branch selector and the recompute's no-op gate), so they can never drift apart. `open` is
/// true only when Steam is signed in AND its library is non-empty: a Steam hiccup (a disconnect, an empty
/// library mid-refresh) reads as CLOSED, so no caller ever zeroes a previously computed
/// `ownedElsewhere: true` (keep-last-known).
pub(crate) struct SteamGate {
    pub open: bool,
    /// The snapshot a caller hands to `dedup` when the gate is open; empty when it is closed.
    pub games: Vec<SteamGame>,
}

fn open_foreign(ctx: &HumbleCtx, key: &str, dir: &str, file: &str) -> Option<Arc<Store>> {
    let row = row_for_key(key)?;
    ctx.host
        .open_row(row, ctx.user_data.join(dir).join(file))
        .ok()
}

/// `steamUser.isLoggedIn()`: `Boolean(configStore.get_nodefault('isLoggedIn'))` over the Steam config
/// document, read through the store host.
fn steam_signed_in(ctx: &HumbleCtx) -> bool {
    open_foreign(ctx, "steam_store/config", "steam_store", "config.json")
        .and_then(|store| store.get("isLoggedIn"))
        .is_some_and(|value| stores::truthy(&value))
}

/// The Steam library's `app_name` and `title` pairs: the `games` array of the Steam owner's
/// `steam_library` file, read through the store host.
fn steam_games(ctx: &HumbleCtx) -> Vec<SteamGame> {
    let Some(Json::Arr(items)) = open_foreign(
        ctx,
        "store_cache/steam_library",
        "store_cache",
        "steam_library.json",
    )
    .and_then(|store| store.get("games")) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            Some(SteamGame {
                app_name: item.get("app_name")?.as_str()?.to_string(),
                title: item.get("title")?.as_str()?.to_string(),
            })
        })
        .collect()
}

pub(crate) fn steam_gate(ctx: &HumbleCtx) -> SteamGate {
    if !steam_signed_in(ctx) {
        return SteamGate {
            open: false,
            games: Vec::new(),
        };
    }
    let games = steam_games(ctx);
    SteamGate {
        open: !games.is_empty(),
        games,
    }
}

// ------------------------------------------------------------------------------------------------
// Store reads
// ------------------------------------------------------------------------------------------------

/// `store.has(key)`: whether a record exists, whatever it holds.
pub(crate) fn has_record(ctx: &HumbleCtx, which: HumbleStore, key: &str) -> bool {
    which
        .open(ctx)
        .is_some_and(|store| store.get(key).is_some())
}

/// Every cached order, in file order. A library the host could not read reads as empty here (a getter
/// never throws); a writer that needs the file checks it with [`stores::load_library`] itself.
pub(crate) fn cached_orders(ctx: &HumbleCtx) -> Vec<(String, Entry)> {
    match stores::load_library(ctx) {
        StoreRead::Ok(entries) => entries,
        _ => Vec::new(),
    }
}

/// The `keys` array of a cached order, each key as the ordered object it is stored as. A value that is
/// not an object is skipped, as a shape the TypeScript could not have written.
pub(crate) fn entry_keys(entry: &Entry) -> Vec<Obj> {
    match entry.get("keys") {
        Some(Json::Arr(items)) => items
            .iter()
            .filter_map(|item| match item {
                Json::Obj(obj) => Some(obj.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn keys_json(keys: Vec<Obj>) -> Json {
    Json::Arr(keys.into_iter().map(Json::Obj).collect())
}

/// `toDisplayKey`: the key without the two internal-only fields. The one strip point every renderer push
/// goes through.
pub(crate) fn display_key(key: &Obj) -> Json {
    let mut shown = Obj::new();
    for (field, value) in key.iter() {
        if !INTERNAL_FIELDS.contains(&field.as_str()) {
            shown.insert_js(field.clone(), value.clone());
        }
    }
    Json::Obj(shown)
}

/// `getKeys()`: every cached key of every order, display-safe, in store order.
pub fn display_keys(ctx: &HumbleCtx) -> Vec<Json> {
    cached_orders(ctx)
        .iter()
        .flat_map(|(_, entry)| entry_keys(entry))
        .map(|key| display_key(&key))
        .collect()
}

/// A cached key as the typed key `dedup` and the digest read. `None` for an object that is not a key
/// (such a key is left exactly as it is).
pub(crate) fn typed_key(key: &Obj) -> Option<HumbleKey> {
    serde_json::from_value(Json::Obj(key.clone()).to_value()).ok()
}

/// `needsSteamAppId`: a Steam key with no usable app id (Humble's library API no longer supplies one).
pub(crate) fn needs_steam_app_id(key: &HumbleKey) -> bool {
    key.platform == "steam"
        && key.state != HumbleKeyState::Unpicked
        && key
            .steam_app_id
            .as_deref()
            .map_or(true, |id| id.is_empty() || id == "0")
}

/// The stored `ownedElsewhere` / `matchConfidence` of a cached key, when it holds both in a usable shape.
pub(crate) fn stored_overlay(key: &Obj) -> (Option<bool>, Option<MatchConfidence>) {
    (
        key.get("ownedElsewhere").and_then(Json::as_bool),
        key.get("matchConfidence")
            .and_then(Json::as_str)
            .and_then(parse_confidence),
    )
}

/// Writes the ownership overlay onto a stored key, each field in place (a missing one goes last).
pub(crate) fn set_overlay(key: &mut Obj, owned_elsewhere: bool, confidence: MatchConfidence) {
    key.insert_js("ownedElsewhere", Json::Bool(owned_elsewhere));
    key.insert_js(
        "matchConfidence",
        Json::Str(confidence_word(confidence).to_string()),
    );
}

// ------------------------------------------------------------------------------------------------
// Pushes to the renderer
// ------------------------------------------------------------------------------------------------

/// A frontend message with one payload, through the shell's emitter.
pub(crate) fn emit(ctx: &HumbleCtx, channel: &str, payload: Value) {
    ctx.emitter.emit(channel, vec![payload]);
}

/// `sendFrontendMessage('humbleKeysUpdated', getKeys())`.
pub(crate) fn emit_keys_updated(ctx: &HumbleCtx) {
    let keys: Vec<Value> = display_keys(ctx).iter().map(Json::to_value).collect();
    emit(ctx, "humbleKeysUpdated", Value::Array(keys));
}

/// `sendFrontendMessage('humbleSyncProgress', { done, total })`.
pub(crate) fn emit_progress(ctx: &HumbleCtx, done: usize, total: usize) {
    emit(
        ctx,
        "humbleSyncProgress",
        json!({ "done": done, "total": total }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(fields: &[(&str, Json)]) -> Obj {
        let mut obj = Obj::new();
        for (name, value) in fields {
            obj.insert_js(*name, value.clone());
        }
        obj
    }

    #[test]
    fn a_display_key_drops_exactly_the_two_internal_fields_and_keeps_the_order() {
        let stored = key(&[
            ("gamekey", Json::Str("g".to_string())),
            ("keyindex", Json::Str("steam".to_string())),
            ("revealedKeyValue", Json::Str("SECRET".to_string())),
            ("title", Json::Str("t".to_string())),
        ]);
        let shown = display_key(&stored);
        let names: Vec<&str> = shown
            .as_object()
            .expect("an object")
            .iter()
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(names, ["gamekey", "title"]);
        assert!(!format!("{:?}", shown.to_value()).contains("SECRET"));
    }

    #[test]
    fn a_composite_key_never_collides_across_two_orders() {
        assert_ne!(composite("a", "m"), composite("b", "m"));
        assert_eq!(composite("a", "m"), "a:m");
    }

    #[test]
    fn an_overlay_is_set_in_place_and_read_back() {
        let mut stored = key(&[
            ("ownedElsewhere", Json::Bool(false)),
            ("title", Json::Str("t".to_string())),
            ("matchConfidence", Json::Str("none".to_string())),
        ]);
        set_overlay(&mut stored, true, MatchConfidence::Exact);
        let names: Vec<&str> = stored.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["ownedElsewhere", "title", "matchConfidence"]);
        assert_eq!(
            stored_overlay(&stored),
            (Some(true), Some(MatchConfidence::Exact))
        );
    }
}
