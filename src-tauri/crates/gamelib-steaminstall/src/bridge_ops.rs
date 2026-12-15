//! Bridge follow-up ops (90.1-18, SC3): the Rust port of the bridge-side depot job entry points,
//! `depotRust/install.ts` `downloadSteamDepotsRust` as the bridge install and update calls it,
//! `depotRust/verify.ts` `verifyInstalledDepotsRust` (bridge Verify) and `depotRust/secondary.ts`
//! (`downloadSelectedDepotFilesRust`, `resumeVerifyRust`, `prescreenBridgeDepotsRust`). The bridge
//! install, update, verify and restore paths (95-97) reach them through shims until they move.
//!
//! Each op holds the lease its TS entry point held (`user-install` or the caller's session reason,
//! `original-restore` for the select-files restore) for its whole run and releases it on every exit
//! (T-90.1-52). Each also registers with the shutdown token for as long as it runs, and a quit cancels
//! its job (the Rust shutdown contract).
//!
//! One deliberate change from the TS (T-90.1-50): [`select_files`] checks every requested path is
//! contained under the depot root before it takes a lease, and refuses a path outside it with the
//! unsafe-path copy, so no job is ever asked to write one. The TS passed the paths to the crate as
//! given and relied on the crate's own `path_traversal` refusal (`bridge_job--select-files-path-
//! outside-refused`, a 90.1-04 D-18 candidate).
//!
//! Secret hygiene (T-28-04): a job and a depot ref carry keys, so nothing here logs one. Log lines name
//! app and depot ids, counts and statuses only.

use std::path::PathBuf;

use gamelib_core::shutdown::Registrant;
use gamelib_depot::job::JobMode;
use gamelib_depot::outcome::{Outcome, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::errors::{
    classify_depot_error, rust_outcome_to_depot_outcome, DepotOutcome, DepotStatus, Thrown,
};
use crate::host::{CodeScope, InProcessJobHost};
use crate::install::{LeaseGuard, ShutdownWatch, USER_INSTALL};
use crate::job::{
    build_depot_job, download_steam_depots, job_host, log_outcome, random_job_id, run_depot_job,
    DownloadOpts, FinalizeSpec, JobArgs,
};
use crate::location::{normalize_lexical, sanitize_installdir};
use crate::plan::{
    assert_numeric_app_id, build_depot_refs, check_aborted, fetch_depot_key,
    get_content_server_hosts, refused_error, CancelToken, DepotRefEntry, PlanError, PlanLease,
    PlanOpts,
};
use crate::ports::{Acquired, InstallCtx};
use crate::progress::ProgressOpts;
use crate::redist::resolve_contained_path;

/// `prescreenBridgeDepotsRust` (D-51-06, D-02): the bridge's steam_api prescreen, one Windows plan and
/// one manifest summary over a `prescreen` lease. Already ported by 90.1-12; this is its op name.
pub use crate::plan::prescreen_bridge_depots as prescreen;

/// The registrant a bridge op holds while it runs.
const SHUTDOWN_NAME: &str = "steam-bridge-depot";
/// The lease reason of the original-DLL restore.
const ORIGINAL_RESTORE: &str = "original-restore";

/// `DownloadSteamDepotsOpts` as the bridge passes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDepotOpts {
    /// Required: `windows` for a bottle.
    pub os: String,
    #[serde(default)]
    pub language: Option<String>,
    /// An explicit beta branch; `None` resolves the user's choice.
    #[serde(default)]
    pub branch: Option<String>,
    /// The bottle's `steamapps`.
    pub target_steamapps_dir: PathBuf,
    pub installdir: String,
    /// The `defaultSteamPath` setting, for the localconfig.vdf beta-key read.
    #[serde(default)]
    pub default_steam_path: Option<String>,
    /// `sessionReason`; `user-install` when absent.
    #[serde(default)]
    pub session_reason: Option<String>,
    /// `delta.oldGidByDepot` as `[depotId, gid]` pairs in ACF order: `Some` makes the run an update.
    #[serde(default)]
    pub old_gid_by_depot: Option<Vec<(String, String)>>,
    /// `chosenOptInDlc`: the complete set of opt-in DLC the user wants.
    #[serde(default)]
    pub chosen_opt_in_dlc: Option<Vec<String>>,
}

impl BridgeDepotOpts {
    fn plan(&self) -> PlanOpts {
        PlanOpts {
            os: self.os.clone(),
            language: self.language.clone(),
            branch: self.branch.clone(),
            target_steamapps_dir: self.target_steamapps_dir.clone(),
            installdir: self.installdir.clone(),
            default_steam_path: self.default_steam_path.clone(),
            old_gid_by_depot: self.old_gid_by_depot.clone(),
            installed_depot_ids: None,
            chosen_opt_in_dlc: self.chosen_opt_in_dlc.clone(),
        }
    }

    /// `resolve(targetSteamappsDir, 'common', installdir)`.
    fn install_root(&self, installdir: &str) -> PathBuf {
        normalize_lexical(&self.target_steamapps_dir.join("common").join(installdir))
    }
}

/// Holds an op's registrant and its shutdown watch; dropped in field order, the watch first.
struct InFlight {
    _watch: ShutdownWatch,
    _registrant: Registrant,
}

fn in_flight(ctx: &InstallCtx, what: &'static str, app_id: &str, cancel: &CancelToken) -> InFlight {
    let registrant = ctx.shutdown.register(SHUTDOWN_NAME);
    let quit = cancel.clone();
    InFlight {
        _watch: ShutdownWatch::start_with(ctx, what, app_id, move || quit.cancel()),
        _registrant: registrant,
    }
}

fn outcome_of(status: DepotStatus) -> DepotOutcome {
    DepotOutcome {
        status,
        error: None,
        error_action: None,
        skipped_depots: None,
        delta: None,
        repaired: None,
        classified: None,
        marked_incomplete: false,
    }
}

fn error_outcome(message: impl Into<String>) -> DepotOutcome {
    DepotOutcome {
        error: Some(message.into()),
        ..outcome_of(DepotStatus::Error)
    }
}

/// A host for a job whose events the TS dropped (`onEvent: () => {}`): request codes still asked on
/// the held lease, for each depot's owner on `branch`.
fn quiet_host(
    ctx: &InstallCtx,
    job: &crate::job::DepotJobRequest,
    lease_id: u32,
    branch: &str,
) -> std::sync::Arc<InProcessJobHost> {
    InProcessJobHost::with_scope(
        job.job_id().to_string(),
        lease_id,
        job.app_id().to_string(),
        CodeScope::from_request(job.as_value(), branch),
        ctx.cm.clone(),
        Box::new(|_| {}),
    )
}

// ---------------------------------------------------------------------------------------------
// download_depots
// ---------------------------------------------------------------------------------------------

/// The bridge install or update: one app's depots into a bottle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDepotsArgs {
    pub app_id: String,
    pub opts: BridgeDepotOpts,
}

/// [`download_depots_with`] with a fresh cancel token and fresh job ids.
pub fn download_depots(ctx: &InstallCtx, args: &DownloadDepotsArgs) -> DepotOutcome {
    download_depots_with(ctx, args, &CancelToken::new(), &random_job_id)
}

/// `downloadSteamDepotsRust` as the bridge calls it: the plan, one install job (a chunk-level delta
/// from `oldGidByDepot` when the run is an update, with the installed depots the new build dropped
/// retired), its events fed to a progress mapper that reads `updating` with the planning and
/// committing contexts on an update, and the outcome. The lease is `sessionReason` (default
/// `user-install`), held for the whole job and released on every exit (`job::download_steam_depots`).
pub fn download_depots_with(
    ctx: &InstallCtx,
    args: &DownloadDepotsArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> DepotOutcome {
    let _in_flight = in_flight(ctx, "bridge depot download", &args.app_id, cancel);
    let opts = DownloadOpts {
        plan: args.opts.plan(),
        session_reason: args.opts.session_reason.clone(),
    };
    download_steam_depots(ctx, &args.app_id, &opts, cancel, new_id)
}

// ---------------------------------------------------------------------------------------------
// verify_installed_depots
// ---------------------------------------------------------------------------------------------

/// One `InstalledDepots` entry of the ACF, every id an exact digit string.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledDepot {
    pub depot_id: String,
    pub manifest: String,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub dlc_app_id: Option<String>,
}

/// The ACF's installed buildid and depots.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    #[serde(default)]
    pub buildid: Option<String>,
    #[serde(default)]
    pub depots: Vec<InstalledDepot>,
}

/// Bridge Verify of one installed app.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyArgs {
    pub app_id: String,
    pub opts: BridgeDepotOpts,
    pub installed: Installed,
}

/// [`verify_installed_depots_with`] with a fresh cancel token and fresh job ids.
pub fn verify_installed_depots(ctx: &InstallCtx, args: &VerifyArgs) -> DepotOutcome {
    verify_installed_depots_with(ctx, args, &CancelToken::new(), &random_job_id)
}

/// `verifyInstalledDepotsRust` (quick 261120-p2j): an `install`-mode job pinned to the ACF's
/// installed GIDs, so Rust SHA-1-checks every file the manifests own and re-fetches only the chunks
/// that fail. Every ref's GID is the installed manifest and the finalize carries the installed
/// buildid, so a verify never becomes an update. An installed depot the plan did not select gets its
/// key under its DLC app (or the app). The card reads `repairing`.
pub fn verify_installed_depots_with(
    ctx: &InstallCtx,
    args: &VerifyArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> DepotOutcome {
    let app_id = args.app_id.as_str();
    let _in_flight = in_flight(ctx, "bridge verify", app_id, cancel);
    let mut held: Option<LeaseGuard> = None;
    let out = verify_inner(ctx, args, cancel, new_id, &mut held);
    drop(held);
    out.unwrap_or_else(|err| {
        if cancel.is_cancelled() {
            return outcome_of(DepotStatus::Cancelled);
        }
        let classified = classify_depot_error(&err, &ctx.catalog);
        log::warn!("verifyInstalledDepots: failed before a job finished for appId {app_id}");
        DepotOutcome {
            error: Some(classified.message.clone()),
            error_action: Some(classified.action),
            classified: Some(classified),
            ..outcome_of(DepotStatus::Error)
        }
    })
}

fn verify_inner(
    ctx: &InstallCtx,
    args: &VerifyArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
    held: &mut Option<LeaseGuard>,
) -> Result<DepotOutcome, Thrown> {
    let app_id = args.app_id.as_str();
    let plan_err = |e: PlanError| e.to_thrown();
    assert_numeric_app_id(app_id).map_err(plan_err)?;
    check_aborted(cancel).map_err(plan_err)?;

    let steamapps = &args.opts.target_steamapps_dir;
    let Ok(installdir) = sanitize_installdir(Some(&args.opts.installdir), app_id, steamapps) else {
        log::warn!(
            "verifyInstalledDepots: rejected an unsafe installdir for appId {app_id}; no job run"
        );
        return Ok(error_outcome(
            "The install folder recorded for this game is not safe to use",
        ));
    };
    if args.installed.depots.is_empty() {
        return Ok(error_outcome(
            "The install manifest lists no installed depots to verify",
        ));
    }

    let reason = args.opts.session_reason.as_deref().unwrap_or(USER_INSTALL);
    let acquired = ctx.cm.acquire(reason, Some(app_id));
    let lease = PlanLease::from_acquired(&acquired);
    *held = lease
        .as_ref()
        .map(|l| LeaseGuard::new(ctx.cm.clone(), l.lease_id));
    check_aborted(cancel).map_err(plan_err)?;
    let lease = match (lease, &acquired) {
        (Some(lease), _) => lease,
        (None, Acquired::Refused { refusal }) => {
            return Err(Thrown::error(format!(
                "verifyInstalledDepots: no authenticated Steam CM connection available for appId {app_id} ({refusal})"
            )))
        }
        (None, Acquired::Granted { .. }) => return Err(Thrown::error("no lease")),
    };

    let plan = PlanOpts {
        installed_depot_ids: Some(
            args.installed
                .depots
                .iter()
                .map(|d| d.depot_id.clone())
                .collect(),
        ),
        ..args.opts.plan()
    };
    let refs = build_depot_refs(ctx, &lease, app_id, &plan, cancel).map_err(plan_err)?;
    let numeric: u32 = app_id
        .parse()
        .map_err(|_| Thrown::error("verifyInstalledDepots: app id is not a CM id"))?;
    let hosts = get_content_server_hosts(ctx, lease.lease_id, numeric).map_err(plan_err)?;
    check_aborted(cancel).map_err(plan_err)?;

    // Pin every installed depot to its installed manifest.
    let mut pinned: Vec<DepotRefEntry> = Vec::with_capacity(args.installed.depots.len());
    for d in &args.installed.depots {
        check_aborted(cancel).map_err(plan_err)?;
        if let Some(known) = refs.depots.iter().find(|r| r.depot_id == d.depot_id) {
            pinned.push(DepotRefEntry {
                gid: d.manifest.clone(),
                ..known.clone()
            });
            continue;
        }
        let owner = d.dlc_app_id.as_deref().unwrap_or(app_id);
        match fetch_depot_key(ctx, lease.lease_id, &d.depot_id, owner) {
            Ok(key_hex) => pinned.push(DepotRefEntry {
                depot_id: d.depot_id.clone(),
                gid: d.manifest.clone(),
                key_hex,
                owner_app_id: owner.to_string(),
                appinfo_rank: None,
            }),
            Err(e) if cancel.is_cancelled() => return Err(e.to_thrown()),
            Err(_) => {
                log::warn!(
                    "verifyInstalledDepots: no key for installed depot {} of appId {app_id}",
                    d.depot_id
                );
                return Ok(error_outcome(format!(
                    "Could not get the key for installed depot {}, so the game cannot be verified",
                    d.depot_id
                )));
            }
        }
    }

    let finalize = FinalizeSpec {
        steamapps_dir: steamapps.to_string_lossy().into_owned(),
        installdir: installdir.clone(),
        name: refs.name.clone(),
        // The installed build, never the plan's: a verify must not become an update.
        buildid: args.installed.buildid.clone(),
        last_owner: ctx.cm.persisted_steam_id64(),
        allow_full_ownership: !cancel.is_cancelled(),
        beta_key: (refs.branch != "public").then(|| refs.branch.clone()),
    };
    let install_root = args
        .opts
        .install_root(&installdir)
        .to_string_lossy()
        .into_owned();
    let job_id = new_id();
    let job = build_depot_job(&JobArgs {
        job_id: &job_id,
        app_id,
        mode: JobMode::Install,
        install_root: &install_root,
        refs: &pinned,
        hosts: &hosts,
        finalize: Some(&finalize),
        select_paths: None,
        old_gid_by_depot: None,
        retired_depots: &[],
    });
    let host = job_host(
        ctx,
        &job,
        lease.lease_id,
        &refs.branch,
        ProgressOpts {
            update: false,
            repair: true,
        },
    );
    let outcome = run_depot_job(ctx, "depot_job_run", &job, host, cancel).map_err(Thrown::error)?;
    let o: Outcome = serde_json::from_value(outcome)
        .map_err(|_| Thrown::error("depot job: the outcome could not be read"))?;
    log_outcome(&job, &o);
    let skipped = (!o.skipped_depots.is_empty()).then(|| o.skipped_depots.clone());
    if cancel.is_cancelled() && o.status != Status::Cancelled {
        return Ok(DepotOutcome {
            skipped_depots: skipped,
            ..outcome_of(DepotStatus::Cancelled)
        });
    }
    let out = verify_outcome(&o, skipped, &ctx.catalog);
    match out.repaired {
        // Fixed words and a count only (T-28-04): no path, no file name.
        Some(true) => log::info!(
            "verifyInstalledDepots: appId {app_id} repaired: {} chunks",
            o.stats.chunks_fetched
        ),
        Some(false) => log::info!("verifyInstalledDepots: appId {app_id} verified: clean"),
        None => {}
    }
    Ok(out)
}

/// The verify job's outcome as the UI sees it (owner decision 2, roadmap SC1): the job outcome mapped
/// as every other op's is, and a done one also says whether it repaired anything. `repaired` is read
/// from the job's own stats (T-95.3-03), never inferred from the planned size: true when it fetched
/// any chunk or byte. An errored or cancelled verify carries no answer.
fn verify_outcome(
    o: &Outcome,
    skipped: Option<Vec<String>>,
    catalog: &gamelib_i18n::Catalog,
) -> DepotOutcome {
    let mut out = rust_outcome_to_depot_outcome(o, skipped, catalog);
    if out.status == DepotStatus::Done {
        out.repaired = Some(o.stats.chunks_fetched > 0 || o.stats.bytes_fetched > 0);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// select_files
// ---------------------------------------------------------------------------------------------

/// The original-DLL restore: these depot paths only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectFilesArgs {
    pub app_id: String,
    pub opts: BridgeDepotOpts,
    /// Depot paths as the manifest spells them (`bin\steam_api64.dll`).
    pub select_paths: Vec<String>,
}

/// [`select_files_with`] with a fresh cancel token and fresh job ids.
pub fn select_files(ctx: &InstallCtx, args: &SelectFilesArgs) -> Value {
    select_files_with(ctx, args, &CancelToken::new(), &random_job_id)
}

fn select_result(status: &str, files: Value, error: Option<String>) -> Value {
    let mut out = json!({ "status": status, "files": files });
    if let Some(error) = error {
        out["error"] = json!(error);
    }
    out
}

/// `downloadSelectedDepotFilesRust`: one `select_files` job (no finalize, so no ACF) over an
/// `original-restore` lease, answering `{ status, files, error? }` and never failing. Every
/// requested path must resolve under the depot root (`<steamapps>/common/<installdir>`): a path
/// outside it is refused with the unsafe-path copy before any lease or job (T-90.1-50).
pub fn select_files_with(
    ctx: &InstallCtx,
    args: &SelectFilesArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Value {
    let app_id = args.app_id.as_str();
    if let Err(e) = assert_numeric_app_id(app_id) {
        let classified = classify_depot_error(&e.to_thrown(), &ctx.catalog);
        return select_result("error", json!([]), Some(classified.message));
    }
    let root = args.opts.install_root(&args.opts.installdir);
    if let Some(refused) = args
        .select_paths
        .iter()
        .find_map(|p| resolve_contained_path(&root, p).err())
    {
        log::warn!(
            "downloadSelectedDepotFiles: appId {app_id} asked for a path outside its depot root; no job run"
        );
        let classified = classify_depot_error(&Thrown::error(refused), &ctx.catalog);
        return select_result("error", json!([]), Some(classified.message));
    }

    let _in_flight = in_flight(ctx, "bridge file restore", app_id, cancel);
    let mut held: Option<LeaseGuard> = None;
    let out = select_inner(ctx, args, cancel, new_id, &mut held);
    drop(held);
    out.unwrap_or_else(|err| {
        if cancel.is_cancelled() {
            return select_result("cancelled", json!([]), None);
        }
        let classified = classify_depot_error(&err, &ctx.catalog);
        select_result("error", json!([]), Some(classified.message))
    })
}

fn select_inner(
    ctx: &InstallCtx,
    args: &SelectFilesArgs,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
    held: &mut Option<LeaseGuard>,
) -> Result<Value, Thrown> {
    let app_id = args.app_id.as_str();
    let plan_err = |e: PlanError| e.to_thrown();
    let acquired = ctx.cm.acquire(ORIGINAL_RESTORE, Some(app_id));
    let lease = match (PlanLease::from_acquired(&acquired), &acquired) {
        (Some(lease), _) => lease,
        (None, Acquired::Refused { refusal }) => {
            return Err(refused_error(app_id, refusal).to_thrown())
        }
        (None, Acquired::Granted { .. }) => return Err(Thrown::error("no lease")),
    };
    *held = Some(LeaseGuard::new(ctx.cm.clone(), lease.lease_id));
    check_aborted(cancel).map_err(plan_err)?;
    let refs =
        build_depot_refs(ctx, &lease, app_id, &args.opts.plan(), cancel).map_err(plan_err)?;
    if refs.depots.is_empty() || args.select_paths.is_empty() {
        return Ok(select_result("done", json!([]), None));
    }
    let numeric: u32 = app_id
        .parse()
        .map_err(|_| Thrown::error("downloadSelectedDepotFiles: app id is not a CM id"))?;
    let hosts = get_content_server_hosts(ctx, lease.lease_id, numeric).map_err(plan_err)?;
    check_aborted(cancel).map_err(plan_err)?;

    let install_root = args
        .opts
        .install_root(&args.opts.installdir)
        .to_string_lossy()
        .into_owned();
    let job_id = new_id();
    let job = build_depot_job(&JobArgs {
        job_id: &job_id,
        app_id,
        mode: JobMode::SelectFiles,
        install_root: &install_root,
        refs: &refs.depots,
        hosts: &hosts,
        finalize: None,
        select_paths: Some(&args.select_paths),
        old_gid_by_depot: None,
        retired_depots: &[],
    });
    let host = quiet_host(ctx, &job, lease.lease_id, &refs.branch);
    let outcome = run_depot_job(ctx, "depot_job_run", &job, host, cancel).map_err(Thrown::error)?;
    let o: Outcome = serde_json::from_value(outcome.clone())
        .map_err(|_| Thrown::error("depot job: the outcome could not be read"))?;
    log_outcome(&job, &o);
    let files = outcome
        .get("files")
        .filter(|f| f.is_array())
        .cloned()
        .unwrap_or_else(|| json!([]));
    if o.status == Status::Cancelled || cancel.is_cancelled() {
        return Ok(select_result("cancelled", files, None));
    }
    if o.status == Status::Error || !o.failures.is_empty() {
        let failed = Outcome {
            status: Status::Error,
            ..o
        };
        let mapped = rust_outcome_to_depot_outcome(&failed, None, &ctx.catalog);
        let error = mapped
            .error
            .unwrap_or_else(|| "download failed".to_string());
        return Ok(select_result("error", files, Some(error)));
    }
    Ok(select_result("done", files, None))
}

// ---------------------------------------------------------------------------------------------
// resume_verify
// ---------------------------------------------------------------------------------------------

/// `ResumeVerifyInput`: the bridge's startup resume of one interrupted install.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeVerifyArgs {
    pub app_id: String,
    pub target_steamapps_dir: PathBuf,
    /// Already sanitised by the caller.
    pub installdir: String,
    pub name: String,
    pub os: String,
    #[serde(default)]
    pub default_steam_path: Option<String>,
}

/// [`resume_verify_with`] with fresh job ids.
pub fn resume_verify(ctx: &InstallCtx, args: &ResumeVerifyArgs) -> Result<Value, PlanError> {
    resume_verify_with(ctx, args, &random_job_id)
}

/// `resumeVerifyRust` (D-13): one `verify_only` job finalized with full ownership allowed, so Rust
/// reconciles every file, heals modes and writes the honest ACF (4 only when everything verifies,
/// else 1026); no chunk is fetched. Answers `{ missing, allFilesVerified, allModesHealed, acf? }`. An
/// `Err` when no job could run, the job was cancelled, or it failed before it could finalize, so the
/// caller writes the honest-empty finalize. The `user-install` lease (D-18: not a resume reason) is
/// released on every exit; a quit cancels the job.
pub fn resume_verify_with(
    ctx: &InstallCtx,
    args: &ResumeVerifyArgs,
    new_id: &dyn Fn() -> String,
) -> Result<Value, PlanError> {
    let app_id = args.app_id.as_str();
    assert_numeric_app_id(app_id)?;
    let cancel = CancelToken::new();
    let _in_flight = in_flight(ctx, "bridge resume verify", app_id, &cancel);
    let acquired = ctx.cm.acquire(USER_INSTALL, Some(app_id));
    let lease = match (PlanLease::from_acquired(&acquired), &acquired) {
        (Some(lease), _) => lease,
        (None, Acquired::Refused { refusal }) => return Err(refused_error(app_id, refusal)),
        (None, Acquired::Granted { .. }) => return Err(PlanError::error("no lease")),
    };
    let held = LeaseGuard::new(ctx.cm.clone(), lease.lease_id);
    let out = resume_verify_on_lease(ctx, args, &lease, &cancel, new_id);
    drop(held);
    out
}

fn resume_verify_on_lease(
    ctx: &InstallCtx,
    args: &ResumeVerifyArgs,
    lease: &PlanLease,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Result<Value, PlanError> {
    let app_id = args.app_id.as_str();
    let opts = PlanOpts {
        os: args.os.clone(),
        target_steamapps_dir: args.target_steamapps_dir.clone(),
        installdir: args.installdir.clone(),
        default_steam_path: args.default_steam_path.clone(),
        ..PlanOpts::default()
    };
    let refs = build_depot_refs(ctx, lease, app_id, &opts, cancel)?;
    // Nothing to verify: the caller writes the honest-empty finalize instead.
    if refs.depots.is_empty() {
        return Err(PlanError::error("resume verify: no depots selected"));
    }
    let numeric: u32 = app_id
        .parse()
        .map_err(|_| PlanError::error("resume verify: app id is not a CM id"))?;
    let hosts = get_content_server_hosts(ctx, lease.lease_id, numeric)?;
    let finalize = FinalizeSpec {
        steamapps_dir: args.target_steamapps_dir.to_string_lossy().into_owned(),
        installdir: args.installdir.clone(),
        name: args.name.clone(),
        buildid: (!refs.buildid.is_empty()).then(|| refs.buildid.clone()),
        last_owner: ctx.cm.persisted_steam_id64(),
        allow_full_ownership: true,
        beta_key: (refs.branch != "public").then(|| refs.branch.clone()),
    };
    let install_root = normalize_lexical(
        &args
            .target_steamapps_dir
            .join("common")
            .join(&args.installdir),
    )
    .to_string_lossy()
    .into_owned();
    let job_id = new_id();
    let job = build_depot_job(&JobArgs {
        job_id: &job_id,
        app_id,
        mode: JobMode::VerifyOnly,
        install_root: &install_root,
        refs: &refs.depots,
        hosts: &hosts,
        finalize: Some(&finalize),
        select_paths: None,
        old_gid_by_depot: None,
        retired_depots: &[],
    });
    let host = quiet_host(ctx, &job, lease.lease_id, &refs.branch);
    let outcome =
        run_depot_job(ctx, "depot_job_run", &job, host, cancel).map_err(PlanError::error)?;
    let o: Outcome = serde_json::from_value(outcome)
        .map_err(|_| PlanError::error("resume verify: the outcome could not be read"))?;
    log_outcome(&job, &o);
    if o.status == Status::Cancelled {
        return Err(PlanError::error("resume verify job was cancelled"));
    }
    // The job failed before it could finalize (every depot blocked, say), so no ACF exists.
    if o.status == Status::Error && o.acf.is_none() {
        let first = o.failures.first().map_or("unknown", |f| f.message.as_str());
        return Err(PlanError::error(format!(
            "resume verify job failed before finalize: {first}"
        )));
    }
    let mut out = json!({
        "missing": o.missing.clone().unwrap_or_default(),
        "allFilesVerified": o.all_files_verified,
        "allModesHealed": o.all_modes_applied,
    });
    if let Some(acf) = &o.acf {
        out["acf"] = json!({ "stateFlags": acf.state_flags });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_i18n::Catalog;

    /// A job outcome with the given status and fetch counts.
    fn outcome(status: &str, chunks: u64, bytes: u64) -> Outcome {
        serde_json::from_value(json!({
            "jobId": "j", "status": status, "failures": [],
            "allFilesVerified": true, "allModesApplied": true,
            "attemptedDepots": [], "skippedDepots": [],
            "acf": null, "missing": null, "files": null,
            "stats": {
                "bytesFetched": bytes, "chunksFetched": chunks,
                "containers": { "vz": 0, "vsza": 0, "pk": 0 },
                "machoExecApplied": 0, "pathCollisions": 0, "elapsedMs": 1
            }
        }))
        .expect("a job outcome")
    }

    fn repaired_member(out: &DepotOutcome) -> Option<Value> {
        serde_json::to_value(out)
            .expect("serialises")
            .get("repaired")
            .cloned()
    }

    #[test]
    fn a_verify_that_fetched_chunks_answers_repaired() {
        let out = verify_outcome(&outcome("completed", 2, 2048), None, &Catalog::default());
        assert_eq!(out.status, DepotStatus::Done);
        assert_eq!(repaired_member(&out), Some(json!(true)));
    }

    #[test]
    fn a_verify_that_fetched_only_bytes_answers_repaired() {
        let out = verify_outcome(&outcome("completed", 0, 17), None, &Catalog::default());
        assert_eq!(repaired_member(&out), Some(json!(true)));
    }

    #[test]
    fn a_verify_that_fetched_nothing_answers_clean() {
        let out = verify_outcome(&outcome("completed", 0, 0), None, &Catalog::default());
        assert_eq!(out.status, DepotStatus::Done);
        assert_eq!(repaired_member(&out), Some(json!(false)));
    }

    #[test]
    fn an_errored_or_cancelled_verify_carries_no_repaired_member() {
        for status in ["error", "cancelled"] {
            let out = verify_outcome(&outcome(status, 3, 4096), None, &Catalog::default());
            assert_ne!(out.status, DepotStatus::Done, "{status}");
            assert_eq!(repaired_member(&out), None, "{status}");
        }
    }

    #[test]
    fn the_other_ops_outcomes_carry_no_repaired_member() {
        assert_eq!(repaired_member(&outcome_of(DepotStatus::Done)), None);
        assert_eq!(repaired_member(&error_outcome("x")), None);
        let mapped =
            rust_outcome_to_depot_outcome(&outcome("completed", 5, 5), None, &Catalog::default());
        assert_eq!(repaired_member(&mapped), None);
    }
}
