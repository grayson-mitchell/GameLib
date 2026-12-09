//! The uninstall_flow family (95.3-04) replayed through `ops::dispatch("steambridge_uninstall", ...)` (95.3-07): the
//! bridge uninstall, from the removal of the app's own per-game bottle to the owner's observation. The TypeScript
//! order is the oracle; every Rust call is held to it.
//!
//! The unit is the CASE (every uninstall_flow case holds one step). The op's arguments are derived from the
//! recording, never typed: `appId` from the step's input, `removal` from the recorded `engine_bottle_remove_bridge`
//! call, `observe` from the recorded `steamlib_uninstall_observe` call (a case with none, a refused or failed
//! removal, sends a fixed valid `observe` it never reaches).
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::sync::{Arc, Mutex};

use common::{
    build_ctx, build_install_ctx, build_maintenance_ctx, load_family, Case, FakeHome, Scripted,
    Step,
};
use gamelib_steambridge::{install, maintenance, ops};
use serde_json::{json, Value};

const OP: &str = "steambridge_uninstall";

/// The only case Task 1 replays by name: the tracer.
const REMOVED: &str = "uninstall_flow--removed-finishes-through-the-observe";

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
    json!({ "appId": app, "removal": removal, "observe": observe })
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
    scripted.begin(step);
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

/// The tracer: a removed bottle runs the removal, then the observe, and finishes clean.
#[test]
fn a_removed_bottle_replays_through_the_observe() {
    let (cases, _) = load_family("uninstall_flow").expect("the uninstall_flow family loads");
    let case = cases
        .iter()
        .find(|c| c.id == REMOVED)
        .expect("the removed case is recorded");
    replay(case);
}
