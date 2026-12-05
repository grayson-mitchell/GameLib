//! Path-guard refusals for `remove_copy` (T-80-11 .. T-80-13). Each test asserts a sentinel file
//! OUTSIDE steamapps survives.

use std::fs;
use std::path::{Path, PathBuf};

use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
use gamelib_steampoll::acf_copies::{guard_install_root, remove_copy, RemoveCopyResult};
use gamelib_steampoll::acf_state::{AcfSource, PollRoots};
use tempfile::TempDir;

fn put(sa: &Path, app_id: &str, installdir: &str) {
    fs::create_dir_all(sa).unwrap();
    let p = AppManifestParams {
        app_id: app_id.to_string(),
        installdir: installdir.to_string(),
        name: "G".into(),
        size_on_disk: "1".into(),
        buildid: None,
        last_owner: None,
        state_flags: Some("4".into()),
        bytes: None,
        beta_key: None,
        installed_depots: Vec::new(),
    };
    write_app_manifest(sa, &p, 1).unwrap();
}

/// Bottle-style root; returns (roots, steamapps, victim dir outside, sentinel file).
fn setup(tmp: &TempDir) -> (PollRoots, PathBuf, PathBuf, PathBuf) {
    let sa = tmp.path().join("bottle/steamapps");
    fs::create_dir_all(sa.join("common")).unwrap();
    let victim = tmp.path().join("victim");
    fs::create_dir_all(&victim).unwrap();
    let sentinel = victim.join("precious.txt");
    fs::write(&sentinel, b"keep").unwrap();
    let roots = PollRoots {
        steam_root: tmp.path().join("steam").to_string_lossy().into_owned(),
        bottle_steamapps_root: Some(sa.to_string_lossy().into_owned()),
        bridge_steamapps_root: None,
    };
    (roots, sa, victim, sentinel)
}

fn assert_refused(res: &RemoveCopyResult) {
    assert!(
        matches!(res, RemoveCopyResult::Refused { .. }),
        "expected refusal, got {res:?}"
    );
}

#[test]
fn refuses_non_numeric_app_id() {
    let tmp = TempDir::new().unwrap();
    let (r, _sa, _v, sentinel) = setup(&tmp);
    assert_refused(&remove_copy(&r, "1/../../victim", AcfSource::Bottle));
    assert!(sentinel.exists());
}

#[test]
fn refuses_traversal_installdir() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, victim, sentinel) = setup(&tmp);
    put(&sa, "10", "../../../victim");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(victim.exists() && sentinel.exists());
}

#[test]
fn refuses_empty_installdir() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, sentinel) = setup(&tmp);
    put(&sa, "10", "");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(sa.join("common").exists() && sentinel.exists());
}

#[test]
fn refuses_absolute_installdir() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, victim, sentinel) = setup(&tmp);
    put(&sa, "10", &victim.to_string_lossy());
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(victim.exists() && sentinel.exists());
}

#[test]
fn refuses_dot_segment_installdir() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, sentinel) = setup(&tmp);
    put(&sa, "10", ".");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(sa.join("common").exists() && sentinel.exists());
}

/// A victim that itself sits in another library's `steamapps/common`, so a library root derived
/// from the install path would make the guard tautological (80-REVIEW A/CR-01).
fn other_library_victim(tmp: &TempDir) -> (PathBuf, PathBuf) {
    let victim = tmp.path().join("other/steamapps/common/Victim");
    fs::create_dir_all(&victim).unwrap();
    let sentinel = victim.join("precious.txt");
    fs::write(&sentinel, b"keep").unwrap();
    (victim, sentinel)
}

#[test]
fn refuses_traversal_installdir_into_another_library() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    let (victim, sentinel) = other_library_victim(&tmp);
    put(&sa, "10", "../../../other/steamapps/common/Victim");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(victim.exists() && sentinel.exists());
}

#[test]
fn refuses_absolute_installdir_into_another_library() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    let (victim, sentinel) = other_library_victim(&tmp);
    put(&sa, "10", &victim.to_string_lossy());
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(victim.exists() && sentinel.exists());
}

/// 80-REVIEW A/WR-01: `Studio/GameA` must never delete `common/Studio`, which holds GameB too.
#[test]
fn refuses_nested_installdir_and_keeps_shared_parent() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    let game_a = sa.join("common/Studio/GameA");
    let game_b = sa.join("common/Studio/GameB");
    fs::create_dir_all(&game_a).unwrap();
    fs::create_dir_all(&game_b).unwrap();
    fs::write(game_b.join("game.bin"), b"x").unwrap();
    put(&sa, "10", "Studio/GameA");
    put(&sa, "11", "Studio/GameB");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(game_a.exists() && game_b.join("game.bin").exists());
}

/// 80-REVIEW iteration 2, A/WR-01: removing `Studio` must see a co-installed manifest whose raw
/// installdir lives in `common/Studio` under another spelling, and keep that app's files.
fn assert_other_spelling_keeps_shared_dir(other: &str) {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    let game_b = sa.join("common/Studio/GameB");
    fs::create_dir_all(&game_b).unwrap();
    fs::write(game_b.join("game.bin"), b"x").unwrap();
    put(&sa, "10", "Studio");
    put(&sa, "11", other);
    let res = remove_copy(&r, "10", AcfSource::Bottle);
    assert!(
        matches!(
            res,
            RemoveCopyResult::Removed {
                manifest_only: true,
                ..
            }
        ),
        "other installdir {other:?}: expected manifest-only removal, got {res:?}"
    );
    assert!(
        game_b.join("game.bin").exists(),
        "other installdir {other:?}: shared files deleted"
    );
}

/// The mirror of [`assert_other_spelling_keeps_shared_dir`]: `other` names a folder that is not
/// `common/Studio` on this platform, so removing `Studio` deletes the whole folder.
#[cfg(unix)]
fn assert_other_spelling_is_a_different_folder(other: &str) {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    let studio = sa.join("common/Studio");
    fs::create_dir_all(&studio).unwrap();
    put(&sa, "10", "Studio");
    put(&sa, "11", other);
    let res = remove_copy(&r, "10", AcfSource::Bottle);
    assert!(
        matches!(
            res,
            RemoveCopyResult::Removed {
                manifest_only: false,
                ..
            }
        ),
        "other installdir {other:?}: expected a full removal, got {res:?}"
    );
    assert!(!studio.exists(), "other installdir {other:?}: Studio kept");
}

#[test]
fn keeps_shared_dir_when_other_installdir_is_nested() {
    assert_other_spelling_keeps_shared_dir("Studio/GameB");
}

#[test]
fn keeps_shared_dir_when_other_installdir_is_nested_with_backslash() {
    assert_other_spelling_keeps_shared_dir("Studio\\GameB");
}

#[test]
fn keeps_shared_dir_when_other_installdir_has_trailing_separator() {
    assert_other_spelling_keeps_shared_dir("Studio/");
}

#[test]
fn keeps_shared_dir_when_other_installdir_has_dot_prefix() {
    assert_other_spelling_keeps_shared_dir(".\\Studio");
    assert_other_spelling_keeps_shared_dir("./Studio");
}

/// 80-REVIEW A/WR-01 (D-07): a `.` segment between the folder and a child is skipped, so
/// `Studio/./GameB` lives in `common/Studio` and is a conflict.
#[test]
fn keeps_shared_dir_when_other_installdir_has_dot_segment() {
    assert_other_spelling_keeps_shared_dir("Studio/./GameB");
}

#[cfg(windows)]
#[test]
fn keeps_shared_dir_when_other_installdir_has_trailing_dot_or_space() {
    assert_other_spelling_keeps_shared_dir("Studio.");
    assert_other_spelling_keeps_shared_dir("Studio ");
}

/// An installdir the scan cannot reduce to one folder fails safe: manifest-only.
#[test]
fn keeps_shared_dir_when_other_installdir_is_unparseable() {
    for other in [
        "",
        "/",
        "../Studio",
        "Foo/../Studio",
        "C:\\Studio",
        "/abs/Studio",
    ] {
        assert_other_spelling_keeps_shared_dir(other);
    }
}

/// 80-REVIEW A/WR-01 (D-07): macOS and Windows volumes are case-insensitive by default, so
/// `studio/GameB` is `common/Studio/GameB` there.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn case_differing_other_spelling_is_a_conflict() {
    assert_other_spelling_keeps_shared_dir("studio/GameB");
    assert_other_spelling_keeps_shared_dir("STUDIO");
}

/// The negation of the case above: on Linux `studio` and `Studio` are two folders, so the other
/// manifest does not hold `Studio` and the full removal goes ahead.
#[cfg(target_os = "linux")]
#[test]
fn case_differing_other_spelling_is_distinct_on_linux() {
    assert_other_spelling_is_a_different_folder("studio/GameB");
}

/// Win32 strips a trailing dot or space, unix does not: `Studio.` and `Studio ` are folders of
/// their own there (the negation of the `#[cfg(windows)]` case above).
#[cfg(unix)]
#[test]
fn trailing_dot_or_space_is_distinct_on_unix() {
    assert_other_spelling_is_a_different_folder("Studio.");
    assert_other_spelling_is_a_different_folder("Studio ");
}

/// A NUL cannot name a folder, so the form is unparseable and counts as a conflict.
#[test]
fn nul_in_other_installdir_is_a_conflict() {
    assert_other_spelling_keeps_shared_dir("Stu\0dio");
    assert_other_spelling_keeps_shared_dir("Studio\0/GameB");
}

/// An NTFS alternate-data-stream form carries a `:`, which `top_level_segment` rejects, so the
/// form is unparseable and counts as a conflict.
#[test]
fn alternate_data_stream_form_is_a_conflict() {
    assert_other_spelling_keeps_shared_dir("Studio:stream");
    assert_other_spelling_keeps_shared_dir("Studio/GameB:stream");
}

/// A co-installed manifest in a different top-level folder is not a conflict.
#[test]
fn removes_dir_when_other_installdir_is_a_different_folder() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    let studio = sa.join("common/Studio");
    let other = sa.join("common/Studios/GameB");
    fs::create_dir_all(&studio).unwrap();
    fs::create_dir_all(&other).unwrap();
    put(&sa, "10", "Studio");
    put(&sa, "11", "Studios/GameB");
    let res = remove_copy(&r, "10", AcfSource::Bottle);
    assert!(
        matches!(
            res,
            RemoveCopyResult::Removed {
                manifest_only: false,
                ..
            }
        ),
        "got {res:?}"
    );
    assert!(!studio.exists() && other.exists());
}

/// Installs app 10 in `common/<own>` with one file, adds a manifest for app 11 that names
/// `other`, removes app 10 and reports whether the file survived. A kept folder must come with a
/// manifest-only removal and a deleted one with a full removal, so the two answers cannot drift.
fn removal_keeps_folder(own: &str, other: &str) -> bool {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    let dir = sa.join("common").join(own);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("game.bin");
    fs::write(&file, b"x").unwrap();
    put(&sa, "10", own);
    put(&sa, "11", other);
    let res = remove_copy(&r, "10", AcfSource::Bottle);
    let kept = file.exists();
    match res {
        RemoveCopyResult::Removed { manifest_only, .. } => assert_eq!(
            manifest_only, kept,
            "own {own:?}, other {other:?}: manifest_only disagrees with the disk ({res:?})"
        ),
        _ => panic!("own {own:?}, other {other:?}: expected a removal, got {res:?}"),
    }
    kept
}

/// 2026-11-28 todo: two Unicode forms of one name. On macOS (HFS+/APFS) they are one directory.
/// On NTFS they are two, so there the rule over-reports, and over-reporting only downgrades the
/// removal to manifest-only.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn keeps_shared_dir_when_names_differ_only_in_unicode_form() {
    assert!(removal_keeps_folder("Caf\u{e9}", "Cafe\u{301}"));
    assert!(removal_keeps_folder("Cafe\u{301}", "Caf\u{e9}"));
    assert!(removal_keeps_folder("Caf\u{e9}", "CAFE\u{301}"));
}

/// The negation on Linux: ext4 keeps the two names apart, so the other manifest does not hold the
/// folder and the full removal goes ahead.
#[cfg(target_os = "linux")]
#[test]
fn unicode_form_is_distinct_on_linux() {
    assert!(!removal_keeps_folder("Caf\u{e9}", "Cafe\u{301}"));
}

/// Whether the filesystem under the temp dir resolves `other` to the folder created as `own`.
fn disk_says_one_folder(own: &str, other: &str) -> bool {
    let probe = TempDir::new().unwrap();
    fs::create_dir(probe.path().join(own)).unwrap();
    probe.path().join(other).exists()
}

/// Names cannot settle this (case folding differs per filesystem), so the expectation comes from
/// the disk. `Hoard` / `Hoard2` is the control that two plainly different folders stay two.
#[test]
fn two_names_are_one_folder_when_the_disk_says_so() {
    let pairs = [
        (
            "\u{39f}\u{394}\u{39f}\u{3a3}",
            "\u{3bf}\u{3b4}\u{3bf}\u{3c3}",
        ),
        ("Stra\u{df}e", "STRASSE"),
        ("Hoard", "Hoard2"),
    ];
    for (own, other) in pairs {
        let expected = disk_says_one_folder(own, other);
        assert_eq!(
            removal_keeps_folder(own, other),
            expected,
            "own {own:?}, other {other:?}"
        );
    }
    // NTFS treats the Greek pair as one folder; without this the test could pass by finding
    // nothing to check on the host it was written on.
    #[cfg(windows)]
    assert!(disk_says_one_folder(
        "\u{39f}\u{394}\u{39f}\u{3a3}",
        "\u{3bf}\u{3b4}\u{3bf}\u{3c3}"
    ));
    assert!(!disk_says_one_folder("Hoard", "Hoard2"));
}

/// A sibling folder that is a link to the folder being removed is that folder under another name.
#[test]
fn linked_sibling_folder_is_a_conflict() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, _v, _s) = setup(&tmp);
    // `setup` joins with `/`, which `mklink` rejects: rebuild the path component by component.
    let sa: PathBuf = sa.components().collect();
    let studio = sa.join("common").join("Studio");
    fs::create_dir_all(&studio).unwrap();
    let file = studio.join("game.bin");
    fs::write(&file, b"x").unwrap();
    let kind = if cfg!(windows) {
        gamelib_testutil::LinkKind::Junction
    } else {
        gamelib_testutil::LinkKind::Symlink
    };
    let made = gamelib_testutil::make_dir_link(&studio, &sa.join("common").join("Linked"), kind);
    let ci = std::env::var_os("CI").is_some();
    if !gamelib_testutil::require_link(made, "a link to common/Studio", ci) {
        return;
    }
    put(&sa, "10", "Studio");
    put(&sa, "11", "Linked");
    let res = remove_copy(&r, "10", AcfSource::Bottle);
    assert!(
        matches!(
            res,
            RemoveCopyResult::Removed {
                manifest_only: true,
                ..
            }
        ),
        "expected manifest-only removal, got {res:?}"
    );
    assert!(file.exists(), "files of the linked folder were deleted");
}

/// A name no filesystem can look up is not "not there": the answer is unknown, so it is a conflict.
#[test]
fn sibling_folder_that_cannot_be_looked_up_is_a_conflict() {
    assert!(removal_keeps_folder("Studio", &"a".repeat(300)));
}

#[test]
fn refuses_backslash_and_drive_installdir() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, victim, sentinel) = setup(&tmp);
    for bad in ["..\\..\\..\\victim", "C:\\victim", "C:victim"] {
        put(&sa, "10", bad);
        assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    }
    assert!(victim.exists() && sentinel.exists());
}

#[cfg(unix)]
#[test]
fn refuses_symlinked_install_root() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, victim, sentinel) = setup(&tmp);
    std::os::unix::fs::symlink(&victim, sa.join("common").join("Hoard")).unwrap();
    put(&sa, "10", "Hoard");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(victim.exists() && sentinel.exists());
}

#[cfg(unix)]
#[test]
fn refuses_symlinked_common_dir() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, victim, sentinel) = setup(&tmp);
    fs::remove_dir_all(sa.join("common")).unwrap();
    fs::create_dir_all(victim.join("Hoard")).unwrap();
    fs::write(victim.join("Hoard/game.bin"), b"x").unwrap();
    std::os::unix::fs::symlink(&victim, sa.join("common")).unwrap();
    put(&sa, "10", "Hoard");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(victim.join("Hoard/game.bin").exists() && sentinel.exists());
}

#[cfg(unix)]
#[test]
fn guard_refuses_canonical_escape_through_symlinked_steamapps_child() {
    let tmp = TempDir::new().unwrap();
    let (_r, sa, victim, sentinel) = setup(&tmp);
    // A real dir under common whose canonical form escapes is impossible without a symlink, so
    // point the guard at a root under a different steamapps than the one it is told about.
    let other = tmp.path().join("other/steamapps/common/Hoard");
    fs::create_dir_all(&other).unwrap();
    assert!(guard_install_root(&sa, &other).is_err());
    assert!(victim.exists() && sentinel.exists() && other.exists());
}

#[cfg(windows)]
#[test]
fn refuses_reparse_point_install_root() {
    let tmp = TempDir::new().unwrap();
    let (r, sa, victim, sentinel) = setup(&tmp);
    // Directory symlink (needs the symlink privilege; junctions are covered by the same
    // reparse-point attribute check).
    if std::os::windows::fs::symlink_dir(&victim, sa.join("common").join("Hoard")).is_err() {
        return;
    }
    put(&sa, "10", "Hoard");
    assert_refused(&remove_copy(&r, "10", AcfSource::Bottle));
    assert!(victim.exists() && sentinel.exists());
}

#[test]
fn guard_rejects_relative_dot_and_no_steamapps_ancestor() {
    let sa = Path::new("/x/steamapps");
    assert!(guard_install_root(sa, Path::new("steamapps/common/A")).is_err());
    assert!(guard_install_root(sa, Path::new("/x/steamapps/common/../A")).is_err());
    assert!(guard_install_root(sa, Path::new("/x/common/A")).is_err());
    assert!(guard_install_root(sa, Path::new("/")).is_err());
}

/// The guard accepts a folder strictly inside `steamapps/common`, never `common` itself, which
/// would hand `remove_dir_all` the whole library. The `Hoard` arm is the control that it does not
/// refuse everything.
#[test]
fn guard_refuses_the_common_folder_itself() {
    let tmp = TempDir::new().unwrap();
    let (_r, sa, _v, _s) = setup(&tmp);
    let common = sa.join("common");
    let hoard = common.join("Hoard");
    fs::create_dir_all(&hoard).unwrap();
    assert!(guard_install_root(&sa, &common).is_err());
    assert!(guard_install_root(&sa, &hoard).is_ok());
}

/// Win32 strips trailing dots and spaces, so `common\...` and `common\ ` are `common` itself. The
/// shape check sees one plain folder, and until the guard refused `common` only the conflict scan
/// stood between such a manifest and the whole library.
#[cfg(windows)]
#[test]
fn refuses_installdir_that_win32_reads_as_the_common_folder() {
    for installdir in ["...", " "] {
        let tmp = TempDir::new().unwrap();
        let (r, sa, _v, _s) = setup(&tmp);
        let other = sa.join("common").join("Other");
        fs::create_dir(&other).unwrap();
        let file = other.join("game.bin");
        fs::write(&file, b"x").unwrap();
        put(&sa, "10", installdir);
        let res = remove_copy(&r, "10", AcfSource::Bottle);
        assert!(
            matches!(
                res,
                RemoveCopyResult::Refused {
                    delete_failed: false,
                    ..
                }
            ),
            "installdir {installdir:?}: expected a refusal that touched nothing, got {res:?}"
        );
        assert!(
            file.exists(),
            "installdir {installdir:?}: library files deleted"
        );
        assert!(
            sa.join("appmanifest_10.acf").exists(),
            "installdir {installdir:?}: manifest removed"
        );
    }
}
