//! Resume (90.1-16): the Rust port of `library/resume.ts` (`resumeInterruptedSteamInstall`,
//! `locateDownloadingTarget`, `buildResumeFinalizeOpts`), the verify half of `depotRust/secondary.ts`
//! (`resumeVerifyRust`) and `library/resumeBreadcrumbs.ts` (`getSteamResumeBreadcrumbAppIds`).
//!
//! [`resume_interrupted_install`] runs, in the TS order: the owner's `clearPending` (a refusal is
//! logged, never fatal), the target located from the app's ACF in a registered library, the installdir
//! sanitised (a hostile one is left untouched for Steam or the user to resolve: no verify job, no
//! finalize, so no manifest ever names a folder that does not exist), one `verify_only` depot job that
//! reconciles the files and writes the honest ACF itself (it never fetches a chunk: Pitfall 4, a resume
//! never re-downloads), the honest-empty `depot_finalize` only when that job could not write the ACF,
//! and the install poll. It never fails: the TS contract is that SteamGame.install() continues into
//! its own flow whatever happened here, so every failure is logged and the op answers `null`.
//!
//! Every library write goes through `LibOwner::op` (D-17). The op holds a `ctx.shutdown` registrant for
//! its duration, and a quit cancels the verify job (D-19); the honest-empty finalize still runs.
//! Secret hygiene (T-28-04): the job carries depot keys, so nothing here logs a job, a path or a key.

use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::delete::is_numeric_app_id;
use crate::host::{CodeScope, InProcessJobHost};
use crate::install::{start_install_poll, ShutdownWatch, USER_INSTALL};
use crate::job::{
    build_depot_job, finalize_without_download, log_outcome, random_job_id, run_depot_job,
    FinalizeSpec, JobArgs,
};
use crate::location::{
    normalize_lexical, read_acf_installdir, sanitize_installdir, steam_libraries,
};
use crate::plan::{
    build_depot_refs, get_content_server_hosts, CancelToken, PlanError, PlanLease, PlanOpts,
};
use crate::ports::InstallCtx;
use crate::update::UpdateSettings;

/// The registrant name the resume op holds in `ctx.shutdown` while it runs.
pub const SHUTDOWN_NAME: &str = "steam-resume";

/// What [`resume_interrupted_install`] takes: the golden `resumeInterruptedSteamInstall` op's `input`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResumeArgs {
    pub app_id: String,
}

impl ResumeArgs {
    /// Decodes the shell's payload strictly: an unknown member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<ResumeArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| crate::install::INVALID_ARGS.to_string())
    }
}

/// JS truthiness of a library field: a non-empty string, `true`, or a non-zero number.
pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::Array(_) | Value::Object(_)) => true,
        _ => false,
    }
}

/// `getSteamResumeBreadcrumbAppIds`: every library entry, in the owner's order, whose install-start
/// breadcrumb is present (both `steamResumeInstalldir` and `steamResumeTargetSteamappsDir` set).
/// A pure read over the owner: it cannot fail.
pub fn resume_breadcrumb_app_ids(ctx: &InstallCtx) -> Vec<String> {
    ctx.owner
        .app_ids()
        .into_iter()
        .filter(|app_id| {
            ctx.owner.entry(app_id).is_some_and(|entry| {
                let install = entry.get("install");
                truthy(install.and_then(|i| i.get("steamResumeInstalldir")))
                    && truthy(install.and_then(|i| i.get("steamResumeTargetSteamappsDir")))
            })
        })
        .collect()
}

/// Where the resume found the partial: the library's `steamapps`, the ACF's raw installdir and the
/// display name.
struct Target {
    steamapps_dir: PathBuf,
    installdir: String,
    name: String,
}

/// `locateDownloadingTarget`: the first registered library whose ACF for `app_id` names an installdir.
/// `None` when no ACF names one (removed since the scan, or a case-C partial with no ACF at all).
fn locate_downloading_target(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
) -> Option<Target> {
    steam_libraries(&settings.default_steam_path)
        .into_iter()
        .find_map(|library| {
            let steamapps_dir = normalize_lexical(&Path::new(&library).join("steamapps"));
            let installdir = read_acf_installdir(&steamapps_dir, app_id)?;
            let name = ctx
                .owner
                .entry(app_id)
                .and_then(|e| e.get("title").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_else(|| installdir.clone());
            Some(Target {
                steamapps_dir,
                installdir,
                name,
            })
        })
}

/// `hostSteamDepotOsForResume`: the host OS in Steam's depot `oslist` vocabulary. A resume is native
/// only, so never the bottle path's `windows` override.
pub(crate) fn host_depot_os(platform: &str) -> &'static str {
    match platform {
        "darwin" => "macos",
        "linux" => "linux",
        _ => "windows",
    }
}

/// `resumeVerifyRust`: one `verify_only` job over the partial. `Ok` when the job wrote the ACF;
/// `Err` (a message for the log line) when no job could run or it failed before it could finalize,
/// so the caller writes the honest-empty one. The lease is released before this returns, on every
/// path.
fn resume_verify(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
    target: &Target,
    installdir: &str,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Result<(), String> {
    if !is_numeric_app_id(app_id) {
        return Err(format!("Invalid appId: \"{app_id}\""));
    }
    let acquired = ctx.cm.acquire(USER_INSTALL, Some(app_id));
    let Some(lease) = PlanLease::from_acquired(&acquired) else {
        return Err(format!(
            "downloadSteamDepots: no authenticated Steam CM connection available for appId {app_id}"
        ));
    };
    let held = crate::install::LeaseGuard::new(ctx.cm.clone(), lease.lease_id);
    let out = verify_on_lease(
        ctx, settings, app_id, target, installdir, &lease, cancel, new_id,
    );
    drop(held);
    out
}

#[allow(clippy::too_many_arguments)]
fn verify_on_lease(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
    target: &Target,
    installdir: &str,
    lease: &PlanLease,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Result<(), String> {
    let plan_err = |e: PlanError| e.message;
    let opts = PlanOpts {
        os: host_depot_os(ctx.platform).to_string(),
        target_steamapps_dir: target.steamapps_dir.clone(),
        installdir: installdir.to_string(),
        default_steam_path: Some(settings.default_steam_path.clone()),
        ..PlanOpts::default()
    };
    let refs = build_depot_refs(ctx, lease, app_id, &opts, cancel).map_err(plan_err)?;
    if refs.depots.is_empty() {
        return Err("resume verify: no depots selected".to_string());
    }
    let numeric: u32 = app_id
        .parse()
        .map_err(|_| "resume verify: app id is not a CM id".to_string())?;
    let hosts = get_content_server_hosts(ctx, lease.lease_id, numeric).map_err(plan_err)?;
    let finalize = FinalizeSpec {
        steamapps_dir: target.steamapps_dir.to_string_lossy().into_owned(),
        installdir: installdir.to_string(),
        name: target.name.clone(),
        buildid: (!refs.buildid.is_empty()).then(|| refs.buildid.clone()),
        last_owner: ctx.cm.persisted_steam_id64(),
        allow_full_ownership: true,
        beta_key: (refs.branch != "public").then(|| refs.branch.clone()),
    };
    let install_root = normalize_lexical(&target.steamapps_dir.join("common").join(installdir))
        .to_string_lossy()
        .into_owned();
    let job_id = new_id();
    let job = build_depot_job(&JobArgs {
        job_id: &job_id,
        app_id,
        mode: gamelib_depot::job::JobMode::VerifyOnly,
        install_root: &install_root,
        refs: &refs.depots,
        hosts: &hosts,
        finalize: Some(&finalize),
        select_paths: None,
        old_gid_by_depot: None,
        retired_depots: &[],
    });
    // The TS ran this job with a no-op event sink: a resume verify shows no progress bar.
    let host = InProcessJobHost::with_scope(
        job.job_id().to_string(),
        lease.lease_id,
        app_id.to_string(),
        CodeScope::from_request(job.as_value(), &refs.branch),
        ctx.cm.clone(),
        Box::new(|_| {}),
    );
    let outcome = run_depot_job(ctx, "depot_job_run", &job, host, cancel)?;
    let parsed = serde_json::from_value::<gamelib_depot::outcome::Outcome>(outcome.clone()).ok();
    if let Some(o) = &parsed {
        log_outcome(&job, o);
    }
    let status = outcome.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "cancelled" {
        return Err("resume verify job was cancelled".to_string());
    }
    // The job failed before it could finalize (every depot blocked, say), so no ACF exists.
    let acf = outcome.get("acf").filter(|a| !a.is_null());
    if status == "error" && acf.is_none() {
        return Err("resume verify job failed before finalize".to_string());
    }
    log::info!(
        "Steam: rust resume verify for appId {app_id}: missing={} verified={} modesHealed={} StateFlags={}",
        outcome.get("missing").and_then(Value::as_array).map_or(0, Vec::len),
        outcome.get("allFilesVerified").and_then(Value::as_bool).unwrap_or(false),
        outcome.get("allModesApplied").and_then(Value::as_bool).unwrap_or(false),
        acf.and_then(|a| a.get("stateFlags"))
            .map_or_else(|| "none".to_string(), |s| crate::select::js::to_string(Some(s)))
    );
    Ok(())
}

/// `buildResumeFinalizeOpts`: the sanitised installdir, the verify, and the honest-empty finalize's
/// installdir when the verify did not write the ACF (`None` when it did). A hostile on-disk installdir
/// never reaches the job, and (90.5-03) nothing is finalized for it either: `None` also means a refused
/// installdir, so the ACF is left as it is and no manifest names the `app_<id>` fallback folder, which
/// was never created.
fn verify_or_finalize_target(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    app_id: &str,
    target: &Target,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Option<String> {
    let installdir = match sanitize_installdir(
        Some(&target.installdir),
        app_id,
        &target.steamapps_dir,
    ) {
        Ok(installdir) => installdir,
        Err(_) => {
            log::error!(
                "Steam: startup resume rejected a hostile on-disk installdir for appId {app_id}; leaving the manifest untouched"
            );
            return None;
        }
    };
    match resume_verify(ctx, settings, app_id, target, &installdir, cancel, new_id) {
        Ok(()) => None,
        Err(why) => {
            log::warn!(
                "Steam: startup resume verify failed for appId {app_id}, falling back to the honest-empty 1026 finalize: {why}"
            );
            Some(installdir)
        }
    }
}

/// `resumeInterruptedSteamInstall` with fresh job ids. Answers `null`, always.
pub fn resume_interrupted_install(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &ResumeArgs,
) -> Value {
    resume_interrupted_install_with(ctx, settings, args, &random_job_id)
}

/// [`resume_interrupted_install`] with the job ids `new_id` names (a replay passes `<UUID-n>`).
pub fn resume_interrupted_install_with(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &ResumeArgs,
    new_id: &dyn Fn() -> String,
) -> Value {
    let app_id = args.app_id.as_str();
    // WR-04 (a TF-19-2 sibling): the id names `appmanifest_<id>.acf` in every library below, so a
    // non-digit one is refused before any owner push, path or poll is built from it (`null`, which
    // the TS contract allows). It is not logged: it could be anything.
    if !is_numeric_app_id(app_id) {
        log::warn!("Steam: resume refused a non-numeric appId");
        return Value::Null;
    }
    let _registrant = ctx.shutdown.register(SHUTDOWN_NAME);
    let cancel = CancelToken::new();
    let _watch = {
        let cancel = cancel.clone();
        ShutdownWatch::start_with(ctx, "resume", app_id, move || cancel.cancel())
    };

    // This call IS the resume attempt: the pending marker is cleared up front, and a refusal does not
    // stop the resume the user asked for (the owner's next reconcile clears it).
    if ctx
        .owner
        .op(
            "steamlib_resume",
            json!({ "appId": app_id, "op": "clearPending" }),
        )
        .is_err()
    {
        log::warn!("Steam: could not clear the pending-resume flag for appId {app_id}");
    }

    if let Some(target) = locate_downloading_target(ctx, settings, app_id) {
        if let Some(installdir) =
            verify_or_finalize_target(ctx, settings, app_id, &target, &cancel, new_id)
        {
            let finalize = FinalizeSpec {
                steamapps_dir: target.steamapps_dir.to_string_lossy().into_owned(),
                installdir,
                name: target.name.clone(),
                buildid: None,
                last_owner: ctx.cm.persisted_steam_id64(),
                allow_full_ownership: false,
                beta_key: None,
            };
            match finalize_without_download(ctx, app_id, &finalize, None) {
                Ok(res) if res.get("preserved").is_some() => log::info!(
                    "Steam: resume finalize for appId {app_id} found an installed manifest (StateFlags={}); leaving it untouched",
                    crate::select::js::to_string(res.get("stateFlags"))
                ),
                Ok(_) => {}
                Err(_) => log::warn!(
                    "Steam: resume finalize failed for appId {app_id}, will still watch"
                ),
            }
        }
    }

    if start_install_poll(ctx, settings, app_id, json!({})).is_err() {
        log::warn!("Steam: resumeInterruptedSteamInstall could not start the install poll for appId {app_id}");
    }
    Value::Null
}
