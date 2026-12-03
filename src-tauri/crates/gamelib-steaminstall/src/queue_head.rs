//! The download queue head (90.1-16): the Rust port of `queueHeadRevalidation.ts`
//! (`steamQueueHeadAlreadyInstalled`) and `library/manifestFlags.ts` (`readAppManifestFlags`,
//! `isCurrentFullInstall`).
//!
//! A persisted install queue head can become a complete install outside GameLib (the Steam client
//! took it over, or a manual install) while it waits. Starting it anyway ran a no-op job over the
//! finished tree, and cancelling that with Delete Files destroyed it (todo 2026-11-09). Before the
//! queue starts a Steam head it asks [`queue_head_already_installed`]; `true` drops the head, and the
//! breadcrumb is cleared through `LibOwner::op` (D-17) first.
//!
//! "False on any doubt": dropping is the safe direction only when the manifest proves it. An
//! unreadable or unparseable manifest, an unregistered library path, a failed breadcrumb clear and a
//! non-numeric app id all answer `false`, and the head runs as queued.

use std::path::Path;

use gamelib_steamfiles::acf;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::delete::is_numeric_app_id;
use crate::location::{normalize_lexical, steam_libraries};
use crate::ports::InstallCtx;
use crate::update::UpdateSettings;

/// StateFlags bit 2: Steam says the installed build is out of date.
const UPDATE_REQUIRED: u32 = 2;
/// StateFlags bit 4: fully installed.
const FULLY_INSTALLED: u32 = 4;

/// The queue element's install params. Only `path` is read; the rest of the `InstallArgs` the queue
/// carries is accepted and ignored, as the TS passed the whole object.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct QueueHeadParams {
    #[serde(default)]
    pub path: Option<Value>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What [`queue_head_already_installed`] takes: the golden `steamQueueHeadAlreadyInstalled` op's
/// `input`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QueueHeadArgs {
    pub app_id: String,
    #[serde(default)]
    pub params: QueueHeadParams,
}

impl QueueHeadArgs {
    /// Decodes the shell's payload: an unknown top-level member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<QueueHeadArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| crate::install::INVALID_ARGS.to_string())
    }
}

/// `readAppManifestFlags` + `isCurrentFullInstall`: the app's manifest in `steamapps_dir` parses, says
/// fully installed, does not say UpdateRequired, and names a real build. There is no offline source
/// for the live PICS build, so Steam's own UpdateRequired bit is the proxy for "not stale".
fn is_current_full_install(steamapps_dir: &Path, app_id: &str) -> bool {
    let read = acf::read_acf(&steamapps_dir.join(format!("appmanifest_{app_id}.acf")));
    let Some(record) = read.record.filter(|_| read.parsed) else {
        return false;
    };
    let Some(flags) = record.state_flags else {
        return false;
    };
    let buildid = record.buildid.unwrap_or_default();
    flags & FULLY_INSTALLED != 0
        && flags & UPDATE_REQUIRED == 0
        && !buildid.is_empty()
        && buildid != "0"
}

/// The `steamapps` the head targets, exactly: the breadcrumb's (the dir the last run resolved), else
/// `<params.path>/steamapps` when that path is a registered library root. `None` when neither holds,
/// so an intended second copy (bottle vs native) is never blocked by a guess.
fn exact_target(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &QueueHeadArgs,
) -> Option<std::path::PathBuf> {
    let breadcrumb = ctx.owner.entry(&args.app_id).and_then(|e| {
        e.get("install")?
            .get("steamResumeTargetSteamappsDir")
            .cloned()
    });
    match breadcrumb {
        Some(Value::String(dir)) if !dir.is_empty() => return Some(Path::new(&dir).to_path_buf()),
        // A truthy non-string made the TS `join` throw, which answered false.
        Some(other) if crate::resume::truthy(Some(&other)) => return None,
        _ => {}
    }
    let path = args.params.path.as_ref()?.as_str()?;
    if crate::select::js::trim(path).is_empty() {
        return None;
    }
    let resolved = normalize_lexical(Path::new(path));
    steam_libraries(&settings.default_steam_path)
        .iter()
        .any(|lib| normalize_lexical(Path::new(lib)) == resolved)
        .then(|| Path::new(path).join("steamapps"))
}

/// `steamQueueHeadAlreadyInstalled`: `true` when the head's exact target manifest is already a
/// current full install, after its breadcrumb was cleared; `false` on any doubt. Answers a bool.
pub fn queue_head_already_installed(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &QueueHeadArgs,
) -> Value {
    let app_id = args.app_id.as_str();
    if !is_numeric_app_id(app_id) {
        return json!(false);
    }
    let Some(steamapps_dir) = exact_target(ctx, settings, args) else {
        return json!(false);
    };
    if !is_current_full_install(&steamapps_dir, app_id) {
        return json!(false);
    }
    if ctx
        .owner
        .op("steamlib_resume", json!({ "appId": app_id, "op": "clear" }))
        .is_err()
    {
        log::warn!("Steam: queued install {app_id} is installed, but its breadcrumb was not cleared; keeping it queued");
        return json!(false);
    }
    log::info!(
        "{app_id} is a queued Steam install but its appmanifest is already a current full install — dropping it from the queue (todo 2026-11-09)"
    );
    json!(true)
}
