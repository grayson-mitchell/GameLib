//! The native install terminal (90.1-15): the Rust port of `gameInstallDepot.ts`
//! (`installDepotDownload`, `runNativeDepotDownload` up to the adoption tail,
//! `runNativeDepotDownloadLeased`) and the resume breadcrumb writes it makes
//! (`library/resumeBreadcrumbs.ts`, `library/manifestFlags.ts` `readInstalledAtStart`).
//!
//! [`install`] runs, in the TS order: the client-ready gate, the run's in-flight push to the owner,
//! the `user-install` lease (held for the whole run and released by a drop guard on every exit), the
//! target, `installedAtStart`, the awaited `markStarted` breadcrumb, the plan and the job (through
//! `job::download_steam_depots`, an `InProcessJobHost` whose sink is a `ProgressMapper`), the outcome,
//! the breadcrumb clear, and answers `{ result, handoff? }`. The adoption tail (`probeSteamPid`,
//! InstallApp adoption, the pending-adoption record, the poll start) stays TS and runs from `handoff`.
//!
//! Every library write goes through `LibOwner::op` (D-17); the run holds a `ctx.shutdown` registrant for
//! exactly its duration (D-19). Secret hygiene (T-28-04): nothing here logs a path, a key or a lease
//! detail; log lines name the app id and a status word.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use gamelib_steamfiles::acf;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::errors::{classify_depot_error, DepotStatus, Thrown};
use crate::job::{download_steam_depots, random_job_id, DownloadOpts};
use crate::location::resolve_steam_install_target;
use crate::plan::{CancelToken, PlanOpts};
use crate::ports::{Acquired, InstallCm, InstallCtx};
use crate::update::UpdateSettings;

/// The lease reason a native install holds for its whole run.
pub const USER_INSTALL: &str = "user-install";

/// The registrant name a run holds in `ctx.shutdown` while it is in flight.
pub const SHUTDOWN_NAME: &str = "steam-install";

/// The TS `InstallArgs` members the install reads. Every other member the queue sends is kept but not
/// read (the TS passed the whole object through).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallArgsIn {
    /// The library the user picked; an override `resolveSteamInstallTarget` maps to a registered one.
    #[serde(default)]
    pub path: Option<String>,
    /// The opt-in DLC the user ticked (quick 261122-rgi). Only digit-only ids are used.
    #[serde(default)]
    pub steam_opt_in_dlc: Option<Vec<String>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The steampoll source a bottle or bridge install polls (`pollerSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PollerSource {
    Bottle,
    Bridge,
}

/// What [`install`] takes: the golden `install` op's `input`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallOpArgs {
    pub app_id: String,
    /// The depot OS the plan selects for (`macos`, `windows`, `linux`).
    pub os: String,
    /// The bottle or bridge `steamapps` a Windows install writes into, replacing the native target.
    #[serde(default)]
    pub target_steamapps_dir_override: Option<String>,
    #[serde(default)]
    pub poller_source: Option<PollerSource>,
    #[serde(default)]
    pub install_args: InstallArgsIn,
}

/// A per-boot run token, the TS `TokenedInFlightMap.nextToken`: positive, one per run, carried by the
/// run's `begin`, `aborted` and `end` pushes so the owner never mixes two runs of one app.
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// Releases the lease on every exit path, including an abort and a panic (the 90 IN-03 class).
struct LeaseGuard {
    cm: Arc<dyn InstallCm>,
    lease_id: u32,
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        self.cm.release(self.lease_id);
    }
}

/// An `InstallResult` with no optional member.
fn status(word: &str) -> Value {
    json!({ "status": word })
}

fn error_result(error: impl Into<String>) -> Value {
    json!({ "status": "error", "error": error.into() })
}

/// One `steamlib_session_native` push. A refusal is logged: the TS push was fire and forget.
fn push_session(ctx: &InstallCtx, app_id: &str, token: u64, op: &str) {
    let args = json!({ "appId": app_id, "token": token, "op": op });
    if ctx.owner.op("steamlib_session_native", args).is_err() {
        log::warn!("SteamGame: the owner refused the native-install {op} push for appId {app_id}");
    }
}

/// `readInstalledAtStart` (WR-07): whether the title already holds a full install when the job
/// starts. A manifest that exists but does not parse, or cannot be read, counts as installed (the
/// conservative side for the cancel-delete guard); only a missing manifest or a parsed one without
/// bit 4 is `false`.
pub fn read_installed_at_start(steamapps_dir: &Path, app_id: &str) -> bool {
    let read = acf::read_acf(&steamapps_dir.join(format!("appmanifest_{app_id}.acf")));
    if !read.exists {
        return false;
    }
    match read.record {
        Some(record) if read.parsed => record.state_flags.unwrap_or(0) & 4 != 0,
        _ => true,
    }
}

/// `install(ctx, args)`: a native depot install with fresh job ids. Answers `{ result, handoff? }`.
pub fn install(ctx: &InstallCtx, settings: &UpdateSettings, args: &InstallOpArgs) -> Value {
    install_with(ctx, settings, args, &random_job_id)
}

/// [`install`] with the job ids `new_id` names (a replay passes the oracle's `<UUID-n>` namer).
pub fn install_with(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &InstallOpArgs,
    new_id: &dyn Fn() -> String,
) -> Value {
    let _registrant = ctx.shutdown.register(SHUTDOWN_NAME);
    let token = NEXT_TOKEN.fetch_add(1, Ordering::SeqCst);
    let cancel = CancelToken::new();
    let app_id = args.app_id.as_str();

    let client = ctx.cm.ensure_client_ready(app_id);
    push_session(ctx, app_id, token, "begin");
    let answer = run_native(ctx, settings, args, &client, &cancel, new_id);
    push_session(ctx, app_id, token, "end");
    answer
}

/// `runNativeDepotDownload` after the in-flight registration: answers `{ result, handoff? }`.
fn run_native(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &InstallOpArgs,
    client: &Value,
    cancel: &CancelToken,
    new_id: &dyn Fn() -> String,
) -> Value {
    let app_id = args.app_id.as_str();
    if client.get("ready") != Some(&Value::Bool(true)) {
        return json!({ "result": error_result(format!("Steam client not ready for appId {app_id}")) });
    }

    let acquired = ctx.cm.acquire(USER_INSTALL, Some(app_id));
    let lease_id = match acquired {
        Acquired::Granted { lease_id, .. } => lease_id,
        Acquired::Refused { .. } => {
            return json!({ "result": error_result("not signed in") });
        }
    };
    let _lease = LeaseGuard {
        cm: ctx.cm.clone(),
        lease_id,
    };

    let resolved = match resolve_steam_install_target(
        ctx,
        &settings.default_steam_path,
        app_id,
        args.install_args.path.as_deref(),
    ) {
        Ok(resolved) => resolved,
        Err(e) => {
            let classified = classify_depot_error(&Thrown::error(e.to_string()), &ctx.catalog);
            return json!({ "result": error_result(classified.message) });
        }
    };
    let target = args
        .target_steamapps_dir_override
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| resolved.target_steamapps_dir.clone());

    // Pitfall 3 / 90 CR-01: the breadcrumb is on disk before the download starts, and a failed write
    // ends the run before any job.
    let installed_at_start = read_installed_at_start(&target, app_id);
    let mark = json!({
        "appId": app_id,
        "op": "markStarted",
        "targetSteamappsDir": target.to_string_lossy(),
        "installdir": resolved.installdir,
        "installedAtStart": installed_at_start,
    });
    if let Err(e) = ctx.owner.op("steamlib_resume", mark) {
        log::warn!("SteamGame: the install-start breadcrumb for appId {app_id} was not written; not downloading");
        return json!({ "result": error_result(e) });
    }

    let opts = DownloadOpts {
        plan: PlanOpts {
            os: args.os.clone(),
            target_steamapps_dir: target.clone(),
            installdir: resolved.installdir.clone(),
            default_steam_path: Some(settings.default_steam_path.clone()),
            ..PlanOpts::default()
        },
        session_reason: None,
    };
    let outcome = download_steam_depots(ctx, app_id, &opts, cancel, new_id);
    if outcome.status != DepotStatus::Done {
        return json!({ "result": status("abort") });
    }
    let clear = json!({ "appId": app_id, "op": "clear" });
    if let Err(e) = ctx.owner.op("steamlib_resume", clear) {
        return json!({ "result": error_result(e) });
    }
    let manifest_path = target.join(format!("appmanifest_{app_id}.acf"));
    json!({
        "result": status("done"),
        "handoff": {
            "manifestPath": manifest_path.to_string_lossy(),
            "skippedDepots": outcome.skipped_depots.unwrap_or_default(),
        },
    })
}
