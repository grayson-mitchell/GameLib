//! What a full install or repair does with what is already at a file's path, and with two depots that
//! ship different content for one path. Unix only: it needs links and modes.
#![cfg(unix)]

#[allow(dead_code)]
#[path = "support/delta_env.rs"]
mod delta_env;
#[allow(dead_code)]
#[path = "support/encode.rs"]
mod encode;
#[allow(dead_code)]
#[path = "support/fake_cdn.rs"]
mod fake_cdn;
#[allow(dead_code)]
#[path = "support/fake_host.rs"]
mod fake_host;
#[allow(dead_code)]
#[path = "support/fixture_builder.rs"]
mod fixture_builder;

use delta_env::*;
use gamelib_depot::outcome::{Outcome, Status};
use serde_json::json;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};

/// The new build as a full install over what is on disk.
fn full(env: &Env, id: &str, change: impl Fn(&mut serde_json::Value)) -> Outcome {
    let mut job = env.job_json(id);
    for depot in job["depots"].as_array_mut().unwrap() {
        depot["fromManifest"] = json!(null);
    }
    change(&mut job);
    env.run(serde_json::from_value(job).unwrap())
}

/// One file the depot marks read-only, whose content changed.
fn read_only_file() -> Env {
    let build = |n, text| {
        let depots = vec![(940_001, vec![file("cfg.ini", piece(text)).flags(8)])];
        case("ro", n, depots)
    };
    setup(&build(1, "old"), &build(2, "new"))
}

#[test]
fn a_damaged_read_only_file_is_repaired_and_marked_again() {
    let env = read_only_file();
    let path = env.root().join("cfg.ini");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    let out = full(&env, "ro", |_| {});
    // Without the fix this fails with "Permission denied" (root ignores the mode, so not as root).
    assert_eq!(out.status, Status::Completed, "{out:?}");
    assert_eq!(fs::read(&path).unwrap(), piece("new"));
    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o222, 0, "read-only again: {mode:o}");
}

#[test]
fn a_link_at_a_files_path_is_replaced_and_its_target_kept() {
    let env = read_only_file();
    let path = env.root().join("cfg.ini");
    let outside = env.dir.path().join("outside.txt");
    fs::write(&outside, b"user data").unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&outside, &path).unwrap();
    let out = full(&env, "link", |_| {});
    assert_eq!(out.status, Status::Completed, "{out:?}");
    assert_eq!(fs::read(&outside).unwrap(), b"user data");
    assert!(!path.is_symlink());
    assert_eq!(fs::read(&path).unwrap(), piece("new"));
}

/// Depots of two apps that both ship `x.bin`, with different content, in the new build.
fn two_owners(delta: bool) {
    let first = [piece("A0"), piece("A1")].concat();
    let last = [piece("B0"), piece("B1")].concat();
    let old = case(
        "col",
        1,
        vec![
            (940_001, vec![file("x.bin", piece("o1"))]),
            (940_002, vec![file("y.bin", piece("o2"))]),
        ],
    );
    let new = case(
        "col",
        2,
        vec![
            (940_001, vec![file("x.bin", first)]),
            (
                940_002,
                vec![file("x.bin", last.clone()), file("y.bin", piece("o2"))],
            ),
        ],
    );
    let env = setup(&old, &new);
    let other_owner =
        |job: &mut serde_json::Value| job["depots"][1]["ownerAppId"] = json!("940999");
    let out = if delta {
        let mut job = env.job_json("col");
        other_owner(&mut job);
        env.run(serde_json::from_value(job).unwrap())
    } else {
        full(&env, "col", other_owner)
    };
    assert_eq!(out.status, Status::Completed, "{out:?}");
    assert_eq!(fs::read(env.root().join("x.bin")).unwrap(), last);
}

#[test]
fn an_install_of_two_depots_with_one_path_writes_the_last() {
    two_owners(false);
}

#[test]
fn an_update_of_two_depots_with_one_path_writes_the_last() {
    two_owners(true);
}
