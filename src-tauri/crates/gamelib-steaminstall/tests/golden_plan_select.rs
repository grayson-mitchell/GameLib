//! Replays `golden/plan_select` (90.1-01, recorded from the TypeScript depot selection) against
//! `select.rs`.
//!
//! A step's `op` names the TypeScript function the oracle called and its `input` the arguments it
//! passed; the replay calls the Rust port with the same arguments and compares the step's `result`. An
//! op this replay does not know fails the case, naming the op.

mod common;

use common::*;
use std::collections::BTreeSet;
use std::path::Path;

use gamelib_steaminstall::beta::{choose_install_branch, resolve_user_beta_key};
use gamelib_steaminstall::location::read_acf_installed_depots;
use gamelib_steaminstall::retire::{decide_retirement, RetireArgs};
use gamelib_steaminstall::select::{
    branch_manifest_gid, collect_branch_depot_list, dlc_app_ids, list_opt_in_dlc,
    opt_in_dlc_of_installed_depots, select_all_depots, select_depots, AppinfoOrder, OwnedSets,
    SelectOpts,
};
use serde_json::{json, Value};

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

fn parse<T: serde::de::DeserializeOwned>(value: &Value, what: &str) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("{what}: {e}"))
}

fn text<'a>(input: &'a Value, key: &str) -> &'a str {
    input[key].as_str().unwrap_or_default()
}

fn to_json<T: serde::Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// Per-case state a step can carry to the next (the appinfo order recorder).
#[derive(Default)]
struct CaseState {
    order: AppinfoOrder,
}

fn run_step(state: &mut CaseState, home: &FakeHome, step: &Step) -> Result<Value, String> {
    let input = &home.expand(step.input());
    let appinfo = &input["appinfo"];
    let dlc_infos = optional(&input["dlcInfos"]);
    match step.op() {
        "selectDepots" => {
            let disabled: BTreeSet<String> = parse(&input["disabledOptInDlc"], "disabledOptInDlc")?;
            to_json(select_depots(
                appinfo,
                &owned(input)?,
                &opts(input)?,
                text(input, "ownerAppId"),
                &disabled,
            ))
        }
        "dlcAppIds" => Ok(Value::Array(
            dlc_app_ids(optional(appinfo))
                .into_iter()
                .map(number_json)
                .collect(),
        )),
        "listOptInDlc" => to_json(list_opt_in_dlc(
            appinfo,
            dlc_infos,
            text(input, "baseAppId"),
            text(&input["opts"], "os"),
            input["opts"]["branch"].as_str(),
        )),
        "branchManifestGid" => Ok(branch_manifest_gid(
            optional(&input["depot"]),
            text(input, "branch"),
        )
        .cloned()
        .unwrap_or(Value::Null)),
        "collectBranchDepotList" => to_json(collect_branch_depot_list(
            appinfo,
            dlc_infos,
            text(input, "branch"),
        )),
        "optInDlcOfInstalledDepots" => {
            let ids: Vec<String> = parse(&input["installedDepotIds"], "installedDepotIds")?;
            to_json(opt_in_dlc_of_installed_depots(appinfo, dlc_infos, &ids))
        }
        "readAcfInstalledDepots" => to_json(read_acf_installed_depots(
            Path::new(text(input, "steamappsDir")),
            text(input, "appId"),
        )),
        "decideRetirement" => {
            let args: RetireArgs = parse(input, "decideRetirement")?;
            to_json(decide_retirement(&args))
        }
        "chooseInstallBranch" => Ok(json!(choose_install_branch(
            appinfo,
            text(input, "requested"),
            text(input, "appId"),
        ))),
        "resolveUserBetaKey" => Ok(json!(resolve_user_beta_key(
            text(input, "appId"),
            Path::new(text(input, "steamappsDir")),
            input["steamRoot"].as_str(),
            input["steamId64"].as_str(),
        ))),
        "withAppInfoOrderCapture" => {
            // The input is the product-info result the captured call answered.
            state.order.record(input);
            Ok(Value::Null)
        }
        "getAppInfoDepotOrder" => Ok(state
            .order
            .depot_order(text(input, "appId"))
            .map_or(Value::Null, |order| json!(order))),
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

/// How `JSON.stringify` writes a number (`NaN` as `null`, an integral one as an integer).
fn number_json(n: f64) -> Value {
    if !n.is_finite() {
        Value::Null
    } else if n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        if n >= 0.0 {
            json!(n as u64)
        } else {
            json!(n as i64)
        }
    } else {
        json!(n)
    }
}

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let mut state = CaseState::default();
    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        match run_step(&mut state, &home, step) {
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
fn every_plan_select_case_answers_what_the_typescript_answered() {
    let (cases, manifest) = load_family("plan_select").expect("golden/plan_select loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "plan_select");
        for step in case.steps() {
            assert!(
                step.rust().is_empty(),
                "{}: a plan_select step recorded a Rust call; selection is pure",
                case.id
            );
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("plan_select", compared, manifest.floor);
}
