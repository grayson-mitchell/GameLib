//! The uninstall_flow family (95.3-04) replayed through `ops::dispatch("steambridge_uninstall", ...)` (95.3-07): the
//! bridge uninstall, from the removal of the app's own per-game bottle to the owner's observation. The TypeScript
//! order is the oracle; every Rust call is held to it.
//!
//! The unit is the CASE (every uninstall_flow case holds one step). The op's arguments are derived from the
//! recording, never typed: `appId` from the step's input, `removal` from the recorded `engine_bottle_remove_bridge`
//! call, `observe` from the recorded `steamlib_uninstall_observe` call (a case with none, a refused or failed
//! removal, sends a fixed valid `observe` it never reaches).
//!
//! A case is held to the recording on two things: the ordered Rust calls (`Scripted::take`, then `finish()` for a
//! recorded call the Rust never made) and the answer, mapped through [`exec_result_of`] as the TS driver will map
//! it (95.3-14) and compared with the recorded `execResult`.
//!
//! The strip list. What a recording holds beyond the op is the TS driver's: the refusal notice and the
//! uninstall-failed notice (their frames, and the `steampoll_next_notice_seq` call that numbers the latter), and
//! the settling `gameStatusUpdate`. [`DRIVER_SIDE`] names them, closed: nothing else is stripped, so any other
//! recorded call or frame the Rust does not make fails its case, and a test holds each name to at least one case.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::sync::{Arc, Mutex};

use common::{
    build_ctx, build_install_ctx, build_maintenance_ctx, load_family, load_family_in, report, Case,
    FakeHome, Manifest, Scripted, Step,
};
use gamelib_steambridge::{install, maintenance, ops};
use serde_json::{json, Value};

const OP: &str = "steambridge_uninstall";

/// The floor the test itself carries: the case floor the recorder held when the goldens were frozen (95.3-04), so
/// lowering `MANIFEST.json` alone cannot weaken it.
const UNINSTALL_FLOW_FLOOR: usize = 7;

/// What a recording holds that is the TS driver's, never the op's. Closed: nothing else is stripped.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// A recorded Rust call (`rust` entry) by channel.
    Call,
    /// A recorded renderer frame (`emits` entry) by channel.
    Emit,
}

const DRIVER_SIDE: &[(Side, &str)] = &[
    // The uninstall-failed notice's `seq` (`failUninstall`).
    (Side::Call, "steampoll_next_notice_seq"),
    // The three frames the driver sends: the failed notice, the refusal notice and the settling status.
    (Side::Emit, "steamRequestNotice"),
    (Side::Emit, "removalRefusedNotice"),
    (Side::Emit, "gameStatusUpdate"),
];

fn is_driver_side(side: Side, name: &str) -> bool {
    DRIVER_SIDE.iter().any(|(s, n)| *s == side && *n == name)
}

/// `step` without the calls and frames that stay in the TS driver.
fn without_driver_side(step: &Step) -> Step {
    let calls: Vec<Value> = step
        .rust()
        .into_iter()
        .filter(|e| !is_driver_side(Side::Call, channel(e)))
        .collect();
    let emits: Vec<Value> = step
        .emits()
        .into_iter()
        .filter(|e| !is_driver_side(Side::Emit, channel(e)))
        .collect();
    let mut value = step.value.clone();
    value["rust"] = Value::Array(calls);
    value["emits"] = Value::Array(emits);
    Step { value }
}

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
    let app = step.input()["appId"].clone();
    let removal = match first_call(step, "engine_bottle_remove_bridge") {
        Some(call) => {
            let recorded = home.expand(&call["args"][0]);
            json!({
                "knownInstalls": recorded["knownInstalls"],
                "selfKey": recorded["selfKey"],
                "protectedRoots": recorded["protectedRoots"],
                "protectedNames": recorded["protectedNames"],
            })
        }
        None => json!({
            "selfKey": format!("steam:{}", app.as_str().unwrap_or_default()),
            "protectedRoots": [home.text()],
            "protectedNames": [],
        }),
    };
    let observe = match first_call(step, "steamlib_uninstall_observe") {
        Some(call) => {
            let recorded = home.expand(&call["args"][0]);
            json!({
                "roots": recorded["roots"],
                "bridgeAuthoritative": recorded["bridgeAuthoritative"],
            })
        }
        None => json!({
            "roots": { "steamRoot": format!("{}/Steam", home.text()) },
            "bridgeAuthoritative": false,
        }),
    };
    // No recording knows the report: it is what a caller that shows none sends.
    let bottle = json!({ "contents": { "found": [], "complete": true }, "keep": false });
    json!({ "appId": app, "removal": removal, "observe": observe, "bottle": bottle })
}

/// The `ExecResult` the TypeScript driver maps the op's answer to (95.3-14), written once: a removed or absent
/// bottle finishes through the observe; a refusal is `refuseWithRemovalNotice`'s `{ stderr: reason, refused }`; an
/// error is `failUninstall`'s `Failed to remove bridge bottle: <error>`.
fn exec_result_of(answer: &Value) -> Value {
    match answer["outcome"].as_str() {
        Some("removed" | "absent") => json!({ "stdout": "", "stderr": "" }),
        Some("refused") => json!({
            "stdout": "",
            "stderr": answer["reason"],
            "refused": true,
        }),
        Some("error") => json!({
            "stdout": "",
            "stderr": format!(
                "Failed to remove bridge bottle: {}",
                answer["error"].as_str().unwrap_or_default()
            ),
            "failed": true,
        }),
        other => panic!("an answer with no outcome the driver maps: {other:?}"),
    }
}

/// Replays one case through the op against its recording.
fn replay(case: &Case) {
    let id = &case.id;
    let steps = case.steps();
    assert_eq!(
        steps.len(),
        1,
        "{id}: an uninstall_flow case holds one step"
    );
    let step = &steps[0];
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    scripted.begin(&without_driver_side(step));
    let answer = {
        let _slots = SLOTS.lock().unwrap_or_else(|e| e.into_inner());
        install::install_for_test(Arc::new(build_install_ctx(&scripted, &home)));
        maintenance::install_for_test(Arc::new(build_maintenance_ctx(&scripted, &home)));
        let bridge = build_ctx(&scripted, &home);
        let answer = ops::dispatch(OP, Some(&bridge), &[op_args(&home, step)]);
        install::reset_for_test();
        maintenance::reset_for_test();
        answer
    };
    let answer = answer.unwrap_or_else(|e| panic!("{id}: the op answered an error word: {e}"));
    if let Err(problems) = scripted.finish() {
        panic!("{id}:\n  {}", problems.join("\n  "));
    }
    assert_eq!(
        exec_result_of(&answer),
        step.result()["execResult"],
        "{id}: the answer, mapped as the driver maps it"
    );
}

/// Replays every case and holds the count to the floors. An empty family, or a manifest that lowered its floor,
/// fails here rather than passing vacuously.
fn replay_all(cases: &[Case], manifest: Manifest) -> usize {
    assert!(
        manifest.count >= UNINSTALL_FLOW_FLOOR && manifest.floor >= UNINSTALL_FLOW_FLOOR,
        "the manifest ({} cases, floor {}) is below the test's floor {UNINSTALL_FLOW_FLOOR}",
        manifest.count,
        manifest.floor
    );
    assert_eq!(cases.len(), manifest.count);
    let mut replayed = 0usize;
    for case in cases {
        replay(case);
        replayed += 1;
    }
    assert_eq!(
        replayed, manifest.count,
        "every case is replayed, none deferred"
    );
    assert!(
        replayed >= UNINSTALL_FLOW_FLOOR,
        "{replayed} replayed, below the floor"
    );
    replayed
}

#[test]
fn every_case_is_replayed_and_matches_the_recording() {
    let (cases, manifest) = load_family("uninstall_flow").expect("the uninstall_flow family loads");
    let replayed = replay_all(&cases, manifest);
    report("uninstall_flow", replayed, UNINSTALL_FLOW_FLOOR);
}

#[test]
fn an_empty_family_or_a_lowered_floor_fails() {
    let empty = tempfile::tempdir().unwrap();
    let family = empty.path().join("uninstall_flow");
    std::fs::create_dir_all(&family).unwrap();
    // A manifest that lets an empty family through the loader still fails the replay's own floor.
    std::fs::write(
        family.join("MANIFEST.json"),
        r#"{ "count": 0, "floor": 0 }"#,
    )
    .unwrap();
    let (cases, manifest) = load_family_in(empty.path(), "uninstall_flow").expect("loads empty");
    assert!(cases.is_empty());
    let outcome = std::panic::catch_unwind(|| replay_all(&cases, manifest));
    assert!(outcome.is_err(), "an empty family must not pass");
    // And a missing family is an explicit error, never an empty list.
    let nowhere = tempfile::tempdir().unwrap();
    assert!(load_family_in(nowhere.path(), "uninstall_flow").is_err());
    // A manifest below its own floor does not load.
    std::fs::write(
        family.join("MANIFEST.json"),
        r#"{ "count": 0, "floor": 7 }"#,
    )
    .unwrap();
    assert!(load_family_in(empty.path(), "uninstall_flow").is_err());
}

/// Whether some recorded step holds `name` as `side`.
fn held(cases: &[Case], side: Side, name: &str) -> bool {
    cases.iter().flat_map(Case::steps).any(|step| match side {
        Side::Call => step.rust().iter().any(|e| channel(e) == name),
        Side::Emit => step.emits().iter().any(|e| channel(e) == name),
    })
}

/// The strip list is closed: every name in it is one some recording holds, so no entry is dead, and no name is
/// listed twice.
#[test]
fn the_strip_list_names_things_the_recordings_hold_and_nothing_else() {
    let (cases, _) = load_family("uninstall_flow").expect("the uninstall_flow family loads");
    for (side, name) in DRIVER_SIDE {
        assert!(held(&cases, *side, name), "no case holds {name}");
    }
    let mut names: Vec<&str> = DRIVER_SIDE.iter().map(|(_, n)| *n).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), DRIVER_SIDE.len(), "a name is listed twice");
}

/// The Rust makes exactly two kinds of call in this family, so any other recorded call (and any frame or bus
/// event not on the strip list) would fail its case. Held here so a re-recording cannot smuggle one in.
#[test]
fn every_recorded_call_is_the_removal_the_observe_or_driver_side() {
    let (cases, _) = load_family("uninstall_flow").expect("the uninstall_flow family loads");
    for case in &cases {
        for step in case.steps() {
            assert!(step.bus().is_empty(), "{}: a bus event", case.id);
            for call in step.rust() {
                let name = channel(&call);
                assert!(
                    name == "engine_bottle_remove_bridge"
                        || name == "steamlib_uninstall_observe"
                        || is_driver_side(Side::Call, name),
                    "{}: an unexpected recorded call {name}",
                    case.id
                );
            }
        }
    }
}

/// The observe runs once after a removed or absent bottle and never otherwise: held to the recordings.
#[test]
fn the_observe_follows_exactly_the_removed_and_absent_removals() {
    let (cases, _) = load_family("uninstall_flow").expect("the uninstall_flow family loads");
    let (mut observed, mut skipped) = (0, 0);
    for case in &cases {
        let step = &case.steps()[0];
        let removal = first_call(step, "engine_bottle_remove_bridge").expect("a removal call");
        let outcome = removal["reply"]["outcome"].as_str();
        let observes = step
            .rust()
            .iter()
            .filter(|e| channel(e) == "steamlib_uninstall_observe")
            .count();
        let expected = usize::from(matches!(outcome, Some("removed" | "absent")));
        assert_eq!(observes, expected, "{}", case.id);
        if expected == 1 {
            observed += 1;
        } else {
            skipped += 1;
        }
    }
    assert!(
        observed >= 2 && skipped >= 4,
        "{observed} observed, {skipped} skipped"
    );
}

/// Every case's op arguments, as built from the recording, decode through the op's strict decode and stay within
/// its bounds; none names a bottle: the member `bottle` holds the report the user saw and nothing else, empty here.
#[test]
fn the_op_arguments_built_from_every_recording_decode_within_bounds() {
    let (cases, _) = load_family("uninstall_flow").expect("the uninstall_flow family loads");
    for case in &cases {
        let home = FakeHome::for_case(case);
        let args = op_args(&home, &case.steps()[0]);
        assert!(args.get("bottleName").is_none(), "{}", case.id);
        assert_eq!(
            args["bottle"],
            json!({ "contents": { "found": [], "complete": true }, "keep": false }),
            "{}: the bottle is never named",
            case.id
        );
        let decoded: gamelib_steambridge::maintenance::uninstall::UninstallArgs =
            serde_json::from_value(args)
                .unwrap_or_else(|e| panic!("{}: the built arguments do not decode: {e}", case.id));
        assert!(decoded.within_bounds(), "{}: within the bounds", case.id);
    }
}
