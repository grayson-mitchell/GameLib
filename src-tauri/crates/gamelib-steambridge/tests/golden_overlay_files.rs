//! The `overlay_files` family (97.2-02) replayed through `gamelib_steambridge::overlay::{inputs, wine_log}`: the overlay's
//! file effects, held to the goldens `steamBridgeOverlayFiles.oracle.test.ts` recorded from `checkOverlayInputs`
//! (`overlayLaunch.ts`) and `openOverlayWineLog` (`overlayWineLog.ts`).
//!
//! **What a recorded step is.** One call over a fresh slot of a fake HOME (`<HOME>/overlay-files/s<step index>`), seeded
//! from the step's `input.seed` the way `steamBridgeOracle/overlayRig.ts` seeds it (the layout is a contract with the
//! rig, spelled out there). After the call the slot's tree manifest (`common::tree::tree_manifest`) must equal the
//! recording's `tree`.
//! - `check_overlay_inputs`: `input.seed` is `{ loader, renderer, shim }` (each `file`, `dir`, `missing`, `symlink-to-file`
//!   or `symlink-dangling`); the answer is `{ status: 'ok' }` or `{ status: 'error', step, cause }`.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **Deltas** (`overlay_files/deltas.json`, [`DELTAS`]): where the Rust differs from a recording on purpose, the case is
//! named here and in the file with its reason. A delta is never a re-record.
//!
//! **The two-profile rule.** This is the isolated half: every tree is seeded in a fresh temp directory, nothing reads the
//! operator's profile. The read-only real-profile arm of the input checks is `real_crossover.rs`.

#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_steambridge::overlay::inputs::check_overlay_inputs;
use serde_json::{json, Value};

const FAMILY: &str = "overlay_files";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const OVERLAY_FILES_FLOOR: usize = 1;

/// The cases the Rust differs from on purpose, with the kind of difference (see `deltas.json`).
const DELTAS: [(&str, &str); 0] = [];

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("member `{key}` is not text"))
}

/// `<slot>/<name>` of the seed: a file, a directory, nothing, a link to `<slot>/real/<name>`, or a link to nothing.
fn seed_name(slot: &Path, dir: &Path, name: &str, kind: &str) -> Result<(), String> {
    let at = dir.join(name);
    match kind {
        "missing" => {}
        "file" => fs::write(&at, format!("{name}\n")).map_err(|e| e.to_string())?,
        "dir" => fs::create_dir(&at).map_err(|e| e.to_string())?,
        "symlink-to-file" => {
            let real = slot.join("real");
            fs::create_dir_all(&real).map_err(|e| e.to_string())?;
            fs::write(real.join(name), format!("{name}\n")).map_err(|e| e.to_string())?;
            symlink(real.join(name), &at).map_err(|e| e.to_string())?;
        }
        "symlink-dangling" => {
            symlink(slot.join("nowhere").join(name), &at).map_err(|e| e.to_string())?;
        }
        other => return Err(format!("seed kind `{other}` is not one this replay knows")),
    }
    Ok(())
}

/// `<slot>` for step `index` of a case, made.
fn slot_dir(home: &FakeHome, index: usize) -> PathBuf {
    let slot = home.path().join("overlay-files").join(format!("s{index}"));
    fs::create_dir_all(&slot).expect("make a slot");
    slot
}

fn differs(here: &str, what: &str, found: &Value, recorded: &Value) -> Vec<String> {
    if found == recorded {
        Vec::new()
    } else {
        vec![format!(
            "{here}: {what}: the Rust answers {found}, the recording holds {recorded}"
        )]
    }
}

/// The recorded tree against the slot's tree now.
fn differs_tree(here: &str, slot: &Path, step: &Step) -> Vec<String> {
    match step.tree() {
        None => vec![format!("{here}: the step records no tree")],
        Some(want) => differs(here, "the tree", &common::tree::tree_manifest(slot), want),
    }
}

fn replay_inputs(
    here: &str,
    home: &FakeHome,
    index: usize,
    step: &Step,
) -> Result<Vec<String>, String> {
    let seed = &step.input()["seed"];
    let slot = slot_dir(home, index);
    let steam_dir = slot.join("steam-dir");
    let shim_dir = slot.join("shim");
    fs::create_dir_all(&steam_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&shim_dir).map_err(|e| e.to_string())?;
    seed_name(
        &slot,
        &steam_dir,
        "steamloader.dylib",
        text(seed, "loader")?,
    )?;
    seed_name(
        &slot,
        &steam_dir,
        "gameoverlayrenderer.dylib",
        text(seed, "renderer")?,
    )?;
    seed_name(&slot, &shim_dir, "overlay_shim.dylib", text(seed, "shim")?)?;
    let found = match check_overlay_inputs(&shim_dir.join("overlay_shim.dylib"), &steam_dir) {
        Ok(()) => json!({ "status": "ok" }),
        Err(e) => json!({ "status": "error", "step": e.step.as_str(), "cause": e.cause }),
    };
    let mut problems = differs(here, "the answer", &found, step.result());
    problems.extend(differs_tree(here, &slot, step));
    Ok(problems)
}

/// One step's differences from the recording (none when it replays).
fn replay_step(case: &Case, home: &FakeHome, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{} step {index} ({})", case.id, step.op());
    let outcome = match step.op() {
        "check_overlay_inputs" => replay_inputs(&here, home, index, step),
        other => Err(format!("op `{other}` is not one this replay knows")),
    };
    match outcome {
        Ok(problems) => problems,
        Err(why) => vec![format!("{here}: {why}")],
    }
}

/// A case's differences from its recording, naming the case.
fn replay_case(case: &Case) -> Result<usize, Vec<String>> {
    let steps = case.steps();
    let mut problems = Vec::new();
    if steps.is_empty() {
        problems.push(format!("{}: the case records no step", case.id));
    }
    let home = FakeHome::new();
    for (index, step) in steps.iter().enumerate() {
        problems.extend(replay_step(case, &home, index, step));
    }
    if problems.is_empty() {
        Ok(steps.len())
    } else {
        Err(problems)
    }
}

#[test]
fn the_overlay_files_goldens_replay_through_the_rust_overlay_file_effects() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the overlay_files family loads");
    assert!(
        cases.len() >= OVERLAY_FILES_FLOOR && manifest.floor >= OVERLAY_FILES_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {OVERLAY_FILES_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut failures: Vec<String> = Vec::new();
    let mut steps = 0;
    for case in &cases {
        match replay_case(case) {
            Ok(n) => steps += n,
            Err(found) => failures.extend(found),
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    report(FAMILY, cases.len(), manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {} of {} cases ({steps} steps)",
        cases.len(),
        cases.len()
    ));
}

/// The replay can fail (82 D-05): a recording with one result tampered with is reported naming the case.
#[test]
fn a_tampered_recording_fails_the_replay_naming_the_case() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.value["steps"][0]["op"] == "check_overlay_inputs")
        .expect("a recorded input check");
    case.value["steps"][0]["result"] = json!({ "status": "error", "step": "shim", "cause": "x" });
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// A tampered tree is a failure too: the manifest is compared, not only the answer.
#[test]
fn a_tampered_tree_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases.into_iter().next().expect("a recorded case");
    case.value["steps"][0]["tree"] = json!([]);
    let problems = replay_case(&case).expect_err("a tampered tree must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("the tree")),
        "{problems:?}"
    );
}

/// An op the replay does not know is a failure, not a skip.
#[test]
fn an_unknown_op_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases.into_iter().next().expect("a recorded case");
    case.value["steps"][0]["op"] = json!("something_else");
    let problems = replay_case(&case).expect_err("an unknown op must fail the replay");
    assert!(problems
        .iter()
        .any(|m| m.contains("not one this replay knows")));
}

/// `deltas.json` (absent when there is none) names exactly the cases [`DELTAS`] differs on.
#[test]
fn deltas_json_names_exactly_the_documented_deltas() {
    let path = golden_root().join(FAMILY).join("deltas.json");
    let named: BTreeSet<String> = match fs::read_to_string(&path) {
        Ok(text) => {
            let v: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
            let map = v.as_object().expect("deltas.json is an object");
            for (id, reason) in map {
                assert!(
                    reason.as_str().is_some_and(|r| !r.trim().is_empty()),
                    "delta {id} has no reason"
                );
            }
            map.keys().cloned().collect()
        }
        Err(_) => BTreeSet::new(),
    };
    let table: BTreeSet<String> = DELTAS.iter().map(|(id, _)| (*id).to_string()).collect();
    assert_eq!(named, table, "deltas.json and DELTAS name different cases");
}
