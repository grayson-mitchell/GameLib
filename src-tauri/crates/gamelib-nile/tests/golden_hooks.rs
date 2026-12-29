//! The Rust replay of `golden/hooks` (92.2-10 recorded it from the deployed `launchManagerCall` handler over the nile manager,
//! D-13): every case, through [`gamelib_nile::launch::answer`] over [`NileHooks`] and a rig source.
//!
//! The frame is validated strictly, per op, before any hook is touched, and a refused frame is the one text the TS threw (it names
//! the op, cut to 32 characters, and nothing else; [`hook_refusal`], below). The ten `refusal--*` goldens that recorded those
//! refusals are deleted (92.3-18, 92.2-HANDOFF item 5) with the TS funnel cases that answered them: the sidecar no longer answers a
//! nile frame, so no nile frame is validated there. A hook that cannot answer is the fixed `failed` (T-88.2-14). The
//! hooks nile does not define (`set_presence`, `clear_presence`, `persist_bottle_wine_version`, `update_gog_playtime`) answer
//! `false`, as the TS did, `sync_saves` answers `true` and does nothing, and `force_uninstall` drops the game from nile's own
//! `installed.json` and answers `true`.
//!
//! `golden/hooks/deltas.json` would name every difference between the recording and the Rust (D-13); [`apply_deltas`] is where
//! each is rewritten, and the tests that read the file prove the two agree.
//!
//! Every comparison is proved able to fail by editing a copy of a case (82 D-05).
#![cfg(feature = "harness")]

mod launch_golden;

use std::sync::Arc;

use gamelib_launch::hooks::{HookError, ManagerHooks};
use gamelib_launch::runner::RunnerName;
use gamelib_nile::launch::{answer, hook_refusal, NileHooks};
use gamelib_nile::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use launch_golden::{build_world, compare_effects, expect_did_not_start_dialog, same_on_host};
use serde_json::{json, Value};

const FAMILY: &str = "hooks";
/// The cases the oracle recorded (`CASE_FLOOR` of `hooks.oracle.test.ts`): the committed MANIFEST says no fewer. 36 - 10 = 26 at
/// 92.3-18, which deleted the ten `refusal--*` goldens by name.
const CASE_FLOOR: usize = 26;
const TRACER: &str = "launch--linux--launched";

/// The differences `deltas.json` names; the file holds exactly these.
const DELTAS: [&str; 4] = [
    "nile-force-uninstall-shows-the-game-as-gone",
    "nile-launch-facts-refuse-an-unknown-game",
    "nile-launch-refuses-an-unknown-or-unplain-app",
    "nile-launch-failure-says-the-game-did-not-start",
];

/// What the golden expects after the named differences: each rewrite is one case's, documented in `deltas.json`.
fn apply_deltas(id: &str, expected: &mut Value) {
    delta_unknown_game(id, expected);
    delta_did_not_start(id, expected);
    delta_shown_as_gone(id, expected);
}

/// `nile-force-uninstall-shows-the-game-as-gone`: the renderer is told to reload, which the TS did not do.
fn delta_shown_as_gone(id: &str, expected: &mut Value) {
    if id == "force_uninstall--darwin--installed" {
        expected["bus"] = json!([{ "channel": "refreshLibrary", "args": ["nile"] }]);
    }
}

/// `nile-launch-failure-says-the-game-did-not-start` (G-92.2-2): the launch that threw says in one dialog that the game
/// did not start. The TS only logged it. Case: launch--linux--threw.
fn delta_did_not_start(id: &str, expected: &mut Value) {
    if id == "launch--linux--threw" {
        expect_did_not_start_dialog(expected);
    }
}

/// `nile-launch-facts-refuse-an-unknown-game`: the TS answered `launch_facts` for an app the library lacks with the empty entry
/// (`app_name: ""`) and the funnel went on; the Rust hook fails (`failed`), so there is no answer, and the third log line, the
/// one that said the empty entry was being returned, is not written. Case: launch_facts--darwin--unknown-game.
fn delta_unknown_game(id: &str, expected: &mut Value) {
    if id != "launch_facts--darwin--unknown-game" {
        return;
    }
    expected["result"]["returned"] = Value::Null;
    expected["threw"] = json!("failed");
    if let Some(logs) = expected["logs"].as_array_mut() {
        logs.retain(|line| {
            !line["text"]
                .as_str()
                .is_some_and(|text| text.starts_with("Could not get game info for"))
        });
    }
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

async fn run_case(name: &str, golden: &Value) -> Result<(), String> {
    let world = build_world(name, golden)?;
    let input = &world.input;
    let op = input["op"].as_str().unwrap_or_default();
    let payload = world.roots.expand_value(&input["payload"]);
    let cli_no_gui = input["cliNoGui"].as_bool().unwrap_or(false);
    let hooks = NileHooks::new(Arc::new(world.source(cli_no_gui)));

    let mut expected = golden.clone();
    apply_deltas(name, &mut expected);

    let outcome = answer(&hooks, op, &payload).await;

    let got = outcome.clone().unwrap_or(Value::Null);
    let got = world.roots.normalise_value(&got);
    let want = &expected["result"]["returned"];
    check(same_on_host(&got, want), || {
        format!("{name}: answered {got}, the recording answered {want}")
    })?;

    // What the TS threw: a refusal is the same text, a hook that could not answer is a failure in both.
    match expected["threw"].as_str() {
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
    compare_effects(name, &world, &expected, true)
}

fn tracer() -> Value {
    golden_cases(FAMILY)
        .into_iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed")
        .1
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tracer_case_replays() {
    run_case(TRACER, &tracer()).await.unwrap();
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

/// The ten `refusal--*` goldens are gone (92.3-18): none comes back, so no replay case can read one.
#[test]
fn no_refusal_golden_remains() {
    let refusals: Vec<String> = golden_cases(FAMILY)
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| name.starts_with("refusal--"))
        .collect();
    assert!(refusals.is_empty(), "{refusals:?}");
}

/// A comparison that cannot fail proves nothing (82 D-05): editing a copy of a case makes the replay fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_recording_fails_the_replay() {
    let golden = tracer();
    for edit in [
        |g: &mut Value| g["result"]["returned"]["launched"] = json!(false),
        |g: &mut Value| g["statusUpdates"] = json!([]),
        |g: &mut Value| g["logs"] = json!([]),
        |g: &mut Value| g["timeline"] = json!([]),
        |g: &mut Value| g["rust"] = json!([]),
        |g: &mut Value| g["runnerCalls"][0]["spawnClass"] = json!("helper"),
        |g: &mut Value| g["threw"] = json!("Error: launchManagerCall: bad arguments for launch"),
    ] {
        let mut copy = golden.clone();
        edit(&mut copy);
        assert!(
            run_case(TRACER, &copy).await.is_err(),
            "an edited recording passed"
        );
    }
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

/// The four hooks nile does not define keep the trait default, which the wire answers `false`, and another runner's call is
/// unavailable too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_undefined_hooks_are_unavailable_and_another_runner_is_too() {
    let golden = tracer();
    let world = build_world(TRACER, &golden).unwrap();
    let hooks = NileHooks::new(Arc::new(world.source(false)));
    let unavailable: Result<(), HookError> = Err(HookError("unavailable"));
    assert_eq!(hooks.set_presence(RunnerName::Nile, "a").await, unavailable);
    assert_eq!(hooks.clear_presence(RunnerName::Nile).await, unavailable);
    assert_eq!(
        hooks
            .persist_bottle_wine_version(RunnerName::Nile, "a", json!({}))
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

/// `force_uninstall` is not a bare `true`: nile's own `installed.json` no longer lists the game afterwards.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn force_uninstall_drops_the_game_from_installed_json() {
    let golden = golden_cases(FAMILY)
        .into_iter()
        .find(|(name, _)| name == "force_uninstall--darwin--installed")
        .unwrap()
        .1;
    let world = build_world("force_uninstall--darwin--installed", &golden).unwrap();
    let before = std::fs::read_to_string(&world.ctx.paths.installed_json).unwrap();
    assert!(before.contains(launch_golden::APP), "{before}");
    let hooks = NileHooks::new(Arc::new(world.source(false)));
    hooks
        .force_uninstall(RunnerName::Nile, launch_golden::APP)
        .await
        .unwrap();
    let after = std::fs::read_to_string(&world.ctx.paths.installed_json).unwrap();
    assert!(!after.contains(launch_golden::APP), "{after}");
}

/// Each named difference is applied to the case it names, and to no other: the rewrite changes the golden.
#[test]
fn every_delta_changes_the_case_it_names_and_only_that_one() {
    const DELTA_CASES: [&str; 3] = [
        "launch_facts--darwin--unknown-game",
        "launch--linux--threw",
        "force_uninstall--darwin--installed",
    ];
    for (id, golden) in golden_cases(FAMILY) {
        let mut expected = golden.clone();
        apply_deltas(&id, &mut expected);
        assert_eq!(
            expected != golden,
            DELTA_CASES.contains(&id.as_str()),
            "{id}: a delta applied (or missing)"
        );
    }
}

#[test]
fn deltas_json_names_exactly_the_differences_this_replay_knows() {
    let path = golden_dir(FAMILY).join("deltas.json");
    let deltas: Value = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap(),
        Err(_) => json!({}),
    };
    let mut keys: Vec<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let mut known = DELTAS.to_vec();
    known.sort_unstable();
    assert_eq!(keys, known);
    for (key, reason) in deltas.as_object().unwrap() {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key} has no reason"
        );
    }
}
