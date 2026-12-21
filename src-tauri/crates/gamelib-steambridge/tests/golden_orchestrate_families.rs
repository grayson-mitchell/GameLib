//! 98.3-01: the driver-level families the bridge orchestrator is held to, recorded from the TypeScript drivers
//! before they were ported (`src/backend/testUtils/bridgeDriverOracle`). Each family holds a floor written here as
//! well as in its `MANIFEST.json`, so a family cannot shrink by editing one file.

#![cfg(unix)]

mod common;

use std::fs;
use std::path::Path;

use common::{load_family_in, report, GOLDEN_ROOT};

/// The cases `bridge_install` held when it was recorded.
const BRIDGE_INSTALL_FLOOR: usize = 60;
/// The cases `bridge_maintenance` held when it was recorded.
const BRIDGE_MAINTENANCE_FLOOR: usize = 42;
/// The cases `queue_handoff` held when it was recorded.
const QUEUE_HANDOFF_FLOOR: usize = 30;
/// The cases `native_orphan` held when it was recorded.
const NATIVE_ORPHAN_FLOOR: usize = 14;

/// Every driver family with its floor.
const FAMILIES: &[(&str, usize)] = &[
    ("bridge_install", BRIDGE_INSTALL_FLOOR),
    ("bridge_maintenance", BRIDGE_MAINTENANCE_FLOOR),
    ("queue_handoff", QUEUE_HANDOFF_FLOOR),
    ("native_orphan", NATIVE_ORPHAN_FLOOR),
];

/// Loads `family` from `root` and holds it to `floor`. The loader already holds the manifest's `count` to the case
/// files on disk and to the manifest's own floor; this adds the floor the manifest cannot lower. Answers the count.
fn hold_floor(root: &Path, family: &str, floor: usize) -> Result<usize, String> {
    let (cases, manifest) = load_family_in(root, family)?;
    if manifest.count < floor {
        return Err(format!(
            "golden family `{family}`: {} cases is below the crate floor {floor}",
            manifest.count
        ));
    }
    Ok(cases.len())
}

fn golden_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT)
}

#[test]
fn every_driver_family_holds_its_floor() {
    for (family, floor) in FAMILIES {
        let count = hold_floor(&golden_root(), family, *floor).unwrap_or_else(|e| panic!("{e}"));
        report(family, count, *floor);
    }
}

/// The 82 D-05 guard: a copy of each family with one case removed, its manifest lowered to match, still fails.
#[test]
fn a_family_with_one_case_removed_fails_even_when_its_manifest_agrees() {
    for (family, floor) in FAMILIES {
        let planted = tempfile::tempdir().expect("create the planted root");
        let dir = planted.path().join(family);
        fs::create_dir_all(&dir).expect("create the planted family");
        let mut removed = false;
        let mut kept = 0;
        for entry in fs::read_dir(golden_root().join(family)).expect("list the family") {
            let entry = entry.expect("read the family");
            let name = entry.file_name();
            // Neither the manifest nor the named deltas is a case.
            if name == "MANIFEST.json" || name == "deltas.json" {
                continue;
            }
            if !removed {
                removed = true;
                continue;
            }
            fs::copy(entry.path(), dir.join(&name)).expect("copy a case");
            kept += 1;
        }
        fs::write(
            dir.join("MANIFEST.json"),
            format!("{{\"count\": {kept}, \"floor\": {kept}}}"),
        )
        .expect("write the planted manifest");

        let error = hold_floor(planted.path(), family, *floor)
            .expect_err("a family with a case removed must fail");
        assert!(error.contains("below the crate floor"), "{error}");
    }
}
