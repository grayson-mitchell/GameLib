//! The bottled_facts family (96.3-05) replayed through the Rust bottle facts (`bottled::facts`, 96.3-02 and 96.3-06), held
//! to the TypeScript goldens `steamBridgeBottledFacts.oracle.test.ts` recorded from `bottle.ts` (`getBottleSteamappsDir`,
//! `isSteamBottleProvisioned`, `getSteamBottleSettings`).
//!
//! **What is replayed.** All of it: the family holds 23 cases and 24 steps (the second-read case reads twice), and the
//! replay holds every one ([`REPLAYED`], [`STEPS_TOTAL`], [`STEPS_REPLAYED`]): the eight `steamapps-dir-*` cases (both
//! Windows Steam roots and their precedence), the four `provisioned-*` cases and the eleven `settings-*` cases. The replay
//! fails when a recorded case is not in [`REPLAYED`], when a listed case is not recorded, when the family grew or shrank,
//! and when the steps replayed are not the steps recorded. [`DELTAS`] names the cases whose replay differs from the
//! recording and `bottled_facts/deltas.json` records why.
//!
//! **How a step is held.** The case's profile is a fresh fake HOME holding its seed files; the Steam bottle row, the global
//! settings and the CrossOver locator are the case's own seed. A `read` step runs one of the three facts and is held to:
//! - the output (`getBottleSteamappsDir`'s path, `isSteamBottleProvisioned`'s answer, `getSteamBottleSettings`'s settings
//!   object and sorted keys), member for member;
//! - the locator's calls (`crossoverCalls`): the `hintWineBins` it was asked with, in order;
//! - the Steam bottle row after the step (`bottleName`, `wineCrossoverBottle`, `wineVersion`, `provisioned`);
//! - no file written (`files.created` and `files.removed` are empty, and the profile's files are the files it started with).
//!
//! **The one delta (Pitfall 2).** The TypeScript `getSteamBottleSettings` PERSISTED a corrected CrossOver `wineVersion` on
//! READ (`storeWrites`, the open todo `2026-11-29-steam-uninstall-poll-tick-writes-wine-version-while-resolving-a-bottle-
//! root.md`). The Rust composes the settings without any write ([`gamelib_steambridge::bottled::facts::settings`] answers
//! the correction in `Composed::corrected_wine`), and the bottled Play writes it once, at launch. The replay holds that: the
//! row is untouched by the read, `corrected_wine` is exactly the value the recording wrote, and a recording with no write has
//! no correction. It then stores the correction as the Play does, so the row after the step, and a second read of the same
//! row, are the recording's. The four cases whose recording wrote are the [`DELTAS`].
//!
//! **Seam translations (not behaviour deltas).**
//! - JSON has no `undefined`: the TypeScript settings object of a bottle with no engine at all carries a `wineVersion` key
//!   with an undefined value, which its recorded `keys` list but its recorded settings omit. The Rust object has no such
//!   key, and its keys are the recorded keys that have a value.
//! - The TypeScript locator checked `<binDir>/wine` on disk through the shell; the replay's locator does the same over the
//!   fake HOME and answers the engine the TypeScript built from it (`CrossOver (Steam bottle runtime)`).
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod bottled_ports;
mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use bottled_ports::{Global, Row};
use common::{load_family, report, Case, FakeHome, Step};
use gamelib_steambridge::bottled::facts;
use gamelib_steambridge::bottled::{BottleConfig, CrossoverLocator};
use gamelib_steaminstall::bridge_facts::bottle_steamapps_dir;
use serde_json::{json, Value};

const FAMILY: &str = "bottled_facts";

/// The floor the test itself carries: the recorder's own case floor, so lowering `MANIFEST.json` alone cannot weaken it.
const BOTTLED_FACTS_FLOOR: usize = 23;

/// The cases this file replays: every recorded case.
const REPLAYED: &[&str] = &[
    "provisioned-follows-the-stored-bottle-name",
    "provisioned-stored-name-without-its-conf-is-false",
    "provisioned-with-cxbottle-conf",
    "provisioned-without-cxbottle-conf",
    "settings-bottle-name-key-is-not-the-wine-crossover-bottle-key",
    "settings-default-bottle-name-when-none-is-stored",
    "settings-global-has-no-wine-version-and-nothing-locatable",
    "settings-located-dir-without-a-wine-binary-keeps-the-candidate",
    "settings-no-stored-engine-global-crossover-is-written",
    "settings-no-stored-engine-global-wine-is-corrected-and-written",
    "settings-nothing-locatable-keeps-the-candidate",
    "settings-second-read-after-the-correction-writes-nothing",
    "settings-stored-crossover-engine-is-kept",
    "settings-stored-non-crossover-engine-is-corrected-and-written",
    "settings-stored-wine-crossover-bottle-name-is-used",
    "steamapps-dir-default-when-nothing-exists",
    "steamapps-dir-for-a-named-bottle",
    "steamapps-dir-program-files-exe-beats-an-x86-directory",
    "steamapps-dir-program-files-when-only-its-directory-exists",
    "steamapps-dir-program-files-when-only-its-steam-exe-exists",
    "steamapps-dir-x86-when-its-steam-exe-exists",
    "steamapps-dir-x86-when-only-both-directories-exist",
    "steamapps-dir-x86-wins-when-both-steam-exes-exist",
];

/// The steps the recording holds for [`REPLAYED`].
const STEPS_TOTAL: usize = 24;

/// The steps replayed: every one.
const STEPS_REPLAYED: usize = 24;

/// The cases replayed as a documented delta from the recording (`bottled_facts/deltas.json`): the four whose TypeScript read
/// persisted a corrected `wineVersion`.
const DELTAS: [&str; 4] = [
    "settings-no-stored-engine-global-crossover-is-written",
    "settings-no-stored-engine-global-wine-is-corrected-and-written",
    "settings-second-read-after-the-correction-writes-nothing",
    "settings-stored-non-crossover-engine-is-corrected-and-written",
];

/// The Steam store document the recorded TypeScript write created when the row had none (`<HOME>`-relative spelling).
const STORE_DOCUMENT: &str = "<HOME>/Library/Application Support/GameLib/steam_store/config.json";

/// The label the TypeScript gave the engine it built from the located CrossOver.
const CROSSOVER_LABEL: &str = "CrossOver (Steam bottle runtime)";

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The scripted CrossOver locator: the case's `binDir`, and the engine the TypeScript built when `<binDir>/wine` exists on
/// disk. Records every call's hints.
struct Locator {
    bin_dir: Option<String>,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Locator {
    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.calls))
            .into_iter()
            .map(|hints| json!({ "hintWineBins": hints }))
            .collect()
    }
}

impl CrossoverLocator for Locator {
    fn wine(&self, hints: &[String]) -> Option<Value> {
        locked(&self.calls).push(hints.to_vec());
        let bin_dir = self.bin_dir.as_deref()?;
        let wine = Path::new(bin_dir).join("wine");
        if !wine.exists() {
            return None;
        }
        Some(json!({
            "bin": wine.to_string_lossy(),
            "name": CROSSOVER_LABEL,
            "type": "crossover",
            "wineserver": Path::new(bin_dir).join("wineserver").to_string_lossy(),
        }))
    }
}

/// What one case's replay is made of.
struct Rig {
    home: FakeHome,
    row: Arc<Row>,
    global: Global,
    locator: Arc<Locator>,
    /// The files the profile starts with.
    files: BTreeSet<String>,
}

/// Every file under `root`, as a sorted set of `<root>`-relative paths.
fn files_under(root: &Path) -> BTreeSet<String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeSet<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else if let Ok(rel) = path.strip_prefix(base) {
                out.insert(rel.to_string_lossy().into_owned());
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

impl Rig {
    fn new(case: &Case) -> Rig {
        let home = FakeHome::for_case(case);
        let stores = case.seed_stores();
        let row_seed: Vec<(String, Value)> = stores
            .get("steam_bottle_config")
            .and_then(Value::as_object)
            .map(|o| o.iter().map(|(k, v)| (k.clone(), home.expand(v))).collect())
            .unwrap_or_default();
        let locator_seed = stores
            .get("scripted_crossover_locator")
            .cloned()
            .unwrap_or(Value::Null);
        let bin_dir = locator_seed["binDir"]
            .as_str()
            .map(|dir| home.expand_text(dir));
        let files = files_under(home.path());
        Rig {
            row: Row::new(row_seed),
            global: Global(home.expand(case.seed_config().unwrap_or(&Value::Null))),
            locator: Arc::new(Locator {
                bin_dir,
                calls: Mutex::new(Vec::new()),
            }),
            files,
            home,
        }
    }
}

/// The recorded keys that have a value in the recorded settings (the module doc's `undefined` translation), and whether
/// the others were only `wineVersion`.
fn keys_with_a_value(output: &Value) -> (Vec<String>, bool) {
    let settings = &output["settings"];
    let mut kept = Vec::new();
    let mut only_wine_version_dropped = true;
    for key in output["keys"].as_array().into_iter().flatten() {
        let Some(key) = key.as_str() else { continue };
        if settings.get(key).is_some() {
            kept.push(key.to_string());
        } else if key != "wineVersion" {
            only_wine_version_dropped = false;
        }
    }
    (kept, only_wine_version_dropped)
}

/// One step: runs the recorded fact through the Rust and answers every difference.
fn replay_step(case: &str, index: usize, step: &Step, rig: &Rig) -> Vec<String> {
    let at = format!("{case} step {index} ({})", step.op());
    let mut found: Vec<String> = Vec::new();
    let input = step.input();
    let recorded = step.result();
    let delta = DELTAS.iter().any(|name| id_of(name) == case);
    let mut correction: Option<Value> = None;
    let sets_before = rig.row.sets().len();

    let output = match input["fn"].as_str() {
        Some("getBottleSteamappsDir") => {
            let name = input["bottleName"].as_str().unwrap_or_default();
            json!(bottle_steamapps_dir(rig.home.path(), name).to_string_lossy())
        }
        Some("isSteamBottleProvisioned") => json!(facts::is_provisioned(
            rig.home.path(),
            &facts::steam_bottle_name(&*rig.row)
        )),
        Some("getSteamBottleSettings") => {
            let composed = facts::settings(&rig.global, &*rig.row, &*rig.locator);
            correction = composed.corrected_wine.clone();
            let Value::Object(settings) = composed.settings else {
                found.push(format!("{at}: the settings are not an object"));
                return found;
            };
            let mut keys: Vec<String> = settings.keys().cloned().collect();
            keys.sort();
            let (recorded_keys, only_wine_version) = keys_with_a_value(&recorded["output"]);
            if keys != recorded_keys || !only_wine_version {
                found.push(format!(
                    "{at}: the settings keys are {keys:?}, the recording holds {recorded_keys:?}"
                ));
            }
            json!({ "settings": Value::Object(settings), "keys": recorded["output"]["keys"] })
        }
        other => {
            found.push(format!("{at}: a fact this replay does not know: {other:?}"));
            return found;
        }
    };
    let output = rig.home.normalise(&output);
    if output != recorded["output"] {
        found.push(format!(
            "{at}: the output is {output}, the recording holds {}",
            recorded["output"]
        ));
    }

    // The locator's calls.
    let calls = Value::Array(
        rig.locator
            .take()
            .iter()
            .map(|call| rig.home.normalise(call))
            .collect(),
    );
    if calls != recorded["crossoverCalls"] {
        found.push(format!(
            "{at}: the locator was asked {calls}, the recording holds {}",
            recorded["crossoverCalls"]
        ));
    }

    // The write (Pitfall 2): the read wrote nothing. The recording's write is the correction the Rust hands back, and the Play
    // stores it (here, between the reads); a recording with no write has no correction.
    if rig.row.sets().len() != sets_before {
        found.push(format!(
            "{at}: the read wrote {:?} to the Steam bottle row",
            &rig.row.sets()[sets_before..]
        ));
    }
    let writes = recorded["storeWrites"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let want = match writes.as_slice() {
        [] => None,
        [write] if write["key"] == "wineVersion" => Some(write["value"].clone()),
        other => {
            found.push(format!(
                "{at}: a recorded write this replay does not know: {other:?}"
            ));
            None
        }
    };
    let held = correction.as_ref().map(|wine| rig.home.normalise(wine));
    if held != want {
        found.push(format!(
            "{at}: the correction is {held:?}, the recording wrote {want:?}"
        ));
    }
    if want.is_some() && !delta {
        found.push(format!(
            "{at}: a recorded write in a case that is not a documented delta"
        ));
    }
    if let Some(wine) = correction {
        // What the bottled Play does with it.
        let _ = rig.row.set("wineVersion", wine);
    }

    // The row after the step.
    for key in [
        "bottleName",
        "wineCrossoverBottle",
        "wineVersion",
        "provisioned",
    ] {
        let held = rig.home.normalise(&rig.row.get(key).unwrap_or(Value::Null));
        if held != recorded["row"][key] {
            found.push(format!(
                "{at}: the Steam bottle row's {key} is {held}, the recording holds {}",
                recorded["row"][key]
            ));
        }
    }
    // The profile's files.
    // The recorded write created the Steam store's own document when the row had none (the delta's persistence); nothing
    // else was written or removed.
    let created = step.files_created();
    let store_file = json!(STORE_DOCUMENT);
    let store_only = created.iter().all(|file| *file == store_file);
    if !step.files_removed().is_empty() || !store_only || (!created.is_empty() && want.is_none()) {
        found.push(format!(
            "{at}: the recording wrote or removed a file beyond the store document its write created"
        ));
    }
    if files_under(rig.home.path()) != rig.files {
        found.push(format!("{at}: the read changed the profile's files"));
    }
    found
}

/// Replays one case. `Ok` carries the ops replayed.
fn replay_case(case: &Case) -> Result<Vec<String>, Vec<String>> {
    let rig = Rig::new(case);
    let mut ops = Vec::new();
    let mut found = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        found.extend(replay_step(&case.id, index, step, &rig));
        ops.push(step.op().to_string());
    }
    if found.is_empty() {
        Ok(ops)
    } else {
        Err(found)
    }
}

/// What is wrong with the listing of the replayed cases against the recorded ones: a recorded case that is not listed, a
/// listed case that is not recorded, a case listed twice.
fn listing_problems(recorded: &BTreeSet<String>, listed: &[&str]) -> Vec<String> {
    let listed_ids: BTreeSet<String> = listed.iter().map(|n| id_of(n)).collect();
    let mut problems = Vec::new();
    if listed_ids.len() != listed.len() {
        problems.push("REPLAYED names a case twice".to_string());
    }
    for id in recorded.difference(&listed_ids) {
        problems.push(format!("recorded case not in REPLAYED: {id}"));
    }
    for id in listed_ids.difference(recorded) {
        problems.push(format!("listed case the family does not record: {id}"));
    }
    problems
}

#[test]
fn every_recorded_case_is_replayed() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_facts family loads");
    assert!(
        cases.len() >= BOTTLED_FACTS_FLOOR && manifest.floor >= BOTTLED_FACTS_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {BOTTLED_FACTS_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    let problems = listing_problems(&ids, REPLAYED);
    assert!(problems.is_empty(), "{problems:?}");

    // The recording did not grow or shrink: the steps of the cases.
    let steps: usize = cases.iter().map(|c| c.steps().len()).sum();
    assert_eq!(steps, STEPS_TOTAL, "the recorded steps");
}

#[test]
fn the_bottled_facts_goldens_replay_through_the_rust_facts() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_facts family loads");
    let mut failures: Vec<String> = Vec::new();
    let mut cases_replayed = 0;
    let mut steps = 0;
    for case in &cases {
        cases_replayed += 1;
        match replay_case(case) {
            Ok(ops) => steps += ops.len(),
            Err(found) => failures.extend(found),
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    assert_eq!(
        cases_replayed,
        REPLAYED.len(),
        "every listed case was found"
    );
    assert_eq!(steps, STEPS_REPLAYED, "replayed steps");
    assert_eq!(
        steps, STEPS_TOTAL,
        "every recorded step of every case replays: none is skipped"
    );
    report(FAMILY, cases_replayed, manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {cases_replayed} of {} cases ({steps} steps)",
        cases.len()
    ));
}

/// The documented deltas are exactly the cases whose recording wrote: no more, no fewer.
#[test]
fn the_cases_whose_recording_wrote_are_exactly_the_documented_deltas() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let mut wrote: Vec<String> = cases
        .iter()
        .filter(|case| {
            case.steps().iter().any(|step| {
                step.result()["storeWrites"]
                    .as_array()
                    .is_some_and(|w| !w.is_empty())
            })
        })
        .map(|case| case.id.clone())
        .collect();
    wrote.sort_unstable();
    let mut table: Vec<String> = DELTAS.iter().map(|n| id_of(n)).collect();
    table.sort_unstable();
    assert_eq!(wrote, table);
}

/// The replay can fail: one step of a case, with its recording tampered with, is reported naming the case.
fn tampered(name: &str, edit: impl FnOnce(&mut Value)) -> Vec<String> {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let id = id_of(name);
    let mut case = cases
        .into_iter()
        .find(|c| c.id == id)
        .expect("the case is recorded");
    edit(&mut case.value);
    replay_case(&case).expect_err("a tampered recording must fail the replay")
}

#[test]
fn a_tampered_output_correction_locator_call_or_row_fails_the_replay_naming_the_case() {
    const CORRECTED: &str = "settings-stored-non-crossover-engine-is-corrected-and-written";
    // A bottle name the facts do not compose.
    let name = tampered("settings-stored-wine-crossover-bottle-name-is-used", |v| {
        v["steps"][0]["result"]["output"]["settings"]["wineCrossoverBottle"] = json!("Other");
    });
    assert!(
        name.iter().all(|m| m.contains("settings-stored-wine")),
        "{name:?}"
    );
    assert!(name.iter().any(|m| m.contains("the output is")), "{name:?}");
    // A write the recording never made: the Rust has no correction to match it.
    let write = tampered("settings-stored-crossover-engine-is-kept", |v| {
        v["steps"][0]["result"]["storeWrites"] =
            json!([{ "key": "wineVersion", "value": { "type": "crossover" } }]);
    });
    assert!(
        write.iter().any(|m| m.contains("the correction is")),
        "{write:?}"
    );
    // A correction that is not the engine the recording wrote.
    let engine = tampered(CORRECTED, |v| {
        v["steps"][0]["result"]["storeWrites"][0]["value"]["name"] = json!("Another engine");
    });
    assert!(
        engine.iter().any(|m| m.contains("the correction is")),
        "{engine:?}"
    );
    // A locator call the Rust does not make.
    let call = tampered(CORRECTED, |v| {
        v["steps"][0]["result"]["crossoverCalls"] = json!([]);
    });
    assert!(
        call.iter().any(|m| m.contains("the locator was asked")),
        "{call:?}"
    );
    // A row the read must not leave behind.
    let row = tampered(CORRECTED, |v| {
        v["steps"][0]["result"]["row"]["provisioned"] = json!(true);
    });
    assert!(
        row.iter()
            .any(|m| m.contains("the Steam bottle row's provisioned")),
        "{row:?}"
    );
    // A steamapps root the Rust does not pick.
    let root = tampered("steamapps-dir-x86-when-its-steam-exe-exists", |v| {
        v["steps"][0]["result"]["output"] =
            json!("<HOME>/Library/Application Support/CrossOver/Bottles/GameLibSteam/drive_c/Program Files/Steam/steamapps");
    });
    assert!(root.iter().any(|m| m.contains("the output is")), "{root:?}");
    // A provisioned answer the Rust does not give.
    let provisioned = tampered("provisioned-with-cxbottle-conf", |v| {
        v["steps"][0]["result"]["output"] = json!(false);
    });
    assert!(
        provisioned.iter().any(|m| m.contains("the output is")),
        "{provisioned:?}"
    );
}

/// A recorded case missing from [`REPLAYED`], or a listed one that is not recorded, fails the listing check.
#[test]
fn a_recorded_case_that_is_not_listed_is_not_silently_skipped() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    assert!(listing_problems(&ids, REPLAYED).is_empty());
    // Dropping any one entry would leave its case unlisted.
    for (index, name) in REPLAYED.iter().enumerate() {
        let mut without: Vec<&str> = REPLAYED.to_vec();
        without.remove(index);
        let problems = listing_problems(&ids, &without);
        assert!(
            problems.iter().any(|p| p.contains(&id_of(name))),
            "{name} is the only listing of its case: {problems:?}"
        );
    }
    // A listed case the family does not record, and a case listed twice.
    let mut extra: Vec<&str> = REPLAYED.to_vec();
    extra.push("a-case-nobody-recorded");
    assert!(!listing_problems(&ids, &extra).is_empty());
    let mut twice: Vec<&str> = REPLAYED.to_vec();
    twice.push(REPLAYED[0]);
    assert!(!listing_problems(&ids, &twice).is_empty());
}

/// `bottled_facts/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_bottled_facts_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join(FAMILY)
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("bottled_facts/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table: Vec<String> = DELTAS.iter().map(|n| id_of(n)).collect();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 80),
            "{case}: a delta carries its reason"
        );
    }
}
