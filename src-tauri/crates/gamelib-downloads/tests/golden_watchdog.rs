//! The Rust replay of `golden/watchdog` (93-01 recorded it from the real TypeScript
//! `withStallTimeout`), over `gamelib_downloads::watchdog` on tokio's paused clock.
//!
//! A scenario is a list of steps (progress, a wait on the user begins or ends, an abort becomes
//! registered, time passes, the run settles). The replay feeds them to `with_stall_timeout` and
//! records what the TS harness recorded: each log line, the abort, how the run ended, and at the
//! end whether anything still listens, each with its virtual time. The effect lists must be equal,
//! order and times included.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_downloads::element;
use gamelib_downloads::ports::{BoxFuture, RunOutcome, Runner};
use gamelib_downloads::watchdog::{with_stall_timeout, WatchdogEvent, INSTALL_NO_PROGRESS_TIMEOUT};
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use serde_json::{json, Map, Value};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{advance, Instant};
use tokio_util::sync::CancellationToken;

use common::assert_json_eq;

const FAMILY: &str = "watchdog";

/// What one scenario did, each entry in the golden's own shape.
#[derive(Clone)]
struct Recorder {
    start: Instant,
    effects: Arc<Mutex<Vec<Value>>>,
}

impl Recorder {
    fn record(&self, mut effect: Value) {
        effect["atMs"] = json!(self.start.elapsed().as_millis() as u64);
        self.effects.lock().unwrap().push(effect);
    }
}

/// A runner whose abort registry is a flag, and whose `abort` is an effect.
struct ScriptedRunner {
    registered: AtomicBool,
    recorder: Recorder,
}

impl Runner for ScriptedRunner {
    fn install(&self, _element: Json, _cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        unreachable!("the watchdog starts no run")
    }

    fn update(&self, _element: Json, _cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        unreachable!("the watchdog starts no run")
    }

    fn abortable(&self, _element: &Json) -> bool {
        self.registered.load(Ordering::SeqCst)
    }

    fn abort(&self, element: &Json) -> bool {
        let text = element.to_value();
        self.recorder
            .record(json!({ "kind": "abort", "appName": text["params"]["appName"] }));
        true
    }

    fn stop(&self, _element: &Json) {
        panic!("the watchdog stops nothing: it only aborts");
    }
}

fn element_of(app: &str, runner: &str) -> Json {
    Json::from(json!({
        "type": "install",
        "params": { "appName": app, "runner": runner }
    }))
}

/// Lets the watchdog task run until it is parked again. The clock does not move.
async fn settle() {
    for _ in 0..16 {
        tokio::task::yield_now().await;
    }
}

/// Replays one golden's `input` and answers the effect list.
async fn replay(input: &Value) -> Value {
    assert_eq!(
        input["stallMs"].as_u64().map(Duration::from_millis),
        Some(INSTALL_NO_PROGRESS_TIMEOUT),
        "the port has one window, so a golden recorded under another cannot be replayed"
    );
    let app = input["appName"].as_str().unwrap().to_owned();
    let label = input["label"].as_str().unwrap().to_owned();
    let steps = input["inputs"].as_array().unwrap();
    let runner_name = steps
        .iter()
        .find_map(|step| step["runner"].as_str())
        .unwrap_or("legendary");

    let recorder = Recorder {
        start: Instant::now(),
        effects: Arc::default(),
    };
    let runner = Arc::new(ScriptedRunner {
        registered: AtomicBool::new(false),
        recorder: recorder.clone(),
    });
    let element = element_of(&app, runner_name);
    assert_eq!(element::app_name(&element), Some(app.as_str()));

    let (events, events_rx) = mpsc::channel(64);
    let (finish, finished) = oneshot::channel::<()>();
    let mut finish = Some(finish);
    let task = tokio::spawn({
        let runner = runner.clone();
        let recorder = recorder.clone();
        async move {
            let log_to = recorder.clone();
            let log = move |level: Level, text: &str| {
                log_to.record(json!({
                    "kind": "log",
                    "level": level.as_str(),
                    "prefix": Prefix::DownloadManager.as_str(),
                    "text": text,
                }));
            };
            let run = async {
                let _ = finished.await;
            };
            match with_stall_timeout(&app, run, events_rx, &*runner, &element, &log).await {
                Ok(()) => recorder.record(json!({ "kind": "resolve" })),
                Err(trip) => recorder.record(json!({
                    "kind": "reject",
                    "message": trip.message(&label),
                    "isStall": true,
                    "msSinceProgress": trip.since_progress.as_millis() as u64,
                })),
            }
        }
    });
    settle().await;

    for step in steps {
        match step["do"].as_str().unwrap() {
            "advance" => advance(Duration::from_millis(step["ms"].as_u64().unwrap())).await,
            "controller" => runner
                .registered
                .store(step["present"].as_bool().unwrap(), Ordering::SeqCst),
            "settle" => finish.take().unwrap().send(()).unwrap(),
            "progress" => {
                let mut progress = Map::new();
                for key in ["percent", "bytes"] {
                    if let Some(value) = step.get(key) {
                        progress.insert(key.to_owned(), value.clone());
                    }
                }
                let app_name = step["appName"].as_str().unwrap().to_owned();
                // A closed channel is a watchdog that already ended: the event reaches nobody.
                let _ = events
                    .send(WatchdogEvent::Progress {
                        status: json!({ "appName": app_name, "progress": progress }),
                        app_name,
                    })
                    .await;
            }
            "awaiting" => {
                let _ = events
                    .send(WatchdogEvent::AwaitingUser {
                        app_name: step["appName"].as_str().unwrap().to_owned(),
                        awaiting: step["value"].as_bool().unwrap(),
                    })
                    .await;
            }
            other => panic!("unknown step {other}"),
        }
        settle().await;
    }

    // The TS counted the listeners left on its two events. Here both arrive on one receiver.
    let listening = u8::from(!events.is_closed());
    recorder.record(json!({ "kind": "listeners", "progress": listening, "awaiting": listening }));
    task.abort();
    let effects = recorder.effects.lock().unwrap().clone();
    Value::Array(effects)
}

#[tokio::test(start_paused = true)]
async fn trip_with_controller() {
    let golden = common::case(FAMILY, "trip_with_controller");
    let got = replay(&golden["input"]).await;
    assert_json_eq("trip_with_controller", &got, &golden["effects"]);
}
