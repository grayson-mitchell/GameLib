//! The depot job run (90.1-12): the Rust port of `depotRust/jobBuilder.ts` (`toRustHosts`,
//! `orderRefsForCollisions`, `toRustDepotRefs`, `buildDepotJob`), `depotRust/rustDepot.ts`
//! (`runDepotJob`, `rustFinalize`) and `depotRust/install.ts` (`downloadSteamDepotsRust`, its outcome
//! mapping and `logOutcome`).
//!
//! A lease, a plan and a job now run in one process: [`download_steam_depots`] holds the lease, builds
//! the plan (`plan.rs`), runs the job through an [`InProcessJobHost`] whose sink is a
//! [`ProgressMapper`], and maps the outcome. The install, update, verify and redist ops (90.1-15..18)
//! compose the same pieces.
//!
//! Secret hygiene (T-28-04, T-73-51): a job carries depot keys, so nothing here logs a job, a depot
//! ref or a host list. Log lines carry app and job ids, depot ids, counts and statuses only.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use gamelib_depot::job::JobMode;
use gamelib_depot::outcome::{Outcome, Status};
use gamelib_depot::{JobEvent, JobHost, TokenRequest};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::errors::{
    classify_depot_error, format_download_failure_summary, rust_failures_to_depot_failures,
    rust_outcome_to_depot_outcome, select_primary_depot_failure, DepotOutcome, DepotStatus, Thrown,
};
use crate::host::{guard_install_root, CodeScope, InProcessJobHost};
use crate::install::LeaseGuard;
use crate::location::{normalize_lexical, read_acf_installed_depots, sanitize_installdir};
use crate::plan::{
    assert_numeric_app_id, build_depot_refs, check_aborted, fetch_depot_key,
    get_content_server_hosts, refused_error, CancelToken, ContentServerHosts, DepotRefEntry,
    PlanError, PlanLease, PlanOpts, PlanResult,
};
use crate::ports::{Acquired, InstallCtx};
use crate::progress::{js_number, ProgressMapper, ProgressOpts};
use crate::retire::{decide_retirement, RefDepot, RetireArgs, RetireRefs};

/// A fresh job id shaped like `randomUUID()` (version 4). An identifier, not a secret: it only has to
/// be unique among the jobs of one process.
pub fn random_job_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let word = |salt: u64| {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
        h.write_u128(nanos);
        h.write_u64(salt);
        u128::from(h.finish())
    };
    let bits = (word(0) << 64) | word(1);
    let bits = (bits & !(0xf << 76)) | (0x4 << 76);
    let bits = (bits & !(0x3 << 62)) | (0x2 << 62);
    let hex = format!("{bits:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// `toRustHosts`: one `RustHostRef` per host, in directory order. `useTokenAuth` is the widened gate
/// (`usetokenauth === true || type === 'CDN'`); `httpsSupport` is carried as the directory gave it, so
/// a mandatory-TLS host stays https (T-90.1-30).
pub fn to_rust_hosts(h: &ContentServerHosts) -> Vec<Value> {
    h.hosts
        .iter()
        .map(|host| {
            let meta = h.meta(host);
            json!({
                "host": host,
                "vhost": null,
                "kind": meta.and_then(|m| m.kind.clone()),
                "httpsSupport": meta.and_then(|m| m.https_support.clone()),
                "useTokenAuth": meta.is_some_and(|m| m.usetokenauth || m.kind.as_deref() == Some("CDN")),
                "weightedLoad": h.weighted_load(host).map(js_number),
            })
        })
        .collect()
}

/// `orderRefsForCollisions`: owner groups in first-appearance order; inside each, the depots with an
/// appinfo rank by that rank (a stable sort on the number, never a string or map order, Headline 8),
/// then the unranked in input order.
pub fn order_refs_for_collisions(refs: &[DepotRefEntry]) -> Vec<DepotRefEntry> {
    let mut owners: Vec<&str> = Vec::new();
    for r in refs {
        if !owners.contains(&r.owner_app_id.as_str()) {
            owners.push(&r.owner_app_id);
        }
    }
    let mut out = Vec::with_capacity(refs.len());
    for owner in owners {
        let group: Vec<&DepotRefEntry> = refs.iter().filter(|r| r.owner_app_id == owner).collect();
        let mut ranked: Vec<&DepotRefEntry> = group
            .iter()
            .copied()
            .filter(|r| r.appinfo_rank.is_some())
            .collect();
        ranked.sort_by_key(|r| r.appinfo_rank);
        out.extend(ranked.into_iter().cloned());
        out.extend(
            group
                .into_iter()
                .filter(|r| r.appinfo_rank.is_none())
                .cloned(),
        );
    }
    out
}

/// `new Map(pairs).get(key)`: the last value given for `key`.
fn lookup<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// `toRustDepotRefs`: the refs in collision order as `RustDepotRef`s, `fromManifest` the installed GID
/// when `old_gid_by_depot` names the depot. The values carry keys: never log them.
pub fn to_rust_depot_refs(
    refs: &[DepotRefEntry],
    old_gid_by_depot: Option<&[(String, String)]>,
) -> Vec<Value> {
    order_refs_for_collisions(refs)
        .into_iter()
        .map(|r| {
            json!({
                "depotId": r.depot_id,
                "manifestId": r.gid,
                "requestCode": null,
                "key": r.key_hex,
                "ownerAppId": r.owner_app_id,
                "fromManifest": old_gid_by_depot.and_then(|old| lookup(old, &r.depot_id)),
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The job request
// ---------------------------------------------------------------------------------------------

/// `RustFinalizeSpec`: how the job writes the ACF. `last_owner` is an account id, so `Debug` redacts
/// it (T-23-31).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalizeSpec {
    pub steamapps_dir: String,
    pub installdir: String,
    pub name: String,
    pub buildid: Option<String>,
    pub last_owner: Option<String>,
    pub allow_full_ownership: bool,
    /// The beta branch the depots came from; absent for `public`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beta_key: Option<String>,
}

impl fmt::Debug for FinalizeSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FinalizeSpec")
            .field("installdir", &self.installdir)
            .field("buildid", &self.buildid)
            .field(
                "last_owner",
                &self.last_owner.as_ref().map(|_| "<redacted>"),
            )
            .field("allow_full_ownership", &self.allow_full_ownership)
            .field("beta_key", &self.beta_key)
            .finish_non_exhaustive()
    }
}

/// What [`build_depot_job`] builds a job from. `Debug` goes through [`DepotRefEntry`]'s, so it never
/// prints a key.
#[derive(Clone, Debug)]
pub struct JobArgs<'a> {
    pub job_id: &'a str,
    pub app_id: &'a str,
    pub mode: JobMode,
    pub install_root: &'a str,
    pub refs: &'a [DepotRefEntry],
    pub hosts: &'a ContentServerHosts,
    pub finalize: Option<&'a FinalizeSpec>,
    pub select_paths: Option<&'a [String]>,
    /// Installed GID per depot id; a hit makes that depot a delta from it (Phase 74).
    pub old_gid_by_depot: Option<&'a [(String, String)]>,
    /// Installed depots the new build dropped; each entry's `gid` is the OLD GID.
    pub retired_depots: &'a [DepotRefEntry],
}

/// A `RustDepotJob` request. It carries depot keys, so its `Debug` names the job id and mode only;
/// the JSON is reachable through [`Self::as_value`] for the wire and a replay, never a log line.
#[derive(Clone, PartialEq)]
pub struct DepotJobRequest {
    value: Value,
}

impl fmt::Debug for DepotJobRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DepotJobRequest")
            .field("job_id", &self.job_id())
            .field("mode", &self.value.get("mode"))
            .field("depots", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl DepotJobRequest {
    pub fn as_value(&self) -> &Value {
        &self.value
    }
    pub fn job_id(&self) -> &str {
        self.value
            .get("jobId")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }
    pub fn app_id(&self) -> &str {
        self.value
            .get("appId")
            .and_then(Value::as_str)
            .unwrap_or_default()
    }
}

/// `buildDepotJob`: the `RustDepotJob` JSON, field for field (Value equality makes key order
/// immaterial). `limits` is always null; `retiredDepots` is `[]` for a job with none.
pub fn build_depot_job(args: &JobArgs) -> DepotJobRequest {
    DepotJobRequest {
        value: json!({
            "jobId": args.job_id,
            "mode": args.mode,
            "appId": args.app_id,
            "installRoot": args.install_root,
            "depots": to_rust_depot_refs(args.refs, args.old_gid_by_depot),
            "hosts": to_rust_hosts(args.hosts),
            "selectPaths": args.select_paths,
            "finalize": args.finalize,
            "limits": null,
            "retiredDepots": to_rust_depot_refs(args.retired_depots, None),
        }),
    }
}

// ---------------------------------------------------------------------------------------------
// Running a job
// ---------------------------------------------------------------------------------------------

/// `cancelledOutcome`: what a job that never started answers.
fn cancelled_outcome(job_id: &str) -> Value {
    json!({
        "jobId": job_id,
        "status": "cancelled",
        "failures": [],
        "allFilesVerified": false,
        "allModesApplied": false,
        "attemptedDepots": [],
        "skippedDepots": [],
        "acf": null,
        "missing": null,
        "files": null,
        "stats": {
            "bytesFetched": 0,
            "chunksFetched": 0,
            "containers": { "vz": 0, "vsza": 0, "pk": 0 },
            "machoExecApplied": 0,
            "shebangExecApplied": 0,
            "pathCollisions": 0,
            "elapsedMs": 0
        }
    })
}

/// `runDepotJob`: runs `job` as `op` (`depot_job_run`) through `host`. A token already cancelled
/// answers a cancelled outcome without starting the job. While the job runs, a cancel calls
/// `JobRunner::cancel` on its id (fire and forget). `host.finish()` runs before this returns, so no
/// event reaches the sink after the outcome. A cancel that lands after the second check below and
/// before the depot registry holds the job is not delivered (the registry has no pre-cancel); the op
/// that owns the token checks it again after the run.
///
/// T-73-45 / T-90.1-25 (CR-02): every job's `installRoot` passes [`guard_install_root`] first, as the
/// shell's `rpc_depot_job_run` did before 90.1-27. This is the one place every in-process job runs
/// (install, update, verify, select-files, resume, redist), so a root the sidecar steered outside a
/// `steamapps` tree, or one with a `.`/`..` segment, is refused before the job starts.
pub fn run_depot_job(
    ctx: &InstallCtx,
    op: &str,
    job: &DepotJobRequest,
    host: Arc<InProcessJobHost>,
    cancel: &CancelToken,
) -> Result<Value, String> {
    let job_id = job.job_id().to_string();
    let guarded = match job.as_value().get("installRoot").and_then(Value::as_str) {
        Some(root) => guard_install_root(root),
        None => Err("depot_job_run:bad-args".to_string()),
    };
    if let Err(e) = guarded {
        host.finish();
        log::warn!(
            "depot job refused for appId {}: its install root failed the traversal guard",
            job.app_id()
        );
        return Err(format!("{e} (traversal guard)"));
    }
    let jobs = ctx.jobs.clone();
    let id = job_id.clone();
    let listener = cancel.on_cancel(move || {
        jobs.cancel(&id);
    });
    if cancel.is_cancelled() {
        drop(listener);
        host.finish();
        return Ok(cancelled_outcome(&job_id));
    }
    let out = ctx.jobs.run(op, job.as_value(), host.clone());
    drop(listener);
    host.finish();
    if let Ok(outcome) = &out {
        log::info!(
            "depot job {job_id} finished: {}",
            outcome
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        );
    }
    out
}

/// A host for a request that runs no job (`depot_finalize`): no events, no token, no code.
struct NoJobHost;

impl JobHost for NoJobHost {
    fn emit(&self, _ev: JobEvent) {}
    fn cdn_token(&self, _req: TokenRequest) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn manifest_request_code(
        &self,
        _app_id: &str,
        _depot_id: &str,
        _manifest_id: &str,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }
}

/// `rustFinalize` with no depots (D-03): the ACF written, or `{preserved}` when a cancelled finalize
/// met an installed manifest. A Rust `{error}` fails as the TS writer's failure did.
pub fn finalize_without_download(
    ctx: &InstallCtx,
    app_id: &str,
    finalize: &FinalizeSpec,
    outcome: Option<&str>,
) -> Result<Value, Thrown> {
    let request = json!({
        "appId": app_id,
        "finalize": finalize,
        "depots": [],
        "outcome": outcome,
    });
    let res = ctx
        .jobs
        .run("depot_finalize", &request, Arc::new(NoJobHost))
        .map_err(Thrown::error)?;
    if let Some(error) = res.get("error") {
        let what = error
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| error.get("kind").and_then(Value::as_str))
            .unwrap_or("unknown");
        return Err(Thrown::error(format!(
            "depot_finalize failed for appId {app_id}: {what}"
        )));
    }
    Ok(res)
}

// ---------------------------------------------------------------------------------------------
// The outcome
// ---------------------------------------------------------------------------------------------

/// `logOutcome`: one line per job, every status. Parity sweeps and live UAT read it.
pub fn log_outcome(job: &DepotJobRequest, o: &Outcome) {
    let s = &o.stats;
    let status = match o.status {
        Status::Completed => "completed",
        Status::Error => "error",
        Status::Cancelled => "cancelled",
    };
    log::info!(
        "[depot-rust] outcome appId={} jobId={} mode={} status={status} acf={} vz={} vsza={} pk={} macho={} shebang={} elf={} collisions={} skipped={} bytes={} elapsedMs={}",
        job.app_id(),
        job.job_id(),
        job.as_value().get("mode").and_then(Value::as_str).unwrap_or_default(),
        o.acf.as_ref().map_or("none", |a| a.state_flags.as_str()),
        s.containers.vz,
        s.containers.vsza,
        s.containers.pk,
        s.macho_exec_applied,
        s.shebang_exec_applied,
        s.elf_exec_applied,
        s.path_collisions,
        o.skipped_depots.join(","),
        s.bytes_fetched,
        s.elapsed_ms
    );
}

/// `logFailureSummary` (quick 260927-tpm): on a failed job, the aggregate line with the file-failure
/// count, the classification and the primary failure.
fn log_failure_summary(ctx: &InstallCtx, app_id: &str, o: &Outcome) {
    if o.status != Status::Error || o.failures.is_empty() {
        return;
    }
    let failures = rust_failures_to_depot_failures(&o.failures);
    let Ok(primary) = select_primary_depot_failure(&failures) else {
        return;
    };
    let cause = primary
        .cause
        .clone()
        .unwrap_or_else(|| Thrown::Text(primary.error.clone()));
    let key = classify_depot_error(&cause, &ctx.catalog).classified_key;
    if let Ok(line) = format_download_failure_summary(app_id, &failures, key) {
        log::error!("{line}");
    }
}

/// D-UAT-09: the library entry reads incomplete and resumable (`steamlib_resume` `markIncomplete`).
/// `false` when the owner refused (logged); the caller that owns the install then writes it itself.
fn mark_incomplete(ctx: &InstallCtx, app_id: &str) -> bool {
    match ctx.owner.op(
        "steamlib_resume",
        json!({ "appId": app_id, "op": "markIncomplete" }),
    ) {
        Ok(_) => {
            log::info!(
                "downloadSteamDepotsRust: appId {app_id} abort raced a finished job; reporting cancelled and marked incomplete (90.4-05)"
            );
            true
        }
        Err(e) => {
            log::warn!(
                "downloadSteamDepotsRust: appId {app_id} abort raced a finished job but the entry was not marked incomplete: {e}"
            );
            false
        }
    }
}

/// The outcome of `downloadSteamDepotsRust` after a job ran.
///
/// - `skippedDepots`: the plan's key-level skips, then the job's manifest-level ones; but when every
///   depot of the job was refused at the manifest, the job failed for it and no list is reported.
/// - An abort raced against a committed update reports the job's own outcome (done), so the
///   follow-ups run.
/// - An abort raced against any other job that did not report cancelled reports cancelled (D-UAT-09),
///   with the job's delta when it has one. When that job had Completed, the library entry is also
///   marked incomplete here (90.4-05), and `marked_incomplete` says so.
pub fn map_outcome(
    ctx: &InstallCtx,
    job: &DepotJobRequest,
    refs: &PlanResult,
    outcome: &Value,
    aborted: bool,
) -> Result<DepotOutcome, Thrown> {
    let o: Outcome = serde_json::from_value(outcome.clone())
        .map_err(|_| Thrown::error("depot job: the outcome could not be read"))?;
    let app_id = job.app_id();
    log_outcome(job, &o);
    log_failure_summary(ctx, app_id, &o);
    let manifest_skipped = &o.skipped_depots;
    let skipped = if !manifest_skipped.is_empty() && manifest_skipped.len() == refs.depots.len() {
        None
    } else {
        Some(
            refs.skipped_depots
                .iter()
                .chain(manifest_skipped)
                .cloned()
                .collect::<Vec<_>>(),
        )
    };
    let committed = o.delta.as_ref().is_some_and(|d| d.committed);
    if aborted && committed {
        log::info!(
            "downloadSteamDepotsRust: appId {app_id} abort raced a committed update; reporting done so follow-ups run"
        );
    } else if aborted && o.status != Status::Cancelled {
        // 90.4-05 (c1-lib): a job that had already Completed when the abort reached it is still
        // reported cancelled, and the library entry now reads incomplete and resumable, as
        // `install_native` marks it (D-UAT-09), so the bridge download path leaves the same state. The
        // ACF is not rewritten: a later scan may read it installed, which is true. An aborted Error
        // stays cancelled with no mark.
        let marked_incomplete = o.status == Status::Completed && mark_incomplete(ctx, app_id);
        return Ok(DepotOutcome {
            status: DepotStatus::Cancelled,
            error: None,
            error_action: None,
            skipped_depots: skipped,
            delta: o.delta.clone(),
            repaired: None,
            classified: None,
            marked_incomplete,
        });
    }
    Ok(rust_outcome_to_depot_outcome(&o, skipped, &ctx.catalog))
}

// ---------------------------------------------------------------------------------------------
// downloadSteamDepotsRust
// ---------------------------------------------------------------------------------------------

/// `DownloadSteamDepotsOpts` for a whole run: the plan's options and the lease reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DownloadOpts {
    pub plan: PlanOpts,
    /// `sessionReason`; `user-install` when `None`.
    pub session_reason: Option<String>,
}

fn cancelled(skipped: Option<Vec<String>>) -> DepotOutcome {
    DepotOutcome {
        status: DepotStatus::Cancelled,
        error: None,
        error_action: None,
        skipped_depots: skipped,
        delta: None,
        repaired: None,
        classified: None,
        marked_incomplete: false,
    }
}

/// `downloadSteamDepotsRust`: lease, plan, content servers, the update's retired depots, one job run
/// through an [`InProcessJobHost`] fed to a [`ProgressMapper`], and the outcome. The lease is held for
/// the whole job (the host asks request codes on it) and released on every exit. Any failure before a
/// job finished is classified (a cancel reports cancelled); no job means no ACF write (D-11). `new_id`
/// names the job; production passes [`random_job_id`].
pub fn download_steam_depots(
    ctx: &InstallCtx,
    app_id: &str,
    opts: &DownloadOpts,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> DepotOutcome {
    let mut skipped: Option<Vec<String>> = None;
    let mut held: Option<LeaseGuard> = None;
    let out = (|| -> Result<DepotOutcome, Thrown> {
        let plan_err = |e: PlanError| e.to_thrown();
        assert_numeric_app_id(app_id).map_err(plan_err)?;
        // CR-02: the bridge sends its installdir straight from the sidecar; it must be one plain
        // directory name under `common/` before any lease, ACF or job is built from it. A blank one is
        // refused too: the sanitizer's fallback would put the job somewhere the caller did not name.
        let steamapps = &opts.plan.target_steamapps_dir;
        match sanitize_installdir(Some(&opts.plan.installdir), app_id, steamapps) {
            Ok(clean) if clean == opts.plan.installdir => {}
            Ok(_) => {
                log::warn!("downloadSteamDepots: rejected a blank installdir for appId {app_id}");
                return Err(Thrown::error(format!(
                    "downloadSteamDepots: rejected a blank installdir for appId {app_id} (traversal guard: the job root would be common/ itself)"
                )));
            }
            Err(e) => {
                log::warn!("downloadSteamDepots: rejected an unsafe installdir for appId {app_id}");
                return Err(Thrown::error(e.message));
            }
        }
        check_aborted(cancel).map_err(plan_err)?;
        let reason = opts.session_reason.as_deref().unwrap_or("user-install");
        let acquired = ctx.cm.acquire(reason, Some(app_id));
        let lease = PlanLease::from_acquired(&acquired);
        held = lease
            .as_ref()
            .map(|l| LeaseGuard::new(ctx.cm.clone(), l.lease_id));
        check_aborted(cancel).map_err(plan_err)?;
        let lease = match (lease, &acquired) {
            (Some(lease), _) => lease,
            (None, Acquired::Refused { refusal }) => {
                log::warn!(
                    "downloadSteamDepots: no authenticated Steam CM connection for appId {app_id} ({refusal})"
                );
                return Err(refused_error(app_id, refusal).to_thrown());
            }
            (None, Acquired::Granted { .. }) => return Err(Thrown::error("no lease")),
        };

        // A failure anywhere in the CM half ends here with no job started, so no ACF is written.
        let refs = build_depot_refs(ctx, &lease, app_id, &opts.plan, cancel).map_err(plan_err)?;
        skipped = Some(refs.skipped_depots.clone());
        let base_finalize = FinalizeSpec {
            steamapps_dir: steamapps.to_string_lossy().into_owned(),
            installdir: opts.plan.installdir.clone(),
            name: refs.name.clone(),
            buildid: (!refs.buildid.is_empty()).then(|| refs.buildid.clone()),
            last_owner: ctx.cm.persisted_steam_id64(),
            allow_full_ownership: false,
            beta_key: (refs.branch != "public").then(|| refs.branch.clone()),
        };

        if refs.depots.is_empty() {
            // An honest empty finalize: a dangling prior partial is never left unresolved.
            let outcome = cancel.is_cancelled().then_some("cancelled");
            let res = finalize_without_download(ctx, app_id, &base_finalize, outcome)?;
            if res.get("preserved").is_some() {
                log::info!(
                    "rustFinalize: appId {app_id} cancelled over an installed manifest (StateFlags={}); leaving it untouched",
                    crate::select::js::to_string(res.get("stateFlags"))
                );
            }
            return Ok(if cancel.is_cancelled() {
                cancelled(skipped.clone())
            } else {
                DepotOutcome {
                    status: DepotStatus::Done,
                    ..cancelled(skipped.clone())
                }
            });
        }

        let numeric_app_id: u32 = app_id
            .parse()
            .map_err(|_| Thrown::error("downloadSteamDepots: app id is not a CM id"))?;
        let hosts =
            get_content_server_hosts(ctx, lease.lease_id, numeric_app_id).map_err(plan_err)?;
        check_aborted(cancel).map_err(plan_err)?;
        // The Rust gate (can_write_full_ownership) checks the run's own outcome; only an abort that
        // already landed withholds permission here.
        let finalize = FinalizeSpec {
            allow_full_ownership: !cancel.is_cancelled(),
            ..base_finalize
        };

        // Phase 74: installed depots the new build dropped. A key that cannot be fetched drops that
        // retirement only; the update still runs.
        let mut retired = Vec::new();
        if let Some(old_gid_by_depot) = &opts.plan.old_gid_by_depot {
            let installed = read_acf_installed_depots(steamapps, app_id);
            let acf_dlc_owner = installed
                .iter()
                .flat_map(|i| i.installed_depots.iter())
                .filter_map(|d| Some((d.depot_id.clone(), d.dlc_app_id.clone()?)))
                .collect();
            let decision = decide_retirement(&RetireArgs {
                app_id: app_id.to_string(),
                old_gid_by_depot: old_gid_by_depot.clone(),
                refs: RetireRefs {
                    depots: refs
                        .depots
                        .iter()
                        .map(|d| RefDepot {
                            depot_id: d.depot_id.clone(),
                        })
                        .collect(),
                    skipped_depots: refs.skipped_depots.clone(),
                    branch_depot_ids: refs.branch_list.branch_depot_ids.clone(),
                    fetched_dlc_app_ids: refs.branch_list.fetched_dlc_app_ids.clone(),
                    branch_depot_list_complete: refs.branch_list.branch_depot_list_complete,
                },
                acf_dlc_owner,
                disabled_opt_in_depots: (!refs.opt_in_retired_depots.is_empty())
                    .then(|| refs.opt_in_retired_depots.clone()),
            });
            for r in &decision.retire {
                check_aborted(cancel).map_err(plan_err)?;
                match fetch_depot_key(ctx, lease.lease_id, &r.depot_id, &r.owner_app_id) {
                    Ok(key_hex) => retired.push(DepotRefEntry {
                        depot_id: r.depot_id.clone(),
                        gid: r.gid.clone(),
                        key_hex,
                        owner_app_id: r.owner_app_id.clone(),
                        appinfo_rank: None,
                    }),
                    Err(e) if cancel.is_cancelled() => return Err(e.to_thrown()),
                    Err(_) => log::warn!(
                        "downloadSteamDepots: no key for retired depot {} of appId {app_id}; its files are not removed this update",
                        r.depot_id
                    ),
                }
            }
            if !refs.branch_list.branch_depot_list_complete {
                log::info!(
                    "downloadSteamDepotsRust: appId {app_id} branch depot list incomplete; no depot retired this update (kept: {})",
                    decision.kept.iter().map(|k| k.depot_id.as_str()).collect::<Vec<_>>().join(",")
                );
            }
            log::info!(
                "downloadSteamDepotsRust: retire appId={app_id} candidates={} retired=[{}] kept=[{}]",
                old_gid_by_depot.len(),
                retired.iter().map(|d| d.depot_id.as_str()).collect::<Vec<_>>().join(","),
                decision
                    .kept
                    .iter()
                    .filter(|k| k.reason != crate::retire::KeptReason::Selected)
                    .map(|k| format!("{}:{}", k.depot_id, kept_reason(k.reason)))
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }

        let install_root = normalize_lexical(&steamapps.join("common").join(&opts.plan.installdir))
            .to_string_lossy()
            .into_owned();
        let job_id = new_id();
        let job = build_depot_job(&JobArgs {
            job_id: &job_id,
            app_id,
            mode: JobMode::Install,
            install_root: &install_root,
            refs: &refs.depots,
            hosts: &hosts,
            finalize: Some(&finalize),
            select_paths: None,
            old_gid_by_depot: opts.plan.old_gid_by_depot.as_deref(),
            retired_depots: &retired,
        });
        let host = job_host(
            ctx,
            &job,
            lease.lease_id,
            &refs.branch,
            ProgressOpts {
                update: opts.plan.old_gid_by_depot.is_some(),
                repair: false,
            },
        );
        let outcome =
            run_depot_job(ctx, "depot_job_run", &job, host, cancel).map_err(Thrown::error)?;
        map_outcome(ctx, &job, &refs, &outcome, cancel.is_cancelled())
    })();
    drop(held);
    out.unwrap_or_else(|err| {
        if cancel.is_cancelled() {
            return cancelled(skipped);
        }
        let mut classified = classify_depot_error(&err, &ctx.catalog);
        classified.timed_out = err.prop("isTimeout") == Some(&serde_json::json!(true));
        log::warn!(
            "downloadSteamDepots: rust install failed before a job finished for appId {app_id}"
        );
        DepotOutcome {
            status: DepotStatus::Error,
            error: Some(classified.message.clone()),
            error_action: Some(classified.action),
            skipped_depots: skipped,
            delta: None,
            repaired: None,
            classified: Some(classified),
            marked_incomplete: false,
        }
    })
}

/// The `KeptReason` word the retire log line prints.
fn kept_reason(reason: crate::retire::KeptReason) -> String {
    serde_json::to_value(reason)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// An [`InProcessJobHost`] for `job` on the held lease: request codes asked for each depot's owner
/// app on `branch`, events fed to a [`ProgressMapper`] for the job's app.
pub fn job_host(
    ctx: &InstallCtx,
    job: &DepotJobRequest,
    lease_id: u32,
    branch: &str,
    progress: ProgressOpts,
) -> Arc<InProcessJobHost> {
    let mapper = Mutex::new(ProgressMapper::new(
        job.app_id(),
        "steam",
        progress,
        ctx.frontend.clone(),
        ctx.clock.clone(),
    ));
    InProcessJobHost::with_scope(
        job.job_id().to_string(),
        lease_id,
        job.app_id().to_string(),
        CodeScope::from_request(job.as_value(), branch),
        ctx.cm.clone(),
        Box::new(move |ev| match mapper.lock() {
            Ok(mut m) => m.on_event(&ev),
            Err(e) => e.into_inner().on_event(&ev),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "fa4e00000000000000000000000000000000000000000000000000000000beef";

    fn entry() -> DepotRefEntry {
        DepotRefEntry {
            depot_id: "101".into(),
            gid: "9000".into(),
            key_hex: KEY.into(),
            owner_app_id: "100".into(),
            appinfo_rank: Some(0),
        }
    }

    #[test]
    fn no_key_bearing_struct_prints_its_key_in_debug() {
        let refs = [entry()];
        let hosts = ContentServerHosts::default();
        let finalize = FinalizeSpec {
            steamapps_dir: "/s".into(),
            installdir: "G".into(),
            name: "G".into(),
            buildid: Some("1".into()),
            last_owner: Some("76561197960265729".into()),
            allow_full_ownership: true,
            beta_key: None,
        };
        let args = JobArgs {
            job_id: "j",
            app_id: "100",
            mode: JobMode::Install,
            install_root: "/s/common/G",
            refs: &refs,
            hosts: &hosts,
            finalize: Some(&finalize),
            select_paths: None,
            old_gid_by_depot: None,
            retired_depots: &refs,
        };
        let job = build_depot_job(&args);
        assert_eq!(job.as_value()["depots"][0]["key"], json!(KEY));
        for dbg in [
            format!("{:?}", refs[0]),
            format!("{args:?}"),
            format!("{job:?}"),
            format!("{finalize:?}"),
        ] {
            assert!(dbg.contains("<redacted>"), "{dbg}");
            assert!(!dbg.contains("beef"), "{dbg}");
            assert!(!dbg.contains("76561197960265729"), "{dbg}");
        }
    }

    #[test]
    fn a_job_id_is_shaped_like_a_v4_uuid_and_unique() {
        let a = random_job_id();
        let b = random_job_id();
        assert_ne!(a, b);
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(
            parts.iter().map(|p| p.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(parts[2].starts_with('4'));
        assert!(matches!(
            parts[3].chars().next(),
            Some('8' | '9' | 'a' | 'b')
        ));
    }
}
