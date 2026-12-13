//! The restore half of the `bottle-stage` step (`drmRestore.ts`, Phase 97.1-08): puts the game's own `steam_api(64).dll`
//! back over every GameLib shim, and removes the TCP bridge's `gamelib_bridge.cfg` files and any Phase 52 forwarder
//! `steamclient64.dll`.
//!
//! Held to the `drm_restore` and `drm_stage` goldens recorded from the TypeScript (record before port, 95 D-03).
//!
//! **The DRM boundary.** The only game file this module ever writes is a `steam_api(64).dll` it puts back: the game's own
//! original, from its `.gamelib-orig` backup or (97.1-08 task 2) from Steam's own depot. It never patches a game exe and
//! never replaces a game DLL with anything of GameLib's.
//!
//! Every removal and rename sits in a directory that resolves, through every link, inside the game's own bottle
//! ([`parent_is_within_bottle`]): a directory link planted inside the install that points outside is never acted through
//! (T-97.1-27). The TypeScript checked the lexical path only; the extra check changes no recorded case.
//!
//! Secret hygiene (T-28-04): a cause names a path relative to the install root or the bottle, never an absolute one.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use tokio_util::sync::CancellationToken;

use super::ports::DepotSelectPort;
use super::registry::is_phase52_forwarder_bytes;
use super::restore_originals::{restore_bridge_steam_api_originals, RestoreInput};
use crate::originals::{
    backup_path_for, is_gamelib_shim_bytes, parent_is_within_bottle, probe_original_backup,
    OriginalProbe,
};
use crate::session::cfg::BRIDGE_CONFIG_FILENAME;
use crate::walk::{
    find_runtime_loaded_steam_api_dlls, find_unreal_layout, is_contained_within, lexical_resolve,
    resolve_walk_root, RuntimeSteamApiDll,
};

/// The most a `steamclient64.dll` is read to look for the Phase 52 marker.
const MAX_FORWARDER_BYTES: u64 = 4 * 1024 * 1024;

/// What a restore or a cleanup acts on: one game in its own bottle, and the one depot port a missing original is fetched
/// through.
pub struct WalkCtx<'a> {
    pub app_id: &'a str,
    /// The bottle's directory: every path the restore touches is inside it.
    pub bottle_dir: &'a Path,
    pub exe_path: &'a Path,
    pub install_root: &'a Path,
    /// The depot's install folder name (`steamapps/common/<installdir>`).
    pub installdir: &'a str,
    /// The `defaultSteamPath` setting the depot select reads for the `localconfig.vdf` beta key.
    pub default_steam_path: Option<&'a str>,
    /// The depot download of an original that has no backup.
    pub depot: &'a dyn DepotSelectPort,
    /// The caller's cancel: it ends the depot download.
    pub cancel: &'a CancellationToken,
}

/// What [`remove_tcp_bridge_artifacts`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cleaned {
    /// The files removed, relative to the install root (or the bottle, for one outside it).
    pub removed: Vec<String>,
    /// The `steamclient64.dll` files that were not GameLib's forwarder and so were left in place.
    pub foreign_steam_client_left: Vec<String>,
}

/// `bottleHostToWinPath`: the `C:\` path of a host path inside `<bottle>/drive_c`, or `None` for one outside it.
pub fn bottle_host_to_win_path(bottle_dir: &Path, abs_path: &Path) -> Option<String> {
    let drive_c = lexical_resolve(&lexical_resolve(bottle_dir).join("drive_c"));
    let target = lexical_resolve(abs_path);
    if !is_contained_within(&drive_c, &target) {
        return None;
    }
    let rel = target.strip_prefix(&drive_c).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(format!("C:\\{}", parts.join("\\")))
}

/// `readHeadCapped`: at most `max_bytes` from the start of the file, or `None` when it cannot be read.
pub fn read_head_capped(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let file = fs::File::open(path).ok()?;
    let mut head = Vec::new();
    file.take(max_bytes).read_to_end(&mut head).ok()?;
    Some(head)
}

/// `path.relative(from, to)` of two absolute paths, `/`-separated, with `..` segments for a target outside `from`.
fn relative(from: &Path, to: &Path) -> String {
    let from = lexical_resolve(from);
    let to = lexical_resolve(to);
    let from_parts: Vec<_> = from.components().collect();
    let to_parts: Vec<_> = to.components().collect();
    let common = from_parts
        .iter()
        .zip(&to_parts)
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<String> = vec!["..".to_string(); from_parts.len() - common];
    parts.extend(
        to_parts[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

/// `relOf`: the path as a cause names it, relative to the install root or, outside it, to the bottle.
fn rel_of(ctx: &WalkCtx<'_>, path: &Path) -> String {
    if is_contained_within(ctx.install_root, path) {
        relative(ctx.install_root, path)
    } else {
        relative(ctx.bottle_dir, path)
    }
}

/// `walkRuntimeDlls`: the `steam_api(64).dll` files of the game's install tree, plus the Unreal Steamworks folder when the
/// exe sits in an Unreal layout.
pub fn walk_runtime_dlls(ctx: &WalkCtx<'_>) -> Vec<RuntimeSteamApiDll> {
    let root = resolve_walk_root(ctx.bottle_dir, ctx.exe_path, Some(ctx.install_root));
    let unreal = ctx
        .exe_path
        .parent()
        .and_then(|dir| find_unreal_layout(ctx.bottle_dir, dir));
    let extra: Vec<PathBuf> = unreal
        .and_then(|layout| layout.steamworks_dir)
        .into_iter()
        .collect();
    find_runtime_loaded_steam_api_dlls(&root, &extra)
}

/// A regular file that is not a link, by `lstat`.
fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
}

/// `restoreDrmOriginals`: puts the game's own `steam_api(64).dll` back over every GameLib shim. Phase A changes nothing and
/// proves every shim has a restorable original; Phase B renames the backups into place, so a shim never survives beside its
/// original and no backup is left behind. `Ok` lists the files put back, relative to the install root; `Err` is the cause.
pub async fn restore_drm_originals(ctx: &WalkCtx<'_>) -> Result<Vec<String>, String> {
    let shims: Vec<RuntimeSteamApiDll> = walk_runtime_dlls(ctx)
        .into_iter()
        .filter(|d| d.is_gamelib_shim)
        .collect();

    for d in &shims {
        match fs::symlink_metadata(&d.path) {
            Ok(m) if m.is_file() && !m.file_type().is_symlink() => {}
            Ok(_) => {
                return Err(format!(
                    "live steam_api is not a regular file: {}",
                    rel_of(ctx, &d.path)
                ))
            }
            Err(_) => return Err("shim swap failed: a live steam_api could not be read".into()),
        }
    }

    let probe = |d: &RuntimeSteamApiDll| probe_original_backup(ctx.bottle_dir, &d.path);
    let mut states: Vec<OriginalProbe> = shims.iter().map(probe).collect();
    if states.contains(&OriginalProbe::NoBackup) {
        // A shim with no backup: fetch the game's own original from Steam's depot, written as `<shim>.gamelib-orig` and
        // nothing else. Its answer is not read: the probe below is what decides, so a refused or failed download is the
        // same `no restorable original` as a missing one (all or nothing).
        restore_bridge_steam_api_originals(&RestoreInput {
            app_id: ctx.app_id,
            bottle_dir: ctx.bottle_dir,
            install_root: ctx.install_root,
            installdir: ctx.installdir,
            default_steam_path: ctx.default_steam_path,
            depot: ctx.depot,
            cancel: ctx.cancel,
        })
        .await;
        states = shims.iter().map(probe).collect();
    }
    if let Some(bad) = states.iter().position(|s| *s != OriginalProbe::Restorable) {
        return Err(format!(
            "no restorable original for {}",
            rel_of(ctx, &shims[bad].path)
        ));
    }
    // Backups must be plain files too (the probe covers links; belt and braces).
    for d in &shims {
        if !is_plain_file(&backup_path_for(&d.path)) {
            return Err(format!(
                "no restorable original for {}",
                rel_of(ctx, &d.path)
            ));
        }
    }

    let mut restored: Vec<String> = Vec::new();
    for d in &shims {
        let live_is_shim = fs::read(&d.path).is_ok_and(|bytes| is_gamelib_shim_bytes(&bytes));
        if !live_is_shim {
            return Err(format!(
                "live steam_api changed during swap: {}",
                rel_of(ctx, &d.path)
            ));
        }
        if probe(d) != OriginalProbe::Restorable {
            return Err(format!(
                "no restorable original for {}",
                rel_of(ctx, &d.path)
            ));
        }
        if !parent_is_within_bottle(ctx.bottle_dir, &d.path) {
            return Err(format!(
                "shim swap failed for {}: a folder resolves outside the bottle",
                restored.len()
            ));
        }
        if fs::rename(backup_path_for(&d.path), &d.path).is_err() {
            return Err(format!("shim swap failed for {}", restored.len()));
        }
        restored.push(rel_of(ctx, &d.path));
        log::info!(
            "stageDrmBottle: appId {} restored original {}",
            ctx.app_id,
            rel_of(ctx, &d.path)
        );
    }
    Ok(restored)
}

/// The paths of `dirs` as resolved directories, each once, in the order given (a JavaScript `Set`).
fn unique_resolved(dirs: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        let resolved = lexical_resolve(&dir);
        if !out.contains(&resolved) {
            out.push(resolved);
        }
    }
    out
}

/// `removeTcpBridgeArtifacts`: removes the TCP bridge's `gamelib_bridge.cfg` files and any Phase 52 forwarder
/// `steamclient64.dll`. A `steamclient64.dll` without the forwarder marker is left in place and reported. `Err` is the cause
/// (a `gamelib_bridge.cfg` that is neither a file nor a link, or an unreadable folder).
pub fn remove_tcp_bridge_artifacts(
    ctx: &WalkCtx<'_>,
    runtime_dll_paths: &[PathBuf],
    extra_exe_dirs: &[PathBuf],
) -> Result<Cleaned, String> {
    let exe_dir = ctx.exe_path.parent().unwrap_or(ctx.exe_path);
    let dll_dirs = runtime_dll_paths
        .iter()
        .filter_map(|p| p.parent().map(Path::to_path_buf));
    let cfg_dirs = unique_resolved(
        [
            exe_dir.to_path_buf(),
            exe_dir.join("compat"),
            exe_dir.join("x64"),
        ]
        .into_iter()
        .chain(extra_exe_dirs.iter().cloned())
        .chain(dll_dirs),
    );
    let mut cleaned = Cleaned::default();

    for dir in &cfg_dirs {
        let cfg = dir.join(BRIDGE_CONFIG_FILENAME);
        if !is_contained_within(ctx.bottle_dir, &cfg) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&cfg) else {
            continue;
        };
        if !meta.is_file() && !meta.file_type().is_symlink() {
            return Err(format!(
                "{BRIDGE_CONFIG_FILENAME} is not a file: {}",
                rel_of(ctx, &cfg)
            ));
        }
        if !parent_is_within_bottle(ctx.bottle_dir, &cfg) {
            continue;
        }
        fs::remove_file(&cfg).map_err(|_| "artifact cleanup failed: a config file".to_string())?;
        cleaned.removed.push(rel_of(ctx, &cfg));
    }

    let forwarder_dirs = unique_resolved(
        std::iter::once(exe_dir.to_path_buf())
            .chain(extra_exe_dirs.iter().cloned())
            .chain(
                runtime_dll_paths
                    .iter()
                    .filter(|p| {
                        p.file_name().is_some_and(|n| {
                            n.to_string_lossy().to_lowercase() == "steam_api64.dll"
                        })
                    })
                    .filter_map(|p| p.parent().map(Path::to_path_buf)),
            ),
    );
    for dir in &forwarder_dirs {
        let dll = dir.join("steamclient64.dll");
        if !is_contained_within(ctx.bottle_dir, &dll) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&dll) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let head = if meta.len() <= MAX_FORWARDER_BYTES {
            read_head_capped(&dll, MAX_FORWARDER_BYTES)
        } else {
            None
        };
        if head.is_some_and(|bytes| is_phase52_forwarder_bytes(&bytes)) {
            if !parent_is_within_bottle(ctx.bottle_dir, &dll) {
                continue;
            }
            fs::remove_file(&dll)
                .map_err(|_| "artifact cleanup failed: a forwarder".to_string())?;
            cleaned.removed.push(rel_of(ctx, &dll));
        } else {
            cleaned.foreign_steam_client_left.push(rel_of(ctx, &dll));
            log::warn!(
                "stageDrmBottle: appId {} left a foreign steamclient64.dll in place",
                ctx.app_id
            );
        }
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use gamelib_core::process::BoxFuture;
    use gamelib_steaminstall::bridge_ops::SelectFilesArgs;
    use serde_json::{json, Value};

    use super::*;

    /// A depot that must never be asked.
    struct NoDepot;

    impl DepotSelectPort for NoDepot {
        fn select_files(&self, _: SelectFilesArgs, _: CancellationToken) -> BoxFuture<Value> {
            panic!("the depot was asked");
        }
    }

    struct Rig {
        _dir: tempfile::TempDir,
        bottle: PathBuf,
        install: PathBuf,
        exe: PathBuf,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let bottle = fs::canonicalize(dir.path())
            .unwrap()
            .join("GameLibSteamBridge-1");
        let install = bottle.join("drive_c/Game");
        fs::create_dir_all(&install).unwrap();
        let exe = install.join("Game.exe");
        fs::write(&exe, "MZ").unwrap();
        Rig {
            _dir: dir,
            bottle,
            install,
            exe,
        }
    }

    fn ctx<'a>(rig: &'a Rig, cancel: &'a CancellationToken) -> WalkCtx<'a> {
        WalkCtx {
            app_id: "1",
            bottle_dir: &rig.bottle,
            exe_path: &rig.exe,
            install_root: &rig.install,
            installdir: "Game",
            default_steam_path: None,
            depot: &NoDepot,
            cancel,
        }
    }

    #[test]
    fn the_windows_path_of_a_host_path_is_its_drive_c_path() {
        let bottle = Path::new("/b/GameLibSteamBridge-1");
        let at = |p: &str| bottle_host_to_win_path(bottle, Path::new(p));
        assert_eq!(
            at("/b/GameLibSteamBridge-1/drive_c/Program Files (x86)/Steam/steam.exe").as_deref(),
            Some("C:\\Program Files (x86)\\Steam\\steam.exe")
        );
        assert_eq!(at("/b/GameLibSteamBridge-1/drive_c"), None);
        assert_eq!(at("/b/GameLibSteamBridge-1/drive_cx/a"), None);
        assert_eq!(at("/b/GameLibSteamBridge-1/elsewhere/a"), None);
        assert_eq!(at("/b/GameLibSteamBridge-1/drive_c/../a"), None);
    }

    #[test]
    fn a_steamclient64_over_four_mib_is_never_read_and_is_left_as_foreign() {
        let rig = rig();
        let dll = rig.install.join("steamclient64.dll");
        let mut bytes = b"MZ".to_vec();
        bytes.extend(
            "GameLib steamclient forwarder"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        bytes.resize(5 * 1024 * 1024, 0);
        fs::write(&dll, bytes).unwrap();
        let cancel = CancellationToken::new();
        let cleaned = remove_tcp_bridge_artifacts(&ctx(&rig, &cancel), &[], &[]).expect("ok");
        assert!(dll.exists());
        assert!(cleaned.removed.is_empty());
        assert_eq!(cleaned.foreign_steam_client_left, ["steamclient64.dll"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_cfg_in_a_folder_link_that_leaves_the_bottle_is_never_removed() {
        let rig = rig();
        let outside = rig.bottle.parent().unwrap().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join(BRIDGE_CONFIG_FILENAME), "keep").unwrap();
        fs::write(outside.join("steamclient64.dll"), {
            let mut b = b"MZ".to_vec();
            b.extend(
                "GameLib steamclient forwarder"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            );
            b
        })
        .unwrap();
        let link = rig.install.join("linked");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let cancel = CancellationToken::new();
        let cleaned =
            remove_tcp_bridge_artifacts(&ctx(&rig, &cancel), &[], std::slice::from_ref(&link))
                .expect("ok");
        assert!(cleaned.removed.is_empty(), "{cleaned:?}");
        assert!(outside.join(BRIDGE_CONFIG_FILENAME).exists());
        assert!(outside.join("steamclient64.dll").exists());
    }

    #[test]
    fn a_restore_asks_the_depot_nothing_when_every_shim_has_its_backup_or_none_is_found() {
        let rig = rig();
        let cancel = CancellationToken::new();
        let shim = rig.install.join("steam_api64.dll");
        fs::write(&shim, "MZ GameLibSteamBridgeShim").unwrap();
        fs::write(backup_path_for(&shim), "MZ-original").unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let restored = rt
            .block_on(restore_drm_originals(&ctx(&rig, &cancel)))
            .expect("restored");
        assert_eq!(restored, ["steam_api64.dll"]);
        assert_eq!(fs::read(&shim).unwrap(), b"MZ-original");
        assert!(!backup_path_for(&shim).exists());
        // Nothing left to restore: still no depot call.
        assert_eq!(
            rt.block_on(restore_drm_originals(&ctx(&rig, &cancel)))
                .expect("restored"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_cause_names_a_path_relative_to_the_install_never_an_absolute_one() {
        let rig = rig();
        let cancel = CancellationToken::new();
        let shim = rig.install.join("x64/steam_api64.dll");
        fs::create_dir_all(shim.parent().unwrap()).unwrap();
        fs::write(&shim, "MZ GameLibSteamBridgeShim").unwrap();
        // No backup, and the depot refuses to be asked: the stage reports, it never reaches for a file of its own.
        struct Refusing;
        impl DepotSelectPort for Refusing {
            fn select_files(&self, _: SelectFilesArgs, _: CancellationToken) -> BoxFuture<Value> {
                Box::pin(async { json!({ "status": "error", "files": [] }) })
            }
        }
        let walk = WalkCtx {
            depot: &Refusing,
            ..ctx(&rig, &cancel)
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let cause = rt
            .block_on(restore_drm_originals(&walk))
            .expect_err("refused");
        assert_eq!(cause, "no restorable original for x64/steam_api64.dll");
        assert!(!cause.contains(rig.bottle.to_string_lossy().as_ref()));
        // The staging tree the depot step makes is gone, and the shim is untouched.
        assert!(!rig.bottle.join(".gamelib-restore").join("1").exists());
        assert_eq!(fs::read(&shim).unwrap(), b"MZ GameLibSteamBridgeShim");
    }
}
