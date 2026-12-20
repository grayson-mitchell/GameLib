//! The install plan (90.1-12): the Rust port of the CM half of a depot plan, `depot/plan.ts`
//! (`buildDepotRefs`, `withPlanBuildRetry`, `getOwnedSets`, `fetchAppInfo`, `fetchDepotKey`,
//! `throwIfAborted`, `assertNumericAppId`) and `depot/contentServers.ts` (`reduceContentServers`,
//! `getContentServerHosts`).
//!
//! The plan reads appinfo, ownership and DLC appinfo over a held lease, selects depots through
//! `select.rs`, asks one decryption key per selected depot under its owner app, and reports the branch
//! depot list a retire decision needs. It fetches no manifest: the depot crate does (D-01).
//!
//! Cancellation is a [`CancelToken`] the op owns (90.1-15): it is checked between every plan step, as
//! the TS checked its `AbortSignal`, and a job run registers a listener on it that cancels the job by id.
//!
//! Secret hygiene (T-28-04, T-90.1-29): a depot key lives only in [`DepotRefEntry::key_hex`], whose
//! `Debug` prints `<redacted>`. Log lines name app ids, depot ids, counts, EResults and statuses only;
//! no key, request code or CDN host list is logged or formatted into an error.

use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::beta;
use crate::errors::{Thrown, NON_RETRYABLE_ERESULTS};
use crate::ports::{Acquired, InstallCtx, TIMEOUT};
use crate::progress::js_number;
use crate::retire::DisabledOptInDepot;
use crate::select::{self, js, AppinfoOrder, BranchDepotList, OwnedSets, SelectOpts};

/// `PLAN_BUILD_MAX_ATTEMPTS`: the attempts one plan-build network step gets (D-UAT-06).
pub const PLAN_BUILD_MAX_ATTEMPTS: u32 = 3;
/// `PLAN_BUILD_RETRY_DELAY_MS`: the pause between a failed attempt and the next.
pub const PLAN_BUILD_RETRY_DELAY_MS: u64 = 500;
/// `STEAM_PICS_TIMEOUT_MS`: the bound on one app's PICS read, a depot key and the content servers.
pub const STEAM_PICS_TIMEOUT_MS: u64 = 25_000;
/// `STEAM_PICS_BULK_TIMEOUT_MS`: the bound on a many-id PICS read (packages, DLC apps).
pub const STEAM_PICS_BULK_TIMEOUT_MS: u64 = 90_000;
/// The lease reason a plan-build retry re-acquires with.
pub const PLAN_RETRY_REASON: &str = "plan-retry";
/// `DepotPlanAbortedError`'s message.
pub const ABORTED_MESSAGE: &str = "downloadSteamDepots: aborted during plan build";
/// `DepotPlanAbortedError`'s constructor name, as a golden records it.
pub const ABORTED_NAME: &str = "DepotPlanAbortedError";
/// The EResult a depot key is skipped for (Blocked). Only the literal 40 (Pitfall 7, D-01).
pub const ERESULT_BLOCKED: i64 = 40;

// ---------------------------------------------------------------------------------------------
// Cancellation
// ---------------------------------------------------------------------------------------------

type Listener = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct CancelInner {
    cancelled: AtomicBool,
    next_id: AtomicU64,
    listeners: Mutex<Vec<(u64, Listener)>>,
}

/// The `AbortSignal` of a plan and its job: set once, never cleared. Cheap to clone; every clone is
/// the same token.
#[derive(Clone, Default)]
pub struct CancelToken {
    inner: Arc<CancelInner>,
}

impl fmt::Debug for CancelToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CancelToken")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

impl CancelToken {
    pub fn new() -> CancelToken {
        CancelToken::default()
    }

    /// Cancels, and runs every registered listener once, on this thread, outside any lock. A second
    /// call does nothing.
    pub fn cancel(&self) {
        if self.inner.cancelled.swap(true, Ordering::SeqCst) {
            return;
        }
        let listeners = match self.inner.listeners.lock() {
            Ok(mut l) => std::mem::take(&mut *l),
            Err(e) => std::mem::take(&mut *e.into_inner()),
        };
        for (_, listener) in listeners {
            listener();
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.inner.cancelled.load(Ordering::SeqCst)
    }

    /// `signal.addEventListener('abort', f, { once: true })`: `f` runs when the token is cancelled,
    /// unless the returned guard is dropped first. On a token already cancelled `f` never runs, as an
    /// abort listener added to an aborted signal never fires. A caller therefore registers first and
    /// checks [`Self::is_cancelled`] second: a cancel before the registration is seen by the check, and
    /// one after it by the listener. Checking first loses a cancel that lands between the two
    /// (95.1-REVIEW WR-01). `job.rs`'s depot-job run and the bridge's `forward_cancel` use this order.
    pub fn on_cancel(&self, f: impl FnOnce() + Send + 'static) -> CancelListener {
        let id = self.inner.next_id.fetch_add(1, Ordering::SeqCst);
        let mut listeners = match self.inner.listeners.lock() {
            Ok(l) => l,
            Err(e) => e.into_inner(),
        };
        // Checked under the lock: `cancel` sets the flag before it takes the lock to drain, so a
        // listener added here is either drained by it or never added.
        if !self.is_cancelled() {
            listeners.push((id, Box::new(f)));
        }
        CancelListener {
            token: self.clone(),
            id,
        }
    }
}

/// Removes its listener when dropped (`removeEventListener`).
pub struct CancelListener {
    token: CancelToken,
    id: u64,
}

impl Drop for CancelListener {
    fn drop(&mut self) {
        let mut listeners = match self.token.inner.listeners.lock() {
            Ok(l) => l,
            Err(e) => e.into_inner(),
        };
        listeners.retain(|(id, _)| *id != self.id);
    }
}

// ---------------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------------

/// A failed plan step: the TS error's constructor name and message, its `eresult` and whether it was
/// a `withTimeout` timeout. The message names ids, channel words and EResults only, never a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanError {
    /// `Error` or `DepotPlanAbortedError`.
    pub threw: &'static str,
    pub message: String,
    pub eresult: Option<i64>,
    /// `isTimeout`: a bounded read ran out (WR-02).
    pub timeout: bool,
    /// A refusal no second lease can change, so [`with_plan_build_retry`] fails at once instead of
    /// holding leases to the retry bound. The unreadable licence list is the one today (90.5-01).
    pub not_retryable: bool,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PlanError {}

impl PlanError {
    /// `new Error(message)`.
    pub fn error(message: impl Into<String>) -> PlanError {
        PlanError {
            threw: "Error",
            message: message.into(),
            eresult: None,
            timeout: false,
            not_retryable: false,
        }
    }

    /// `new Error(message)` for a refusal a retry cannot change: [`PlanError::retryable`] answers false.
    pub fn not_retryable(message: impl Into<String>) -> PlanError {
        PlanError {
            not_retryable: true,
            ..PlanError::error(message)
        }
    }

    /// `DepotPlanAbortedError`.
    pub fn aborted() -> PlanError {
        PlanError {
            threw: ABORTED_NAME,
            message: ABORTED_MESSAGE.to_string(),
            eresult: None,
            timeout: false,
            not_retryable: false,
        }
    }

    /// `withTimeout`'s rejection: `<label> timed out after <ms>ms`, marked `isTimeout`.
    pub fn timed_out(label: &str, ms: u64) -> PlanError {
        PlanError {
            timeout: true,
            ..PlanError::error(format!("{label} timed out after {ms}ms"))
        }
    }

    pub fn is_aborted(&self) -> bool {
        self.threw == ABORTED_NAME
    }

    /// False for a non-retryable EResult (`isNonRetryableDepotError`), a timeout (`isTimeoutError`) or a
    /// [`PlanError::not_retryable`] refusal: [`with_plan_build_retry`] fails fast on any of them.
    pub fn retryable(&self) -> bool {
        !self.not_retryable
            && !self.timeout
            && !self
                .eresult
                .is_some_and(|e| NON_RETRYABLE_ERESULTS.contains(&(e as f64)))
    }

    /// The error as the TS classifier saw it: an `Error` with its `eresult` and `isTimeout`.
    pub fn to_thrown(&self) -> Thrown {
        let mut props = Map::new();
        if let Some(eresult) = self.eresult {
            props.insert("eresult".into(), json!(eresult));
        }
        if self.timeout {
            props.insert("isTimeout".into(), json!(true));
        }
        Thrown::Error {
            message: self.message.clone(),
            props,
        }
    }

    /// `{ threw, message, eresult? }`, the shape a golden records a thrown error in.
    pub fn to_value(&self) -> Value {
        let mut out = json!({ "threw": self.threw, "message": self.message });
        if let Some(eresult) = self.eresult {
            out["eresult"] = json!(eresult);
        }
        out
    }
}

/// `assertNumericAppId`: `^\d+$` (ASCII digits).
pub fn assert_numeric_app_id(app_id: &str) -> Result<(), PlanError> {
    if js::is_digits(app_id) {
        Ok(())
    } else {
        Err(PlanError::error(format!(
            "downloadSteamDepots: rejected non-numeric appId \"{app_id}\""
        )))
    }
}

/// `throwIfAborted`.
pub fn check_aborted(cancel: &CancelToken) -> Result<(), PlanError> {
    if cancel.is_cancelled() {
        Err(PlanError::aborted())
    } else {
        Ok(())
    }
}

/// The error a refused lease throws (`downloadSteamDepotsRust`, `acquireOrThrow`).
pub fn refused_error(app_id: &str, refusal: &str) -> PlanError {
    PlanError::error(format!(
        "downloadSteamDepots: no authenticated Steam CM connection available for appId {app_id} ({refusal})"
    ))
}

/// The id a CM read takes: the decimal text as a `u32`.
fn cm_id(id: &str) -> Result<u32, PlanError> {
    id.parse::<u32>()
        .map_err(|_| PlanError::error(format!("downloadSteamDepots: id {id} is not a CM id")))
}

/// A CM read's reply as the TS client unwrapped it: `{ok:true, result}` answers `result`; a typed
/// failure is `steamcm <channel> failed: <kind>` with its `eresult`; [`TIMEOUT`] is the `bound`'s
/// `withTimeout` rejection; any other `Err` (a rejected invoke) is an `Error` of its text.
fn cm_result(
    channel: &str,
    reply: Result<Value, String>,
    bound: (&str, u64),
) -> Result<Value, PlanError> {
    match reply {
        Err(e) if e == TIMEOUT => Err(PlanError::timed_out(bound.0, bound.1)),
        Err(e) => Err(PlanError::error(e)),
        Ok(v) if v.get("ok") == Some(&Value::Bool(true)) => {
            Ok(v.get("result").cloned().unwrap_or(Value::Null))
        }
        Ok(v) => {
            let kind = js::to_string(v.get("kind"));
            let eresult = v
                .get("eresult")
                .and_then(Value::as_f64)
                .filter(|e| e.fract() == 0.0)
                .map(|e| e as i64);
            Err(PlanError {
                eresult,
                // WR-01: steamcm's own command deadline ran out. A retry would wait that long again
                // (three attempts of 120 s each), so it fails fast like the TS bound's timeout did.
                timeout: kind == "timeout",
                ..PlanError::error(format!("steamcm {channel} failed: {kind}"))
            })
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The lease and the options
// ---------------------------------------------------------------------------------------------

/// The lease a plan runs over, with the licence list its acquire carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanLease {
    pub lease_id: u32,
    /// `None` when the licence list could not be read (C1/WR-05).
    pub licenses: Option<Value>,
}

impl PlanLease {
    /// The lease an acquire granted, or `None` for a refusal.
    pub fn from_acquired(acquired: &Acquired) -> Option<PlanLease> {
        match acquired {
            Acquired::Granted {
                lease_id, licenses, ..
            } => Some(PlanLease {
                lease_id: *lease_id,
                licenses: licenses.clone(),
            }),
            Acquired::Refused { .. } => None,
        }
    }
}

/// `DownloadSteamDepotsOpts`, the part a plan reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanOpts {
    /// Required; never defaulted to the host OS (select.ts's discipline).
    pub os: String,
    pub language: Option<String>,
    /// An explicit beta branch; `None` resolves the user's choice (ACF `BetaKey`, then localconfig).
    pub branch: Option<String>,
    pub target_steamapps_dir: PathBuf,
    pub installdir: String,
    /// The `defaultSteamPath` setting, for the localconfig.vdf beta-key read.
    pub default_steam_path: Option<String>,
    /// `delta.oldGidByDepot`: installed depot id -> its GID, in ACF order. `Some` makes the run an
    /// update.
    pub old_gid_by_depot: Option<Vec<(String, String)>>,
    /// `installedDepotIds`: the ACF's installed depot ids (verify, the update estimate).
    pub installed_depot_ids: Option<Vec<String>>,
    /// `chosenOptInDlc`: the complete set of opt-in DLC the user wants; replaces the installed set.
    pub chosen_opt_in_dlc: Option<Vec<String>>,
}

/// `installedDepotIdsOf`: the delta's keys, then the ACF ids, without repeats.
fn installed_depot_ids_of(opts: &PlanOpts) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let keys = opts.old_gid_by_depot.iter().flatten().map(|(id, _)| id);
    for id in keys.chain(opts.installed_depot_ids.iter().flatten()) {
        if !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The result
// ---------------------------------------------------------------------------------------------

/// `DepotRefEntry`: one selected depot with its decryption key and no manifest. The key is a secret:
/// `Debug` prints `<redacted>` and nothing logs it.
#[derive(Clone, PartialEq, Eq)]
pub struct DepotRefEntry {
    pub depot_id: String,
    /// The 64-bit manifest GID, a string end to end.
    pub gid: String,
    /// The decryption key as lowercase hex (`Buffer.toString('hex')`).
    pub key_hex: String,
    pub owner_app_id: String,
    /// Position in the owner app's raw appinfo `depots` section (`appinfoOrder`).
    pub appinfo_rank: Option<usize>,
}

impl fmt::Debug for DepotRefEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DepotRefEntry")
            .field("depot_id", &self.depot_id)
            .field("gid", &self.gid)
            .field("key_hex", &"<redacted>")
            .field("owner_app_id", &self.owner_app_id)
            .field("appinfo_rank", &self.appinfo_rank)
            .finish()
    }
}

impl DepotRefEntry {
    /// The entry as a golden holds it, key included. For the wire and a replay only: never log it.
    pub fn to_value(&self) -> Value {
        let mut out = json!({
            "depotId": self.depot_id,
            "gid": self.gid,
            "key": self.key_hex,
            "ownerAppId": self.owner_app_id,
        });
        if let Some(rank) = self.appinfo_rank {
            out["appinfoRank"] = json!(rank);
        }
        out
    }
}

/// `DepotRefsResult`. `Debug` goes through [`DepotRefEntry`]'s, so it never prints a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanResult {
    pub app_id: String,
    pub name: String,
    pub buildid: String,
    /// The branch selection, buildid and request codes use (quick 261110-up7).
    pub branch: String,
    pub depots: Vec<DepotRefEntry>,
    /// Depot ids Steam refused with EResult 40 (Blocked), dropped from the install.
    pub skipped_depots: Vec<String>,
    /// Installed depots of opt-in DLC the user switched off (quick 261122-rgi, D-02).
    pub opt_in_retired_depots: Vec<DisabledOptInDepot>,
    pub branch_list: BranchDepotList,
}

impl PlanResult {
    /// The result as a golden holds it (`plainRefs`), keys included. Never log it.
    pub fn to_value(&self) -> Value {
        let mut out = json!({
            "appId": self.app_id,
            "name": self.name,
            "buildid": self.buildid,
            "branch": self.branch,
            "depots": self.depots.iter().map(DepotRefEntry::to_value).collect::<Vec<_>>(),
            "skippedDepots": self.skipped_depots,
            "branchDepotIds": self.branch_list.branch_depot_ids,
            "fetchedDlcAppIds": self.branch_list.fetched_dlc_app_ids,
            "branchDepotListComplete": self.branch_list.branch_depot_list_complete,
        });
        if !self.opt_in_retired_depots.is_empty() {
            out["optInRetiredDepots"] = json!(self.opt_in_retired_depots);
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Content servers
// ---------------------------------------------------------------------------------------------

/// `ContentServerHostMeta`: what the directory says about one host.
#[derive(Clone, Debug, PartialEq)]
pub struct HostMeta {
    pub https_support: Option<String>,
    /// `usetokenauth === 1`, never a loose truthy check.
    pub usetokenauth: bool,
    pub kind: Option<String>,
}

/// `{ hosts, weightedLoads, hostMeta }`. The two TS `Map`s are pairs in first-insertion order, a
/// repeated host keeping its first position and taking its last value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContentServerHosts {
    pub hosts: Vec<String>,
    pub weighted_loads: Vec<(String, f64)>,
    pub host_meta: Vec<(String, HostMeta)>,
}

impl ContentServerHosts {
    pub fn weighted_load(&self, host: &str) -> Option<f64> {
        self.weighted_loads
            .iter()
            .find(|(h, _)| h == host)
            .map(|(_, w)| *w)
    }

    pub fn meta(&self, host: &str) -> Option<&HostMeta> {
        self.host_meta
            .iter()
            .find(|(h, _)| h == host)
            .map(|(_, m)| m)
    }

    /// `plainHosts`: the two maps as `[key, value]` pairs, an undefined meta field left out.
    pub fn to_value(&self) -> Value {
        let meta = |m: &HostMeta| {
            let mut out = json!({ "usetokenauth": m.usetokenauth });
            if let Some(https) = &m.https_support {
                out["httpsSupport"] = json!(https);
            }
            if let Some(kind) = &m.kind {
                out["type"] = json!(kind);
            }
            out
        };
        json!({
            "hosts": self.hosts,
            "weightedLoads": self.weighted_loads.iter()
                .map(|(h, w)| json!([h, js_number(*w)])).collect::<Vec<_>>(),
            "hostMeta": self.host_meta.iter()
                .map(|(h, m)| json!([h, meta(m)])).collect::<Vec<_>>(),
        })
    }
}

/// `map.set(key, value)` over ordered pairs.
fn set_pair<V>(pairs: &mut Vec<(String, V)>, key: &str, value: V) {
    match pairs.iter_mut().find(|(k, _)| k == key) {
        Some(slot) => slot.1 = value,
        None => pairs.push((key.to_string(), value)),
    }
}

/// `reduceContentServers`: the directory reply reduced to hosts, their loads and their metadata. A
/// server with neither `Host` nor `vhost` (or an empty one) is skipped; a load that is not a finite
/// number is left out, never defaulted.
pub fn reduce_content_servers(servers: &Value) -> ContentServerHosts {
    let mut out = ContentServerHosts::default();
    for s in servers.as_array().into_iter().flatten() {
        let host = match js::defined(s.get("Host")) {
            Some(h) => js::to_string(Some(h)),
            None => match js::defined(s.get("vhost")) {
                Some(v) => js::to_string(Some(v)),
                None => continue,
            },
        };
        if host.is_empty() {
            continue;
        }
        out.hosts.push(host.clone());
        if let Some(load) = js::defined(s.get("weightedload")) {
            let n = js::to_number(Some(load));
            if n.is_finite() {
                set_pair(&mut out.weighted_loads, &host, n);
            }
        }
        let text = |key: &str| js::defined(s.get(key)).map(|v| js::to_string(Some(v)));
        set_pair(
            &mut out.host_meta,
            &host,
            HostMeta {
                https_support: text("https_support"),
                usetokenauth: s.get("usetokenauth").and_then(Value::as_f64) == Some(1.0),
                kind: text("type"),
            },
        );
    }
    out
}

/// `getContentServerHosts`: the content servers for `app_id` over the lease, reduced. An empty
/// directory fails with "no content servers available".
pub fn get_content_server_hosts(
    ctx: &InstallCtx,
    lease_id: u32,
    app_id: u32,
) -> Result<ContentServerHosts, PlanError> {
    let servers = cm_result(
        "steamcm_content_servers",
        ctx.cm.content_servers(lease_id, Some(app_id)),
        (
            "getContentServerHosts getContentServers",
            STEAM_PICS_TIMEOUT_MS,
        ),
    )?;
    let hosts = reduce_content_servers(&servers);
    log::info!(
        "[Timing] getContentServerHosts: appId {app_id} hosts={}, weightedLoads={}",
        hosts.hosts.len(),
        hosts.weighted_loads.len()
    );
    if hosts.hosts.is_empty() {
        return Err(PlanError::error(
            "downloadSteamDepots: no content servers available",
        ));
    }
    Ok(hosts)
}

// ---------------------------------------------------------------------------------------------
// The plan steps
// ---------------------------------------------------------------------------------------------

/// `withPlanBuildRetry` (D-UAT-06, Pattern 3): runs `step` up to [`PLAN_BUILD_MAX_ATTEMPTS`] times.
///
/// `cancel` is checked before every attempt, after the reconnect and (through the next attempt's
/// check) after the pause, so a cancel is never retried and a CM drop is never reported as a cancel. A
/// non-retryable EResult or a timeout fails at once (D-UAT-08, WR-02). Between attempts a `plan-retry`
/// lease is taken and released at once: the session rebuilds a dropped connection behind an acquire,
/// so the acquire is what waits out a reconnect; the next attempt goes over the caller's lease as
/// before. Then [`PLAN_BUILD_RETRY_DELAY_MS`] through the `Sleeper` port. The production sleeper is
/// not cut short by a cancel, so a cancel during the pause is honoured when it ends (at most 500 ms),
/// where the TS ended the pause at once.
pub fn with_plan_build_retry<T>(
    ctx: &InstallCtx,
    cancel: &CancelToken,
    label: &str,
    mut step: impl FnMut() -> Result<T, PlanError>,
) -> Result<T, PlanError> {
    let mut attempt = 1;
    loop {
        check_aborted(cancel)?;
        let err = match step() {
            Ok(value) => return Ok(value),
            Err(err) => err,
        };
        if !err.retryable() || attempt == PLAN_BUILD_MAX_ATTEMPTS {
            return Err(err);
        }
        // The failure's message names a channel word and ids only (T-28-04).
        log::warn!(
            "downloadSteamDepots: plan-build step {label} failed (attempt {attempt}/{PLAN_BUILD_MAX_ATTEMPTS}), reconnecting and retrying: {}",
            err.message
        );
        if let Acquired::Granted { lease_id, .. } = ctx.cm.acquire(PLAN_RETRY_REASON, None) {
            ctx.cm.release(lease_id);
        }
        check_aborted(cancel)?;
        ctx.sleeper
            .sleep(Duration::from_millis(PLAN_BUILD_RETRY_DELAY_MS));
        attempt += 1;
    }
}

/// The refusal for a lease whose acquire reply carried no licence list. That is a fixed state of the
/// lease, so it is not retried: the recorded TypeScript retried it to the bound (three attempts, two
/// extra `plan-retry` leases and 1 s of pauses) and failed with the same message (90.5-01).
fn licences_unreadable() -> PlanError {
    PlanError::not_retryable("downloadSteamDepots: the Steam licence list could not be read")
}

/// `getOwnedSets`: the owned app and depot ids from the lease's licences, through one bulk package
/// PICS read. An unread licence list fails the step: unknown is not "owns nothing" (C1/WR-05).
pub fn get_owned_sets(ctx: &InstallCtx, lease: &PlanLease) -> Result<OwnedSets, PlanError> {
    let Some(licenses) = &lease.licenses else {
        return Err(licences_unreadable());
    };
    let package_ids: Vec<u32> = licenses
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.get("package_id")?.as_u64())
        .filter_map(|id| u32::try_from(id).ok())
        .collect();
    let result = cm_result(
        "steamcm_product_info",
        ctx.cm.product_info(
            lease.lease_id,
            Vec::new(),
            package_ids,
            true,
            Some(Duration::from_millis(STEAM_PICS_BULK_TIMEOUT_MS)),
        ),
        ("getOwnedSets getProductInfo", STEAM_PICS_BULK_TIMEOUT_MS),
    )?;
    let mut owned = OwnedSets::default();
    let as_id = |v: &Value| {
        let n = js::to_number(Some(v));
        (n.is_finite() && n >= 0.0 && n.fract() == 0.0).then_some(n as u64)
    };
    for (_, pkg) in js::entries(result.get("packages")) {
        let info = js::prop(Some(pkg), "packageinfo");
        for a in js::prop(info, "appids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            owned.apps.extend(as_id(a));
        }
        for d in js::prop(info, "depotids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            owned.depots.extend(as_id(d));
        }
    }
    Ok(owned)
}

/// `fetchAppInfo`: one app's PICS entry, its raw depot order recorded.
pub fn fetch_app_info(
    ctx: &InstallCtx,
    lease_id: u32,
    app_id: u32,
    order: &mut AppinfoOrder,
) -> Result<Value, PlanError> {
    let result = cm_result(
        "steamcm_product_info",
        ctx.cm.product_info(
            lease_id,
            vec![app_id],
            Vec::new(),
            true,
            Some(Duration::from_millis(STEAM_PICS_TIMEOUT_MS)),
        ),
        ("fetchAppInfo getProductInfo", STEAM_PICS_TIMEOUT_MS),
    )?;
    order.record(&result);
    let entry = js::prop(js::prop(Some(&result), "apps"), &app_id.to_string());
    if !js::truthy(entry) {
        return Err(PlanError::error(format!(
            "downloadSteamDepots: no PICS appinfo returned for appId {app_id}"
        )));
    }
    Ok(js::prop(entry, "appinfo").cloned().unwrap_or(Value::Null))
}

/// `fetchDlcInfos`: the PICS entry of every DLC app `appinfo` lists, keyed by app id. No list, no
/// read. `dlc_app_ids` already keeps only `u32` ids, so every listed id is asked for.
pub fn fetch_dlc_infos(
    ctx: &InstallCtx,
    lease_id: u32,
    appinfo: &Value,
    order: &mut AppinfoOrder,
) -> Result<Value, PlanError> {
    let ids = select::dlc_app_ids(Some(appinfo));
    if ids.is_empty() {
        return Ok(Value::Object(Map::new()));
    }
    let apps: Vec<u32> = ids.clone();
    let result = cm_result(
        "steamcm_product_info",
        ctx.cm.product_info(
            lease_id,
            apps,
            Vec::new(),
            true,
            Some(Duration::from_millis(STEAM_PICS_BULK_TIMEOUT_MS)),
        ),
        ("fetchDlcInfos getProductInfo", STEAM_PICS_BULK_TIMEOUT_MS),
    )?;
    order.record(&result);
    let mut out = Map::new();
    for id in ids {
        let key = id.to_string();
        let entry = js::prop(js::prop(Some(&result), "apps"), &key);
        if js::truthy(entry) {
            let info = js::prop(entry, "appinfo").cloned().unwrap_or(Value::Null);
            out.insert(key, info);
        }
    }
    Ok(Value::Object(out))
}

/// `fetchDepotKey`: one depot's decryption key, asked under its owner app (D-UAT-08). A failure is
/// wrapped with the depot and owner ids and keeps its `eresult` (`wrapDepotKeyError`); the warning
/// names those ids and the EResult only (T-23-31).
pub fn fetch_depot_key(
    ctx: &InstallCtx,
    lease_id: u32,
    depot_id: &str,
    owner_app_id: &str,
) -> Result<String, PlanError> {
    let label = format!("fetchDepotKey:{depot_id} getDepotDecryptionKey");
    let reply = match (cm_id(owner_app_id), cm_id(depot_id)) {
        (Ok(owner), Ok(depot)) => ctx.cm.depot_key(lease_id, owner, depot),
        (Err(e), _) | (_, Err(e)) => Err(e.message),
    };
    let reply = match reply {
        Err(e) if e == TIMEOUT => return Err(PlanError::timed_out(&label, STEAM_PICS_TIMEOUT_MS)),
        other => other,
    };
    match cm_result("steamcm_depot_key", reply, (&label, STEAM_PICS_TIMEOUT_MS)) {
        Ok(result) => match result.get("keyHex").and_then(Value::as_str) {
            Some(hex) => Ok(hex.to_ascii_lowercase()),
            None => Err(wrap_depot_key_error(
                PlanError::error("steamcm steamcm_depot_key failed: bad-reply"),
                depot_id,
                owner_app_id,
            )),
        },
        Err(e) => Err(wrap_depot_key_error(e, depot_id, owner_app_id)),
    }
}

/// `wrapDepotKeyError`.
fn wrap_depot_key_error(err: PlanError, depot_id: &str, owner_app_id: &str) -> PlanError {
    let note = if err.eresult == Some(ERESULT_BLOCKED) {
        " \u{2014} GameLib selected this depot via the package-ownership gate; owning a depot does not guarantee Steam will issue its key"
    } else {
        ""
    };
    log::warn!(
        "fetchDepotKey: couldn't get decryption key for depot {depot_id} (app {owner_app_id}): eresult={}{note}",
        err.eresult.map_or_else(|| "unknown".to_string(), |e| e.to_string())
    );
    PlanError {
        message: format!(
            "couldn't get decryption key for depot {depot_id} (app {owner_app_id}): {}",
            err.message
        ),
        ..err
    }
}

/// `buildDepotRefs`: appinfo, the branch, ownership, DLC appinfo, the opt-in DLC sets, selection and
/// one key per selected depot (a literal EResult 40 skips that depot), then the branch depot list.
/// Every network step goes through [`with_plan_build_retry`]; `cancel` is checked between steps.
/// Precondition: `lease` is held (the caller acquired it).
pub fn build_depot_refs(
    ctx: &InstallCtx,
    lease: &PlanLease,
    app_id: &str,
    opts: &PlanOpts,
    cancel: &CancelToken,
) -> Result<PlanResult, PlanError> {
    let numeric_app_id = cm_id(app_id)?;
    let mut order = AppinfoOrder::new();

    let appinfo = with_plan_build_retry(ctx, cancel, "fetchAppInfo", || {
        fetch_app_info(ctx, lease.lease_id, numeric_app_id, &mut order)
    })?;
    check_aborted(cancel)?;
    let name = match js::defined(js::prop(js::prop(Some(&appinfo), "common"), "name")) {
        Some(name) => js::to_string(Some(name)),
        None => opts.installdir.clone(),
    };
    let requested = match &opts.branch {
        Some(branch) => branch.clone(),
        None => {
            // `resolveSteamIdentity`: the Steam root only with an id, its `'` characters dropped.
            let steam_id64 = ctx.cm.persisted_steam_id64();
            let steam_root = steam_id64
                .as_ref()
                .and(opts.default_steam_path.as_ref())
                .map(|p| p.replace('\'', ""));
            beta::resolve_user_beta_key(
                app_id,
                &opts.target_steamapps_dir,
                steam_root.as_deref(),
                steam_id64.as_deref(),
            )
        }
    };
    let branch = beta::choose_install_branch(&appinfo, &requested, app_id);
    let buildid = js::defined(js::prop(
        js::prop(
            js::prop(js::prop(Some(&appinfo), "depots"), "branches"),
            &branch,
        ),
        "buildid",
    ))
    .map_or_else(String::new, |b| js::to_string(Some(b)));

    let owned = with_plan_build_retry(ctx, cancel, "getOwnedSets", || get_owned_sets(ctx, lease))?;
    check_aborted(cancel)?;
    let dlc_infos = with_plan_build_retry(ctx, cancel, "fetchDlcInfos", || {
        fetch_dlc_infos(ctx, lease.lease_id, &appinfo, &mut order)
    })?;
    check_aborted(cancel)?;

    // Quick 261120-tbr: an installed opt-in DLC depot keeps its DLC enabled; quick 261122-rgi: a
    // chosen set replaces that installed-derived one.
    let installed_ids = installed_depot_ids_of(opts);
    let installed_opt_in =
        select::opt_in_dlc_of_installed_depots(&appinfo, Some(&dlc_infos), &installed_ids);
    let enabled: Vec<String> = match &opts.chosen_opt_in_dlc {
        Some(chosen) => {
            let mut set: Vec<String> = Vec::new();
            for id in chosen {
                if !set.contains(id) {
                    set.push(id.clone());
                }
            }
            set
        }
        None => installed_opt_in.clone(),
    };
    if opts.chosen_opt_in_dlc.is_some() {
        let list = if enabled.is_empty() {
            "none".to_string()
        } else {
            enabled.join(",")
        };
        log::info!("buildDepotRefs: chosen opt-in DLC {list} for app {app_id}");
    } else if !enabled.is_empty() {
        log::info!(
            "buildDepotRefs: installed opt-in DLC {} enabled for app {app_id}",
            enabled.join(",")
        );
    }
    let mut opt_in_retired_depots = Vec::new();
    if opts.chosen_opt_in_dlc.is_some() {
        let dropped: BTreeSet<String> = installed_opt_in
            .iter()
            .filter(|id| !enabled.contains(id))
            .cloned()
            .collect();
        opt_in_retired_depots =
            select::opt_in_depots_of_dlc(&appinfo, Some(&dlc_infos), app_id, &dropped)
                .into_iter()
                .filter(|d| installed_ids.contains(&d.depot_id))
                .map(|d| DisabledOptInDepot {
                    depot_id: d.depot_id,
                    owner_app_id: d.owner_app_id,
                })
                .collect::<Vec<_>>();
        if !opt_in_retired_depots.is_empty() {
            log::info!(
                "buildDepotRefs: opt-in DLC {} switched off, retiring depot(s) {} for app {app_id}",
                dropped.iter().cloned().collect::<Vec<_>>().join(","),
                opt_in_retired_depots
                    .iter()
                    .map(|d| d.depot_id.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
    }
    let select_opts = SelectOpts {
        os: opts.os.clone(),
        arch: None,
        language: opts.language.clone(),
        branch: Some(branch.clone()),
        enabled_opt_in_dlc: (!enabled.is_empty()).then(|| enabled.iter().cloned().collect()),
    };
    let descriptors =
        select::select_all_depots(&appinfo, Some(&dlc_infos), &owned, &select_opts, app_id);

    let mut depots = Vec::new();
    let mut skipped_depots = Vec::new();
    for descriptor in descriptors {
        check_aborted(cancel)?;
        let label = format!("fetchDepotKey:{}", descriptor.id);
        let key = match with_plan_build_retry(ctx, cancel, &label, || {
            fetch_depot_key(
                ctx,
                lease.lease_id,
                &descriptor.id,
                &descriptor.owner_app_id,
            )
        }) {
            Ok(key) => key,
            // D-01: the literal 40 only. 15 (AccessDenied) and 17 (Banned) are account problems that
            // must not be downgraded to "skipped a depot".
            Err(e) if e.eresult == Some(ERESULT_BLOCKED) => {
                log::info!(
                    "buildDepotRefs: skipping depot {} (app {}) for appId {app_id} \u{2014} Steam refused the key/manifest with eresult=40 (Blocked); the install is continuing without it",
                    descriptor.id,
                    descriptor.owner_app_id
                );
                skipped_depots.push(descriptor.id.clone());
                continue;
            }
            Err(e) => return Err(e),
        };
        let appinfo_rank = order
            .depot_order(&descriptor.owner_app_id)
            .and_then(|o| o.iter().position(|id| *id == descriptor.id));
        depots.push(DepotRefEntry {
            depot_id: descriptor.id,
            gid: descriptor.manifest,
            key_hex: key,
            owner_app_id: descriptor.owner_app_id,
            appinfo_rank,
        });
    }

    throw_if_all_depots_skipped(app_id, depots.len(), &skipped_depots)?;
    let branch_list = select::collect_branch_depot_list(&appinfo, Some(&dlc_infos), &branch);
    Ok(PlanResult {
        app_id: app_id.to_string(),
        name,
        buildid,
        branch,
        depots,
        skipped_depots,
        opt_in_retired_depots,
        branch_list,
    })
}

/// `throwIfAllDepotsSkipped` (T-23.2-16): a plan whose every depot was blocked fails with EResult 40,
/// so the classifier picks the depotBlocked copy, instead of reporting an empty install as done.
fn throw_if_all_depots_skipped(
    app_id: &str,
    kept: usize,
    skipped: &[String],
) -> Result<(), PlanError> {
    if kept > 0 || skipped.is_empty() {
        return Ok(());
    }
    Err(PlanError {
        eresult: Some(ERESULT_BLOCKED),
        ..PlanError::error(format!(
            "buildDepotRefs: every selected depot for appId {app_id} was blocked by Steam (eresult=40) and had to be skipped: {}",
            skipped.join(", ")
        ))
    })
}

// ---------------------------------------------------------------------------------------------
// The bridge prescreen
// ---------------------------------------------------------------------------------------------

/// The two steam_api basenames the bridge prescreen looks for (D-51-06).
pub const STEAM_API_PATTERNS: [&str; 2] = ["steam_api.dll", "steam_api64.dll"];

/// `PrescreenResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prescreen {
    None,
    X86,
    X64,
    Both,
    /// Never screened: treated exactly like a title that was not screened (T-51-37).
    Unknown,
}

impl Prescreen {
    pub fn as_str(self) -> &'static str {
        match self {
            Prescreen::None => "none",
            Prescreen::X86 => "x86",
            Prescreen::X64 => "x64",
            Prescreen::Both => "both",
            Prescreen::Unknown => "unknown",
        }
    }
}

/// `basename(m.replace(/\\/g, '/')).toLowerCase()`.
fn match_basename(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

/// `prescreenBridgeDepots` / `prescreenBridgeDepotsRust` (D-51-06, D-02): a Windows plan over a
/// `prescreen` lease, then one `depot_manifest_summary` looking for the steam_api DLLs. Never fails:
/// every failure (a refused lease, a plan error, a summary error, a cancel) answers
/// [`Prescreen::Unknown`]. `new_id` names the summary job (`summary-<appId>-<id>`); production passes
/// [`crate::job::random_job_id`]. The lease is released on every exit.
pub fn prescreen_bridge_depots(
    ctx: &InstallCtx,
    app_id: &str,
    opts: &PlanOpts,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Prescreen {
    let mut held: Option<crate::install::LeaseGuard> = None;
    let out = (|| -> Result<Prescreen, PlanError> {
        assert_numeric_app_id(app_id)?;
        check_aborted(cancel)?;
        let acquired = ctx.cm.acquire("prescreen", Some(app_id));
        let lease = match (PlanLease::from_acquired(&acquired), &acquired) {
            (Some(lease), _) => lease,
            (None, Acquired::Refused { refusal }) => return Err(refused_error(app_id, refusal)),
            (None, Acquired::Granted { .. }) => return Err(PlanError::error("no lease")),
        };
        held = Some(crate::install::LeaseGuard::new(
            ctx.cm.clone(),
            lease.lease_id,
        ));
        let windows = PlanOpts {
            os: "windows".to_string(),
            ..opts.clone()
        };
        let refs = build_depot_refs(ctx, &lease, app_id, &windows, cancel)?;
        if refs.depots.is_empty() {
            return Ok(Prescreen::None);
        }
        let hosts = get_content_server_hosts(ctx, lease.lease_id, cm_id(app_id)?)?;
        check_aborted(cancel)?;
        // The crate routes its token requests under the request's jobId (73-12).
        let job_id = format!("summary-{app_id}-{}", new_id());
        let request = json!({
            "appId": app_id,
            "depots": crate::job::to_rust_depot_refs(&refs.depots, None),
            "hosts": crate::job::to_rust_hosts(&hosts),
            "patterns": STEAM_API_PATTERNS,
            "jobId": job_id,
        });
        let host = crate::host::InProcessJobHost::with_scope(
            job_id,
            lease.lease_id,
            app_id.to_string(),
            crate::host::CodeScope::from_request(&request, &refs.branch),
            ctx.cm.clone(),
            Box::new(|_| {}),
        );
        let res = ctx
            .jobs
            .run("depot_manifest_summary", &request, host.clone());
        host.finish();
        let res = res.map_err(PlanError::error)?;
        if let Some(error) = res.get("error") {
            log::warn!(
                "prescreenBridgeDepots: appId {app_id} summary failed ({}), treating as 'unknown'",
                js::to_string(error.get("kind"))
            );
            return Ok(Prescreen::Unknown);
        }
        let skipped: Vec<String> = res
            .get("skippedDepots")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|d| js::to_string(Some(d)))
            .collect();
        if !skipped.is_empty() {
            log::info!(
                "prescreenBridgeDepots: appId {app_id} skipped depot(s) Steam blocked (eresult=40): {}",
                skipped.join(",")
            );
        }
        let (mut x86, mut x64) = (false, false);
        for depot in res
            .get("depots")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for m in depot
                .get("matches")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                match match_basename(m.as_str().unwrap_or_default()).as_str() {
                    "steam_api.dll" => x86 = true,
                    "steam_api64.dll" => x64 = true,
                    _ => {}
                }
            }
        }
        Ok(match (x86, x64) {
            (true, true) => Prescreen::Both,
            (false, true) => Prescreen::X64,
            (true, false) => Prescreen::X86,
            (false, false) => Prescreen::None,
        })
    })();
    drop(held);
    let result = out.unwrap_or_else(|e| {
        log::warn!(
            "prescreenBridgeDepots: appId {app_id} failed, treating as 'unknown' (install proceeds): {}",
            e.message
        );
        Prescreen::Unknown
    });
    log::info!(
        "prescreenBridgeDepots: appId {app_id} result={}",
        result.as_str()
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_match_is_read_by_its_lowercased_basename() {
        assert_eq!(match_basename("bin\\Steam_API64.dll"), "steam_api64.dll");
        assert_eq!(match_basename("steam_api.dll"), "steam_api.dll");
        assert_eq!(match_basename("a/b/"), "b");
    }

    #[test]
    fn a_depot_ref_debug_never_prints_its_key() {
        let entry = DepotRefEntry {
            depot_id: "101".into(),
            gid: "9000".into(),
            key_hex: "fa4e00000000000000000000000000000000000000000000000000000000beef".into(),
            owner_app_id: "100".into(),
            appinfo_rank: Some(0),
        };
        let dbg = format!("{entry:?}");
        assert!(dbg.contains("<redacted>"));
        assert!(!dbg.contains("beef"));
        let plan = PlanResult {
            app_id: "100".into(),
            name: "x".into(),
            buildid: "1".into(),
            branch: "public".into(),
            depots: vec![entry],
            skipped_depots: vec![],
            opt_in_retired_depots: vec![],
            branch_list: BranchDepotList {
                branch_depot_ids: vec![],
                fetched_dlc_app_ids: vec![],
                branch_depot_list_complete: true,
            },
        };
        assert!(!format!("{plan:?}").contains("beef"));
    }

    #[test]
    fn a_cancel_runs_each_live_listener_once_and_a_dropped_one_never() {
        let token = CancelToken::new();
        let hits = Arc::new(AtomicU64::new(0));
        let h = hits.clone();
        let _kept = token.on_cancel(move || {
            h.fetch_add(1, Ordering::SeqCst);
        });
        let h = hits.clone();
        drop(token.on_cancel(move || {
            h.fetch_add(10, Ordering::SeqCst);
        }));
        token.cancel();
        token.cancel();
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        let h = hits.clone();
        let _late = token.on_cancel(move || {
            h.fetch_add(100, Ordering::SeqCst);
        });
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn only_a_retryable_failure_is_retried() {
        assert!(PlanError::error("steamcm x failed: network").retryable());
        assert!(!PlanError::timed_out("x", 1).retryable());
        for e in [8, 9, 15, 17, 40, 42, 43] {
            let err = PlanError {
                eresult: Some(e),
                ..PlanError::error("x")
            };
            assert!(!err.retryable(), "eresult {e}");
        }
        let err = PlanError {
            eresult: Some(2),
            ..PlanError::error("x")
        };
        assert!(err.retryable());
    }

    #[test]
    fn an_unreadable_licence_list_is_not_retried() {
        let err = licences_unreadable();
        assert!(err.not_retryable);
        assert!(!err.retryable());
        assert_eq!(err.threw, "Error");
        assert_eq!(
            err.message,
            "downloadSteamDepots: the Steam licence list could not be read"
        );
        // Every other constructor still retries.
        assert!(!PlanError::error("x").not_retryable);
        assert!(!PlanError::aborted().not_retryable);
        assert!(!PlanError::timed_out("x", 1).not_retryable);
    }

    #[test]
    fn a_typed_steamcm_timeout_fails_fast_and_other_typed_failures_retry() {
        let bound = ("label", STEAM_PICS_TIMEOUT_MS);
        let timed_out = cm_result(
            "steamcm_depot_key",
            Ok(json!({ "ok": false, "kind": "timeout" })),
            bound,
        )
        .expect_err("a typed failure");
        assert!(timed_out.timeout, "{timed_out:?}");
        assert!(!timed_out.retryable());
        assert_eq!(
            timed_out.message,
            "steamcm steamcm_depot_key failed: timeout"
        );
        let network = cm_result(
            "steamcm_depot_key",
            Ok(json!({ "ok": false, "kind": "network" })),
            bound,
        )
        .expect_err("a typed failure");
        assert!(network.retryable());
        let bounded = cm_result("steamcm_depot_key", Err(TIMEOUT.to_string()), bound)
            .expect_err("the bound's timeout");
        assert!(!bounded.retryable());
        assert_eq!(bounded.message, "label timed out after 25000ms");
    }
}
