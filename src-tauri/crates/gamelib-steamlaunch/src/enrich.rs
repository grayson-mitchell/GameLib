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
//! concurrent writer changed is stale and re-runs, as the TS stale check did. The library entry is written
//! only through the owner's `steamlib_apply_enrichment` field-group op, never directly.
//!
//! The recorded behaviour is kept, quirks included (90.2-04's D-18 list, 14 to 19): an appId outside u32
//! is fetched, a sequential fetch calls the store again, a malformed apply reply leaves the metadata entry
//! written, two stale merges give up, and the capture wait is checked on a 100 ms tick against a 15 s
//! bound read from [`Clock`], so a fetch landing at 14 999 or 15 000 ms is captured and one at 15 001 ms
//! is not.
//!
//! Secret hygiene (T-28-04): a failure is logged as its reason code and the appId, never a reply body.

use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_info::cache_view::js_date_string;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_knownfix::reader::read_known_fixes;
use gamelib_knownfix::types::Runner;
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

/// `ENRICH_ATTEMPTS`: how many times one enrichment re-runs after a concurrent metadata write.
const ENRICH_ATTEMPTS: usize = 2;

/// The frontend channel the background-sync indicator listens on.
const SYNCING_CHANNEL: &str = "steamMetadataSyncing";

/// How long a queued waiter sleeps between checks of its turn.
const WAIT_SLICE: Duration = Duration::from_millis(20);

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
    /// This call ran the fetch to its end (written, stale twice, no data or a failure, each logged).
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

    /// Takes a place, waiting behind every earlier caller.
    fn acquire(&self) {
        let mut st = locked(&self.state);
        if st.queue.is_empty() && st.active < self.cap {
            st.active += 1;
            return;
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
                return;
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

/// How one `enrichOnce` ended.
enum Once {
    Settled,
    Stale,
}

/// The `steamcm_store_enrich` reply (`{ ok, kind }` or `{ ok, result: { kind, entry, game } }`), parsed
/// typed: a reply that does not parse proceeds uncaptured, as a failed one does (T-90.2-19).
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
}

/// `NUMERIC_APP_ID` (`/^\d+$/`): any run of ASCII digits, so an appId outside u32 passes (quirk 14).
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
    /// Every `steam_metadata` merge this crate makes runs under it.
    pub fn lock_capture(&self, _ctx: &LaunchCtx) -> Option<CaptureGuard<'_>> {
        self.capture.acquire();
        Some(CaptureGuard {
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

    /// `fetchMetadataIfNeeded`: one store-enrich fetch and merge for `app_id`, with `current` (the library
    /// entry) as the game to merge onto. A second caller while one is in flight joins it and returns. The
    /// first fetch flips the sync indicator on and the last one to drain flips it off. Waits for one of the
    /// five slots; every failure is logged and proceeds uncaptured.
    pub fn fetch_metadata_if_needed(
        &self,
        ctx: &LaunchCtx,
        app_id: &str,
        current: &Value,
    ) -> Fetch {
        {
            let mut pending = locked(&self.pending);
            if pending.contains(app_id) {
                return Fetch::Joined;
            }
            if !numeric_app_id(app_id) {
                log::warn!(
                    "SteamGame: fetchMetadataIfNeeded rejected a non-numeric appId (T-06-01)"
                );
                return Fetch::Refused;
            }
            if pending.is_empty() {
                ctx.frontend
                    .emit(SYNCING_CHANNEL, json!({ "syncing": true }));
            }
            pending.insert(app_id.to_string());
        }

        self.slots.acquire();
        {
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

    /// `enrichViaRust`: a merge that went stale during the fetch re-runs once on the library entry there
    /// now; a second stale merge gives up and leaves the concurrent writer's entry (quirk 17).
    fn enrich_via_rust(&self, ctx: &LaunchCtx, app_id: &str, current: &Value) {
        let mut game = current.clone();
        for _ in 0..ENRICH_ATTEMPTS {
            match self.enrich_once(ctx, app_id, &game) {
                Once::Settled => return,
                Once::Stale => {
                    game = ctx.owner.entry(app_id).unwrap_or_else(|| current.clone());
                }
            }
        }
        log::warn!(
            "Steam metadata for appId {app_id} kept changing during the fetch; left for the next enrichment"
        );
    }

    /// The store call, bounded by [`METADATA_FETCH_TIMEOUT`].
    fn store_call(&self, ctx: &LaunchCtx, args: Value) -> Result<Value, String> {
        ctx.enrich.enrich(args, METADATA_FETCH_TIMEOUT)
    }

    /// `enrichOnce`: one fetch and merge. The merge is written only if the entry read before the fetch is
    /// unchanged, under the platform-capture lock; a concurrent write reads `Stale`.
    fn enrich_once(&self, ctx: &LaunchCtx, app_id: &str, current: &Value) -> Once {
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
                return Once::Settled;
            }
        };
        let reply: StoreReply = match serde_json::from_value(reply) {
            Ok(reply) => reply,
            Err(_) => {
                log::warn!("Steam metadata fetch failed for appId {app_id}: malformed reply");
                return Once::Settled;
            }
        };
        if !reply.ok {
            let kind = reply.kind.as_deref().unwrap_or("error");
            log::warn!("Steam metadata fetch failed for appId {app_id}: {kind}");
            return Once::Settled;
        }
        let Some(StoreResult {
            kind,
            entry: Some(entry),
            game: Some(game),
        }) = reply.result
        else {
            return Once::Settled;
        };
        if kind == "noData" {
            return Once::Settled;
        }

        let Some(_lock) = self.lock_capture(ctx) else {
            return Once::Settled;
        };
        match self.metadata.set_if_unchanged(
            app_id,
            snapshot.as_ref(),
            Value::Object(entry),
            ctx.clock.now_ms(),
        ) {
            Ok(true) => {}
            Ok(false) => return Once::Stale,
            Err(reason) => {
                log::warn!("Steam metadata write failed for appId {app_id}: {reason}");
                return Once::Settled;
            }
        }
        // The owner merges the owner_meta keys into the entry it holds now and pushes it (D-10, D-17).
        match ctx
            .owner
            .apply_enrichment(json!({ "appId": app_id, "game": Value::Object(game) }))
        {
            Ok(reply) if reply.get("rev").is_some_and(Value::is_u64) => {}
            Ok(_) => log::warn!(
                "Steam metadata for appId {app_id}: the owner's apply-enrichment reply is malformed"
            ),
            Err(reason) => {
                log::warn!("Steam metadata apply failed for appId {app_id}: {reason}");
            }
        }
        Once::Settled
    }

    /// `ensurePlatformsCaptured`: on macOS, seeds the known-fix `mac_arch` first, returns at once when the
    /// platforms are captured, and otherwise fetches (when the library holds the app) and waits for a
    /// fetch already in flight to capture them: every [`CAPTURE_POLL_TICK`] on [`Clock`], until captured,
    /// drained or [`METADATA_FETCH_TIMEOUT`] passes.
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
            self.fetch_metadata_if_needed(ctx, app_id, &info);
        }
        let in_flight = |enricher: &Enricher| locked(&enricher.pending).contains(app_id);
        if !platforms_captured(ctx, app_id) && in_flight(self) {
            let deadline = ctx
                .clock
                .now_ms()
                .saturating_add(METADATA_FETCH_TIMEOUT.as_millis() as u64);
            while !platforms_captured(ctx, app_id)
                && in_flight(self)
                && ctx.clock.now_ms() < deadline
            {
                if !ctx.clock.sleep(CAPTURE_POLL_TICK) {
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
