//! Replays every `golden/files` case against `gamelib_app::files` (98-08).
//!
//! The goldens are recorded from the real TypeScript by `src/backend/testUtils/filesOracle` before that TypeScript is deleted. Every
//! case names a `kind` the replay dispatches on; its expected value is the TypeScript's own answer, byte for byte. A case named in
//! `deltas.json` (case id to the reason) is a deliberate Rust difference: it is not replayed, and the replay checks the delta file
//! names no case that is missing.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::files::{contained_path, containment_reply, Flavour};
use serde_json::Value;

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous. Raise it with the case table.
const CASE_FLOOR: usize = 39;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/files")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every committed case sorted by id, the manifest, and the deltas (case id to reason; empty when there is no file).
fn load_family() -> (Vec<(String, Value)>, Value, HashMap<String, String>) {
    let dir = family_dir();
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut cases = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "MANIFEST.json" || name == "deltas.json" || !name.ends_with(".json") {
            continue;
        }
        cases.push((name.trim_end_matches(".json").to_string(), read_json(&path)));
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    let deltas_path = dir.join("deltas.json");
    let deltas = if deltas_path.exists() {
        serde_json::from_value(read_json(&deltas_path)).unwrap()
    } else {
        HashMap::new()
    };
    (cases, manifest, deltas)
}

fn text<'a>(golden: &'a Value, key: &str) -> &'a str {
    golden[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is text"))
}

fn replay_case(id: &str, golden: &Value) {
    match text(golden, "kind") {
        "contained_path" => {
            let flavour = Flavour::from_name(text(golden, "flavour")).expect("a known flavour");
            let result = contained_path(text(golden, "root"), text(golden, "candidate"), flavour);
            assert_eq!(containment_reply(&result), golden["result"], "{id}");
        }
        other => panic!("{id}: unknown golden kind {other}"),
    }
}

#[test]
fn every_files_golden_replays() {
    let (cases, manifest, deltas) = load_family();
    assert!(
        cases.len() >= CASE_FLOOR,
        "{} cases, the floor is {CASE_FLOOR}",
        cases.len()
    );
    assert_eq!(manifest["count"].as_u64(), Some(cases.len() as u64));
    assert!(
        manifest["floor"].as_u64().unwrap() >= CASE_FLOOR as u64,
        "the manifest floor was lowered below the replay's"
    );
    for id in deltas.keys() {
        assert!(
            cases.iter().any(|(case, _)| case == id),
            "deltas.json names {id}, which is not a case"
        );
    }
    let mut replayed = 0;
    for (id, golden) in &cases {
        if deltas.contains_key(id) {
            continue;
        }
        replay_case(id, golden);
        replayed += 1;
    }
    assert!(replayed >= CASE_FLOOR - deltas.len(), "{replayed} replayed");
}

#[test]
fn the_containment_goldens_hold_both_outcomes_on_both_flavours() {
    // Guards the replay against going vacuous: an accepted and a refused case exist for each flavour.
    let (cases, _, _) = load_family();
    for flavour in ["posix", "win32"] {
        for outcome in ["ok", "refused"] {
            assert!(
                cases.iter().any(|(_, golden)| {
                    golden["kind"] == "contained_path"
                        && golden["flavour"] == flavour
                        && golden["result"].get(outcome).is_some()
                }),
                "no {outcome} containment case on {flavour}"
            );
        }
    }
}
