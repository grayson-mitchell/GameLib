//! `sideload_stop` (92.3-03): the op the router's `stop` calls, dispatched through the crate's op table over a rig whose launcher
//! steps are scripted. The tracked kill is the one seam a stop reaches (the Rust shutdown contract: no hand-rolled kill), so a
//! stop is observed as the `launch_tracked_kill` calls the scripted steps record.
mod common;

use common::{build_rig, Rig};
use gamelib_sideload::testing::{golden_cases, golden_dir};
use gamelib_sideload::{dispatch, dispatch_with_steps, ops, CLI_ONLY_OPS};
use serde_json::{json, Value};

const OP: &str = "sideload_stop";
const DELTA: &str = "sideload-stop-unknown-app-is-a-no-op";

/// The rig of a committed stop case: the game is in the library with its executable on disk.
fn rig_of(case: &str) -> Rig {
    let cases = golden_cases("launch");
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == case)
        .unwrap_or_else(|| panic!("the case {case} is committed"));
    build_rig(case, golden).expect("the rig builds")
}

async fn stop(rig: &Rig, args: &[Value]) -> Result<Value, String> {
    dispatch_with_steps(OP, args, &rig.world.ctx, rig.steps.as_ref()).await
}

fn kills(rig: &Rig) -> Vec<Value> {
    rig.records
        .rust
        .lock()
        .unwrap()
        .iter()
        .filter(|call| call["channel"] == "launch_tracked_kill")
        .map(|call| call["args"][0].clone())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_of_a_known_game_ends_its_tracked_run() {
    let rig = rig_of("stop-native--linux");
    assert_eq!(stop(&rig, &[json!(common::APP)]).await, Ok(Value::Null));
    assert_eq!(
        kills(&rig),
        vec![json!({ "runner": "sideload", "key": common::APP })],
        "one tracked kill, for the named game"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stop_of_an_app_the_library_lacks_kills_nothing_and_answers_without_error() {
    let rig = rig_of("stop-native--linux");
    assert_eq!(stop(&rig, &[json!("missing-app")]).await, Ok(Value::Null));
    assert!(
        kills(&rig).is_empty(),
        "no process is touched for an app the library lacks"
    );
    // Nor does a kill of the known game happen as a side effect.
    assert!(rig.records.rust.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_arguments_are_decoded_strictly() {
    let rig = rig_of("stop-native--linux");
    let bad = Err(format!("{OP}:bad-args"));
    assert_eq!(stop(&rig, &[]).await, bad);
    assert_eq!(stop(&rig, &[json!(1)]).await, bad);
    assert_eq!(stop(&rig, &[json!(common::APP), json!("extra")]).await, bad);
    assert!(kills(&rig).is_empty(), "a refused frame touches nothing");
}

/// `dispatch` itself builds the production steps over the context: an app the library lacks and a bad frame never reach a kill.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dispatch_builds_the_production_steps_and_answers_the_same() {
    let rig = rig_of("stop-native--linux");
    let ctx = &rig.world.ctx;
    assert_eq!(
        dispatch(OP, &[json!("missing-app")], ctx).await,
        Ok(Value::Null)
    );
    assert_eq!(dispatch(OP, &[], ctx).await, Err(format!("{OP}:bad-args")));
    assert!(ctx.launch.registry.is_empty(), "no run was touched");
}

#[test]
fn the_op_has_an_app_channel_and_the_delta_is_recorded() {
    // 92.3-06 gave it a channel: it moved from `CLI_ONLY_OPS` into `ops`, and each list stays sorted and disjoint.
    assert!(ops().contains(&OP) && !CLI_ONLY_OPS.contains(&OP));
    let mut sorted = CLI_ONLY_OPS.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted, CLI_ONLY_OPS, "CLI_ONLY_OPS stays sorted");
    let mut sorted = ops();
    sorted.sort_unstable();
    assert_eq!(sorted, ops(), "ops stays sorted");
    let bytes = std::fs::read(golden_dir("launch").join("deltas.json")).expect("deltas.json");
    let deltas: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    assert!(
        deltas.get(DELTA).and_then(Value::as_str).is_some(),
        "the unknown-app stop is a recorded delta"
    );
}
