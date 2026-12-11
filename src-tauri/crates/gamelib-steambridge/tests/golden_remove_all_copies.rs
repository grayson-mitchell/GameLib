//! The remove_all_copies family (96.3-10) replayed through `ops::dispatch("steambridge_remove_all_copies", ...)`
//! (96.3-12): the remove-all-copies sweep, from the enumeration to the owner's one closing observe. The TypeScript
//! (`removeAllSteamInstallCopies` over `removeSteamInstallCopy`) is the oracle; every Rust call is held to it.
//!
//! The unit is the STEP (a case holds one step, except `sweep-non-numeric-refused`, which holds three). The op's
//! arguments are derived from the recording, never typed: `appName` from the step's input, the poll `roots` from
//! the recorded enumeration, `removal` from the recorded safety pre-check (the known installs, this game's key and
//! the protected roots) and the recorded engine removal (the protected names), `bridgeAuthoritative` from the
//! recorded observe. A step with none of those (an enumeration that fails, a refused `appName`) sends fixed valid
//! facts it never reaches.
//!
//! A step is held to the recording on two things: the ordered Rust calls (`Scripted::take`, then `finish()` for a
//! recorded call the Rust never made) and the answer, which is the recorded `{ removed, refused, error? }`. The
//! sweep sends no frame and publishes no event, so any a recording held would fail `finish()`.
//!
//! A step whose `appName` is not a string never reaches Rust: the TypeScript handler answers it (`invalid appId`)
//! before the call, so the replay holds only that the op itself refuses such a payload as `bad-args` and makes no
//! call.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::{
    build_ctx, build_install_ctx, build_maintenance_ctx, load_family, load_family_in, report, Case,
    FakeHome, Manifest, Scripted, Step,
};
use gamelib_steambridge::maintenance::remove_all::RemoveAllCopiesArgs;
use gamelib_steambridge::{install, maintenance, ops};
use serde_json::{json, Value};

const OP: &str = "steambridge_remove_all_copies";

/// The floor the test itself carries: the case floor the recorder held when the goldens were frozen (96.3-10), so
/// lowering `MANIFEST.json` alone cannot weaken it.
const REMOVE_ALL_FLOOR: usize = 13;

/// The recorded cases this replay holds. Closed: a case on disk that is in neither list fails.
const REPLAYED: &[&str] = &["remove_all_copies--sweep-native-only"];

/// The recorded cases a later task of 96.3-12 replays. Named, never skipped silently.
const NOT_YET: &[&str] = &[
    "remove_all_copies--sweep-bridge-bottle-left-in-place",
    "remove_all_copies--sweep-bridge-bottle-removal-rejects",
    "remove_all_copies--sweep-copy-absent-counts-neither",
    "remove_all_copies--sweep-enumerate-fails",
    "remove_all_copies--sweep-native-bottle-and-bridge",
    "remove_all_copies--sweep-non-numeric-refused",
    "remove_all_copies--sweep-nothing-installed",
    "remove_all_copies--sweep-observe-rejects-sweep-failed",
    "remove_all_copies--sweep-one-root-refused-others-removed",
    "remove_all_copies--sweep-one-root-throws-counts-refused",
    "remove_all_copies--sweep-rust-refuses-one-root",
    "remove_all_copies--sweep-shared-manifest-only",
];

/// The cases whose Rust answer is documented as different from the recording, each with its reason in
/// `remove_all_copies/deltas.json`. None: the sweep answers exactly what the TypeScript recorded.
const DELTAS: [&str; 0] = [];

/// Serialises the replays: the install and maintenance contexts are process-wide slots.
static SLOTS: Mutex<()> = Mutex::new(());

fn channel(entry: &Value) -> &str {
    entry["channel"].as_str().unwrap_or_default()
}

fn first_call(step: &Step, name: &str) -> Option<Value> {
    step.rust().into_iter().find(|e| channel(e) == name)
}

/// The op's argument object, built from the recording.
fn op_args(home: &FakeHome, step: &Step) -> Value {
    let app = step.input()["appName"].clone();
    let app_text = app.as_str().unwrap_or_default().to_string();
    let roots = match first_call(step, "steampoll_acf_enumerate_copies") {
        Some(call) => home.expand(&call["args"][0]["roots"]),
        None => json!({ "steamRoot": format!("{}/Steam", home.text()) }),
    };
    let removal = match first_call(step, "safety_check_removal") {
        Some(call) => {
            let recorded = home.expand(&call["args"][0]);
            let names = match first_call(step, "engine_bottle_remove_bridge") {
                Some(engine) => engine["args"][0]["protectedNames"].clone(),
                None => json!([]),
            };
            json!({
                "knownInstalls": recorded["knownInstalls"],
                "selfKey": recorded["selfKey"],
                "protectedRoots": recorded["protectedRoots"],
                "protectedNames": names,
            })
        }
        None => json!({
            "knownInstalls": null,
            "selfKey": format!("steam:{app_text}"),
            "protectedRoots": [home.text()],
            "protectedNames": [],
        }),
    };
    let bridge_authoritative = first_call(step, "steamlib_uninstall_observe")
        .map(|call| call["args"][0]["bridgeAuthoritative"].clone())
        .unwrap_or(json!(false));
    json!({
        "appName": app,
        "removal": removal,
        "observe": { "roots": roots, "bridgeAuthoritative": bridge_authoritative },
    })
}

/// Replays one step through the op against its recording.
fn replay_step(case: &Case, step: &Step, home: &FakeHome, scripted: &Arc<Scripted>) {
    let id = &case.id;
    scripted.begin(step);
    let args = op_args(home, step);
    let answer = {
        let _slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
        install::install_for_test(Arc::new(build_install_ctx(scripted, home)));
        maintenance::install_for_test(Arc::new(build_maintenance_ctx(scripted, home)));
        let bridge = build_ctx(scripted, home);
        let answer = ops::dispatch(OP, Some(&bridge), &[args]);
        install::reset_for_test();
        maintenance::reset_for_test();
        answer
    };
    if !step.input()["appName"].is_string() {
        assert_eq!(
            answer,
            Err(format!("{OP}:bad-args")),
            "{id}: a payload whose appName is not a string is refused by the op's strict decode"
        );
    } else {
        let answer = answer.unwrap_or_else(|e| panic!("{id}: the op answered an error word: {e}"));
        assert_eq!(
            answer,
            step.result()["result"],
            "{id}: the answer is the recorded tally"
        );
    }
    if let Err(problems) = scripted.finish() {
        panic!("{id}:\n  {}", problems.join("\n  "));
    }
}

/// Replays one case: every step, over one set of scripted ports.
fn replay(case: &Case) {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    for step in case.steps() {
        assert_eq!(step.op(), "sweep", "{}: a sweep step", case.id);
        replay_step(case, &step, &home, &scripted);
    }
}

/// The manifest count and floor, and the closed REPLAYED/NOT_YET partition of what is on disk.
fn replay_all(cases: &[Case], manifest: Manifest) -> usize {
    assert!(
        manifest.count >= REMOVE_ALL_FLOOR && manifest.floor >= REMOVE_ALL_FLOOR,
        "the manifest ({} cases, floor {}) is below the test's floor {REMOVE_ALL_FLOOR}",
        manifest.count,
        manifest.floor
    );
    assert_eq!(cases.len(), manifest.count);
    let mut replayed = 0usize;
    for case in cases {
        let held = REPLAYED.contains(&case.id.as_str());
        let later = NOT_YET.contains(&case.id.as_str());
        assert!(
            held != later,
            "{}: a recorded case is in exactly one of REPLAYED and NOT_YET",
            case.id
        );
        if held {
            replay(case);
            replayed += 1;
        }
    }
    assert_eq!(replayed, REPLAYED.len(), "every REPLAYED case is on disk");
    assert_eq!(
        replayed + NOT_YET.len(),
        manifest.count,
        "REPLAYED and NOT_YET name every recorded case"
    );
    replayed
}

#[test]
fn every_replayed_case_matches_the_recording() {
    let (cases, manifest) =
        load_family("remove_all_copies").expect("the remove_all_copies family loads");
    let replayed = replay_all(&cases, manifest);
    report("remove_all_copies", replayed, REPLAYED.len());
}

#[test]
fn an_empty_family_or_a_lowered_floor_fails() {
    let empty = tempfile::tempdir().unwrap();
    let family = empty.path().join("remove_all_copies");
    fs::create_dir_all(&family).unwrap();
    // A manifest that lets an empty family through the loader still fails the replay's own floor.
    fs::write(
        family.join("MANIFEST.json"),
        r#"{ "count": 0, "floor": 0 }"#,
    )
    .unwrap();
    let (cases, manifest) = load_family_in(empty.path(), "remove_all_copies").expect("loads empty");
    assert!(cases.is_empty());
    let outcome = std::panic::catch_unwind(|| replay_all(&cases, manifest));
    assert!(outcome.is_err(), "an empty family must not pass");
    // And a missing family is an explicit error, never an empty list.
    let nowhere = tempfile::tempdir().unwrap();
    assert!(load_family_in(nowhere.path(), "remove_all_copies").is_err());
    // A manifest below its own floor does not load.
    fs::write(
        family.join("MANIFEST.json"),
        r#"{ "count": 0, "floor": 13 }"#,
    )
    .unwrap();
    assert!(load_family_in(empty.path(), "remove_all_copies").is_err());
}

/// A recording the replay would otherwise pass vacuously: a changed recorded tally fails the replay.
#[test]
fn a_tampered_recorded_tally_fails_its_replay() {
    let (cases, _) = load_family("remove_all_copies").expect("the remove_all_copies family loads");
    let case = cases
        .iter()
        .find(|c| c.id == "remove_all_copies--sweep-native-only")
        .expect("the tracer case is recorded");
    let mut tampered = case.clone();
    tampered.value["steps"][0]["result"]["result"]["removed"] = json!(2);
    let outcome = std::panic::catch_unwind(|| replay(&tampered));
    assert!(outcome.is_err(), "a tampered tally must fail the replay");
}

/// `remove_all_copies/deltas.json` names exactly the cases [`DELTAS`] replays differently (none), each with a reason.
#[test]
fn the_documented_sweep_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden/remove_all_copies/deltas.json");
    let text = fs::read_to_string(&path).expect("remove_all_copies/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table, "deltas.json names exactly the DELTAS cases");
    for (case, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| !r.is_empty()),
            "{case}: a delta carries its reason"
        );
    }
}

/// The only channels the sweep reaches: the enumeration, the per-copy read, check and remove, the engine's
/// per-game bottle removal and the owner's observe. Held to the recordings, so a re-recording cannot smuggle one
/// in and a replay cannot pass by never making a recorded call.
#[test]
fn every_recorded_call_is_one_of_the_six_the_sweep_makes() {
    let (cases, _) = load_family("remove_all_copies").expect("the remove_all_copies family loads");
    for case in &cases {
        for step in case.steps() {
            assert!(step.bus().is_empty(), "{}: a bus event", case.id);
            assert!(step.emits().is_empty(), "{}: a frame", case.id);
            for call in step.rust() {
                let name = channel(&call);
                assert!(
                    matches!(
                        name,
                        "steampoll_acf_enumerate_copies"
                            | "steampoll_acf_read_state"
                            | "safety_check_removal"
                            | "steampoll_acf_remove_copy"
                            | "engine_bottle_remove_bridge"
                            | "steamlib_uninstall_observe"
                    ),
                    "{}: an unexpected recorded call {name}",
                    case.id
                );
            }
        }
    }
}

/// Every step's op arguments, as built from the recording, decode through the op's strict decode and stay within
/// its bounds; none carries a bottle. A step whose `appName` is not a string cannot decode.
#[test]
fn the_op_arguments_built_from_every_recording_decode_within_bounds() {
    let (cases, _) = load_family("remove_all_copies").expect("the remove_all_copies family loads");
    for case in &cases {
        let home = FakeHome::for_case(case);
        for step in case.steps() {
            let args = op_args(&home, &step);
            assert!(
                args.get("bottle").is_none() && args.get("bottleName").is_none(),
                "{}: the bottle is never an argument",
                case.id
            );
            let decoded = serde_json::from_value::<RemoveAllCopiesArgs>(args);
            if step.input()["appName"].is_string() {
                let decoded = decoded.unwrap_or_else(|e| {
                    panic!("{}: the built arguments do not decode: {e}", case.id)
                });
                assert!(decoded.within_bounds(), "{}: within the bounds", case.id);
            } else {
                assert!(
                    decoded.is_err(),
                    "{}: a non-string appName decodes",
                    case.id
                );
            }
        }
    }
}
