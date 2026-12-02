//! The Refresh (Phase 90, STM-02, SC1, P-02): a port of `library/refresh.ts` and `library/rustRefresh.ts`,
//! replayed against `tests/fixtures/golden/refresh`.
//!
//! One call runs the whole Refresh in Rust. It consumes the one-shot logon grant as its first statement
//! (Pitfall 2), leases a CM session through [`SessionPolicy`], emits `steamSyncStatus` in the TypeScript order,
//! asks the CM for the owned library ([`CmPort::refresh`]), applies the answer (the `steam_metadata` entries
//! through [`apply_metadata_updates`], the library through [`OwnerPort`]) and answers `{exec, bridgeAppIds}`.
//!
//! D-17: this module is a caller, never a writer. Every library write goes through [`OwnerPort`] (`apply_refresh`,
//! `reconcile`) and every `steam_metadata` write through [`apply_metadata_updates`].
//!
//! P-03: the bridge launch-target backfill is not here. The Refresh returns the bridge app ids and the TypeScript
//! shim (90-18) runs the backfill after the apply. That moves it from before the apply to after it (todo
//! `2026-12-02-steam-bridge-launch-target-backfill-runs-after-refresh-apply`).
//!
//! P-04, P-08: the roots and the in-flight set arrive as the call's arguments, and the platform facts and the
//! `GAMELIB_STEAM_MAC_PATH` flag arrive in [`RefreshHost`]. This module reads no environment variable.
//!
//! D-19: a Refresh holds a `Shutdown` registrant for its whole run, and stops at the next await on the shutdown
//! token (the long one is the CM call, up to 150 s). It spawns nothing: the Mac Steam helper is run by
//! `gamelib-steamcm`'s own path.
//!
//! Logging: counts and fixed words only. No app id, name, path or token is written to a log line.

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

use crate::ports::{Clock, CmPort, Emitter, OwnerPort};
use crate::refresh_inputs::{
    apply_metadata_updates, bridge_allowlist_seed_ids, build_refresh_inputs, snapshot_metadata,
    InputHost, InputsError, RefreshArgsBody, RefreshRoots,
};
use crate::session::{AcquireReply, LeaseGrant, SessionPolicy};
use crate::trigger::{AuthTriggerState, RefreshLogonGrant};

/// The registrant a Refresh in flight holds.
const REGISTRANT: &str = "steam-refresh";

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

/// What the shim receives: `{exec, bridgeAppIds}`. `exec` is `null` for a refusal or a deferral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshOutcome {
    pub exec: Option<ExecResult>,
    /// The bridge app ids the shim runs the launch-target backfill over (P-03); empty on the Mac Steam path.
    pub bridge_app_ids: Vec<String>,
}

/// Builds the arguments of one `steamcm_refresh` call. Production uses [`build_refresh_inputs`]; a test replaces
/// it to fail the read (an unreadable manifest is a transient fault the TypeScript scripted, which a file read
/// here cannot repeat on demand).
pub type InputsFn = Arc<
    dyn Fn(
            &RefreshRoots,
            &[String],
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
            metadata,
            clock,
            shutdown,
            host,
            inputs: Arc::new(|roots, in_flight, metadata, previous, host| {
                build_refresh_inputs(roots, in_flight, metadata, previous, host)
            }),
        }
    }

    /// Replaces the inputs builder (a test seam, see [`InputsFn`]).
    pub fn with_inputs_builder(mut self, inputs: InputsFn) -> RefreshDeps {
        self.inputs = inputs;
        self
    }
}

/// The inputs of one attempt, and what the apply compares against afterwards.
struct Built {
    /// The `steamcm_refresh` wire object without its `source`.
    args: Value,
    bridge_app_ids: Vec<String>,
    /// The `steam_metadata` copy taken before the call.
    sent: Json,
}

/// What a CM call came back as.
enum CmCall {
    Reply(Value),
    Transport(String),
    Stopped,
}

/// Which reconcile a Refresh runs.
enum ReconcileKind {
    RestoreLocal,
    AfterRefresh(Vec<String>),
}

/// `refresh(deps)`: one Refresh, start to finish. `Err` is the apply failing (`sync-failed` was emitted); the
/// shim rethrows it as the TypeScript did.
pub async fn refresh(svc: &RefreshDeps, call: RefreshCall) -> Result<RefreshOutcome, String> {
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
    async fn go(&self, grant: Option<RefreshLogonGrant>) -> Result<RefreshOutcome, String> {
        // No grant: the deferral and the open-session reuse (the next task).
        let Some(grant) = grant else {
            return Ok(done(None, Vec::new()));
        };
        // An inferred store-exit refresh acquires as a plain 'user-refresh' (quick 261114-aqa).
        let reason = match grant {
            RefreshLogonGrant::StoreExit => RefreshLogonGrant::UserRefresh.as_str(),
            other => other.as_str(),
        };
        match self.svc.policy.acquire(reason).await {
            AcquireReply::Granted(lease) => self.with_lease(lease).await,
            AcquireReply::Refused(_) => Ok(done(None, Vec::new())),
        }
    }

    /// Runs the Refresh on `lease` and lets it go, whatever the outcome (the TypeScript `finally`).
    async fn with_lease(&self, lease: LeaseGrant) -> Result<RefreshOutcome, String> {
        let result = self.sync_cm(&lease).await;
        self.svc.policy.release(lease.lease_id).await;
        result
    }

    async fn sync_cm(&self, lease: &LeaseGrant) -> Result<RefreshOutcome, String> {
        // 34.15 D-06/D-07: 'syncing' only once a usable lease exists.
        self.status(json!({ "status": "syncing" }));
        let built = match self.build_inputs() {
            Ok(built) => built,
            Err(err) => return self.sync_failed(err),
        };
        let mut args = built.args.clone();
        args["source"] =
            json!({ "kind": "cm", "leaseId": lease.lease_id, "steamId": lease.steam_id });
        let reply = match self.call_cm(args).await {
            CmCall::Reply(reply) => reply,
            CmCall::Stopped => return Ok(done(Some(self.stopped()), Vec::new())),
            CmCall::Transport(err) => {
                log::error!("Steam Refresh transport failed: {err}");
                let exec = self.fail_owned(format!("Error: {err}")).await;
                return Ok(done(Some(exec), Vec::new()));
            }
        };
        if reply["ok"].as_bool() != Some(true) {
            let kind = reply["kind"].as_str().unwrap_or("unknown");
            log::error!("Steam Refresh failed: {kind}");
            let exec = self.fail_owned(kind.to_string()).await;
            return Ok(done(Some(exec), Vec::new()));
        }
        let result = &reply["result"];
        log_summary(result);
        if let Err(err) = self.apply_result(&built.sent, result).await {
            return self.sync_failed(err);
        }
        Ok(done(Some(self.finish_ok()), built.bridge_app_ids))
    }

    // -----------------------------------------------------------------------------------------
    // The pieces
    // -----------------------------------------------------------------------------------------

    fn status(&self, body: Value) {
        self.svc.emitter.emit(STATUS_CHANNEL, vec![body]);
    }

    fn failed(&self, reason: &str) {
        self.status(json!({ "status": "failed", "reason": reason }));
    }

    /// `buildRustRefreshInputs`: the metadata copy, the owner's library and the roots, assembled in Rust (P-04).
    fn build_inputs(&self) -> Result<Built, String> {
        let sent = snapshot_metadata(&self.svc.metadata);
        let previous = self.svc.owner.games();
        let (body, bridge_app_ids) = (self.svc.inputs)(
            &self.call.roots,
            &self.call.in_flight,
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

    /// The apply (D-10): the `steam_metadata` entries under the compare-and-set, then the library through the
    /// owner, then one reconcile over the appIds the owner did not hold. An `Err` is the owner's refusal, or a
    /// reply with no games (which would otherwise replace the library with nothing).
    async fn apply_result(&self, sent: &Json, result: &Value) -> Result<(), String> {
        let Some(games) = result.get("games").and_then(Value::as_array) else {
            return Err("the Refresh reply holds no games".to_string());
        };
        let updates = Json::from(
            result
                .get("metadataUpdates")
                .cloned()
                .unwrap_or(Value::Null),
        );
        apply_metadata_updates(&self.svc.metadata, &*self.svc.clock, sent, &updates);
        let reply = self.svc.owner.apply_refresh(RefreshInput {
            entries: games.iter().cloned().map(Json::from).collect(),
            synced_at_ms: self.svc.clock.now_ms(),
        })?;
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
        self.failed("owned-apps-failed");
        ExecResult {
            stdout: String::new(),
            stderr: detail,
        }
    }

    /// The shutdown token ended the run: say so and leave, with no further work (a reconcile is exit work).
    fn stopped(&self) -> ExecResult {
        log::warn!("Steam Refresh: stopped by shutdown");
        self.failed("owned-apps-failed");
        ExecResult {
            stdout: String::new(),
            stderr: "shutting-down".to_string(),
        }
    }

    /// `syncFailed`: the apply (or the inputs) failed. The shim rethrows the `Err`, as the TypeScript did.
    fn sync_failed<T>(&self, err: String) -> Result<T, String> {
        log::error!("Steam library sync failed during hydration: {err}");
        self.failed("sync-failed");
        Err(err)
    }

    // -----------------------------------------------------------------------------------------
    // Reconcile
    // -----------------------------------------------------------------------------------------

    /// `reconcileInstallState` / the after-refresh pass: the owner's reconcile for each call [`Run::reconcile_inputs`]
    /// names.
    async fn reconcile(&self, kind: ReconcileKind) {
        for input in self.reconcile_inputs(kind) {
            self.svc.owner.reconcile(input).await;
        }
    }

    /// The calls one reconcile takes (`reconcileCalls`). One bridge root is one bottle, and a bridge title lives in
    /// its own bottle, so the titles are grouped by the bridge root they resolve to and each call names only the
    /// titles its root can hold. Without a bridge bottle (the usual case, and every non-Mac host) that is one call.
    /// With several, the call that carries the mode's own work takes the first group and an `afterRefresh` call
    /// takes each other.
    fn reconcile_inputs(&self, kind: ReconcileKind) -> Vec<ReconcileInput> {
        let roots = &self.call.roots;
        let (after_refresh, listed) = match kind {
            ReconcileKind::AfterRefresh(ids) => (true, ids),
            ReconcileKind::RestoreLocal => (false, self.svc.owner.game_ids()),
        };
        let targets = listed.into_iter().filter(|id| {
            id.len() <= 10 && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
        });
        let is_mac = self.svc.host.is_mac;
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
            let carries_mode = index == 0 && !after_refresh;
            let mode = if carries_mode {
                ReconcileMode::RestoreLocal
            } else {
                ReconcileMode::AfterRefresh {
                    app_ids: ids.clone(),
                }
            };
            let mut input = ReconcileInput::new(
                PollRoots {
                    steam_root: roots.steam_root.clone(),
                    bottle_steamapps_root: bottle.clone(),
                    bridge_steamapps_root: root,
                },
                mode,
            );
            input.in_flight = self.call.in_flight.clone();
            input.bridge_allowlist = allowlist.clone();
            if carries_mode && scoped {
                input.only = Some(ids);
            }
            inputs.push(input);
        }
        inputs
    }
}

fn done(exec: Option<ExecResult>, bridge_app_ids: Vec<String>) -> RefreshOutcome {
    RefreshOutcome {
        exec,
        bridge_app_ids,
    }
}

/// `logSummary`: the capture and enrichment counts, nothing else.
fn log_summary(result: &Value) {
    let count = |value: &Value| match value {
        Value::Null => "?".to_string(),
        other => other.to_string(),
    };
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
