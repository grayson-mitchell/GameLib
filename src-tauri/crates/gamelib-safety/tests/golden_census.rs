//! The Rust replay of the cross-store census over `fixtures/golden/census` (92.2-21 recorded the TypeScript's answers
//! from `knownInstalls.ts` with `knownInstalls.oracle.test.ts`).
//!
//! Each golden is one case: the sources (an ordered array of `{ runner, games }`, `games` being `"throws"` for a store
//! whose list could not be read), then either
//!
//! - `collectKnownInstalls`: the caller's own key (`self`, or null) and the recorded `result` (null is "unreadable"), or
//! - `titleForKnownKey`: each queried key and the recorded title (null is `undefined`).
//!
//! The recorded game entries are replayed through [`CensusGame::from_entry`], so the field names the stores persist are
//! the ones read. The replay compares the full answer, key order included. The goldens are POSIX, recorded on macOS: on
//! a Windows host the paths come back in `\` form and are compared with every `\` read as `/`.

use gamelib_safety::census::{
    collect_known_installs, missing_runners, title_for_known_key, CensusGame, CensusSource,
};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

/// The case count the family must keep: a loader that finds nothing, or a deleted golden, fails (D-13).
const CASE_FLOOR: usize = 38;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/census")
}

fn assert_floor(family: &str, compared: usize, floor: usize) {
    println!("{family} compared {compared} floor {floor}");
    assert!(
        compared >= floor,
        "{family}: compared {compared} cases, below the floor of {floor}"
    );
}

struct Recorded {
    runner: String,
    games: Result<Vec<CensusGame>, String>,
}

impl CensusSource for Recorded {
    fn runner(&self) -> &str {
        &self.runner
    }
    fn games(&self) -> Result<Vec<CensusGame>, String> {
        self.games.clone()
    }
}

fn sources_of(case: &Value) -> Vec<Recorded> {
    case["sources"]
        .as_array()
        .expect("sources is an array")
        .iter()
        .map(|source| {
            let runner = source["runner"].as_str().expect("runner").to_string();
            let games = match &source["games"] {
                Value::String(s) if s == "throws" => Err("store unreadable".to_string()),
                Value::Array(entries) => CensusGame::from_entries(&runner, entries),
                other => panic!("{runner}: games is neither a list nor \"throws\": {other}"),
            };
            Recorded { runner, games }
        })
        .collect()
}

/// The host's form of a recorded POSIX path: identity off Windows.
fn host_form(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.to_string()
    }
}

fn answer_of(known: Option<Vec<gamelib_safety::wire::Known>>) -> Value {
    match known {
        None => Value::Null,
        Some(list) => Value::Array(
            list.into_iter()
                .map(|k| serde_json::json!({ "key": k.key, "path": host_form(&k.path) }))
                .collect(),
        ),
    }
}

fn replay(name: &str, case: &Value) -> Result<(), String> {
    let mut recorded = sources_of(case);
    if case["fn"] == "collectKnownInstalls" {
        // The TypeScript read every store `libraryManagers` held, so a store a case leaves out is one with no games: it
        // is replayed as an empty list after the recorded ones (which adds nothing and keeps the order), because the Rust
        // census refuses a census that holds no source for a required store (WR-20). `titleForKnownKey` is replayed over
        // the recorded sources alone: a runner with no source has no title.
        let present: Vec<&dyn CensusSource> =
            recorded.iter().map(|s| s as &dyn CensusSource).collect();
        for runner in missing_runners(&present) {
            recorded.push(Recorded {
                runner: runner.to_string(),
                games: Ok(Vec::new()),
            });
        }
    }
    let sources: Vec<&dyn CensusSource> = recorded.iter().map(|s| s as &dyn CensusSource).collect();
    match case["fn"].as_str().unwrap_or("") {
        "collectKnownInstalls" => {
            let self_key = case["self"].as_object().map(|s| {
                format!(
                    "{}:{}",
                    s["runner"].as_str().unwrap(),
                    s["appName"].as_str().unwrap()
                )
            });
            let got = answer_of(collect_known_installs(&sources, self_key.as_deref()));
            if got != case["result"] {
                return Err(format!(
                    "{name}: the census answered {got}, the TypeScript {}",
                    case["result"]
                ));
            }
        }
        "titleForKnownKey" => {
            let titles = case["titles"].as_array().ok_or("no titles")?;
            for row in titles {
                let key = row["key"].as_str().ok_or("title row has no key")?;
                let got = title_for_known_key(&sources, key).map_or(Value::Null, Value::String);
                if got != row["title"] {
                    return Err(format!(
                        "{name}: the title of {key:?} is {got}, the TypeScript {}",
                        row["title"]
                    ));
                }
            }
        }
        other => return Err(format!("{name}: unknown fn {other:?}")),
    }
    Ok(())
}

#[test]
fn every_census_golden_replays() {
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(golden_dir().join("MANIFEST.json")).unwrap())
            .unwrap();
    let count = manifest["count"].as_u64().unwrap() as usize;
    let floor = manifest["floor"].as_u64().unwrap() as usize;
    assert!(
        floor >= CASE_FLOOR,
        "the MANIFEST floor {floor} is below the test's own {CASE_FLOOR}"
    );

    let mut names: Vec<String> = fs::read_dir(golden_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".json") && n != "MANIFEST.json")
        .collect();
    names.sort();

    let mut failures = Vec::new();
    let mut compared = 0usize;
    for file in &names {
        let name = file.trim_end_matches(".json");
        let case: Value =
            serde_json::from_str(&fs::read_to_string(golden_dir().join(file)).unwrap()).unwrap();
        assert_eq!(
            case["case"].as_str(),
            Some(name),
            "{file}: the case id is the file name"
        );
        if let Err(e) = replay(name, &case) {
            failures.push(e);
        }
        compared += 1;
    }
    assert!(
        failures.is_empty(),
        "census replay failures:\n{}",
        failures.join("\n")
    );
    assert_floor("census", compared, CASE_FLOOR);
    assert_eq!(compared, count, "the MANIFEST count");
}

/// The guard against a vacuous pass: a replay of a case that the census would answer differently fails.
#[test]
fn a_changed_answer_fails_the_replay() {
    let case = serde_json::json!({
        "case": "x", "fn": "collectKnownInstalls", "self": null,
        "sources": [{ "runner": "gog", "games": [{
            "app_name": "a", "is_installed": true, "install": { "install_path": "/g/a" }
        }] }],
        "result": [{ "key": "gog:a", "path": "/g/other" }]
    });
    assert!(replay("x", &case).is_err());
    let mut ok = case.clone();
    ok["result"][0]["path"] = Value::String("/g/a".into());
    assert!(replay("x", &ok).is_ok());
}
