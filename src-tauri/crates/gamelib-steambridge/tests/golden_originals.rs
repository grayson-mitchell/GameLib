//! The originals family (95-05) replayed through `gamelib_steambridge::originals` (95-08): the
//! `.gamelib-orig` backup kept before a shim overwrites a game's own dll (a symlink or folder at the backup
//! path refused, a backup path outside the bottle refused, an unreadable target refused), the size-plus-sha1
//! fingerprints of the originals, the changed check, byte identity, the shim-bytes marker, the restorable
//! probe, the restore and the interface-version read.
//!
//! Each case seeds its tree into a fresh fake profile (`common::tree`), runs every recorded step through
//! the Rust, and holds three things to the recording: the step's answer, the game folder's manifest after
//! it (a size, and a sha1 for every `steam_api*.dll` and `*.gamelib-orig`, so a copy that wrote the wrong
//! bytes or the wrong file fails), and the files created and removed under the profile.
//!
//! The recording answers a refusal in the TypeScript's own words (`Error: backup path is outside the
//! bridge bottle`, `{ errorKind: "ENOENT" }`); this file spells the Rust refusals the same way, so the
//! mapping is in the test, never in the library.
//!
//! Every step of every case must be an op this file knows: an unknown op fails the replay, so a recorded
//! step can never be skipped. Unix only: a case seeds symlinks, and a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use common::tree::SeededTree;
use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_steambridge::originals::{
    backup_fingerprint_changed, backup_original_before_overwrite, collect_original_fingerprints,
    is_byte_identical, is_gamelib_shim_bytes, probe_original_backup, read_versions_or_empty,
    restore_original_if_backed_up, BackupRefusal, OriginalProbe, RestoreOutcome,
};
use gamelib_steambridge::verdict::Fingerprint;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const ORIGINALS_FLOOR: usize = 36;

/// The cases that carry the DRM-boundary refusal: a backup holding shim bytes is never restored from,
/// probed as restorable or fingerprinted.
const SHIM_BYTES_BACKUP_CASES: [&str; 3] = [
    "originals--probe-shim-bytes-backup-refused",
    "originals--restore-shim-bytes-backup-refused",
    "originals--fingerprints-shim-with-shim-bytes-backup-omitted",
];

/// The cases replayed as a documented delta from the recording (`originals/deltas.json`, 95-16 CR-01).
const DELTAS: [&str; 1] = ["originals--backup-existing-differing-backup-overwritten"];

/// The step to hold a delta case's game folder to: the recording, except that a `.gamelib-orig` row keeps the
/// bytes the SEED gave it. The recorded TypeScript overwrote an existing differing backup with the target; the
/// Rust keeps the backup when the target is not a complete PE (95-16 CR-01, narrowed by WR-06). Size and sha1 are computed here from `seed.config.tree`,
/// never typed.
fn expected_step(case: &Case, step: &Step) -> Step {
    if !DELTAS.contains(&case.id.as_str()) {
        return step.clone();
    }
    let seeded: BTreeMap<String, Vec<u8>> = case
        .seed_config()
        .and_then(|config| config["tree"].as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some((
                        row["path"].as_str()?.to_string(),
                        row["text"].as_str()?.as_bytes().to_vec(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut value = step.value.clone();
    if let Some(rows) = value["tree"].as_array_mut() {
        for row in rows {
            let path = row["path"].as_str().unwrap_or_default().to_string();
            if !path.ends_with(".gamelib-orig") {
                continue;
            }
            let bytes = seeded
                .get(&path)
                .unwrap_or_else(|| panic!("{}: the seed has no {path}", case.id));
            row["size"] = json!(bytes.len());
            row["sha1"] = json!(Sha1::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>());
        }
    }
    Step { value }
}

fn errno_word(kind: io::ErrorKind) -> &'static str {
    match kind {
        io::ErrorKind::NotFound => "ENOENT",
        io::ErrorKind::PermissionDenied => "EACCES",
        _ => "EIO",
    }
}

/// The recording's spelling of a backup outcome.
fn backup_json(result: Result<(), BackupRefusal>) -> Value {
    match result {
        Ok(()) => json!({ "ok": true }),
        Err(BackupRefusal::OutsideBottle) => {
            json!({ "ok": false, "error": "Error: backup path is outside the bridge bottle" })
        }
        Err(BackupRefusal::BackupNotRegular) => {
            json!({ "ok": false, "error": "Error: backup path exists and is not a regular file" })
        }
        // No recorded case uses it: the recorded TypeScript followed a link at the target.
        Err(BackupRefusal::TargetIsSymlink) => {
            json!({ "ok": false, "error": "Error: target is a symbolic link" })
        }
        Err(BackupRefusal::Unreadable(kind) | BackupRefusal::CopyFailed(kind)) => {
            json!({ "ok": false, "errorKind": errno_word(kind) })
        }
    }
}

fn fingerprints_json(map: Option<BTreeMap<String, Fingerprint>>) -> Value {
    match map {
        None => Value::Null,
        Some(map) => Value::Object(
            map.into_iter()
                .map(|(k, f)| (k, json!({ "size": f.size as u64, "sha1": f.sha1 })))
                .collect(),
        ),
    }
}

/// The persisted fingerprints a step passes: `null` is none, an object is its rows.
fn persisted_in(v: &Value) -> Option<BTreeMap<String, Fingerprint>> {
    v.as_object().map(|rows| {
        rows.iter()
            .map(|(key, row)| {
                (
                    key.clone(),
                    Fingerprint {
                        size: row["size"].as_f64().expect("a size"),
                        sha1: row["sha1"].as_str().expect("a sha1").to_string(),
                    },
                )
            })
            .collect()
    })
}

struct Replay<'a> {
    home: &'a FakeHome,
    seeded: &'a SeededTree,
}

impl Replay<'_> {
    fn path_in(&self, input: &Value, key: &str) -> PathBuf {
        PathBuf::from(
            self.home
                .expand_text(input[key].as_str().unwrap_or_else(|| panic!("no {key}"))),
        )
    }

    fn paths_in(&self, input: &Value, key: &str) -> Vec<PathBuf> {
        input[key]
            .as_array()
            .unwrap_or_else(|| panic!("{key} is not a list"))
            .iter()
            .map(|s| PathBuf::from(self.home.expand_text(s.as_str().expect("a path"))))
            .collect()
    }

    fn run(&self, step: &Step) -> Value {
        let input = step.input();
        let bottle = &self.seeded.bottle_dir;
        match step.op() {
            "backupOriginalBeforeOverwrite" => backup_json(backup_original_before_overwrite(
                bottle,
                &self.path_in(input, "target"),
            )),
            "isByteIdentical" => {
                let game = |key: &str| self.seeded.game_path(input[key].as_str().expect("a path"));
                json!(is_byte_identical(&game("a"), &game("b")))
            }
            "backupFingerprintChanged" => json!(backup_fingerprint_changed(
                bottle,
                &self.paths_in(input, "shimPaths"),
                persisted_in(&input["persisted"]).as_ref(),
            )),
            "collectOriginalFingerprints" => fingerprints_json(collect_original_fingerprints(
                bottle,
                &self.paths_in(input, "targets"),
            )),
            "probeOriginalBackup" => {
                json!(
                    match probe_original_backup(bottle, &self.path_in(input, "target")) {
                        OriginalProbe::Restorable => "restorable",
                        OriginalProbe::NoBackup => "no-backup",
                        OriginalProbe::Refused => "refused",
                    }
                )
            }
            "restoreOriginalIfBackedUp" => {
                json!(
                    match restore_original_if_backed_up(bottle, &self.path_in(input, "target")) {
                        RestoreOutcome::Restored => "restored",
                        RestoreOutcome::NoBackup => "no-backup",
                        RestoreOutcome::Refused => "refused",
                    }
                )
            }
            "isGameLibShimBytes" => {
                // The recording spells the bytes as latin1 text: one char, one byte.
                let bytes: Vec<u8> = input["latin1"]
                    .as_str()
                    .expect("latin1 text")
                    .chars()
                    .map(|c| c as u32 as u8)
                    .collect();
                json!(is_gamelib_shim_bytes(&bytes))
            }
            "readVersionsOrEmpty" => json!(read_versions_or_empty(&self.path_in(input, "path"))),
            other => panic!("an originals op this replay does not know: {other}"),
        }
    }
}

fn limited(v: &Value) -> String {
    let text = v.to_string();
    if text.len() > 700 {
        format!("{}...", &text[..700])
    } else {
        text
    }
}

fn replay(case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    let steps = case.steps();
    if steps.is_empty() {
        problems.push(format!("{}: no steps", case.id));
    }
    let home = FakeHome::for_case(case);
    let mut seeded = SeededTree::seed(case, &home);
    let scripted = Scripted::new(case, &home);
    for (i, step) in steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.id, step.op());
        scripted.begin(step);
        let got = home.normalise(
            &Replay {
                home: &home,
                seeded: &seeded,
            }
            .run(step),
        );
        if &got != step.result() {
            problems.push(format!(
                "{at}: recorded {}, the Rust answered {}",
                limited(step.result()),
                limited(&got)
            ));
        }
        if let Err(more) = scripted.finish() {
            problems.extend(more.into_iter().map(|p| format!("{at}: {p}")));
        }
        seeded.check_step(&home, &expected_step(case, step), &at, &mut problems);
    }
    problems
}

#[test]
fn every_originals_case_replays_through_the_rust_originals() {
    let (cases, manifest) = load_family("originals").expect("the originals family loads");
    assert!(
        manifest.floor >= ORIGINALS_FLOOR && cases.len() >= ORIGINALS_FLOOR,
        "the originals family is {} cases, floor {}; this test carries its own floor {ORIGINALS_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut problems = Vec::new();
    for case in &cases {
        problems.extend(replay(case));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    report("originals", cases.len(), ORIGINALS_FLOOR);
}

#[test]
fn a_backup_carrying_shim_bytes_is_never_restored_probed_or_fingerprinted() {
    let (cases, _) = load_family("originals").expect("the originals family loads");
    for id in SHIM_BYTES_BACKUP_CASES {
        let case = cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("the DRM-boundary case {id} is not recorded"));
        assert!(!case.steps().is_empty(), "{id} has no steps");
        assert_eq!(replay(case), Vec::<String>::new(), "{id}");
    }
}

/// `originals/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_originals_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("originals")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("originals/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 80),
            "{case}: a delta carries its reason"
        );
    }
}

/// The delta's expectation is the recording with only the backup row changed, to the seed's bytes: the
/// recorded target row and every other row are untouched, and the seed's bytes differ from the recorded ones.
#[test]
fn the_delta_expectation_is_derived_from_the_seed_and_changes_only_the_backup_row() {
    let (cases, _) = load_family("originals").expect("the originals family loads");
    let case = cases
        .iter()
        .find(|c| c.id == DELTAS[0])
        .expect("the delta case is recorded");
    let step = &case.steps()[0];
    let derived = expected_step(case, step);
    let (recorded, derived) = (
        step.tree().expect("a tree"),
        derived.tree().expect("a tree"),
    );
    assert_ne!(recorded, derived);
    let rows = |tree: &Value| tree.as_array().expect("rows").clone();
    let (recorded, derived) = (rows(recorded), rows(derived));
    assert_eq!(recorded.len(), derived.len());
    for (was, now) in recorded.iter().zip(&derived) {
        if was["path"]
            .as_str()
            .is_some_and(|p| p.ends_with(".gamelib-orig"))
        {
            assert_eq!(now["size"], json!(49));
            assert_ne!(was["sha1"], now["sha1"]);
        } else {
            assert_eq!(was, now);
        }
    }
}

/// A one-step case over a one-file tree, written the way the oracle writes one, for the guards.
fn planted(op: &str, input: Value, result: Value) -> Case {
    let value = json!({
        "family": "originals", "case": "planted", "tag": "none", "platform": "darwin",
        "seed": {
            "config": {
                "appId": "1000000", "installdir": "SyntheticGame",
                "tree": [{ "path": "a.bin", "text": "bytes" }]
            },
            "library": null, "stores": {}, "files": {}
        },
        "steps": [{
            "op": op, "input": input, "result": result,
            "rust": [], "emits": [], "bus": [], "opens": [], "spawns": [],
            "files": { "created": [], "removed": [] }, "atMs": 0
        }]
    });
    Case {
        id: "planted".to_string(),
        text: value.to_string(),
        value,
    }
}

#[test]
fn a_replay_that_disagrees_with_the_recording_fails() {
    // The guard that proves the comparison can fail: a file is identical to itself, recorded as not.
    let case = planted(
        "isByteIdentical",
        json!({ "name": "self", "a": "a.bin", "b": "a.bin" }),
        json!(false),
    );
    let problems = replay(&case);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("recorded false, the Rust answered true"),
        "{problems:?}"
    );
}

#[test]
fn a_file_the_recording_does_not_expect_to_be_created_fails() {
    // A backup written where the recording says nothing was created is reported by the files diff.
    let case = planted(
        "backupOriginalBeforeOverwrite",
        json!({ "target": "<HOME>/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1000000/drive_c/Program Files (x86)/Steam/steamapps/common/SyntheticGame/a.bin" }),
        json!({ "ok": true }),
    );
    let problems = replay(&case);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("files.created recorded"),
        "{problems:?}"
    );
}

#[test]
#[should_panic(expected = "an originals op this replay does not know")]
fn an_op_the_replay_does_not_know_fails_rather_than_skips() {
    let _ = replay(&planted("someNewOracleOp", json!({}), json!(null)));
}
