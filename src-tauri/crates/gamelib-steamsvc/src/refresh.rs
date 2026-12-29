//! The Refresh (Phase 90, STM-02, SC1, P-02): a port of `library/refresh.ts` and `library/rustRefresh.ts`,
//! replayed against `tests/fixtures/golden/refresh`.
//!
//! One call runs the whole Refresh in Rust. It consumes the one-shot logon grant as its first statement
//! (Pitfall 2), leases a CM session through [`SessionPolicy`], emits `steamSyncStatus` in the TypeScript order
//! (but `syncing` at most once per Refresh: the TypeScript repeated it when a Mac Steam attempt fell back to the CM
//! path, quick 261206-kqw), asks the CM for the owned library ([`CmPort::refresh`]), applies the answer (the library through [`OwnerPort`],
//! then the `steam_metadata` entries through [`apply_metadata_updates`], then [`forget_removed_metadata`] for the apps
//! the answer proves gone), repairs the bridge launch targets on the CM
//! path ([`BridgeBackfill`], P-03) and answers `{exec}`. Every ending answers that, with `exec` an object (quick
//! 261205-402).
//!
//! D-17: this module is a caller, never a writer. Every library write goes through [`OwnerPort`] (`apply_refresh`,
//! `reconcile`) and every `steam_metadata` write through [`apply_metadata_updates`] and
//! [`forget_removed_metadata`].
//!
//! P-03: the bridge launch-target backfill runs here, on the CM path only (95-11, todo
//! `2026-12-02-steam-bridge-launch-target-backfill-runs-after-refresh-apply`). After the library and metadata apply
//! and before the terminal `idle` frame, the Refresh hands the bridge app ids it computed to [`BridgeBackfill`] on
//! the lease it already holds, so the target lands in the same Refresh and the Refresh's own `steam_metadata` update
//! for that app is applied, not stale-skipped (the TypeScript ran the backfill before the apply). The backfill is a
//! port the shell implements over `gamelib-steambridge`, which sits above this crate. It never fails the Refresh. The
//! Mac Steam path holds no lease and runs none; a missing target is resolved at launch.
//!
//! P-04, P-08: the roots and the in-flight set arrive as the call's arguments, and the platform facts and the
//! `GAMELIB_STEAM_MAC_PATH` flag arrive in [`RefreshHost`]. This module reads no environment variable.
//!
//! D-19: a Refresh holds a `Shutdown` registrant for its whole run, and stops at the next await on the shutdown
//! token (the long one is the CM call, up to 150 s). It spawns nothing: the Mac Steam helper is run by
//! `gamelib-steamcm`'s own path.
//!
//! Logging: counts and fixed words only. No app id, name, path or token is written to a log line.

use std::collections::HashSet;
use std::sync::Arc;

use gamelib_core::shutdown::Shutdown;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileMode};
use gamelib_steamlib::refresh::RefreshInput;
use gamelib_steampoll::acf_state::PollRoots;
use gamelib_store::host::Store;
use gamelib_store::json::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ports::{BridgeBackfill, Clock, CmPort, Emitter, OwnerPort};
use crate::refresh_inputs::{
    apply_metadata_updates, bridge_allowlist_seed_ids, build_refresh_inputs,
    forget_removed_metadata, snapshot_metadata, InputHost, InputsError, RefreshArgsBody,
    RefreshRoots,
};
use crate::session::{AcquireRefusal, AcquireReply, LeaseGrant, SessionPolicy};
use crate::trigger::{AuthTriggerState, RefreshLogonGrant};

/// The registrant a Refresh in flight holds.
const REGISTRANT: &str = "steam-refresh";

/// How long a Refresh cut by shutdown keeps its lease for the bridge backfill's worker to stop (WR-02). The worker
/// checks the shutdown token between its PICS read and each record write, so it ends well inside this; the exit's
/// drain budget is 3.5 s, and this leaves most of it to the other drains.
const BACKFILL_CANCEL_GRACE: std::time::Duration = std::time::Duration::from_millis(1500);

/// The reason an explicit or inferred Refresh leases under.
const USER_REFRESH: &str = "user-refresh";

/// The `steamSyncStatus` channel the renderer's sync indicator listens on.
const STATUS_CHANNEL: &str = "steamSyncStatus";

/// What the shim sends: the roots (P-04) and the native installs running now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RefreshCall {
    pub roots: RefreshRoots,
    #[serde(default)]
    pub in_flight: Vec<String>,
}

/// What the host contributes: the platform facts, the Mac Steam flag (P-08), the bundled helper and the
/// known-fix context. The shell builds it; the crate never resolves any of it.
#[derive(Clone)]
pub struct RefreshHost {
    pub is_mac: bool,
    /// Confirmed Apple silicon (the known-fix Mac32 list is read only there).
    pub apple_silicon: bool,
    /// `GAMELIB_STEAM_MAC_PATH` is not `off`, read by the shell.
    pub mac_path_enabled: bool,
    /// The bundled bridge helper (T-90-39): the shell's constant, never a caller's argument. `None` means there is
    /// no helper to run, so the Mac Steam source is not attempted.
    pub helper_path: Option<String>,
    pub known_fix: Arc<KnownFixCtx>,
}

impl RefreshHost {
    fn input_host(&self) -> InputHost {
        InputHost {
            known_fix: Arc::clone(&self.known_fix),
            apple_silicon: self.apple_silicon,
            is_mac: self.is_mac,
        }
    }
}

/// The TypeScript `ExecResult` a Refresh answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExecResult {
    pub stdout: String,
    pub stderr: String,
}

impl ExecResult {
    /// The reason word of a Refresh that did not sync: the text before the first `": "` of `stderr`, or the whole
    /// `stderr` when it holds none. `None` for a Refresh that synced (an empty `stderr`).
    pub fn reason(&self) -> Option<&str> {
        if self.stderr.is_empty() {
            return None;
        }
        Some(
            self.stderr
                .split_once(": ")
                .map_or(self.stderr.as_str(), |(word, _)| word),
        )
    }

    /// The answer of a Refresh that did not sync: an empty `stdout` and `word`, or `word: detail` when there is a
    /// detail.
    fn not_synced(word: &str, detail: Option<String>) -> ExecResult {
        let stderr = match detail {
            Some(detail) if !detail.is_empty() => format!("{word}: {detail}"),
            _ => word.to_string(),
        };
        ExecResult {
            stdout: String::new(),
            stderr,
        }
    }
}

/// What the shim receives: `{exec}`, and `exec` is always an object (quick 261205-402). A Refresh that
/// synced answers `N games synced` and an empty `stderr`. Any other ending answers an empty `stdout` and its reason
/// word in `stderr`, alone or as `word: detail`: `deferred`, `client-not-ready`, `logon-rejected`,
/// `owned-apps-failed` or `sync-failed`. The word is the `reason` of the `failed` `steamSyncStatus` frame the ending
/// emitted, or `deferred` when it emitted only `idle`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshOutcome {
    pub exec: ExecResult,
}

/// Builds the arguments of one `steamcm_refresh` call. Production uses [`build_refresh_inputs`]; a test replaces
/// it to fail the read (an unreadable manifest is a transient fault the TypeScript scripted, which a file read
/// here cannot repeat on demand).
pub type InputsFn = Arc<
    dyn Fn(
            &RefreshRoots,
            Json,
            Vec<Json>,
            &InputHost,
        ) -> Result<(RefreshArgsBody, Vec<String>), InputsError>
        + Send
        + Sync,
>;

/// Everything a Refresh calls. Share one instance; the session policy and the auth trigger are the ones every
/// other path (install, redeem, sign-in) shares.
pub struct RefreshDeps {
    pub policy: Arc<SessionPolicy>,
    pub trigger: Arc<AuthTriggerState>,
    pub cm: Arc<dyn CmPort>,
    pub owner: Arc<dyn OwnerPort>,
    pub emitter: Arc<dyn Emitter>,
    /// The bridge launch-target backfill the CM path runs after the apply (P-03); the shell implements it.
    pub backfill: Arc<dyn BridgeBackfill>,
    /// The `steam_metadata` cache store.
    pub metadata: Arc<Store>,
    pub clock: Arc<dyn Clock>,
    /// The shutdown handle a run registers with and watches; the shell passes `gamelib_core::shutdown::global()`.
    pub shutdown: Shutdown,
    pub host: RefreshHost,
    inputs: InputsFn,
}

impl RefreshDeps {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        policy: Arc<SessionPolicy>,
        trigger: Arc<AuthTriggerState>,
        cm: Arc<dyn CmPort>,
        owner: Arc<dyn OwnerPort>,
        emitter: Arc<dyn Emitter>,
        backfill: Arc<dyn BridgeBackfill>,
        metadata: Arc<Store>,
        clock: Arc<dyn Clock>,
        shutdown: Shutdown,
        host: RefreshHost,
    ) -> RefreshDeps {
        RefreshDeps {
            policy,
            trigger,
            cm,
            owner,
            emitter,
            backfill,
            metadata,
            clock,
            shutdown,
            host,
            inputs: Arc::new(|roots, metadata, previous, host| {
                build_refresh_inputs(roots, metadata, previous, host)
            }),
        }
    }

    /// Replaces the inputs builder (a test seam, see [`InputsFn`]).
    pub fn with_inputs_builder(mut self, inputs: InputsFn) -> RefreshDeps {
        self.inputs = inputs;
        self
    }
}

/// The inputs of one Refresh, read once by the first attempt that reaches the read, and what the apply compares
/// against afterwards.
struct Built {
    /// The `steamcm_refresh` wire object without its `source`.
    args: Value,
    bridge_app_ids: Vec<String>,
    /// The `steam_metadata` copy taken before the call.
    sent: Json,
}

/// What a Mac Steam attempt that fell back leaves for the CM path (quick 261206-kqw): the work it already did, so
/// the CM attempt does not do it again. Threaded explicitly from [`Run::mac_source`] to [`Run::sync_cm`], never held
/// on [`Run`]: the shell awaits this future on tokio, and a plain value keeps it `Send`.
///
/// Reusing the inputs is safe because every consumer already tolerates inputs older than the apply, however much
/// older. The `steam_metadata` snapshot feeds only the CM arguments and the compare-and-set, which skips every entry
/// a concurrent writer changed, so an older snapshot lets a writer win more often and overwrites nothing newer. The
/// owner's merge never writes an install, resume or `mac_arch` key onto an entry it holds. The extra age is one Mac
/// attempt (the helper is bounded at 30 s) plus the logon, against a CM call that already ages the inputs by up to
/// 150 s. When the Mac attempt's own read failed there is nothing to reuse, and the CM attempt reads afresh.
#[derive(Default)]
struct Carry {
    /// `steamSyncStatus` `syncing` is already out, so the CM attempt does not emit it again.
    syncing: bool,
    /// The inputs the Mac attempt read, or `None` when it never read them or its read failed.
    built: Option<Built>,
}

/// A Mac Steam attempt that did not finish: why, and the inputs it had read by then.
struct MacFallback {
    reason: String,
    built: Option<Built>,
}

/// How the Mac Steam gate ended.
enum MacSource {
    /// A finished Refresh.
    Finished(RefreshOutcome),
    /// Continue down the CM path, with what the Mac attempt did.
    Fallback(Carry),
}

/// What a CM call came back as.
enum CmCall {
    Reply(Value),
    Transport(String),
    Stopped,
}

/// Which reconcile runs: the two a Refresh takes, and the shell's window-focus (98.2-17) and boot passes.
pub enum ReconcileKind {
    Boot,
    Focus,
    RestoreLocal,
    AfterRefresh(Vec<String>),
}

/// `refresh(deps)`: one Refresh, start to finish. Every ending is an answer, so there is no `Err`: a deferral, a
/// refusal, a failed read and a failed apply each answer an exec object with the reason word in `stderr`. The
/// TypeScript answered `null` on a refusal or deferral and rejected on an apply failure; quick 261205-402 made it one
/// shape ([`RefreshOutcome`]).
pub async fn refresh(svc: &RefreshDeps, call: RefreshCall) -> RefreshOutcome {
    // The first statement of the run, before any await: a grant armed by the dispatch that triggered THIS call
    // is consumed by this call and by no other (Pitfall 2).
    let grant = svc.trigger.consume_grant();
    let _registrant = svc.shutdown.register(REGISTRANT);
    Run { svc, call: &call }.go(grant).await
}

struct Run<'a> {
    svc: &'a RefreshDeps,
    call: &'a RefreshCall,
}

impl Run<'_> {
    async fn go(&self, grant: Option<RefreshLogonGrant>) -> RefreshOutcome {
        // No grant: reuse a session that is already open, or defer. A Refresh nobody asked for never logs on.
        let Some(grant) = grant else {
            return match self.svc.policy.acquire_open(USER_REFRESH).await {
                Some(lease) => self.with_lease(lease, Carry::default()).await,
                None => self.deferred().await,
            };
        };
        // D-14: the running Mac Steam client's own owned set first. No lease and no logon, so it cannot sign
        // Friends out. No grant means no attempt.
        let carry = match self.mac_source().await {
            MacSource::Finished(outcome) => return outcome,
            MacSource::Fallback(carry) => carry,
        };
        // An inferred store-exit refresh acquires as a plain 'user-refresh' (quick 261114-aqa).
        let reason = match grant {
            RefreshLogonGrant::StoreExit => USER_REFRESH,
            other => other.as_str(),
        };
        match self.svc.policy.acquire(reason).await {
            AcquireReply::Granted(lease) => self.with_lease(lease, carry).await,
            AcquireReply::Refused(refusal) => self.refused(refusal).await,
        }
    }

    /// Exit path 0: nothing to sync against. The cached library is already on screen, so `idle` clears a stale
    /// `syncing`, after the local library is restored.
    async fn deferred(&self) -> RefreshOutcome {
        log::info!(
            "Steam: library refresh deferred - no explicit Refresh and no open Steam session, showing the cached library with no CM logon (trigger={})",
            self.svc.trigger.current_label()
        );
        self.reconcile(ReconcileKind::RestoreLocal).await;
        self.status(json!({ "status": "idle" }));
        done(ExecResult::not_synced("deferred", None))
    }

    /// Exit path 1: the acquire gave no lease. A terminal CM rejection is named; "not ready" is not one condition.
    async fn refused(&self, refusal: AcquireRefusal) -> RefreshOutcome {
        let rejected = refusal == AcquireRefusal::LogonRejected;
        match rejected.then(|| self.svc.policy.logon_failure()).flatten() {
            Some(failure) => log::warn!(
                "Steam rejected the stored-credential logon ({}), skipping library refresh",
                failure.message
            ),
            None => log::warn!(
                "Steam client not ready ({}), skipping library refresh",
                refusal.as_str()
            ),
        }
        // UAT 23: a signed-out boot showed no Steam games because the backend map stayed empty here.
        self.reconcile(ReconcileKind::RestoreLocal).await;
        let exec = self.failed(
            if rejected {
                "logon-rejected"
            } else {
                "client-not-ready"
            },
            None,
        );
        done(exec)
    }

    /// `tryMacSteamRefresh`'s gate and its fallback. [`MacSource::Finished`] is a finished Refresh;
    /// [`MacSource::Fallback`] means continue down the CM path, and its [`Carry`] says what the Mac attempt already
    /// did. The three gates that never start an attempt (not a Mac or the path is off, no helper, no persisted
    /// SteamID) carry nothing; any fallback out of [`Run::try_mac`] carries that `syncing` went out. An apply
    /// failure is a finished Refresh answering `sync-failed`, not a fallback: Mac Steam's owned set arrived and the
    /// write failed, and the CM path would fail on the same write after paying for a signed-in logon.
    async fn mac_source(&self) -> MacSource {
        let host = &self.svc.host;
        if !(host.is_mac && host.mac_path_enabled) {
            return MacSource::Fallback(Carry::default());
        }
        let Some(helper) = host.helper_path.as_deref() else {
            return MacSource::Fallback(Carry::default());
        };
        let Some(steam_id) = self.svc.policy.persisted_steam_id64() else {
            return MacSource::Fallback(Carry::default());
        };
        match self.try_mac(helper, &steam_id).await {
            Ok(exec) => MacSource::Finished(done(exec)),
            Err(fallback) => {
                log::info!(
                    "Steam Refresh: Mac Steam path unavailable ({}), using CM",
                    fallback.reason
                );
                MacSource::Fallback(Carry {
                    syncing: true,
                    built: fallback.built,
                })
            }
        }
    }

    /// One Refresh from the running Mac Steam client. `Ok(exec)` is a finished Refresh (synced, stopped, or
    /// `sync-failed` after an apply failure), `Err` is a fallback. Its first statement emits `syncing`, so every
    /// fallback has already sent it and the CM attempt must not. A fallback after a successful read hands back the
    /// inputs it read, so the CM attempt does not read them again (quick 261206-kqw).
    /// The bridge backfill the CM path runs is not run here: it needs a token-bearing PICS read on a signed-in
    /// lease and this path holds none, so a missing target is resolved at launch instead.
    async fn try_mac(
        &self,
        helper_path: &str,
        steam_id: &str,
    ) -> Result<ExecResult, Box<MacFallback>> {
        self.status(json!({ "status": "syncing" }));
        let built = match self.build_inputs() {
            Ok(built) => built,
            Err(err) => {
                return Err(Box::new(MacFallback {
                    reason: format!("inputs: {err}"),
                    built: None,
                }))
            }
        };
        let fallback = |reason: String, built: Built| {
            Box::new(MacFallback {
                reason,
                built: Some(built),
            })
        };
        let mut args = built.args.clone();
        args["source"] =
            json!({ "kind": "macSteam", "helperPath": helper_path, "steamId": steam_id });
        let reply = match self.call_cm(args).await {
            CmCall::Reply(reply) => reply,
            CmCall::Stopped => return Ok(self.stopped()),
            CmCall::Transport(err) => return Err(fallback(format!("transport: {err}"), built)),
        };
        if reply["ok"].as_bool() != Some(true) {
            let kind = reply["kind"].as_str().unwrap_or("unknown");
            let reason = if kind == "macFallback" {
                reply["reason"].as_str().unwrap_or(kind)
            } else {
                kind
            };
            return Err(fallback(reason.to_string(), built));
        }
        let result = &reply["result"];
        log_summary(result);
        // Mac Steam's answer covers all that the account holds, family-shared apps too.
        if let Err(err) = self.apply_result(&built.sent, result, true).await {
            return Ok(self.sync_failed(err));
        }
        log::info!(
            "Steam Refresh: Mac Steam path ok games={} demos={} (no CM logon)",
            count_of(&result["ownedCount"]),
            count_of(&result["demoCount"])
        );
        Ok(self.finish_ok())
    }

    /// Runs the Refresh on `lease` and lets it go, whatever the outcome (the TypeScript `finally`).
    async fn with_lease(&self, lease: LeaseGrant, carry: Carry) -> RefreshOutcome {
        let result = self.sync_cm(&lease, carry).await;
        self.svc.policy.release(lease.lease_id).await;
        result
    }

    async fn sync_cm(&self, lease: &LeaseGrant, carry: Carry) -> RefreshOutcome {
        if lease.steam_id.is_empty() {
            log::warn!("Steam client not ready (no steamID), skipping library refresh");
            self.reconcile(ReconcileKind::RestoreLocal).await;
            return done(self.failed("client-not-ready", None));
        }
        // 34.15 D-06/D-07: 'syncing' only once a usable lease exists, or it went out earlier, when the Mac Steam
        // attempt began. One per Refresh (quick 261206-kqw).
        if !carry.syncing {
            self.status(json!({ "status": "syncing" }));
        }
        // The inputs the Mac attempt read, or a read of its own when it left none (quick 261206-kqw).
        let built = match carry.built {
            Some(built) => built,
            None => match self.build_inputs() {
                Ok(built) => built,
                Err(err) => return done(self.sync_failed(err)),
            },
        };
        let mut args = built.args.clone();
        args["source"] =
            json!({ "kind": "cm", "leaseId": lease.lease_id, "steamId": lease.steam_id });
        let reply = match self.call_cm(args).await {
            CmCall::Reply(reply) => reply,
            CmCall::Stopped => return done(self.stopped()),
            CmCall::Transport(err) => {
                log::error!("Steam Refresh transport failed: {err}");
                let exec = self.fail_owned(err).await;
                return done(exec);
            }
        };
        if reply["ok"].as_bool() != Some(true) {
            let kind = reply["kind"].as_str().unwrap_or("unknown");
            log::error!("Steam Refresh failed: {kind}");
            let exec = self.fail_owned(kind.to_string()).await;
            return done(exec);
        }
        let result = &reply["result"];
        log_summary(result);
        // Where the Mac Steam path is on, the CM session is its fallback: the answer may lack family-shared
        // apps that Mac Steam lists, so it proves nothing gone. Elsewhere it is the only source.
        let may_forget = !(self.svc.host.is_mac && self.svc.host.mac_path_enabled);
        if let Err(err) = self.apply_result(&built.sent, result, may_forget).await {
            return done(self.sync_failed(err));
        }
        // P-03: the launch targets of the bridge titles this Refresh found without one, after the apply (so the
        // Refresh's own update for that app is applied, not stale-skipped) and before the terminal `idle`.
        self.backfill_bridge(lease, built.bridge_app_ids).await;
        done(self.finish_ok())
    }

    /// The bridge launch-target backfill (P-03) over the lease this Refresh holds: one bulk PICS read and a
    /// `.bridge` sub-record write per recorded target, all inside the port. Never fails the Refresh: the port's
    /// failure answers 0. The count goes to the log only.
    ///
    /// Shutdown (D-19, WR-02): the Refresh stops WAITING for a slow read, but it does not drop the backfill. The
    /// port's worker is a blocking thread that keeps using this lease until it sees the token, and a dropped
    /// future cannot stop it, so dropping it here would let [`Self::with_lease`] release the lease under a worker
    /// that is still reading PICS with it. Instead the same future is polled for up to
    /// [`BACKFILL_CANCEL_GRACE`] more, which the worker meets by stopping at the token, and the lease goes back
    /// only after that. A worker that does not stop in the grace is abandoned: it holds its own shutdown
    /// registrant, so the exit names it, and the lease goes back anyway (bounded, never an exit that waits on it).
    async fn backfill_bridge(&self, lease: &LeaseGrant, app_ids: Vec<String>) {
        if app_ids.is_empty() {
            return;
        }
        let token = self.svc.shutdown.token();
        if token.is_cancelled() {
            return;
        }
        let mut work = self.svc.backfill.backfill(lease.lease_id, app_ids);
        tokio::select! {
            biased;
            _ = token.cancelled() => {
                log::warn!("Steam Refresh: the bridge launch-target backfill was stopped by shutdown");
                match tokio::time::timeout(BACKFILL_CANCEL_GRACE, &mut work).await {
                    Ok(recorded) => log::info!(
                        "Steam Refresh: bridge launch-target backfill ended at shutdown recorded={recorded}"
                    ),
                    Err(_) => log::warn!(
                        "Steam Refresh: the bridge launch-target backfill did not stop in time; the lease goes back"
                    ),
                }
            }
            recorded = &mut work => {
                log::info!("Steam Refresh: bridge launch-target backfill recorded={recorded}");
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // The pieces
    // -----------------------------------------------------------------------------------------

    fn status(&self, body: Value) {
        self.svc.emitter.emit(STATUS_CHANNEL, vec![body]);
    }

    /// A Refresh that did not sync: emits the `failed` frame with `reason` and answers `reason` (with `detail`, when
    /// there is one) in `stderr`. One argument feeds both, so the frame and the answer cannot name different words.
    fn failed(&self, reason: &'static str, detail: Option<String>) -> ExecResult {
        self.status(json!({ "status": "failed", "reason": reason }));
        ExecResult::not_synced(reason, detail)
    }

    /// `buildRustRefreshInputs`: the metadata copy, the owner's library and the roots, assembled in Rust (P-04).
    fn build_inputs(&self) -> Result<Built, String> {
        let sent = snapshot_metadata(&self.svc.metadata);
        let previous = self.svc.owner.games();
        let (body, bridge_app_ids) = (self.svc.inputs)(
            &self.call.roots,
            sent.clone(),
            previous,
            &self.svc.host.input_host(),
        )
        .map_err(|err| err.to_string())?;
        let args = serde_json::to_value(&body)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| "the Refresh inputs could not be encoded".to_string())?;
        Ok(Built {
            args,
            bridge_app_ids,
            sent,
        })
    }

    /// The CM call, stopped at the shutdown token: a Refresh may wait up to 150 s on the network and must not hold
    /// the exit (D-19).
    async fn call_cm(&self, args: Value) -> CmCall {
        let token = self.svc.shutdown.token();
        if token.is_cancelled() {
            return CmCall::Stopped;
        }
        tokio::select! {
            biased;
            _ = token.cancelled() => CmCall::Stopped,
            reply = self.svc.cm.refresh(args) => match reply {
                Ok(reply) => CmCall::Reply(reply),
                Err(err) => CmCall::Transport(err),
            },
        }
    }

    /// The apply (D-10): the library through the owner, then the `steam_metadata` entries under the
    /// compare-and-set, then the drop of the metadata of apps that went, then one reconcile over the appIds
    /// the owner did not hold.
    ///
    /// The library goes first so that a refused apply leaves `steam_metadata` as it was (quick 261204-nnh): the
    /// owner's refusal returns before any metadata entry is written, so one Refresh never leaves new metadata over
    /// an old library. The TypeScript wrote the metadata first; that difference is the
    /// `refresh--apply-throws-sync-failed` delta in `tests/fixtures/golden/refresh/deltas.json`. The owner's apply
    /// reads no `steam_metadata`, so moving the write after it changes none of its inputs.
    ///
    /// The metadata goes in before the reconcile because the reconcile reads it: the owner's
    /// `is_bridge_authoritative` looks up each app's `steam_metadata` entry, and it must see this Refresh's.
    ///
    /// The drop (quick 261229-c3h): an app loses its metadata only when the owner removed it AND the result's
    /// `goneAppIds` names it, and `may_forget` says this answer's source can prove that. Leaving the library is
    /// not proof: an incomplete answer leaves apps out too. An app that is installed, being installed or that
    /// holds a choice of the user's keeps its entry ([`forget_removed_metadata`]).
    ///
    /// An `Err` is the owner's refusal, or a reply with no games (which would otherwise replace the library with
    /// nothing).
    async fn apply_result(
        &self,
        sent: &Json,
        result: &Value,
        may_forget: bool,
    ) -> Result<(), String> {
        let Some(games) = result.get("games").and_then(Value::as_array) else {
            return Err("the Refresh reply holds no games".to_string());
        };
        let reply = self.svc.owner.apply_refresh(RefreshInput {
            entries: games.iter().cloned().map(Json::from).collect(),
            synced_at_ms: self.svc.clock.now_ms(),
        })?;
        let updates = Json::from(
            result
                .get("metadataUpdates")
                .cloned()
                .unwrap_or(Value::Null),
        );
        apply_metadata_updates(&self.svc.metadata, &*self.svc.clock, sent, &updates);
        let gone: HashSet<&str> = result
            .get("goneAppIds")
            .and_then(Value::as_array)
            .filter(|_| may_forget)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let forgotten: Vec<String> = reply
            .removed
            .iter()
            .filter(|id| gone.contains(id.as_str()))
            .cloned()
            .collect();
        if !forgotten.is_empty() {
            let keep = self
                .call
                .in_flight
                .iter()
                .chain(&reply.removed_in_use)
                .cloned()
                .collect();
            forget_removed_metadata(&self.svc.metadata, sent, &forgotten, &keep);
        }
        if !reply.needs_reconcile.is_empty() {
            self.reconcile(ReconcileKind::AfterRefresh(reply.needs_reconcile))
                .await;
        }
        Ok(())
    }

    /// The end of a Refresh that worked: the count, `idle`, and the `ExecResult`.
    fn finish_ok(&self) -> ExecResult {
        let games = self.svc.owner.game_ids().len();
        log::info!("Steam library sync complete: {games} games");
        self.status(json!({ "status": "idle" }));
        ExecResult {
            stdout: format!("{games} games synced"),
            stderr: String::new(),
        }
    }

    /// `failOwned`: a Refresh that could not read the owned set. Restores the local library first, so a signed-out
    /// or offline boot still shows what is installed.
    async fn fail_owned(&self, detail: String) -> ExecResult {
        self.reconcile(ReconcileKind::RestoreLocal).await;
        self.failed("owned-apps-failed", Some(detail))
    }

    /// The shutdown token ended the run: say so and leave, with no further work (a reconcile is exit work). It
    /// answers `owned-apps-failed: shutting-down`, the word its frame names (quick 261205-402).
    fn stopped(&self) -> ExecResult {
        log::warn!("Steam Refresh: stopped by shutdown");
        self.failed("owned-apps-failed", Some("shutting-down".to_string()))
    }

    /// `syncFailed`: the apply (or the inputs) failed. The Refresh still answers, with `sync-failed: <detail>` in
    /// `stderr` (quick 261205-402); the TypeScript rejected here.
    fn sync_failed(&self, err: String) -> ExecResult {
        log::error!("Steam library sync failed during hydration: {err}");
        self.failed("sync-failed", Some(err))
    }

    // -----------------------------------------------------------------------------------------
    // Reconcile
    // -----------------------------------------------------------------------------------------

    /// `reconcileInstallState` / the after-refresh pass: the owner's reconcile for each call [`reconcile_inputs`]
    /// names.
    async fn reconcile(&self, kind: ReconcileKind) {
        let mut flipped = Vec::new();
        let inputs = reconcile_inputs(
            kind,
            &self.call.roots,
            &self.call.in_flight,
            || self.svc.owner.game_ids(),
            self.svc.host.is_mac,
        );
        for input in inputs {
            flipped.extend(self.svc.owner.reconcile(input).await.flipped_native);
        }
        // `verifyFlippedNative`: the arch check for the native installs the diff just found, on macOS only.
        if self.svc.host.is_mac && !flipped.is_empty() {
            self.svc.owner.verify_flipped_native(flipped).await;
        }
    }
}

/// The calls one reconcile takes (`reconcileCalls`). One bridge root is one bottle, and a bridge title lives in its own
/// bottle, so the titles are grouped by the bridge root they resolve to and each call names only the titles its root
/// can hold. Without a bridge bottle (the usual case, and every non-Mac host) that is one call. With several, the call
/// that carries the mode's own work takes the first group and an `afterRefresh` call takes each other. `library_ids`
/// is read for every kind but `AfterRefresh`, which carries its own list.
pub fn reconcile_inputs(
    kind: ReconcileKind,
    roots: &RefreshRoots,
    in_flight: &[String],
    library_ids: impl FnOnce() -> Vec<String>,
    is_mac: bool,
) -> Vec<ReconcileInput> {
    let (after_refresh, listed, own_mode) = match kind {
        ReconcileKind::AfterRefresh(ids) => (true, ids, None),
        ReconcileKind::RestoreLocal => (false, library_ids(), Some(ReconcileMode::RestoreLocal)),
        ReconcileKind::Focus => (false, library_ids(), Some(ReconcileMode::Focus)),
        ReconcileKind::Boot => (false, library_ids(), Some(ReconcileMode::Boot)),
    };
    let targets = listed
        .into_iter()
        .filter(|id| id.len() <= 10 && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
    let bottle = if is_mac {
        roots.bottle_steamapps_root.clone()
    } else {
        None
    };
    let bridge_ready = is_mac && !roots.bridge_bottles.is_empty();
    let mut groups: Vec<(Option<String>, Vec<String>)> = Vec::new();
    for id in targets {
        let root = if bridge_ready {
            roots
                .bridge_root_by_app
                .as_ref()
                .and_then(|owners| owners.get(&id))
                .cloned()
                .flatten()
        } else {
            None
        };
        match groups.iter_mut().find(|(group, _)| *group == root) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((root, vec![id])),
        }
    }
    if groups.is_empty() {
        groups.push((None, Vec::new()));
    }
    let scoped = groups.len() > 1 || after_refresh;
    let allowlist = bridge_allowlist_seed_ids().unwrap_or_else(|_| {
        log::warn!("Steam: the bundled bridge allowlist is malformed, reconciling with none");
        Vec::new()
    });
    let mut inputs = Vec::new();
    for (index, (root, ids)) in groups.into_iter().enumerate() {
        // An afterRefresh call over no titles reads nothing: leave it out.
        if after_refresh && ids.is_empty() {
            continue;
        }
        let carried = own_mode.clone().filter(|_| index == 0);
        let carries_mode = carried.is_some();
        let mode = carried.unwrap_or_else(|| ReconcileMode::AfterRefresh {
            app_ids: ids.clone(),
        });
        let mut input = ReconcileInput::new(
            PollRoots {
                steam_root: roots.steam_root.clone(),
                bottle_steamapps_root: bottle.clone(),
                bridge_steamapps_root: root,
            },
            mode,
        );
        input.in_flight = in_flight.to_vec();
        input.bridge_allowlist = allowlist.clone();
        if carries_mode && scoped {
            input.only = Some(ids);
        }
        inputs.push(input);
    }
    inputs
}

fn done(exec: ExecResult) -> RefreshOutcome {
    RefreshOutcome { exec }
}

/// A count (or flag) from a reply as log text; `?` when the reply lacks it.
fn count_of(value: &Value) -> String {
    match value {
        Value::Null => "?".to_string(),
        other => other.to_string(),
    }
}

/// `logSummary`: the capture and enrichment counts, nothing else.
fn log_summary(result: &Value) {
    let count = count_of;
    let p = &result["capture"]["platforms"];
    log::info!(
        "Steam bulk platform capture: scoped={} captured={} skipped={} failed={} anon={} held={}",
        count(&p["scoped"]),
        count(&p["captured"]),
        count(&p["skipped"]),
        count(&p["failed"]),
        count(&result["capture"]["anonCount"]),
        count(&result["capture"]["heldCount"]),
    );
    let e = &result["enrich"];
    log::info!(
        "Steam Refresh enrichment: attempted={} enriched={} delisted={} failed={} rateLimited={} budgetHit={} notReached={}",
        count(&e["attempted"]),
        count(&e["enriched"]),
        count(&e["delisted"]),
        count(&e["failed"]),
        count(&e["rateLimited"]),
        count(&e["budgetHit"]),
        e["notReached"].as_array().map_or(0, Vec::len),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refresh_inputs::BridgeBottle;
    use std::collections::BTreeMap;

    fn roots(bridge: bool) -> RefreshRoots {
        RefreshRoots {
            steam_root: "/steam".to_string(),
            bottle_steamapps_root: Some("/bottle".to_string()),
            bridge_bottles: if bridge {
                vec![BridgeBottle {
                    name: "b".to_string(),
                    steamapps_dir: "/bridge".to_string(),
                }]
            } else {
                Vec::new()
            },
            bridge_root_by_app: bridge.then(|| {
                BTreeMap::from([
                    ("10".to_string(), Some("/bridge".to_string())),
                    ("20".to_string(), None),
                ])
            }),
        }
    }

    fn ids() -> Vec<String> {
        vec!["10".to_string(), "20".to_string()]
    }

    /// Without a bridge bottle the focus pass is one unscoped call: the whole library.
    #[test]
    fn a_focus_pass_is_one_unscoped_call_without_a_bridge_bottle() {
        let inputs = reconcile_inputs(ReconcileKind::Focus, &roots(false), &[], ids, true);
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].mode, ReconcileMode::Focus);
        assert_eq!(inputs[0].only, None);
        assert!(!inputs[0].bridge_allowlist.is_empty());
    }

    /// The boot pass runs its resume surface once, whatever the number of bridge bottles.
    #[test]
    fn a_boot_pass_carries_the_boot_mode_on_one_call() {
        for bridge in [false, true] {
            let queued = ["10".to_string()];
            let inputs = reconcile_inputs(ReconcileKind::Boot, &roots(bridge), &queued, ids, true);
            let boots: Vec<_> = inputs
                .iter()
                .filter(|input| input.mode == ReconcileMode::Boot)
                .collect();
            assert_eq!(boots.len(), 1);
            assert_eq!(boots[0].in_flight, queued);
        }
    }

    /// A bridge title is decided against its own bottle alone: the first group keeps the focus mode, scoped, and the
    /// other takes an `afterRefresh` call.
    #[test]
    fn a_focus_pass_over_a_bridge_bottle_scopes_each_call_to_its_root() {
        let inputs = reconcile_inputs(ReconcileKind::Focus, &roots(true), &[], ids, true);
        assert_eq!(inputs.len(), 2);
        assert_eq!(inputs[0].mode, ReconcileMode::Focus);
        assert_eq!(inputs[0].only, Some(vec!["10".to_string()]));
        assert_eq!(
            inputs[0].roots.bridge_steamapps_root.as_deref(),
            Some("/bridge")
        );
        assert_eq!(
            inputs[1].mode,
            ReconcileMode::AfterRefresh {
                app_ids: vec!["20".to_string()]
            }
        );
        assert_eq!(inputs[1].roots.bridge_steamapps_root, None);
    }
}
