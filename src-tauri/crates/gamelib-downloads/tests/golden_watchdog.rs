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

    fn busy(&self, _element: &Json) -> bool {
        false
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

/// The cases of `golden/watchdog`, equal to the MANIFEST's floor. A later edit may raise this, never
/// lower it.
const WATCHDOG_FLOOR: usize = 22;

#[tokio::test(start_paused = true)]
async fn trip_with_controller() {
    let golden = common::case(FAMILY, "trip_with_controller");
    let got = replay(&golden["input"]).await;
    assert_json_eq("trip_with_controller", &got, &golden["effects"]);
}

#[tokio::test(start_paused = true)]
async fn every_golden_replays_equal() {
    assert_eq!(
        common::deltas(FAMILY),
        json!({}),
        "this family allows no difference from the TS"
    );
    for (name, golden) in common::cases(FAMILY, WATCHDOG_FLOOR) {
        let got = replay(&golden["input"]).await;
        assert_json_eq(&name, &got, &golden["effects"]);
    }
}

/// A scenario for `app1`: these steps, then one full window short by 1 ms, then that last ms.
fn then_full_window(mut steps: Vec<Value>) -> Value {
    let window = INSTALL_NO_PROGRESS_TIMEOUT.as_millis() as u64;
    steps.push(json!({ "do": "advance", "ms": window - 1 }));
    steps.push(json!({ "do": "advance", "ms": 1 }));
    json!({
        "appName": "app1",
        "stallMs": window,
        "label": "test run",
        "inputs": steps,
    })
}

fn kinds(effects: &Value) -> Vec<&str> {
    let effects = effects.as_array().unwrap();
    effects
        .iter()
        .map(|effect| effect["kind"].as_str().unwrap())
        .collect()
}

// D-06. The trip is at the same virtual time whichever store the element belongs to.
#[tokio::test(start_paused = true)]
async fn one_window_for_every_runner() {
    for runner in ["gog", "legendary", "nile", "steam", "sideload"] {
        let input = then_full_window(vec![
            json!({ "do": "controller", "present": true }),
            json!({ "do": "progress", "appName": "app1", "percent": 1, "bytes": "1 MiB",
                    "runner": runner }),
        ]);
        let effects = replay(&input).await;
        assert_eq!(
            kinds(&effects),
            ["log", "abort", "reject", "listeners"],
            "{runner}"
        );
        assert_eq!(effects[2]["atMs"], 480_000, "{runner}");
        assert_eq!(effects[2]["msSinceProgress"], 480_000, "{runner}");
    }
}

// D-05. Nothing registered: the trip says so and signals nothing, and the run still fails.
#[tokio::test(start_paused = true)]
async fn trip_without_controller_aborts_nothing() {
    let input = then_full_window(vec![
        json!({ "do": "progress", "appName": "app1", "percent": 1, "bytes": "1 MiB" }),
    ]);
    let effects = replay(&input).await;
    assert_eq!(kinds(&effects), ["log", "reject", "listeners"]);
    assert_eq!(effects[0]["level"], "WARNING");
    assert_eq!(
        effects[0]["text"],
        "Stall watchdog tripped for app1 but no abort controller is registered — nothing could be signalled"
    );
}

// D-05. The abort is signalled before the caller learns that the run failed.
#[tokio::test(start_paused = true)]
async fn abort_precedes_failure() {
    let input = then_full_window(vec![json!({ "do": "controller", "present": true })]);
    let effects = replay(&input).await;
    assert_eq!(kinds(&effects), ["log", "abort", "reject", "listeners"]);
    assert_eq!(
        effects[0]["text"],
        "Stall watchdog aborting in-flight download for app1 after a trip (no progress for 480s)"
    );
    assert_eq!(effects[1]["appName"], "app1");
    assert_eq!(
        effects[2]["message"],
        "test run: no progress observed for 480s (no-progress bound 480s)"
    );
}

// The last percent belongs to one run. A resumed GOG run opens below where the paused one stopped
// (23.48% then 18.96% on the recordings 93-04 took), and that first report is an advance.
#[tokio::test(start_paused = true)]
async fn each_run_starts_fresh() {
    let runner = ScriptedRunner {
        registered: AtomicBool::new(false),
        recorder: Recorder {
            start: Instant::now(),
            effects: Arc::default(),
        },
    };
    let element = element_of("app1", "gog");
    let log = |_: Level, _: &str| {};
    let report = |percent: f64| WatchdogEvent::Progress {
        app_name: "app1".to_owned(),
        status: json!({ "progress": { "percent": percent } }),
    };

    let (events, events_rx) = mpsc::channel(4);
    events.send(report(23.48)).await.unwrap();
    let paused_run = tokio::time::sleep(Duration::from_secs(1));
    with_stall_timeout("app1", paused_run, events_rx, &runner, &element, &log)
        .await
        .unwrap();

    let start = Instant::now();
    let seven_minutes = Duration::from_secs(7 * 60);
    let (events, events_rx) = mpsc::channel(4);
    let resumed_run = async {
        tokio::time::sleep(seven_minutes).await;
        events.send(report(18.96)).await.unwrap();
        std::future::pending::<()>().await;
    };
    let trip = with_stall_timeout("app1", resumed_run, events_rx, &runner, &element, &log)
        .await
        .unwrap_err();
    assert_eq!(start.elapsed(), seven_minutes + INSTALL_NO_PROGRESS_TIMEOUT);
    assert_eq!(trip.since_progress, INSTALL_NO_PROGRESS_TIMEOUT);
}
