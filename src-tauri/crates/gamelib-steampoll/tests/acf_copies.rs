//! Port of enumerate/findOtherManifests/scanDownloading/removeCopies cases. Mapping in
//! 80-05-SUMMARY.md.

use std::fs;
use std::path::Path;

use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
use gamelib_steampoll::acf_copies::{
    enumerate_copies, find_other_manifests_with_installdir, remove_copy, scan_downloading_app_ids,
    RemoveCopyResult, UNKNOWN_CONFLICT,
};
use gamelib_steampoll::acf_state::{AcfSource, PollRoots};
use tempfile::TempDir;

fn manifest(app_id: &str, installdir: &str, flags: &str) -> AppManifestParams {
    AppManifestParams {
        app_id: app_id.to_string(),
        installdir: installdir.to_string(),
        name: "Game".to_string(),
        size_on_disk: "9000".to_string(),
        buildid: Some("1".to_string()),
        last_owner: None,
        state_flags: Some(flags.to_string()),
        bytes: None,
        beta_key: None,
        installed_depots: Vec::new(),
    }
}

fn put(dir: &Path, p: &AppManifestParams) {
    fs::create_dir_all(dir).unwrap();
    write_app_manifest(dir, p, 1_700_000_000).unwrap();
}

fn roots(steam: &Path, bottle: Option<&Path>, bridge: Option<&Path>) -> PollRoots {
    PollRoots {
        steam_root: steam.to_string_lossy().into_owned(),
        bottle_steamapps_root: bottle.map(|p| p.to_string_lossy().into_owned()),
        bridge_steamapps_root: bridge.map(|p| p.to_string_lossy().into_owned()),
    }
}

/// A native steam root (own steamapps is the library) plus its steamapps dir.
fn native(tmp: &TempDir) -> (PollRoots, std::path::PathBuf) {
    let steam = tmp.path().join("steam");
    let sa = steam.join("steamapps");
    fs::create_dir_all(&sa).unwrap();
    let vdf = format!(
        "\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{}\"\n}}\n}}\n",
        steam.display()
    );
    fs::write(sa.join("libraryfolders.vdf"), vdf).unwrap();
    (roots(&steam, None, None), sa)
}

fn game_dir(sa: &Path, installdir: &str) -> std::path::PathBuf {
    let d = sa.join("common").join(installdir);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("game.bin"), b"x").unwrap();
    d
}

// enumerateSteamInstallCopies

#[test]
fn enumerate_returns_only_native_when_bottle_bridge_absent() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    let copies = enumerate_copies(&r, "63000");
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].source, AcfSource::Native);
    assert_eq!(copies[0].size_on_disk, "9000");
    assert!(copies[0].install_path.ends_with("Hoard"));
}

#[test]
fn enumerate_excludes_a_downloading_root() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "1026"));
    assert!(enumerate_copies(&r, "63000").is_empty());
}

#[test]
fn enumerate_probes_native_bottle_bridge_in_order_and_skips_failed_probe() {
    let tmp = TempDir::new().unwrap();
    let (_, sa) = native(&tmp);
    let bottle = tmp.path().join("bottle/steamapps");
    let bridge = tmp.path().join("bridge/steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    put(&bottle, &manifest("63000", "Hoard", "4"));
    put(&bridge, &manifest("63000", "Hoard", "4"));
    let steam = tmp.path().join("steam");
    let r = roots(&steam, Some(&bottle), Some(&bridge));
    let order: Vec<AcfSource> = enumerate_copies(&r, "63000")
        .iter()
        .map(|c| c.source)
        .collect();
    assert_eq!(
        order,
        vec![AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge]
    );
    // An unprovisioned bridge root reads Unknown: skipped, the rest still listed.
    let r2 = roots(&steam, Some(&bottle), None);
    let order2: Vec<AcfSource> = enumerate_copies(&r2, "63000")
        .iter()
        .map(|c| c.source)
        .collect();
    assert_eq!(order2, vec![AcfSource::Native, AcfSource::Bottle]);
}

// findOtherManifestsWithInstalldir

#[test]
fn other_manifests_empty_when_dir_missing() {
    let tmp = TempDir::new().unwrap();
    let missing = tmp.path().join("nope");
    assert!(
        find_other_manifests_with_installdir(&missing.to_string_lossy(), "Hoard", "63000")
            .is_empty()
    );
}

#[test]
fn other_manifests_finds_same_installdir() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    put(&sa, &manifest("228980", "Hoard", "4"));
    assert_eq!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000"),
        vec!["228980".to_string()]
    );
}

/// 80-REVIEW A/WR-02: on the case-insensitive default volumes of macOS and Windows, `hoard` and
/// `Hoard` are one directory, so they conflict. Linux filesystems keep them apart.
#[test]
fn other_manifests_case_differing_installdir_follows_platform_case_rule() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    put(&sa, &manifest("228980", "hoard", "4"));
    let found = find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000");
    if cfg!(any(target_os = "macos", windows)) {
        assert_eq!(found, vec!["228980".to_string()]);
    } else {
        assert!(found.is_empty());
    }
}

#[test]
fn other_manifests_sibling_installdir_is_not_a_conflict() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    put(
        &sa,
        &manifest("228980", "Steamworks Common Redistributables", "4"),
    );
    assert!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000").is_empty()
    );
}

#[test]
fn other_manifests_never_reports_self() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    assert!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000").is_empty()
    );
}

#[test]
fn other_manifests_corrupt_sibling_is_unknown_conflict() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    fs::write(sa.join("appmanifest_999.acf"), b"\0\0 not vdf {{{").unwrap();
    assert_eq!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000"),
        vec![UNKNOWN_CONFLICT.to_string()]
    );
}

#[test]
fn other_manifests_own_corrupt_manifest_is_not_a_conflict() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("steamapps");
    fs::create_dir_all(&sa).unwrap();
    fs::write(sa.join("appmanifest_63000.acf"), b"\0\0 not vdf {{{").unwrap();
    assert!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000").is_empty()
    );
}

#[test]
fn other_manifests_ignores_non_manifest_files() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    fs::write(sa.join("libraryfolders.vdf"), b"junk").unwrap();
    fs::write(sa.join("notes.txt"), b"junk").unwrap();
    assert!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000").is_empty()
    );
}

/// A manifest as raw text, for the shapes `write_app_manifest` refuses. `appid_line` is the whole
/// line (or empty), so a missing key and an empty value are both writable.
fn put_raw_manifest(sa: &Path, file_name: &str, appid_line: &str, installdir: &str) {
    fs::create_dir_all(sa).unwrap();
    fs::write(
        sa.join(file_name),
        format!(
            "\"AppState\"\n{{\n{appid_line}\t\"installdir\"\t\t\"{installdir}\"\n\t\"StateFlags\"\t\t\"4\"\n}}\n"
        ),
    )
    .unwrap();
}

/// Todo 2026-12-03-steam-conflict-scan-skips-a-sibling-manifest-with-no-appid: a sibling that names
/// the folder but not an app may be anything, so it is the unknown conflict (once, however many),
/// and an uninstall keeps the folder.
#[test]
fn sibling_without_an_appid_in_the_same_folder_is_an_unknown_conflict() {
    for appid_line in ["", "\t\"appid\"\t\t\"\"\n"] {
        let tmp = TempDir::new().unwrap();
        let (r, sa) = native(&tmp);
        put(&sa, &manifest("63000", "Hoard", "4"));
        put_raw_manifest(&sa, "appmanifest_11.acf", appid_line, "Hoard");
        put_raw_manifest(&sa, "appmanifest_12.acf", appid_line, "Hoard");
        let d = game_dir(&sa, "Hoard");
        assert_eq!(
            find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000"),
            vec![UNKNOWN_CONFLICT.to_string()],
            "appid line {appid_line:?}"
        );
        assert_eq!(
            remove_copy(&r, "63000", AcfSource::Native),
            RemoveCopyResult::Removed {
                source: AcfSource::Native,
                manifest_only: true,
                bridge_bottle: None
            },
            "appid line {appid_line:?}"
        );
        assert!(d.join("game.bin").exists(), "appid line {appid_line:?}");
        assert!(!sa.join("appmanifest_63000.acf").exists());
        assert!(sa.join("appmanifest_11.acf").exists());
        assert!(sa.join("appmanifest_12.acf").exists());
    }
}

/// The control: a sibling without an appid that names another folder says nothing about this one.
#[test]
fn sibling_without_an_appid_in_another_folder_is_not_a_conflict() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    put_raw_manifest(&sa, "appmanifest_11.acf", "", "Hoard2");
    let d = game_dir(&sa, "Hoard");
    assert!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000").is_empty()
    );
    assert_eq!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only: false,
            bridge_bottle: None
        }
    );
    assert!(!d.exists());
}

/// A second file that carries the app's own id describes the app being removed, so its folder is
/// the right one to delete: skipped on purpose, and pinned here.
#[test]
fn second_manifest_with_the_apps_own_id_is_not_a_conflict() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    put_raw_manifest(
        &sa,
        "appmanifest_63000 - Copy.acf",
        "\t\"appid\"\t\t\"63000\"\n",
        "Hoard",
    );
    let d = game_dir(&sa, "Hoard");
    assert!(
        find_other_manifests_with_installdir(&sa.to_string_lossy(), "Hoard", "63000").is_empty()
    );
    assert_eq!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only: false,
            bridge_bottle: None
        }
    );
    assert!(!d.exists());
}

// scanDownloadingAppIds

#[test]
fn scan_downloading_returns_bit_4_unset_ids() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("111", "A", "1026"));
    put(&sa, &manifest("222", "B", "4"));
    assert_eq!(scan_downloading_app_ids(&r), vec!["111".to_string()]);
}

#[test]
fn scan_downloading_empty_when_library_list_unreadable() {
    let tmp = TempDir::new().unwrap();
    let r = roots(&tmp.path().join("no-steam"), None, None);
    assert!(scan_downloading_app_ids(&r).is_empty());
}

// remove_copy functional cases (the guard refusals live in acf_copies_security.rs)

#[test]
fn remove_non_numeric_app_id_is_refused() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    let d = game_dir(&sa, "Hoard");
    let res = remove_copy(&r, "../1", AcfSource::Native);
    assert!(matches!(res, RemoveCopyResult::Refused { .. }));
    assert!(d.join("game.bin").exists());
}

#[test]
fn remove_unknown_state_is_refused() {
    let tmp = TempDir::new().unwrap();
    let r = roots(&tmp.path().join("steam"), None, None);
    // bridge root unprovisioned => Unknown
    let res = remove_copy(&r, "63000", AcfSource::Bridge);
    assert_eq!(
        res,
        RemoveCopyResult::Refused {
            source: AcfSource::Bridge,
            reason: "install state unknown".into(),
            delete_failed: false
        }
    );
}

#[test]
fn remove_absent_is_absent() {
    let tmp = TempDir::new().unwrap();
    let (r, _) = native(&tmp);
    assert_eq!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Absent {
            source: AcfSource::Native
        }
    );
}

#[test]
fn remove_downloading_is_refused_and_untouched() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "1026"));
    let d = game_dir(&sa, "Hoard");
    let res = remove_copy(&r, "63000", AcfSource::Native);
    assert_eq!(
        res,
        RemoveCopyResult::Refused {
            source: AcfSource::Native,
            reason: "install in progress".into(),
            delete_failed: false
        }
    );
    assert!(d.join("game.bin").exists());
}

#[test]
fn remove_happy_path_removes_dir_and_manifest() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    let d = game_dir(&sa, "Hoard");
    let res = remove_copy(&r, "63000", AcfSource::Native);
    assert_eq!(
        res,
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only: false,
            bridge_bottle: None
        }
    );
    assert!(!d.exists());
    assert!(!sa.join("appmanifest_63000.acf").exists());
}

#[test]
fn remove_manifest_only_when_install_dir_absent() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    let res = remove_copy(&r, "63000", AcfSource::Native);
    assert!(matches!(
        res,
        RemoveCopyResult::Removed {
            manifest_only: false,
            ..
        }
    ));
    assert!(!sa.join("appmanifest_63000.acf").exists());
}

#[test]
fn remove_shared_installdir_is_manifest_only_and_dir_untouched() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    put(&sa, &manifest("228980", "Hoard", "4"));
    let d = game_dir(&sa, "Hoard");
    let res = remove_copy(&r, "63000", AcfSource::Native);
    assert_eq!(
        res,
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only: true,
            bridge_bottle: None
        }
    );
    assert!(d.join("game.bin").exists());
    assert!(!sa.join("appmanifest_63000.acf").exists());
    assert!(sa.join("appmanifest_228980.acf").exists());
}

// remove_copy when a delete errors (quick 261203-7g0)

/// Makes deleting a file fail until the guard drops. The guard is declared after the `TempDir` in
/// each test, so it drops first and the cleanup can delete everything.
#[cfg(windows)]
struct DeleteBlock {
    _held: fs::File,
}

/// A read-only attribute would not do on Windows: std deletes a read-only file there. A handle that
/// shares read and write but not delete is what makes `remove_file` fail (os error 32), as in
/// `gamelib-store/src/atomic.rs`.
#[cfg(windows)]
fn block_delete(file: &Path) -> Option<DeleteBlock> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(file)
        .unwrap();
    Some(DeleteBlock { _held: held })
}

#[cfg(not(windows))]
struct DeleteBlock {
    dir: std::path::PathBuf,
    original: fs::Permissions,
}

#[cfg(not(windows))]
impl Drop for DeleteBlock {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.dir, self.original.clone());
    }
}

/// Makes the file's parent directory read-only, so unlinking the file fails. Root ignores the mode,
/// so a probe write that works means the block proves nothing: `None`, and the test skips.
#[cfg(not(windows))]
fn block_delete(file: &Path) -> Option<DeleteBlock> {
    let dir: std::path::PathBuf = file.parent().unwrap().to_path_buf();
    let original = fs::metadata(&dir).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&dir, readonly).unwrap();
    let block = DeleteBlock { dir, original };
    let probe = block.dir.join(".gamelib-delete-block-probe");
    if fs::write(&probe, b"x").is_ok() {
        let _ = fs::remove_file(&probe);
        return None;
    }
    Some(block)
}

fn skip_block() {
    eprintln!("skipped: a read-only directory does not stop deletes for this user (root)");
}

#[test]
fn remove_with_an_undeletable_manifest_is_refused_and_a_retry_finishes() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    let d = game_dir(&sa, "Hoard");
    let manifest_path = sa.join("appmanifest_63000.acf");
    let Some(block) = block_delete(&manifest_path) else {
        return skip_block();
    };

    let res = remove_copy(&r, "63000", AcfSource::Native);
    assert_eq!(
        res,
        RemoveCopyResult::Refused {
            source: AcfSource::Native,
            reason: "manifest remove failed".into(),
            delete_failed: true
        }
    );
    assert_eq!(
        serde_json::to_value(&res).unwrap(),
        serde_json::json!({
            "status": "refused",
            "source": "native",
            "reason": "manifest remove failed",
            "deleteFailed": true
        })
    );
    assert!(manifest_path.exists(), "the manifest is what a retry needs");
    assert!(!d.exists(), "the game folder went first");
    assert_eq!(enumerate_copies(&r, "63000").len(), 1);

    drop(block);
    assert_eq!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only: false,
            bridge_bottle: None
        }
    );
    assert!(!manifest_path.exists());
}

#[test]
fn remove_shared_installdir_with_an_undeletable_manifest_is_refused_and_a_retry_finishes() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    put(&sa, &manifest("228980", "Hoard", "4"));
    let d = game_dir(&sa, "Hoard");
    let manifest_path = sa.join("appmanifest_63000.acf");
    let Some(block) = block_delete(&manifest_path) else {
        return skip_block();
    };

    assert_eq!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Refused {
            source: AcfSource::Native,
            reason: "manifest remove failed".into(),
            delete_failed: true
        }
    );
    assert!(manifest_path.exists());
    assert!(sa.join("appmanifest_228980.acf").exists());
    assert!(d.join("game.bin").exists());

    drop(block);
    assert_eq!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only: true,
            bridge_bottle: None
        }
    );
    assert!(!manifest_path.exists());
    assert!(sa.join("appmanifest_228980.acf").exists());
    assert!(d.join("game.bin").exists());
}

#[test]
fn remove_with_an_undeletable_game_file_is_refused_and_keeps_the_manifest() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    let d = game_dir(&sa, "Hoard");
    fs::write(d.join("other.bin"), b"y").unwrap();
    let manifest_path = sa.join("appmanifest_63000.acf");
    let Some(block) = block_delete(&d.join("game.bin")) else {
        return skip_block();
    };

    assert_eq!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Refused {
            source: AcfSource::Native,
            reason: "remove failed".into(),
            delete_failed: true
        }
    );
    assert!(manifest_path.exists());

    drop(block);
    assert!(matches!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Removed {
            manifest_only: false,
            ..
        }
    ));
    assert!(!d.exists());
    assert!(!manifest_path.exists());
}

/// Todo 2026-12-22-first-uninstall-of-a-steam-game-fails-with-directorynotempty: the folder could
/// not be removed at once and could a moment later. The second try inside the same call removes it.
#[test]
fn remove_with_a_delete_block_that_lifts_within_the_wait_ends_as_removed() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    let d = game_dir(&sa, "Hoard");
    let Some(block) = block_delete(&d.join("game.bin")) else {
        return skip_block();
    };
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(block);
    });

    let res = remove_copy(&r, "63000", AcfSource::Native);
    release.join().unwrap();
    assert_eq!(
        res,
        RemoveCopyResult::Removed {
            source: AcfSource::Native,
            manifest_only: false,
            bridge_bottle: None
        }
    );
    assert!(!d.exists());
    assert!(!sa.join("appmanifest_63000.acf").exists());
}

/// Both folders stay when GameLib deletes a game itself: the first may hold saves.
#[test]
fn remove_leaves_compatdata_and_shadercache_alone() {
    let tmp = TempDir::new().unwrap();
    let (r, sa) = native(&tmp);
    put(&sa, &manifest("63000", "Hoard", "4"));
    let d = game_dir(&sa, "Hoard");
    let kept: Vec<_> = ["compatdata", "shadercache"]
        .iter()
        .map(|kind| {
            let dir = sa.join(kind).join("63000");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("keep.bin"), b"k").unwrap();
            dir.join("keep.bin")
        })
        .collect();

    assert!(matches!(
        remove_copy(&r, "63000", AcfSource::Native),
        RemoveCopyResult::Removed {
            manifest_only: false,
            ..
        }
    ));
    assert!(!d.exists());
    for file in kept {
        assert!(file.exists(), "{}", file.display());
    }
}

#[test]
fn remove_in_non_default_library_uses_that_library() {
    let tmp = TempDir::new().unwrap();
    let (_, _) = native(&tmp);
    let lib2 = tmp.path().join("lib2");
    let sa2 = lib2.join("steamapps");
    fs::create_dir_all(&sa2).unwrap();
    let steam = tmp.path().join("steam");
    let vdf = format!(
        "\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{}\"\n}}\n}}\n",
        lib2.display()
    );
    fs::write(steam.join("steamapps/libraryfolders.vdf"), vdf).unwrap();
    put(&sa2, &manifest("63000", "Hoard", "4"));
    let d = game_dir(&sa2, "Hoard");
    let res = remove_copy(&roots(&steam, None, None), "63000", AcfSource::Native);
    assert!(matches!(res, RemoveCopyResult::Removed { .. }));
    assert!(!d.exists());
    assert!(!sa2.join("appmanifest_63000.acf").exists());
}

#[test]
fn bridge_full_removal_reports_bottle_and_removes_no_bottle() {
    let tmp = TempDir::new().unwrap();
    let bottles = tmp.path().join("Bottles/GameLibSteamBridge-63000");
    let sa = bottles.join("steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    game_dir(&sa, "Hoard");
    let r = roots(&tmp.path().join("steam"), None, Some(&sa));
    let res = remove_copy(&r, "63000", AcfSource::Bridge);
    assert_eq!(
        res,
        RemoveCopyResult::Removed {
            source: AcfSource::Bridge,
            manifest_only: false,
            bridge_bottle: Some("GameLibSteamBridge-63000".into())
        }
    );
    assert!(bottles.exists(), "bottle dir itself is never removed here");
}

#[test]
fn bridge_manifest_only_reports_no_bottle_and_native_bottle_sources_never_do() {
    let tmp = TempDir::new().unwrap();
    let sa = tmp.path().join("b/steamapps");
    put(&sa, &manifest("63000", "Hoard", "4"));
    put(&sa, &manifest("228980", "Hoard", "4"));
    game_dir(&sa, "Hoard");
    let r = roots(&tmp.path().join("steam"), Some(&sa), Some(&sa));
    for source in [AcfSource::Bridge, AcfSource::Bottle] {
        let res = remove_copy(&r, "63000", source);
        assert!(matches!(
            res,
            RemoveCopyResult::Removed {
                manifest_only: true,
                bridge_bottle: None,
                ..
            }
        ));
        put(&sa, &manifest("63000", "Hoard", "4"));
    }
    let single = tmp.path().join("c/steamapps");
    put(&single, &manifest("63000", "Hoard", "4"));
    let r2 = roots(&tmp.path().join("steam"), Some(&single), None);
    assert!(matches!(
        remove_copy(&r2, "63000", AcfSource::Bottle),
        RemoveCopyResult::Removed {
            bridge_bottle: None,
            ..
        }
    ));
}
