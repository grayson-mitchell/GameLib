//! `restoreBridgeSteamApiOriginals` (`originalRestore.ts`, Phase 97.1-08; quick 261026-lif): restores the game-original
//! `steam_api(64).dll` behind every placed GameLib bridge shim that lost its `.gamelib-orig` backup.
//!
//! The original is fetched from the Steam depot into a staging tree INSIDE the bottle (`<bottle>/.gamelib-restore/<appId>`,
//! the same volume, never the live install), sha1-verified against the manifest the depot answered, and written ONLY as
//! `<shim>.gamelib-orig`. The live shim is never touched, so a running game is unaffected; the DRM stage's own swap
//! ([`super::restore::restore_drm_originals`]) renames the backup into place afterwards. The depot download is the
//! [`DepotSelectPort`] (production: `gamelib_steaminstall::bridge_ops::select_files_with`, which refuses an outside-root path
//! before any job, T-97.1-29); the bridge keeps its own containment and sha1 checks over what the download staged
//! (T-90.1-70), and the backup is written through [`write_bytes_atomically`] after [`parent_is_within_bottle`].
//!
//! The only game file this ever creates is a `.gamelib-orig` beside a shim, holding the game's own depot original. It never
//! writes a shim, never replaces a game file and never edits an exe (the DRM boundary).
//!
//! Never fails: every failure is a named per-file outcome. Held to the `drm_restore` and `drm_stage` goldens (the depot select
//! is the recorded `steaminstall_select_files` call).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use tokio_util::sync::CancellationToken;

use super::ports::DepotSelectPort;
use crate::clone::fs::guarded_remove;
use crate::originals::{
    backup_path_for, is_gamelib_shim_bytes, parent_is_within_bottle, probe_original_backup,
    write_bytes_atomically, OriginalProbe,
};
use crate::walk::{find_runtime_loaded_steam_api_dlls, is_contained_within, lexical_resolve};
use gamelib_steaminstall::bridge_ops::SelectFilesArgs;

/// What a restore of one shim answered (`RestoreOutcomeName`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreOutcomeName {
    Restored,
    AlreadyBackedUp,
    OriginalInPlace,
    NotInDepot,
    Refused,
    BackupRefused,
    DownloadFailed,
}

/// One shim's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub path: PathBuf,
    pub outcome: RestoreOutcomeName,
    /// A fixed phrase naming why, never a path.
    pub detail: Option<String>,
}

/// The whole restore's status (`RestoreResult.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreStatus {
    Ok,
    Partial,
    Error,
}

/// What [`restore_bridge_steam_api_originals`] answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreResult {
    pub status: RestoreStatus,
    pub outcomes: Vec<RestoreOutcome>,
}

/// What a restore runs over: one game in its own bottle, and the depot port.
pub struct RestoreInput<'a> {
    pub app_id: &'a str,
    pub bottle_dir: &'a Path,
    pub install_root: &'a Path,
    pub installdir: &'a str,
    /// The `defaultSteamPath` setting the depot select reads for the `localconfig.vdf` beta key.
    pub default_steam_path: Option<&'a str>,
    pub depot: &'a dyn DepotSelectPort,
    /// The caller's cancel: it ends the download.
    pub cancel: &'a CancellationToken,
}

/// The phrase a download whose reply could not be read answers (`genericInstallError`'s copy).
const GENERIC_DOWNLOAD_ERROR: &str = "The Steam download failed.";

/// One file the depot select downloaded (`SelectedFile`).
#[derive(Debug, Clone, PartialEq)]
struct SelectedFile {
    filename: String,
    sha1: String,
}

/// The depot select's reply, narrowed (`SelectFilesReply`).
#[derive(Debug, Clone, PartialEq)]
struct SelectReply {
    status: String,
    files: Vec<SelectedFile>,
    error: Option<String>,
}

/// `parseSelectFilesReply`: a malformed reply (one bad file included) is `error` with no files, so no file is claimed
/// fetched.
fn parse_select_reply(reply: &Value) -> SelectReply {
    let failed = || SelectReply {
        status: "error".to_string(),
        files: Vec::new(),
        error: Some(GENERIC_DOWNLOAD_ERROR.to_string()),
    };
    let Some(record) = reply.as_object() else {
        return failed();
    };
    let status = match record.get("status").and_then(Value::as_str) {
        Some(s @ ("done" | "cancelled" | "error")) => s.to_string(),
        _ => return failed(),
    };
    let error = match record.get("error") {
        None | Some(Value::Null) => None,
        Some(Value::String(e)) => Some(e.clone()),
        Some(_) => return failed(),
    };
    let Some(list) = record.get("files").and_then(Value::as_array) else {
        return failed();
    };
    let mut files = Vec::with_capacity(list.len());
    for item in list {
        let (Some(filename), Some(sha1), true) = (
            item.get("filename").and_then(Value::as_str),
            item.get("sha1").and_then(Value::as_str),
            item.get("size").is_some_and(Value::is_number),
        ) else {
            return failed();
        };
        files.push(SelectedFile {
            filename: filename.to_string(),
            sha1: sha1.to_string(),
        });
    }
    SelectReply {
        status,
        files,
        error,
    }
}

/// `normalizeDepotPath`: backslashes to slashes, leading slashes stripped, lowercased.
fn normalize_depot_path(path: &str) -> String {
    path.replace('\\', "/")
        .trim_start_matches('/')
        .to_lowercase()
}

/// `resolveContainedPath`: `filename` (backslashes read as slashes) under `root`, or `None` when it would leave it. The check
/// is lexical and before any file call, and an absolute name or a `..` segment is refused (a name that only begins with two
/// dots is inside).
fn resolve_contained_path(root: &Path, filename: &str) -> Option<PathBuf> {
    let name = filename.replace('\\', "/");
    if name.starts_with('/') {
        return None;
    }
    let dest = lexical_resolve(&root.join(&name));
    let rest = dest.strip_prefix(lexical_resolve(root)).ok()?;
    let first = rest.components().next();
    if matches!(first, Some(std::path::Component::ParentDir)) || rest.is_absolute() {
        return None;
    }
    Some(dest)
}

/// `sha1File`: the lowercase hex sha1 of a file, streamed.
fn sha1_file(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha1::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        hasher.update(&chunk[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The state of a backup path (`backupPathState`): absent, a regular file, or something else (a link, a directory).
#[derive(PartialEq, Eq)]
enum BackupPath {
    Absent,
    Regular,
    Refused,
}

fn backup_path_state(backup: &Path) -> BackupPath {
    match fs::symlink_metadata(backup) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => BackupPath::Regular,
        Ok(_) => BackupPath::Refused,
        Err(_) => BackupPath::Absent,
    }
}

fn outcome(path: &Path, outcome: RestoreOutcomeName, detail: Option<&str>) -> RestoreOutcome {
    RestoreOutcome {
        path: path.to_path_buf(),
        outcome,
        detail: detail.map(str::to_string),
    }
}

/// `restoreBridgeSteamApiOriginals`: see the module doc.
pub async fn restore_bridge_steam_api_originals(input: &RestoreInput<'_>) -> RestoreResult {
    let app_id = input.app_id;
    let bottle_dir = lexical_resolve(input.bottle_dir);
    let install_root = lexical_resolve(input.install_root);
    if app_id.is_empty()
        || !app_id.bytes().all(|b| b.is_ascii_digit())
        || !is_contained_within(&bottle_dir, &install_root)
    {
        return RestoreResult {
            status: RestoreStatus::Error,
            outcomes: Vec::new(),
        };
    }
    let staging_root = bottle_dir.join(".gamelib-restore").join(app_id);
    let result = restore_inner(input, &bottle_dir, &install_root, &staging_root).await;
    // Best effort: the staging tree goes, whatever the run did.
    if is_contained_within(&bottle_dir, &staging_root)
        && fs::symlink_metadata(&staging_root).is_ok()
    {
        let _ = guarded_remove(
            &bottle_dir.to_string_lossy(),
            &staging_root.to_string_lossy(),
        );
    }
    result
}

async fn restore_inner(
    input: &RestoreInput<'_>,
    bottle_dir: &Path,
    install_root: &Path,
    staging_root: &Path,
) -> RestoreResult {
    let app_id = input.app_id;
    let mut outcomes: Vec<RestoreOutcome> = Vec::new();
    let mut candidates: Vec<PathBuf> = Vec::new();
    for dll in find_runtime_loaded_steam_api_dlls(install_root, &[]) {
        let path = lexical_resolve(&dll.path);
        if !dll.is_gamelib_shim {
            outcomes.push(outcome(&path, RestoreOutcomeName::OriginalInPlace, None));
            continue;
        }
        let backup = backup_path_for(&path);
        match backup_path_state(&backup) {
            BackupPath::Refused => outcomes.push(outcome(
                &path,
                RestoreOutcomeName::BackupRefused,
                Some("backup path is a symlink or not a regular file"),
            )),
            BackupPath::Regular => {
                if probe_original_backup(bottle_dir, &path) == OriginalProbe::Restorable {
                    outcomes.push(outcome(&path, RestoreOutcomeName::AlreadyBackedUp, None));
                } else {
                    outcomes.push(outcome(
                        &path,
                        RestoreOutcomeName::BackupRefused,
                        Some("existing backup is not a restorable original"),
                    ));
                }
            }
            BackupPath::Absent => candidates.push(path),
        }
    }
    if candidates.is_empty() {
        return RestoreResult {
            status: RestoreStatus::Ok,
            outcomes,
        };
    }

    // The depot's own spelling of each wanted path, in the order the shims were found (a later shim of the same path
    // replaces the earlier one in place, as a `Map` set does).
    let mut wanted: Vec<(String, PathBuf)> = Vec::new();
    for path in &candidates {
        let rel = path.strip_prefix(install_root).unwrap_or(path);
        let key = normalize_depot_path(&rel.to_string_lossy());
        match wanted.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = path.clone(),
            None => wanted.push((key, path.clone())),
        }
    }
    let staging_steamapps = staging_root.join("steamapps");
    let reply = if input.cancel.is_cancelled() {
        SelectReply {
            status: "cancelled".to_string(),
            files: Vec::new(),
            error: None,
        }
    } else {
        let mut opts = json!({
            "os": "windows",
            "targetSteamappsDir": staging_steamapps,
            "installdir": input.installdir,
        });
        if let Some(path) = input.default_steam_path {
            opts["defaultSteamPath"] = json!(path);
        }
        let args = json!({
            "appId": app_id,
            "opts": opts,
            "selectPaths": wanted.iter().map(|(k, _)| k).collect::<Vec<_>>(),
        });
        match serde_json::from_value::<SelectFilesArgs>(args) {
            Ok(args) => {
                let raw = input.depot.select_files(args, input.cancel.clone()).await;
                parse_select_reply(&raw)
            }
            Err(_) => parse_select_reply(&Value::Null),
        }
    };

    if reply.status != "done" {
        let detail = if reply.status == "cancelled" {
            "cancelled".to_string()
        } else {
            reply
                .error
                .clone()
                .unwrap_or_else(|| "download failed".to_string())
        };
        for path in &candidates {
            outcomes.push(outcome(
                path,
                RestoreOutcomeName::DownloadFailed,
                Some(&detail),
            ));
        }
        return RestoreResult {
            status: RestoreStatus::Error,
            outcomes,
        };
    }

    let staged_install_root = staging_steamapps.join("common").join(input.installdir);
    for (key, path) in &wanted {
        let Some(file) = reply
            .files
            .iter()
            .find(|f| normalize_depot_path(&f.filename) == *key)
        else {
            outcomes.push(outcome(path, RestoreOutcomeName::NotInDepot, None));
            continue;
        };
        outcomes.push(restore_one(
            app_id,
            bottle_dir,
            &staged_install_root,
            path,
            file,
        ));
    }
    let bad = outcomes.iter().any(|o| {
        matches!(
            o.outcome,
            RestoreOutcomeName::DownloadFailed | RestoreOutcomeName::Refused
        )
    });
    RestoreResult {
        status: if bad {
            RestoreStatus::Partial
        } else {
            RestoreStatus::Ok
        },
        outcomes,
    }
}

/// One shim's backup, written from its staged original after every check (the file the depot named, its sha1, no shim
/// markers, and a free backup path inside the bottle).
fn restore_one(
    app_id: &str,
    bottle_dir: &Path,
    staged_install_root: &Path,
    path: &Path,
    file: &SelectedFile,
) -> RestoreOutcome {
    let refused = |detail: &str| outcome(path, RestoreOutcomeName::Refused, Some(detail));
    let Some(staged) = resolve_contained_path(staged_install_root, &file.filename) else {
        return refused("a depot path escapes the staging folder");
    };
    let Ok(sha) = sha1_file(&staged) else {
        return refused("the staged file could not be read");
    };
    if sha.to_lowercase() != file.sha1 {
        return refused("staged sha1 does not match the depot manifest");
    }
    let Ok(bytes) = fs::read(&staged) else {
        return refused("the staged file could not be read");
    };
    if is_gamelib_shim_bytes(&bytes) {
        return refused("depot file carries GameLib shim markers");
    }
    let backup = backup_path_for(path);
    if !is_contained_within(bottle_dir, path)
        || !is_contained_within(bottle_dir, &backup)
        || backup_path_state(&backup) != BackupPath::Absent
    {
        return outcome(path, RestoreOutcomeName::BackupRefused, None);
    }
    // Temp plus rename, the target folder resolved through links against the bottle's own real path, no `mkdir` (the shim's
    // folder exists). The backup path was free a moment ago; an existing backup of any kind is refused above.
    if !parent_is_within_bottle(bottle_dir, &backup) {
        return outcome(path, RestoreOutcomeName::BackupRefused, None);
    }
    if write_bytes_atomically(&backup, &bytes).is_err() {
        return refused("the backup could not be written");
    }
    log::info!("restoreBridgeSteamApiOriginals: appId {app_id} wrote a backup (sha1 {sha})");
    outcome(path, RestoreOutcomeName::Restored, None)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use gamelib_core::process::BoxFuture;

    use super::*;

    /// A depot that answers one scripted reply and notes the paths it was asked for.
    struct Depot {
        reply: Value,
        asked: Mutex<Vec<Vec<String>>>,
    }

    impl DepotSelectPort for Depot {
        fn select_files(&self, args: SelectFilesArgs, _: CancellationToken) -> BoxFuture<Value> {
            self.asked.lock().unwrap().push(args.select_paths);
            let reply = self.reply.clone();
            Box::pin(async move { reply })
        }
    }

    fn depot(reply: Value) -> Depot {
        Depot {
            reply,
            asked: Mutex::new(Vec::new()),
        }
    }

    #[test]
    fn a_depot_path_is_spelled_the_way_the_depot_matches_it() {
        assert_eq!(
            normalize_depot_path("\\bin\\Steam_API64.dll"),
            "bin/steam_api64.dll"
        );
        assert_eq!(normalize_depot_path("//a/B"), "a/b");
        assert_eq!(normalize_depot_path(""), "");
    }

    #[test]
    fn a_staged_path_must_stay_inside_the_staging_folder() {
        let root = Path::new("/s/common/Game");
        assert_eq!(
            resolve_contained_path(root, "bin\\x.dll"),
            Some(PathBuf::from("/s/common/Game/bin/x.dll"))
        );
        // A file whose own name begins with two dots is inside; `..` itself, a `..` segment and an absolute name are not.
        assert_eq!(
            resolve_contained_path(root, "..x/a"),
            Some(PathBuf::from("/s/common/Game/..x/a"))
        );
        for bad in ["..", "../a", "a/../../b", "/etc/passwd", "\\abs"] {
            assert_eq!(resolve_contained_path(root, bad), None, "{bad}");
        }
    }

    #[test]
    fn a_reply_that_cannot_be_read_claims_no_file() {
        let failed = |reply: &Value| {
            let parsed = parse_select_reply(reply);
            assert_eq!(parsed.status, "error", "{reply}");
            assert!(parsed.files.is_empty());
        };
        failed(&json!(null));
        failed(&json!("done"));
        failed(&json!({ "status": "other", "files": [] }));
        failed(&json!({ "status": "done" }));
        failed(&json!({ "status": "done", "files": [{ "filename": "a", "size": 1 }] }));
        failed(
            &json!({ "status": "done", "files": [{ "filename": "a", "size": "1", "sha1": "x" }] }),
        );
        failed(&json!({ "status": "done", "files": [], "error": 3 }));
        let ok = parse_select_reply(&json!({
            "status": "done",
            "files": [{ "filename": "a", "size": 1, "sha1": "x" }],
            "effect": { "writes": [] }
        }));
        assert_eq!((ok.status.as_str(), ok.files.len()), ("done", 1));
    }

    struct Rig {
        _dir: tempfile::TempDir,
        bottle: PathBuf,
        install: PathBuf,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let bottle = fs::canonicalize(dir.path())
            .unwrap()
            .join("GameLibSteamBridge-1");
        let install = bottle.join("drive_c/Game");
        fs::create_dir_all(&install).unwrap();
        Rig {
            _dir: dir,
            bottle,
            install,
        }
    }

    fn run(rig: &Rig, depot: &Depot) -> RestoreResult {
        let cancel = CancellationToken::new();
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(restore_bridge_steam_api_originals(&RestoreInput {
                app_id: "1",
                bottle_dir: &rig.bottle,
                install_root: &rig.install,
                installdir: "Game",
                default_steam_path: None,
                depot,
                cancel: &cancel,
            }))
    }

    #[test]
    fn nothing_that_is_not_a_shim_without_a_backup_is_asked_of_the_depot() {
        let rig = rig();
        fs::write(rig.install.join("steam_api.dll"), "MZ-game-own").unwrap();
        let backed = rig.install.join("steam_api64.dll");
        fs::write(&backed, "MZ GameLibSteamBridgeShim").unwrap();
        fs::write(backup_path_for(&backed), "MZ-original").unwrap();
        let d = depot(json!({ "status": "error", "files": [] }));
        let result = run(&rig, &d);
        assert_eq!(result.status, RestoreStatus::Ok);
        assert!(d.asked.lock().unwrap().is_empty());
        let kinds: Vec<_> = result.outcomes.iter().map(|o| o.outcome).collect();
        assert_eq!(
            kinds,
            [
                RestoreOutcomeName::OriginalInPlace,
                RestoreOutcomeName::AlreadyBackedUp
            ]
        );
    }

    #[test]
    fn a_depot_original_is_written_as_the_backup_only_and_the_staging_tree_goes() {
        let rig = rig();
        let shim = rig.install.join("steam_api64.dll");
        fs::write(&shim, "MZ GameLibSteamBridgeShim").unwrap();
        // The scripted download puts the file where the real one stages it, as a download would.
        let staged = rig.bottle.join(".gamelib-restore/1/steamapps/common/Game");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("steam_api64.dll"), "MZ-from-depot").unwrap();
        let sha = sha1_file(&staged.join("steam_api64.dll")).unwrap();
        let d = depot(json!({
            "status": "done",
            "files": [{ "filename": "steam_api64.dll", "size": 13, "sha1": sha }]
        }));
        let result = run(&rig, &d);
        assert_eq!(result.status, RestoreStatus::Ok);
        assert_eq!(result.outcomes[0].outcome, RestoreOutcomeName::Restored);
        assert_eq!(
            *d.asked.lock().unwrap(),
            [vec!["steam_api64.dll".to_string()]]
        );
        // The live shim is never touched; only its backup is new.
        assert_eq!(fs::read(&shim).unwrap(), b"MZ GameLibSteamBridgeShim");
        assert_eq!(fs::read(backup_path_for(&shim)).unwrap(), b"MZ-from-depot");
        assert!(!rig.bottle.join(".gamelib-restore/1").exists());
    }

    #[test]
    fn an_upper_case_sha1_in_the_reply_is_not_the_files_hash() {
        let rig = rig();
        let shim = rig.install.join("steam_api64.dll");
        fs::write(&shim, "MZ GameLibSteamBridgeShim").unwrap();
        let staged = rig.bottle.join(".gamelib-restore/1/steamapps/common/Game");
        fs::create_dir_all(&staged).unwrap();
        fs::write(staged.join("steam_api64.dll"), "MZ-from-depot").unwrap();
        let sha = sha1_file(&staged.join("steam_api64.dll"))
            .unwrap()
            .to_uppercase();
        let d = depot(json!({
            "status": "done",
            "files": [{ "filename": "steam_api64.dll", "size": 13, "sha1": sha }]
        }));
        let result = run(&rig, &d);
        assert_eq!(result.status, RestoreStatus::Partial);
        assert_eq!(result.outcomes[0].outcome, RestoreOutcomeName::Refused);
        assert!(!backup_path_for(&shim).exists());
    }

    #[test]
    fn an_install_outside_the_bottle_or_a_bad_app_id_is_an_error_with_no_outcome() {
        let rig = rig();
        let d = depot(json!({ "status": "done", "files": [] }));
        let cancel = CancellationToken::new();
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        for (app, install) in [
            ("1", rig.bottle.parent().unwrap()),
            ("x", rig.install.as_path()),
        ] {
            let result = rt.block_on(restore_bridge_steam_api_originals(&RestoreInput {
                app_id: app,
                bottle_dir: &rig.bottle,
                install_root: install,
                installdir: "Game",
                default_steam_path: None,
                depot: &d,
                cancel: &cancel,
            }));
            assert_eq!(result.status, RestoreStatus::Error);
            assert!(result.outcomes.is_empty());
        }
    }
}
