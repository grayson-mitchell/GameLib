//! The native install deletion (90.1-13): the setting-ON delete decision (`nativeDelete.ts`
//! `decideSteamNativeDelete`), the guarded removal of the native copy (`removeSteamInstallCopy` over
//! Rust `remove_copy`, `acfState.ts`) and its completion and notices (`gameUninstall.ts`
//! `removeNativeInstallDirectly`, `failUninstall`; `safeSteamRemove.ts` `refuseWithRemovalNotice`).
//!
//! Nothing here deletes a file. Every removal is `safety_check_removal` through [`SafetyOps`] (the
//! gamelib-safety protected roots, known installs and trust root), then `steampoll_acf_remove_copy`
//! through [`PollOps`], which owns the deletion and its own install-root guards (symlinked root, nested
//! installdir, install in progress). A non-`yes` safety verdict, or a copy this module cannot place as
//! `<steamapps>/common/<one folder>`, refuses before `remove_copy` is reached (T-90.1-32).
//!
//! What the shell owns (Rust may not call TS, D-17), and so hands in as [`RemovalInputs`]: the poll
//! roots (they depend on the TS bottle and bridge settings), whether the bridge is authoritative for the
//! app's install state, the cross-store known installs and the protected roots built from settings and
//! app paths. The pending-adoption record is TS too (90.2): where the TS cleared it, this module does
//! the Rust half (`steampoll_adoption_unwatch`) and the reply says `clearPendingAdoption: true`, so the
//! shell deletes the record and pushes the page status.
//!
//! [`SafetyOps`]: crate::ports::SafetyOps
//! [`PollOps`]: crate::ports::PollOps

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use gamelib_safety::tri::Tri;
use gamelib_safety::wire::Reply as SafetyReply;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::helper::{request_uninstall_app, UninstallAppOutcome};
use crate::location::normalize_lexical;
use crate::ports::{ExplainedOutput, HelperFailure, InstallCtx};

/// The reply key that tells the shell to delete the pending-adoption record and push the page status
/// (the TS `clearPendingAdoption` + `pushSteamAdoptionStatus` halves of `clearAndUnwatchPendingAdoption`).
pub const CLEAR_PENDING_ADOPTION: &str = "clearPendingAdoption";

/// The reply key of an uninstall Steam was asked to do: the game is still there until the uninstall poll sees it gone.
pub const HANDED_OFF_TO_STEAM: &str = "handedOffToSteam";

/// EAppUpdateError "not installed"; also what a signed-out Steam answers.
const EAPPUPDATE_NOT_INSTALLED: i64 = 18;
/// EAppUpdateError "app running" (live gate D, 2026-11-07).
const EAPPUPDATE_APP_RUNNING: i64 = 16;

/// The `ps` probe's bound (`isProcessRunningFromFolder`'s default).
const PS_TIMEOUT_MS: u64 = 2000;

/// The roots Rust polls (`pollRootsFor`): the native Steam root, and the bottle and bridge steamapps
/// roots when this host has them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollRoots {
    pub steam_root: String,
    #[serde(default)]
    pub bottle_steamapps_root: Option<String>,
    #[serde(default)]
    pub bridge_steamapps_root: Option<String>,
}

/// One installed game of any store (`collectKnownInstalls`), with its title for the refusal notice
/// (`titleForKnownKey`). The title never reaches the safety request.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KnownInstall {
    pub key: String,
    pub path: String,
    #[serde(default)]
    pub title: Option<String>,
}

/// What a native removal needs from the shell. `known_installs: None` is "could not be read", which
/// gamelib-safety answers `unknown` (a refusal), never "no known installs".
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalInputs {
    pub roots: PollRoots,
    #[serde(default)]
    pub bridge_authoritative: bool,
    #[serde(default)]
    pub known_installs: Option<Vec<KnownInstall>>,
    #[serde(default)]
    pub protected_roots: Vec<String>,
}

/// `SteamNativeDeleteDecision`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeDeleteDecision {
    RefusedRunning,
    SteamUninstalled,
    Fallback { why: String },
    SteamError { code: i64 },
    Refused { reason: String },
}

// ---------------------------------------------------------------------------------------------
// ExecResult and the shared small reads
// ---------------------------------------------------------------------------------------------

/// The TS `ExecResult` `{ stdout, stderr }`.
pub(crate) fn exec_ok() -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("stdout".into(), json!(""));
    out.insert("stderr".into(), json!(""));
    out
}

/// `{ stdout: '', stderr, <flag>: true }`.
pub(crate) fn exec_flagged(stderr: &str, flag: &str) -> Value {
    let mut out = exec_ok();
    out.insert("stderr".into(), json!(stderr));
    out.insert(flag.into(), json!(true));
    Value::Object(out)
}

/// `{ stdout: '', stderr, refused: true }`.
pub(crate) fn exec_refused(stderr: &str) -> Value {
    exec_flagged(stderr, "refused")
}

/// The library entry's title, `''` when there is none (the TS `library.get(appId)?.title ?? ''`).
pub(crate) fn title_of(ctx: &InstallCtx, app_id: &str) -> String {
    ctx.owner
        .entry(app_id)
        .and_then(|e| e.get("title").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

/// The `gameStatusUpdate` `done` that settles the tile of an uninstall that did not happen. Nothing is sent for a
/// game shown as playing: the renderer ignored `uninstalling` for it, and a `done` would end its Playing status, and
/// Stop with it, while the game runs. Its own `done` comes when it ends.
pub(crate) fn send_done(ctx: &InstallCtx, app_id: &str) {
    if ctx.frontend.is_playing(app_id) {
        return;
    }
    ctx.frontend.emit(
        "gameStatusUpdate",
        json!([{ "appName": app_id, "runner": "steam", "status": "done" }]),
    );
}

/// The highest notice seq handed out this boot (the TS `steamInstallRuntime.noticeSeq`), for the
/// fallback when the Rust counter cannot be read.
static NOTICE_SEQ_LAST: Mutex<f64> = Mutex::new(0.0);

/// `noticeSeq`: the next notice seq from `steampoll_next_notice_seq`. Never fails: when the counter
/// cannot be read it answers the midpoint between the highest seq seen and the next integer, newer than
/// every seq handed out here and never equal to the next one Rust issues (80-REVIEW C-WR-03).
pub(crate) fn notice_seq(ctx: &InstallCtx, app_id: &str) -> Value {
    let mut last = NOTICE_SEQ_LAST.lock().unwrap_or_else(|e| e.into_inner());
    match ctx.poll.op("steampoll_next_notice_seq", Value::Null) {
        Ok(Value::Number(seq)) if seq.as_f64().is_some_and(f64::is_finite) => {
            *last = last.max(seq.as_f64().unwrap_or(0.0));
            Value::Number(seq)
        }
        other => {
            let fallback = (*last + last.floor() + 1.0) / 2.0;
            let why = match other {
                Ok(v) => format!("non-numeric notice seq {v}"),
                Err(e) => e,
            };
            log::warn!(
                "SteamGame: notice seq read failed for appId {app_id}, using local seq {fallback}: {why}"
            );
            *last = fallback;
            json!(fallback)
        }
    }
}

/// `steamRequestNotice` with the next seq (`pushNotice` / `failUninstall`).
pub fn push_request_notice(ctx: &InstallCtx, app_id: &str, kind: &str, code: Option<i64>) {
    push_notice(ctx, app_id, kind, code.map(|code| ("code", json!(code))));
}

/// The `uninstall-bottle-left` notice: a removal of the game's installs took its files and could not delete the
/// bridge bottle it had named. `bottle` is that name.
pub fn push_bottle_left_notice(ctx: &InstallCtx, app_id: &str, bottle: &str) {
    push_notice(
        ctx,
        app_id,
        "uninstall-bottle-left",
        Some(("bottle", json!(bottle))),
    );
}

/// The `uninstall-bottle-kept` notice: a removal took the game's files and kept the bridge bottle, because it holds
/// more than was shown. `bottle` is that name.
pub fn push_bottle_kept_notice(ctx: &InstallCtx, app_id: &str, bottle: &str) {
    push_notice(
        ctx,
        app_id,
        "uninstall-bottle-kept",
        Some(("bottle", json!(bottle))),
    );
}

fn push_notice(ctx: &InstallCtx, app_id: &str, kind: &str, member: Option<(&str, Value)>) {
    let seq = notice_seq(ctx, app_id);
    let mut notice = Map::new();
    notice.insert("appId".into(), json!(app_id));
    notice.insert("title".into(), json!(title_of(ctx, app_id)));
    notice.insert("kind".into(), json!(kind));
    if let Some((name, value)) = member {
        notice.insert(name.into(), value);
    }
    notice.insert("seq".into(), seq);
    ctx.frontend.emit(
        "steamRequestNotice",
        Value::Array(vec![Value::Object(notice)]),
    );
}

/// `failUninstall`: a delete errored, possibly part-way. Pushes the retry notice and answers `failed`,
/// so the caller keeps GameLib's state and sends the one `done`.
pub(crate) fn fail_uninstall(ctx: &InstallCtx, app_id: &str, stderr: &str) -> Value {
    push_request_notice(ctx, app_id, "uninstall-failed", None);
    exec_flagged(stderr, "failed")
}

/// The Rust half of `clearAndUnwatchPendingAdoption`: stop the adoption watch. Fire and forget, as the
/// TS `.catch` was; the record and the page status are the shell's ([`CLEAR_PENDING_ADOPTION`]).
pub(crate) fn unwatch_adoption(ctx: &InstallCtx, app_id: &str) {
    if let Err(e) = ctx
        .poll
        .op("steampoll_adoption_unwatch", json!({ "appId": app_id }))
    {
        log::warn!("[Steam] adoption unwatch failed for {app_id}: {e}");
    }
}

/// A success reply that also asks the shell to clear the pending-adoption record.
pub(crate) fn exec_ok_clearing_adoption() -> Value {
    let mut out = exec_ok();
    out.insert(CLEAR_PENDING_ADOPTION.into(), json!(true));
    Value::Object(out)
}

/// [`exec_ok_clearing_adoption`] for an uninstall Steam now does.
pub(crate) fn exec_ok_handed_to_steam() -> Value {
    let mut out = exec_ok_clearing_adoption();
    out[HANDED_OFF_TO_STEAM] = json!(true);
    out
}

// ---------------------------------------------------------------------------------------------
// The running checks and the decision
// ---------------------------------------------------------------------------------------------

/// `readRunningAppIdOrThrow`: the strict running read. `Err` is "could not read". With `wanted`,
/// that app is the answer when it is among those running.
fn read_running_app_id_strict(ctx: &InstallCtx, wanted: Option<&str>) -> Result<Value, String> {
    let mut args = json!({ "strict": true });
    if let Some(app_id) = wanted {
        args["appId"] = json!(app_id);
    }
    ctx.poll.op("steampoll_read_running_app_id", args)
}

/// `normalizeFolder` (posix): absolute, lexically resolved, no trailing separator, not a root.
fn normalize_folder(folder: &str) -> Result<PathBuf, String> {
    if folder.is_empty() {
        return Err("folder is empty".to_string());
    }
    let path = Path::new(folder);
    if !path.is_absolute() {
        return Err(format!("folder is not absolute: {folder}"));
    }
    let normalized = normalize_lexical(path);
    if normalized.parent().is_none() {
        return Err(format!("folder is not a usable absolute path: {folder}"));
    }
    Ok(normalized)
}

/// `psOutputHasFolder`: any `ps` line containing `<folder>/`. The trailing separator stops `WazHack2`
/// matching `WazHack`; an empty, relative or root folder is an error so it can never match everything.
pub fn ps_output_has_folder(output: &str, folder: &str) -> Result<bool, String> {
    let needle = format!(
        "{}{}",
        normalize_folder(folder)?.to_string_lossy(),
        std::path::MAIN_SEPARATOR
    );
    Ok(output.split('\n').any(|line| line.contains(&needle)))
}

/// `isProcessRunningFromFolder`: one `ps -A -ww -o args=` and [`ps_output_has_folder`]. Always false
/// on Windows, where the delete route keeps the registry read. A failed `ps` is an error, and never
/// "not running": a table cut at the stdout cap answers running only when the kept part already shows a
/// process under the folder (T-90.2-76), else it is refused with the cap as the reason. A port that does
/// not explain a missing code (the 90.1 contract) reads as `ps timed out`.
/// The shell's [`HelperRun`] runs it with an empty environment (it reads only the process table).
///
/// [`HelperRun`]: crate::ports::HelperRun
pub fn is_process_running_from_folder(ctx: &InstallCtx, folder: &str) -> Result<bool, String> {
    if ctx.platform == "win32" {
        return Ok(false);
    }
    normalize_folder(folder)?;
    let argv = ["/bin/ps", "-A", "-ww", "-o", "args="]
        .map(str::to_string)
        .to_vec();
    let ExplainedOutput { output, failure } = ctx
        .helper
        .run_explained(argv, Duration::from_millis(PS_TIMEOUT_MS));
    match failure {
        None => match output.code {
            Some(0) => ps_output_has_folder(&output.stdout, folder),
            Some(code) => Err(format!("ps exited {code}")),
            None => Err(format!("ps timed out after {PS_TIMEOUT_MS} ms")),
        },
        Some(HelperFailure::Truncated { kept_bytes }) => {
            if ps_output_has_folder(&output.stdout, folder)? {
                return Ok(true);
            }
            Err(format!(
                "ps output passed the cap ({kept_bytes} bytes kept); the process table could not be read whole"
            ))
        }
        Some(HelperFailure::TimedOut | HelperFailure::Unexplained) => {
            Err(format!("ps timed out after {PS_TIMEOUT_MS} ms"))
        }
        Some(other) => Err(format!("ps {}", other.describe())),
    }
}

/// Whether `app_id` is seen running: the strict running-app-id read (on macOS a second read for this app
/// when another one answered), then, off Windows, a process under any of `folders`. `Err` is "could not
/// tell" and is never "not running"; off Windows an empty `folders` is one (there is nothing to look in).
pub fn game_running(ctx: &InstallCtx, app_id: &str, folders: &[String]) -> Result<bool, String> {
    let is_target = |id: &Value| id.as_f64().is_some() && app_id.parse::<f64>().ok() == id.as_f64();
    let mut id = read_running_app_id_strict(ctx, None)?;
    // With two games running, macOS answers the lowest app id, so ask about this one. Linux
    // needs no second read, because the folder check below sees its full path in the process
    // table. Windows reads Steam's own value, and there is no process list to look further.
    if ctx.platform == "darwin" && id.as_f64().is_some_and(|n| n != 0.0) && !is_target(&id) {
        id = read_running_app_id_strict(ctx, Some(app_id))?;
    }
    if is_target(&id) {
        log::info!("SteamGame: running check of appId {app_id}: game is running");
        return Ok(true);
    }
    if ctx.platform != "win32" {
        if folders.is_empty() {
            return Err("no install folder to check".to_string());
        }
        for folder in folders {
            if is_process_running_from_folder(ctx, folder)? {
                log::info!(
                    "SteamGame: running check of appId {app_id}: a process runs from an install folder"
                );
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// `decideSteamNativeDelete`: the setting-ON route for a native-root uninstall. Deletes nothing:
/// refuses while the game runs (and when that cannot be read), asks running Steam to UninstallApp,
/// and answers `Fallback` for anything that means Steam cannot do it.
pub fn decide_native_delete(
    ctx: &InstallCtx,
    app_id: &str,
    install_folder: Option<&str>,
) -> NativeDeleteDecision {
    let folders: Vec<String> = install_folder.map(str::to_string).into_iter().collect();
    match game_running(ctx, app_id, &folders) {
        Ok(true) => {
            log::info!("SteamGame: delete of appId {app_id} refused: game is running");
            return NativeDeleteDecision::RefusedRunning;
        }
        Ok(false) => {}
        Err(e) => {
            log::warn!("SteamGame: delete of appId {app_id} refused: running check failed ({e})");
            return NativeDeleteDecision::Refused {
                reason: "running-check-failed".to_string(),
            };
        }
    }

    match request_uninstall_app(ctx, app_id) {
        UninstallAppOutcome::Ok => {
            log::info!("SteamGame: Steam UninstallApp accepted appId {app_id}");
            NativeDeleteDecision::SteamUninstalled
        }
        UninstallAppOutcome::Unavailable { reason } => {
            log::info!(
                "SteamGame: Steam helper unavailable for appId {app_id} ({reason}); deleting in GameLib"
            );
            NativeDeleteDecision::Fallback { why: reason }
        }
        UninstallAppOutcome::Error {
            code,
            installed_apps,
        } if code == EAPPUPDATE_NOT_INSTALLED => {
            let why = if installed_apps == Some(0) {
                "signed-out"
            } else {
                "steam-not-installed"
            };
            let apps = installed_apps.map_or_else(|| "null".to_string(), |n| n.to_string());
            log::info!(
                "SteamGame: UninstallApp error 18 for appId {app_id} ({why}, installedApps {apps}); deleting in GameLib"
            );
            NativeDeleteDecision::Fallback {
                why: why.to_string(),
            }
        }
        UninstallAppOutcome::Error { code, .. } if code == EAPPUPDATE_APP_RUNNING => {
            log::info!("SteamGame: UninstallApp error 16 for appId {app_id}: game is running");
            NativeDeleteDecision::RefusedRunning
        }
        UninstallAppOutcome::Error { code, .. } => {
            log::warn!(
                "SteamGame: UninstallApp refused appId {app_id} with error {code}; nothing deleted"
            );
            NativeDeleteDecision::SteamError { code }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The guarded copy removal
// ---------------------------------------------------------------------------------------------

/// A gamelib-safety refusal: its reason and, on a nested or inside known install, the other game's key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SafetyRefusal {
    pub reason: String,
    pub other_key: Option<String>,
}

/// `RemoveCopyResult` for the native source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoveCopy {
    Removed {
        manifest_only: bool,
    },
    Absent,
    /// Nothing was deleted by the guard, or `remove_copy` stopped part-way: `delete_failed` is its
    /// own flag that a delete errored (`remove failed` / `manifest remove failed`), so files may
    /// already be gone and the uninstall is `failed`, not `refused` (quick 261203-7g0, merged in
    /// 90.2-28). It is `false` for every refusal this crate makes itself.
    Refused {
        reason: String,
        safety: Option<SafetyRefusal>,
        delete_failed: bool,
    },
}

/// `NUMERIC_APP_ID`: one or more ASCII digits.
pub fn is_numeric_app_id(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// `installdirShape(folder)` is `single` with the folder as its one segment: no `\`, `:` or NUL, not
/// `.` or `..`, not empty.
fn is_single_plain_folder(folder: &str) -> bool {
    !folder.is_empty()
        && folder != "."
        && folder != ".."
        && !folder.contains(['\\', ':', '\0', '/'])
}

/// Splits `path` at its last `/` or `\`: (parent, last segment, the separator).
fn split_last(path: &str) -> Option<(&str, &str, char)> {
    let at = path.rfind(['/', '\\'])?;
    let sep = path[at..].chars().next()?;
    Some((&path[..at], &path[at + 1..], sep))
}

/// `copyInstallRoot`: the install root of the copy `installPath` names when it is exactly
/// `<steamapps>/common/<one plain folder>`, as `(root, commonRoot)`; `None` for anything else (nested,
/// absolute or dotted installdir). String-wise, so the recorded spelling survives on every host.
pub fn copy_install_root(install_path: &str) -> Option<(String, String)> {
    let root = install_path.trim_end_matches(['/', '\\']);
    let (common, folder, sep) = split_last(root)?;
    if !is_single_plain_folder(folder) {
        return None;
    }
    let common = common.trim_end_matches(['/', '\\']);
    let (_, common_name, _) = split_last(common)?;
    if common_name != "common" {
        return None;
    }
    Some((format!("{common}{sep}{folder}"), common.to_string()))
}

/// The protected roots for a request: the shell's list, then any of `<home>`, `Desktop`, `Documents`,
/// `Downloads` and `Applications` it lacks (`protectedRootsFor`'s home-derived floor), de-duplicated.
fn protected_roots(ctx: &InstallCtx, given: &[String]) -> Vec<String> {
    let home = ctx.paths.home.to_string_lossy().into_owned();
    let mut roots: Vec<String> = Vec::new();
    let floor = std::iter::once(home.clone()).chain(
        ["Desktop", "Documents", "Downloads", "Applications"]
            .iter()
            .map(|name| ctx.paths.home.join(name).to_string_lossy().into_owned()),
    );
    for root in given.iter().cloned().chain(floor) {
        if !root.is_empty() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// `steamSafetyRequest`: the cross-store known installs without this game's own entry, this game's
/// key and the protected roots.
pub fn steam_safety_request(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
    targets: Value,
) -> Value {
    safety_request(
        ctx,
        app_id,
        inputs.known_installs.as_deref(),
        &inputs.protected_roots,
        targets,
    )
}

/// [`steam_safety_request`] over its parts: `known: None` is "could not be read" (sent as `null`,
/// which gamelib-safety answers `unknown`). The cancel-delete op (90.1-16) builds its requests here.
pub(crate) fn safety_request(
    ctx: &InstallCtx,
    app_id: &str,
    known: Option<&[KnownInstall]>,
    protected: &[String],
    targets: Value,
) -> Value {
    let self_key = format!("steam:{app_id}");
    let known = known.map(|known| {
        known
            .iter()
            .filter(|k| k.key != self_key)
            .map(|k| json!({ "key": k.key, "path": k.path }))
            .collect::<Vec<_>>()
    });
    json!({
        "targets": targets,
        "knownInstalls": known,
        "selfKey": self_key,
        "protectedRoots": protected_roots(ctx, protected),
    })
}

/// `checkRemoval`: the verdict, with an unreachable guard as `rust-invoke-failed` and a reply that does
/// not parse or does not answer every target as `bad-reply` (both `unknown`). `Ok(())` is an overall
/// `yes`; `Err` is the first blocking item.
pub(crate) fn check_removal(ctx: &InstallCtx, request: Value) -> Result<(), SafetyRefusal> {
    let ids: Vec<String> = request["targets"]
        .as_array()
        .map(|t| {
            t.iter()
                .filter_map(|t| t["id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let failed = |reason: &str| SafetyRefusal {
        reason: reason.to_string(),
        other_key: None,
    };
    let raw = match ctx.safety.op("safety_check_removal", request) {
        Ok(raw) => raw,
        Err(_) => return Err(failed("rust-invoke-failed")),
    };
    let Ok(reply) = serde_json::from_value::<SafetyReply>(raw) else {
        return Err(failed("bad-reply"));
    };
    let answers = reply.items.len() == ids.len()
        && ids.iter().all(|id| reply.items.iter().any(|i| &i.id == id));
    if !answers {
        return Err(failed("bad-reply"));
    }
    if reply.overall == Tri::Yes {
        return Ok(());
    }
    let item = reply.items.iter().find(|i| i.verdict != Tri::Yes);
    Err(SafetyRefusal {
        reason: item
            .and_then(|i| serde_json::to_value(i.reason).ok())
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "bad-reply".to_string()),
        other_key: item.and_then(|i| i.other_key.clone()),
    })
}

/// The `{ roots, appId, source: 'native' }` argument of the ACF ops.
fn acf_args(app_id: &str, inputs: &RemovalInputs) -> Value {
    json!({ "roots": inputs.roots, "appId": app_id, "source": "native" })
}

/// `refuseUnsafeCopy`: ask gamelib-safety about an installed copy before `remove_copy` runs. A copy that
/// is absent, mid-download or unreadable is left to `remove_copy` to report; an installed copy this
/// cannot place is refused `canonicalize-failed`.
fn refuse_unsafe_copy(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
) -> Option<RemoveCopy> {
    let acf = match ctx
        .poll
        .op("steampoll_acf_read_state", acf_args(app_id, inputs))
    {
        Ok(acf) => acf,
        Err(e) => {
            log::warn!(
                "SteamLibraryManager: readAcfState({app_id}, 'native') could not read manifests, state unknown: {e}"
            );
            return None;
        }
    };
    if acf["state"].as_str() != Some("installed") {
        return None;
    }
    let install_path = acf["installPath"].as_str().unwrap_or_default();
    let Some((root, common_root)) = copy_install_root(install_path) else {
        log::warn!(
            "SteamLibraryManager: removeSteamInstallCopy refused appId {app_id} source 'native': the installed copy's install root could not be placed"
        );
        return Some(RemoveCopy::Refused {
            reason: "canonicalize-failed".to_string(),
            safety: Some(SafetyRefusal {
                reason: "canonicalize-failed".to_string(),
                other_key: None,
            }),
            delete_failed: false,
        });
    };
    let targets = json!([{
        "id": "copy",
        "path": root,
        "kind": "game-install",
        "trustRoot": common_root,
    }]);
    match check_removal(ctx, steam_safety_request(ctx, app_id, inputs, targets)) {
        Ok(()) => None,
        Err(refusal) => {
            log::warn!(
                "SteamLibraryManager: removeSteamInstallCopy refused appId {app_id} source 'native': gamelib-safety refused ({})",
                refusal.reason
            );
            Some(RemoveCopy::Refused {
                reason: refusal.reason.clone(),
                safety: Some(refusal),
                delete_failed: false,
            })
        }
    }
}

/// `removeSteamInstallCopy(deps, appId, 'native')`: the numeric check, the safety pre-check, then Rust
/// `remove_copy`, which owns the deletion and its own guards.
pub fn remove_steam_install_copy(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
) -> RemoveCopy {
    if !is_numeric_app_id(app_id) {
        log::warn!(
            "SteamLibraryManager: removeSteamInstallCopy rejected non-numeric appId (source 'native')"
        );
        return RemoveCopy::Refused {
            reason: "invalid appId".to_string(),
            safety: None,
            delete_failed: false,
        };
    }
    if let Some(blocked) = refuse_unsafe_copy(ctx, app_id, inputs) {
        return blocked;
    }
    let res = match ctx
        .poll
        .op("steampoll_acf_remove_copy", acf_args(app_id, inputs))
    {
        Ok(res) => res,
        Err(e) => {
            log::warn!(
                "SteamLibraryManager: removeSteamInstallCopy appId {app_id} source 'native' could not reach Rust: {e}"
            );
            return RemoveCopy::Refused {
                reason: "install state unknown".to_string(),
                safety: None,
                delete_failed: false,
            };
        }
    };
    match res["status"].as_str() {
        Some("absent") => RemoveCopy::Absent,
        Some("refused") => RemoveCopy::Refused {
            reason: res["reason"].as_str().unwrap_or("refused").to_string(),
            safety: None,
            // Rust sends it on every refusal; only `true` means a delete errored.
            delete_failed: res["deleteFailed"] == json!(true),
        },
        _ => {
            log::info!("SteamLibraryManager: removeSteamInstallCopy removed appId {app_id} source 'native'");
            if let Some(bottle) = res["bridgeBottle"].as_str() {
                // A native copy has no bridge bottle; the per-game bottle step is the bridge shell's.
                log::warn!(
                    "SteamLibraryManager: removeSteamInstallCopy left bridge bottle \"{bottle}\" for appId {app_id} to the bridge path"
                );
            }
            RemoveCopy::Removed {
                manifest_only: res["manifestOnly"] == json!(true),
            }
        }
    }
}

/// `refuseWithRemovalNotice` for an uninstall: the generic removal notice (not `steamRequestNotice`, so
/// no second failure toast), the terminal `done`, and `refused` (or `failed`) with the reason.
pub fn refuse_with_removal_notice(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
    outcome: &str,
    refusal: &SafetyRefusal,
) -> Value {
    let mut payload = Map::new();
    payload.insert("kind".into(), json!("uninstall"));
    payload.insert("outcome".into(), json!(outcome));
    payload.insert("reason".into(), json!(refusal.reason));
    let title = title_of(ctx, app_id);
    if !title.is_empty() {
        payload.insert("title".into(), json!(title));
    }
    payload.insert("appName".into(), json!(app_id));
    payload.insert("runner".into(), json!("steam"));
    let other_title = refusal.other_key.as_ref().and_then(|key| {
        inputs
            .known_installs
            .as_ref()?
            .iter()
            .find(|k| &k.key == key)?
            .title
            .clone()
            .filter(|t| !t.is_empty())
    });
    if let Some(other_title) = other_title {
        payload.insert("otherTitle".into(), json!(other_title));
    }
    log::warn!("[safety] uninstall {outcome}: {}", refusal.reason);
    ctx.frontend.emit(
        "removalRefusedNotice",
        Value::Array(vec![Value::Object(payload)]),
    );
    send_done(ctx, app_id);
    if outcome == "failed" {
        exec_flagged(&refusal.reason, "failed")
    } else {
        exec_refused(&refusal.reason)
    }
}

/// `pollUninstallOnce(deps, appId, 'native')`: the owner's uninstall observe, which flips the entry,
/// pushes it, sends `done` and fires the toast. `Err` is a rejected call.
pub fn uninstall_observe(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
) -> Result<(), String> {
    uninstall_observe_from(ctx, app_id, inputs, "native")
}

/// [`uninstall_observe`] for the copy in `source` (`native` or `bottle`, the owner's own words).
pub(crate) fn uninstall_observe_from(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
    source: &str,
) -> Result<(), String> {
    ctx.owner
        .op(
            "steamlib_uninstall_observe",
            json!({
                "appId": app_id,
                "source": source,
                "roots": inputs.roots,
                "bridgeAuthoritative": inputs.bridge_authoritative,
            }),
        )
        .map(|_| ())
}

/// How long the completion tick waits before its one retry (90.3-04). Slept through `ctx.sleeper`,
/// so it is bounded and scripted in tests; no thread, task or registrant is added for it.
const OBSERVE_RETRY_DELAY: Duration = Duration::from_millis(250);

/// The request-notice kind for a `remove_copy` guard refusal that carries no safety verdict: an install
/// in progress says so; every other guard reason (`invalid appId`, `install state unknown`,
/// `no install path`, `installdir is not a single folder`, `install path outside common/`) says GameLib
/// could not confirm the folder is safe to remove. The reason and paths stay in the log, not the notice.
fn remove_copy_refusal_kind(reason: &str) -> &'static str {
    if reason == "install in progress" {
        "uninstall-refused-installing"
    } else {
        "uninstall-refused-unverified"
    }
}

/// The owner's uninstall observe, retried once after [`OBSERVE_RETRY_DELAY`]: the files are already
/// gone, so a one-off rejected tick would otherwise leave the library saying installed.
fn observe_with_one_retry(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
) -> Result<(), String> {
    observe_with_one_retry_from(ctx, app_id, inputs, "native")
}

/// [`observe_with_one_retry`] for the copy in `source`; the bottled uninstall (96.3-11) shares it.
pub(crate) fn observe_with_one_retry_from(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
    source: &str,
) -> Result<(), String> {
    match uninstall_observe_from(ctx, app_id, inputs, source) {
        Ok(()) => Ok(()),
        Err(first) => {
            log::info!(
                "SteamGame: uninstall observe failed for appId {app_id}, retrying once in {} ms: {first}",
                OBSERVE_RETRY_DELAY.as_millis()
            );
            ctx.sleeper.sleep(OBSERVE_RETRY_DELAY);
            uninstall_observe_from(ctx, app_id, inputs, source)
        }
    }
}

/// `removeNativeInstallDirectly`: the guarded removal, then the adoption unwatch and the owner's
/// observe. A refusal settles the tile (the safety notice for a gamelib-safety refusal, a request notice
/// plus `done` otherwise); a completion that fails after the files went is `failed` with the retry notice, and so is
/// a `remove_copy` whose delete errored (quick 261203-7g0): files may already be gone, so the user is
/// offered a retry, and GameLib's settings and the pending-adoption record are kept.
pub fn remove_native_install_directly(
    ctx: &InstallCtx,
    app_id: &str,
    inputs: &RemovalInputs,
) -> Value {
    match remove_steam_install_copy(ctx, app_id, inputs) {
        RemoveCopy::Refused {
            reason,
            delete_failed: true,
            ..
        } => {
            let failure = format!("Failed to remove native install: {reason} for appId {app_id}");
            log::warn!("SteamGame: {failure}");
            fail_uninstall(ctx, app_id, &failure)
        }
        RemoveCopy::Refused { reason, safety, .. } => {
            let failure = format!("Refused to uninstall: {reason} for appId {app_id}");
            log::warn!("SteamGame: {failure}");
            if let Some(safety) = safety {
                return refuse_with_removal_notice(ctx, app_id, inputs, "refused", &safety);
            }
            push_request_notice(ctx, app_id, remove_copy_refusal_kind(&reason), None);
            send_done(ctx, app_id);
            exec_refused(&failure)
        }
        RemoveCopy::Removed { .. } | RemoveCopy::Absent => {
            unwatch_adoption(ctx, app_id);
            match observe_with_one_retry(ctx, app_id, inputs) {
                Ok(()) => exec_ok_clearing_adoption(),
                Err(e) => {
                    let failure = format!("Failed to remove native install: Error: {e}");
                    log::warn!("SteamGame: {failure}");
                    let mut failed = fail_uninstall(ctx, app_id, &failure);
                    failed[CLEAR_PENDING_ADOPTION] = json!(true);
                    failed
                }
            }
        }
    }
}
