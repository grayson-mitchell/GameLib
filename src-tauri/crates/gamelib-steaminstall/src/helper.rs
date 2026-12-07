//! The steam-bridge-helper requests (90.1-13): `--steam-installapp`, `--steam-uninstallapp`,
//! `--steam-validateapp` and `--steam-moveapp`, ported from `steamInstallApp.ts`, replayed from
//! golden/helper.
//!
//! Every request is the TS one: the appId is checked (one to ten digits) before anything else, the
//! platform and the helper's presence next, and only then is the helper run, with one argv element per
//! value and no shell (T-80-38). The answer is the last non-empty stdout line parsed as JSON; the exit
//! code is never read for a decision, exactly as the TS `callHelper` (a D-18 delta against the
//! `gamelib-steampoll` twin, which answers `helper-failed` on a missing code; see the 90.1-13 SUMMARY).
//!
//! The helper path comes only from the shell ([`HelperRun::helper_path`]); the run goes through
//! [`HelperRun`], whose shell impl spawns through `gamelib-proc` `SpawnClass::Helper`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::plan::CancelToken;
use crate::ports::{HelperRun, InstallCtx};

/// `HELPER_TIMEOUT_MS`: the bound on a request that does not wait.
pub const HELPER_TIMEOUT_MS: u64 = 30_000;

/// The bound on a `--steam-validateapp --wait` child: the helper's own 6 h cap
/// (`GL_IA_VALIDATE_WAIT_CAP_S`, 21600 s) plus 120 s, so the helper reports `wait-cap` first.
pub const VALIDATE_WAIT_TIMEOUT_MS: u64 = (21_600 + 120) * 1000;

/// The bound on a `--steam-moveapp --wait` child (`GL_IA_MOVE_WAIT_CAP_S` plus 120 s).
pub const MOVE_WAIT_TIMEOUT_MS: u64 = (21_600 + 120) * 1000;

/// The longest library path (bytes) handed to Steam's AddLibraryFolder (`GL_IA_ADD_PATH_MAX`): Steam's
/// C-string writer caps at 255 (spike 094), so a longer path would register a different folder.
pub const STEAM_LIBRARY_PATH_MAX_BYTES: usize = 254;

/// The `unavailable` reason [`request_move_app`] answers for a library path over
/// [`STEAM_LIBRARY_PATH_MAX_BYTES`], before any spawn.
pub const PATH_TOO_LONG: &str = "path-too-long";

/// The user-facing copy for [`PATH_TOO_LONG`] (`moveNative.ts` `tooLongMessage`).
pub fn library_path_too_long_message() -> String {
    format!(
        "That folder's path is too long for Steam (over {STEAM_LIBRARY_PATH_MAX_BYTES} bytes). Pick a folder with a shorter path."
    )
}

/// `--steam-installapp`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum InstallAppOutcome {
    Ok { folder_index: i64 },
    Unavailable { reason: String },
    Error { code: i64 },
}

/// `--steam-uninstallapp`. `installed_apps` is Steam's installed-app count on an error, `None` when
/// absent or negative (`0` with error 18 means a signed-out Steam).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum UninstallAppOutcome {
    Ok,
    Unavailable {
        reason: String,
    },
    Error {
        code: i64,
        installed_apps: Option<i64>,
    },
}

/// `--steam-validateapp`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum ValidateAppOutcome {
    Ok {
        tracked: bool,
        finished: bool,
        install_state: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Refused,
    Unavailable {
        reason: String,
    },
}

/// `--steam-moveapp`. `added_library` is `Some(true)` only when the helper registered the library first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum MoveAppOutcome {
    Ok {
        tracked: bool,
        finished: bool,
        install_state: Option<i64>,
        folder_index: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        added_library: Option<bool>,
    },
    /// The move happened, but Steam's file check after it has not settled.
    NotSettled {
        reason: String,
        install_state: Option<i64>,
        folder_index: Option<i64>,
        nudged: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        added_library: Option<bool>,
    },
    Refused {
        reason: String,
    },
    Error {
        stage: String,
        code: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        added_library: Option<bool>,
    },
    Unavailable {
        reason: String,
    },
}

/// The move request's options (`requestSteamMoveApp`'s `opts` without the signal).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MoveAppOpts {
    pub library_path: String,
    pub wait: bool,
    pub add_library: bool,
}

/// One to ten ASCII digits (the TS `/^\d{1,10}$/`).
pub fn is_helper_app_id(app_id: &str) -> bool {
    (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The TS `warn`: one line naming the app, with the last 300 characters of stderr when there are any.
fn warn(app_id: &str, detail: &str, stderr: &str) {
    let trimmed = stderr.trim();
    let count = trimmed.chars().count();
    let tail: String = trimmed.chars().skip(count.saturating_sub(300)).collect();
    if tail.is_empty() {
        log::warn!("Steam InstallApp helper for {app_id}: {detail}");
    } else {
        log::warn!("Steam InstallApp helper for {app_id}: {detail} (stderr: {tail})");
    }
}

/// The bundled helper when it exists on disk (`existsSync(steamBridgeHelperPath)`).
fn existing_helper(helper: &dyn HelperRun) -> Option<PathBuf> {
    helper.helper_path().filter(|path| path.exists())
}

/// The helper path, or `None` with the `helper-missing` warning.
fn helper_or_missing(ctx: &InstallCtx, app_id: &str) -> Option<PathBuf> {
    let found = existing_helper(ctx.helper.as_ref());
    if found.is_none() {
        warn(app_id, "helper-missing", "");
    }
    found
}

/// A helper answer: the parsed last line and the stderr, or `Err` (always `helper-failed`).
type HelperCall = Result<(Map<String, Value>, String), ()>;

/// `callHelper`: runs `helper args...` and parses the last non-empty stdout line. A JSON object (or
/// array, which the TS also takes as an object) is the answer; anything else is `helper-failed`.
/// A run with no exit code (a spawn failure, a timeout, a kill, a cancel, or stdout past the cap) is
/// `helper-failed` whatever it printed: a result line from a helper that was then killed is not proof
/// the request completed (todo 10; the gamelib-steampoll `request_steam_install_app` twin agrees).
fn call_helper(
    ctx: &InstallCtx,
    app_id: &str,
    helper: &Path,
    args: Vec<String>,
    timeout_ms: u64,
    cancel: Option<&CancelToken>,
) -> HelperCall {
    let mut argv = Vec::with_capacity(args.len() + 1);
    argv.push(helper.to_string_lossy().into_owned());
    argv.extend(args);
    let timeout = Duration::from_millis(timeout_ms);
    let out = match cancel {
        Some(cancel) => ctx.helper.run_cancellable(argv, timeout, cancel),
        None => ctx.helper.run(argv, timeout),
    };
    let last = out.stdout.split('\n').rfind(|line| !line.trim().is_empty());
    let parsed = last.and_then(|line| serde_json::from_str::<Value>(line).ok());
    let is_answer = matches!(parsed, Some(Value::Object(_) | Value::Array(_)));
    if out.code.is_none() {
        if is_answer {
            warn(
                app_id,
                "helper-failed (exit null, result line ignored: the run did not exit)",
                &out.stderr,
            );
            return Err(());
        }
    } else {
        match parsed {
            Some(Value::Object(parsed)) => return Ok((parsed, out.stderr)),
            Some(Value::Array(_)) => return Ok((Map::new(), out.stderr)),
            _ => {}
        }
    }
    let code = out
        .code
        .map_or_else(|| "null".to_string(), |c| c.to_string());
    warn(
        app_id,
        &format!("helper-failed (exit {code}, no result line)"),
        &out.stderr,
    );
    Err(())
}

/// A JSON number as an integer (the helper writes integers; a fraction is truncated).
fn int(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    value.as_i64().or_else(|| value.as_f64().map(|n| n as i64))
}

fn text(parsed: &Map<String, Value>, key: &str) -> Option<String> {
    parsed.get(key).and_then(Value::as_str).map(str::to_string)
}

fn result_is(parsed: &Map<String, Value>, word: &str) -> bool {
    parsed.get("result").and_then(Value::as_str) == Some(word)
}

/// `requestSteamUninstallApp`: ask running, signed-in Mac Steam to UninstallApp(appId). macOS only;
/// every doubt is `unavailable`, which the delete route reads as "delete in GameLib".
pub fn request_uninstall_app(ctx: &InstallCtx, app_id: &str) -> UninstallAppOutcome {
    let unavailable = |reason: &str| UninstallAppOutcome::Unavailable {
        reason: reason.to_string(),
    };
    if !is_helper_app_id(app_id) {
        return unavailable("bad-appid");
    }
    if ctx.platform != "darwin" {
        return unavailable("unsupported-platform");
    }
    let Some(helper) = helper_or_missing(ctx, app_id) else {
        return unavailable("helper-missing");
    };
    let args = vec!["--steam-uninstallapp".to_string(), app_id.to_string()];
    let Ok((parsed, stderr)) = call_helper(ctx, app_id, &helper, args, HELPER_TIMEOUT_MS, None)
    else {
        return unavailable("helper-failed");
    };
    if result_is(&parsed, "ok") {
        return UninstallAppOutcome::Ok;
    }
    if result_is(&parsed, "unavailable") {
        if let Some(reason) = text(&parsed, "reason") {
            warn(app_id, &format!("uninstall unavailable: {reason}"), &stderr);
            return UninstallAppOutcome::Unavailable { reason };
        }
    }
    if result_is(&parsed, "error") {
        if let Some(code) = parsed.get("eAppUpdateError").filter(|v| v.is_number()) {
            let code = int(Some(code)).unwrap_or(0);
            let installed_apps = int(parsed.get("installedApps")).filter(|n| *n >= 0);
            warn(
                app_id,
                &format!("UninstallApp EAppUpdateError {code}"),
                &stderr,
            );
            return UninstallAppOutcome::Error {
                code,
                installed_apps,
            };
        }
    }
    warn(app_id, "helper-failed (unrecognised result line)", &stderr);
    unavailable("helper-failed")
}

fn flag(parsed: &Map<String, Value>, key: &str) -> bool {
    parsed.get(key) == Some(&Value::Bool(true))
}

/// `addedLibrary: true` when the helper says so, else absent.
fn added_library(parsed: &Map<String, Value>) -> Option<bool> {
    flag(parsed, "addedLibrary").then_some(true)
}

/// `requestSteamInstallApp`: ask running Steam to InstallApp `app_id`, optionally into the library at
/// `library_path`. Ported from the TS rather than delegated to the `gamelib-steampoll` twin
/// (`request_steam_install_app`): the twin answers `helper-failed` when the run has no exit code even
/// after a complete result line, where the TS answers from the line (golden
/// `helper--install-timeout-with-result-line`), and it is async over the poll crate's own runner.
pub fn request_install_app(
    ctx: &InstallCtx,
    app_id: &str,
    library_path: Option<&str>,
) -> InstallAppOutcome {
    let unavailable = |reason: &str| InstallAppOutcome::Unavailable {
        reason: reason.to_string(),
    };
    if !is_helper_app_id(app_id) {
        return unavailable("bad-appid");
    }
    let Some(helper) = helper_or_missing(ctx, app_id) else {
        return unavailable("helper-missing");
    };
    let mut args = vec!["--steam-installapp".to_string(), app_id.to_string()];
    if let Some(path) = library_path {
        // One argv element (T-80-38); no shell is involved.
        args.push("--library".to_string());
        args.push(path.to_string());
    }
    let Ok((parsed, stderr)) = call_helper(ctx, app_id, &helper, args, HELPER_TIMEOUT_MS, None)
    else {
        return unavailable("helper-failed");
    };
    if result_is(&parsed, "ok") {
        let folder_index = parsed
            .get("folderIndex")
            .filter(|v| v.is_number())
            .and_then(|v| int(Some(v)))
            .unwrap_or(0);
        return InstallAppOutcome::Ok { folder_index };
    }
    if result_is(&parsed, "unavailable") {
        if let Some(reason) = text(&parsed, "reason") {
            warn(app_id, &format!("unavailable: {reason}"), &stderr);
            return InstallAppOutcome::Unavailable { reason };
        }
    }
    if result_is(&parsed, "error") {
        if let Some(code) = parsed.get("eAppUpdateError").filter(|v| v.is_number()) {
            let code = int(Some(code)).unwrap_or(0);
            warn(app_id, &format!("EAppUpdateError {code}"), &stderr);
            return InstallAppOutcome::Error { code };
        }
    }
    warn(app_id, "helper-failed (unrecognised result line)", &stderr);
    unavailable("helper-failed")
}

/// `requestSteamValidateApp`: ask running, signed-in Mac Steam to StartValidatingApp (Verify). With
/// `wait` the helper holds until Steam's app state says the validation finished, bounded by
/// [`VALIDATE_WAIT_TIMEOUT_MS`] and by `cancel`. macOS only.
pub fn request_validate_app(
    ctx: &InstallCtx,
    app_id: &str,
    wait: bool,
    cancel: Option<&CancelToken>,
) -> ValidateAppOutcome {
    let unavailable = |reason: &str| ValidateAppOutcome::Unavailable {
        reason: reason.to_string(),
    };
    if !is_helper_app_id(app_id) {
        return unavailable("bad-appid");
    }
    if ctx.platform != "darwin" {
        return unavailable("unsupported-platform");
    }
    let Some(helper) = helper_or_missing(ctx, app_id) else {
        return unavailable("helper-missing");
    };
    let mut args = vec!["--steam-validateapp".to_string(), app_id.to_string()];
    if wait {
        args.push("--wait".to_string());
    }
    let (timeout_ms, cancel) = if wait {
        (VALIDATE_WAIT_TIMEOUT_MS, cancel)
    } else {
        (HELPER_TIMEOUT_MS, None)
    };
    let Ok((parsed, stderr)) = call_helper(ctx, app_id, &helper, args, timeout_ms, cancel) else {
        return unavailable("helper-failed");
    };
    if result_is(&parsed, "ok") {
        return ValidateAppOutcome::Ok {
            tracked: flag(&parsed, "tracked"),
            finished: flag(&parsed, "finished"),
            install_state: parsed
                .get("installState")
                .filter(|v| v.is_number())
                .and_then(|v| int(Some(v))),
            reason: text(&parsed, "reason"),
        };
    }
    if result_is(&parsed, "refused") {
        warn(app_id, "StartValidatingApp refused", &stderr);
        return ValidateAppOutcome::Refused;
    }
    if result_is(&parsed, "unavailable") {
        if let Some(reason) = text(&parsed, "reason") {
            warn(app_id, &format!("validate unavailable: {reason}"), &stderr);
            return ValidateAppOutcome::Unavailable { reason };
        }
    }
    warn(app_id, "helper-failed (unrecognised result line)", &stderr);
    unavailable("helper-failed")
}

/// `requestSteamMoveApp`: ask running, signed-in Mac Steam to CanMoveApp then MoveApp into the
/// library at `opts.library_path` (with `add_library`, registering it first). A library path over
/// [`STEAM_LIBRARY_PATH_MAX_BYTES`] is refused ([`PATH_TOO_LONG`]) before any spawn: Steam would
/// register a truncated, different folder. macOS only.
pub fn request_move_app(
    ctx: &InstallCtx,
    app_id: &str,
    opts: &MoveAppOpts,
    cancel: Option<&CancelToken>,
) -> MoveAppOutcome {
    let unavailable = |reason: &str| MoveAppOutcome::Unavailable {
        reason: reason.to_string(),
    };
    if !is_helper_app_id(app_id) {
        return unavailable("bad-appid");
    }
    if ctx.platform != "darwin" {
        return unavailable("unsupported-platform");
    }
    if opts.library_path.len() > STEAM_LIBRARY_PATH_MAX_BYTES {
        log::info!(
            "Steam InstallApp helper for {app_id}: library path is {} bytes, over {STEAM_LIBRARY_PATH_MAX_BYTES}; not moving",
            opts.library_path.len()
        );
        return unavailable(PATH_TOO_LONG);
    }
    let Some(helper) = helper_or_missing(ctx, app_id) else {
        return unavailable("helper-missing");
    };
    let mut args = vec![
        "--steam-moveapp".to_string(),
        app_id.to_string(),
        "--library".to_string(),
        opts.library_path.clone(),
    ];
    if opts.add_library {
        args.push("--add-library".to_string());
    }
    if opts.wait {
        args.push("--wait".to_string());
    }
    let (timeout_ms, cancel) = if opts.wait {
        (MOVE_WAIT_TIMEOUT_MS, cancel)
    } else {
        (HELPER_TIMEOUT_MS, None)
    };
    let Ok((parsed, stderr)) = call_helper(ctx, app_id, &helper, args, timeout_ms, cancel) else {
        return unavailable("helper-failed");
    };
    let number = |key: &str| {
        parsed
            .get(key)
            .filter(|v| v.is_number())
            .and_then(|v| int(Some(v)))
    };
    if result_is(&parsed, "ok") {
        return MoveAppOutcome::Ok {
            tracked: flag(&parsed, "tracked"),
            finished: flag(&parsed, "finished"),
            install_state: number("installState"),
            folder_index: number("folderIndex"),
            reason: text(&parsed, "reason"),
            added_library: added_library(&parsed),
        };
    }
    if result_is(&parsed, "not-settled") {
        let reason = text(&parsed, "reason").unwrap_or_else(|| "verify-pending".to_string());
        warn(app_id, &format!("move not settled: {reason}"), &stderr);
        return MoveAppOutcome::NotSettled {
            reason,
            install_state: number("installState"),
            folder_index: number("folderIndex"),
            nudged: flag(&parsed, "nudged"),
            added_library: added_library(&parsed),
        };
    }
    if result_is(&parsed, "refused") {
        if let Some(reason) = text(&parsed, "reason") {
            warn(app_id, &format!("MoveApp refused: {reason}"), &stderr);
            return MoveAppOutcome::Refused { reason };
        }
    }
    if result_is(&parsed, "error") {
        if let (Some(stage), Some(code)) = (
            text(&parsed, "stage"),
            parsed.get("eAppUpdateError").filter(|v| v.is_number()),
        ) {
            let code = int(Some(code)).unwrap_or(0);
            warn(app_id, &format!("{stage} EAppUpdateError {code}"), &stderr);
            return MoveAppOutcome::Error {
                stage,
                code,
                added_library: added_library(&parsed),
            };
        }
    }
    if result_is(&parsed, "unavailable") {
        if let Some(reason) = text(&parsed, "reason") {
            warn(app_id, &format!("move unavailable: {reason}"), &stderr);
            return MoveAppOutcome::Unavailable { reason };
        }
    }
    warn(app_id, "helper-failed (unrecognised result line)", &stderr);
    unavailable("helper-failed")
}
