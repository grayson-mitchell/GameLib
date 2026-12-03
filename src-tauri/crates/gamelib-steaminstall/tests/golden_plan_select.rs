//! Replays `golden/plan_select` (90.1-01, recorded from the TypeScript depot selection) against
//! `select.rs`.
//!
//! A step's `op` names the TypeScript function the oracle called and its `input` the arguments it
//! passed; the replay calls the Rust port with the same arguments and compares the step's `result`. An
//! op this replay does not know fails the case, naming the op.

mod common;

use common::*;
use gamelib_steaminstall::select::{select_all_depots, OwnedSets, SelectOpts};
use serde_json::Value;

fn owned(input: &Value) -> Result<OwnedSets, String> {
    serde_json::from_value(input["owned"].clone()).map_err(|e| format!("owned: {e}"))
}

fn opts(input: &Value) -> Result<SelectOpts, String> {
    serde_json::from_value(input["opts"].clone()).map_err(|e| format!("opts: {e}"))
}

/// `null` or absent is the TypeScript `undefined`.
fn optional(value: &Value) -> Option<&Value> {
    (!value.is_null()).then_some(value)
}

fn run_step(_case: &Case, _home: &FakeHome, step: &Step) -> Result<Value, String> {
    let input = step.input();
    match step.op() {
        "selectAllDepots" => {
            let selected = select_all_depots(
                &input["appinfo"],
                optional(&input["dlcInfos"]),
                &owned(input)?,
                &opts(input)?,
                input["baseAppId"].as_str().unwrap_or_default(),
            );
            serde_json::to_value(selected).map_err(|e| e.to_string())
        }
        other => Err(format!("an op this replay does not know: {other}")),
    }
}

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        match run_step(case, &home, step) {
            Ok(result) => {
                let result = home.normalise(&result);
                if &result != step.result() {
                    problems.push(format!(
                        "{} step {index} ({}): the Rust answered {result}, the recording says {}",
                        case.id,
                        step.op(),
                        step.result()
                    ));
                }
            }
            Err(e) => problems.push(format!("{} step {index} ({}): {e}", case.id, step.op())),
        }
    }
    problems
}

#[test]
fn the_numeric_order_tracer_case_selects_what_the_typescript_selected() {
    let (cases, _) = load_family("plan_select").expect("golden/plan_select loads");
    let case = cases
        .iter()
        .find(|c| c.id == "plan_select--base-depots-numeric-order")
        .expect("the tracer case is recorded");
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_select_all_depots_case_selects_what_the_typescript_selected() {
    let (cases, _) = load_family("plan_select").expect("golden/plan_select loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        if !case.steps().iter().all(|s| s.op() == "selectAllDepots") {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(compared > 0, "no selectAllDepots case ran");
    print_line(&format!(
        "golden plan_select (selectAllDepots only): compared {compared}"
    ));
}
