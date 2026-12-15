//! The renderer's view of a Steam game's update (90.1-17), ported from `updateInfo.ts`
//! `getSteamUpdateInfo` (Phase 74 plan 11, STEAM-01) and replayed from golden/update_estimate.
//!
//! It reads the owner's cached update state ([`LibOwner::update_state`]), falling back to one
//! anonymous, bounded detection pass when nothing is cached; a cached registered state is re-used only
//! while the native ACF still matches it, else re-detected. The size estimate is answered only when it
//! is already cached for the target build, or when the caller asked for it (`computeSize`, a user
//! click) on a stale bridge game: that is the only path here that takes a signed-in lease (through
//! [`crate::estimate`]; T-90.1-46). Free bytes are the bridge `steamapps` volume's, read the way the
//! TS `getDiskInfo` did (`df -P -k` on macOS and Linux, `Get-CimInstance Win32_LogicalDisk` on
//! Windows) through the shell's [`HelperRun`]. Never fails: any failure answers `null`. The reply shape
//! is the TS `SteamUpdateInfo` byte for byte (D-15).
//!
//! [`LibOwner::update_state`]: crate::ports::LibOwner::update_state
//! [`HelperRun`]: crate::ports::HelperRun

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::delete::is_numeric_app_id;
use crate::estimate::{estimate_bridge_update_resolved, EstimateArgs};
use crate::job::random_job_id;
use crate::plan::CancelToken;
use crate::ports::InstallCtx;
use crate::select::js;
use crate::update::{
    acf_reached_target, detect_updates, invalidate_update_state, read_acf_update_state, AcfSource,
    DetectArgs, UpdateSettings, STEAM_UPDATE_REFRESH_TIMEOUT_MS,
};
use crate::update_native::is_acf_update_pending;

/// What an update-info payload that does not decode answers.
pub const INVALID_ARGS: &str = "invalid-args";

/// The bound on the disk probe.
const DISK_PROBE_TIMEOUT_MS: u64 = 10_000;

/// The `getSteamUpdateInfo` input.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InfoArgs {
    pub app_id: String,
    #[serde(default)]
    pub compute_size: bool,
}

impl InfoArgs {
    /// Decodes the shell's payload strictly: an unknown member or a wrong type is refused.
    pub fn decode(value: &Value) -> Result<InfoArgs, String> {
        serde_json::from_value(value.clone()).map_err(|_| INVALID_ARGS.to_string())
    }
}

/// One detection pass for `app_id` alone, bounded by the refresh timeout: the state it answered.
fn detect_one(ctx: &InstallCtx, settings: &UpdateSettings, app_id: &str) -> Option<Value> {
    let states = detect_updates(
        ctx,
        settings,
        &DetectArgs {
            app_ids: Some(vec![app_id.to_string()]),
            force: false,
            timeout_ms: Some(STEAM_UPDATE_REFRESH_TIMEOUT_MS),
            prefetched_bridge_acf: None,
        },
    );
    states.as_array()?.first().cloned()
}

fn word<'a>(state: &'a Value, key: &str) -> Option<&'a str> {
    state.get(key).and_then(Value::as_str)
}

/// [`get_update_info_with`] with a random summary job id.
pub fn get_update_info(ctx: &InstallCtx, settings: &UpdateSettings, args: &InfoArgs) -> Value {
    get_update_info_with(ctx, settings, args, &random_job_id)
}

/// `getSteamUpdateInfo`: `{ kind, state, installedBuild, branch, targetBuild?, reason?, sizeError?,
/// estimate? }` or `null`. `new_id` names the estimate's summary job when `computeSize` runs one.
pub fn get_update_info_with(
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &InfoArgs,
    new_id: &dyn Fn() -> String,
) -> Value {
    let app_id = args.app_id.as_str();
    if !is_numeric_app_id(app_id) {
        return Value::Null;
    }
    let mut state = ctx.owner.update_state(app_id);
    match &state {
        None => state = detect_one(ctx, settings, app_id),
        Some(cached) if word(cached, "kind") == Some("registered") => {
            // The ACF is the source of truth for a registered game; a cached state goes stale the
            // moment Steam finishes an update (74 UAT 12). An unchanged ACF costs no network.
            let fields = read_acf_update_state(ctx, settings, app_id, AcfSource::Native);
            let unchanged = fields.as_ref().is_some_and(|f| {
                f.get("buildid") == cached.get("installedBuild")
                    && is_acf_update_pending(f) == cached.get("pending").is_some()
            });
            if !unchanged {
                match detect_one(ctx, settings, app_id) {
                    Some(fresh) => state = Some(fresh),
                    // The pass had nothing to re-derive from, but the ACF reached the target the cached
                    // `stale` state names (G-90.2-2-STALE): forget the state so this answer, the badge
                    // list and the next pass agree, and answer no state rather than a stale one.
                    None if fields
                        .as_ref()
                        .is_some_and(|f| acf_reached_target(f, cached)) =>
                    {
                        let _ = invalidate_update_state(ctx, app_id);
                        state = None;
                    }
                    None => {}
                }
            }
        }
        Some(_) => {}
    }
    let Some(state) = state else {
        return Value::Null;
    };

    let mut info = Map::new();
    for key in ["kind", "state", "installedBuild", "branch"] {
        info.insert(
            key.to_string(),
            state.get(key).cloned().unwrap_or(Value::Null),
        );
    }
    for key in ["targetBuild", "reason"] {
        if let Some(value) = state.get(key) {
            info.insert(key.to_string(), value.clone());
        }
    }

    let cached = state
        .get("estimate")
        .filter(|e| js::truthy(Some(e)))
        .filter(|e| e.get("targetBuild") == state.get("targetBuild"));
    let mut estimate = cached.map(|c| {
        json!({
            "downloadBytes": c.get("downloadBytes"),
            "peakBytes": c.get("peakBytes"),
            "oldManifestAvailable": c.get("oldManifestAvailable"),
            "isEstimate": true,
        })
    });

    let stale_bridge =
        word(&state, "kind") == Some("bridge") && word(&state, "state") == Some("stale");
    // The bridge context the estimate resolved, for the free-space probe below (one resolution per click).
    let mut resolved = None;
    if args.compute_size && stale_bridge {
        let (res, context) = estimate_bridge_update_resolved(
            ctx,
            settings,
            &EstimateArgs {
                app_id: app_id.to_string(),
                ..EstimateArgs::default()
            },
            &CancelToken::new(),
            new_id,
        );
        resolved = context;
        match res.get("error") {
            Some(error) => {
                info.insert("sizeError".to_string(), error.clone());
                estimate = None;
            }
            None => {
                estimate = Some(json!({
                    "downloadBytes": res.get("downloadBytes"),
                    "peakBytes": res.get("peakBytes"),
                    "oldManifestAvailable": res.get("oldManifestAvailable"),
                    "isEstimate": true,
                }));
            }
        }
    }
    if let Some(estimate) = estimate
        .as_mut()
        .filter(|_| stale_bridge && args.compute_size)
    {
        // A fresh estimate that succeeded resolved the context; with none there is no directory to probe,
        // and no second resolution is made to find one.
        if let Some(found) = &resolved {
            if let Some(free) = disk_free_bytes(ctx, &found.steamapps_dir) {
                estimate["freeBytes"] = js::number_value(free);
            }
        }
    }
    if let Some(estimate) = estimate {
        info.insert("estimate".to_string(), estimate);
    }
    Value::Object(info)
}

/// `findFirstExistingPath`: `path`, else its nearest existing ancestor, else the root.
fn first_existing(path: &Path) -> PathBuf {
    let mut at = path.to_path_buf();
    while !at.exists() {
        match at.parent() {
            Some(parent) if parent != at => at = parent.to_path_buf(),
            _ => break,
        }
    }
    at
}

/// `getDiskInfo(path).freeSpace`, or `None` when the probe fails (the TS caught it and left
/// `freeBytes` out). Public because the bridge crate's update op calls it in process (95.3-05, OD-H).
pub fn disk_free_bytes(ctx: &InstallCtx, path: &Path) -> Option<f64> {
    let timeout = Duration::from_millis(DISK_PROBE_TIMEOUT_MS);
    if ctx.platform == "win32" {
        let argv = [
            "powershell",
            "Get-CimInstance",
            "-Class",
            "Win32_LogicalDisk",
            "-Property",
            "Caption,FreeSpace,Size",
            "|",
            "Select-Object",
            "Caption,FreeSpace,Size",
            "|",
            "ConvertTo-Json",
            "-Compress",
        ];
        let out = ctx.helper.run(argv.map(str::to_string).to_vec(), timeout);
        if out.code != Some(0) {
            return None;
        }
        return Some(windows_free_space(&out.stdout, &path.to_string_lossy()));
    }
    let root = first_existing(path);
    let argv = vec![
        "df".to_string(),
        "-P".to_string(),
        "-k".to_string(),
        root.to_string_lossy().into_owned(),
    ];
    let out = ctx.helper.run(argv, timeout);
    if out.code != Some(0) {
        return None;
    }
    let line = out.stdout.split('\n').nth(1)?;
    let free_kib = line.split_whitespace().nth(3).unwrap_or("0");
    Some(js::string_to_number(free_kib) * 1024.0)
}

/// `getDiskInfo_windows`: the free space of the first disk whose caption `path` starts with, else 0. A
/// disk without media (no FreeSpace or Size) is skipped; output that does not parse reads as no disks.
fn windows_free_space(stdout: &str, path: &str) -> f64 {
    let disks = match serde_json::from_str::<Value>(stdout) {
        Ok(Value::Array(disks)) => disks,
        Ok(one @ Value::Object(_)) => vec![one],
        _ => Vec::new(),
    };
    let valid = |d: &Value| {
        d.get("Caption").is_some_and(Value::is_string)
            && ["FreeSpace", "Size"]
                .iter()
                .all(|k| matches!(d.get(*k), Some(Value::Number(_)) | Some(Value::Null)))
    };
    if !disks.iter().all(valid) {
        return 0.0;
    }
    for disk in &disks {
        let free = disk.get("FreeSpace").and_then(Value::as_f64).unwrap_or(0.0);
        let size = disk.get("Size").and_then(Value::as_f64).unwrap_or(0.0);
        if free == 0.0 || size == 0.0 {
            continue;
        }
        if path.starts_with(
            disk.get("Caption")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        ) {
            return free;
        }
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_free_space_reads_the_disk_the_path_is_on() {
        let one = r#"{"Caption":"C:","FreeSpace":1000,"Size":5000}"#;
        assert_eq!(windows_free_space(one, r"C:\Games"), 1000.0);
        let many = r#"[{"Caption":"C:","FreeSpace":null,"Size":null},{"Caption":"D:","FreeSpace":7,"Size":9}]"#;
        assert_eq!(windows_free_space(many, r"D:\x"), 7.0);
        assert_eq!(windows_free_space(many, r"E:\x"), 0.0);
        assert_eq!(windows_free_space("not json", r"C:\x"), 0.0);
    }
}
