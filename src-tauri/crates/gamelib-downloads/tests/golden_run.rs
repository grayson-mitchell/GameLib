//! The Rust replay of `golden/run` (93-06 recorded it from the real TypeScript download manager),
//! over `run_element` and `process_notification`.
//!
//! Every case was recorded through the whole TS queue. This replay compares the effects the run
//! sequence and the notification own: the runner's statuses, notifications, dialogs, their log
//! lines, the runner calls and the host calls. The queue's own effects (store writes, queue sends,
//! its statuses and log lines, what pause does) are filtered out of the golden here, and a minimal
//! driver stands in for the queue: it starts the head, and on a settle notifies and takes the next.
//!
//! [`run_family_full_order`] replays the same cases again, through the assembled actor and with
//! nothing filtered out: the queue's effects are compared too, in the recorded order.

mod common;

use std::collections::VecDeque;
use std::time::Duration;

use gamelib_downloads::element::{self, DmStatus};
use gamelib_downloads::notify::process_notification;
use gamelib_downloads::ports::RunOutcome;
use gamelib_downloads::run::{run_element, RunKind, UNWIND_REGISTRANT};
use gamelib_downloads::watchdog::{WatchdogEvent, INSTALL_NO_PROGRESS_TIMEOUT};
use gamelib_store::json::Json;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use common::assert_json_eq;
use common::fakes::{on_paused_runtime, park, replay_scenario, Fakes};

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

/// Applies the case's entry in `deltas.json`, if it has one, to one recorded effect. Answers
/// whether it changed the effect.
fn apply_delta(effect: &mut Value, delta: &Value) -> bool {
    let prefix = &delta["logPrefix"];
    if prefix.is_null() || effect["kind"] != json!("log") || effect["prefix"] != prefix["from"] {
        return false;
    }
    effect["prefix"] = prefix["to"].clone();
    true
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
    let deltas = common::deltas(FAMILY);
    let delta = deltas.get(name);
    let mut deltas_applied = 0;
    let inputs = golden["input"]["steps"].as_array().unwrap();
    let recorded = golden["steps"].as_array().unwrap();
    assert_eq!(inputs.len(), recorded.len());
    for (index, (step, want)) in inputs.iter().zip(recorded).enumerate() {
        driver.apply(&fakes, step).await;
        driver.pump(&fakes).await;
        fakes.record_removed_files();
        let kind = step["do"].as_str().unwrap();
        let mut want: Vec<Value> = want["effects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|effect| owned(effect, kind))
            .cloned()
            .collect();
        if let Some(delta) = delta {
            for effect in &mut want {
                deltas_applied += usize::from(apply_delta(effect, delta));
            }
        }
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
    // A delta without a log prefix is about the queue's effects, which this replay filters out.
    // `run_family_full_order` holds it to changing something.
    assert_eq!(
        delta.is_some_and(|delta| !delta["logPrefix"].is_null()),
        deltas_applied > 0,
        "{name}: a recorded delta must change something"
    );
}

/// Every case through `spawn_actor`: the case's steps are the queue's commands, the runner settles
/// on the case's `settle` steps, and every effect of every kind is compared in order (D-11).
#[test]
fn run_family_full_order() {
    let cases = common::cases(FAMILY, RUN_FLOOR);
    assert!(cases.iter().any(|(name, _)| name == "install_stall_reason"));
    for (name, golden) in cases {
        on_paused_runtime(move || async move { replay_scenario(FAMILY, &name, &golden).await });
    }
}

/// The cases of `golden/run`, equal to the MANIFEST's floor. A later edit may raise this, never
/// lower it.
const RUN_FLOOR: usize = 24;

#[tokio::test(start_paused = true)]
async fn install_done_toast() {
    let name = "install_done_toast";
    replay(name, &common::case(FAMILY, name)).await;
}

#[tokio::test(start_paused = true)]
async fn install_stall_reason() {
    let name = "install_stall_reason";
    let golden = common::case(FAMILY, name);
    replay(name, &golden).await;
    // The replay held the run to the recording; this holds the recording to D-05's two texts.
    let effects = golden["steps"][2]["effects"].to_string();
    assert!(effects.contains(
        "Installation of 570 failed with: install stalled — no progress observed for 480s (no-progress bound 8m)"
    ));
    assert!(effects.contains(
        "The installation of Title of 570 failed: No download progress for 8 minutes — the install was stopped"
    ));
}

#[tokio::test]
async fn every_golden_replays_equal() {
    let cases = common::cases(FAMILY, RUN_FLOOR);
    let deltas = common::deltas(FAMILY);
    for case in deltas.as_object().unwrap().keys() {
        assert!(
            cases.iter().any(|(name, _)| name == case),
            "deltas.json names {case}, which is no case"
        );
    }
    for (name, golden) in cases {
        // Each case gets a runtime of its own: a paused clock at zero and no task of another's.
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .start_paused(true)
                .build()
                .unwrap();
            runtime.block_on(replay(&name, &golden));
        })
        .join()
        .unwrap();
    }
}

/// An element of `kind` for `app`, as a case's `enqueue` step spells one.
fn element_of(kind: &str, app: &str, runner: &str) -> Json {
    Json::from(json!({
        "type": kind,
        "params": { "appName": app, "runner": runner, "path": "{home}/games" }
    }))
}

// D-06. However long an update takes and however silent it is, nothing times it.
#[tokio::test(start_paused = true)]
async fn update_never_starts_a_watchdog() {
    for runner in ["gog", "legendary", "nile", "steam"] {
        let fakes = Fakes::for_input(&json!({ "controllers": ["a"] }));
        let ctx = fakes.ctx.clone();
        let (_events, events_rx) = mpsc::channel(1);
        let task = tokio::spawn(async move {
            let element = element_of("update", "a", runner);
            let cancel = CancellationToken::new();
            run_element(&ctx, &element, RunKind::Update, cancel, events_rx).await
        });
        park().await;
        fakes.recorder.take();
        tokio::time::advance(INSTALL_NO_PROGRESS_TIMEOUT * 10).await;
        park().await;
        assert!(!task.is_finished(), "{runner}");
        assert_eq!(fakes.recorder.take(), Vec::<Value>::new(), "{runner}");
        fakes
            .runner
            .settle("a", &json!({ "resolve": { "status": "done" } }));
        assert_eq!(task.await.unwrap().status, DmStatus::Done, "{runner}");
    }
}

// A trip settles the element at once, and the runner's call lives on until the runner answers it.
#[tokio::test(start_paused = true)]
async fn a_tripped_run_is_cancelled_and_still_driven_to_its_end() {
    let fakes = Fakes::for_input(&json!({}));
    let ctx = fakes.ctx.clone();
    let cancel = CancellationToken::new();
    let (_events, events_rx) = mpsc::channel(1);
    let task = tokio::spawn({
        let cancel = cancel.clone();
        async move {
            let element = element_of("install", "a", "gog");
            run_element(&ctx, &element, RunKind::Install, cancel, events_rx).await
        }
    });
    park().await;
    assert!(!cancel.is_cancelled());
    tokio::time::advance(INSTALL_NO_PROGRESS_TIMEOUT).await;

    let outcome = task.await.unwrap();
    assert_eq!(outcome.status, DmStatus::Error);
    assert_eq!(
        outcome.error.unwrap().message,
        "installQueueElement install stall watchdog: no progress observed for 480s (no-progress bound 480s)"
    );
    assert!(cancel.is_cancelled());
    park().await;
    assert_eq!(fakes.runner.pending(), ["install:gog:a"]);
    assert!(fakes.runner.every_pending_call_is_awaited());
    let shutdown = &fakes.ctx.shutdown;
    assert_eq!(shutdown.drain(Duration::ZERO), [UNWIND_REGISTRANT]);

    fakes
        .runner
        .settle("a", &json!({ "resolve": { "status": "abort" } }));
    park().await;
    assert_eq!(shutdown.drain(Duration::ZERO), Vec::<&str>::new());
}
