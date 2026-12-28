//! The Rust replay of `golden/queue` (93-06 recorded it from the real TypeScript download queue),
//! through the assembled actor over a real store row.

mod common;

use std::time::Duration;

use common::fakes::{on_paused_runtime, park, replay_scenario, Scenario};
use gamelib_downloads::handle::Command;
use serde_json::{json, Value};

const FAMILY: &str = "queue";

/// The cases of `golden/queue`, equal to the MANIFEST's floor. A later edit may raise this, never
/// lower it.
const QUEUE_FLOOR: usize = 29;

/// The cases whose replay differs from the TS recording, each with its reason in `deltas.json`.
const DELTA_CASES: &[&str] = &[
    "cancel_at_first_tick",
    "cancel_removes_install_dlcs",
    "offline_while_user_paused",
    "pause_persisted_head_before_startup",
    "pause_then_resume",
    "quirk_enqueue_in_startup_window",
    "quirk_pause_stale_current",
    "quirk_resume_before_abort_settled",
    "quit_mid_download_today",
    "startup_offline_today",
    "user_pause_then_restart_today",
];

#[test]
fn delta_cases_are_the_documented_ones() {
    let deltas = common::deltas(FAMILY);
    let deltas = deltas.as_object().unwrap();
    let mut keys: Vec<&str> = deltas.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, DELTA_CASES);
    for (case, delta) in deltas {
        assert!(
            delta["why"].as_str().is_some_and(|why| !why.is_empty()),
            "{case} has no prose"
        );
    }
}

#[test]
fn every_golden_replays_equal() {
    let cases = common::cases(FAMILY, QUEUE_FLOOR);
    let deltas = common::deltas(FAMILY);
    for case in deltas.as_object().unwrap().keys() {
        assert!(
            cases.iter().any(|(name, _)| name == case),
            "deltas.json names {case}, which is no case"
        );
    }
    for (name, golden) in cases {
        on_paused_runtime(move || async move { replay_scenario(FAMILY, &name, &golden).await });
    }
}

/// The app names in one list of an `info` answer.
fn apps(info: &Value, list: &str) -> Vec<String> {
    let elements = info[list].as_array().unwrap().iter();
    elements
        .map(|e| e["params"]["appName"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test(start_paused = true)]
async fn info_empty_is_idle() {
    let scenario = Scenario::new(&json!({}));
    park().await;
    assert_eq!(
        scenario.info(),
        json!({ "elements": [], "finished": [], "state": "idle" })
    );
}

#[tokio::test(start_paused = true)]
async fn resume_on_empty_changes_nothing() {
    let scenario = Scenario::new(&json!({}));
    scenario.run(Command::Resume).await;
    assert_eq!(scenario.fakes.recorder.take(), Vec::<Value>::new());
    assert_eq!(scenario.file(), Value::Null);
    assert_eq!(
        scenario.info(),
        json!({ "elements": [], "finished": [], "state": "idle" })
    );
}

#[tokio::test(start_paused = true)]
async fn fifo_order_and_finished_order() {
    let scenario = Scenario::new(&json!({}));
    for app in ["a", "b", "c"] {
        scenario.enqueue(app, "gog").await;
    }
    assert_eq!(apps(&scenario.info(), "elements"), ["a", "b", "c"]);
    for (index, app) in ["a", "b", "c"].into_iter().enumerate() {
        // Only the head runs, and the next one starts when it finishes.
        assert_eq!(
            scenario.fakes.runner.pending(),
            [format!("install:gog:{app}")]
        );
        scenario
            .settle(app, if index == 1 { "error" } else { "done" })
            .await;
    }
    let info = scenario.info();
    assert_eq!(apps(&info, "elements"), Vec::<String>::new());
    assert_eq!(apps(&info, "finished"), ["a", "b", "c"]);
    assert_eq!(info["state"], "idle");
}

#[tokio::test(start_paused = true)]
async fn dedupe_replaces_in_place() {
    let scenario = Scenario::new(&json!({}));
    for app in ["a", "b", "c"] {
        scenario.enqueue(app, "gog").await;
    }
    let mut again = common::fakes::element_value("b", "gog");
    again["params"]["branch"] = json!("beta");
    scenario
        .run(Command::Enqueue {
            element: again.clone().into(),
        })
        .await;
    let info = scenario.info();
    assert_eq!(apps(&info, "elements"), ["a", "b", "c"]);
    assert_eq!(info["elements"][1], again);
    // The same app under another runner is another entry.
    scenario.enqueue("b", "nile").await;
    assert_eq!(apps(&scenario.info(), "elements"), ["a", "b", "c", "b"]);
}

#[tokio::test(start_paused = true)]
async fn pause_mid_run_keeps_head() {
    let scenario = Scenario::new(&json!({}));
    scenario.enqueue("a", "gog").await;
    scenario.enqueue("b", "gog").await;
    let token = scenario.fakes.runner.cancel_token("a");
    scenario.fakes.recorder.take();

    // Handled while the run is in flight: the runner has not answered yet.
    scenario.run(Command::Pause).await;
    assert_eq!(scenario.fakes.runner.pending(), ["install:gog:a"]);
    let effects = scenario.fakes.recorder.take();
    assert_eq!(effects[0]["kind"], "abort");
    assert_eq!(effects[1]["op"], "stop");
    assert!(token.is_cancelled());
    assert_eq!(scenario.info()["state"], "paused");

    scenario.settle("a", "abort").await;
    // `a` stays queued, behind the download that runs now.
    let info = scenario.info();
    assert_eq!(apps(&info, "elements"), ["b", "a"]);
    assert_eq!(info["finished"], json!([]));
    assert_eq!(info["state"], "running");
    assert_eq!(scenario.fakes.runner.pending(), ["install:gog:b"]);
}

#[tokio::test(start_paused = true)]
async fn single_enqueue_runs_and_finishes() {
    let name = "single_enqueue_runs_and_finishes";
    replay_scenario(FAMILY, name, &common::case(FAMILY, name)).await;
}

// D-15. An exit's drain sees the run and cancels it, and stops seeing it once it has settled.
#[tokio::test(start_paused = true)]
async fn run_holds_shutdown_registrant() {
    // A drain cancels the token for good, so the run has to be in flight before the first one.
    let scenario = Scenario::new(&json!({}));
    let shutdown = scenario.fakes.ctx.shutdown.clone();
    scenario.enqueue("a", "gog").await;
    assert_eq!(scenario.fakes.runner.pending(), ["install:gog:a"]);
    let token = scenario.fakes.runner.cancel_token("a");
    assert!(!token.is_cancelled());

    assert_eq!(shutdown.drain(Duration::ZERO), ["downloads-run"]);
    assert!(token.is_cancelled());

    scenario.settle("a", "abort").await;
    park().await;
    assert_eq!(shutdown.drain(Duration::ZERO), Vec::<&str>::new());
    // The exit cancelled it, so it is still queued and is not history.
    let info = scenario.info();
    assert_eq!(info["elements"][0]["params"]["appName"], "a");
    assert_eq!(info["finished"], json!([]));
    assert_eq!(info["state"], "idle");
}
