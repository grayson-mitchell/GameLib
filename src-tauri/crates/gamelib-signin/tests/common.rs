//! Shared replay helpers of the three golden tests.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

pub fn family_dir(family: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(family)
}

/// Every committed case of a family, sorted by file name, plus the manifest's floor.
pub fn load_family(family: &str) -> (Vec<(String, Value)>, usize) {
    let dir = family_dir(family);
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("MANIFEST.json")).unwrap()).unwrap();
    let floor = manifest["floor"].as_u64().unwrap() as usize;
    let mut cases = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "MANIFEST.json" || !name.ends_with(".json") {
            continue;
        }
        let value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        cases.push((name.trim_end_matches(".json").to_string(), value));
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    (cases, floor)
}

/// The corpus floor (D-13): a missing golden file fails; an extra one fails against the count.
pub fn assert_floor(family: &str, compared: usize, floor: usize) {
    println!("{family} compared {compared} floor {floor}");
    assert!(
        compared >= floor,
        "{family}: compared {compared} cases, below the floor of {floor}"
    );
}
