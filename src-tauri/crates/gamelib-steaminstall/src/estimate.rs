//! The size estimate of a bridge update (90.1-17, Open Question 5), ported once from
//! `depotRust/updateEstimate.ts` and replayed from golden/update_estimate. It serves the update-info
//! read ([`crate::update_info`]) and, through shims, the bridge's update path (95).
//!
//! One manifest-to-manifest summary per installed depot (`fromManifest`), no local hashing and no
//! download (Phase 74 D-09/D-13/D-14). It runs only from an explicit user action or from the bridge
//! update itself, never on refresh or page open: it is the one read here that takes a signed-in lease
//! (`steamsvc_session_acquire`, reason `user-install`), released on every exit. Never fails: a failure
//! answers `{ error }`.
//!
//! The summary runs through [`JobRunner`] op `depot_manifest_summary` with an [`InProcessJobHost`]
//! (job id `summary-<appId>-<id>`) on a thread of its own, and the op waits for it at most until
//! [`ESTIMATE_TIMEOUT_MS`] after it started (T-90.1-48). A summary that overruns is cancelled
//! through `depot_job_cancel` (it is registered under its job id), as is one whose caller cancelled or
//! whose app is quitting (`ctx.shutdown`); the TS abandoned it. A cancel that lands before the depot
//! thread registers is a no-op, and the summary's own 45 s deadline still bounds it. The estimate is recorded
//! through the owner (`steamlib_update_set_estimate`, D-17).
//!
//! [`JobRunner`]: crate::ports::JobRunner

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::beta::read_acf_beta_key;
use crate::bridge_facts::{bottle_steamapps_dir, find_bridge_install_bottle};
use crate::host::{CodeScope, InProcessJobHost};
use crate::install::ShutdownWatch;
use crate::job::{random_job_id, to_rust_depot_refs, to_rust_hosts};
use crate::location::{read_acf_installdir, read_acf_installed_depots};
use crate::plan::{
    assert_numeric_app_id, build_depot_refs, check_aborted, get_content_server_hosts, CancelToken,
    PlanError, PlanLease, PlanOpts,
};
use crate::ports::{Acquired, InstallCtx};
use crate::select::js;
use crate::update::{copy_plain, record_update_estimate, UpdateSettings};

/// The upper bound on one estimate: a stalled summary must not hold the signed-in lease forever.
pub const ESTIMATE_TIMEOUT_MS: u64 = 60_000;

/// How often the summary wait looks at the clock, the cancel token and the shutdown token.
const WAIT_SLICE: Duration = Duration::from_millis(100);

/// What an estimate payload that does not decode answers.
pub const INVALID_ARGS: &str = "invalid-args";

/// Where a bridge install lives and what it has installed, all from the raw ACF
/// (`BridgeUpdateContext`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeUpdateContext {
    pub bridge_bottle_name: String,
    pub steamapps_dir: PathBuf,
    pub installdir: String,
    pub branch: String,
    /// Installed GID per depot id, exact strings (they exceed 2^53), in ACF order.
    pub old_gid_by_depot: Vec<(String, String)>,
}

impl BridgeUpdateContext {
    /// The wire form: the TS object with its `Map` as `[depotId, gid]` pairs.
    pub fn to_value(&self) -> Value {
        json!({
            "bridgeBottleName": self.bridge_bottle_name,
            "steamappsDir": self.steamapps_dir.to_string_lossy(),
            "installdir": self.installdir,
            "branch": self.branch,
            "oldGidByDepot": self.old_gid_by_depot.iter()
                .map(|(depot, gid)| json!([depot, gid]))
                .collect::<Vec<_>>(),
        })
    }
}

/// `resolveBridgeUpdateContext` as a typed answer; `Err` is the TS `{ error }` text.
pub fn bridge_update_context(
    ctx: &InstallCtx,
    app_id: &str,
) -> Result<BridgeUpdateContext, String> {
    let home = ctx.paths.home.as_path();
    let Some(bridge_bottle_name) = find_bridge_install_bottle(home, app_id) else {
        return Err("No bridge install found".to_string());
    };
    let steamapps_dir = bottle_steamapps_dir(home, &bridge_bottle_name);
    let installdir = read_acf_installdir(&steamapps_dir, app_id).filter(|d| !d.is_empty());
    let depots = read_acf_installed_depots(&steamapps_dir, app_id);
    let (Some(installdir), Some(depots)) = (installdir, depots) else {
        return Err("The install manifest could not be read".to_string());
    };
    let branch = read_acf_beta_key(&steamapps_dir, app_id).unwrap_or_else(|| "public".to_string());
    // `new Map(pairs)`: a repeated depot keeps its first position and takes its last GID.
    let mut old_gid_by_depot: Vec<(String, String)> = Vec::new();
    for d in depots.installed_depots {
        match old_gid_by_depot
            .iter_mut()
            .find(|(id, _)| *id == d.depot_id)
        {
            Some(slot) => slot.1 = d.manifest,
            None => old_gid_by_depot.push((d.depot_id, d.manifest)),
        }
    }
    Ok(BridgeUpdateContext {
        bridge_bottle_name,
        steamapps_dir,
        installdir,
        branch,
        old_gid_by_depot,
    })
}

/// `resolveBridgeUpdateContext`: the context's wire form, or `{ error }`.
pub fn resolve_bridge_update_context(ctx: &InstallCtx, app_id: &str) -> Value {
    match bridge_update_context(ctx, app_id) {
        Ok(found) => found.to_value(),
        Err(error) => json!({ "error": error }),
    }
}

/// The `estimateBridgeUpdate` options the shell passes. `timeout_ms` exists for tests (the TS kept it
/// for the same reason); `chosen_opt_in_dlc` is the opt-in DLC set the update will apply (quick
/// 261122-rgi), forwarded to the plan.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EstimateArgs {
    pub app_id: String,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub chosen_opt_in_dlc: Option<Vec<String>>,
}

impl EstimateArgs {
    /// Decodes the shell's payload strictly: an unknown member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<EstimateArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| INVALID_ARGS.to_string())
    }
}

/// Why an estimate stopped before it had a summary.
enum Stop {
    /// The bound passed (the TS `timeout.aborted` in its `catch`).
    TimedOut,
    /// Anything else the TS `catch` turned into `{ error: message }`.
    Failed(String),
}

impl From<PlanError> for Stop {
    fn from(e: PlanError) -> Stop {
        Stop::Failed(e.message)
    }
}

/// [`estimate_bridge_update_with`] with a fresh cancel token and a random summary job id.
pub fn estimate_bridge_update(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &EstimateArgs,
) -> Value {
    estimate_bridge_update_with(ctx, settings, args, &CancelToken::new(), &random_job_id)
}

/// `estimateBridgeUpdate`: the `SteamUpdateEstimate` (`{ targetBuild, downloadBytes, peakBytes,
/// oldManifestAvailable, computedAt }`), recorded through the owner, or `{ error }`. `cancel` is the
/// caller's abort (the TS `opts.signal`); `new_id` names the summary job (`summary-<appId>-<id>`).
///
/// A caller that also needs where the install lives uses [`estimate_bridge_update_resolved`], which
/// answers the context the estimate resolved instead of making the caller resolve it again.
pub fn estimate_bridge_update_with(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &EstimateArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Value {
    estimate_bridge_update_resolved(ctx, settings, args, cancel, new_id).0
}

/// [`estimate_bridge_update_with`] that also answers the [`BridgeUpdateContext`] the estimate resolved
/// (`None` when it never got that far: an invalid app id, or no readable bridge install). The size
/// click uses it to read the free-space figure from the directory the estimate itself used, so the
/// bridge install is resolved once per click and cannot change between the estimate and the probe.
pub fn estimate_bridge_update_resolved(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &EstimateArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> (Value, Option<BridgeUpdateContext>) {
    let app_id = args.app_id.as_str();
    let timeout_ms = args.timeout_ms.unwrap_or(ESTIMATE_TIMEOUT_MS);
    let deadline = ctx.clock.now_ms().saturating_add(timeout_ms);
    let quit = cancel.clone();
    let _watch = ShutdownWatch::start_with(ctx, "update estimate", app_id, move || quit.cancel());

    let mut kept = Kept::default();
    let out = run(ctx, settings, args, cancel, new_id, deadline, &mut kept);
    drop(kept.lease);
    let answer = match out {
        Ok(answer) => answer,
        Err(Stop::TimedOut) => {
            log::warn!("estimateBridgeUpdate: appId {app_id} timed out after {timeout_ms} ms");
            let seconds = (timeout_ms as f64 / 1000.0).round();
            json!({ "error": copy_plain(
                ctx,
                "gamelib:steam.update.estimateTimedOut",
                "Checking the update size took longer than {{seconds}} seconds, so it was stopped.",
                json!({ "seconds": js::number_to_string(seconds) }),
            ) })
        }
        Err(Stop::Failed(message)) => {
            log::warn!("estimateBridgeUpdate: appId {app_id} failed: {message}");
            json!({ "error": message })
        }
    };
    (answer, kept.context)
}

/// The size error for a refused signed-in acquire. The session policy's refusal word (`not-signed-in`,
/// `token-absent`, `token-unreadable`, `logon-rejected`, `client-not-ready`, `shutting-down`) is an
/// internal spelling and never reaches the dialog: the four words that mean "sign in" read as one
/// sentence, every other word (a client not ready, a quit, an unknown word) as another.
fn refusal_copy(ctx: &InstallCtx, refusal: &str) -> String {
    let (key, default) = refusal_text(refusal);
    copy_plain(ctx, key, default, json!({}))
}

/// The key and inline default [`refusal_copy`] renders for `refusal`.
fn refusal_text(refusal: &str) -> (&'static str, &'static str) {
    match refusal {
        "not-signed-in" | "token-absent" | "token-unreadable" | "logon-rejected" => (
            "gamelib:steam.update.estimateSignIn",
            "Sign in to Steam to see the size of this update.",
        ),
        _ => (
            "gamelib:steam.update.estimateNotReady",
            "Steam isn't ready, so the size of this update couldn't be checked. Try again in a moment.",
        ),
    }
}

/// What [`run`] hands back besides its answer, so the caller still has them when it stops early: the
/// signed-in lease (released on drop, whatever the outcome) and the bridge context it resolved.
#[derive(Default)]
struct Kept {
    lease: Option<crate::install::LeaseGuard>,
    context: Option<BridgeUpdateContext>,
}

/// The TS `try` body. An early `{ error }` the TS returned (no context, no sign-in, a summary error) is
/// an `Ok`; a throw is an `Err`, read as a timeout when the bound has passed by then.
fn run(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &EstimateArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
    deadline: u64,
    kept: &mut Kept,
) -> Result<Value, Stop> {
    let app_id = args.app_id.as_str();
    let timed_out = || ctx.clock.now_ms() >= deadline;
    // `throwIfAborted(signal)` over the caller's signal and the timeout together.
    let checkpoint = || -> Result<(), Stop> {
        if timed_out() {
            return Err(Stop::TimedOut);
        }
        check_aborted(cancel).map_err(Stop::from)
    };
    let caught = |e: PlanError| {
        if timed_out() {
            Stop::TimedOut
        } else {
            Stop::Failed(e.message)
        }
    };

    assert_numeric_app_id(app_id)?;
    let context = match bridge_update_context(ctx, app_id) {
        Ok(found) => found,
        Err(error) => return Ok(json!({ "error": error })),
    };
    kept.context = Some(context.clone());
    checkpoint()?;
    // The reason stays `user-install` for attended and unattended runs alike.
    let acquired = ctx.cm.acquire("user-install", Some(app_id));
    let lease = match (&acquired, PlanLease::from_acquired(&acquired)) {
        (_, Some(lease)) => lease,
        (Acquired::Refused { refusal }, None) => {
            // The refusal word is for the log; the dialog gets keyed copy that names no internal word.
            log::warn!("estimateBridgeUpdate: appId {app_id} refused a signed-in lease: {refusal}");
            return Ok(json!({ "error": refusal_copy(ctx, refusal) }));
        }
        (Acquired::Granted { .. }, None) => return Err(Stop::Failed("no lease".to_string())),
    };
    kept.lease = Some(crate::install::LeaseGuard::new(
        ctx.cm.clone(),
        lease.lease_id,
    ));

    let opts = PlanOpts {
        os: "windows".to_string(),
        language: None,
        branch: Some(context.branch.clone()),
        target_steamapps_dir: context.steamapps_dir.clone(),
        installdir: context.installdir.clone(),
        default_steam_path: Some(settings.default_steam_path.clone()),
        // Not `old_gid_by_depot`: that makes the run a chunk-level delta job, and the estimate is not.
        old_gid_by_depot: None,
        installed_depot_ids: Some(
            context
                .old_gid_by_depot
                .iter()
                .map(|(id, _)| id.clone())
                .collect(),
        ),
        chosen_opt_in_dlc: args.chosen_opt_in_dlc.clone(),
    };
    let refs = build_depot_refs(ctx, &lease, app_id, &opts, cancel).map_err(caught)?;
    let numeric = app_id
        .parse::<u32>()
        .map_err(|_| Stop::Failed(format!("appId {app_id} is not a CM id")))?;
    let hosts = get_content_server_hosts(ctx, lease.lease_id, numeric).map_err(caught)?;
    checkpoint()?;

    let job_id = format!("summary-{app_id}-{}", new_id());
    let request = json!({
        "appId": app_id,
        "depots": to_rust_depot_refs(&refs.depots, Some(&context.old_gid_by_depot)),
        "hosts": to_rust_hosts(&hosts),
        "patterns": [],
        "jobId": job_id,
    });
    let host = InProcessJobHost::with_scope(
        job_id,
        lease.lease_id,
        app_id.to_string(),
        CodeScope::from_request(&request, &refs.branch),
        ctx.cm.clone(),
        Box::new(|_| {}),
    );
    let res = wait_for_summary(ctx, &request, host.clone(), deadline, cancel);
    host.finish();
    let res = match res {
        Ok(Ok(res)) => res,
        Ok(Err(thrown)) => return Err(caught(PlanError::error(thrown))),
        Err(stop) => return Err(stop),
    };
    if let Some(error) = res.get("error").filter(|e| !e.is_null()) {
        log::warn!(
            "estimateBridgeUpdate: appId {app_id} summary failed ({})",
            js::to_string(error.get("kind"))
        );
        return Ok(json!({ "error": js::to_string(error.get("message")) }));
    }

    let depots: Vec<&Value> = res
        .get("depots")
        .and_then(Value::as_array)
        .map(|d| d.iter().collect())
        .unwrap_or_default();
    let (mut download, mut sum_changed, mut max_changed) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut all_old, mut new_depot_bytes, mut new_depots) = (true, 0.0_f64, 0_u32);
    for depot in &depots {
        let delta = depot.get("delta").filter(|d| js::truthy(Some(d)));
        let Some(delta) = delta else {
            // A depot new in this build has no old GID: all of it is downloaded and written, but it
            // says nothing about whether the old manifests are available.
            new_depot_bytes += depot
                .get("totalBytes")
                .filter(|v| !v.is_null())
                .map_or(0.0, |v| js::to_number(Some(v)));
            new_depots += 1;
            continue;
        };
        download += js::to_number(delta.get("maxDownloadBytes"));
        let changed = js::to_number(delta.get("changedBytes"));
        sum_changed += changed;
        max_changed = max_changed.max(changed);
        if !js::truthy(delta.get("oldManifestAvailable")) {
            all_old = false;
        }
    }
    download += new_depot_bytes;
    let peak = if all_old { sum_changed } else { max_changed } + new_depot_bytes;
    let estimate = json!({
        "targetBuild": refs.buildid,
        "downloadBytes": js::number_value(download),
        "peakBytes": js::number_value(peak),
        "oldManifestAvailable": all_old,
        "computedAt": ctx.clock.now_ms(),
    });
    let _ = record_update_estimate(ctx, app_id, &estimate);
    log::info!(
        "estimateBridgeUpdate: appId {app_id} download~{} peak={} oldManifest={all_old} newDepots={new_depots}",
        js::number_to_string(download),
        js::number_to_string(peak)
    );
    Ok(estimate)
}

/// Cancels the summary job a wait is giving up on, through `depot_job_cancel`, which finds it
/// registered under the request's `jobId`. It only flips a token, so it adds no wait to any exit
/// path. A cancel that lands before the depot thread has registered the job is a no-op; the
/// summary's own 45 s deadline still bounds it.
fn cancel_summary(ctx: &InstallCtx, request: &Value) {
    let Some(job_id) = request.get("jobId").and_then(Value::as_str) else {
        return;
    };
    let app_id = request.get("appId").and_then(Value::as_str).unwrap_or("?");
    let running = ctx.jobs.cancel(job_id);
    log::info!(
        "estimateBridgeUpdate: appId {app_id}: stopped waiting; summary cancel sent (running: {running})"
    );
}

/// The summary job's answer (`Ok(Err)` is the run's own failure), or why the wait stopped first: the
/// bound passed, the caller cancelled or the app is quitting. The job runs on its own thread so the
/// wait can be bounded. Each early exit cancels the summary job ([`cancel_summary`]) so it stops
/// instead of running on unobserved (the TypeScript abandoned it).
fn wait_for_summary(
    ctx: &InstallCtx,
    request: &Value,
    host: std::sync::Arc<InProcessJobHost>,
    deadline: u64,
    cancel: &CancelToken,
) -> Result<Result<Value, String>, Stop> {
    let (tx, rx) = mpsc::channel();
    let jobs = ctx.jobs.clone();
    let job_request = request.clone();
    let spawned = std::thread::Builder::new()
        .name("gamelib-update-estimate".to_string())
        .spawn(move || {
            let _ = tx.send(jobs.run("depot_manifest_summary", &job_request, host));
        });
    if spawned.is_err() {
        log::warn!("estimateBridgeUpdate: the summary thread did not start; the estimate fails");
        return Err(Stop::Failed(
            "the manifest summary could not start".to_string(),
        ));
    }
    let shutdown = ctx.shutdown.token();
    loop {
        let remaining = deadline.saturating_sub(ctx.clock.now_ms());
        if remaining == 0 {
            cancel_summary(ctx, request);
            return Err(Stop::TimedOut);
        }
        match rx.recv_timeout(WAIT_SLICE.min(Duration::from_millis(remaining))) {
            Ok(answer) => return Ok(answer),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Stop::Failed(
                    "the manifest summary ended without an answer".to_string(),
                ))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if cancel.is_cancelled() || shutdown.is_cancelled() {
                    cancel_summary(ctx, request);
                    return Err(Stop::from(PlanError::aborted()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::refusal_text;

    const SIGN_IN: &str = "gamelib:steam.update.estimateSignIn";
    const NOT_READY: &str = "gamelib:steam.update.estimateNotReady";

    #[test]
    fn a_refusal_word_picks_keyed_copy_that_never_names_it() {
        for (word, key) in [
            ("not-signed-in", SIGN_IN),
            ("token-absent", SIGN_IN),
            ("token-unreadable", SIGN_IN),
            ("logon-rejected", SIGN_IN),
            ("client-not-ready", NOT_READY),
            ("shutting-down", NOT_READY),
            ("some-future-word", NOT_READY),
        ] {
            let (got_key, default) = refusal_text(word);
            assert_eq!(got_key, key, "{word}");
            assert!(!default.contains(word), "{word} leaked into {default:?}");
        }
    }
}
