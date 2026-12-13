//! The `drm_restore` family (97.1-08) replayed through `gamelib_steambridge::drm::{restore, restore_originals}`: the DRM
//! stage's restore of the game's own `steam_api(64).dll` (`restore_drm_originals`) and its removal of the TCP bridge's
//! artifacts (`remove_tcp_bridge_artifacts`), held to the goldens `steamBridgeDrmRestore.oracle.test.ts` recorded from
//! `drmRestore.ts` and `originalRestore.ts` (record before port, 95 D-03). The replay runs the real Rust over a fake HOME with
//! the one effect port answered from each step's recording: the depot select of an original that has no backup
//! ([`common::drm_stage::ScriptedDepot`]). The shape of a recorded step, and how a port departure fails the case, is in
//! `tests/common/drm_stage.rs`.
//!
//! The recorded depot select is the TypeScript's `steaminstall_select_files` call: the Rust makes the same call through
//! `DepotSelectPort`, held to the same arguments (`appId`, `os`, `targetSteamappsDir`, `installdir`, `defaultSteamPath`,
//! `selectPaths`), and a recorded reply may carry the files the download put under the staged install.
//!
//! **Deltas** ([`CASE_DELTAS`]): where the Rust answers differently from a recording on purpose, the case is named here with
//! the cause the Rust gives instead. None today. The Rust adds one refusal the TypeScript lacked, a removal or rename inside
//! a folder that resolves outside the bottle (T-97.1-27), which no recorded case plants (a folder link inside an install is
//! never walked into), so it is pinned by the unit tests in `restore.rs`, not by a delta.
//!
//! Unix only: the fake HOME's links need the unix API.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};

use common::drm_stage::replay_case;
use common::{load_family_in, report};
use serde_json::json;

const FAMILY: &str = "drm_restore";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_RESTORE_FLOOR: usize = 25;

/// The cases the Rust answers differently from on purpose, each with the cause the Rust answers instead (none today).
const CASE_DELTAS: [(&str, &str); 0] = [];

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

#[test]
fn the_drm_restore_goldens_replay_through_the_rust_restore() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_restore family loads");
    assert!(
        cases.len() >= DRM_RESTORE_FLOOR && manifest.floor >= DRM_RESTORE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_RESTORE_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut failures: Vec<String> = Vec::new();
    let mut steps = 0;
    for case in &cases {
        match replay_case(case, &CASE_DELTAS) {
            Ok(n) => steps += n,
            Err(found) => failures.extend(found),
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    report(FAMILY, cases.len(), manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {} of {} cases ({steps} steps)",
        cases.len(),
        cases.len()
    ));
}

/// The replay can fail (82 D-05): a recording with one result tampered with is reported naming the case.
#[test]
fn a_tampered_recording_fails_the_replay_naming_the_case() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.id == "drm_restore--a-shim-is-swapped-for-its-original-and-no-backup-is-left")
        .expect("the recorded swap case");
    case.value["steps"][0]["result"]["restored"] = json!(["x64/other.dll"]);
    let problems =
        replay_case(&case, &CASE_DELTAS).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// A recorded depot select the Rust asks differently, and one it never asks, each fail the replay too.
#[test]
fn a_tampered_depot_select_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let case = cases
        .into_iter()
        .find(|c| {
            c.id == "drm_restore--a-missing-backup-is-fetched-from-the-depot-and-both-are-swapped"
        })
        .expect("the recorded depot case");
    let mut asked = case.clone();
    asked.value["steps"][0]["rust"][0]["args"][0]["selectPaths"] = json!(["other/steam_api64.dll"]);
    let problems =
        replay_case(&asked, &CASE_DELTAS).expect_err("a tampered select must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("other/steam_api64.dll")),
        "{problems:?}"
    );
    let mut never = case;
    let first = never.value["steps"][0]["rust"][0].clone();
    never.value["steps"][0]["rust"]
        .as_array_mut()
        .expect("the recorded rust list")
        .push(first);
    let problems =
        replay_case(&never, &CASE_DELTAS).expect_err("a missing select must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("never made")),
        "{problems:?}"
    );
}

/// The recorded depot selects name only the shims that had no backup, and every select the family holds went through the
/// depot port (a case that asks the depot for nothing records none).
#[test]
fn only_a_shim_without_a_backup_is_asked_of_the_depot() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let case = cases
        .iter()
        .find(|c| c.id == "drm_restore--the-depot-is-asked-for-exactly-the-shims-without-a-backup")
        .expect("the recorded case");
    let select = &case.value["steps"][0]["rust"][0];
    assert_eq!(select["channel"], "steaminstall_select_files");
    let mut asked: Vec<String> = select["args"][0]["selectPaths"]
        .as_array()
        .expect("the select paths")
        .iter()
        .map(|p| p.as_str().expect("a path").to_string())
        .collect();
    asked.sort();
    assert_eq!(
        asked,
        [
            "plugins/steam_api64.dll",
            "steam_api.dll",
            "x64/steam_api64.dll"
        ]
    );
    for name in [
        "drm_restore--a-shim-is-swapped-for-its-original-and-no-backup-is-left",
        "drm_restore--a-linked-backup-is-not-restorable-and-asks-the-depot-nothing",
        "drm_restore--a-backup-that-carries-shim-bytes-is-not-restorable",
    ] {
        let case = cases.iter().find(|c| c.id == name).expect("a case");
        assert!(
            case.value["steps"][0]["rust"]
                .as_array()
                .expect("the rust list")
                .is_empty(),
            "{name}"
        );
    }
}
