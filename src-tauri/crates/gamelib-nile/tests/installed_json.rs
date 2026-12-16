//! nile's `installed.json` is nile's own record of every installed Amazon game: a write of this crate must never lose it.
//! A move over a file that cannot be read leaves it untouched (delta
//! `nile-change-install-path-never-rewrites-an-unread-installed-json`, 92.2 review CR-01), an app with no record writes
//! nothing, and a move edits only the app's record, keeping records the in-memory map cannot hold.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use common::*;
use gamelib_nile::library::{install_info, load};
use serde_json::{json, Value};

fn seed_installed(rig: &Rig, bytes: &[u8]) {
    std::fs::create_dir_all(&rig.ctx.paths.nile_config).unwrap();
    std::fs::write(&rig.ctx.paths.library_json, "[]").unwrap();
    std::fs::write(&rig.ctx.paths.installed_json, bytes).unwrap();
}

fn installed_bytes(rig: &Rig) -> Vec<u8> {
    std::fs::read(&rig.ctx.paths.installed_json).unwrap()
}

#[test]
fn a_move_over_a_corrupt_installed_json_leaves_the_file_untouched() {
    let (rig, log) = Rig::logged();
    // A half-written file: what nile leaves mid-write, or what a reader sees during a sharing violation.
    let corrupt =
        br#"[{"id":"app-1","version":"1.0.0","path":"/games/app-1","size":1024},{"id":"app-2""#;
    seed_installed(&rig, corrupt);

    install_info::change_install_path(&rig.ctx, "app-1", "/moved/app-1");

    assert_eq!(
        installed_bytes(&rig),
        corrupt.to_vec(),
        "the corrupt file survives byte for byte (never `[]`)"
    );
    let lines = log.all();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Corrupted installed.json file")),
        "the unreadable file is reported: {lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.contains("Updated install path")),
        "no write is reported: {lines:?}"
    );
}

#[test]
fn a_move_over_a_non_list_installed_json_leaves_the_file_untouched() {
    let (rig, _log) = Rig::logged();
    let not_a_list = br#"{"app-1":{"path":"/games/app-1"}}"#;
    seed_installed(&rig, not_a_list);

    install_info::change_install_path(&rig.ctx, "app-1", "/moved/app-1");

    assert_eq!(installed_bytes(&rig), not_a_list.to_vec());
}

#[test]
fn a_move_of_an_app_with_no_record_writes_nothing() {
    let (rig, log) = Rig::logged();
    // A record with no string id and a duplicate id: the in-memory map holds neither as written.
    let bytes = br#"[{"id":"app-1","path":"/games/app-1"},{"path":"/games/orphan"},{"id":"app-1","path":"/games/dup"}]"#;
    seed_installed(&rig, bytes);

    install_info::change_install_path(&rig.ctx, "app-9", "/moved/app-9");

    assert_eq!(installed_bytes(&rig), bytes.to_vec());
    assert!(!log.all().iter().any(|l| l.contains("Updated install path")));
}

#[test]
fn a_move_edits_only_the_apps_record_and_keeps_every_other_record() {
    let (rig, log) = Rig::logged();
    let bytes = br#"[{"id":"app-1","version":"1.0.0","path":"/games/app-1","size":1024},{"path":"/games/orphan"},{"id":"app-2","path":"/games/app-2"}]"#;
    seed_installed(&rig, bytes);

    install_info::change_install_path(&rig.ctx, "app-1", "/moved/app-1");

    let written: Value = serde_json::from_slice(&installed_bytes(&rig)).unwrap();
    assert_eq!(
        written,
        json!([
            {"id": "app-1", "version": "1.0.0", "path": "/moved/app-1", "size": 1024},
            {"path": "/games/orphan"},
            {"id": "app-2", "path": "/games/app-2"}
        ])
    );
    assert!(log
        .all()
        .iter()
        .any(|l| l.contains("Updated install path for app-1")));
    // The in-memory record moved with the file.
    let installed = load::get_install_metadata(&rig.ctx, "app-1").unwrap();
    assert_eq!(installed.to_value()["path"], "/moved/app-1");
}
