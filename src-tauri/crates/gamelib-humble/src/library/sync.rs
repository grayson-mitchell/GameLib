//! The Humble library sync (HSYNC-01/02/03/04, D-06, D-17, D-21), ported from `sync` and `runSync` in
//! `library.ts`.
//!
//! Cache-then-sync: the cache on disk renders with no network, and a sync is asked for separately. It fails
//! soft: a Humble denial or a network, timeout or 5xx failure NEVER clears the cache, it records
//! `syncError` (and a cooldown for a 403 or 429) so the renderer keeps the last known good library.
//!
//! The whole library is fetched in ONE paged run through the adapter (`get_library_orders`, the site's
//! `filterUserLibrary` server action, all-or-nothing), and then every item is classified and committed
//! locally, so a failed fetch leaves the cache exactly as it was. That run opens its one action session on
//! `/home/library`, reuses it for every page and for a re-discovered id, and closes it on every path.
//!
//! What a sync does, in the TypeScript's order: read the session, honour the denial cooldown, fetch, push
//! the first progress, classify and commit each order (pushing progress and the key inventory after each),
//! prune what the fresh library no longer holds, record the sync state, recompute the ownership overlay,
//! start the Steam app-id pass, and run the expiry digest. The three events are the ones the renderer
//! already reads, with the payloads and in the order the goldens record (D-17).
//!
//! Rust-only additions (D-21): one sync runs at a time through [`crate::sync_fence::SyncFence`] and holds a
//! `humble-sync` shutdown registrant for exactly its duration; a cancelled token stops it at the next
//! request, gap or order and leaves the last committed state (every write is one whole store write, so
//! never a half-written file).

use std::collections::{BTreeMap, HashSet};

use gamelib_core::shutdown::Registrant;
use gamelib_store::json::{Json, Num, Obj};

use super::keys::get_sync_state;
use super::ownership::{is_freezable_key, recompute_ownership};
use super::{
    cached_orders, composite, emit, emit_keys_updated, emit_progress, entry_keys, has_record,
    keys_json, needs_steam_app_id, steam_gate, stored_overlay, typed_key,
};
use crate::adapter::library_action::get_library_orders;
use crate::adapter::{AdapterError, Fetched};
use crate::app_id_resolver::{lookup_cached, resolve_pass};
use crate::classify::{
    classify_order, describe_skipped_entitlements, describe_zero_key_order, HumbleKey, KeyIndex,
    HUMBLE_CLASSIFIER_VERSION,
};
use crate::ctx::HumbleCtx;
use crate::dedup::recompute_ownership as dedup_recompute_ownership;
use crate::expiration_alerts::{detect_and_notify_expiration_transitions, AlertKey, AlertOptions};
use crate::js_value::JsValue;
use crate::secrets::HumbleSlot;
use crate::stores::{
    delete_library_entry, load_sync_state, patch_sync_state, put_library_entry, Entry, HumbleStore,
    SyncPatch, WriteError,
};
use crate::sync_fence::{join, Begin, PassGuard};
use crate::user::probe::{flag_expired_and_push, ExpiryOrigin};

/// D-25: the bound on the sync's fan-out. The library arrives in one paged fetch, so what is fanned out
/// is local work with nothing to overlap; the bound is kept for the pool's shape ([`run_bounded`]).
pub const HUMBLE_SYNC_CONCURRENCY: usize = 3;

/// D-33: how long a 403 or 429 denial gates even the manual refresh (15 minutes). Enforced here in the
/// backend, not only by the renderer's possibly stale disabled button.
pub const HUMBLE_COOLDOWN_MS: u64 = 15 * 60 * 1000;

/// A sync's overall outcome (`SyncOutcome.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    Ok,
    Partial,
    Failed,
}

impl SyncStatus {
    /// The word the renderer reads.
    pub fn word(self) -> &'static str {
        match self {
            SyncStatus::Ok => "ok",
            SyncStatus::Partial => "partial",
            SyncStatus::Failed => "failed",
        }
    }
}

/// What a sync answers: its status, and the Steam app-id pass it started but did not wait for (the pass
/// must not hold the sync spinner: `startSteamAppIdResolvePass` is not awaited). The caller drives the
/// pass with [`run_app_id_pass`], or [`crate::spawn_app_id_pass`] to run it in the background.
pub struct SyncOutcome {
    pub status: SyncStatus,
    pub app_id_pass: Option<AppIdPass>,
}

/// The Steam app-id pass a sync started: the titles of the Steam keys that lack an app id, the fence
/// generation it was started under (a disconnect makes it stale), and the one pass slot. The slot frees
/// when this drops, whether the pass ran or not.
pub struct AppIdPass {
    titles: Vec<String>,
    generation: u64,
    _slot: PassGuard,
    _registrant: Registrant,
}

impl AppIdPass {
    /// How many titles the pass will look at.
    pub fn titles(&self) -> usize {
        self.titles.len()
    }
}

/// What a sync hands to the pieces that follow it. A seam so a replay can record the digest call exactly
/// where the TypeScript's test recorded it, instead of running it.
pub trait SyncHooks: Send + Sync {
    /// The expiry digest (HSTORE-03), run after the ownership recompute and after the stale-fence check:
    /// `keys` is `getKeys()`, `suppress` is "this was the first sync of this connection".
    fn digest(&self, ctx: &HumbleCtx, keys: &[AlertKey], suppress: bool);
}

/// The hooks a real sync runs: the real digest, gated by the settings the shell answers.
pub struct RealHooks;

impl SyncHooks for RealHooks {
    fn digest(&self, ctx: &HumbleCtx, keys: &[AlertKey], suppress: bool) {
        let opts = AlertOptions {
            suppress_notifications: suppress,
            notify_humble_expirations: ctx
                .ui
                .as_ref()
                .is_some_and(|ui| ui.notify_humble_expirations()),
            steam_deck_game_mode: ctx.ui.as_ref().is_some_and(|ui| ui.steam_deck_game_mode()),
        };
        let _ = detect_and_notify_expiration_transitions(ctx, keys, &opts);
    }
}

/// Why a sync stopped without an outcome of its own.
enum Abort {
    /// The application began to exit: the last committed state stays.
    Shutdown,
    /// A store write failed, as a fixed word (never a path or a value).
    Store(&'static str),
}

impl From<WriteError> for Abort {
    fn from(error: WriteError) -> Abort {
        Abort::Store(match error {
            WriteError::Unavailable(_) => "store unavailable",
            WriteError::Unreadable(_) => "store unreadable",
            WriteError::Io(_) => "store write failed",
        })
    }
}

/// How one order fared (`OrderFetchOutcome`). The library arrives already fetched, so committing is local
/// and an order can only be `Ok` or, when a disconnect landed first, `Transient`; the other three are kept
/// because the sync's summary and its abort rule read them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OrderOutcome {
    Ok,
    SchemaError,
    AccessDenied,
    SessionExpired,
    Transient,
}

struct OrderResult {
    outcome: OrderOutcome,
    /// An `Ok` order that classified to ZERO keys (diagnosed in the log).
    zero_keys: bool,
}

/// `HumbleLibrary.sync()`: the real hooks.
pub async fn sync(ctx: &HumbleCtx) -> SyncOutcome {
    sync_with(ctx, &RealHooks).await
}

/// `HumbleLibrary.sync()` over chosen hooks.
///
/// Single flight: a second call while one is running joins it and gets its status (startup, sign-in and
/// the refresh button can all ask, and concurrent syncs would double the request pressure on Humble and
/// interleave the renderer's progress counters). The terminal state is pushed on EVERY exit path of the
/// run, so the renderer's `syncing` can never stay true.
pub async fn sync_with(ctx: &HumbleCtx, hooks: &dyn SyncHooks) -> SyncOutcome {
    let lead = match ctx.sync_fence.begin() {
        Begin::Join(running) => {
            return SyncOutcome {
                status: join(running).await,
                app_id_pass: None,
            }
        }
        Begin::Lead(lead) => lead,
    };
    let _registrant = ctx.shutdown.register("humble-sync");
    let generation = ctx.sync_fence.current();
    // CR-01: the sign-in epoch this sync began under, so a session-expired verdict it reports cannot
    // land on a sign-in or a disconnect that arrived meanwhile.
    let epoch_at_start = ctx.sign_in.capture();

    let (status, app_id_pass) = match run_sync(ctx, generation, epoch_at_start, hooks).await {
        Ok(done) => done,
        Err(Abort::Shutdown) => {
            ctx.warn("Humble sync: stopped by shutdown");
            (SyncStatus::Failed, None)
        }
        Err(Abort::Store(why)) => {
            // WR-01: the contract is "returns the overall outcome, never throws". Record it, resolve failed.
            ctx.error(&format!("Humble sync: unexpected failure: {why}"));
            // CR-01: never write into a store a mid-sync disconnect just wiped.
            if generation == ctx.sync_fence.current() {
                let _ = set_sync_state(ctx, &SyncPatch::new().sync_error("network"));
            }
            (SyncStatus::Failed, None)
        }
    };
    lead.finish(status);
    emit_sync_state(ctx);
    SyncOutcome {
        status,
        app_id_pass,
    }
}

/// `emitSyncState`: the authoritative state, pushed at the end of every sync.
fn emit_sync_state(ctx: &HumbleCtx) {
    emit(ctx, "humbleSyncStateChanged", get_sync_state(ctx));
}

fn set_sync_state(ctx: &HumbleCtx, patch: &SyncPatch) -> Result<(), WriteError> {
    patch_sync_state(ctx, patch, ctx.clock.now_ms())
}

async fn run_sync(
    ctx: &HumbleCtx,
    generation: u64,
    epoch_at_start: u64,
    hooks: &dyn SyncHooks,
) -> Result<(SyncStatus, Option<AppIdPass>), Abort> {
    // CR-01 disconnect fence: `disconnect` bumps the generation BEFORE it wipes the stores, so from then
    // on this sync is stale: no commit, no sync-state write, no push, no further authenticated request.
    let is_stale = || ctx.sync_fence.current() != generation;
    let failed = Ok((SyncStatus::Failed, None));

    let cookie = ctx.secrets.get(ctx, HumbleSlot::Session).await;
    if cookie.is_empty() {
        return failed;
    }

    // D-33: a 403 or 429 denial gates EVERY sync, the manual refresh included, until the cooldown ends.
    let current = load_sync_state(ctx).ok().unwrap_or_default();
    // HSTORE-03 (locked decision 3): a null `syncedAt` means this is the first sync of this connection, so
    // the digest seeds its baseline silently instead of firing a notification for every key.
    let had_prior_snapshot = current.synced_at.is_some();
    if let Some(until) = current.cooldown_until {
        if until != 0.0 && until > ctx.clock.now_ms() as f64 {
            ctx.warn("Humble sync: skipped - denial cooldown active");
            return failed;
        }
    }

    let now_ms = ctx.clock.now_ms() as i64;

    // Everything but a typed 401, 403 or 429 is still a throw here (a network failure, a timeout, a 5xx).
    let fetched = match get_library_orders(ctx, &cookie).await {
        Ok(fetched) => fetched,
        Err(AdapterError::Shutdown) => return Err(Abort::Shutdown),
        Err(error) => {
            // Transient class (T-11-08, D-31): cache untouched, no cooldown (Humble did not deny us). The
            // words are the adapter error's fixed categories (no URL, header or body), so the cause class
            // of a failed sync reaches `gamelib.log` (gap `test: 50`).
            ctx.warn(&format!(
                "Humble sync: library fetch threw (transient), cache untouched: {error}"
            ));
            if !is_stale() {
                set_sync_state(ctx, &SyncPatch::new().sync_error("network"))?;
            }
            return failed;
        }
    };
    let orders = match fetched {
        Fetched::Ok(orders) => orders,
        // Expiry is the session owner's (Phase 10, D-08/D-09): no syncError and no cooldown here. The arm
        // reports it through the owner's helper (CR-01), so the flag latches and the renderer is told.
        Fetched::SessionExpired => {
            flag_expired_and_push(ctx, epoch_at_start, ExpiryOrigin::Sync);
            return failed;
        }
        Fetched::AccessDenied => {
            ctx.warn("Humble sync: library fetch access_denied, cache untouched");
            if !is_stale() {
                let until = ctx.clock.now_ms() + HUMBLE_COOLDOWN_MS;
                set_sync_state(
                    ctx,
                    &SyncPatch::new().sync_error("denied").cooldown_until(until),
                )?;
            }
            return failed;
        }
        Fetched::SchemaError(_) => {
            // An unrecognised shape or an undiscoverable action id: Humble changed its site again.
            ctx.warn("Humble sync: library fetch schema_error, cache untouched");
            if !is_stale() {
                set_sync_state(ctx, &SyncPatch::new().sync_error("network"))?;
            }
            return failed;
        }
    };

    // Every library item is re-classified on every sync: the whole library is already in memory.
    let total = orders.len();
    let mut done = 0usize;
    // WR-05: the initial progress push comes BEFORE any order resolves.
    if !is_stale() {
        emit_progress(ctx, 0, total);
    }

    let token = ctx.shutdown.token();
    let results = run_bounded(&orders, HUMBLE_SYNC_CONCURRENCY, |order| {
        if token.is_cancelled() {
            return Err(Abort::Shutdown);
        }
        let result = fetch_and_commit_order(ctx, order, now_ms, &is_stale)?;
        // CR-01: a fenced-off sync never pushes, or each humbleKeysUpdated would overwrite the empty key
        // list the renderer just set on disconnect.
        if is_stale() {
            return Ok(result);
        }
        done += 1;
        emit_progress(ctx, done, total);
        // D-26 progressive fill: the key inventory is pushed as each order commits.
        emit_keys_updated(ctx);
        Ok(result)
    })?;

    log_summary(ctx, &orders, total, &results);

    if results
        .iter()
        .any(|r| r.outcome == OrderOutcome::SessionExpired)
    {
        // `OrderOutcome::SessionExpired` has no producer today (`fetch_and_commit_order` never builds one),
        // so this arm is unreachable and flags nothing. A producer must add the call to
        // `flag_expired_and_push` here together with the test that drives it.
        return failed;
    }
    let saw_access_denied = results
        .iter()
        .any(|r| r.outcome == OrderOutcome::AccessDenied);
    let saw_failure = results.iter().any(|r| {
        matches!(
            r.outcome,
            OrderOutcome::SchemaError | OrderOutcome::Transient | OrderOutcome::AccessDenied
        )
    });

    // CR-01: a disconnect landed mid-sync: the terminal write below would repopulate what it wiped.
    if is_stale() {
        return failed;
    }

    // Drop the cache entries the fresh library no longer holds (legacy gamekeys from the retired order
    // API, items removed upstream), only after a COMPLETE pass: the fetch is all-or-nothing, so reaching
    // here means `orders` is the whole library.
    if !saw_failure {
        prune_absent(ctx, &orders)?;
    }

    let now = ctx.clock.now_ms();
    let mut patch = SyncPatch::new()
        .synced_at(Some(now))
        .sync_error(if saw_failure { "partial" } else { "none" });
    patch = if saw_access_denied {
        patch.cooldown_until(now + HUMBLE_COOLDOWN_MS)
    } else {
        patch.clear_cooldown_until()
    };
    if !saw_failure {
        // Round 6: stamp the classifier version only after a CLEAN pass, so a partial sync retries the
        // full re-classification instead of freezing a stale entry forever.
        patch = patch.classifier_version(HUMBLE_CLASSIFIER_VERSION);
    }
    set_sync_state(ctx, &patch)?;

    // HDEDUP-01: recompute the overlay against the current Steam library at the end of EVERY sync, after
    // the fence check so a disconnect never repopulates the wiped store here either. A no-op when Steam
    // is disconnected or empty (D-48).
    recompute_ownership(ctx)?;

    // Quick 261114-ca6 (decision 5): the title -> app id pass is started and NOT awaited.
    let app_id_pass = start_app_id_pass(ctx, generation);

    // HSTORE-03 (D-90/D-91/D-92): detect expiration transitions AFTER the recompute and the fence check,
    // so a disconnect landing mid-sync never notifies for a cache that was just wiped.
    hooks.digest(ctx, &alert_keys(ctx), !had_prior_snapshot);

    Ok((
        if saw_failure {
            SyncStatus::Partial
        } else {
            SyncStatus::Ok
        },
        app_id_pass,
    ))
}

/// The small pool of `runBounded`: never more than `limit` items in flight, and no new dispatch the moment
/// a result is a denial or an expiry (what is already in flight still settles). The worker is local and
/// synchronous, so one item is in flight at a time and the items are visited in index order, which is the
/// order the TypeScript's three workers resolved them in.
fn run_bounded<T>(
    items: &[T],
    limit: usize,
    mut worker: impl FnMut(&T) -> Result<OrderResult, Abort>,
) -> Result<Vec<OrderResult>, Abort> {
    debug_assert!(limit >= 1, "a pool needs at least one worker");
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        let result = worker(item)?;
        let stop = matches!(
            result.outcome,
            OrderOutcome::AccessDenied | OrderOutcome::SessionExpired
        );
        results.push(result);
        if stop {
            break;
        }
    }
    Ok(results)
}

/// Redacted per-sync summary (live-UAT round 2 diagnosability): counts only, never a cookie, a gamekey
/// or a key value. THE line to look for in `gamelib.log` when keys do not appear.
fn log_summary(ctx: &HumbleCtx, orders: &[JsValue], total: usize, results: &[OrderResult]) {
    let count = |wanted: OrderOutcome| results.iter().filter(|r| r.outcome == wanted).count();
    let zero_key_orders = results.iter().filter(|r| r.zero_keys).count();
    ctx.info(&format!(
        "Humble sync finished: libraryItems={} committed={}/{total} ok={} schema_error={} denied={} expired={} transient={} zeroKeyOrders={zero_key_orders} keysCached={}",
        orders.len(),
        results.len(),
        count(OrderOutcome::Ok),
        count(OrderOutcome::SchemaError),
        count(OrderOutcome::AccessDenied),
        count(OrderOutcome::SessionExpired),
        count(OrderOutcome::Transient),
        super::display_keys(ctx).len(),
    ));
}

fn order_gamekey(order: &JsValue) -> String {
    order
        .get("gamekey")
        .and_then(JsValue::as_str)
        .unwrap_or("")
        .to_string()
}

/// Drops every cached order whose gamekey is not in the fresh library.
fn prune_absent(ctx: &HumbleCtx, orders: &[JsValue]) -> Result<(), Abort> {
    let live: HashSet<String> = orders.iter().map(order_gamekey).collect();
    let mut pruned = 0usize;
    for (cached, _) in cached_orders(ctx) {
        if !live.contains(&cached) {
            delete_library_entry(ctx, &cached)?;
            pruned += 1;
        }
    }
    if pruned > 0 {
        ctx.info(&format!(
            "Humble sync: pruned {pruned} cache entries absent from the library"
        ));
        emit_keys_updated(ctx);
    }
    Ok(())
}

/// A key with a title-resolved app id filled in from the persistent cache (quick 261114-ca6):
/// synchronous, hit-only, never a request. Keeps the exact tier stable across re-syncs and restarts.
fn with_cached_steam_app_id(ctx: &HumbleCtx, key: HumbleKey) -> HumbleKey {
    if !needs_steam_app_id(&key) {
        return key;
    }
    match lookup_cached(ctx, &key.title) {
        Some(id) => HumbleKey {
            steam_app_id: Some(id),
            steam_app_id_resolved: Some(true),
            ..key
        },
        None => key,
    }
}

/// A freshly classified key as the ordered object the cache stores: the fields in the order
/// `classifyOrder` builds them, with the resolved flag after the overlay, where the spread that adds it
/// puts it.
fn fresh_key_obj(key: &HumbleKey) -> Obj {
    let mut obj = Obj::new();
    obj.insert_js("gamekey", Json::Str(key.gamekey.clone()));
    obj.insert_js("machineName", Json::Str(key.machine_name.clone()));
    obj.insert_js("state", Json::Str(super::state_word(key.state).to_string()));
    obj.insert_js("title", Json::Str(key.title.clone()));
    obj.insert_js("platform", Json::Str(key.platform.clone()));
    obj.insert_js(
        "expiration",
        key.expiration.clone().map_or(Json::Null, Json::Str),
    );
    obj.insert_js("origin", Json::Str(key.origin.clone()));
    if let Some(id) = &key.steam_app_id {
        obj.insert_js("steamAppId", Json::Str(id.clone()));
    }
    obj.insert_js("ownedElsewhere", Json::Bool(key.owned_elsewhere));
    obj.insert_js(
        "matchConfidence",
        Json::Str(super::confidence_word(key.match_confidence).to_string()),
    );
    if let Some(resolved) = key.steam_app_id_resolved {
        obj.insert_js("steamAppIdResolved", Json::Bool(resolved));
    }
    obj
}

/// A `keyindex` as the store holds it: a string, or a number as `JSON.stringify` writes it.
fn key_index_json(index: &KeyIndex) -> Json {
    match index {
        KeyIndex::Text(text) => Json::Str(text.clone()),
        KeyIndex::Number(n) if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 => {
            if *n >= 0.0 {
                Json::Num(Num::U(*n as u64))
            } else {
                Json::Num(Num::I(*n as i64))
            }
        }
        KeyIndex::Number(n) => Json::Num(Num::F(*n)),
    }
}

/// Classifies one order and commits it (`fetchAndCommitOrder`). Per-order isolation: nothing here aborts
/// the rest of the pool. Logging is redacted: counts and structure, never a gamekey or a key value.
fn fetch_and_commit_order(
    ctx: &HumbleCtx,
    order: &JsValue,
    now_ms: i64,
    is_stale: &dyn Fn() -> bool,
) -> Result<OrderResult, Abort> {
    let transient = OrderResult {
        outcome: OrderOutcome::Transient,
        zero_keys: false,
    };
    let gamekey = order_gamekey(order);
    // CR-01: a disconnect bumped the generation: the credential was revoked and the stores wiped. Never
    // commit into a wiped store.
    if is_stale() {
        return Ok(transient);
    }

    // D-77: the locally-revealed and locally-redeemed predicates, the latter composite-keyed (gamekey and
    // machine name, never the machine name alone: WR-01 non-collision).
    let classified = classify_order(
        order,
        |machine_name| has_record(ctx, HumbleStore::Revealed, machine_name),
        now_ms,
        ctx.local_zone(),
        |gk, machine_name| {
            has_record(
                ctx,
                HumbleStore::LocalRedeemed,
                &composite(gk, machine_name),
            )
        },
    );

    // Humble no longer supplies steam_app_id: fill any title-resolved id from the cache BEFORE the ownership
    // overlay, so the exact tier stays stable and the commit-time churn window closes.
    let keys: Vec<HumbleKey> = classified
        .keys
        .iter()
        .cloned()
        .map(|key| with_cached_steam_app_id(ctx, key))
        .collect();

    let prior_entry = prior_entry(ctx, &gamekey);
    let prior_keys: BTreeMap<String, Obj> = prior_entry
        .as_ref()
        .map(entry_keys)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|key| {
            let name = key.get("machineName")?.as_str()?.to_string();
            Some((name, key))
        })
        .collect();

    // classifyOrder always resets ownedElsewhere to false and matchConfidence to 'none' (it has no Steam
    // knowledge by design). Committing that as-is would reset an already-owned key on every intermediate
    // push and let a mid-sync reveal read a transiently false overlay (the 14-08 churn and C2 window), so
    // the overlay is carried the same way recompute reads it: through the one shared gate.
    let gate = steam_gate(ctx);
    let overlaid: Vec<HumbleKey> = if gate.open {
        // Gate open: the pure dedup recompute on the freshly classified keys, for EVERY order, a brand-new
        // never-cached one included.
        dedup_recompute_ownership(&keys, &gate.games, &|machine_name| {
            has_record(ctx, HumbleStore::OwnershipOverride, machine_name)
        })
    } else {
        // Gate closed (Steam signed out, or signed in with an empty library): keep each prior cached key's
        // overlay, so a Steam hiccup mid-sync never zeroes a previously computed ownedElsewhere:true.
        keys.iter()
            .map(|key| {
                let (owned, confidence) = prior_keys
                    .get(&key.machine_name)
                    .map(stored_overlay)
                    .unwrap_or((None, None));
                HumbleKey {
                    owned_elsewhere: owned.unwrap_or(key.owned_elsewhere),
                    match_confidence: confidence.unwrap_or(key.match_confidence),
                    ..key.clone()
                }
            })
            .collect()
    };

    // D-74: the keyindex side channel rides each cached key as an internal-only field. A fresh classify
    // never regresses a revealed key's plaintext: the prior cached value is carried forward, and a key
    // revealed on Humble's own website brings the server's value (CR-01, D-66).
    let mut key_objs: Vec<Obj> = Vec::with_capacity(overlaid.len());
    for key in &overlaid {
        let composite = composite(&gamekey, &key.machine_name);
        let mut obj = fresh_key_obj(key);
        if let Some(index) = classified.key_index_by_composite.get(&composite) {
            obj.insert_js("keyindex", key_index_json(index));
        }
        let prior_value = prior_keys
            .get(&key.machine_name)
            .and_then(|prior| prior.get("revealedKeyValue"))
            .and_then(Json::as_str)
            .map(str::to_string);
        let value = prior_value.or_else(|| {
            classified
                .revealed_key_value_by_composite
                .get(&composite)
                .cloned()
        });
        if let Some(value) = value {
            obj.insert_js("revealedKeyValue", Json::Str(value));
        }
        key_objs.push(obj);
    }

    // 14-08 Fix 2: freezeEligible is recomputed over the merged keys, because that is where the carried
    // `revealedKeyValue` lives. The predicate itself stays the one single-sourced helper.
    let freeze_eligible = !key_objs.is_empty() && key_objs.iter().all(is_freezable_key);
    let zero_keys = key_objs.is_empty();

    let entry = Entry::default()
        .with("gamekey", Json::Str(classified.gamekey.clone()))
        .with("keys", keys_json(key_objs))
        .with("allTerminal", Json::Bool(classified.all_terminal))
        .with("freezeEligible", Json::Bool(freeze_eligible));
    // Committed immediately per order, never batched (D-34).
    put_library_entry(ctx, &gamekey, &entry, ctx.clock.now_ms())?;

    if zero_keys {
        // Live-UAT round 3: an order that parses but yields ZERO keys is self-diagnosing in the log, by
        // field NAMES and types only (C5/T-11-04). An anomalous shape warns; a legitimate one (an explicit
        // empty `all_tpks`, a download-only bundle) is info.
        let diagnosis = describe_zero_key_order(order);
        let line = format!(
            "Humble sync: order classified to zero keys: {}",
            diagnosis.detail
        );
        if diagnosis.anomalous {
            ctx.warn(&line);
        } else {
            ctx.info(&line);
        }
    } else if let Some(skipped) = describe_skipped_entitlements(order) {
        // Live-UAT round 5 (D-29): a MIXED order bypasses the diagnosis above, so the skipped entitlements
        // are logged here, by name only.
        ctx.info(&format!(
            "Humble sync: order had download entitlements excluded (D-29): {skipped}"
        ));
    }

    Ok(OrderResult {
        outcome: OrderOutcome::Ok,
        zero_keys,
    })
}

/// The cached entry of one order, if any.
fn prior_entry(ctx: &HumbleCtx, gamekey: &str) -> Option<Entry> {
    HumbleStore::Library
        .open(ctx)?
        .get(gamekey)
        .as_ref()
        .and_then(Entry::from_json)
}

/// What the digest reads of every cached key (`getKeys()`), the display-safe fields only.
fn alert_keys(ctx: &HumbleCtx) -> Vec<AlertKey> {
    let text = |key: &Obj, field: &str| {
        key.get(field)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    };
    cached_orders(ctx)
        .iter()
        .flat_map(|(_, entry)| entry_keys(entry))
        .map(|key| AlertKey {
            gamekey: text(&key, "gamekey"),
            machine_name: text(&key, "machineName"),
            title: text(&key, "title"),
            expiration: key
                .get("expiration")
                .and_then(Json::as_str)
                .map(str::to_string),
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------
// The Steam app-id pass (quick 261114-ca6)
// ------------------------------------------------------------------------------------------------

/// Starts the single-flight pass that resolves Steam app ids for the Steam keys that lack one. Skipped when
/// the Steam gate is closed (nothing could use the result), when no key needs one, and when a pass is
/// already running. Reads only the cached Steam library; never signs in, refreshes or goes offline.
fn start_app_id_pass(ctx: &HumbleCtx, generation: u64) -> Option<AppIdPass> {
    if !steam_gate(ctx).open {
        return None;
    }
    let titles: Vec<String> = cached_orders(ctx)
        .iter()
        .flat_map(|(_, entry)| entry_keys(entry))
        .filter_map(|key| typed_key(&key))
        .filter(needs_steam_app_id)
        .map(|key| key.title)
        .collect();
    if titles.is_empty() {
        return None;
    }
    let slot = ctx.sync_fence.begin_pass()?;
    Some(AppIdPass {
        titles,
        generation,
        _slot: slot,
        // Held from now, not from when the pass is polled, so an exit never misses a pass that is queued.
        _registrant: ctx.shutdown.register("humble-appid-pass"),
    })
}

/// Runs the pass a sync started: resolves the titles (bounded by the resolver's own cap, timeout and gap,
/// and stopped by a stale fence or by shutdown), then fills the app ids into the cached keys and
/// recomputes ownership when any key changed.
pub async fn run_app_id_pass(ctx: &HumbleCtx, pass: AppIdPass) {
    let generation = pass.generation;
    let is_stale = || ctx.sync_fence.current() != generation;
    let outcome = resolve_pass(ctx, &pass.titles, &is_stale).await;
    if outcome.stopped_by_shutdown || is_stale() {
        return;
    }
    match patch_cached_app_ids(ctx) {
        Ok(true) => {
            if recompute_ownership(ctx).is_err() {
                ctx.error("Humble: Steam app id resolve pass failed: store write failed");
            }
        }
        Ok(false) => {}
        Err(_) => ctx.error("Humble: Steam app id resolve pass failed: store write failed"),
    }
}

/// Fills a title-resolved app id into every cached Steam key that lacks one. `true` when any key changed.
///
/// The id and the resolved flag are appended to a stored key (the key is read from the file, where a
/// property that was `undefined` is absent), which is where the TypeScript's spread put them too.
fn patch_cached_app_ids(ctx: &HumbleCtx) -> Result<bool, WriteError> {
    let mut changed = false;
    for (gamekey, entry) in cached_orders(ctx) {
        let mut keys = entry_keys(&entry);
        let mut entry_changed = false;
        for key in &mut keys {
            let Some(typed) = typed_key(key) else {
                continue;
            };
            if !needs_steam_app_id(&typed) {
                continue;
            }
            if let Some(id) = lookup_cached(ctx, &typed.title) {
                key.insert_js("steamAppId", Json::Str(id));
                key.insert_js("steamAppIdResolved", Json::Bool(true));
                entry_changed = true;
            }
        }
        if entry_changed {
            put_library_entry(
                ctx,
                &gamekey,
                &entry.with("keys", keys_json(keys)),
                ctx.clock.now_ms(),
            )?;
            changed = true;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(outcome: OrderOutcome) -> OrderResult {
        OrderResult {
            outcome,
            zero_keys: false,
        }
    }

    #[test]
    fn the_pool_visits_every_item_in_order_when_nothing_is_denied() {
        let mut seen = Vec::new();
        let done = run_bounded(&[1, 2, 3, 4], HUMBLE_SYNC_CONCURRENCY, |n| {
            seen.push(*n);
            Ok(result(OrderOutcome::Ok))
        })
        .ok()
        .expect("no abort");
        assert_eq!(seen, [1, 2, 3, 4]);
        assert_eq!(done.len(), 4);
    }

    #[test]
    fn the_pool_stops_dispatching_at_a_denial_or_an_expiry() {
        for stop in [OrderOutcome::AccessDenied, OrderOutcome::SessionExpired] {
            let mut seen = Vec::new();
            let done = run_bounded(&[1, 2, 3, 4], HUMBLE_SYNC_CONCURRENCY, |n| {
                seen.push(*n);
                Ok(result(if *n == 2 { stop } else { OrderOutcome::Ok }))
            })
            .ok()
            .expect("no abort");
            assert_eq!(seen, [1, 2], "nothing after the stop is dispatched");
            assert_eq!(done.len(), 2);
        }
    }

    #[test]
    fn a_transient_order_does_not_stop_the_pool() {
        let done = run_bounded(&[1, 2, 3], HUMBLE_SYNC_CONCURRENCY, |n| {
            Ok(result(if *n == 1 {
                OrderOutcome::Transient
            } else {
                OrderOutcome::Ok
            }))
        })
        .ok()
        .expect("no abort");
        assert_eq!(done.len(), 3);
    }

    #[test]
    fn an_abort_from_a_worker_ends_the_pool_with_that_abort() {
        let mut seen = 0;
        let got = run_bounded(&[1, 2, 3], HUMBLE_SYNC_CONCURRENCY, |_| {
            seen += 1;
            Err(Abort::Shutdown)
        });
        assert!(matches!(got, Err(Abort::Shutdown)));
        assert_eq!(seen, 1);
    }

    #[test]
    fn a_key_index_is_stored_as_the_text_or_the_number_it_was() {
        assert_eq!(
            key_index_json(&KeyIndex::Text("steam".to_string())),
            Json::Str("steam".to_string())
        );
        assert_eq!(key_index_json(&KeyIndex::Number(3.0)), Json::Num(Num::U(3)));
        assert_eq!(
            key_index_json(&KeyIndex::Number(-2.0)),
            Json::Num(Num::I(-2))
        );
        assert_eq!(
            key_index_json(&KeyIndex::Number(1.5)),
            Json::Num(Num::F(1.5))
        );
    }

    #[test]
    fn a_status_is_the_word_the_renderer_reads() {
        assert_eq!(SyncStatus::Ok.word(), "ok");
        assert_eq!(SyncStatus::Partial.word(), "partial");
        assert_eq!(SyncStatus::Failed.word(), "failed");
    }
}
