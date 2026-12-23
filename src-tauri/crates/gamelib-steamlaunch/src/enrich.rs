//! Metadata and platform capture (the known-fix `mac_arch` seed included), which the route verdict reads
//! (90.2-09, STM-02, D-05).
//!
//! Ported line for line from the TypeScript it replaces:
//!
//! | TypeScript | Rust |
//! | --- | --- |
//! | `gameMetadata.ts` `fetchMetadataIfNeeded` / `enrichViaRust` / `enrichOnce` | [`Enricher::fetch_metadata_if_needed`] |
//! | `gameEligibility.ts` `ensurePlatformsCaptured` | [`Enricher::ensure_platforms_captured`] |
//! | `macArchKnownFix.ts` `seedMacArchFromKnownFix` / `knownFixSaysMac32` | [`Enricher::seed_mac_arch_from_known_fix`] |
//! | `metadataCapture.ts` `depotSignalCaptured` | [`depot_signal_captured`] |
//! | `state.ts` `pendingFetches`, the 5-slot cap, `METADATA_FETCH_TIMEOUT_MS` | [`Enricher`]'s per-boot state |
//! | `platformCapture.ts` `withPlatformCaptureLock` | [`Enricher::lock_capture`] |
//!
//! State. An [`Enricher`] is one boot's capture state: the appIds in flight (one fetch per appId, a second
//! caller joins it), the five fetch slots and the platform-capture lock, both first come first served as
//! the TS promise chains were. It is plain data the shell builds once and hands to every op with the
//! [`LaunchCtx`]; nothing here is a crate-level static and nothing starts at crate load.
//!
//! Writes (D-17). The `steam_metadata` entry is written through [`MetadataWrite`], a compare-and-set on the
//! store the owner reads (the Refresh's `set_if_unchanged` precedent): a merge built from an entry a
//! concurrent writer changed is stale and is merged again from the fetched store details onto the entries
//! there now, up to [`MERGE_ATTEMPTS`] times (quick 261205-vgs; the TS ran the whole fetch again). The
//! library entry is written only through the owner's `steamlib_apply_enrichment` field-group op, never
//! directly.
//!
//! The recorded behaviour is kept, quirks included (90.2-04's D-18 list, 14 to 19): an appId outside u32
//! is fetched, a sequential fetch calls the store again, and the capture wait is checked on a 100 ms tick against a 15 s bound read from
//! [`Clock`](crate::ports::Clock), so a fetch landing at 14 999 or 15 000 ms is captured and one at
//! 15 001 ms is not. Quirk 17 is fixed (quick 261205-vgs): a stale merge no longer fetches again. Quirk 16
//! is fixed (todo 20, 90.5-08): a metadata write whose apply does not land (a malformed reply or an `Err`)
//! is rolled back by compare-and-set ([`MetadataWrite::roll_back`]: removed when there was no entry, the
//! prior entry restored otherwise, nothing changed when another writer got there first).
//!
//! Secret hygiene (T-28-04): a failure is logged as its reason code and the appId, never a reply body.

use std::collections::{BTreeSet, VecDeque};
use std::sync::{mpsc, Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_info::cache_view::js_date_string;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::reader::read_known_fixes;
use gamelib_knownfix::types::Runner;
use gamelib_steamcm::refresh::meta_entry::SteamMetadataEntry;
use gamelib_steamcm::refresh::store_enrich_result;
use gamelib_steamcm::refresh::store_http::StoreDetails;
use gamelib_store::host::{CasOutcome, Origin, Store};
use gamelib_store::json::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ports::LaunchCtx;

/// `METADATA_FETCH_TIMEOUT_MS`: the bound on one store call and on the capture wait.
pub const METADATA_FETCH_TIMEOUT: Duration = Duration::from_millis(15_000);

/// `MAX_CONCURRENT_METADATA_FETCHES`: store calls in flight at once; the rest queue for a slot.
pub const MAX_CONCURRENT_METADATA_FETCHES: usize = 5;

/// The capture wait's poll tick (the TS `setTimeout(resolve, 100)`).
pub const CAPTURE_POLL_TICK: Duration = Duration::from_millis(100);

/// How many times one fetched enrichment is merged and compare-and-set written before it gives up. The
/// first attempt writes the store reply's own merge; each later attempt re-merges the fetched store
/// details onto the entries read again under the capture lock (quick 261205-vgs; the TS-era loop ran the
/// whole fetch again, twice; quirk 17). It counts merges, not fetches: one enrichment is one store call.
const MERGE_ATTEMPTS: usize = 4;

/// The frontend channel the background-sync indicator listens on.
const SYNCING_CHANNEL: &str = "steamMetadataSyncing";

/// How long a queued waiter sleeps between checks of its turn.
const WAIT_SLICE: Duration = Duration::from_millis(20);

/// The [`Registrant`](gamelib_core::shutdown::Registrant) a fetch or a capture wait holds while in flight.
const REGISTRANT: &str = "steamlaunch-enrich";

/// What a store call answers when exit began while it was out.
const SHUTDOWN: &str = "shutdown";

/// The `Err` [`StoreMetadataWrite`] answers for a store that refused the write.
const STORE_WRITE: &str = "steamlaunch:store-write";

/// The `Err` [`StoreMetadataWrite`] answers for a key that is not a numeric appId.
const BAD_APP_ID: &str = "steamlaunch:bad-app-id";

// ---------------------------------------------------------------------------------------------
// The two seams this module adds (a narrow trait in the module's own file, per ports.rs)
// ---------------------------------------------------------------------------------------------

/// The `steam_metadata` entry write: a compare-and-set, so a merge built from a stale read is refused.
pub trait MetadataWrite: Send + Sync + 'static {
    /// Writes `entry` as the whole `steam_metadata[app_id]` only when that entry still equals `expected`
    /// (`None`: there was none and there still is none), and stamps it with `now_ms`. `Ok(true)` when it
    /// was written, `Ok(false)` when a concurrent writer changed it (nothing is written), `Err` when the
    /// store refused.
    fn set_if_unchanged(
        &self,
        app_id: &str,
        expected: Option<&Value>,
        entry: Value,
        now_ms: u64,
    ) -> Result<bool, String>;

    /// Undoes this caller's write of `written` as the whole `steam_metadata[app_id]`, only when the entry
    /// still equals `written` (a compare-and-set, so an entry another writer changed since is never
    /// overwritten). `prior` is what was there before the write: `None` removes the entry, `Some` restores
    /// it. `Ok(true)` when it changed the store, `Ok(false)` when it left the entry alone (changed since,
    /// or gone), `Err` when the store refused.
    ///
    /// Defaulted to `Ok(false)` (no rollback) so a test world that only records writes compiles
    /// unchanged; [`StoreMetadataWrite`] overrides it.
    fn roll_back(
        &self,
        app_id: &str,
        written: &Value,
        prior: Option<&Value>,
    ) -> Result<bool, String> {
        let _ = (app_id, written, prior);
        Ok(false)
    }
}

/// The curated tier-1 known fix's `macArch` for a Steam app (`readKnownFixes(deps, appId, 'steam')?.macArch`).
pub trait KnownFixMacArch: Send + Sync + 'static {
    /// The value of `macArch`, `None` when no layer carries one. `Err` when the catalogue cannot be read.
    fn mac_arch(&self, app_id: &str) -> Result<Option<Value>, String>;
}

/// [`MetadataWrite`] over the `store_cache/steam_metadata` store the shell opened: the store host's
/// atomic compare-and-set (`set_if_unchanged`, or `set_if_still_absent` for an entry that was absent),
/// then the entry's `__timestamp.<appId>` as `CacheStore.set` writes it.
pub struct StoreMetadataWrite {
    store: Arc<Store>,
}

impl StoreMetadataWrite {
    pub fn new(store: Arc<Store>) -> StoreMetadataWrite {
        StoreMetadataWrite { store }
    }
}

impl MetadataWrite for StoreMetadataWrite {
    fn set_if_unchanged(
        &self,
        app_id: &str,
        expected: Option<&Value>,
        entry: Value,
        now_ms: u64,
    ) -> Result<bool, String> {
        if !numeric_app_id(app_id) {
            return Err(BAD_APP_ID.to_string());
        }
        let outcome = match expected {
            Some(was) => self.store.set_if_unchanged(
                app_id,
                &Json::from(was.clone()),
                Json::from(entry),
                Origin::Rust,
            ),
            None => self
                .store
                .set_if_still_absent(app_id, Json::from(entry), Origin::Rust),
        }
        .map_err(|_| STORE_WRITE.to_string())?;
        match outcome {
            CasOutcome::Applied(_) => {
                let stamp = Json::Str(js_date_string(now_ms as i64));
                self.store
                    .set(&format!("__timestamp.{app_id}"), stamp)
                    .map_err(|_| STORE_WRITE.to_string())?;
                Ok(true)
            }
            // Changed since it was read, or gone: the TS compare was unequal either way.
            CasOutcome::Stale | CasOutcome::Absent => Ok(false),
        }
    }

    /// A removal also removes the `__timestamp.<appId>` stamp the write added; a restore of a `prior` entry
    /// leaves the stamp the write set (the store has no record of the prior stamp), so it reads as the
    /// time of this enrich.
    fn roll_back(
        &self,
        app_id: &str,
        written: &Value,
        prior: Option<&Value>,
    ) -> Result<bool, String> {
        if !numeric_app_id(app_id) {
            return Err(BAD_APP_ID.to_string());
        }
        let written = Json::from(written.clone());
        match prior {
            Some(prior) => {
                let outcome = self
                    .store
                    .set_if_unchanged(app_id, &written, Json::from(prior.clone()), Origin::Rust)
                    .map_err(|_| STORE_WRITE.to_string())?;
                Ok(matches!(outcome, CasOutcome::Applied(_)))
            }
            None => {
                let outcome = self
                    .store
                    .remove_if_unchanged(app_id, &written, Origin::Rust)
                    .map_err(|_| STORE_WRITE.to_string())?;
                if !matches!(outcome, CasOutcome::Applied(_)) {
                    return Ok(false);
                }
                // Best-effort (90.5 IN-05): the store has no atomic multi-key delete, so a writer that
                // stored a fresh entry and stamp since the delete above loses its stamp. Freshness is
                // judged from the entry's content (`entry_is_fresh`), so the loss is cosmetic.
                self.store
                    .remove(&format!("__timestamp.{app_id}"))
                    .map_err(|_| STORE_WRITE.to_string())?;
                Ok(true)
            }
        }
    }
}

/// [`KnownFixMacArch`] over the known-fix reader (local > bundled > remote, allow-listed).
pub struct KnownFixReader {
    ctx: KnownFixCtx,
}

impl KnownFixReader {
    pub fn new(ctx: KnownFixCtx) -> KnownFixReader {
        KnownFixReader { ctx }
    }
}

impl KnownFixMacArch for KnownFixReader {
    fn mac_arch(&self, app_id: &str) -> Result<Option<Value>, String> {
        Ok(read_known_fixes(&self.ctx, app_id, Runner::Steam).and_then(|fix| fix.mac_arch))
    }
}

// ---------------------------------------------------------------------------------------------
// What the ops answer
// ---------------------------------------------------------------------------------------------

/// What [`Enricher::fetch_metadata_if_needed`] did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fetch {
    /// A fetch for the appId was already in flight: this call joined it and made no store call.
    Joined,
    /// The appId is not numeric (T-06-01): nothing was fetched.
    Refused,
    /// The entry was already complete (delisted, or cover art and the depot signal both captured): no
    /// store call and no syncing frame. Only the gated path ([`Enricher::fetch_metadata_if_needed`])
    /// answers this; the macOS capture path always fetches.
    Fresh,
    /// This call ran the fetch to its end (written, stale past the merge bound, no data or a failure, each
    /// logged).
    Settled,
}

/// What [`Enricher::ensure_platforms_captured`] found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Capture {
    /// Not macOS: nothing to capture (native `steam://` delegation is unaffected).
    NotMac,
    /// The entry already had `platformsCaptured: true`: no fetch.
    AlreadyCaptured,
    /// The platforms are captured now.
    Captured,
    /// Still not captured: no library entry to fetch for, the fetch failed, or the wait hit its bound.
    Uncaptured,
}

// ---------------------------------------------------------------------------------------------
// The per-boot state
// ---------------------------------------------------------------------------------------------

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A first-come-first-served gate with `cap` places: the 5-slot fetch cap (`acquireMetadataSlot`, whose
/// waiters queue in order) and, with one place, the platform-capture lock (the promise chain, which runs
/// sections in the order they were queued).
struct Gate {
    cap: usize,
    state: Mutex<GateState>,
    turn: Condvar,
}

#[derive(Default)]
struct GateState {
    active: usize,
    queue: VecDeque<u64>,
    next_ticket: u64,
}

impl Gate {
    fn new(cap: usize) -> Gate {
        Gate {
            cap,
            state: Mutex::new(GateState::default()),
            turn: Condvar::new(),
        }
    }

    /// Takes a place, waiting behind every earlier caller. `false` when `cancelled` turned true first:
    /// the caller leaves the queue and holds nothing.
    fn acquire(&self, cancelled: &dyn Fn() -> bool) -> bool {
        let mut st = locked(&self.state);
        if st.queue.is_empty() && st.active < self.cap {
            st.active += 1;
            return true;
        }
        let me = st.next_ticket;
        st.next_ticket += 1;
        st.queue.push_back(me);
        loop {
            if st.queue.front() == Some(&me) && st.active < self.cap {
                st.queue.pop_front();
                st.active += 1;
                drop(st);
                self.turn.notify_all();
                return true;
            }
            if cancelled() {
                st.queue.retain(|ticket| *ticket != me);
                drop(st);
                self.turn.notify_all();
                return false;
            }
            st = self
                .turn
                .wait_timeout(st, WAIT_SLICE)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn release(&self) {
        let mut st = locked(&self.state);
        st.active = st.active.saturating_sub(1);
        drop(st);
        self.turn.notify_all();
    }

    /// Callers queued that cannot take a place now.
    fn blocked(&self) -> usize {
        let st = locked(&self.state);
        let free = self.cap.saturating_sub(st.active);
        st.queue.len().saturating_sub(free)
    }
}

/// A held place in a [`Gate`], given back on drop.
struct Place<'a>(&'a Gate);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.0.release();
    }
}

/// The platform-capture lock, held: every other capture section waits until it is dropped.
pub struct CaptureGuard<'a> {
    _place: Place<'a>,
}

/// One boot's metadata and platform capture state (`state.ts` `pendingFetches` and the slot counter,
/// `platformCapture.ts`'s chain). Build one per boot; two never share a slot or a lock.
pub struct Enricher {
    metadata: Arc<dyn MetadataWrite>,
    known_fix: Arc<dyn KnownFixMacArch>,
    /// The appIds with a fetch in flight (`pendingFetches`).
    pending: Mutex<BTreeSet<String>>,
    slots: Gate,
    capture: Gate,
}

/// One store call's merge, ready to write: the metadata entry read before the fetch (the first
/// compare-and-set's `expected`), the store reply's merged entry and game, and its raw `details`.
struct Fetched {
    snapshot: Option<Value>,
    entry: Map<String, Value>,
    game: Map<String, Value>,
    details: Option<Value>,
}

/// A re-merge's metadata entry and game.
type Remerged = (Map<String, Value>, Map<String, Value>);

/// The `steamcm_store_enrich` reply (`{ ok, kind }` or `{ ok, result: { kind, entry, game, details } }`),
/// parsed typed: a reply that does not parse proceeds uncaptured, as a failed one does (T-90.2-19).
#[derive(Deserialize)]
struct StoreReply {
    ok: bool,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    result: Option<StoreResult>,
}

#[derive(Deserialize)]
struct StoreResult {
    kind: String,
    #[serde(default)]
    entry: Option<Map<String, Value>>,
    #[serde(default)]
    game: Option<Map<String, Value>>,
    /// The fetched store details (the `steamcm_store_appdetails` shape), kept raw and read into
    /// `StoreDetails` only on a re-merge, so details that do not parse cannot fail the first merge.
    #[serde(default)]
    details: Option<Value>,
}

/// `NUMERIC_APP_ID` (`/^\d+$/`): any run of ASCII digits. The fetch gate no longer uses it (an appId past u32
/// is refused, quick 261206, `route::u32_app_id`); only the store write guard does.
fn numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// `isAppleSiliconMac`: macOS on arm64.
fn apple_silicon(ctx: &LaunchCtx) -> bool {
    ctx.platform == "darwin" && ctx.arch == "arm64"
}

/// The raw `platformsCaptured === true` read (the 260816-hdg pin: this gate stays raw).
fn platforms_captured(ctx: &LaunchCtx, app_id: &str) -> bool {
    ctx.owner
        .metadata(app_id)
        .is_some_and(|entry| entry.get("platformsCaptured") == Some(&Value::Bool(true)))
}

/// `depotSignalCaptured`: the platforms fetch is flagged complete AND `is_windows_native` is present, so
/// a pre-D-17 residue entry (`platformsCaptured: true`, no `is_windows_native`) reads as not captured.
pub fn depot_signal_captured(entry: Option<&Value>) -> bool {
    entry.is_some_and(|entry| {
        entry.get("platformsCaptured") == Some(&Value::Bool(true))
            && entry.get("is_windows_native").is_some()
    })
}

/// Whether the entry is already complete, so a fetch would only repeat a store call: it is delisted (the
/// terminal branch), or it has cover art AND the depot signal is captured. This is the TypeScript need
/// test in `memberReads.ts` (`artNeverFetched`, `platformsNeverCaptured`) inverted.
///
/// Delisted is terminal for the refresh stage (`needs_enrichment` in gamelib-steamcm), the TS gate
/// (`memberReads.ts`) and the `steamlaunch_enrich` op ([`Freshness::Gated`]). The macOS capture path
/// (`ensure_platforms_captured`, [`Freshness::Exempt`]) is the one exemption: a delisted entry never gets
/// `platformsCaptured`, and that fetch is the only thing that can write `is_delisted: false` once a game
/// is relisted (UAT 90.4 test 1, WR-01).
fn entry_is_fresh(current: &Value, metadata: Option<&Value>) -> bool {
    if current.get("is_delisted") == Some(&Value::Bool(true)) {
        return true;
    }
    let has_art = current
        .get("art_cover")
        .and_then(Value::as_str)
        .is_some_and(|art| !art.is_empty());
    has_art && depot_signal_captured(metadata)
}

/// Whether a fetch asks [`entry_is_fresh`] first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Freshness {
    /// The `steamlaunch_enrich` op path: an entry [`entry_is_fresh`] calls complete (delisted included)
    /// answers [`Fetch::Fresh`].
    Gated,
    /// The macOS capture path only, which always fetches.
    Exempt,
}

impl Enricher {
    /// One boot's state over the two write and read seams. Starts nothing.
    pub fn new(metadata: Arc<dyn MetadataWrite>, known_fix: Arc<dyn KnownFixMacArch>) -> Enricher {
        Enricher {
            metadata,
            known_fix,
            pending: Mutex::new(BTreeSet::new()),
            slots: Gate::new(MAX_CONCURRENT_METADATA_FETCHES),
            capture: Gate::new(1),
        }
    }

    /// The appIds with a fetch in flight, sorted.
    pub fn pending_fetches(&self) -> Vec<String> {
        locked(&self.pending).iter().cloned().collect()
    }

    /// Fetches queued for a slot that cannot take one now (diagnostics).
    pub fn slot_waiters(&self) -> usize {
        self.slots.blocked()
    }

    /// Capture sections queued behind the held platform-capture lock (diagnostics).
    pub fn capture_waiters(&self) -> usize {
        self.capture.blocked()
    }

    /// Takes the platform-capture lock (`withPlatformCaptureLock`), after every section queued before it.
    /// Every `steam_metadata` merge this crate makes runs under it. `None` when exit began while waiting.
    pub fn lock_capture(&self, ctx: &LaunchCtx) -> Option<CaptureGuard<'_>> {
        self.capture
            .acquire(&|| ctx.shutting_down())
            .then(|| CaptureGuard {
                _place: Place(&self.capture),
            })
    }

    /// `knownFixSaysMac32`: true only on Apple silicon, when the entry is not Mach-O verified, and the
    /// known fix says `macArch` "32". A catalogue that cannot be read answers false, logged.
    fn known_fix_says_mac32(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
        existing: Option<&Value>,
    ) -> bool {
        if !apple_silicon(ctx) {
            return false;
        }
        if existing.and_then(|e| e.get("mac_arch_verified")) == Some(&Value::Bool(true)) {
            return false;
        }
        match self.known_fix.mac_arch(app_id) {
            Ok(arch) => arch == Some(json!("32")),
            Err(reason) => {
                log::warn!(
                    "Steam: could not read known fixes for appId {app_id} while checking macArch: {reason}"
                );
                false
            }
        }
    }

    /// `seedMacArchFromKnownFix`: sends the owner's `seedKnownFix` (a hint seeds `mac_arch: '32'` from the
    /// known fix, no hint retracts an unverified seed). A verified Mach-O verdict that disagrees with a
    /// curated '32' is only logged and sends nothing. Never fails: an owner error is logged.
    pub fn seed_mac_arch_from_known_fix(&self, ctx: &LaunchCtx, app_id: &str) {
        let existing = ctx.owner.metadata(app_id);
        let hint = self.known_fix_says_mac32(ctx, app_id, existing.as_ref());
        if !hint && apple_silicon(ctx) {
            if let Some(entry) = existing.as_ref() {
                let verified = entry.get("mac_arch_verified") == Some(&Value::Bool(true));
                let not_32 = entry.get("mac_arch") != Some(&json!("32"));
                if verified
                    && not_32
                    && self.known_fix.mac_arch(app_id).ok().flatten() == Some(json!("32"))
                {
                    log::warn!(
                        "Steam: curated known fix for appId {app_id} says macArch \"32\" but the verified Mach-O verdict disagrees; the entry should be corrected"
                    );
                    return;
                }
            }
        }
        let args = json!({ "appId": app_id, "op": "seedKnownFix", "saysMac32": hint });
        if let Err(reason) = ctx.owner.mac_arch(args) {
            log::warn!("Steam: seedMacArchFromKnownFix failed for appId {app_id}: {reason}");
        }
    }

    /// `fetchMetadataIfNeeded`: the gated path the `steamlaunch_enrich` op calls (`Freshness::Gated`),
    /// and the only one that answers [`Fetch::Fresh`]: an entry `entry_is_fresh` calls complete
    /// (delisted included) gets no store call and no syncing frame. Otherwise it is the private
    /// `fetch_metadata`; see there for the single flight, the slots and the D-19 registrant.
    pub fn fetch_metadata_if_needed(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
        current: &Value,
    ) -> Fetch {
        self.fetch_metadata(ctx, app_id, current, Freshness::Gated)
    }

    /// One store-enrich fetch and merge for `app_id`, with `current` (the library entry) as the game to
    /// merge onto. A second caller while one is in flight joins it and returns. The first fetch flips the
    /// sync indicator on and the last one to drain flips it off. Under [`Freshness::Gated`] an entry that
    /// is already complete ([`entry_is_fresh`]) answers [`Fetch::Fresh`] before any of that. Waits for one
    /// of the five slots; every failure is logged and proceeds uncaptured.
    ///
    /// D-19: the fetch holds a `steamlaunch-enrich` registrant from the moment it is pending until it
    /// drains, and every wait in it (the slot, the store call, the capture lock) races the shutdown
    /// token, so exit is never held past its budget by a hung store.
    fn fetch_metadata(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
        current: &Value,
        freshness: Freshness,
    ) -> Fetch {
        // An in-memory read for the freshness gate alone, kept out of the `pending` lock.
        let metadata = (freshness == Freshness::Gated)
            .then(|| ctx.owner.metadata(app_id))
            .flatten();
        {
            let mut pending = locked(&self.pending);
            if pending.contains(app_id) {
                return Fetch::Joined;
            }
            if !crate::route::u32_app_id(app_id) {
                log::warn!(
                    "SteamGame: fetchMetadataIfNeeded rejected a non-numeric or past-u32 appId (T-06-01)"
                );
                return Fetch::Refused;
            }
            if freshness == Freshness::Gated && entry_is_fresh(current, metadata.as_ref()) {
                log::debug!(
                    "SteamGame: fetchMetadataIfNeeded found appId {app_id} already complete"
                );
                return Fetch::Fresh;
            }
            if pending.is_empty() {
                ctx.frontend
                    .emit(SYNCING_CHANNEL, json!({ "syncing": true }));
            }
            pending.insert(app_id.to_string());
        }
        let _registrant = ctx.register(REGISTRANT);

        if self.slots.acquire(&|| ctx.shutting_down()) {
            let _slot = Place(&self.slots);
            self.enrich_via_rust(ctx, app_id, current);
        }

        let mut pending = locked(&self.pending);
        pending.remove(app_id);
        if pending.is_empty() {
            ctx.frontend
                .emit(SYNCING_CHANNEL, json!({ "syncing": false }));
        }
        Fetch::Settled
    }

    /// `enrichViaRust`: one store call, then its merge written. A merge that goes stale is merged again
    /// from the fetched details onto the entries there now, without fetching again (quick 261205-vgs).
    fn enrich_via_rust(&self, ctx: &LaunchCtx, app_id: &str, current: &Value) {
        if let Some(fetched) = self.fetch_once(ctx, app_id, current) {
            self.merge_and_write(ctx, app_id, current, fetched);
        }
    }

    /// The store call, bounded by [`METADATA_FETCH_TIMEOUT`] (the port's own bound) and raced against the
    /// shutdown token: it runs on a thread of its own, and when exit begins first this answers `shutdown`
    /// and leaves that thread to finish on its own, its answer dropped. The thread holds no registrant.
    fn store_call(&self, ctx: &LaunchCtx, args: Value) -> Result<Value, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        let port = ctx.enrich.clone();
        std::thread::Builder::new()
            .name("steamlaunch-store-enrich".into())
            .spawn(move || {
                let _ = tx.send(port.enrich(args, METADATA_FETCH_TIMEOUT));
            })
            .map_err(|_| "steamlaunch:spawn-failed".to_string())?;
        loop {
            match rx.recv_timeout(WAIT_SLICE) {
                Ok(reply) => return reply,
                Err(mpsc::RecvTimeoutError::Timeout) if ctx.shutting_down() => {
                    return Err(SHUTDOWN.to_string());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("steamcm_store_enrich:panic".to_string());
                }
            }
        }
    }

    /// The fetch half of `enrichOnce`: reads the entry, asks the store op to fetch and merge, and settles
    /// every failure (logged) as `None`, as does a reply with no data.
    fn fetch_once(&self, ctx: &LaunchCtx, app_id: &str, current: &Value) -> Option<Fetched> {
        let snapshot = ctx.owner.metadata(app_id);
        let known_fix_mac32 = self.known_fix_says_mac32(ctx, app_id, snapshot.as_ref());
        let args = json!({
            "appId": app_id,
            "cached": snapshot.clone().unwrap_or(Value::Null),
            "current": current,
            "knownFixMac32": known_fix_mac32,
        });
        let reply = match self.store_call(ctx, args) {
            Ok(reply) => reply,
            Err(reason) => {
                log::warn!("Steam metadata fetch failed for appId {app_id}: {reason}");
                return None;
            }
        };
        let reply: StoreReply = match serde_json::from_value(reply) {
            Ok(reply) => reply,
            Err(_) => {
                log::warn!("Steam metadata fetch failed for appId {app_id}: malformed reply");
                return None;
            }
        };
        if !reply.ok {
            let kind = reply.kind.as_deref().unwrap_or("error");
            log::warn!("Steam metadata fetch failed for appId {app_id}: {kind}");
            return None;
        }
        let Some(StoreResult {
            kind,
            entry: Some(entry),
            game: Some(game),
            details,
        }) = reply.result
        else {
            return None;
        };
        if kind == "noData" {
            return None;
        }
        Some(Fetched {
            snapshot,
            entry,
            game,
            details,
        })
    }

    /// The write half: under the platform-capture lock (taken once), compare-and-set the merge against the
    /// entry it was built from. A stale write re-reads the metadata and library entries, re-merges the
    /// fetched details onto them and tries again, up to [`MERGE_ATTEMPTS`] merges; the written merge's
    /// game goes to the owner, and when that apply does not land the written entry is rolled back by
    /// compare-and-set (todo 20). CPU-only: no store call, wait, thread or timer, on the fetching thread under
    /// the registrant `Self::fetch_metadata` holds.
    fn merge_and_write(&self, ctx: &LaunchCtx, app_id: &str, current: &Value, fetched: Fetched) {
        let Fetched {
            snapshot,
            mut entry,
            mut game,
            details,
        } = fetched;
        let Some(_lock) = self.lock_capture(ctx) else {
            return;
        };
        // The raw entry read, never a re-serialised one: the store compares exact JSON.
        let mut expected = snapshot;
        for attempt in 1..=MERGE_ATTEMPTS {
            // Kept for the rollback: the write moves the entry.
            let written = Value::Object(entry.clone());
            match self.metadata.set_if_unchanged(
                app_id,
                expected.as_ref(),
                Value::Object(entry),
                ctx.clock.now_ms(),
            ) {
                Ok(true) => {
                    if !self.apply_enrichment(ctx, app_id, game) {
                        self.roll_back(app_id, &written, expected.as_ref());
                    }
                    return;
                }
                Ok(false) if attempt == MERGE_ATTEMPTS => break,
                Ok(false) => {
                    let fresh = ctx.owner.metadata(app_id);
                    let game_now = ctx.owner.entry(app_id).unwrap_or_else(|| current.clone());
                    match self.remerge(ctx, app_id, fresh.as_ref(), &game_now, details.as_ref()) {
                        Ok((e, g)) => {
                            entry = e;
                            game = g;
                            expected = fresh;
                        }
                        Err(code) => {
                            log::warn!("Steam metadata merge failed for appId {app_id}: {code}");
                            return;
                        }
                    }
                }
                Err(reason) => {
                    log::warn!("Steam metadata write failed for appId {app_id}: {reason}");
                    return;
                }
            }
        }
        log::warn!(
            "Steam metadata for appId {app_id} kept changing during the fetch; left for the next enrichment"
        );
    }

    /// The owner merges the owner_meta keys into the entry it holds now and pushes it (D-10, D-17).
    /// `true` only when the reply carries a u64 `rev`; a malformed reply or an `Err` is logged and answers
    /// `false`, and the caller rolls the metadata write back.
    fn apply_enrichment(&self, ctx: &LaunchCtx, app_id: &str, game: Map<String, Value>) -> bool {
        match ctx
            .owner
            .apply_enrichment(json!({ "appId": app_id, "game": Value::Object(game) }))
        {
            Ok(reply) if reply.get("rev").is_some_and(Value::is_u64) => true,
            Ok(_) => {
                log::warn!(
                    "Steam metadata for appId {app_id}: the owner's apply-enrichment reply is malformed"
                );
                false
            }
            Err(reason) => {
                log::warn!("Steam metadata apply failed for appId {app_id}: {reason}");
                false
            }
        }
    }

    /// Undoes the metadata write whose apply did not land (todo 20, 90.5-08), so the metadata and library
    /// entries agree. A compare-and-set: an entry another writer changed since is left. Logs the app id and
    /// outcome only (T-28-04).
    fn roll_back(&self, app_id: &str, written: &Value, prior: Option<&Value>) {
        match self.metadata.roll_back(app_id, written, prior) {
            Ok(true) => {
                log::warn!("Steam metadata for appId {app_id}: rolled back after the apply did not land");
            }
            Ok(false) => log::warn!(
                "Steam metadata for appId {app_id}: left as it is after the apply did not land (it changed)"
            ),
            Err(reason) => {
                log::warn!("Steam metadata rollback failed for appId {app_id}: {reason}");
            }
        }
    }

    /// Merges the fetched store `details` onto `cached` (the metadata entry there now) and `current` (the
    /// library entry), through steamcm's [`store_enrich_result`], the function the store op builds its
    /// reply with, so a re-merge is exactly what the store op would answer for those entries. The
    /// known-fix check is worked out again against `cached`: a Mach-O verify landing in between flips it.
    /// An `Err` is a fixed reason code (T-28-04: never a reply, details or entry).
    ///
    /// [`store_enrich_result`]: gamelib_steamcm::refresh::store_enrich_result
    fn remerge(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
        cached: Option<&Value>,
        current: &Value,
        details: Option<&Value>,
    ) -> Result<Remerged, &'static str> {
        let details = details.ok_or("steamlaunch:no-store-details")?;
        let details: StoreDetails =
            serde_json::from_value(details.clone()).map_err(|_| "steamlaunch:bad-store-details")?;
        let parsed: Option<SteamMetadataEntry> = cached
            .map(|c| serde_json::from_value(c.clone()))
            .transpose()
            .map_err(|_| "steamlaunch:bad-metadata-entry")?;
        let known_fix_mac32 = self.known_fix_says_mac32(ctx, app_id, cached);
        let result = store_enrich_result(
            app_id,
            parsed.as_ref(),
            current,
            &details,
            known_fix_mac32,
            ctx.clock.now_ms() as i64,
        );
        match serde_json::from_value::<StoreResult>(result) {
            Ok(StoreResult {
                entry: Some(entry),
                game: Some(game),
                ..
            }) => Ok((entry, game)),
            _ => Err("steamlaunch:remerge-no-data"),
        }
    }

    /// `ensurePlatformsCaptured`: on macOS, seeds the known-fix `mac_arch` first, returns at once when the
    /// platforms are captured, and otherwise fetches (when the library holds the app) and waits for a
    /// fetch already in flight to capture them: every [`CAPTURE_POLL_TICK`] on [`Clock`], until captured,
    /// drained or [`METADATA_FETCH_TIMEOUT`] passes. The wait holds a `steamlaunch-enrich` registrant and
    /// ends as soon as the shutdown token fires (D-19). It fetches even a delisted entry
    /// (`Freshness::Exempt`) so a relisted game can clear `is_delisted` (G-90.4-1); for a game still
    /// delisted, that costs one bounded store call per Play/install.
    ///
    /// [`Clock`]: crate::ports::Clock
    pub fn ensure_platforms_captured(&self, ctx: &LaunchCtx, app_id: &str) -> Capture {
        if ctx.platform != "darwin" {
            return Capture::NotMac;
        }
        self.seed_mac_arch_from_known_fix(ctx, app_id);
        if platforms_captured(ctx, app_id) {
            return Capture::AlreadyCaptured;
        }
        // A double cache miss has nothing to fetch metadata for (WR-07).
        if let Some(info) = ctx.owner.entry(app_id) {
            self.fetch_metadata(ctx, app_id, &info, Freshness::Exempt);
        }
        let in_flight = |enricher: &Enricher| locked(&enricher.pending).contains(app_id);
        if !platforms_captured(ctx, app_id) && in_flight(self) {
            let _registrant = ctx.register(REGISTRANT);
            let deadline = ctx
                .clock
                .now_ms()
                .saturating_add(METADATA_FETCH_TIMEOUT.as_millis() as u64);
            while !platforms_captured(ctx, app_id)
                && in_flight(self)
                && ctx.clock.now_ms() < deadline
            {
                if ctx.shutting_down() || !ctx.clock.sleep(CAPTURE_POLL_TICK) {
                    break;
                }
            }
        }
        if platforms_captured(ctx, app_id) {
            Capture::Captured
        } else {
            Capture::Uncaptured
        }
    }
}

#[cfg(test)]
mod tests {
    //! Single flight, the slot cap and the shutdown race (Probe STM-02-p3a, D-19), over real threads and
    //! the production [`SystemClock`]: a held store call blocks until the test lets it answer.

    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::time::Instant;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_i18n::Catalog;

    use super::*;
    use crate::ports::{
        AuthTrigger, EngineOps, FlightBegin, Flights, Frontend, GameSpawn, GameStarted, InstallOps,
        LaunchOwner, LaunchPaths, LaunchStore, LaunchStoreName, NetworkState, Notifier, OnGameExit,
        Opener, PollOps, ProcSpawn, Recent, Signal, Signalled, SpawnOutput, SpawnRequest,
        StampedKill, SteamWindow, StoreEnrich,
    };
    use crate::prod::{StdFiles, SystemClock};

    const LIMIT: Duration = Duration::from_secs(5);

    #[test]
    fn a_delisted_entry_is_fresh() {
        let current = json!({ "app_name": "7", "is_delisted": true, "art_cover": "" });
        assert!(entry_is_fresh(&current, None));
    }

    #[test]
    fn art_and_the_depot_signal_make_an_entry_fresh() {
        let current = json!({ "app_name": "7", "art_cover": "https://x.invalid/7.jpg" });
        let metadata = json!({ "platformsCaptured": true, "is_windows_native": false });
        assert!(entry_is_fresh(&current, Some(&metadata)));
    }

    #[test]
    fn missing_art_or_a_pre_d17_signal_is_not_fresh() {
        let captured = json!({ "platformsCaptured": true, "is_windows_native": true });
        let residue = json!({ "platformsCaptured": true });
        let with_art = json!({ "app_name": "7", "art_cover": "https://x.invalid/7.jpg" });
        assert!(!entry_is_fresh(
            &json!({ "app_name": "7" }),
            Some(&captured)
        ));
        assert!(!entry_is_fresh(
            &json!({ "app_name": "7", "art_cover": "" }),
            Some(&captured)
        ));
        assert!(!entry_is_fresh(&with_art, Some(&residue)));
        assert!(!entry_is_fresh(&with_art, None));
    }

    /// `entry_is_fresh` is the inverse of `gamelib_steamcm::refresh::needs_enrichment` over every
    /// value the writers produce (IN-01): the two gates must not drift apart silently.
    #[test]
    fn entry_is_fresh_is_the_inverse_of_needs_enrichment() {
        use gamelib_steamcm::refresh::enrich::needs_enrichment;

        let games = [
            json!({}),
            json!({ "art_cover": "" }),
            json!({ "art_cover": "https://x.invalid/7.jpg" }),
            json!({ "is_delisted": true }),
            json!({ "is_delisted": true, "art_cover": "" }),
            json!({ "is_delisted": true, "art_cover": "https://x.invalid/7.jpg" }),
            json!({ "is_delisted": false }),
            json!({ "is_delisted": false, "art_cover": "" }),
            json!({ "is_delisted": false, "art_cover": "https://x.invalid/7.jpg" }),
        ];
        let captured = {
            let mut entry = SteamMetadataEntry::blank();
            entry.platforms_captured = Some(true);
            entry.is_windows_native = Some(false);
            entry
        };
        let residue = {
            let mut entry = SteamMetadataEntry::blank();
            entry.platforms_captured = Some(true);
            entry
        };
        let uncaptured = SteamMetadataEntry::blank();
        let metadata = [
            (None, None),
            (
                Some(json!({ "platformsCaptured": true, "is_windows_native": false })),
                Some(&captured),
            ),
            (Some(json!({ "platformsCaptured": true })), Some(&residue)),
            (Some(json!({})), Some(&uncaptured)),
        ];
        for game in &games {
            for (value, entry) in &metadata {
                assert_eq!(
                    entry_is_fresh(game, value.as_ref()),
                    !needs_enrichment(game, *entry),
                    "gates disagree for game {game} and metadata {value:?}"
                );
            }
        }
    }

    /// Every port the enrich path touches, answered in memory; the store call is held per appId.
    #[derive(Default)]
    struct Fake {
        metadata: Mutex<Map<String, Value>>,
        store_calls: Mutex<Vec<String>>,
        released: Mutex<(HashSet<String>, bool)>,
        release_turn: Condvar,
        seeds: Mutex<usize>,
        /// AppIds whose library entry is flagged `is_delisted: true`.
        delisted: Mutex<HashSet<String>>,
        /// How the owner answers `steamlib_apply_enrichment`.
        apply: Mutex<Apply>,
    }

    /// The owner's answer to the enrichment apply.
    #[derive(Default, Clone, Copy, PartialEq)]
    enum Apply {
        #[default]
        Lands,
        /// A reply with no u64 `rev`.
        Malformed,
        /// An `Err`.
        Fails,
        /// A reply with no `rev`, after another writer changed the metadata entry.
        MalformedAfterAnotherWriter,
    }

    impl Fake {
        fn release(&self, app_id: &str) {
            locked(&self.released).0.insert(app_id.to_string());
            self.release_turn.notify_all();
        }

        fn release_all(&self) {
            locked(&self.released).1 = true;
            self.release_turn.notify_all();
        }

        fn calls(&self) -> Vec<String> {
            locked(&self.store_calls).clone()
        }
    }

    impl LaunchOwner for Fake {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            match op {
                "steamlib_mac_arch" => {
                    *locked(&self.seeds) += 1;
                    Ok(json!({ "rev": 1, "entry": null }))
                }
                "steamlib_apply_enrichment" => {
                    let mode = *locked(&self.apply);
                    match mode {
                        Apply::Lands => Ok(json!({ "rev": 1, "entry": args["game"] })),
                        Apply::Malformed => Ok(json!({ "entry": args["game"] })),
                        Apply::Fails => Err("fake:apply-failed".to_string()),
                        Apply::MalformedAfterAnotherWriter => {
                            let app_id = args["appId"].as_str().unwrap_or_default();
                            locked(&self.metadata)
                                .insert(app_id.to_string(), json!({ "theirs": true }));
                            Ok(json!({}))
                        }
                    }
                }
                _ => Err("fake:unexpected-op".to_string()),
            }
        }
        fn entry(&self, app_id: &str) -> Option<Value> {
            let mut entry = json!({ "app_name": app_id, "runner": "steam" });
            if locked(&self.delisted).contains(app_id) {
                entry["is_delisted"] = Value::Bool(true);
            }
            Some(entry)
        }
        fn metadata(&self, app_id: &str) -> Option<Value> {
            locked(&self.metadata).get(app_id).cloned()
        }
        fn bridge_failed(&self, _app_id: &str) -> bool {
            false
        }
        fn running_bridged_app_id(&self) -> Result<u32, String> {
            Ok(0)
        }
    }

    impl StoreEnrich for Fake {
        fn enrich(&self, args: Value, _bound: Duration) -> Result<Value, String> {
            let app_id = args["appId"].as_str().unwrap_or_default().to_string();
            locked(&self.store_calls).push(app_id.clone());
            let mut released = locked(&self.released);
            while !released.1 && !released.0.contains(&app_id) {
                released = self
                    .release_turn
                    .wait(released)
                    .unwrap_or_else(|e| e.into_inner());
            }
            Ok(json!({
                "ok": true,
                "result": {
                    "kind": "enriched",
                    "entry": { "platformsCaptured": true, "is_windows_native": true },
                    "game": { "app_name": app_id },
                },
            }))
        }
    }

    impl MetadataWrite for Fake {
        fn set_if_unchanged(
            &self,
            app_id: &str,
            expected: Option<&Value>,
            entry: Value,
            _now_ms: u64,
        ) -> Result<bool, String> {
            let mut metadata = locked(&self.metadata);
            if metadata.get(app_id) != expected {
                return Ok(false);
            }
            metadata.insert(app_id.to_string(), entry);
            Ok(true)
        }

        fn roll_back(
            &self,
            app_id: &str,
            written: &Value,
            prior: Option<&Value>,
        ) -> Result<bool, String> {
            let mut metadata = locked(&self.metadata);
            if metadata.get(app_id) != Some(written) {
                return Ok(false);
            }
            match prior {
                Some(prior) => metadata.insert(app_id.to_string(), prior.clone()),
                None => metadata.remove(app_id),
            };
            Ok(true)
        }
    }

    impl KnownFixMacArch for Fake {
        fn mac_arch(&self, _app_id: &str) -> Result<Option<Value>, String> {
            Ok(None)
        }
    }

    impl PollOps for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:poll".to_string())
        }
    }
    impl InstallOps for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:install".to_string())
        }
    }
    impl EngineOps for Fake {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("fake:engine".to_string())
        }
    }
    impl AuthTrigger for Fake {
        fn note(&self, _trigger: &str) -> Result<(), String> {
            Ok(())
        }
    }
    impl Flights for Fake {
        fn begin(&self, _runner: &str, _app_name: &str) -> Result<FlightBegin, String> {
            Err("fake:flights".to_string())
        }
        fn wait(&self, _join_id: &str) -> Result<Value, String> {
            Err("fake:flights".to_string())
        }
        fn end(&self, _flight_id: &str, _result: Value) -> bool {
            false
        }
    }
    impl Recent for Fake {
        fn add(&self, _args: Value) -> Result<(), String> {
            Ok(())
        }
    }
    impl Notifier for Fake {
        fn show(&self, _title: &str, _body: &str) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }
    impl SteamWindow for Fake {
        fn raise(&self) -> Result<Value, String> {
            Ok(Value::Null)
        }
    }
    impl Frontend for Fake {
        fn emit(&self, _channel: &str, _payload: Value) {}
        fn bus(&self, _event: &str, _payload: Value) {}
    }
    impl Opener for Fake {
        fn open(&self, _url: &str) -> Result<(), String> {
            Ok(())
        }
    }
    impl NetworkState for Fake {
        fn offline(&self) -> bool {
            false
        }
    }
    impl ProcSpawn for Fake {
        fn spawn(&self, _req: SpawnRequest) -> SpawnOutput {
            SpawnOutput::default()
        }
        fn spawn_game(
            &self,
            _game: GameSpawn,
            _on_exit: OnGameExit,
        ) -> Result<GameStarted, String> {
            Err("fake:spawn".to_string())
        }
    }
    impl StampedKill for Fake {
        fn stamp_of(&self, _pid: u32) -> Option<u64> {
            None
        }
        fn signal(&self, _pid: u32, _stamp: u64, _sig: Signal) -> Result<Signalled, String> {
            Ok(Signalled::Gone)
        }
    }
    impl LaunchStore for Fake {
        fn get(&self, _store: LaunchStoreName, _key: &str) -> Option<Value> {
            None
        }
        fn set(&self, _store: LaunchStoreName, _key: &str, _value: Value) -> Result<(), String> {
            Ok(())
        }
        fn remove(&self, _store: LaunchStoreName, _key: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn keys(&self, _store: LaunchStoreName) -> Vec<String> {
            Vec::new()
        }
        fn global_settings(&self) -> Option<Value> {
            None
        }
        fn game_settings(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(
            &self,
            _app_id: &str,
            _record: Option<Value>,
        ) -> Result<bool, String> {
            Ok(false)
        }
        fn set_metadata_subkey(&self, _: &str, _: &str, _: Value) -> Result<bool, String> {
            Ok(false)
        }
    }

    /// A macOS arm64 ctx over `fake`, the production clock and a fresh [`Shutdown`].
    fn ctx(fake: &Arc<Fake>) -> LaunchCtx {
        let shutdown = Shutdown::new();
        LaunchCtx {
            owner: fake.clone(),
            poll: fake.clone(),
            install: fake.clone(),
            enrich: fake.clone(),
            auth: fake.clone(),
            engine: fake.clone(),
            flights: fake.clone(),
            recent: fake.clone(),
            notifier: fake.clone(),
            steam_window: fake.clone(),
            frontend: fake.clone(),
            opener: fake.clone(),
            network: fake.clone(),
            spawner: fake.clone(),
            kill: fake.clone(),
            store: fake.clone(),
            clock: Arc::new(SystemClock::new(shutdown.clone())),
            files: Arc::new(StdFiles),
            paths: LaunchPaths {
                home: PathBuf::new(),
                app_folder: PathBuf::new(),
                user_data: PathBuf::new(),
                fixes: PathBuf::new(),
                bundled_fixes: PathBuf::new(),
                local_fixes: PathBuf::new(),
                built_bridge_shim64: PathBuf::new(),
            },
            catalog: Arc::new(Catalog::default()),
            platform: "darwin",
            arch: "arm64",
            self_pids: Vec::new(),
            shutdown,
        }
    }

    fn enricher(fake: &Arc<Fake>) -> Arc<Enricher> {
        Arc::new(Enricher::new(fake.clone(), fake.clone()))
    }

    /// Waits until `done` holds, panicking past [`LIMIT`].
    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < LIMIT, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn enrich_two_threads_capturing_one_app_make_one_store_call_and_both_see_it() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake);
        let enricher = enricher(&fake);
        let captures: Vec<_> = (0..2)
            .map(|_| {
                let (ctx, enricher) = (ctx.clone(), enricher.clone());
                std::thread::spawn(move || enricher.ensure_platforms_captured(&ctx, "900300"))
            })
            .collect();
        // Both captures are past the known-fix seed while the one store call is held.
        wait_until("both captures to start", || *locked(&fake.seeds) == 2);
        wait_until("the store call", || fake.calls().len() == 1);
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(
            fake.calls(),
            vec!["900300"],
            "a second capture joins the fetch in flight"
        );

        fake.release("900300");
        for capture in captures {
            assert_eq!(capture.join().expect("a capture thread"), Capture::Captured);
        }
        assert_eq!(fake.calls().len(), 1, "one store call in all");
        assert!(enricher.pending_fetches().is_empty());
    }

    #[test]
    fn enrich_six_apps_start_five_store_calls_and_the_sixth_waits_for_a_slot() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake);
        let enricher = enricher(&fake);
        let ids: Vec<String> = (900301..=900306).map(|id| id.to_string()).collect();
        let fetches: Vec<_> = ids
            .iter()
            .map(|id| {
                let (ctx, enricher, id) = (ctx.clone(), enricher.clone(), id.clone());
                let current = json!({ "app_name": id });
                std::thread::spawn(move || enricher.fetch_metadata_if_needed(&ctx, &id, &current))
            })
            .collect();
        wait_until("five store calls and one queued fetch", || {
            fake.calls().len() == MAX_CONCURRENT_METADATA_FETCHES && enricher.slot_waiters() == 1
        });
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(
            fake.calls().len(),
            5,
            "the sixth waits while five are in flight"
        );
        assert_eq!(enricher.pending_fetches().len(), 6, "all six are pending");

        let first = fake.calls()[0].clone();
        fake.release(&first);
        wait_until("the sixth store call", || fake.calls().len() == 6);
        let sixth = fake.calls()[5].clone();
        let started: HashSet<_> = fake.calls()[..5].iter().cloned().collect();
        assert!(
            !started.contains(&sixth),
            "the sixth call is the queued app"
        );

        fake.release_all();
        for fetch in fetches {
            assert_eq!(fetch.join().expect("a fetch thread"), Fetch::Settled);
        }
        assert!(enricher.pending_fetches().is_empty());
    }

    #[test]
    fn enrich_a_capture_in_flight_holds_a_registrant_and_returns_promptly_on_shutdown() {
        let fake = Arc::new(Fake::default());
        let ctx = ctx(&fake);
        let enricher = enricher(&fake);
        let capture = {
            let (ctx, enricher) = (ctx.clone(), enricher.clone());
            std::thread::spawn(move || enricher.ensure_platforms_captured(&ctx, "900300"))
        };
        wait_until("the store call", || fake.calls().len() == 1);

        // Exit begins with the store call hung: the capture is named as still running, then lets go.
        let fired = Instant::now();
        let held = ctx.shutdown.drain(Duration::ZERO);
        wait_until("the capture to return", || {
            capture.is_finished() || fired.elapsed() > Duration::from_secs(2)
        });
        let prompt = capture.is_finished();
        fake.release_all();
        let answer = capture.join().expect("the capture thread");

        assert_eq!(
            held,
            vec!["steamlaunch-enrich"],
            "an in-flight capture holds a registrant"
        );
        assert!(prompt, "the capture returned promptly once the token fired");
        assert_eq!(answer, Capture::Uncaptured);
        assert!(
            ctx.shutdown.drain(Duration::from_millis(500)).is_empty(),
            "no registrant outlives the capture"
        );
    }

    #[test]
    fn enrich_a_delisted_entry_is_fetched_again_on_the_mac_capture_path() {
        let fake = Arc::new(Fake::default());
        locked(&fake.delisted).insert("900399".to_string());
        let ctx = ctx(&fake);
        let enricher = enricher(&fake);
        // Released first, so a regression on either half fails an assertion instead of holding a call.
        fake.release("900399");

        // Exactly what `Request::Enrich` in ops.rs reads.
        let entry = ctx.owner.entry("900399").expect("a library entry");
        assert_eq!(entry["is_delisted"], Value::Bool(true));

        assert_eq!(
            enricher.fetch_metadata_if_needed(&ctx, "900399", &entry),
            Fetch::Fresh,
            "the op path keeps delisted terminal"
        );
        assert!(
            fake.calls().is_empty(),
            "the op path makes no store call for a delisted entry"
        );

        assert_eq!(
            enricher.ensure_platforms_captured(&ctx, "900399"),
            Capture::Captured,
            "the macOS capture path re-asks the store for a delisted entry (WR-01, G-90.4-1)"
        );
        assert_eq!(fake.calls(), vec!["900399"]);
        assert!(enricher.pending_fetches().is_empty());
    }

    /// Fetches `app_id` once with the apply answering `mode` and the metadata entry `prior` seeded.
    fn fetch_with_apply(mode: Apply, prior: Option<Value>) -> Arc<Fake> {
        let fake = Arc::new(Fake::default());
        *locked(&fake.apply) = mode;
        if let Some(prior) = prior {
            locked(&fake.metadata).insert("900300".to_string(), prior);
        }
        let ctx = ctx(&fake);
        let enricher = enricher(&fake);
        fake.release("900300");
        let current = json!({ "app_name": "900300" });
        assert_eq!(
            enricher.fetch_metadata_if_needed(&ctx, "900300", &current),
            Fetch::Settled
        );
        fake
    }

    #[test]
    fn a_malformed_apply_rolls_the_written_entry_back() {
        let fake = fetch_with_apply(Apply::Malformed, None);
        assert_eq!(fake.calls(), vec!["900300"]);
        assert!(
            locked(&fake.metadata).get("900300").is_none(),
            "the entry this enrich wrote is removed"
        );
    }

    #[test]
    fn a_failed_apply_rolls_back_to_the_prior_entry() {
        let prior = json!({ "is_mac_native": true });
        let fake = fetch_with_apply(Apply::Fails, Some(prior.clone()));
        assert_eq!(fake.calls(), vec!["900300"]);
        assert_eq!(
            locked(&fake.metadata).get("900300"),
            Some(&prior),
            "the entry that was there before is restored"
        );
    }

    #[test]
    fn a_landed_apply_keeps_the_written_entry() {
        let fake = fetch_with_apply(Apply::Lands, None);
        assert!(locked(&fake.metadata).get("900300").is_some());
    }

    #[test]
    fn a_rollback_leaves_an_entry_another_writer_changed() {
        let fake = fetch_with_apply(Apply::MalformedAfterAnotherWriter, None);
        assert_eq!(
            locked(&fake.metadata).get("900300"),
            Some(&json!({ "theirs": true })),
            "the rollback is a compare-and-set and never overwrites another writer"
        );
    }
}
