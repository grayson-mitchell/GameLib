//! The native uninstall terminals (90.1-13), ported from `gameUninstall.ts` and replayed from
//! golden/uninstall: [`uninstall_native`] in mode `gamelib` (the "Delete Steam games directly in
//! GameLib" setting ON: `uninstallNativeInGameLib`), `direct` (the removal leg the route shell calls for
//! an install the running Steam never adopted: `removeNativeInstallDirectly`) and `delegate` (Steam
//! uninstalls it: `steam://uninstall/<id>` and the uninstall poll start, refused on Windows and Linux for
//! a game seen running).
//!
//! The uninstall route (`gamelib-steamlaunch`) decides bridge, bottle or native and reads the
//! pending-adoption record; it calls this op in a native mode for a native-root install, and in mode
//! `bottle` (96.3-11) for an install inside the `GameLibSteam` bottle, which runs [`crate::bottle_delete`]
//! and words its own refusals. The native modes re-check what makes them safe on their own: the library
//! entry's `install_path` must resolve inside a registered native library (the TS `root === null`
//! refusal) and the appId must be numeric before any URL or path is built from it.
//!
//! `nativeCopy` (quick 261230-l5r): with several installs of one title (native, `GameLibSteam` bottle,
//! bridge bottle) the library entry's `install_path` may name another one of them. A caller that means
//! the Steam library's install says so, and the path is read from that install's own manifest instead
//! (source `native`, installed, non-empty). Everything after that is unchanged, the native-library check
//! first. A manifest that cannot name the folder refuses. No path is ever an argument.
//!
//! The reply is the TS `ExecResult` (`{ stdout, stderr, refused?, failed? }`), plus
//! `clearPendingAdoption: true` wherever the TS cleared the pending-adoption record (see `delete.rs`),
//! and `handedOffToSteam: true` when Steam was asked to uninstall and the game is not gone yet.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::bottle_delete::uninstall_bottle_directly;
use crate::delete::{
    decide_native_delete, exec_flagged, exec_ok_handed_to_steam, exec_refused, is_numeric_app_id,
    is_process_running_from_folder, push_request_notice, remove_native_install_directly, send_done,
    title_of, unwatch_adoption, NativeDeleteDecision, RemovalInputs,
};
use crate::location::{normalize_lexical, steam_libraries};
use crate::ports::InstallCtx;

/// Which native terminal the route shell asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UninstallMode {
    /// Setting ON: running check, Steam's UninstallApp, the guarded delete as the fallback.
    Gamelib,
    /// The guarded removal leg alone (an unadopted GameLib install).
    Direct,
    /// Hand the uninstall to Steam and poll for it: the setting is OFF, or on Windows and Linux Steam is
    /// running or the user confirmed nothing, whatever the setting says.
    Delegate,
    /// A title installed in the `GameLibSteam` bottle: the direct removal of its folder and manifest
    /// (PD-05, 96.3-11; `uninstallBottleGameDirectly`, ported as [`crate::bottle_delete`]).
    Bottle,
}

/// `steaminstall_uninstall_native`'s argument: the app, the mode and the shell's removal inputs.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallArgs {
    pub app_id: String,
    pub mode: UninstallMode,
    /// Take the install path from the native install's own manifest, not from the library entry (see the
    /// module doc). Not allowed in mode `bottle`.
    #[serde(default)]
    pub native_copy: bool,
    /// With `native_copy` only, and then always: where the user saw the native install. The manifest still names
    /// the folder that is deleted; a manifest that names another one than this refuses the uninstall.
    #[serde(default)]
    pub expected_path: Option<String>,
    #[serde(flatten)]
    pub inputs: RemovalInputs,
}

/// Where an install path lives (`resolveInstallRoot`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallRoot {
    Bottle,
    Native,
}

/// `isPathContainedIn`: `candidate` strictly inside `root` (both already resolved).
fn is_path_contained_in(root: &Path, candidate: &Path) -> bool {
    candidate
        .strip_prefix(root)
        .is_ok_and(|rel| rel.components().next().is_some())
}

/// `path.resolve`: absolute and normalised.
pub(crate) fn resolve(path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize_lexical(path)
    } else {
        normalize_lexical(&std::env::current_dir().unwrap_or_default().join(path))
    }
}

/// `resolveInstallRoot`: on macOS the CrossOver bottle's `steamapps/common` first, then every
/// registered native library's `steamapps/common`; `None` when `install_path` is in neither (the caller
/// must refuse, never guess). Containment is by path components, never a string prefix.
pub fn resolve_install_root(
    ctx: &InstallCtx,
    inputs: &RemovalInputs,
    install_path: Option<&str>,
) -> Option<InstallRoot> {
    let install_path = install_path.filter(|p| !p.trim().is_empty())?;
    let candidate = resolve(Path::new(install_path));
    if ctx.platform == "darwin" {
        if let Some(bottle) = inputs.roots.bottle_steamapps_root.as_deref() {
            if is_path_contained_in(&resolve(&Path::new(bottle).join("common")), &candidate) {
                return Some(InstallRoot::Bottle);
            }
        }
    }
    steam_libraries(&inputs.roots.steam_root)
        .iter()
        .any(|library| {
            let common = resolve(&Path::new(library).join("steamapps").join("common"));
            is_path_contained_in(&common, &candidate)
        })
        .then_some(InstallRoot::Native)
}

/// The library entry's `install.install_path`.
pub(crate) fn entry_install_path(ctx: &InstallCtx, app_id: &str) -> Option<String> {
    ctx.owner
        .entry(app_id)?
        .get("install")?
        .get("install_path")?
        .as_str()
        .map(str::to_string)
}

/// The native install's folder as its own manifest places it: `None` when that manifest is absent,
/// mid-download, unreadable or names no folder.
fn native_copy_path(ctx: &InstallCtx, app_id: &str, inputs: &RemovalInputs) -> Option<String> {
    let acf = ctx
        .poll
        .op(
            "steampoll_acf_read_state",
            json!({ "roots": inputs.roots, "appId": app_id, "source": "native" }),
        )
        .ok()?;
    if acf["state"].as_str() != Some("installed") {
        return None;
    }
    acf["installPath"]
        .as_str()
        .filter(|path| !path.is_empty())
        .map(str::to_string)
}

/// The refusal of a native install that is no longer where the user saw it.
fn refuse_moved(app_id: &str) -> Value {
    log::warn!(
        "steaminstall_uninstall_native: the native install of {app_id} is not where it was listed, refused"
    );
    exec_refused(&format!(
        "Refused to uninstall: the native install is not where it was listed for appId {app_id}"
    ))
}

/// `startUninstallPollingAfterHandoff`: the Rust uninstall poll, after the uninstall was handed to
/// Steam. A failed start is logged, never reported as a failed uninstall (80-REVIEW C-WR-03).
fn start_uninstall_polling_after_handoff(ctx: &InstallCtx, app_id: &str, inputs: &RemovalInputs) {
    let args = json!({
        "appId": app_id,
        "title": title_of(ctx, app_id),
        "roots": inputs.roots,
        "source": "native",
        "intervalMs": 3000,
        "bridgeAuthoritative": inputs.bridge_authoritative,
    });
    if let Err(e) = ctx.poll.op("steampoll_uninstall_start", args) {
        log::warn!(
            "SteamGame: uninstall poll start failed for appId {app_id} after the Steam hand-off: {e}"
        );
    }
}

/// The refusal of a game seen running: the notice, `done` unless GameLib shows it as playing ([`send_done`]), and the
/// `refused` answer.
fn refuse_running(ctx: &InstallCtx, app_id: &str) -> Value {
    push_request_notice(ctx, app_id, "uninstall-refused-running", None);
    let reason = format!("Refused to uninstall: {app_id} is running");
    log::warn!("SteamGame: {reason}");
    send_done(ctx, app_id);
    exec_refused(&reason)
}

/// Whether the game is seen running, asked on Windows and Linux before the uninstall is handed to Steam:
/// the running app id, then the processes of the game's folder (none on Windows). Unlike
/// [`decide_native_delete`], a check that fails does not refuse, because GameLib deletes nothing here and
/// Steam decides.
fn seen_running(ctx: &InstallCtx, app_id: &str, install_path: Option<&str>) -> bool {
    let failed = |which: &str| {
        log::warn!("SteamGame: the running check of appId {app_id} failed ({which})");
    };
    match ctx
        .poll
        .op("steampoll_read_running_app_id", json!({ "strict": true }))
    {
        Ok(id) if id.as_f64().is_some() && app_id.parse::<f64>().ok() == id.as_f64() => {
            return true;
        }
        Ok(_) => {}
        Err(_) => failed("app-id read"),
    }
    let Some(folder) = install_path else {
        return false;
    };
    // The error text can hold the folder, so it is not logged.
    is_process_running_from_folder(ctx, folder).unwrap_or_else(|_| {
        failed("process list");
        false
    })
}

/// `uninstallNativeInGameLib`: the setting-ON route. Every refusal sends `done` itself, because
/// uninstaller.ts suppresses it for Steam.
fn uninstall_native_in_gamelib(
    ctx: &InstallCtx,
    app_id: &str,
    install_path: Option<&str>,
    expected_path: Option<&str>,
    inputs: &RemovalInputs,
) -> Value {
    let refuse = |reason: String| {
        log::warn!("SteamGame: {reason}");
        send_done(ctx, app_id);
        exec_refused(&reason)
    };
    match decide_native_delete(ctx, app_id, install_path) {
        NativeDeleteDecision::SteamUninstalled => {
            start_uninstall_polling_after_handoff(ctx, app_id, inputs);
            unwatch_adoption(ctx, app_id);
            exec_ok_handed_to_steam()
        }
        NativeDeleteDecision::Fallback { why } => {
            // The running check and Steam's answer took time, and the remover reads the manifest for itself.
            if expected_path.is_some()
                && native_copy_path(ctx, app_id, inputs).as_deref() != expected_path
            {
                send_done(ctx, app_id);
                return refuse_moved(app_id);
            }
            log::info!("SteamGame: deleting appId {app_id} in GameLib ({why})");
            remove_native_install_directly(ctx, app_id, inputs)
        }
        NativeDeleteDecision::RefusedRunning => refuse_running(ctx, app_id),
        NativeDeleteDecision::SteamError { code } => {
            push_request_notice(ctx, app_id, "uninstall-steam-error", Some(code));
            refuse(format!(
                "Steam refused to uninstall {app_id} (error {code})"
            ))
        }
        NativeDeleteDecision::Refused { reason } => {
            push_request_notice(ctx, app_id, "uninstall-check-failed", None);
            refuse(format!("Refused to uninstall: {reason} for appId {app_id}"))
        }
    }
}

/// The delegate terminal: on Windows and Linux refuse a game [`seen_running`]; else open
/// `steam://uninstall/<id>` (built only from a numeric appId, T-03-01), start the uninstall poll, and stop
/// the adoption watch. The state is never flipped here (D-02): the poll flips it when Steam removes the
/// manifest.
fn delegate_to_steam(
    ctx: &InstallCtx,
    app_id: &str,
    install_path: Option<&str>,
    inputs: &RemovalInputs,
) -> Value {
    if ctx.platform != "darwin" && seen_running(ctx, app_id, install_path) {
        return refuse_running(ctx, app_id);
    }
    let url = format!("steam://uninstall/{app_id}");
    log::info!("SteamGame: delegating uninstall for appId {app_id} via {url}");
    if let Err(e) = ctx.opener.open(&url) {
        log::warn!("SteamGame: could not open {url} for appId {app_id}: {e}");
        return exec_flagged(&format!("Failed to open {url}: {e}"), "failed");
    }
    start_uninstall_polling_after_handoff(ctx, app_id, inputs);
    unwatch_adoption(ctx, app_id);
    exec_ok_handed_to_steam()
}

/// `steaminstall_uninstall_native`: one native-root uninstall in the mode the route shell chose. Never
/// panics and never errors: every outcome is an `ExecResult` (see the module doc).
pub fn uninstall_native(ctx: &InstallCtx, args: &UninstallArgs) -> Value {
    let app_id = args.app_id.as_str();
    if args.mode == UninstallMode::Bottle {
        // The bottle leg inverts the native root check and words its own refusals (the TS order: the
        // numeric appId first, then "inside the bottle"), so it runs before either native check.
        return uninstall_bottle_directly(ctx, app_id, &args.inputs);
    }
    let install_path = if args.native_copy {
        let path = is_numeric_app_id(app_id)
            .then(|| native_copy_path(ctx, app_id, &args.inputs))
            .flatten();
        let Some(path) = path else {
            log::warn!(
                "steaminstall_uninstall_native: {app_id} has no readable native install, refused"
            );
            return exec_refused(&format!(
                "Refused to uninstall: no readable native install for appId {app_id}"
            ));
        };
        if Some(path.as_str()) != args.expected_path.as_deref() {
            return refuse_moved(app_id);
        }
        Some(path)
    } else {
        entry_install_path(ctx, app_id)
    };
    match resolve_install_root(ctx, &args.inputs, install_path.as_deref()) {
        Some(InstallRoot::Native) => {}
        Some(InstallRoot::Bottle) => {
            log::warn!(
                "SteamGame: native uninstall refused for appId {app_id}: the install_path resolves inside the CrossOver bottle"
            );
            return exec_refused(&format!(
                "Refused to uninstall: install_path resolves inside the CrossOver bottle, not a native library, for appId {app_id}"
            ));
        }
        None => {
            log::warn!(
                "SteamGame: uninstall() refused for appId {app_id}: install_path does not resolve inside any known root (bottle or native library)"
            );
            return exec_refused(&format!(
                "Refused to uninstall: install_path does not resolve inside any known root for appId {app_id}"
            ));
        }
    }
    if !is_numeric_app_id(app_id) {
        log::warn!("SteamGame: rejected non-numeric appId \"{app_id}\": not constructing a steam:// URL (T-03-01)");
        return exec_refused(&format!("Invalid appId: {app_id}"));
    }
    match args.mode {
        UninstallMode::Gamelib => uninstall_native_in_gamelib(
            ctx,
            app_id,
            install_path.as_deref(),
            args.expected_path.as_deref(),
            &args.inputs,
        ),
        UninstallMode::Direct => remove_native_install_directly(ctx, app_id, &args.inputs),
        UninstallMode::Delegate => {
            delegate_to_steam(ctx, app_id, install_path.as_deref(), &args.inputs)
        }
        // Answered before the native root checks above; kept total so a new check cannot panic here.
        UninstallMode::Bottle => uninstall_bottle_directly(ctx, app_id, &args.inputs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_mode_bottle_is_the_fourth_wire_mode() {
        for (word, mode) in [
            ("gamelib", UninstallMode::Gamelib),
            ("direct", UninstallMode::Direct),
            ("delegate", UninstallMode::Delegate),
            ("bottle", UninstallMode::Bottle),
        ] {
            let args: UninstallArgs = serde_json::from_value(json!({
                "appId": "1",
                "mode": word,
                "roots": { "steamRoot": "/s" },
            }))
            .expect("a mode word decodes");
            assert_eq!(args.mode, mode, "{word}");
        }
        let unknown = serde_json::from_value::<UninstallArgs>(json!({
            "appId": "1",
            "mode": "Bottle",
            "roots": { "steamRoot": "/s" },
        }));
        assert!(unknown.is_err(), "the wire words are lowercase");
    }
}
