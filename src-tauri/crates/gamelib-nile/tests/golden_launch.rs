//! The Rust replay of `golden/launch` (92.2-10 recorded it from the deployed `NileGame.launch`, driven the way production
//! drives it, D-13): through [`gamelib_nile::launch::nile_launch`] over a fake profile with the game seeded in nile's own
//! `library.json` and `installed.json`.
//!
//! The launcher steps and the nile runner are SCRIPTED (`replyNote`: the replies are synthetic, D-05): they answer what the TS
//! rig's launcher and transport answered and record each call in the TS shape. What is pinned is what the launch does with
//! them: the order, the arguments each step is handed, the runner call (its binary, directory, wrappers, environment, log
//! message prefix, abort id and spawn class), the status frame, the dialog, the general log, the game's own log and its
//! rotation.
//!
//! Every comparison is proved able to fail by editing a copy of a case (82 D-05).
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod launch_golden;

use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_nile::launch::{nile_launch, LaunchArguments, LaunchRequest};
use gamelib_nile::testing::golden_cases;
use launch_golden::{build_world, compare_effects, same_on_host, World};
use serde_json::{json, Value};

const FAMILY: &str = "launch";
/// The tracer case: the first wine launch on macOS.
const TRACER: &str = "wine--darwin";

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

async fn run_case(name: &str, golden: &Value) -> Result<(), String> {
    let world = build_world(name, golden)?;
    let entry = golden["entry"].as_str().unwrap_or_default();
    let steps = world.steps.as_ref();
    let ctx = &world.ctx;

    let got = match entry {
        "answerFunnelHook launch" => nile_launch(ctx, steps, request_of(&world)).await.to_value(),
        other => {
            return Err(format!(
                "{name}: an entry this replay does not know: {other}"
            ))
        }
    };

    let want = &golden["result"]["returned"];
    check(same_on_host(&got, want), || {
        format!("{name}: answered {got}, the recording answered {want}")
    })?;
    check(golden["threw"].is_null(), || {
        format!("{name}: the recording threw {}", golden["threw"])
    })?;
    compare_effects(name, &world, golden, false)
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

/// A comparison that cannot fail proves nothing (82 D-05): editing a copy of a case makes the replay fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_recording_fails_the_replay() {
    let golden = tracer();
    for edit in [
        |g: &mut Value| g["result"]["returned"]["rotated"] = json!(false),
        |g: &mut Value| g["runnerCalls"][0]["runner"]["bin"] = json!("other"),
        |g: &mut Value| g["runnerCalls"][0]["spawnClass"] = json!("helper"),
        |g: &mut Value| g["runnerCalls"][0]["logMessagePrefix"] = json!("Launching x"),
        |g: &mut Value| g["runnerCalls"][0]["abortId"] = json!("other"),
        |g: &mut Value| g["statusUpdates"] = json!([]),
        |g: &mut Value| g["logs"][0]["text"] = json!("x"),
        |g: &mut Value| g["timeline"] = json!([]),
        |g: &mut Value| g["rust"] = json!([]),
        |g: &mut Value| g["launcherCalls"][1]["step"] = json!("setupEnvVars"),
    ] {
        let mut copy = golden.clone();
        edit(&mut copy);
        assert!(
            run_case(TRACER, &copy).await.is_err(),
            "an edited recording passed"
        );
    }
}

/// The game is a `SpawnClass::Game` child (D-05, D-17): the recorded runner call says so, and so does what the crate asked the
/// runner for.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_game_is_a_game_class_child() {
    let golden = tracer();
    for call in golden["runnerCalls"].as_array().into_iter().flatten() {
        assert_eq!(call["spawnClass"], json!("game"));
    }
    let world = build_world(TRACER, &golden).unwrap();
    nile_launch(&world.ctx, world.steps.as_ref(), request_of(&world)).await;
    let classes = world.records.spawn_classes.lock().unwrap().clone();
    assert_eq!(
        classes,
        vec![gamelib_launch::runner::call_runner::SpawnClassArg::Game]
    );
}
