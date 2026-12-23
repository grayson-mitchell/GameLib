//! The bottled uninstall (96.3-11, PD-05): `uninstallBottleGameDirectly` of `uninstallBottle.ts`, the direct
//! removal of a title installed in the `GameLibSteam` CrossOver bottle, replayed from golden/uninstall_bottle.
//!
//! It runs as the fourth mode of the native uninstall op ([`crate::uninstall::UninstallMode::Bottle`]),
//! beside the native direct leg it shares its helpers with (`fail_uninstall`, `refuse_with_removal_notice`,
//! `push_request_notice`, `send_done`, the owner's observe with its one retry): none of them is copied.
//!
//! What it does, in the TS order, every step over the same ports the TS crossed:
//!
//! 1. the appId must be a canonical `u32` before any path is built from it (the TS `NUMERIC_APP_ID`, stricter:
//!    `007` and a number past `u32` are refused rather than turned into another app's manifest name);
//! 2. the library entry's `install_path` must resolve inside the bottle's `steamapps/common`;
//! 3. the bottle manifest is read through `steampoll_acf_read_state` (`source: bottle`): unreadable and
//!    mid-download refuse with a terminal `done`, absent only observes;
//! 4. the install folder must be exactly one plain folder under `common/` (nested and escaping refuse);
//! 5. a folder another manifest shares removes this title's manifest only;
//! 6. otherwise `safety_check_removal` then `safety_remove_tree` delete the folder (the trust root is the
//!    bottle's own `common/`, never the manifest), and a refusal or failed delete answers through
//!    `refuse_with_removal_notice`;
//! 7. the manifest goes last, and the owner's observe flips the library entry.
//!
//! The manifest is removed here, not by Rust's `remove_copy`: the path is built from the `u32` appId inside the
//! bottle's `steamapps` and removed only when it is a regular file there (T-96.3-27).
//!
//! Where it differs from the TypeScript (recorded in `uninstall_bottle/deltas.json`): the observe is retried once
//! (the 90.3-04 fix of the native leg), and an observe that still rejects, which the TS let reject the whole
//! uninstall, answers `failed` with the retry notice; a manifest that is not a regular file fails with Rust's
//! own words, not Node's `ERR_FS_EISDIR` text.
//!
//! Secret hygiene (T-28-04): a log line names the appId (digits), other appIds and a fixed word, never a
//! path, an installdir or an error's text. The answers' `stderr` keeps its words, which the `uninstall_bottle`
//! goldens pin, and is not a log line.

use std::path::{Path, PathBuf, MAIN_SEPARATOR};

use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Outcome, RemoveReply};
use serde_json::{json, Value};

use crate::delete::{
    check_removal, exec_ok, exec_refused, fail_uninstall, observe_with_one_retry_from,
    refuse_with_removal_notice, send_done, steam_safety_request, RemovalInputs, SafetyRefusal,
};
use crate::ports::InstallCtx;
use crate::uninstall::{entry_install_path, resolve, resolve_install_root, InstallRoot};

/// The poll and observe source of a copy in the `GameLibSteam` bottle.
const SOURCE: &str = "bottle";

/// What `findOtherManifestsWithInstalldir` answers when the scan could not run: a transport failure must
/// never read as "no conflict" (T-75-55).
const UNKNOWN_CONFLICT: &str = "<unknown>";

/// `installdirShape`: whether an untrusted manifest `installdir` is one plain folder under `common/`.
#[derive(Debug, PartialEq, Eq)]
enum Shape {
    /// Exactly one plain segment.
    Single(String),
    /// Plain relative segments, more than one (`Studio/GameB`): its top folder may be shared.
    Nested,
    /// Absolute, carrying `\`, `:` or NUL, or a `.` or `..` segment.
    Escaping,
}

/// `installdirShape` of `installdirShape.ts` (the stricter twin: a `.` segment escapes too). Empty segments from
/// a repeated or trailing `/` are ignored.
fn installdir_shape(installdir: &str) -> Shape {
    if installdir.contains(['\\', ':', '\0']) || installdir.starts_with('/') {
        return Shape::Escaping;
    }
    let segments: Vec<&str> = installdir.split('/').filter(|s| !s.is_empty()).collect();
    if segments.is_empty() || segments.iter().any(|s| *s == "." || *s == "..") {
        return Shape::Escaping;
    }
    match segments.as_slice() {
        [one] => Shape::Single((*one).to_string()),
        _ => Shape::Nested,
    }
}

/// `rawInstalldirFromInstallPath`: the verbatim tail of `install_path` after `<steamapps>/common/`, `None`
/// when it does not start with that prefix (an absolute installdir replaced the whole path).
fn raw_installdir(steamapps: &str, install_path: &str) -> Option<String> {
    let with_sep = |p: &str| {
        if p.ends_with(MAIN_SEPARATOR) {
            p.to_string()
        } else {
            format!("{p}{MAIN_SEPARATOR}")
        }
    };
    let prefix = with_sep(&format!("{}common", with_sep(steamapps)));
    install_path.strip_prefix(&prefix).map(str::to_string)
}

/// The appId as a `u32` when its text is that number's own spelling (digits, no leading zero, in range).
fn canonical_app_id(app_id: &str) -> Option<u32> {
    let number: u32 = app_id.parse().ok()?;
    (number.to_string() == app_id).then_some(number)
}

/// `rmSync(path, { force: true })` for the manifest: a regular file is removed, a missing path is fine, and
/// anything else (a folder, a link, a device) is an error and left alone. `remove_file` unlinks a link
/// itself and never follows it, but a link here is refused all the same: Steam does not write one.
fn remove_manifest(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => {
            std::fs::remove_file(path).map_err(|e| e.to_string())
        }
        Ok(_) => Err(format!("not a regular file: {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// A guarded removal that did not complete: `refused` (nothing was attempted) or `failed` (a delete ran and
/// its effect is unconfirmed), with the first blocking item's reason.
struct Blocked {
    outcome: &'static str,
    refusal: SafetyRefusal,
}

fn failed(reason: &str) -> Blocked {
    Blocked {
        outcome: "failed",
        refusal: SafetyRefusal {
            reason: reason.to_string(),
            other_key: None,
        },
    }
}

/// Kleene fold of the items' verdicts: `no` beats `unknown`, everything else needs all `yes`.
fn fold(items: &[gamelib_safety::wire::Item]) -> Tri {
    items
        .iter()
        .fold(Tri::Yes, |acc, item| acc.and(item.verdict))
}

/// `removeTree`: the re-check and the delete inside Rust. A rejection or a reply that does not answer the
/// request, or whose outcome disagrees with its verdict, is `failed` (the delete's effect is unconfirmed).
fn remove_tree(ctx: &InstallCtx, request: &Value) -> Result<(), Blocked> {
    let raw = ctx
        .safety
        .op("safety_remove_tree", request.clone())
        .map_err(|_| failed("rust-invoke-failed"))?;
    let reply: RemoveReply = serde_json::from_value(raw).map_err(|_| failed("bad-reply"))?;
    let targets = request["targets"].as_array().cloned().unwrap_or_default();
    let answers = reply.items.len() == targets.len()
        && targets
            .iter()
            .zip(&reply.items)
            .all(|(t, i)| t["id"].as_str() == Some(i.id.as_str()))
        && fold(&reply.items) == reply.overall;
    let agrees = match reply.outcome {
        Outcome::Removed => reply.overall == Tri::Yes,
        Outcome::Refused => reply.overall != Tri::Yes,
        Outcome::Failed => true,
    };
    if !answers || !agrees {
        return Err(failed("bad-reply"));
    }
    if reply.outcome == Outcome::Removed {
        return Ok(());
    }
    let item = reply.items.iter().find(|i| i.verdict != Tri::Yes);
    Err(Blocked {
        outcome: if reply.outcome == Outcome::Failed {
            "failed"
        } else {
            "refused"
        },
        refusal: SafetyRefusal {
            reason: item
                .and_then(|i| serde_json::to_value(i.reason).ok())
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| "bad-reply".to_string()),
            other_key: item.and_then(|i| i.other_key.clone()),
        },
    })
}

/// `guardedRemoveTree`: check first, delete only on an overall `yes`.
fn guarded_remove_tree(ctx: &InstallCtx, request: &Value) -> Result<(), Blocked> {
    check_removal(ctx, request.clone()).map_err(|refusal| Blocked {
        outcome: "refused",
        refusal,
    })?;
    remove_tree(ctx, request)
}

/// The manifest is confirmed gone (or never there): the owner's observe flips the entry, pushes it, sends
/// `done` and fires the toast, retried once. A rejection that survives the retry is `failed` with the retry
/// notice, so GameLib keeps its state (the TS let it reject the uninstall).
fn complete(ctx: &InstallCtx, app_id: &str, inputs: &RemovalInputs) -> Value {
    match observe_with_one_retry_from(ctx, app_id, inputs, SOURCE) {
        Ok(()) => Value::Object(exec_ok()),
        Err(e) => {
            let failure = format!("Failed to remove bottle install: Error: {e}");
            log::warn!(
                "SteamGame: uninstallBottleGameDirectly could not confirm the removal of appId {app_id}"
            );
            fail_uninstall(ctx, app_id, &failure)
        }
    }
}

/// `failUninstall` for a manifest that could not be removed.
fn manifest_failed(ctx: &InstallCtx, app_id: &str, error: &str) -> Value {
    log::warn!(
        "SteamGame: uninstallBottleGameDirectly failed to remove the manifest for appId {app_id}"
    );
    fail_uninstall(
        ctx,
        app_id,
        &format!("Failed to remove bottle install: {error}"),
    )
}

/// The terminal `done` and the refusal answer for an install state that cannot be uninstalled now.
fn refuse_settled(ctx: &InstallCtx, app_id: &str, stderr: String) -> Value {
    send_done(ctx, app_id);
    exec_refused(&stderr)
}

/// `uninstallBottleGameDirectly`: see the module doc. Never panics and never errors: every outcome is an
/// `ExecResult` (`{ stdout, stderr, refused?, failed? }`).
pub fn uninstall_bottle_directly(ctx: &InstallCtx, app_id: &str, inputs: &RemovalInputs) -> Value {
    // The appId is renderer-supplied and is validated here before BOTH delete targets are built (34.13 A-12).
    let Some(app_number) = canonical_app_id(app_id) else {
        log::warn!("SteamGame: uninstallBottleGameDirectly rejected a non-numeric appId");
        return exec_refused("Refused to uninstall: invalid appId");
    };

    // The entry's own recorded install path must resolve inside the bottle: the library entry answers "is
    // this the install the user is looking at", the ACF containment below "is the ACF's installdir safe".
    let entry_path = entry_install_path(ctx, app_id);
    let steamapps = match (
        resolve_install_root(ctx, inputs, entry_path.as_deref()),
        inputs.roots.bottle_steamapps_root.as_deref(),
    ) {
        (Some(InstallRoot::Bottle), Some(steamapps)) => steamapps,
        _ => {
            log::warn!(
                "SteamGame: uninstallBottleGameDirectly refused for appId {app_id}: the library entry's install_path does not resolve inside the bottle root"
            );
            return exec_refused(&format!(
                "Refused to uninstall: install_path does not resolve inside the bottle for appId {app_id}"
            ));
        }
    };

    let state = match ctx.poll.op(
        "steampoll_acf_read_state",
        json!({ "roots": inputs.roots, "appId": app_id, "source": SOURCE }),
    ) {
        Ok(state) => state,
        Err(_) => {
            log::warn!(
                "SteamLibraryManager: readAcfState({app_id}, '{SOURCE}') could not read manifests, state unknown"
            );
            json!({ "state": "unknown" })
        }
    };
    let recorded_path = state["installPath"].as_str().filter(|p| !p.is_empty());
    let install_path = match (state["state"].as_str(), recorded_path) {
        (Some("unknown"), _) => {
            log::warn!(
                "SteamGame: uninstallBottleGameDirectly refused for appId {app_id}: the bottle manifest could not be read"
            );
            return refuse_settled(
                ctx,
                app_id,
                format!(
                    "Refused to uninstall: the install state for appId {app_id} could not be read \u{2014} try again"
                ),
            );
        }
        (Some("downloading"), _) => {
            log::warn!(
                "SteamGame: uninstallBottleGameDirectly refused for appId {app_id} \u{2014} the bottle manifest is mid-download/partial, cancel the in-progress install first"
            );
            return refuse_settled(
                ctx,
                app_id,
                format!(
                    "Refused to uninstall: the install for appId {app_id} is still in progress \u{2014} cancel it before uninstalling"
                ),
            );
        }
        (Some("installed"), Some(path)) => path,
        _ => {
            log::warn!(
                "SteamGame: uninstallBottleGameDirectly found no installed bottle manifest for appId {app_id} \u{2014} nothing to remove"
            );
            return complete(ctx, app_id, inputs);
        }
    };

    // The installdir must be exactly one plain folder under common/: a nested `Studio/GameB` would delete
    // all of common/Studio, a parent other apps may share (80-REVIEW C/EXTRA-01).
    let common_root = resolve(&Path::new(steamapps).join("common"));
    let shape = match raw_installdir(steamapps, install_path) {
        Some(raw) => installdir_shape(&raw),
        None => Shape::Escaping,
    };
    let segment = match shape {
        Shape::Nested => {
            log::warn!(
                "SteamGame: uninstallBottleGameDirectly refused appId {app_id}: the installdir is nested, so its top folder may be shared with other apps"
            );
            return exec_refused(&format!(
                "Refused to uninstall: the install folder for appId {app_id} is not a single folder under common/"
            ));
        }
        Shape::Single(segment) => segment,
        Shape::Escaping => String::new(),
    };
    let first_below_common = resolve(Path::new(install_path))
        .strip_prefix(&common_root)
        .ok()
        .and_then(|rel| rel.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    if segment.is_empty() || first_below_common.as_deref() != Some(segment.as_str()) {
        log::warn!(
            "SteamGame: uninstallBottleGameDirectly rejected an install path outside the bottle's common/ dir for appId {app_id}"
        );
        return exec_refused(&format!(
            "Refused to uninstall: unsafe path for appId {app_id}"
        ));
    }

    // One top-level folder under common/, this title's own, and nothing else: a shared depot's files live
    // under the owning app's own installdir, never under this one.
    let install_root: PathBuf = common_root.join(&segment);
    let manifest: PathBuf = Path::new(steamapps).join(format!("appmanifest_{app_number}.acf"));

    // Two installed appIds can declare the SAME installdir (a game and its server, regional SKUs). The scan
    // answers every OTHER appId on it; a scan that cannot run reads as shared, never as free.
    let conflicting: Vec<String> = match ctx.poll.op(
        "steampoll_acf_find_other_manifests",
        json!({ "steamappsDir": steamapps, "installdir": segment, "appId": app_id }),
    ) {
        Ok(Value::Array(ids)) => ids
            .iter()
            .map(|id| id.as_str().unwrap_or(UNKNOWN_CONFLICT).to_string())
            .collect(),
        _ => vec![UNKNOWN_CONFLICT.to_string()],
    };
    if !conflicting.is_empty() {
        log::warn!(
            "SteamGame: uninstallBottleGameDirectly \u{2014} the installdir is shared with appId(s) {}; removing this title's manifest only and leaving the shared directory in place",
            conflicting.join(",")
        );
        if let Err(e) = remove_manifest(&manifest) {
            return manifest_failed(ctx, app_id, &e);
        }
        return complete(ctx, app_id, inputs);
    }

    // After every refusal above, the install root goes through the Rust guard. The trust root is the bottle's
    // own steamapps/common, and the request carries every other store's known installs, so a game inside
    // this root refuses naming it. A non-yes verdict keeps the manifest so a second click re-runs the checks.
    let request = steam_safety_request(
        ctx,
        app_id,
        inputs,
        json!([{
            "id": "install",
            "path": install_root.to_string_lossy(),
            "kind": "game-install",
            "trustRoot": common_root.to_string_lossy(),
        }]),
    );
    if let Err(blocked) = guarded_remove_tree(ctx, &request) {
        return refuse_with_removal_notice(ctx, app_id, inputs, blocked.outcome, &blocked.refusal);
    }

    if let Err(e) = remove_manifest(&manifest) {
        return manifest_failed(ctx, app_id, &e);
    }
    log::info!("SteamGame: removed bottle install for appId {app_id}");
    complete(ctx, app_id, inputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a log call must never carry: a path, an installdir name or an error's text (T-28-04).
    const BANNED_IN_LOG: [&str; 5] = ["display()", "{e}", "{error}", "{failure}", "{segment}"];

    /// The `log::` calls of `src` (through their closing `);`) that hold a banned token, comment lines removed.
    fn log_calls_with_banned_text(src: &str) -> Vec<String> {
        let code: String = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut hits = Vec::new();
        let mut rest = code.as_str();
        while let Some(start) = rest.find("log::") {
            let call = &rest[start..];
            let end = call.find(");").map_or(call.len(), |e| e + 2);
            let text = &call[..end];
            if BANNED_IN_LOG.iter().any(|b| text.contains(b)) {
                hits.push(text.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            rest = &call[end..];
        }
        hits
    }

    #[test]
    fn bottle_delete_logs_name_the_app_id_and_a_word_only() {
        let whole = include_str!("bottle_delete.rs");
        let code = whole
            .split("#[cfg(test)]")
            .next()
            .expect("the non-test part of the file");
        assert!(
            code.contains("pub fn uninstall_bottle_directly"),
            "anti-vacuity: the real non-test code"
        );
        assert!(
            code.matches("log::").count() >= 8,
            "anti-vacuity: the file's log calls are in scope"
        );
        assert_eq!(log_calls_with_banned_text(code), Vec::<String>::new());
    }

    #[test]
    fn the_bottle_delete_log_scan_can_fail() {
        let planted = "    log::warn!(\"x \\\"{}\\\"\", manifest.display());\n    log::warn!(\n        \"y: {e}\"\n    );\n";
        assert_eq!(log_calls_with_banned_text(planted).len(), 2, "{planted}");
        let clean = "    log::info!(\"removed bottle install for appId {app_id}\");\n    // log::warn!(\"{e}\");\n";
        assert!(log_calls_with_banned_text(clean).is_empty());
    }

    #[test]
    fn bottle_delete_installdir_shape_is_one_plain_folder_or_a_refusal() {
        assert_eq!(installdir_shape("Hoard"), Shape::Single("Hoard".into()));
        assert_eq!(installdir_shape("Hoard/"), Shape::Single("Hoard".into()));
        assert_eq!(installdir_shape("..Hoard"), Shape::Single("..Hoard".into()));
        assert_eq!(installdir_shape("Studio/GameB"), Shape::Nested);
        for escaping in [
            "", "/", "/abs", "..", "../x", "./Hoard", "a/./b", "C:Hoard", "a\\b", "a\0b",
        ] {
            assert_eq!(installdir_shape(escaping), Shape::Escaping, "{escaping:?}");
        }
    }

    #[test]
    fn bottle_delete_raw_installdir_is_the_tail_after_common() {
        let sep = MAIN_SEPARATOR;
        let steamapps = format!("{sep}b{sep}steamapps");
        let under = |tail: &str| format!("{steamapps}{sep}common{sep}{tail}");
        assert_eq!(
            raw_installdir(&steamapps, &under("Hoard")),
            Some("Hoard".into())
        );
        assert_eq!(
            raw_installdir(&format!("{steamapps}{sep}"), &under("Studio/GameB")),
            Some("Studio/GameB".into())
        );
        assert_eq!(
            raw_installdir(&steamapps, &format!("{sep}elsewhere{sep}Hoard")),
            None
        );
        assert_eq!(
            raw_installdir(&steamapps, &format!("{steamapps}{sep}common")),
            None
        );
    }

    #[test]
    fn bottle_delete_app_id_is_a_canonical_u32_or_nothing() {
        assert_eq!(canonical_app_id("4242001"), Some(4_242_001));
        for bad in [
            "",
            "007",
            "-1",
            "+5",
            "../4242001",
            "4294967296",
            "12 ",
            "１２",
        ] {
            assert_eq!(canonical_app_id(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn bottle_delete_manifest_goes_only_as_a_regular_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("appmanifest_1.acf");
        std::fs::write(&file, "x").expect("write");
        assert_eq!(remove_manifest(&file), Ok(()));
        assert!(!file.exists());
        // `force: true`: a manifest that is already gone is fine.
        assert_eq!(remove_manifest(&file), Ok(()));

        let folder = dir.path().join("appmanifest_2.acf");
        std::fs::create_dir_all(folder.join("keep")).expect("mkdir");
        assert!(remove_manifest(&folder).is_err());
        assert!(folder.join("keep").exists(), "a folder is left alone");

        #[cfg(unix)]
        {
            let target = dir.path().join("target");
            std::fs::write(&target, "x").expect("write");
            let link = dir.path().join("appmanifest_3.acf");
            std::os::unix::fs::symlink(&target, &link).expect("link");
            assert!(remove_manifest(&link).is_err());
            assert!(link.exists() && target.exists(), "a link is left alone");
        }
    }
}
