//! Shared by this crate's golden replays: reads a family of goldens the TypeScript oracle recorded
//! under `tests/fixtures/golden/<family>/` (93-01) and compares what Rust produced against them.
//!
//! A family is one `<case>.json` per case plus `MANIFEST.json` (`count`, `floor`) and `deltas.json`
//! (the differences from the TS that are intended). A replay pins the floor as a const of its own,
//! so editing the JSON alone cannot lower the bar.

// Each test binary compiles this module for itself and uses its own part of it.
#![allow(dead_code)]

pub mod fakes;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn family_dir(family: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(family)
}

pub fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// One recorded golden, by case name.
pub fn case(family: &str, name: &str) -> Value {
    read_json(&family_dir(family).join(format!("{name}.json")))
}

/// `deltas.json` of a family: `{}` when the port may differ from the TS in nothing.
pub fn deltas(family: &str) -> Value {
    read_json(&family_dir(family).join("deltas.json"))
}

/// Every case of a family, sorted by name. Panics unless the directory holds exactly the
/// MANIFEST's `count` cases, the MANIFEST's `floor` is `floor`, and the count reaches it.
pub fn cases(family: &str, floor: usize) -> Vec<(String, Value)> {
    let dir = family_dir(family);
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter_map(|file| file.strip_suffix(".json").map(str::to_owned))
        .filter(|name| name != "MANIFEST" && name != "deltas")
        .collect();
    names.sort();
    assert_eq!(
        manifest["floor"].as_u64(),
        Some(floor as u64),
        "{family}: the MANIFEST floor and the replay's floor differ"
    );
    assert_eq!(
        manifest["count"].as_u64(),
        Some(names.len() as u64),
        "{family}: the MANIFEST count and the files differ"
    );
    assert!(names.len() >= floor, "{family}: fewer cases than the floor");
    names
        .into_iter()
        .map(|name| {
            let value = case(family, &name);
            (name, value)
        })
        .collect()
}

/// Asserts that `got` equals `want`, printing both in full under `what` when they differ.
pub fn assert_json_eq(what: &str, got: &Value, want: &Value) {
    assert!(
        got == want,
        "{what}\n--- got\n{}\n--- want\n{}",
        serde_json::to_string_pretty(got).unwrap(),
        serde_json::to_string_pretty(want).unwrap()
    );
}
