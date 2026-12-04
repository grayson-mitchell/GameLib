//! The opt-in DLC a Steam game offers (90.1-17), ported from `optInDlc.ts` `getSteamOptInDlc` and
//! replayed from golden/update_estimate. Quick 261122-rgi (D-01, D-03): a DLC whose depots carry
//! `config.optionaldlc`, for the install dialog's ticks and the Install tab's switch rows.
//!
//! `installed` is read from the installed depots alone (D-03). `manage` says who may change an
//! installed copy: GameLib's delta updater runs on bridge installs only (Phase 74), so a
//! Steam-registered copy is read-only (`steam`), a bridge copy is GameLib's (`gamelib`), and no copy
//! is `not-installed`.
//!
//! It never opens a signed-in session (T-90.1-46): the appinfo comes from anonymous PICS first, else
//! from a session already open ([`InstallCm::acquire_open_licensed`], which never logs on); with
//! neither it answers `null`. Ownership needs the licence list, so it is `null` (unknown) without an
//! open session. Never fails: any failure answers `null`. The reply shape is the TS
//! `SteamOptInDlcInfo` byte for byte (D-15).
//!
//! [`InstallCm::acquire_open_licensed`]: crate::ports::InstallCm::acquire_open_licensed

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::bridge_facts::find_bridge_install_bottle;
use crate::delete::is_numeric_app_id;
use crate::estimate::bridge_update_context;
use crate::location::read_acf_installed_depots;
use crate::plan::{get_owned_sets, PlanLease, STEAM_PICS_BULK_TIMEOUT_MS, STEAM_PICS_TIMEOUT_MS};
use crate::ports::InstallCtx;
use crate::resume::host_depot_os;
use crate::select::{dlc_app_ids, js, list_opt_in_dlc};

/// What an opt-in payload that does not decode answers.
pub const INVALID_ARGS: &str = "invalid-args";

/// The `getSteamOptInDlc` input. `windows_build` picks the Windows depots for a game not installed
/// (the bridge install dialog). `is_native` is the shell's `SteamGame.isNative()` verdict, read only
/// for a Steam-registered copy (bottle eligibility is still the TS's, 90.1-17); absent reads as
/// native.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptInArgs {
    pub app_id: String,
    #[serde(default)]
    pub windows_build: bool,
    #[serde(default)]
    pub is_native: Option<bool>,
}

impl OptInArgs {
    /// Decodes the shell's payload strictly: an unknown member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<OptInArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| INVALID_ARGS.to_string())
    }
}

/// Which copy of the game exists and who may change it.
struct Copy {
    manage: &'static str,
    os: String,
    branch: String,
    installed_depot_ids: Vec<String>,
}

/// `resolveCopy`.
fn resolve_copy(ctx: &InstallCtx, args: &OptInArgs) -> Copy {
    let app_id = args.app_id.as_str();
    if find_bridge_install_bottle(&ctx.paths.home, app_id).is_some() {
        let found = bridge_update_context(ctx, app_id).ok();
        return Copy {
            manage: "gamelib",
            os: "windows".to_string(),
            branch: found
                .as_ref()
                .map_or_else(|| "public".to_string(), |c| c.branch.clone()),
            installed_depot_ids: found
                .map(|c| c.old_gid_by_depot.into_iter().map(|(id, _)| id).collect())
                .unwrap_or_default(),
        };
    }
    let entry = ctx.owner.entry(app_id);
    let install_path = entry
        .as_ref()
        .filter(|e| js::truthy(e.get("is_installed")))
        .and_then(|e| js::prop(e.get("install"), "install_path"))
        .filter(|p| js::truthy(Some(p)))
        .map(|p| js::to_string(Some(p)));
    if let Some(install_path) = install_path {
        // `dirname(dirname(installPath))`: `<library>/steamapps/common/<dir>` to `<library>/steamapps`.
        let steamapps = Path::new(&install_path)
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new(""));
        let acf = read_acf_installed_depots(steamapps, app_id);
        let os = if args.is_native.unwrap_or(true) {
            host_depot_os(ctx.platform)
        } else {
            "windows"
        };
        return Copy {
            manage: "steam",
            os: os.to_string(),
            branch: "public".to_string(),
            installed_depot_ids: acf
                .map(|a| a.installed_depots.into_iter().map(|d| d.depot_id).collect())
                .unwrap_or_default(),
        };
    }
    Copy {
        manage: "not-installed",
        os: if args.windows_build {
            "windows".to_string()
        } else {
            host_depot_os(ctx.platform).to_string()
        },
        branch: "public".to_string(),
        installed_depot_ids: Vec::new(),
    }
}

/// Which client answered the base appinfo; the DLC read goes to the same one.
#[derive(Clone, Copy)]
enum Reader {
    Anonymous,
    Lease(u32),
}

/// One PICS read of `apps` through `reader`, unwrapped to `result.apps`. A refusal, a timeout and a
/// typed failure are all `Err` (the TS read rejected).
fn read_apps(ctx: &InstallCtx, reader: Reader, apps: Vec<u32>, bound_ms: u64) -> Result<Value, ()> {
    let bound = Some(Duration::from_millis(bound_ms));
    let reply = match reader {
        Reader::Anonymous => ctx.cm.anon_product_info(apps, Vec::new(), true, bound),
        Reader::Lease(lease_id) => ctx.cm.product_info(lease_id, apps, Vec::new(), true, bound),
    }
    .map_err(|_| ())?;
    if reply.get("ok") != Some(&Value::Bool(true)) {
        return Err(());
    }
    Ok(js::prop(reply.get("result"), "apps")
        .cloned()
        .unwrap_or(Value::Null))
}

/// `isPublicOnlyEntry`: an anonymous answer without the real appinfo (a missing access token, or
/// Steam's `public_only` flag).
fn is_public_only_entry(entry: &Value) -> bool {
    if !entry.is_object() {
        return false;
    }
    if entry.get("missingToken") == Some(&Value::Bool(true)) {
        return true;
    }
    match entry.get("appinfo") {
        Some(appinfo @ Value::Object(_)) => {
            matches!(appinfo.get("public_only"), Some(Value::Bool(true)))
                || appinfo.get("public_only").and_then(Value::as_f64) == Some(1.0)
                || appinfo.get("public_only").and_then(Value::as_str) == Some("1")
        }
        _ => false,
    }
}

/// The base app's entry from a read answer when it carries appinfo.
fn base_entry(apps: &Value, app_id: &str) -> Option<Value> {
    let entry = js::prop(Some(apps), app_id)?;
    js::truthy(entry.get("appinfo")).then(|| entry.clone())
}

/// `getSteamOptInDlc`: `{ manage, entries: [{ appId, name, bytes, owned, installed }] }`, or `null`.
pub fn get_opt_in_dlc(ctx: &InstallCtx, args: &OptInArgs) -> Value {
    let app_id = args.app_id.as_str();
    if !is_numeric_app_id(app_id) {
        return Value::Null;
    }
    let Ok(numeric) = app_id.parse::<u32>() else {
        return Value::Null;
    };
    let copy = resolve_copy(ctx, args);
    // Never logs on: a session that is already open, or none.
    let lease = ctx.cm.acquire_open_licensed("user-install");
    let held = lease
        .as_ref()
        .map(|(lease_id, _)| crate::install::LeaseGuard::new(ctx.cm.clone(), *lease_id));
    let out = read_opt_in(ctx, app_id, numeric, &copy, lease.as_ref());
    drop(held);
    out.unwrap_or_else(|()| {
        log::warn!("getSteamOptInDlc: appId {app_id} failed");
        Value::Null
    })
}

/// The TS `try` body after the lease. `Ok(Null)` is the TS `return null` (no appinfo anywhere);
/// `Err` is a throw, which the caller logs and also answers `null`.
fn read_opt_in(
    ctx: &InstallCtx,
    app_id: &str,
    numeric: u32,
    copy: &Copy,
    lease: Option<&(u32, Option<Value>)>,
) -> Result<Value, ()> {
    let mut found: Option<(Reader, Value)> = None;
    if let Ok(apps) = read_apps(ctx, Reader::Anonymous, vec![numeric], STEAM_PICS_TIMEOUT_MS) {
        if let Some(entry) = base_entry(&apps, app_id).filter(|e| !is_public_only_entry(e)) {
            found = Some((Reader::Anonymous, entry));
        }
    }
    if found.is_none() {
        if let Some((lease_id, _)) = lease {
            let reader = Reader::Lease(*lease_id);
            let apps = read_apps(ctx, reader, vec![numeric], STEAM_PICS_TIMEOUT_MS)?;
            found = base_entry(&apps, app_id).map(|entry| (reader, entry));
        }
    }
    let Some((reader, entry)) = found else {
        return Ok(Value::Null);
    };
    let appinfo = entry.get("appinfo").cloned().unwrap_or(Value::Null);

    let ids = dlc_app_ids(Some(&appinfo));
    let mut dlc_infos = Map::new();
    if !ids.is_empty() {
        let wanted: Vec<u32> = ids
            .iter()
            .filter(|n| n.is_finite() && **n >= 0.0 && n.fract() == 0.0 && **n <= u32::MAX as f64)
            .map(|n| *n as u32)
            .collect();
        let apps = read_apps(ctx, reader, wanted, STEAM_PICS_BULK_TIMEOUT_MS)?;
        for id in ids {
            let key = js::number_to_string(id);
            if let Some(info) = js::prop(js::prop(Some(&apps), &key), "appinfo") {
                if js::truthy(Some(info)) {
                    dlc_infos.insert(key, info.clone());
                }
            }
        }
    }
    let listed = list_opt_in_dlc(
        &appinfo,
        Some(&Value::Object(dlc_infos)),
        app_id,
        &copy.os,
        Some(&copy.branch),
    );

    let owned = lease.and_then(|(lease_id, licenses)| {
        let plan_lease = PlanLease {
            lease_id: *lease_id,
            licenses: licenses.clone(),
        };
        get_owned_sets(ctx, &plan_lease)
            .map_err(|e| {
                log::warn!(
                    "getSteamOptInDlc: licence list unavailable for appId {app_id}: {}",
                    e.message
                );
            })
            .ok()
    });

    let entries: Vec<Value> = listed
        .iter()
        .map(|dlc| {
            let owned = owned.as_ref().map(|o| {
                o.owns_app(js::string_to_number(&dlc.app_id))
                    || dlc
                        .depot_ids
                        .iter()
                        .any(|d| o.owns_depot(js::string_to_number(d)))
            });
            json!({
                "appId": dlc.app_id,
                "name": dlc.name,
                "bytes": js::number_value(dlc.bytes),
                "owned": owned,
                "installed": dlc.depot_ids.iter().any(|d| copy.installed_depot_ids.contains(d)),
            })
        })
        .collect();
    Ok(json!({ "manage": copy.manage, "entries": entries }))
}
