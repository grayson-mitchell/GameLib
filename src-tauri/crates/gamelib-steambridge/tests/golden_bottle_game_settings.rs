//! The bottle_game_settings family (98.1-07): `bottled::facts::bottle_game_settings` held to the replies the real
//! TypeScript `getBottleGameSettings` gave, recorded by `bottleGameSettingsOracle.test.ts`. Every case of the family
//! is replayed; there is no delta.

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use gamelib_steambridge::bottled::facts::{bottle_game_settings, TITLE_AUTHORITATIVE_KEYS};
use serde_json::Value;

/// The floor the test itself carries: the recorder's own, so lowering `MANIFEST.json` alone cannot weaken it.
const FLOOR: usize = 18;

fn family() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/bottle_game_settings")
}

fn parsed(path: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).expect("a golden reads")).expect("a golden parses")
}

fn cases() -> Vec<(String, Value)> {
    let mut cases: Vec<(String, Value)> = std::fs::read_dir(family())
        .expect("the family exists")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.file_name().is_some_and(|name| name != "MANIFEST.json"))
        .map(|path| {
            let golden = parsed(&path);
            (
                golden["case"].as_str().expect("a case id").to_string(),
                golden,
            )
        })
        .collect();
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    cases
}

#[test]
fn every_recorded_case_answers_what_the_typescript_answered() {
    let cases = cases();
    let manifest = parsed(&family().join("MANIFEST.json"));
    assert!(cases.len() >= FLOOR, "{} cases", cases.len());
    assert_eq!(Some(cases.len() as u64), manifest["count"].as_u64());
    let mut wrong = Vec::new();
    for (id, golden) in &cases {
        let reply = bottle_game_settings(golden["base"].clone(), golden["titleEntry"].as_object());
        if reply != golden["reply"] {
            wrong.push(format!("{id}: {reply}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_title_keys_are_the_ones_the_recording_took() {
    let cases = cases();
    let (_, all) = cases
        .iter()
        .find(|(id, _)| id == "all-title-keys")
        .expect("the case that sets every title key");
    let taken: BTreeSet<&str> = all["titleEntry"]
        .as_object()
        .expect("an entry")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(taken, TITLE_AUTHORITATIVE_KEYS.iter().copied().collect());
}
