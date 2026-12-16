//! The Rust replay of `golden/hooks` (92.2-12 recorded it from the deployed `launchManagerCall` handler over the sideload
//! manager, D-13): every case, through [`gamelib_sideload::launch::hooks::answer`] over [`SideloadHooks`] and a rig source.
//!
//! The frame is validated strictly, per op, before any hook is touched: the ten `refusal--*` cases are refused with the one
//! text the TS threw (it names the op, cut to 32 characters, and nothing else). A hook that cannot answer is the fixed `failed`
//! (T-88.2-14), so the recording's own `TypeError` text for an app the library lacks does not cross: the answer is a failure in
//! both. The hooks the sideload manager does not define (`set_presence`, `clear_presence`, `persist_bottle_wine_version`,
//! `update_gog_playtime`) answer `false`, as the TS did, and the two it stubs (`force_uninstall`, `sync_saves`) log the TS
//! warning and answer `true`.
//!
//! Every comparison is proved able to fail by editing a copy of a case (82 D-05).
mod common;

use std::sync::Arc;

use common::{build_rig, compare_effects};
use gamelib_launch::hooks::{HookError, ManagerHooks};
use gamelib_launch::runner::RunnerName;
use gamelib_sideload::launch::hooks::{answer, hook_refusal};
use gamelib_sideload::launch::SideloadHooks;
use gamelib_sideload::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

const FAMILY: &str = "hooks";
/// The cases the oracle records (`CASE_FLOOR` of `hooks.oracle.test.ts`): the committed MANIFEST says no fewer.
const CASE_FLOOR: usize = 34;
const TRACER: &str = "launch--linux--launched";

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

async fn run_case(name: &str, golden: &Value) -> Result<(), String> {
    let rig = build_rig(name, golden)?;
    let mode_before = rig.mode();
    let input = &rig.world.input;
    let op = input["op"].as_str().unwrap_or_default();
    let payload = rig.world.roots.expand_value(&input["payload"]);
    let cli_no_gui = input["cliNoGui"].as_bool().unwrap_or(false);
    let hooks = SideloadHooks::new(Arc::new(rig.source(cli_no_gui)));

    let outcome = answer(&hooks, op, &payload).await;

    let got = outcome.clone().unwrap_or(Value::Null);
    let got = rig.world.roots.normalise_value(&got);
    let want = &golden["result"]["returned"];
    check(common::same_on_host(&got, want), || {
        format!("{name}: answered {got}, the recording answered {want}")
    })?;

    // What the TS threw: a refusal is the same text, a hook that could not answer is a failure in both.
    match golden["threw"].as_str() {
        None => check(outcome.is_ok(), || {
            format!("{name}: failed with {outcome:?}, the recording answered")
        })?,
        Some(text) if text.starts_with("Error: launchManagerCall") => {
            let want_text = text.trim_start_matches("Error: ");
            check(
                outcome.as_ref().err().map(String::as_str) == Some(want_text),
                || format!("{name}: {outcome:?}, the recording threw {text}"),
            )?;
        }
        Some(text) => check(outcome == Err("failed".to_string()), || {
            format!("{name}: {outcome:?}, the recording threw {text}")
        })?,
    }
    compare_effects(name, &rig, golden, &mode_before, true)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tracer_case_replays() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    run_case(TRACER, golden).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_hooks_golden_replays() {
    let cases = golden_cases(FAMILY);
    let (count, floor) = manifest_of(&golden_dir(FAMILY));
    assert!(
        floor >= CASE_FLOOR && count >= floor,
        "the manifest's floor was lowered"
    );
    assert_eq!(cases.len(), count, "the manifest's count is the corpus");
    let mut failures = Vec::new();
    for (name, golden) in &cases {
        if let Err(text) = run_case(name, golden).await {
            failures.push(text);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_floor(FAMILY, cases.len(), count);
}

/// The ten refusals of the corpus are all replayed and are all refusals.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_refusals_are_all_replayed() {
    let cases = golden_cases(FAMILY);
    let refusals: Vec<_> = cases
        .iter()
        .filter(|(name, _)| name.starts_with("refusal--"))
        .collect();
    assert_eq!(refusals.len(), 10, "the refusals of the corpus");
    for (name, golden) in refusals {
        run_case(name, golden).await.unwrap();
    }
}

/// A comparison that cannot fail proves nothing (82 D-05): editing a copy of a case makes the replay fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_recording_fails_the_replay() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    for edit in [
        |g: &mut Value| g["result"]["returned"]["launched"] = json!(false),
        |g: &mut Value| g["wineCommands"][0]["wait"] = json!(false),
        |g: &mut Value| g["statusUpdates"] = json!([]),
        |g: &mut Value| g["logs"] = json!([]),
        |g: &mut Value| g["timeline"] = json!([]),
        |g: &mut Value| g["rust"] = json!([]),
        |g: &mut Value| g["threw"] = json!("Error: launchManagerCall: bad arguments for launch"),
    ] {
        let mut copy = golden.clone();
        edit(&mut copy);
        assert!(
            run_case(TRACER, &copy).await.is_err(),
            "an edited recording passed"
        );
    }
    let refusal = cases
        .iter()
        .find(|(name, _)| name == "refusal--unknown-op")
        .map(|(_, g)| g.clone())
        .unwrap();
    let mut copy = refusal;
    copy["threw"] = json!("Error: launchManagerCall: unknown op 'other'");
    assert!(run_case("refusal--unknown-op", &copy).await.is_err());
}

#[test]
fn a_refusal_names_the_op_and_nothing_else() {
    assert_eq!(
        hook_refusal("launch"),
        "launchManagerCall: bad arguments for launch"
    );
    assert_eq!(
        hook_refusal("a/../b c"),
        "launchManagerCall: bad arguments for a????b?c"
    );
    assert_eq!(
        hook_refusal(&"x".repeat(40)).len(),
        "launchManagerCall: bad arguments for ".len() + 32
    );
}

/// The four hooks the sideload manager does not define keep the trait default, which the wire answers `false`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_undefined_hooks_are_unavailable_and_another_runner_is_too() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    let rig = build_rig(TRACER, golden).unwrap();
    let hooks = SideloadHooks::new(Arc::new(rig.source(false)));
    let unavailable: Result<(), HookError> = Err(HookError("unavailable"));
    assert_eq!(
        hooks.set_presence(RunnerName::Sideload, "a").await,
        unavailable
    );
    assert_eq!(
        hooks.clear_presence(RunnerName::Sideload).await,
        unavailable
    );
    assert_eq!(
        hooks
            .persist_bottle_wine_version(RunnerName::Sideload, "a", json!({}))
            .await,
        unavailable
    );
    assert_eq!(hooks.update_gog_playtime("a", "b", "c").await, unavailable);
    assert_eq!(
        hooks.force_uninstall(RunnerName::Gog, "a").await,
        unavailable
    );
    assert_eq!(
        hooks.game_title(RunnerName::Legendary, "a").await,
        Err(HookError("unavailable"))
    );
}

/// An app the library lacks (delta `sideload-launch-refuses-an-unknown-app`): `launch_facts` is the fixed `failed`, and `launch`
/// answers `launched: false` with one fixed general line and nothing else: no TypeError text, no game log, no dialog, no run.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unknown_app_is_refused_by_launch_and_launch_facts() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    let rig = build_rig(TRACER, golden).unwrap();
    let hooks = SideloadHooks::new(Arc::new(rig.source(false)));
    let log = json!({
        "target": { "kind": "game", "runner": "sideload", "appName": "sideload-unknown", "type": "launch" },
        "disabled": false,
        "rotate": true,
    });

    let facts = answer(
        &hooks,
        "launch_facts",
        &json!({ "runner": "sideload", "appName": "sideload-unknown" }),
    )
    .await;
    assert_eq!(facts, Err("failed".to_string()));

    let launched = answer(
        &hooks,
        "launch",
        &json!({ "runner": "sideload", "appName": "sideload-unknown", "log": log }),
    )
    .await
    .expect("a refused launch is an answer, not a failure");
    assert_eq!(launched["launched"], json!(false));
    assert_eq!(launched["rotated"], json!(false));

    let lines = rig.world.recorded.log_lines();
    assert_eq!(lines.len(), 1, "one general line: {lines:?}");
    assert!(
        lines[0].contains("Launch refused: the game is not in the sideload library"),
        "{lines:?}"
    );
    assert!(
        !lines[0].contains("TypeError") && !lines[0].contains("sideload-unknown"),
        "no exception text and no app name: {lines:?}"
    );
    assert!(rig.world.recorded.writer_lines.lock().unwrap().is_empty());
    assert!(rig.world.recorded.dialogs.lock().unwrap().is_empty());
    assert!(rig.world.recorded.status_updates.lock().unwrap().is_empty());
    assert!(rig.records.runner_calls.lock().unwrap().is_empty());
    assert!(rig.records.wine_commands.lock().unwrap().is_empty());
}

/// The crate's own `launch_facts` refusal carries the fixed word, never the V8 text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_crate_launch_facts_refusal_is_fixed_text() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    let rig = build_rig(TRACER, golden).unwrap();
    let error = gamelib_sideload::launch::launch_facts(
        &rig.world.ctx,
        rig.steps.as_ref(),
        "sideload-unknown",
        false,
    )
    .expect_err("the library lacks the app");
    assert_eq!(
        error.general,
        format!("Error: {}", gamelib_sideload::launch::UNKNOWN_APP_REFUSAL)
    );
    assert!(!error.general.contains("TypeError"));
}

/// Delta `sideload-launch-honours-launch-arguments`, through the wire: the frame's `launchArguments` reach the game's command (a
/// wine launch here: the parameters follow the executable), and a frame's option that is not an object is refused at the wire.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_frames_launch_option_reaches_the_game() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    let rig = build_rig(TRACER, golden).unwrap();
    let hooks = SideloadHooks::new(Arc::new(rig.source(false)));
    let mut payload = rig.world.roots.expand_value(&rig.world.input["payload"]);
    payload["launchArguments"] = json!({ "type": "basic", "parameters": "-windowed" });
    let answered = answer(&hooks, "launch", &payload).await.expect("answers");
    assert_eq!(answered["launched"], json!(true));
    let timeline = rig.world.recorded.timeline.lock().unwrap().clone();
    assert!(
        timeline
            .iter()
            .any(|event| event.starts_with("wine ") && event.ends_with(" -windowed")),
        "{timeline:?}"
    );

    payload["launchArguments"] = json!("not an object");
    assert_eq!(
        answer(&hooks, "launch", &payload).await,
        Err(hook_refusal("launch"))
    );
}
