//! The Rust replay of `golden/run` (93-06 recorded it from the real TypeScript download manager),
//! over `run_element` and `process_notification`.
//!
//! Every case was recorded through the whole TS queue. This replay compares the effects the run
//! sequence and the notification own: the runner's statuses, notifications, dialogs, their log
//! lines, the runner calls and the host calls. The queue's own effects (store writes, queue sends,
//! its statuses and log lines, what pause does) are filtered out of the golden here, and a minimal
//! driver stands in for the queue: it starts the head, and on a settle notifies and takes the next.

mod common;

use std::collections::VecDeque;
use std::time::Duration;

use gamelib_downloads::element;
use gamelib_downloads::notify::process_notification;
use gamelib_downloads::ports::RunOutcome;
use gamelib_downloads::run::run_element;
use gamelib_downloads::watchdog::WatchdogEvent;
use gamelib_store::json::Json;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use common::assert_json_eq;
use common::fakes::{park, Fakes};

const FAMILY: &str = "run";

/// Log lines of the TS queue itself, by how they end.
const QUEUE_LOG_LINES: &[&str] = &[
    " was added to the download queue.",
    " added to download manager finished.",
    " removed from download manager.",
];

/// Whether `effect`, recorded during a step of kind `step`, is the run sequence's or the
/// notification's. A kind this does not know is a failure, so nothing is dropped unseen.
fn owned(effect: &Value, step: &str) -> bool {
    match effect["kind"].as_str().unwrap() {
        "notify" | "dialog" | "raiseWindow" | "fileRemoved" => true,
        "store" => false,
        // A pause's abort and stop are the queue's.
        "abort" => step != "pause",
        "runner" => match effect["op"].as_str().unwrap() {
            "install" | "update" => true,
            "stop" => step != "pause",
            "getInstallInfo" => false,
            other => panic!("unclassified runner call {other}"),
        },
        "rust" => match effect["channel"].as_str().unwrap() {
            "launch_epic_service_offline" | "knownfix_fetch_remote" => true,
            "steamcm_store_appdetails" | "steaminstall_queue_head_installed" => false,
            other => panic!("unclassified channel {other}"),
        },
        "emit" | "event" => match effect["channel"].as_str().unwrap() {
            "changedDMQueueInformation" => false,
            // The queue's two statuses: `queued` on enqueue, and the runner-less `done` on removal.
            "gameStatusUpdate" => {
                let payload = &effect["args"][0];
                payload.get("runner").is_some() && payload["status"] != json!("queued")
            }
            other => panic!("unclassified channel {other}"),
        },
        "log" => {
            let text = effect["text"].as_str().unwrap();
            match effect["prefix"].as_str().unwrap() {
                // The Steam size lookup at enqueue.
                "Steam" => false,
                "DownloadManager" | "Backend" => {
                    !QUEUE_LOG_LINES.iter().any(|end| text.ends_with(end))
                }
                other => panic!("unclassified log prefix {other}"),
            }
        }
        other => panic!("unclassified effect {other}"),
    }
}

struct Running {
    task: JoinHandle<RunOutcome>,
    events: mpsc::Sender<WatchdogEvent>,
}

/// What stands in for the queue: a FIFO of elements and at most one run.
#[derive(Default)]
struct Driver {
    queue: VecDeque<Json>,
    running: Option<Running>,
    paused: bool,
}

impl Driver {
    /// Runs the queue on until it waits for something: a runner's answer, time, or nothing at all.
    async fn pump(&mut self, fakes: &Fakes) {
        loop {
            park().await;
            match &self.running {
                Some(running) if running.task.is_finished() => {
                    let outcome = self.running.take().unwrap().task.await.unwrap();
                    let head = self.queue.front().unwrap();
                    process_notification(&fakes.ctx, head, &outcome, self.paused);
                    if self.paused {
                        return;
                    }
                    self.queue.pop_front();
                }
                None if !self.paused && !self.queue.is_empty() => {
                    let head = self.queue.front().unwrap().clone();
                    let ctx = fakes.ctx.clone();
                    let (events, events_rx) = mpsc::channel(64);
                    let task = tokio::spawn(async move {
                        let kind = element::kind(&head).unwrap();
                        run_element(&ctx, &head, kind, CancellationToken::new(), events_rx).await
                    });
                    self.running = Some(Running { task, events });
                }
                _ => return,
            }
        }
    }

    async fn apply(&mut self, fakes: &Fakes, step: &Value) {
        match step["do"].as_str().unwrap() {
            "enqueue" => self.queue.push_back(Json::from(step["element"].clone())),
            "pause" => self.paused = true,
            "info" => {}
            "advance" => {
                tokio::time::advance(Duration::from_millis(step["ms"].as_u64().unwrap())).await
            }
            "settle" => fakes
                .runner
                .settle(step["appName"].as_str().unwrap(), &step["result"]),
            "progress" => {
                let app_name = step["appName"].as_str().unwrap().to_owned();
                let status = json!({
                    "appName": app_name, "status": "installing", "progress": step["payload"]
                });
                self.send(WatchdogEvent::Progress { app_name, status })
                    .await;
            }
            "awaiting" => {
                self.send(WatchdogEvent::AwaitingUser {
                    app_name: step["appName"].as_str().unwrap().to_owned(),
                    awaiting: step["value"].as_bool().unwrap(),
                })
                .await;
            }
            other => panic!("unknown step {other}"),
        }
    }

    async fn send(&self, event: WatchdogEvent) {
        let running = self.running.as_ref().expect("an event needs a run");
        running.events.send(event).await.unwrap();
    }
}

/// Replays one case and compares it, step by step, with what the TS recorded.
async fn replay(name: &str, golden: &Value) {
    let mut fakes = Fakes::for_input(&golden["input"]);
    let mut driver = Driver::default();
    let inputs = golden["input"]["steps"].as_array().unwrap();
    let recorded = golden["steps"].as_array().unwrap();
    assert_eq!(inputs.len(), recorded.len());
    for (index, (step, want)) in inputs.iter().zip(recorded).enumerate() {
        driver.apply(&fakes, step).await;
        driver.pump(&fakes).await;
        fakes.record_removed_files();
        let kind = step["do"].as_str().unwrap();
        let want: Vec<Value> = want["effects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|effect| owned(effect, kind))
            .cloned()
            .collect();
        let got = fakes.recorder.take();
        assert_json_eq(
            &format!("{name}, step {index} ({kind})"),
            &Value::Array(got),
            &Value::Array(want),
        );
    }
    assert_eq!(
        json!(fakes.runner.pending()),
        golden["pending"],
        "{name}: the runner calls left unanswered"
    );
}

#[tokio::test(start_paused = true)]
async fn install_done_toast() {
    replay(
        "install_done_toast",
        &common::case(FAMILY, "install_done_toast"),
    )
    .await;
}
