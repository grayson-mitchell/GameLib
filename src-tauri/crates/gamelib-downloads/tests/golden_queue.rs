//! The Rust replay of `golden/queue` (93-06 recorded it from the real TypeScript download queue),
//! through the assembled actor over a real store row.

mod common;

use std::time::Duration;

use common::fakes::{park, replay_scenario, Scenario};
use serde_json::json;

const FAMILY: &str = "queue";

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
