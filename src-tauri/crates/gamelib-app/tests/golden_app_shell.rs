//! Holds the `golden/app_shell` family to its floor (98.4-02); 98.4-09 adds the replay.
//!
//! The goldens were recorded from the real TypeScript app-shell registration (`src/backend/testUtils/appShellOracle/`, deleted
//! with `appShellFlowRegistration.ts` in 98.4-09): the `frontendReady` handler (its repeating announce and its one-shot boot
//! work, the Snap warning, `--no-gui`, the Windows VC redist probe, the read-only stores notice) and the three replies
//! `getLoginBackground`, `getCurrentChangelog` and `getLatestReleases`. A case holds the facts the run read (`input`), every
//! call the run made in order (`effects`) and what it returned. Texts are recorded as keys, never catalogue wording. This file
//! loads the family and refuses a shrunken one: the case count is held by `APP_SHELL_CASE_FLOOR` here as well as by
//! `MANIFEST.json`, so a family cannot shrink by editing one file, and each group of cases has its own floor so one behaviour
//! cannot be deleted while the total stays up.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The fewest cases the family may hold, so deleting goldens (or lowering the JSON alone) cannot turn the replay vacuous.
const APP_SHELL_CASE_FLOOR: usize = 57;

/// The fewest cases each group of the family holds, by case-name prefix.
const GROUP_FLOORS: [(&str, usize); 7] = [
    ("frontend-ready-", 10),
    ("snap-", 6),
    ("no-gui-", 4),
    ("vc-", 14),
    ("login-background-", 15),
    ("changelog-", 5),
    ("releases-", 3),
];

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/app_shell")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every case of the family in `dir`: its name and its golden, sorted by name.
fn goldens(dir: &Path) -> Vec<(String, Value)> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "MANIFEST.json" && name != "deltas.json")
        .map(|name| name.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let golden = read_json(&dir.join(format!("{name}.json")));
            (name, golden)
        })
        .collect()
}

/// Why the family in `dir` is below its floors, or `Ok` when it holds them.
fn check_family(dir: &Path) -> Result<(), String> {
    let cases = goldens(dir);
    let manifest = read_json(&dir.join("MANIFEST.json"));
    if cases.len() < APP_SHELL_CASE_FLOOR {
        return Err(format!(
            "{} cases, below the floor of {APP_SHELL_CASE_FLOOR}",
            cases.len()
        ));
    }
    let count = manifest["count"].as_u64().unwrap() as usize;
    if count != cases.len() {
        return Err(format!(
            "MANIFEST count {count} but {} cases on disk",
            cases.len()
        ));
    }
    let floor = manifest["floor"].as_u64().unwrap() as usize;
    if floor < APP_SHELL_CASE_FLOOR {
        return Err(format!(
            "MANIFEST floor {floor} below {APP_SHELL_CASE_FLOOR}"
        ));
    }
    for (prefix, group_floor) in GROUP_FLOORS {
        let held = cases
            .iter()
            .filter(|(name, _)| name.starts_with(prefix))
            .count();
        if held < group_floor {
            return Err(format!("{prefix}: {held} cases, below {group_floor}"));
        }
    }
    for (name, golden) in &cases {
        if golden["case"] != name.as_str() {
            return Err(format!("{name}: the file names another case"));
        }
        for member in ["input", "effects", "returned"] {
            if golden.get(member).is_none() {
                return Err(format!("{name}: no `{member}`"));
            }
        }
    }
    Ok(())
}

/// A copy of the family under a fresh temp directory, for the planted-shrink tests.
fn copy_family(tag: &str) -> PathBuf {
    let copy = std::env::temp_dir().join(format!(
        "gamelib-app-golden-app-shell-{}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&copy);
    fs::create_dir_all(&copy).unwrap();
    for entry in fs::read_dir(family_dir()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), copy.join(entry.file_name())).unwrap();
    }
    copy
}

#[test]
fn the_family_holds_its_floor_of_cases() {
    check_family(&family_dir()).unwrap();
}

#[test]
fn a_planted_family_with_one_case_removed_fails() {
    let copy = copy_family("removed");
    fs::remove_file(copy.join("frontend-ready-first-call.json")).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_shrink_with_the_manifest_lowered_to_match_fails() {
    let copy = copy_family("lowered");
    fs::remove_file(copy.join("frontend-ready-first-call.json")).unwrap();
    let count = APP_SHELL_CASE_FLOOR - 1;
    fs::write(
        copy.join("MANIFEST.json"),
        format!("{{ \"count\": {count}, \"floor\": {count} }}\n"),
    )
    .unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("below the floor"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}

#[test]
fn a_planted_group_shrink_fails() {
    let copy = copy_family("group");
    // Swap one `frontend-ready-` case for a case of another name: the total holds, the group does not.
    let from = copy.join("frontend-ready-repeated-call.json");
    let to = copy.join("zz-extra.json");
    let mut golden = read_json(&from);
    golden["case"] = Value::String("zz-extra".to_string());
    fs::remove_file(&from).unwrap();
    fs::write(&to, golden.to_string()).unwrap();
    let error = check_family(&copy).unwrap_err();
    assert!(error.contains("frontend-ready-"), "{error}");
    fs::remove_dir_all(&copy).unwrap();
}
