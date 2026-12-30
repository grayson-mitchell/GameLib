//! `resolveBridgeLaunchExe` (`bridge/launchTarget.ts`): the absolute path of a bridge title's Windows launch
//! executable, as `runWineCommand`'s first argument takes it.
//!
//! The source order is the TypeScript's (`launchTarget.ts`, Phase 54), and nothing else:
//!
//! 1. offline at launch with a stored target: the stored target alone (G25), no CM call at all;
//! 2. anonymous PICS (`PICS_TIMEOUT`), which never logs on: an answer with a Windows launch entry that is
//!    not `public_only` is taken;
//! 3. a `public_only` or failed anonymous answer falls to an already-open signed-in session
//!    (`acquire_open`, never a new logon; the lease is released on every exit through steaminstall's
//!    `LeaseGuard`), whose answer is taken `public_only` or not;
//! 4. the stored target, the last fallback.
//!
//! The stored target and the PICS answer are untrusted (T-95-01, T-95-23): the appId must be digits and fit a
//! `u32`, the installdir goes through the install crate's `sanitize_installdir_from` (denylist and
//! containment), and an executable with a `..` segment, a drive colon or a NUL answers `None`, never a path
//! outside the bottle. Every source goes through the same refusals, and every refusal answers `None`.
//!
//! A PICS answer with an installdir is recorded in `.bridge.launchTarget` (`verdict::set_launch_target`, the
//! `.bridge` sub-record only), but only when the answer passed those refusals: the TypeScript wrote the raw
//! PICS values first and refused them on the next read, so one denylisted answer replaced a good stored
//! target with one that could never resolve. Recorded in `launch_exe/deltas.json`.
//!
//! Logs app ids and counts only, never a path, an installdir or a token (T-95-26, T-28-04).

use std::path::{Path, PathBuf};
use std::time::Duration;

use gamelib_steaminstall::bridge_facts::{
    bottle_steamapps_dir, bridge_bottle_name_for, find_bridge_install_bottle,
};
use gamelib_steaminstall::install::LeaseGuard;
use gamelib_steaminstall::location::{
    is_public_only_entry, sanitize_installdir_from, InstalldirSource, OPEN_SESSION_REASON,
    PICS_TIMEOUT,
};
use gamelib_steaminstall::plan::STEAM_PICS_BULK_TIMEOUT_MS;
use serde_json::Value;

use crate::ports::BridgeCtx;
use crate::verdict::{
    read_bridge_verdict, set_auto_cloud, set_launch_target, zod_len_ok, LaunchTarget,
};

/// The branch a launch entry is resolved for when no installed branch is known (`DEFAULT_LAUNCH_BRANCH`).
pub const DEFAULT_LAUNCH_BRANCH: &str = "public";

/// The Windows launch entry as PICS spells it (raw executable, installdir).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsLaunch {
    pub executable: String,
    pub installdir: Option<String>,
    /// PICS `config.launch.<n>.workingdir`: relative to the install dir, usually absent.
    pub workingdir: Option<String>,
    /// PICS `config.launch.<n>.arguments`, raw. Portal needs its `-game portal`: without it the engine looks for `hl2`.
    pub arguments: Option<String>,
}

/// `Object.values` over a PICS `config.launch`: integer-like keys ascending, then the rest. The member
/// order of a parsed `Value` is sorted, so `"10"` would sort ahead of `"2"` without this.
pub fn launch_entries(launch: &Value) -> Vec<&Value> {
    match launch {
        Value::Array(items) => items.iter().collect(),
        Value::Object(map) => {
            let mut indexed: Vec<(u32, &Value)> = Vec::new();
            let mut named: Vec<&Value> = Vec::new();
            for (key, value) in map {
                match array_index(key) {
                    Some(index) => indexed.push((index, value)),
                    None => named.push(value),
                }
            }
            indexed.sort_by_key(|(index, _)| *index);
            indexed
                .into_iter()
                .map(|(_, value)| value)
                .chain(named)
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A JS array index: canonical decimal digits (no leading zero), below `2^32 - 1`.
fn array_index(key: &str) -> Option<u32> {
    if key.is_empty()
        || !key.bytes().all(|b| b.is_ascii_digit())
        || (key.len() > 1 && key.starts_with('0'))
    {
        return None;
    }
    key.parse::<u32>().ok().filter(|index| *index != u32::MAX)
}

/// `launchEntryAppliesToBranch`: an entry with no (or a blank) `config.betakey` applies to every branch;
/// otherwise the comma-separated list must name `branch`.
pub fn applies_to_branch(entry: &Value, branch: &str) -> bool {
    let Some(betakey) = entry["config"]["betakey"].as_str() else {
        return true;
    };
    if betakey.trim().is_empty() {
        return true;
    }
    betakey.split(',').any(|key| key.trim() == branch)
}

/// `launchEntryTypeRank`: lower sorts first. The `default` launch option, then an untyped entry, then the
/// rest.
pub fn type_rank(entry: &Value) -> u8 {
    match &entry["type"] {
        Value::String(kind) if kind == "default" => 0,
        Value::Null => 1,
        Value::String(kind) if kind.is_empty() => 1,
        _ => 2,
    }
}

/// An entry's `config.oslist`: the tag, `""` for an absent one (the untagged tier), `None` for a value that
/// is not a string (never taken).
fn oslist(entry: &Value) -> Option<&str> {
    match &entry["config"]["oslist"] {
        Value::String(os) => Some(os.as_str()),
        Value::Null => Some(""),
        _ => None,
    }
}

/// `pickWindowsLaunch`: prefer an explicit windows-tagged entry; fall back to a single untagged entry (no
/// `oslist`) for Windows-only titles that do not tag it at all (D-UAT-24-03). Never a mac or linux tagged
/// entry. Only entries that apply to the public branch are considered, a `betakey`-gated dev entry listed
/// first never shadows the public one, and within a tier the `type: "default"` entry wins (the sort is
/// stable, so PICS order decides between equal ranks).
pub fn pick_windows_launch(appinfo: Option<&Value>) -> Option<WindowsLaunch> {
    let appinfo = appinfo?;
    let mut entries: Vec<&Value> = launch_entries(&appinfo["config"]["launch"])
        .into_iter()
        .filter(|entry| {
            entry["executable"].as_str().is_some_and(|e| !e.is_empty())
                && applies_to_branch(entry, DEFAULT_LAUNCH_BRANCH)
        })
        .collect();
    entries.sort_by_key(|entry| type_rank(entry));
    let chosen = entries
        .iter()
        .find(|entry| oslist(entry) == Some("windows"))
        .or_else(|| entries.iter().find(|entry| oslist(entry) == Some("")))?;
    let non_empty = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    Some(WindowsLaunch {
        executable: chosen["executable"].as_str()?.to_string(),
        installdir: appinfo["config"]["installdir"].as_str().map(str::to_string),
        workingdir: non_empty(&chosen["workingdir"]),
        // A control character or an oversized string is dropped, so it can neither reach the command line nor keep the rest
        // of the target from being stored.
        arguments: non_empty(&chosen["arguments"])
            .filter(|a| !a.chars().any(char::is_control) && zod_len_ok(a)),
    })
}

/// Whether an app's `ufs.savefiles` names a folder Steam syncs for the Windows build (Auto-Cloud). A rule with no
/// `platforms` applies everywhere; one that names only other systems does not count.
pub fn uses_auto_cloud(appinfo: &Value) -> bool {
    let names_windows = |platform: &Value| {
        platform
            .as_str()
            .is_some_and(|p| ["windows", "all"].contains(&p.to_ascii_lowercase().as_str()))
    };
    appinfo["ufs"]["savefiles"]
        .as_object()
        .is_some_and(|rules| {
            rules
                .values()
                .filter(|rule| rule.is_object())
                .any(|rule| match &rule["platforms"] {
                    Value::Object(platforms) if !platforms.is_empty() => {
                        platforms.values().any(names_windows)
                    }
                    _ => true,
                })
        })
}

/// `uses_auto_cloud` of one PICS entry; `None` when the entry holds no app info or only its public half, where a
/// missing `ufs` says nothing.
fn auto_cloud_of(entry: Option<&Value>) -> Option<bool> {
    let appinfo = entry?.get("appinfo").filter(|a| a.is_object())?;
    (!is_public_only_entry(entry)).then(|| uses_auto_cloud(appinfo))
}

/// Records the Auto-Cloud answer. Never fails the caller, as [`record_launch`].
fn record_auto_cloud(ctx: &BridgeCtx, app_id: &str, auto_cloud: Option<bool>) {
    let Some(auto_cloud) = auto_cloud else { return };
    if set_auto_cloud(ctx.store.as_ref(), app_id, auto_cloud).is_err() {
        log::warn!("resolveBridgeLaunchExe: recording Auto-Cloud failed for appId {app_id}");
    }
}

/// One PICS read's answer: the Windows launch entry (if any), whether the token-gated half was withheld, and
/// whether the game uses Auto-Cloud (`None`: not known).
struct LaunchAnswer {
    auto_cloud: Option<bool>,
    launch: Option<WindowsLaunch>,
    public_only: bool,
}

/// `readLaunch`: one bounded PICS read. A rejected read, a timeout or a facade `ok:false` counts as
/// `public_only` with no entry.
fn read_launch(reply: Result<Value, String>, key: &str, app_id: &str) -> LaunchAnswer {
    let result = match reply {
        Ok(reply) if reply["ok"] == Value::Bool(true) => reply["result"].clone(),
        _ => {
            log::warn!("resolveBridgeLaunchExe: getProductInfo failed for appId {app_id}");
            return LaunchAnswer {
                auto_cloud: None,
                launch: None,
                public_only: true,
            };
        }
    };
    let entry = result["apps"].get(key).filter(|e| !e.is_null());
    LaunchAnswer {
        auto_cloud: auto_cloud_of(entry),
        launch: pick_windows_launch(entry.and_then(|e| e.get("appinfo"))),
        public_only: is_public_only_entry(entry),
    }
}

/// An installdir and executable that passed the refusals, ready to join under a bottle's `steamapps`.
struct SafeLaunch {
    installdir: String,
    segments: Vec<String>,
}

/// The refusals every source goes through (T-95-23): the executable's segments and the sanitised installdir.
/// `None` for an unsafe one.
fn safe_launch(
    app_id: &str,
    executable: &str,
    installdir: Option<&str>,
    steamapps: &Path,
) -> Option<SafeLaunch> {
    let segments = executable_segments(executable)?
        .into_iter()
        .map(str::to_string)
        .collect();
    match sanitize_installdir_from(InstalldirSource::Pics, installdir, app_id, steamapps) {
        Ok(installdir) => Some(SafeLaunch {
            installdir,
            segments,
        }),
        Err(_) => {
            log::warn!("resolveBridgeLaunchExe: rejected an unsafe installdir for appId {app_id}");
            None
        }
    }
}

/// `resolveBridgeBottleName` and `getBottleSteamappsDir`: the `steamapps` of the bottle an existing install
/// lives in, else of the per-game bottle its own install will create. Every `getBridgeBottleSettings` arm
/// (DRM runner, fallback engine, stock) keeps this name.
fn bridge_steamapps(ctx: &BridgeCtx, app_id: &str) -> Option<PathBuf> {
    let home = &ctx.paths.user_home;
    let bottle =
        find_bridge_install_bottle(home, app_id).or_else(|| bridge_bottle_name_for(app_id))?;
    Some(bottle_steamapps_dir(home, &bottle))
}

/// A numeric app id that fits a `u32` (a Steam app id never exceeds it), as its PICS key.
fn pics_app_id(app_id: &str) -> Option<u32> {
    if !numeric_app_id(app_id) {
        return None;
    }
    app_id.parse::<u32>().ok()
}

/// What the stored target answers as a `WindowsLaunch`.
fn from_stored(target: LaunchTarget) -> WindowsLaunch {
    WindowsLaunch {
        executable: target.executable,
        installdir: Some(target.installdir),
        workingdir: target.workingdir,
        arguments: target.arguments,
    }
}

/// Records a PICS answer's launch entry, the `.bridge` sub-record only. Never fails the caller: a refused
/// or failed write is logged by app id and the resolve goes on. `true` when the store holds the target
/// afterwards; `false` for an answer without an installdir, a refused member and an app with no
/// `steam_metadata` entry (the owner creates entries, this crate never does).
fn record_launch(ctx: &BridgeCtx, app_id: &str, launch: &WindowsLaunch) -> bool {
    let Some(installdir) = launch.installdir.as_deref().filter(|d| !d.is_empty()) else {
        return false;
    };
    let target = LaunchTarget {
        executable: launch.executable.clone(),
        installdir: installdir.to_string(),
        workingdir: launch.workingdir.clone(),
        arguments: launch.arguments.clone(),
    };
    match set_launch_target(ctx.store.as_ref(), app_id, &target) {
        Ok(held) => held,
        Err(_) => {
            log::warn!(
                "resolveBridgeLaunchExe: recording the launch target failed for appId {app_id}"
            );
            false
        }
    }
}

/// The absolute path of `app_id`'s launch executable under its bridge bottle, in the source order of the
/// module doc. `None` for a non-numeric appId, no answer anywhere, or an unsafe installdir or executable.
///
/// `offline` is the caller's "no network at launch" flag: with a stored target it answers from it alone,
/// so the launch does not wait for a CM connect to fail (G25). It never opens a logon.
///
/// Shutdown (G-95-2, the Rust shutdown contract): once the app-wide token is cancelled, a PICS read not yet
/// started is skipped (the stored-target fallback still answers: it is a store read) and the `.bridge` write
/// is never started. These reads are already bounded (`PICS_TIMEOUT`, 25 s each); one in flight at quit keeps
/// the op's `steambridge` registrant, and `run_exit` abandons and names it at the drain deadline. That is the
/// contract's overrun path, not a new wait.
pub fn resolve_launch_exe(ctx: &BridgeCtx, app_id: &str, offline: bool) -> Option<PathBuf> {
    let Some(numeric) = pics_app_id(app_id) else {
        log::warn!("resolveBridgeLaunchExe: rejected a non-numeric appId");
        return None;
    };
    let key = numeric.to_string();
    let quitting = || ctx.shutdown.token().is_cancelled();

    let mut launch: Option<WindowsLaunch> = None;
    let mut from_pics = false;
    let mut auto_cloud: Option<bool> = None;

    if offline {
        if let Some(stored) = stored_launch_target(ctx, app_id) {
            log::info!(
                "resolveBridgeLaunchExe: offline at launch for appId {app_id}, using the stored launch target without a CM logon"
            );
            launch = Some(from_stored(stored));
        }
    }

    if launch.is_none() && !quitting() {
        let answer = read_launch(
            ctx.cm
                .anon_product_info(vec![numeric], Vec::new(), true, Some(PICS_TIMEOUT)),
            &key,
            app_id,
        );
        if answer.launch.is_some() && !answer.public_only {
            auto_cloud = answer.auto_cloud;
            launch = answer.launch;
            from_pics = true;
        }
    }

    if launch.is_none() && !quitting() {
        if let Some(lease) = ctx.cm.acquire_open(OPEN_SESSION_REASON) {
            let held = LeaseGuard::new(ctx.cm.clone(), lease);
            // A quit that began while the lease was being acquired: release it and read nothing.
            if !quitting() {
                let answer = read_launch(
                    ctx.cm
                        .product_info(lease, vec![numeric], Vec::new(), true, Some(PICS_TIMEOUT)),
                    &key,
                    app_id,
                );
                if answer.launch.is_some() {
                    auto_cloud = answer.auto_cloud;
                    launch = answer.launch;
                    from_pics = true;
                }
            }
            drop(held);
        }
    }

    if launch.is_none() {
        if let Some(stored) = stored_launch_target(ctx, app_id) {
            log::info!(
                "resolveBridgeLaunchExe: PICS unavailable for appId {app_id}, using the stored launch target"
            );
            launch = Some(from_stored(stored));
        }
    }

    let Some(launch) = launch else {
        log::warn!("resolveBridgeLaunchExe: no windows launch entry found for appId {app_id}");
        return None;
    };

    let steamapps = bridge_steamapps(ctx, app_id)?;
    let safe = safe_launch(
        app_id,
        &launch.executable,
        launch.installdir.as_deref(),
        &steamapps,
    )?;
    // G-95-2: the `.bridge` write is never started once shutdown has begun.
    if from_pics && !quitting() {
        record_launch(ctx, app_id, &launch);
        record_auto_cloud(ctx, app_id, auto_cloud);
    }
    let mut path = steamapps.join("common").join(safe.installdir);
    for segment in safe.segments {
        path.push(segment);
    }
    Some(path)
}

/// `containWorkingDir`: a PICS `workingdir` (relative to the install dir, either separator) as an absolute
/// directory contained in `install_root`. `install_root` itself when there is no workingdir, `None` when the
/// value is unsafe (absolute, drive-lettered, a NUL, or a `..` segment), so the caller falls back to the
/// install root. A `.` segment is dropped, as the TypeScript's `resolve` collapses it.
pub fn contain_working_dir(install_root: &Path, workingdir: Option<&str>) -> Option<PathBuf> {
    let Some(workingdir) = workingdir.filter(|w| !w.is_empty()) else {
        return Some(install_root.to_path_buf());
    };
    let drive_lettered = {
        let mut chars = workingdir.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':')
    };
    let segments: Vec<&str> = workingdir
        .split(['\\', '/'])
        .filter(|segment| !segment.is_empty())
        .collect();
    if drive_lettered
        || workingdir.starts_with(['/', '\\'])
        || workingdir.contains('\0')
        || segments.contains(&"..")
    {
        return None;
    }
    let mut path = install_root.to_path_buf();
    for segment in segments.into_iter().filter(|segment| *segment != ".") {
        path.push(segment);
    }
    Some(path)
}

/// `resolveBridgeLaunchWorkingDir`: the directory a bridge game's process starts in. Real Steam starts a
/// game in its install root (or the launch entry's `workingdir`), not in the exe's own directory. Reads the
/// stored target [`resolve_launch_exe`] recorded moments earlier, so it needs no PICS round trip. `None`
/// when there is no stored target or its installdir is unsafe; an unsafe `workingdir` answers the install
/// root.
pub fn resolve_launch_working_dir(ctx: &BridgeCtx, app_id: &str) -> Option<PathBuf> {
    if !numeric_app_id(app_id) {
        return None;
    }
    let stored = stored_launch_target(ctx, app_id)?;
    let steamapps = bridge_steamapps(ctx, app_id)?;
    let installdir = match sanitize_installdir_from(
        InstalldirSource::Pics,
        Some(&stored.installdir),
        app_id,
        &steamapps,
    ) {
        Ok(installdir) => installdir,
        Err(_) => {
            log::warn!(
                "resolveBridgeLaunchWorkingDir: rejected an unsafe installdir for appId {app_id}"
            );
            return None;
        }
    };
    let install_root = steamapps.join("common").join(installdir);
    match contain_working_dir(&install_root, stored.workingdir.as_deref()) {
        Some(contained) => Some(contained),
        None => {
            log::warn!(
                "resolveBridgeLaunchWorkingDir: ignoring unsafe workingdir for appId {app_id}, using the install root"
            );
            Some(install_root)
        }
    }
}

/// `splitLaunchArguments`: a whitespace split that honours double quotes. No shell semantics.
pub fn split_launch_arguments(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut has = false;
    for ch in raw.chars() {
        if ch == '"' {
            in_quote = !in_quote;
            has = true;
        } else if !in_quote && ch.is_whitespace() {
            if has {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
            has = false;
        } else {
            cur.push(ch);
            has = true;
        }
    }
    if has {
        out.push(cur);
    }
    out
}
/// The arguments Steam starts `app_id`'s exe with, from the stored target [`resolve_launch_exe`] recorded moments earlier.
/// None for no stored target, no arguments, or a stored value with a control character.
pub fn resolve_launch_arguments(ctx: &BridgeCtx, app_id: &str) -> Vec<String> {
    stored_launch_target(ctx, app_id)
        .and_then(|target| target.arguments)
        .filter(|raw| !raw.chars().any(char::is_control))
        .map(|raw| split_launch_arguments(&raw))
        .unwrap_or_default()
}

/// `backfillBridgeLaunchTargets`: records a launch target for every installed bridge appId that lacks one,
/// from ONE bulk PICS read on the session `lease_id` names, which the caller already holds (a lease Refresh
/// or sign-in opened). It never acquires or releases a lease and never opens a logon, and it never fails:
/// a failed read answers 0. A numeric id with a stored target is left alone, an answer without an installdir
/// or with an unsafe installdir or executable records nothing, and neither does an id with no
/// `steam_metadata` entry. Answers the recorded count.
///
/// Shutdown (WR-02, the Rust shutdown contract): the Refresh that owns `lease_id` stops waiting at the app-wide
/// token but keeps the lease for a short grace so this worker can end. Once the token is cancelled no PICS read
/// starts and no `.bridge` write starts; the one read already in flight is bounded by `STEAM_PICS_BULK_TIMEOUT_MS`.
pub fn backfill_launch_targets(ctx: &BridgeCtx, lease_id: u32, app_ids: &[String]) -> usize {
    let quitting = || ctx.shutdown.token().is_cancelled();
    if quitting() {
        return 0;
    }
    let missing: Vec<(u32, &str)> = app_ids
        .iter()
        .filter_map(|id| Some((pics_app_id(id)?, id.as_str())))
        .filter(|(_, id)| {
            read_bridge_verdict(ctx.store.as_ref(), id)
                .is_none_or(|v| v.launch_target.is_none() || v.auto_cloud.is_none())
        })
        .collect();
    if missing.is_empty() {
        return 0;
    }

    let reply = ctx.cm.product_info(
        lease_id,
        missing.iter().map(|(numeric, _)| *numeric).collect(),
        Vec::new(),
        true,
        Some(Duration::from_millis(STEAM_PICS_BULK_TIMEOUT_MS)),
    );
    let result = match reply {
        Ok(reply) if reply["ok"] == Value::Bool(true) => reply["result"].clone(),
        _ => {
            log::warn!("backfillBridgeLaunchTargets: bulk PICS read failed");
            return 0;
        }
    };

    let mut recorded = 0;
    for (numeric, id) in missing {
        if quitting() {
            break;
        }
        let entry = result["apps"].get(numeric.to_string());
        record_auto_cloud(ctx, id, auto_cloud_of(entry));
        let Some(launch) = pick_windows_launch(entry.and_then(|e| e.get("appinfo"))) else {
            continue;
        };
        if launch.installdir.as_deref().is_none_or(str::is_empty) {
            continue;
        }
        let Some(steamapps) = bridge_steamapps(ctx, id) else {
            continue;
        };
        if safe_launch(
            id,
            &launch.executable,
            launch.installdir.as_deref(),
            &steamapps,
        )
        .is_none()
        {
            continue;
        }
        if record_launch(ctx, id, &launch) {
            recorded += 1;
        }
    }
    log::info!(
        "resolveBridgeLaunchExe: backfilled {recorded} launch targets from the held Steam session"
    );
    recorded
}

/// `NUMERIC_APP_ID` (`/^\d+$/`): any run of ASCII digits.
fn numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The stored `.bridge.launchTarget` of `app_id`, `None` for no record, a record that fails the shape, or
/// a record without a target (`readBridgeVerdict(...)?.launchTarget`).
fn stored_launch_target(ctx: &BridgeCtx, app_id: &str) -> Option<LaunchTarget> {
    read_bridge_verdict(ctx.store.as_ref(), app_id)?.launch_target
}

/// The executable's segments: PICS writes Windows separators (`Binaries\Win32\XComGame.exe`), and some
/// titles write `/`, so both split. An empty or `.` segment is dropped (what Node's `join` collapses); a
/// `..` segment, a drive colon or a NUL refuses the whole executable.
pub fn executable_segments(executable: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    for segment in executable.split(['\\', '/']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains([':', '\0']) {
            return None;
        }
        out.push(segment);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{BridgePaths, BridgeStore};
    use serde_json::{json, Map, Value};
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    /// A store scripted from a map of appId to `.bridge` record.
    struct Scripted(Mutex<BTreeMap<String, Value>>);

    impl BridgeStore for Scripted {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.0.lock().unwrap().get(app_id).cloned()
        }
        fn replace_bridge_record(
            &self,
            _app_id: &str,
            _record: Option<Value>,
        ) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    fn ctx_with(home: &Path, records: &[(&str, Value)]) -> BridgeCtx {
        let map = records
            .iter()
            .map(|(id, record)| (id.to_string(), record.clone()))
            .collect();
        BridgeCtx {
            store: Arc::new(Scripted(Mutex::new(map))),
            paths: BridgePaths {
                user_home: home.to_path_buf(),
                built_shim86: home.join("steam_api.dll"),
                built_shim64: home.join("steam_api64.dll"),
            },
            scans: Arc::new(crate::prod::InProcessScans),
            cm: Arc::new(crate::ports::test_support::NoCm),
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        }
    }

    fn target(executable: &str, installdir: &str) -> Value {
        json!({ "launchTarget": { "executable": executable, "installdir": installdir } })
    }

    /// A CM that counts every PICS read and session acquire it is asked for. PICS reads answer `pics` when it is set;
    /// everything else answers as down.
    #[derive(Default)]
    struct CountingCm {
        calls: std::sync::atomic::AtomicUsize,
        pics: Option<Value>,
    }

    impl CountingCm {
        fn calls(&self) -> usize {
            self.calls.load(std::sync::atomic::Ordering::SeqCst)
        }
        fn hit(&self) {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        fn pics(&self) -> Result<Value, String> {
            self.hit();
            self.pics.clone().ok_or_else(|| "down".to_string())
        }
    }

    impl gamelib_steaminstall::ports::InstallCm for CountingCm {
        fn acquire(&self, _: &str, _: Option<&str>) -> gamelib_steaminstall::ports::Acquired {
            self.hit();
            gamelib_steaminstall::ports::Acquired::Refused {
                refusal: "not-signed-in".to_string(),
            }
        }
        fn acquire_open(&self, _: &str) -> Option<u32> {
            self.hit();
            None
        }
        fn release(&self, _: u32) {}
        fn licenses(&self, _: u32) -> Result<Value, String> {
            self.hit();
            Err("down".to_string())
        }
        fn product_info(
            &self,
            _: u32,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            self.pics()
        }
        fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
            self.hit();
            Err("down".to_string())
        }
        fn manifest_request_code(
            &self,
            _: u32,
            _: u32,
            _: u32,
            _: String,
            _: String,
        ) -> Result<Value, String> {
            self.hit();
            Err("down".to_string())
        }
        fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
            self.hit();
            Err("down".to_string())
        }
        fn anon_product_info(
            &self,
            _: Vec<u32>,
            _: Vec<u32>,
            _: bool,
            _: Option<std::time::Duration>,
        ) -> Result<Value, String> {
            self.pics()
        }
        fn ensure_client_ready(&self, _: &str) -> Value {
            self.hit();
            json!({ "status": "needs-install", "ready": false })
        }
        fn persisted_steam_id64(&self) -> Option<String> {
            None
        }
    }

    /// A store that answers one stored target and counts every write.
    struct WriteCounting(Value, std::sync::atomic::AtomicUsize);

    impl BridgeStore for WriteCounting {
        fn bridge_record(&self, _: &str) -> Option<Value> {
            Some(self.0.clone())
        }
        fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
            self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(true)
        }
    }

    /// G-95-2: once shutdown has begun no PICS read starts and no `.bridge` write starts; the stored target
    /// still answers.
    #[test]
    fn a_cancelled_resolve_makes_no_pics_read_and_no_write() {
        let home = tempfile::tempdir().unwrap();
        let cm = Arc::new(CountingCm::default());
        let store = Arc::new(WriteCounting(
            target("g.exe", "G"),
            std::sync::atomic::AtomicUsize::new(0),
        ));
        let mut ctx = ctx_with(home.path(), &[]);
        ctx.store = store.clone();
        ctx.cm = cm.clone();
        let _ = ctx.shutdown.drain(std::time::Duration::ZERO);
        let exe = resolve_launch_exe(&ctx, "70", false).expect("the stored target answers");
        assert_eq!(
            exe,
            default_steamapps(home.path(), "GameLibSteamBridge-70")
                .join("common")
                .join("G")
                .join("g.exe")
        );
        assert_eq!(cm.calls(), 0, "no PICS read and no session acquire");
        assert_eq!(store.1.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    /// WR-02: once shutdown has begun the backfill makes no PICS read at all (it is the worker the Refresh keeps its
    /// lease open for, so it must end promptly), and before shutdown the same call does read, so the skip is proved.
    #[test]
    fn a_cancelled_backfill_makes_no_pics_read_and_an_uncancelled_one_does() {
        let home = tempfile::tempdir().unwrap();
        let ids = ["10", "20"].map(String::from);
        let cm = Arc::new(CountingCm::default());
        let mut ctx = ctx_with(home.path(), &[]);
        ctx.cm = cm.clone();
        assert_eq!(backfill_launch_targets(&ctx, 7, &ids), 0);
        assert_eq!(cm.calls(), 1, "an uncancelled backfill reads once");

        let cm = Arc::new(CountingCm::default());
        let mut ctx = ctx_with(home.path(), &[]);
        ctx.cm = cm.clone();
        let _ = ctx.shutdown.drain(std::time::Duration::ZERO);
        assert_eq!(backfill_launch_targets(&ctx, 7, &ids), 0);
        assert_eq!(cm.calls(), 0, "a cancelled backfill reads nothing");
    }

    /// The same resolve before shutdown reads PICS (the anonymous read, then the open session), so the test
    /// above proves the skip and not a resolve that never reads.
    #[test]
    fn an_uncancelled_resolve_still_reads_pics() {
        let home = tempfile::tempdir().unwrap();
        let cm = Arc::new(CountingCm::default());
        let mut ctx = ctx_with(home.path(), &[("70", target("g.exe", "G"))]);
        ctx.cm = cm.clone();
        assert!(resolve_launch_exe(&ctx, "70", false).is_some());
        assert_eq!(cm.calls(), 2);
    }

    /// A store that keeps what is written.
    struct Writable(Mutex<BTreeMap<String, Value>>);

    impl BridgeStore for Writable {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.0.lock().unwrap().get(app_id).cloned()
        }
        fn replace_bridge_record(
            &self,
            app_id: &str,
            record: Option<Value>,
        ) -> Result<bool, String> {
            let record = record.unwrap_or(Value::Null);
            self.0.lock().unwrap().insert(app_id.to_string(), record);
            Ok(true)
        }
    }

    /// Portal's rules as PICS answered them on 2026-12-31.
    fn portal_ufs() -> Value {
        json!({ "savefiles": {
            "0": { "root": "gameinstall", "path": "portal/save", "pattern": "*.sav", "platforms": { "1": "all" } },
            "1": { "root": "gameinstall", "path": "portal/save", "pattern": "bonus_maps_data.bmd",
                   "platforms": { "1": "all" } }
        } })
    }

    fn pics_answer(app_id: &str, ufs: Value, public_only: bool) -> Value {
        let mut appinfo = json!({
            "config": { "installdir": "G", "launch": { "0": { "executable": "g.exe" } } },
            "ufs": ufs
        });
        if public_only {
            appinfo["public_only"] = json!("1");
        }
        let mut apps = Map::new();
        apps.insert(app_id.to_string(), json!({ "appinfo": appinfo }));
        json!({ "ok": true, "result": { "apps": apps } })
    }

    /// A context whose PICS reads answer `pics`, over a store holding `record` for app 400.
    fn answering(home: &Path, record: Value, pics: Value) -> (BridgeCtx, Arc<CountingCm>) {
        let cm = Arc::new(CountingCm {
            pics: Some(pics),
            ..CountingCm::default()
        });
        let mut ctx = ctx_with(home, &[]);
        ctx.store = Arc::new(Writable(Mutex::new(BTreeMap::from([(
            "400".to_string(),
            record,
        )]))));
        ctx.cm = cm.clone();
        (ctx, cm)
    }

    fn stored_auto_cloud(ctx: &BridgeCtx) -> Option<bool> {
        read_bridge_verdict(ctx.store.as_ref(), "400")?.auto_cloud
    }

    #[test]
    fn auto_cloud_is_a_save_rule_that_applies_to_windows() {
        let uses = |ufs: Value| uses_auto_cloud(&json!({ "ufs": ufs }));
        let rule = |platforms: Value| json!({ "savefiles": { "0": { "root": "WinMyDocuments", "platforms": platforms } } });
        assert!(uses(portal_ufs()));
        assert!(uses(
            json!({ "savefiles": { "0": { "root": "WinAppDataLocal" } } })
        ));
        assert!(uses(rule(json!({ "1": "Windows" }))));
        assert!(uses(rule(json!({ "1": "Linux", "2": "windows" }))));
        assert!(!uses(rule(json!({ "1": "Linux" }))));
        assert!(!uses(rule(json!({ "1": "MacOS" }))));
        // Cloud through the API only: a quota and no folder rules.
        assert!(!uses(json!({ "quota": "1000", "maxnumfiles": "10" })));
        assert!(!uses(json!({ "savefiles": {} })));
        assert!(!uses_auto_cloud(&json!({})));
    }

    #[test]
    fn a_resolve_records_auto_cloud_from_pics_either_way() {
        for (ufs, expected) in [(portal_ufs(), true), (json!({ "quota": "1" }), false)] {
            let home = tempfile::tempdir().unwrap();
            let (ctx, _) = answering(home.path(), json!({}), pics_answer("400", ufs, false));
            assert!(resolve_launch_exe(&ctx, "400", false).is_some());
            assert_eq!(stored_auto_cloud(&ctx), Some(expected));
        }
    }

    /// The public half of an app's info may leave `ufs` out, so it must not record "no Auto-Cloud".
    #[test]
    fn a_public_only_answer_records_no_auto_cloud() {
        let home = tempfile::tempdir().unwrap();
        let mut record = target("g.exe", "G");
        record["autoCloud"] = json!(true);
        let pics = pics_answer("400", json!({}), true);
        let (ctx, _) = answering(home.path(), record, pics);
        assert!(resolve_launch_exe(&ctx, "400", false).is_some());
        assert_eq!(backfill_launch_targets(&ctx, 7, &["400".to_string()]), 0);
        assert_eq!(stored_auto_cloud(&ctx), Some(true));
    }

    /// A game installed before the flag existed holds a launch target already: Refresh still fills the flag in, once.
    #[test]
    fn a_backfill_adds_auto_cloud_to_a_game_with_a_stored_target_once() {
        let home = tempfile::tempdir().unwrap();
        let pics = pics_answer("400", portal_ufs(), false);
        let (ctx, cm) = answering(home.path(), target("g.exe", "G"), pics);
        let ids = ["400".to_string()];
        backfill_launch_targets(&ctx, 7, &ids);
        assert_eq!(stored_auto_cloud(&ctx), Some(true));
        backfill_launch_targets(&ctx, 7, &ids);
        assert_eq!(cm.calls(), 1, "a known answer is not asked for again");
    }

    fn bottles(home: &Path) -> PathBuf {
        ["Library", "Application Support", "CrossOver", "Bottles"]
            .iter()
            .fold(home.to_path_buf(), |p, s| p.join(s))
    }

    /// The per-game bottle's `steamapps`, where no bottle exists yet (the default Steam root).
    fn default_steamapps(home: &Path, bottle: &str) -> PathBuf {
        bottles(home)
            .join(bottle)
            .join("drive_c")
            .join("Program Files (x86)")
            .join("Steam")
            .join("steamapps")
    }

    #[test]
    fn the_stored_target_joins_under_the_per_game_bottle_with_backslashes_split() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[("200510", target("Binaries\\Win32\\XComGame.exe", "XCOM"))],
        );
        let exe = resolve_launch_exe(&ctx, "200510", true).expect("a path");
        let expected = default_steamapps(home.path(), "GameLibSteamBridge-200510")
            .join("common")
            .join("XCOM")
            .join("Binaries")
            .join("Win32")
            .join("XComGame.exe");
        assert_eq!(exe, expected);
    }

    #[test]
    fn the_picked_entrys_arguments_are_kept_and_an_unusable_string_is_dropped() {
        let picked = |arguments: Value| {
            let appinfo = json!({ "config": { "installdir": "Portal", "launch": {
                "0": { "executable": "hl2.exe", "arguments": arguments, "config": { "oslist": "windows" } }
            } } });
            pick_windows_launch(Some(&appinfo))
                .expect("an entry")
                .arguments
        };
        assert_eq!(
            picked(json!("-game portal")).as_deref(),
            Some("-game portal")
        );
        for unusable in [
            json!(""),
            Value::Null,
            json!(7),
            json!("-a\n-b"),
            json!("x".repeat(513)),
        ] {
            assert_eq!(picked(unusable.clone()), None, "{unusable}");
        }
    }

    #[test]
    fn the_stored_arguments_are_split_for_the_launch() {
        let home = tempfile::tempdir().unwrap();
        let mut portal = target("hl2.exe", "Portal");
        portal["launchTarget"]["arguments"] = json!("-game portal");
        let ctx = ctx_with(
            home.path(),
            &[("400", portal), ("70", target("g.exe", "G"))],
        );
        assert_eq!(resolve_launch_arguments(&ctx, "400"), ["-game", "portal"]);
        assert!(resolve_launch_arguments(&ctx, "70").is_empty());
        assert!(resolve_launch_arguments(&ctx, "71").is_empty());
    }

    #[test]
    fn a_forward_slash_executable_splits_the_same_way() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(home.path(), &[("70", target("bin/./game.exe", "G"))]);
        let exe = resolve_launch_exe(&ctx, "70", false).expect("a path");
        assert_eq!(
            exe,
            default_steamapps(home.path(), "GameLibSteamBridge-70")
                .join("common")
                .join("G")
                .join("bin")
                .join("game.exe")
        );
    }

    #[test]
    fn a_manifest_only_in_the_shared_bottle_resolves_no_exe_in_the_shared_bottle() {
        let home = tempfile::tempdir().unwrap();
        let shared = bottles(home.path()).join("GameLibSteamBridge");
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join("cxbottle.conf"), "").unwrap();
        let steamapps = default_steamapps(home.path(), "GameLibSteamBridge");
        fs::create_dir_all(&steamapps).unwrap();
        fs::write(steamapps.join("appmanifest_70.acf"), "").unwrap();
        let ctx = ctx_with(home.path(), &[("70", target("g.exe", "G"))]);
        // With no install bottle found the resolver still answers the per-game bottle's default
        // `steamapps` (the first-install path), never a path inside the shared bottle.
        let exe = resolve_launch_exe(&ctx, "70", true).expect("a path");
        assert!(!exe.starts_with(bottles(home.path()).join("GameLibSteamBridge")));
        assert_eq!(
            exe,
            default_steamapps(home.path(), "GameLibSteamBridge-70")
                .join("common")
                .join("G")
                .join("g.exe")
        );
    }

    #[test]
    fn an_absent_record_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(home.path(), &[]);
        assert!(resolve_launch_exe(&ctx, "70", true).is_none());
    }

    #[test]
    fn a_record_without_a_target_or_a_falsy_record_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[
                ("1", json!({ "steamApi": "x86" })),
                ("2", Value::Null),
                ("3", json!(false)),
            ],
        );
        for id in ["1", "2", "3"] {
            assert!(resolve_launch_exe(&ctx, id, true).is_none(), "{id}");
        }
    }

    #[test]
    fn an_unparseable_record_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[
                (
                    "1",
                    json!({ "steamApi": "arm", "launchTarget": { "executable": "a.exe", "installdir": "G" } }),
                ),
                ("2", json!([1, 2])),
                ("3", target("", "G")),
            ],
        );
        for id in ["1", "2", "3"] {
            assert!(resolve_launch_exe(&ctx, id, true).is_none(), "{id}");
        }
    }

    #[test]
    fn a_non_numeric_app_id_answers_none() {
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx_with(
            home.path(),
            &[("7x", target("g.exe", "G")), ("", target("g.exe", "G"))],
        );
        for id in ["7x", "", "../70", "70 "] {
            assert!(resolve_launch_exe(&ctx, id, true).is_none(), "{id:?}");
        }
    }

    #[test]
    fn an_unsafe_installdir_answers_none() {
        let home = tempfile::tempdir().unwrap();
        for bad in ["..", "../escape", "a/b", "a\\b", "C:", "x\u{0}y", "\"q\""] {
            let ctx = ctx_with(home.path(), &[("70", target("g.exe", bad))]);
            assert!(
                resolve_launch_exe(&ctx, "70", true).is_none(),
                "installdir {bad:?}"
            );
        }
    }

    #[test]
    fn an_unsafe_executable_answers_none() {
        let home = tempfile::tempdir().unwrap();
        for bad in [
            "..\\..\\x.exe",
            "bin\\..\\x.exe",
            "C:\\Windows\\x.exe",
            ".\\",
            "\\",
        ] {
            let ctx = ctx_with(home.path(), &[("70", target(bad, "G"))]);
            assert!(
                resolve_launch_exe(&ctx, "70", true).is_none(),
                "executable {bad:?}"
            );
        }
    }
}
