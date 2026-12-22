//! The bottle_game_settings family (98.1-07): `bottled::facts::bottle_game_settings` held to the replies the real
//! TypeScript `getBottleGameSettings` gave, recorded by `bottleGameSettingsOracle.test.ts`. Every case of the family
//! is replayed; there is no delta.

mod common;

use std::collections::BTreeSet;

use common::{load_family, report};
use gamelib_steambridge::bottled::facts::{bottle_game_settings, TITLE_AUTHORITATIVE_KEYS};

const FAMILY: &str = "bottle_game_settings";

/// The floor the test itself carries: the recorder's own, so lowering `MANIFEST.json` alone cannot weaken it.
const FLOOR: usize = 18;

#[test]
fn every_recorded_case_answers_what_the_typescript_answered() {
    let (cases, _) = load_family(FAMILY).unwrap_or_else(|e| panic!("{e}"));
    assert!(cases.len() >= FLOOR, "{} cases", cases.len());
    let mut wrong = Vec::new();
    for case in &cases {
        let steps = case.value["steps"].as_array().expect("steps");
        assert_eq!(steps.len(), 1, "{}", case.id);
        let reply = bottle_game_settings(
            case.value["seed"]["config"].clone(),
            steps[0]["input"]["titleEntry"].as_object(),
        );
        if reply != steps[0]["result"] {
            wrong.push(format!("{}: {reply}", case.id));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    report(FAMILY, cases.len(), FLOOR);
}

#[test]
fn the_title_keys_are_the_ones_the_recording_took() {
    let (cases, _) = load_family(FAMILY).unwrap_or_else(|e| panic!("{e}"));
    let all = cases
        .iter()
        .find(|case| case.id.ends_with("--all-title-keys"))
        .expect("the case that sets every title key");
    let taken: BTreeSet<&str> = all.value["steps"][0]["input"]["titleEntry"]
        .as_object()
        .expect("an entry")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(taken, TITLE_AUTHORITATIVE_KEYS.iter().copied().collect());
}

/// D-981-01: a title's entry holding one set key changes only that key; every other bottle setting,
/// global ones included, stays as the base has it.
#[test]
fn a_one_key_title_entry_leaves_the_other_bottle_settings_as_they_are() {
    let base = serde_json::json!({
        "wineCrossoverBottle": "B",
        "launcherArgs": "--global",
        "enviromentOptions": [{ "key": "K", "value": "global" }],
        "showFps": false
    });
    let entry = serde_json::json!({ "showFps": true });

    let mut expected = base.clone();
    expected["showFps"] = serde_json::json!(true);
    assert_eq!(bottle_game_settings(base, entry.as_object()), expected);
}
