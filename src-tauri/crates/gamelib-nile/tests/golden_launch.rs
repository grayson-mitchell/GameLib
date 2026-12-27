//! The Rust replay of `golden/launch` (92.2-10 recorded it from the deployed `NileGame.launch` and `NileGame.stop`, driven the
//! way production drives them, D-13): the funnel's `launch` through [`gamelib_nile::launch::nile_launch`] and the stop through
//! [`gamelib_nile::launch::nile_stop_game`], both over a fake profile with the game seeded in nile's own `library.json` and
//! `installed.json`.
//!
//! The launcher steps and the nile runner are SCRIPTED (`replyNote`: the replies are synthetic, D-05, except the three
//! `launch-real` cases, which feed the real `launch` capture of 92.2-06 and its twins): they answer what the TS rig's launcher and
//! transport answered and record each call in the TS shape. What is pinned is what the launch does with them: the order, the
//! arguments each step is handed, the runner call (its binary, directory, wrappers, environment, log message prefix, abort id and
//! spawn class), the status frame, the dialog, the general log, the game's own log and its rotation.
//!
//! `golden/launch/deltas.json` names every difference between the recording and the Rust (D-13): each is a case whose expected
//! answer the replay rewrites in one named place ([`apply_deltas`]), and the tests that read the file prove the two agree.
//!
//! Every comparison is proved able to fail by editing a copy of a case (82 D-05).
#![cfg(feature = "harness")]

mod launch_golden;

use gamelib_engine::testing::FixedClock;
use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_launch::runner::call_runner::note_handler_verdict;
use gamelib_launch::runner::error_handler::HandlerVerdict;
use gamelib_nile::launch::{nile_launch, nile_stop_game, LaunchArguments, LaunchRequest};
use gamelib_nile::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use launch_golden::{
    build_world, build_world_on_clock, compare_effects, did_not_start, expect_did_not_start_dialog,
    same_on_host, World,
};
use serde_json::{json, Value};

const FAMILY: &str = "launch";
/// The tracer case: the first wine launch on macOS.
const TRACER: &str = "wine--darwin";
/// The count of cases 92.2-10 recorded and 92.2-19 fed the real launch capture to; lowering the committed MANIFEST alone cannot
/// weaken the guard.
const LAUNCH_FLOOR: usize = 51;

/// The differences `deltas.json` names; the file holds exactly these.
const DELTAS: [&str; 4] = [
    "nile-proton-wrapper-has-no-leading-space",
    "nile-launch-aborted-names-no-undefined",
    "nile-launch-failure-says-the-game-did-not-start",
    "nile-launch-disable-umu-ignored",
];

/// What the golden expects after the named differences: each rewrite is one case's, documented in `deltas.json`. A case can be
/// in several.
fn apply_deltas(id: &str, expected: &mut Value) {
    delta_proton_wrapper(id, expected);
    delta_aborted_without_reason(id, expected);
    delta_did_not_start(id, expected);
    delta_disable_umu_ignored(id, expected);
}

/// `nile-launch-disable-umu-ignored` (quick 261227-k0y): the Disable umu setting is retired and a saved `true` is not read,
/// so this case launches as its sibling without the setting does. The recorded input keeps it.
fn delta_disable_umu_ignored(id: &str, expected: &mut Value) {
    if id != "umu-disabled--linux" {
        return;
    }
    let (_, sibling) = case_named("umu-gameid--linux");
    expected["runnerCalls"] = sibling["runnerCalls"].clone();
    expected["timeline"] = sibling["timeline"].clone();
    let calls = sibling["rust"].as_array().expect("the sibling's calls");
    let at = calls
        .iter()
        .position(|call| call["channel"] == "info_umu_get")
        .expect("the sibling asks for the umu id");
    expected["rust"]
        .as_array_mut()
        .expect("the case's calls")
        .insert(at, calls[at].clone());
}

/// `nile-launch-failure-says-the-game-did-not-start` (G-92.2-2): a launch that failed before the game ran, or right as
/// it started, says so in one dialog. The TS only logged it. The `launch-real` cases replay a run that ended on a
/// signal, so their run ended with an error too.
fn delta_did_not_start(id: &str, expected: &mut Value) {
    if !matches!(
        id,
        "runner-error--darwin"
            | "runner-error--linux"
            | "runner-error--win32"
            | "launcher-throws--darwin"
            | "settings-reject--darwin"
            | "launch-real--darwin"
            | "launch-real--linux"
            | "launch-real--win32"
    ) {
        return;
    }
    expect_did_not_start_dialog(expected);
}

/// `nile-launch-aborted-names-no-undefined`: a wine prepare that failed with no reason wrote `Launch aborted: undefined` to the
/// game's log (the TS interpolated the missing reason); the Rust line is `Launch aborted`. Case:
/// wine-prepare-fails-silent--linux.
fn delta_aborted_without_reason(id: &str, expected: &mut Value) {
    if id != "wine-prepare-fails-silent--linux" {
        return;
    }
    for line in expected["writerLines"].as_array_mut().into_iter().flatten() {
        if line["text"] == "Launch aborted: undefined" {
            line["text"] = json!("Launch aborted");
        }
    }
    for event in expected["timeline"].as_array_mut().into_iter().flatten() {
        if event == "writer ERROR Launch aborted: undefined" {
            *event = json!("writer ERROR Launch aborted");
        }
    }
}

/// `nile-proton-wrapper-has-no-leading-space`: the TS handed nile `--wrapper ' "<proton>" waitforexitandrun'` for a proton launch
/// with no umu and no wrappers; the Rust value starts at the quote. Cases: wine-proton--linux, umu-not-installed--linux.
fn delta_proton_wrapper(id: &str, expected: &mut Value) {
    if !matches!(id, "wine-proton--linux" | "umu-not-installed--linux") {
        return;
    }
    for call in expected["runnerCalls"].as_array_mut().into_iter().flatten() {
        let Some(parts) = call["commandParts"].as_array_mut() else {
            continue;
        };
        let Some(at) = parts.iter().position(|part| part == "--wrapper") else {
            continue;
        };
        if let Some(value) = parts.get_mut(at + 1) {
            if let Some(text) = value.as_str() {
                *value = Value::String(text.trim_start_matches(' ').to_string());
            }
        }
    }
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

/// The funnel's `launch` frame for a case: the log hand-off the case set (the default is a writer that is on and owes the
/// rotation), the launch option and the caller's arguments.
fn request_of(world: &World) -> LaunchRequest {
    let input = &world.input;
    let log = &input["launch"]["log"];
    let wire = LogHandOffWire {
        target: LogTargetWire {
            kind: "game",
            app_name: launch_golden::APP.to_string(),
            runner: "nile",
            log_type: "launch",
        },
        disabled: log["disabled"].as_bool().unwrap_or(false),
        rotate: log["rotate"].as_bool().unwrap_or(true),
    };
    LaunchRequest {
        app_name: launch_golden::APP.to_string(),
        launch_arguments: serde_json::from_value::<LaunchArguments>(
            input["launch"]["launchArguments"].clone(),
        )
        .ok(),
        args: input["launch"]["args"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|a| a.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        no_gui: false,
        log: wire.to_runner_hand_off(),
        host: world.host.clone(),
    }
}

/// Runs the entry a case recorded and answers what it returned.
async fn run_entry(world: &World, name: &str, entry: &str) -> Result<Value, String> {
    let steps = world.steps.as_ref();
    let ctx = &world.ctx;
    match entry {
        "answerFunnelHook launch" => {
            Ok(nile_launch(ctx, steps, request_of(world)).await.to_value())
        }
        "NileGame.stop" => {
            // `stop(stopWine = true)`: the argument is the case's, true when it passed none.
            let stop_wine = world.input["stopWine"].as_bool().unwrap_or(true);
            nile_stop_game(ctx, steps, launch_golden::APP, stop_wine).await;
            Ok(Value::Null)
        }
        other => Err(format!(
            "{name}: an entry this replay does not know: {other}"
        )),
    }
}

async fn replay_case(name: &str, golden: &Value) -> Result<(), String> {
    let world = build_world(name, golden)?;
    let entry = golden["entry"].as_str().unwrap_or_default();
    let got = run_entry(&world, name, entry).await?;

    let mut expected = golden.clone();
    apply_deltas(name, &mut expected);

    let want = &expected["result"]["returned"];
    check(same_on_host(&got, want), || {
        format!("{name}: answered {got}, the recording answered {want}")
    })?;
    check(expected["threw"].is_null(), || {
        format!("{name}: the recording threw {}", expected["threw"])
    })?;
    compare_effects(name, &world, &expected, false)
}

// ---------------------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------------------

/// Every case of the slice (`deltas.json` is the list of differences, not a case; `golden_cases` leaves it out).
fn cases() -> Vec<(String, Value)> {
    golden_cases(FAMILY)
}

fn case_named(name: &str) -> (String, Value) {
    cases()
        .into_iter()
        .find(|(id, _)| id == name)
        .unwrap_or_else(|| panic!("no case {name}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tracer_case_replays() {
    let (id, golden) = case_named(TRACER);
    replay_case(&id, &golden)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_launch_golden_replays() {
    let all = cases();
    let mut failures = Vec::new();
    for (id, golden) in &all {
        if let Err(error) = replay_case(id, golden).await {
            failures.push(format!("{id}: {error}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    let (count, floor) = manifest_of(&golden_dir(FAMILY));
    assert_eq!(count, all.len(), "MANIFEST count");
    assert_eq!(floor, LAUNCH_FLOOR, "MANIFEST floor");
    assert_floor("launch", all.len(), floor);
}

/// The vacuous-pass guard: the manifest counts the case files on disk and the floor is the one the oracle records.
#[test]
fn the_manifest_counts_the_case_files_and_the_floor_holds() {
    let (count, floor) = manifest_of(&golden_dir(FAMILY));
    assert_eq!(count, cases().len(), "MANIFEST count");
    assert_eq!(floor, LAUNCH_FLOOR, "MANIFEST floor");
    assert!(
        count >= LAUNCH_FLOOR,
        "the corpus holds {count}, below the floor of {LAUNCH_FLOOR}"
    );
}

/// The real launch capture of 92.2-06 and its twins are fed to the launch (the carry-forward): one case per platform names
/// the transcript, and the replay answers what that transcript's exit says (SIGTERM at the capture's cap: not launched).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_launch_capture_is_fed_on_every_platform() {
    for (platform, transcript) in [
        ("darwin", "launch"),
        ("linux", "launch--linux"),
        ("win32", "launch--win32"),
    ] {
        let (id, golden) = case_named(&format!("launch-real--{platform}"));
        assert_eq!(golden["reply"][0]["transcript"], json!(transcript), "{id}");
        assert_eq!(
            golden["result"]["returned"],
            json!({ "launched": false, "rotated": true }),
            "{id}"
        );
        replay_case(&id, &golden)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        // The error line is the transcript's own exit, so a replay that fed another capture would not say SIGTERM.
        let lines = golden["logs"].to_string();
        assert!(
            lines.contains("Error launching game: Process terminated with signal SIGTERM"),
            "{id}: {lines}"
        );
    }
}

/// A named edit of a golden case.
type Edit<'a> = (&'a str, &'a dyn Fn(&mut Value));

/// Each comparison can fail: the tracer, edited, is refused, and the failure names the field.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_case_fails_each_comparison() {
    let (id, golden) = case_named(TRACER);
    let edits: [Edit; 11] = [
        ("answer", &|g| {
            g["result"]["returned"]["launched"] = json!(false)
        }),
        ("rotation", &|g| {
            g["result"]["returned"]["rotated"] = json!(false)
        }),
        ("runner bin", &|g| {
            g["runnerCalls"][0]["runner"]["bin"] = json!("other")
        }),
        ("spawn class", &|g| {
            g["runnerCalls"][0]["spawnClass"] = json!("helper")
        }),
        ("message prefix", &|g| {
            g["runnerCalls"][0]["logMessagePrefix"] = json!("Launching x")
        }),
        ("abort id", &|g| {
            g["runnerCalls"][0]["abortId"] = json!("other")
        }),
        ("status update", &|g| g["statusUpdates"] = json!([])),
        ("log line", &|g| g["logs"][0]["text"] = json!("x")),
        ("call order", &|g| g["timeline"] = json!([])),
        ("rust channel", &|g| g["rust"] = json!([])),
        ("launcher call", &|g| {
            g["launcherCalls"][1]["step"] = json!("setupEnvVars")
        }),
    ];
    for (what, edit) in edits {
        let mut edited = golden.clone();
        edit(&mut edited);
        assert!(
            replay_case(&id, &edited).await.is_err(),
            "an edited {what} still replayed"
        );
    }
}

/// The stop is compared too: an edited stop case fails.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edited_stop_case_fails() {
    let (id, golden) = case_named("stop-wineserver--linux");
    // Each edit names the comparison it must fail, by the field the failure text opens with (WR-11): the wineserver spawn's
    // timeout is compared as part of `spawnAsync`.
    let edits: [Edit; 4] = [
        ("spawnAsync", &|g| {
            g["spawnAsync"][0]["opts"]["timeout"] = json!(1)
        }),
        ("rust", &|g| g["rust"][0]["args"][0]["key"] = json!("other")),
        ("logs", &|g| g["logs"] = json!([])),
        ("timeline", &|g| g["timeline"] = json!([])),
    ];
    replay_case(&id, &golden)
        .await
        .unwrap_or_else(|e| panic!("{id} unedited: {e}"));
    for (what, edit) in edits {
        let mut edited = golden.clone();
        edit(&mut edited);
        let error = replay_case(&id, &edited).await.expect_err(what);
        assert!(
            error.starts_with(&format!("{id}: {what} was ")),
            "an edited {what} failed for another reason: {error}"
        );
    }
}

/// The game is a `SpawnClass::Game` child (D-05, D-17): every recorded launch runner call says so, and so does what the crate
/// asked the runner for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_game_is_a_game_class_child() {
    let (id, golden) = case_named(TRACER);
    for call in golden["runnerCalls"].as_array().into_iter().flatten() {
        assert_eq!(call["spawnClass"], json!("game"));
    }
    let world = build_world(&id, &golden).unwrap();
    nile_launch(&world.ctx, world.steps.as_ref(), request_of(&world)).await;
    let classes = world.records.spawn_classes.lock().unwrap().clone();
    assert_eq!(
        classes,
        vec![gamelib_launch::runner::call_runner::SpawnClassArg::Game]
    );
}

/// Each named difference is applied to the case it names, and to no other: the rewrite changes the golden.
#[test]
fn every_delta_changes_the_case_it_names_and_only_that_one() {
    const DELTA_CASES: [&str; 12] = [
        "runner-error--darwin",
        "runner-error--linux",
        "runner-error--win32",
        "launcher-throws--darwin",
        "settings-reject--darwin",
        "launch-real--darwin",
        "launch-real--linux",
        "launch-real--win32",
        "wine-prepare-fails-silent--linux",
        "wine-proton--linux",
        "umu-not-installed--linux",
        "umu-disabled--linux",
    ];
    for (id, golden) in cases() {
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

// ---------------------------------------------------------------------------------------------------------
// The "didn't start" dialog (G-92.2-2)
// ---------------------------------------------------------------------------------------------------------

const RUNNER_ERROR: &str = "runner-error--darwin";

/// Runs the case with the runner noting `verdict` for the game's run, answering the dialogs shown.
async fn dialogs_of(world: &World, verdict: Option<HandlerVerdict>) -> Value {
    *world.runner.verdict.lock().unwrap() = verdict;
    let outcome = nile_launch(&world.ctx, world.steps.as_ref(), request_of(world)).await;
    assert!(!outcome.launched);
    Value::Array(world.recorded.dialogs.lock().unwrap().clone())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_run_says_the_game_did_not_start_unless_its_handler_already_spoke() {
    let (id, golden) = case_named(RUNNER_ERROR);
    for (verdict, want) in [
        (HandlerVerdict::Shown, json!([])),
        (HandlerVerdict::Ignored, json!([did_not_start()])),
        (HandlerVerdict::Nothing, json!([did_not_start()])),
    ] {
        let world = build_world(&id, &golden).unwrap();
        assert_eq!(dialogs_of(&world, Some(verdict)).await, want, "{verdict:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_game_that_ran_past_the_bound_and_then_failed_gets_no_dialog() {
    let (id, golden) = case_named(RUNNER_ERROR);
    let world = build_world_on_clock(
        &id,
        &golden,
        std::sync::Arc::new(FixedClock::stepping(1_700_000_000_000, 20_000)),
    )
    .unwrap();
    assert_eq!(dialogs_of(&world, None).await, json!([]));
}

/// An install or update under the same abort id may have left a verdict: the launch forgets it before anything can
/// fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_left_over_verdict_does_not_silence_a_launch_that_fails_before_its_run() {
    let (id, golden) = case_named("launcher-throws--darwin");
    let world = build_world(&id, &golden).unwrap();
    note_handler_verdict(&world.ctx.launch, launch_golden::APP, HandlerVerdict::Shown);
    assert_eq!(dialogs_of(&world, None).await, json!([did_not_start()]));
}

/// Known-fix or caller arguments end the argv in `--` and a tail: the verdict is read under the abort id the run
/// names (the app), not under the argv's last part.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_launch_with_a_tail_reads_the_verdict_under_its_abort_id() {
    let (id, mut golden) = case_named(RUNNER_ERROR);
    golden["input"]["launch"]["args"] = json!(["-tail-argument"]);
    for (verdict, want) in [(HandlerVerdict::Shown, 0), (HandlerVerdict::Nothing, 1)] {
        let world = build_world(&id, &golden).unwrap();
        let dialogs = dialogs_of(&world, Some(verdict)).await;
        assert_eq!(
            dialogs.as_array().map(Vec::len),
            Some(want),
            "{verdict:?}: {dialogs}"
        );
        let calls = world.records.runner_calls.lock().unwrap();
        let parts = &calls[0]["commandParts"];
        assert_eq!(
            parts.as_array().and_then(|p| p.last()),
            Some(&json!("-tail-argument"))
        );
        assert_eq!(calls[0]["abortId"], json!(launch_golden::APP));
    }
}
