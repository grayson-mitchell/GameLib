//! The Refresh apply and the enrichment apply: the owner_meta group's writers (D-10).
//!
//! # Why a merge and not a replace
//!
//! A Refresh is one network call of up to 150 s. The entries it hands back were assembled from install
//! state read before that call, so writing them over the library would revert an install, an
//! uninstall or an install start that landed meanwhile (79-REVIEW WR-01 and WR-04). The TS patches this
//! after the fact (`overlayLiveInstallState`); here the owner cannot make the mistake at all, because a
//! Refresh never writes an install, resume or mac_arch key onto an entry the owner already holds:
//!
//! - an entry already held takes its owner_meta keys from the result ([`OWNER_META_KEYS`](crate::groups::OWNER_META_KEYS)) and every
//!   other key from itself;
//! - an entry the owner does not hold yet is inserted whole (its install fields came from a snapshot, so
//!   its appId is returned in [`RefreshReply::needs_reconcile`] for one reconcile pass);
//! - an entry absent from the result is removed, as `library.clear()` followed by a `set` per entry does
//!   today;
//! - the order of the entries is the order of the result.
//!
//! One Refresh is one coalesced `steam_library` write and one `steam_sync` write. This takes the entries
//! and the time of the Refresh only: the `steam_metadata` writes, and the drop of the metadata of apps
//! that left the library, are `gamelib-steamsvc`'s, next to this apply. [`RefreshReply`] tells it which
//! entries went and which of them were in use.
//!
//! # The enrichment apply
//!
//! [`Owner::apply_enrichment`] merges the owner_meta keys of an enriched game into the entry the owner
//! holds now, except the identity keys ([`IDENTITY_KEYS`](crate::groups::IDENTITY_KEYS)): the caller names
//! the target by its app id, and a game that says otherwise must not re-key the entry (the dispatch edge
//! refuses one that names another app). It never fabricates an absent entry and never reverts install state (RESEARCH Pitfall 3:
//! the TS writes the whole game, built before the fetch, over the live entry). It pushes the entry and
//! writes it on the coalescing schedule: the TS pushed it and left `steam_library` alone, so a quit lost
//! it and the next boot fetched the game again (quick 261203-chy, the named deltas of `golden/enrichment`).
//!
//! What it writes: the owner_meta keys of an entry the library holds, merged by `insert_js`, in the next
//! window's one library write. What it can never write: an entry for an app the library does not hold
//! (nothing changes, nothing is pushed, nothing is written), `app_name` or `runner`, and an install, resume
//! or mac_arch key (an install that landed during the fetch is kept, on disk too).
//!
//! The write bound of a full pass: the window closes after 300 ms of quiet and at the latest 2 s after its
//! first change, so a pass of duration T makes at most T / 2 s + 1 library writes while games land less
//! than 300 ms apart, and never more than one per enriched game. Measured with paused time over 409 games
//! 100 ms apart (five 500 ms fetches in flight): 20 to 21 library writes in 41 s, 13 at 60 ms apart. One write of
//! 409 entries (514 KB) took 9.7 ms median in a release build and 31 ms in a debug build. The pass already
//! writes `steam_metadata` once per game from the TypeScript, so this never more than doubles the writes. A
//! Refresh's own enrichment stage is inside its one write and is not affected.

use gamelib_store::json::{Json, Obj};
use indexmap::IndexMap;

use crate::entry::{app_id_of, clamp_entry, strip_invalid_optional};
use crate::groups::{is_owner_meta_key, IDENTITY_KEYS};
use crate::owner::{Effect, OpReply, Owner, Slot};
use crate::persist::PersistClass;

/// What a Refresh hands the owner: the entries Rust assembled and the time it finished.
#[derive(Debug, Clone, PartialEq)]
pub struct RefreshInput {
    /// The assembled `SteamGameInfo` entries, in the order they are shown.
    pub entries: Vec<Json>,
    /// The Refresh's time, for `steam_sync.json`'s `syncedAt`.
    pub synced_at_ms: u64,
}

/// What a Refresh did to the library.
#[derive(Debug, Clone, PartialEq)]
pub struct RefreshReply {
    /// The owner's `rev` after the Refresh.
    pub rev: u64,
    /// Every entry now in the library from this Refresh, in result order (each was pushed).
    pub upserts: Vec<Json>,
    /// AppIds the owner held that the result no longer lists.
    pub removed: Vec<String>,
    /// The `removed` appIds whose entry was installed or held an install record (a resume marker or an
    /// install-start record): what the library knows of a game that is still on the machine.
    pub removed_in_use: Vec<String>,
    /// AppIds the owner did not hold: their install fields came from a snapshot.
    pub needs_reconcile: Vec<String>,
}

/// Whether the library knows of something of this game on the machine: it is installed, or `install` holds
/// anything (a resume marker or an install-start record).
fn in_use(entry: &Json) -> bool {
    entry.get("is_installed") == Some(&Json::Bool(true))
        || matches!(entry.get("install"), Some(Json::Obj(install)) if !install.is_empty())
}

/// An entry the owner holds, rebuilt from the result: owner_meta keys from `result`, every other key
/// from `current`. Keys follow the result's order (as the TS, which starts from the result entry); a key
/// only `current` has goes after them, in its own order.
fn merge_owner_meta(current: &Obj, result: &Obj) -> Obj {
    let mut out = Obj::new();
    for (key, value) in result.iter() {
        if is_owner_meta_key(key) {
            out.insert_js(key.clone(), value.clone());
        } else if let Some(own) = current.get(key) {
            out.insert_js(key.clone(), own.clone());
        }
    }
    for (key, value) in current.iter() {
        if !is_owner_meta_key(key) && !out.contains_key(key) {
            out.insert_js(key.clone(), value.clone());
        }
    }
    out
}

/// The Refresh's strip (`strip_invalid_optional`) applied to the owner_meta keys of an entry the owner
/// already holds. The other keys are the entry's own and are not the Refresh's to rewrite, so they stay
/// exactly as they are, in the same place. (The TS stripped everything it wrote, install fields
/// included; the install fields it wrote came from Rust's assembler and were valid, so nothing can
/// differ.)
fn strip_owner_meta(merged: &Json) -> Json {
    let stripped = strip_invalid_optional(merged);
    let (Json::Obj(own), Json::Obj(clean)) = (merged, &stripped) else {
        return stripped;
    };
    let mut out = Obj::new();
    for (key, value) in own.iter() {
        if is_owner_meta_key(key) {
            if let Some(kept) = clean.get(key) {
                out.insert_js(key.clone(), kept.clone());
            }
        } else {
            out.insert_js(key.clone(), value.clone());
        }
    }
    Json::Obj(out)
}

impl Owner {
    /// Applies one Refresh result. One lock, one rev, one coalesced `steam_library` write and one
    /// `steam_sync` `syncedAt` write; every entry is pushed in result order after the lock is released.
    ///
    /// Each stored entry is truncated to the string bound (D-08) and then stripped of undeclared keys and
    /// rejected optional members, in that order, as the TS strip over the steam GameInfo schema does. The
    /// strip of an entry the owner already holds covers its owner_meta keys only.
    /// An item that is not an object or has no appId is dropped.
    pub fn apply_refresh(&self, input: RefreshInput) -> RefreshReply {
        let mut to_log = Vec::new();
        let reply = {
            let mut st = self.inner.lock();
            st.rev += 1;
            let rev = st.rev;
            let mut next: IndexMap<String, Slot> = IndexMap::with_capacity(input.entries.len());
            let mut upserts = Vec::with_capacity(input.entries.len());
            let mut needs_reconcile = Vec::new();
            for game in input.entries {
                let Some(app_id) = app_id_of(&game).map(str::to_string) else {
                    continue;
                };
                let Json::Obj(result) = &game else {
                    continue;
                };
                let held = st.entries.get(&app_id).map(|slot| &slot.entry);
                let is_held = matches!(held, Some(Json::Obj(_)));
                let mut merged = match held {
                    Some(Json::Obj(current)) => Json::Obj(merge_owner_meta(current, result)),
                    _ => {
                        needs_reconcile.push(app_id.clone());
                        game.clone()
                    }
                };
                let cut = clamp_entry(&mut merged);
                Self::note_clamped(&mut st, &app_id, cut, &mut to_log);
                let clean = if is_held {
                    strip_owner_meta(&merged)
                } else {
                    strip_invalid_optional(&merged)
                };
                // An entry whose value did not change keeps the rev it had.
                let kept = st
                    .entries
                    .get(&app_id)
                    .filter(|old| old.entry == clean)
                    .map(|old| old.rev);
                st.effects.push_back(Effect::Emit {
                    channel: "pushGameToLibrary",
                    args: vec![clean.to_value()],
                });
                upserts.push(clean.clone());
                // A repeated appId keeps its first position and its last value, as a Map does.
                next.insert(
                    app_id,
                    Slot {
                        entry: clean,
                        rev: kept.unwrap_or(rev),
                    },
                );
            }
            let removed: Vec<String> = st
                .entries
                .keys()
                .filter(|id| !next.contains_key(*id))
                .cloned()
                .collect();
            let removed_in_use = removed
                .iter()
                .filter(|id| st.entries.get(*id).is_some_and(|slot| in_use(&slot.entry)))
                .cloned()
                .collect();
            st.entries = next;
            self.inner
                .mark_library_changed(&mut st, PersistClass::Coalesced);
            st.synced_at = Some(input.synced_at_ms);
            self.inner.mark_sync_changed(&mut st);
            RefreshReply {
                rev,
                upserts,
                removed,
                removed_in_use,
                needs_reconcile,
            }
        };
        self.after_op(PersistClass::Coalesced, to_log);
        reply
    }

    /// Applies one enriched game (`steamcm_store_enrich`): its owner_meta keys are merged into the entry
    /// the owner holds now, by `insert_js`, so a key the entry has keeps its place. The identity keys
    /// ([`IDENTITY_KEYS`](crate::groups::IDENTITY_KEYS)) are skipped. An absent entry stays absent (no
    /// change, no push, no write), and no install, resume or mac_arch key is written. The entry
    /// is pushed and written on the coalescing schedule (the TS pushed it and never wrote it, so a quit
    /// lost it: quick 261203-chy). A pass of duration T makes at most T / 2 s + 1 library writes and never
    /// more than one per enriched game; see the module doc.
    pub fn apply_enrichment(&self, app_id: &str, game: Json) -> OpReply {
        self.edit_existing(app_id, PersistClass::Coalesced, Vec::new(), |entry| {
            if let Json::Obj(enriched) = &game {
                for (key, value) in enriched.iter() {
                    if is_owner_meta_key(key) && !IDENTITY_KEYS.contains(&key.as_str()) {
                        entry.insert_js(key.clone(), value.clone());
                    }
                }
            }
        })
    }
}
