//! What the download queue does when commands and run results interleave: a resume before an abort
//! has settled, a stall, a cancel of the running head, and the ways the TS queue used to wedge
//! (`.planning/debug/steam-dm-queue-wedge.md`).
//!
//! Each test drives the assembled actor over the scripted ports and tokio's paused clock. A runner
//! call ends only when the test settles it, so "the abort settles 200 ms later" is an advance of the
//! clock followed by a settle.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::fakes::{element_value, park, Scenario};
use gamelib_downloads::handle::{Command, QueueState};
use gamelib_downloads::ports::{BoxFuture, Emitter, RunOutcome, Runner};
use gamelib_store::json::Json;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

/// A scenario and everything it has done so far.
struct Queue {
    scenario: Scenario,
    effects: Vec<Value>,
}

impl Queue {
    fn new(input: Value) -> Queue {
        Queue {
            scenario: Scenario::new(&input),
            effects: Vec::new(),
        }
    }

    async fn with(apps: &[&str]) -> Queue {
        let queue = Queue::new(json!({}));
        for app in apps {
            queue.scenario.enqueue(app, "gog").await;
        }
        queue
    }

    async fn run(&self, command: Command) {
        self.scenario.run(command).await;
    }

    async fn advance(&self, ms: u64) {
        park().await;
        tokio::time::advance(Duration::from_millis(ms)).await;
        park().await;
    }

    async fn settle(&self, app: &str, status: &str) {
        self.scenario.settle(app, status).await;
    }

    fn effects(&mut self) -> &[Value] {
        self.effects.extend(self.scenario.fakes.recorder.take());
        &self.effects
    }

    /// How many times a runner was asked to install `app`.
    fn installs(&mut self, app: &str) -> usize {
        let calls = self.effects().iter();
        calls
            .filter(|e| e["kind"] == "runner" && e["op"] == "install" && e["appName"] == app)
            .count()
    }

    /// Every notification so far, as `title: body`.
    fn notifications(&mut self) -> Vec<String> {
        let effects = self.effects().iter();
        effects
            .filter(|e| e["kind"] == "notify")
            .map(|e| {
                let text = |key: &str| e[key].as_str().unwrap().to_owned();
                format!("{}: {}", text("title"), text("body"))
            })
            .collect()
    }

    /// Every write of the finished history so far, each as its `app:status` entries.
    fn history_writes(&mut self) -> Vec<Vec<String>> {
        let effects = self.effects().iter();
        effects
            .filter(|e| e["kind"] == "store" && e["op"] == "set" && e["key"] == "finished")
            .map(|e| entries(&e["value"]))
            .collect()
    }

    fn pending(&self) -> Vec<String> {
        self.scenario.fakes.runner.pending()
    }

    fn state(&self) -> String {
        self.scenario.info()["state"].as_str().unwrap().to_owned()
    }

    /// The app names of the persisted queue.
    fn queued(&self) -> Vec<String> {
        let file = self.scenario.file();
        let elements = file["queue"].as_array().into_iter().flatten();
        elements
            .map(|e| e["params"]["appName"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The finished history, as `app:status`.
    fn finished(&self) -> Vec<String> {
        entries(&self.scenario.info()["finished"])
    }
}

fn entries(history: &Value) -> Vec<String> {
    let entries = history.as_array().into_iter().flatten();
    entries
        .map(|e| {
            let status = e["status"].as_str().unwrap_or("none");
            format!("{}:{status}", e["params"]["appName"].as_str().unwrap())
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn fast_pause_resume() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(Command::Pause).await;
    queue.advance(10).await;
    queue.run(Command::Resume).await;

    // The queue says it is running again, and the runner has not been asked a second time.
    assert_eq!(queue.state(), "running");
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.pending(), ["install:gog:a"]);

    queue.advance(190).await;
    queue.settle("a", "abort").await;
    assert_eq!(queue.installs("a"), 2);
    assert_eq!(queue.pending(), ["install:gog:a"]);
    assert_eq!(queue.state(), "running");
    assert_eq!(queue.queued(), ["a"]);
    assert!(queue.history_writes().is_empty());

    queue.settle("a", "done").await;
    assert_eq!(queue.history_writes(), [["a:done"]]);
    assert_eq!(
        queue.notifications(),
        [
            "Title of a: Installation Started",
            "Title of a: Installation Started",
            "Title of a: Installation Finished",
        ]
    );
    assert!(queue.queued().is_empty());
    assert_eq!(queue.state(), "idle");
}

// A second pause takes the queued start back: the aborted run's settle is then the pause's own.
#[tokio::test(start_paused = true)]
async fn pause_again_before_the_abort_settled() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(Command::Pause).await;
    queue.run(Command::Resume).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;

    assert_eq!(queue.installs("a"), 1);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.queued(), ["a"]);
    assert_eq!(
        queue.notifications(),
        [
            "Title of a: Installation Started",
            "Title of a: Installation Paused",
        ]
    );
}

// And so does a cancel, or the queue would wait for ever for a start that nobody makes.
#[tokio::test(start_paused = true)]
async fn cancel_with_a_start_queued_moves_the_queue_on() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.run(Command::Pause).await;
    queue.run(Command::Resume).await;
    queue.run(cancel_of("a", "gog", false)).await;
    assert_eq!(queue.installs("b"), 0);

    queue.settle("a", "abort").await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.finished(), ["a:abort"]);
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn re_enqueue_of_a_cancelled_head_waits_for_its_abort() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(cancel_of("a", "gog", false)).await;
    queue.scenario.enqueue("a", "gog").await;
    assert_eq!(queue.installs("a"), 1);

    queue.settle("a", "abort").await;
    assert_eq!(queue.installs("a"), 2);
    assert_eq!(queue.queued(), ["a"]);
    assert!(queue.history_writes().is_empty());

    queue.settle("a", "done").await;
    assert_eq!(queue.history_writes(), [["a:done"]]);
    assert_eq!(queue.state(), "idle");
}

#[tokio::test(start_paused = true)]
async fn online_edge_before_the_abort_settled() {
    let mut queue = Queue::with(&["a"]).await;
    queue.scenario.fakes.host.set_online(false);
    queue.run(Command::Online(false)).await;
    queue.advance(10).await;
    queue.scenario.fakes.host.set_online(true);
    queue.run(Command::Online(true)).await;
    assert_eq!(queue.installs("a"), 1);

    queue.settle("a", "abort").await;
    assert_eq!(queue.installs("a"), 2);
    assert_eq!(queue.queued(), ["a"]);
    assert!(queue.history_writes().is_empty());
}

#[tokio::test(start_paused = true)]
async fn stall_records_error_and_starts_next() {
    let mut queue = Queue::new(json!({}));
    // A Steam install, because its failure dialog shows the reason.
    queue.scenario.enqueue("570", "steam").await;
    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.pending(), ["install:steam:570"]);

    queue.advance(8 * 60 * 1000 - 1000).await;
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.finished().is_empty());

    queue.advance(2000).await;
    let dialogs: Vec<String> = queue
        .effects()
        .iter()
        .filter(|e| e["kind"] == "dialog")
        .map(|e| e["args"][1].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(dialogs.len(), 1);
    assert!(
        dialogs[0].ends_with("No download progress for 8 minutes — the install was stopped"),
        "{}",
        dialogs[0]
    );
    assert_eq!(queue.finished(), ["570:error"]);
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.state(), "running");
    // The stalled runner call is still unwinding; the run that is current is `b`'s.
    assert_eq!(queue.pending(), ["install:steam:570", "install:gog:b"]);
}

#[tokio::test(start_paused = true)]
async fn cancel_running_head_then_next() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.run(cancel_of("a", "gog", false)).await;
    queue.advance(200).await;
    assert_eq!(queue.installs("b"), 0);

    queue.settle("a", "abort").await;
    let canceled: Vec<String> = queue
        .notifications()
        .into_iter()
        .filter(|n| n.ends_with("Installation Canceled"))
        .collect();
    assert_eq!(canceled, ["Title of a: Installation Canceled"]);
    assert_eq!(queue.finished(), ["a:abort"]);
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.state(), "running");

    queue.settle("b", "done").await;
    assert_eq!(queue.finished(), ["a:abort", "b:done"]);
    assert!(queue.queued().is_empty());
    assert_eq!(queue.state(), "idle");
}

#[tokio::test(start_paused = true)]
async fn pause_settle_keeps_the_paused_download_and_starts_the_next() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.run(Command::Pause).await;
    queue.advance(200).await;
    // Nothing starts until the abort has settled.
    assert_eq!(queue.installs("b"), 0);
    queue.settle("a", "abort").await;

    assert_eq!(
        queue.notifications(),
        [
            "Title of a: Installation Started",
            "Title of a: Installation Paused",
            "Title of b: Installation Started",
        ]
    );
    assert!(queue.history_writes().is_empty());
    assert_eq!(queue.queued(), ["b", "a"]);
    assert_eq!(queue.user_paused("a"), Some(json!(true)));
    assert_eq!(queue.user_paused("b"), None);
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.state(), "running");
}

/// What happens to the running head `a` before its abort settles.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Interruption {
    CancelThenEnqueue,
    CancelThenResume,
    PauseCancelThenResume,
}

async fn live_head_is_not_restarted(how: Interruption) {
    let mut queue = Queue::with(&["a", "b"]).await;
    if how == Interruption::PauseCancelThenResume {
        queue.run(Command::Pause).await;
    }
    queue.run(cancel_of("a", "gog", false)).await;
    queue.advance(10).await;
    if how == Interruption::CancelThenEnqueue {
        queue.scenario.enqueue("c", "gog").await;
    } else {
        queue.run(Command::Resume).await;
    }
    assert_eq!(queue.installs("b"), 1, "{how:?}: b starts");

    // `a` settles 200 ms after its abort, while `b` runs.
    queue.advance(190).await;
    queue.settle("a", "abort").await;
    assert_eq!(queue.installs("b"), 1, "{how:?}: b is not started again");
    assert_eq!(queue.state(), "running", "{how:?}");
    let canceled: Vec<String> = queue
        .notifications()
        .into_iter()
        .filter(|n| n.ends_with("Canceled") || n.ends_with("Paused"))
        .collect();
    assert_eq!(canceled, ["Title of a: Installation Canceled"], "{how:?}");
    assert_eq!(queue.history_writes(), [["a:abort"]], "{how:?}");
    assert_eq!(queue.queued().first().map(String::as_str), Some("b"));

    // `b` finishes 500 ms after it started, and its settle is its own.
    queue.advance(310).await;
    assert_eq!(queue.pending(), ["install:gog:b"], "{how:?}");
    queue.settle("b", "done").await;
    assert_eq!(queue.installs("b"), 1, "{how:?}");
    assert_eq!(
        queue.history_writes(),
        [vec!["a:abort"], vec!["a:abort", "b:done"]],
        "{how:?}"
    );
    if how == Interruption::CancelThenEnqueue {
        assert_eq!(queue.queued(), ["c"]);
        assert_eq!(queue.pending(), ["install:gog:c"]);
        assert_eq!(queue.state(), "running");
    } else {
        assert!(queue.queued().is_empty(), "{how:?}");
        assert!(queue.pending().is_empty(), "{how:?}");
        assert_eq!(queue.state(), "idle", "{how:?}");
    }
}

#[test]
fn settle_never_restarts_live_head() {
    for how in [
        Interruption::CancelThenEnqueue,
        Interruption::CancelThenResume,
        Interruption::PauseCancelThenResume,
    ] {
        common::fakes::on_paused_runtime(move || live_head_is_not_restarted(how));
    }
}

/// A queue over a persisted queue that holds `elements`.
fn persisted(elements: Vec<Value>) -> Queue {
    Queue::new(json!({ "seed": { "queue": elements, "finished": [] } }))
}

#[tokio::test(start_paused = true)]
async fn startup_once() {
    let mut queue = persisted(vec![element_value("a", "gog")]);
    queue.advance(1000).await;
    // An enqueue in the wait for the startup resume leaves the persisted head to it.
    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.installs("a"), 0);
    assert_eq!(queue.state(), "idle");

    queue.advance(4000).await;
    queue.run(Command::Startup).await;
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.installs("b"), 0);
    assert_eq!(queue.pending(), ["install:gog:a"]);

    queue.settle("a", "done").await;
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.pending(), ["install:gog:b"]);
    queue.settle("b", "done").await;
    assert_eq!(queue.state(), "idle");
}

#[tokio::test(start_paused = true)]
async fn pause_persisted_head_before_start() {
    let mut queue = persisted(vec![element_value("a", "gog"), element_value("z1", "zoom")]);
    queue.advance(1000).await;
    queue.run(Command::Pause).await;
    assert_eq!(queue.state(), "paused");

    queue.advance(4000).await;
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.queued(), ["a"]);
    let warnings: Vec<String> = queue
        .effects()
        .iter()
        .filter(|e| e["kind"] == "log" && e["level"] == "WARNING")
        .map(|e| e["text"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        warnings,
        ["Dropped 1 persisted download element(s) with an unknown runner: z1"]
    );

    queue.run(Command::Resume).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn pause_when_idle_is_noop() {
    let mut queue = Queue::with(&["a"]).await;
    queue.settle("a", "done").await;
    let before = queue.effects().len();

    queue.run(Command::Pause).await;
    assert_eq!(queue.effects().len(), before);
    assert_eq!(queue.state(), "idle");

    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.state(), "running");
}

fn cancel_of(app: &str, runner: &str, remove_downloaded: bool) -> Command {
    Command::Cancel {
        app_name: app.to_owned(),
        runner: runner.to_owned(),
        remove_downloaded,
    }
}

async fn cancel(queue: &Queue) {
    queue.run(queue.scenario.cancel_of_head(false)).await;
}

// Mechanism 1 of the wedge: the element a cancel acts on. Before anything has run it is the
// persisted head, and after a cancel it is nothing until the next head starts, so a second click
// cannot take the next download out of the queue.
#[tokio::test(start_paused = true)]
async fn wedge_current_cleared_before_restart() {
    let mut queue = persisted(vec![
        element_value("a", "gog"),
        element_value("b", "gog"),
        element_value("c", "gog"),
    ]);
    park().await;
    cancel(&queue).await;
    assert_eq!(queue.queued(), ["b", "c"]);
    assert!(!queue.scenario.handle.is_running());

    queue.run(Command::Startup).await;
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert!(queue.scenario.handle.is_running());

    queue.run(cancel_of("b", "gog", false)).await;
    queue.run(cancel_of("b", "gog", false)).await;
    assert_eq!(queue.queued(), ["c"]);
    assert_eq!(queue.installs("c"), 0);

    queue.settle("b", "abort").await;
    assert_eq!(queue.pending(), ["install:gog:c"]);
    assert!(queue.scenario.handle.is_running());
    assert_eq!(queue.installs("a"), 0);

    queue.settle("c", "done").await;
    assert!(!queue.scenario.handle.is_running());
    assert_eq!(queue.state(), "idle");
}

// Mechanism 3: a run that never looks at its abort. The watchdog ends it, and the queue moves on.
#[tokio::test(start_paused = true)]
async fn wedge_abort_blind_run() {
    let mut queue = Queue::with(&["a", "b"]).await;
    cancel(&queue).await;
    queue.advance(8 * 60 * 1000 - 1000).await;
    assert_eq!(queue.installs("b"), 0);

    queue.advance(2000).await;
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.queued(), ["b"]);
    assert!(queue.scenario.handle.is_running());
}

// Mechanism 2: the cancel lands before the runner has registered anything to abort. The run's own
// token is what reaches it, 300 ms later.
#[tokio::test(start_paused = true)]
async fn cancel_at_tick_0() {
    let mut queue = Queue::with(&["a", "b"]).await;
    let token = queue.scenario.fakes.runner.cancel_token("a");
    assert!(!token.is_cancelled());

    cancel(&queue).await;
    assert!(token.is_cancelled());
    assert_eq!(queue.queued(), ["b"]);

    queue.advance(300).await;
    assert_eq!(queue.installs("b"), 0);
    queue.settle("a", "abort").await;
    assert_eq!(queue.finished(), ["a:abort"]);
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert!(queue.scenario.handle.is_running());
}

impl Queue {
    async fn online(&self, online: bool) {
        self.scenario.fakes.host.set_online(online);
        self.run(Command::Online(online)).await;
    }
}

#[tokio::test(start_paused = true)]
async fn offline_edges() {
    let mut queue = Queue::with(&["a"]).await;

    // Online to offline pauses a running queue, as an auto-pause.
    queue.online(false).await;
    assert_eq!(queue.state(), "paused");
    assert!(queue
        .effects()
        .iter()
        .any(|e| e["kind"] == "log" && e["text"] == "System offline, auto-pausing downloads"));
    queue.settle("a", "abort").await;
    assert_eq!(queue.queued(), ["a"]);
    assert!(queue.pending().is_empty());

    // Offline to online resumes it.
    queue.online(true).await;
    assert_eq!(queue.state(), "running");
    assert_eq!(queue.installs("a"), 2);
    assert_eq!(queue.pending(), ["install:gog:a"]);

    // A user pause is not resumed by either edge.
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    queue.online(false).await;
    queue.online(true).await;
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.installs("a"), 2);

    // Nor is a pause the user made while the queue was auto-paused.
    queue.run(Command::Resume).await;
    assert_eq!(queue.installs("a"), 3);
    queue.online(false).await;
    queue.settle("a", "abort").await;
    queue.run(Command::Pause).await;
    queue.online(true).await;
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.installs("a"), 3);
    assert_eq!(queue.queued(), ["a"]);
}

/// The persisted head's `userPaused`, or `None` when it has no such key.
fn head_user_paused(queue: &Queue) -> Option<Value> {
    queue.scenario.file()["queue"][0].get("userPaused").cloned()
}

fn flagged(app: &str) -> Value {
    let mut element = element_value(app, "gog");
    element["userPaused"] = json!(true);
    element
}

// D-01, over a real store row: the key survives the write and the reopen.
#[tokio::test(start_paused = true)]
async fn persisted_pause() {
    let mut queue = Queue::with(&["a"]).await;
    assert_eq!(head_user_paused(&queue), None);
    queue.run(Command::Pause).await;
    assert_eq!(head_user_paused(&queue), Some(json!(true)));
    queue.settle("a", "abort").await;

    queue.scenario.restart();
    park().await;
    assert_eq!(queue.state(), "paused");
    assert_eq!(head_user_paused(&queue), Some(json!(true)));

    queue.run(Command::Startup).await;
    assert!(queue.pending().is_empty());

    // A new download does not wait behind the paused one.
    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.queued(), ["b", "a"]);

    // The connection edges hold and resume `b`, and leave `a` paused.
    queue.online(false).await;
    queue.settle("b", "abort").await;
    queue.online(true).await;
    assert_eq!(queue.installs("b"), 2);
    queue.settle("b", "done").await;
    assert_eq!(queue.installs("a"), 1);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.queued(), ["a"]);
    assert_eq!(head_user_paused(&queue), Some(json!(true)));

    queue.run(Command::Resume).await;
    assert_eq!(head_user_paused(&queue), None);
    assert_eq!(queue.installs("a"), 2);
    assert_eq!(queue.pending(), ["install:gog:a"]);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn finished_strips_user_paused() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    queue.run(Command::Resume).await;
    queue.settle("a", "done").await;

    assert_eq!(queue.history_writes(), [["a:done"]]);
    let file = queue.scenario.file();
    assert_eq!(file["finished"][0].get("userPaused"), None);
}

// Queueing the paused download again does not resume it, and nobody but a pause marks an element.
#[tokio::test(start_paused = true)]
async fn only_a_pause_marks_an_element() {
    let mut queue = Queue::with(&["a"]).await;
    queue
        .run(Command::Enqueue {
            element: flagged("b").into(),
        })
        .await;
    assert_eq!(queue.scenario.file()["queue"][1].get("userPaused"), None);

    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    queue.scenario.enqueue("a", "gog").await;
    assert_eq!(queue.user_paused("a"), Some(json!(true)));
    assert_eq!(queue.installs("a"), 1);
}

// D-13: the persisted pause gates the run start and nothing before it.
#[tokio::test(start_paused = true)]
async fn startup_prunes_under_flagged_head() {
    let mut queue = persisted(vec![flagged("a"), element_value("z1", "zoom")]);
    queue.run(Command::Startup).await;

    assert_eq!(queue.installs("a"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.queued(), ["a"]);
    assert_eq!(head_user_paused(&queue), Some(json!(true)));
    let warnings: Vec<String> = queue
        .effects()
        .iter()
        .filter(|e| e["kind"] == "log" && e["level"] == "WARNING")
        .map(|e| e["text"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        warnings,
        ["Dropped 1 persisted download element(s) with an unknown runner: z1"]
    );
}

// The flagged element was one the prune drops, so the pause goes with it.
#[tokio::test(start_paused = true)]
async fn startup_pruned_flagged_head_holds_nothing() {
    let mut zoom = element_value("z1", "zoom");
    zoom["userPaused"] = json!(true);
    let mut queue = persisted(vec![zoom, element_value("a", "gog")]);
    park().await;
    assert_eq!(queue.state(), "paused");

    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn quit_resumes_on_startup() {
    let mut queue = Queue::with(&["a"]).await;
    let token = queue.scenario.fakes.runner.cancel_token("a");

    queue.scenario.handle.mark_quitting();
    park().await;
    assert!(token.is_cancelled());
    queue.settle("a", "abort").await;
    assert_eq!(queue.queued(), ["a"]);
    assert_eq!(head_user_paused(&queue), None);
    assert!(queue.history_writes().is_empty());

    queue.scenario.restart();
    park().await;
    assert_eq!(queue.state(), "idle");
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 2);
    assert_eq!(queue.pending(), ["install:gog:a"]);
    assert_eq!(queue.state(), "running");
}

// The exit's own order: the flag, then the drain that cancels the run. The run has answered and
// reported before the actor is free to receive the wake-up.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quit_settle_before_command_drain() {
    // An enqueue that names no app does nothing but log this, which is where the actor is held.
    const NOTHING: &str = "Can not add undefined element to queue!";
    let nothing = || Command::Enqueue {
        element: json!({}).into(),
    };

    let scenario = Scenario::new(&json!({}));
    let runner = scenario.fakes.runner.clone();
    runner.abort_on_cancel();
    scenario.send(Command::Enqueue {
        element: element_value("a", "gog").into(),
    });
    let held = scenario.fakes.host.hold_at_log(NOTHING);
    scenario.send(nothing());
    // The size lookup of `a` reports ahead of or behind the hold; wait for its runner call.
    held.wait();
    drop(held);
    let started = std::time::Instant::now();
    while runner.pending() != ["install:gog:a"] {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "a never started"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    let held = scenario.fakes.host.hold_at_log(NOTHING);
    scenario.send(nothing());
    held.wait();
    scenario.fakes.recorder.take();

    scenario.handle.mark_quitting();
    // Empty once the run has answered its cancelled token and its report has been sent.
    let left = scenario.fakes.ctx.shutdown.drain(Duration::from_secs(10));
    assert_eq!(left, Vec::<&str>::new());

    // Queued behind the wake-up, so reaching it means the wake-up has been received too.
    let next = {
        let host = scenario.fakes.host.clone();
        scenario.send(nothing());
        let next = host.hold_at_log(NOTHING);
        drop(held);
        next
    };
    next.wait();

    let effects = scenario.fakes.recorder.take();
    let lines: Vec<&str> = effects
        .iter()
        .filter(|e| e["kind"] == "log")
        .map(|e| e["text"].as_str().unwrap())
        .collect();
    assert!(
        lines.contains(&"The app is quitting; a stays in the download queue"),
        "{lines:?}"
    );
    // Had the wake-up been received first, it would have found a running head to abort.
    assert!(!effects.iter().any(|e| e["kind"] == "abort"), "{effects:?}");
    assert!(
        !effects.iter().any(|e| {
            e["kind"] == "store"
                || e["kind"] == "notify"
                || e["channel"] == "changedDMQueueInformation"
                || (e["channel"] == "gameStatusUpdate"
                    && (e["args"][0]["status"] == "idle" || e["args"][0].get("runner").is_none()))
        }),
        "{effects:?}"
    );
    let file = scenario.file();
    assert_eq!(file["queue"][0]["params"]["appName"], "a");
    assert_eq!(file["queue"][0].get("userPaused"), None);
    assert_eq!(scenario.info()["finished"], json!([]));
    assert_eq!(scenario.info()["state"], "running");
}

#[tokio::test(start_paused = true)]
async fn quit_mark_with_full_channel() {
    let mut queue = Queue::with(&["a"]).await;
    let filler = || Command::AwaitingUser {
        app: "nobody".to_owned(),
        value: false,
    };
    while queue.scenario.handle.try_send(filler()).is_ok() {}

    queue.scenario.handle.mark_quitting();
    assert!(queue.scenario.handle.is_quitting());
    queue.settle("a", "abort").await;
    assert_eq!(queue.queued(), ["a"]);
    assert!(queue.history_writes().is_empty());
    // The wake-up was dropped, so nothing aborted anything: the flag alone kept the head.
    assert!(!queue.effects().iter().any(|e| e["kind"] == "abort"));

    queue.run(Command::Startup).await;
    queue.run(Command::Resume).await;
    queue.scenario.enqueue("b", "gog").await;
    queue.run(Command::Pause).await;
    assert_eq!(head_user_paused(&queue), None);
    queue.online(false).await;
    queue.online(true).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.queued(), ["a", "b"]);
}

#[tokio::test(start_paused = true)]
async fn quit_kill_only() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.scenario.handle.mark_quitting();
    // The exit killed the runner's process, so what it answers is a failure and not an abort.
    queue.settle("a", "error").await;

    assert_eq!(queue.queued(), ["a", "b"]);
    assert!(queue.history_writes().is_empty());
    assert!(queue.finished().is_empty());
    assert_eq!(queue.notifications(), ["Title of a: Installation Started"]);
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.pending().is_empty());
}

#[tokio::test(start_paused = true)]
async fn offline_pause_not_persisted() {
    let mut queue = Queue::with(&["a"]).await;
    queue.online(false).await;
    assert_eq!(queue.state(), "paused");
    assert_eq!(head_user_paused(&queue), None);
    queue.settle("a", "abort").await;

    queue.scenario.restart();
    queue.online(true).await;
    assert_eq!(queue.installs("a"), 1);
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 2);
    assert_eq!(queue.pending(), ["install:gog:a"]);
}

#[tokio::test(start_paused = true)]
async fn startup_steam_head() {
    let seed = || json!([element_value("570", "steam"), element_value("b", "gog")]);
    let mut queue = Queue::new(json!({ "seed": { "queue": seed(), "finished": [] } }));
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "idle");
    assert_eq!(queue.queued(), ["570", "b"]);
    assert!(queue.effects().iter().any(|e| e["kind"] == "log"
        && e["text"]
            .as_str()
            .unwrap()
            .contains("surfacing as resumable")));

    // Resumable: the same head, on a pass that is not the startup one, runs.
    queue.run(Command::Resume).await;
    assert_eq!(queue.pending(), ["install:steam:570"]);
    assert_eq!(queue.state(), "running");

    // It is the current element from the deferral on: a cancel takes it and not the game behind it.
    let mut queue = Queue::new(json!({ "seed": { "queue": seed(), "finished": [] } }));
    queue.run(Command::Startup).await;
    cancel(&queue).await;
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(queue.installs("570"), 0);

    let mut queue = Queue::new(json!({
        "seed": { "queue": seed(), "finished": [] },
        "rust": { "steaminstall_queue_head_installed": [{ "resolve": true }] },
    }));
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert!(queue.finished().is_empty());
}

#[tokio::test(start_paused = true)]
async fn cancel_persisted_head_before_start() {
    let mut queue = persisted(vec![element_value("a", "gog")]);
    park().await;
    cancel(&queue).await;
    assert!(queue.queued().is_empty());

    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "idle");
}

#[tokio::test(start_paused = true)]
async fn relaunch_offline_then_online() {
    let offline = |head: Value| {
        Queue::new(json!({ "online": false, "seed": { "queue": [head], "finished": [] } }))
    };

    let mut queue = offline(element_value("a", "gog"));
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.queued(), ["a"]);
    assert_eq!(head_user_paused(&queue), None);
    assert!(queue.history_writes().is_empty());

    queue.online(true).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.pending(), ["install:gog:a"]);
    assert_eq!(queue.state(), "running");

    // A head the user had paused is not the connection's to resume.
    let mut queue = offline(flagged("a"));
    queue.run(Command::Startup).await;
    queue.online(true).await;
    assert_eq!(queue.installs("a"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");
    assert_eq!(head_user_paused(&queue), Some(json!(true)));
}

#[tokio::test(start_paused = true)]
async fn relaunch_offline_steam_head_deferred() {
    let mut queue = Queue::new(json!({
        "online": false,
        "seed": { "queue": [element_value("570", "steam")], "finished": [] },
    }));
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.state(), "idle");
    assert_eq!(queue.queued(), ["570"]);

    queue.online(true).await;
    assert_eq!(queue.installs("570"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "idle");
    assert!(!queue
        .effects()
        .iter()
        .any(|e| e["kind"] == "log" && e["text"] == "System online, auto-resuming downloads"));

    queue.run(Command::Resume).await;
    assert_eq!(queue.pending(), ["install:steam:570"]);
    assert_eq!(queue.state(), "running");

    // An install Steam has already done is dropped ahead of the deferral, offline or not.
    let queue = Queue::new(json!({
        "online": false,
        "seed": { "queue": [element_value("570", "steam")], "finished": [] },
        "rust": { "steaminstall_queue_head_installed": [{ "resolve": true }] },
    }));
    queue.run(Command::Startup).await;
    assert!(queue.queued().is_empty());
    assert!(queue.pending().is_empty());

    // A held head that is cancelled leaves a Steam head behind it deferred, as at any startup.
    let mut queue = Queue::new(json!({
        "online": false,
        "seed": {
            "queue": [element_value("a", "gog"), element_value("570", "steam")],
            "finished": [],
        },
    }));
    queue.run(Command::Startup).await;
    assert_eq!(queue.state(), "paused");
    cancel(&queue).await;
    queue.online(true).await;
    assert_eq!(queue.installs("570"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.queued(), ["570"]);
    assert_eq!(queue.state(), "idle");
}

#[tokio::test(start_paused = true)]
async fn enqueue_offline_before_startup_holds_the_persisted_head() {
    let mut queue = Queue::new(json!({
        "online": false,
        "seed": { "queue": [element_value("a", "gog")], "finished": [] },
    }));
    park().await;
    queue.scenario.enqueue("b", "gog").await;

    assert_eq!(queue.installs("a"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "idle");
    assert_eq!(queue.queued(), ["a", "b"]);
    assert!(queue.history_writes().is_empty());
    assert_eq!(head_user_paused(&queue), None);

    // The startup resume holds the head; coming online runs it.
    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("a"), 0);
    assert_eq!(queue.state(), "paused");
    queue.online(true).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.installs("b"), 0);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn a_run_the_exit_cut_short_stays_queued() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.scenario.fakes.ctx.shutdown.token().cancel();
    // A store op the shutdown ended answers an abort, exactly as a cancelled one does.
    queue.settle("a", "abort").await;

    assert_eq!(queue.queued(), ["a", "b"]);
    assert!(queue.history_writes().is_empty());
    assert!(queue.finished().is_empty());
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.pending().is_empty());
}

/// The renderer's "clear finished" is a write of the `finished` key, past the actor.
#[tokio::test(start_paused = true)]
async fn a_cleared_history_stays_cleared() {
    let mut entry = element_value("old", "gog");
    entry["status"] = json!("done");
    let mut queue = Queue::new(json!({ "seed": { "queue": [], "finished": [entry] } }));
    assert_eq!(queue.finished(), ["old:done"]);

    queue
        .scenario
        .store
        .set("finished", gamelib_store::json::Json::Arr(Vec::new()))
        .unwrap();
    assert!(
        queue.finished().is_empty(),
        "the answer to getDMQueueInformation follows the clear"
    );

    queue.scenario.enqueue("a", "gog").await;
    queue.settle("a", "done").await;
    assert_eq!(queue.history_writes(), [["a:done"]]);
    assert_eq!(queue.finished(), ["a:done"]);
}

/// A queue whose GOG games `a` and `b` each have a folder on disk that a cancel with "Delete Files"
/// would remove.
fn with_folders() -> Queue {
    Queue::new(json!({
        "files": ["games/A/keep", "games/B/keep"],
        "games": {
            "gog:a": { "info": { "folder_name": "A" } },
            "gog:b": { "info": { "folder_name": "B" } },
        },
    }))
}

impl Queue {
    /// The fixture files that have been deleted so far.
    fn removed_files(&mut self) -> Vec<String> {
        self.scenario.fakes.record_removed_files();
        let effects = self.effects().iter();
        effects
            .filter(|e| e["kind"] == "fileRemoved")
            .map(|e| e["path"].as_str().unwrap().to_owned())
            .collect()
    }
}

// The confirmation dialog stays open for as long as the user takes, so the download it asks about
// can finish first. What it installed is then not the cancel's to delete (93 review CR-02).
#[tokio::test(start_paused = true)]
async fn delete_files_after_the_download_completed_deletes_nothing() {
    let mut queue = with_folders();
    queue.scenario.enqueue("a", "gog").await;
    queue.settle("a", "done").await;
    queue.run(cancel_of("a", "gog", true)).await;

    assert!(queue.removed_files().is_empty());
    assert_eq!(queue.finished(), ["a:done"]);
}

#[tokio::test(start_paused = true)]
async fn delete_files_after_the_next_download_started_leaves_that_one_alone() {
    let mut queue = with_folders();
    queue.scenario.enqueue("a", "gog").await;
    queue.scenario.enqueue("b", "gog").await;
    queue.settle("a", "done").await;
    let token = queue.scenario.fakes.runner.cancel_token("b");

    queue.run(cancel_of("a", "gog", true)).await;

    assert!(queue.removed_files().is_empty());
    assert!(!token.is_cancelled());
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn a_cancel_names_the_runner_as_well_as_the_app() {
    let mut queue = with_folders();
    queue.scenario.enqueue("a", "gog").await;
    let token = queue.scenario.fakes.runner.cancel_token("a");

    queue.run(cancel_of("a", "nile", true)).await;

    assert!(queue.removed_files().is_empty());
    assert!(!token.is_cancelled());
    assert_eq!(queue.queued(), ["a"]);
}

// A queued download that nothing has started has no files of its own yet.
#[tokio::test(start_paused = true)]
async fn delete_files_for_a_download_that_has_not_started_only_unqueues_it() {
    let mut queue = with_folders();
    queue.scenario.enqueue("a", "gog").await;
    queue.scenario.enqueue("b", "gog").await;
    let token = queue.scenario.fakes.runner.cancel_token("a");

    queue.run(cancel_of("b", "gog", true)).await;

    assert!(queue.removed_files().is_empty());
    assert!(!token.is_cancelled());
    assert_eq!(queue.queued(), ["a"]);
    assert_eq!(queue.pending(), ["install:gog:a"]);
}

#[tokio::test(start_paused = true)]
async fn delete_files_for_the_running_download_still_deletes_them() {
    let mut queue = with_folders();
    queue.scenario.enqueue("a", "gog").await;
    queue.run(cancel_of("a", "gog", true)).await;

    assert_eq!(queue.removed_files(), ["{home}/games/A/keep"]);
}

// An enqueue in the wait for the startup resume used to start the persisted head on a pass that was
// not the startup one, so a Steam download ran with nobody asking for it (93 review CR-04, D-03).
#[tokio::test(start_paused = true)]
async fn enqueue_before_startup_does_not_start_a_persisted_steam_head() {
    let mut queue = persisted(vec![element_value("570", "steam")]);
    park().await;
    queue.scenario.enqueue("b", "gog").await;

    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "idle");
    assert_eq!(queue.queued(), ["570", "b"]);

    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("570"), 0);
    assert!(queue.pending().is_empty());
    assert!(queue.effects().iter().any(|e| e["kind"] == "log"
        && e["text"]
            .as_str()
            .unwrap()
            .contains("surfacing as resumable")));

    // The user's Resume is what starts it.
    queue.run(Command::Resume).await;
    assert_eq!(queue.pending(), ["install:steam:570"]);
}

#[tokio::test(start_paused = true)]
async fn a_persisted_steam_download_behind_a_cancelled_head_waits_for_startup() {
    let mut queue = persisted(vec![
        element_value("a", "gog"),
        element_value("570", "steam"),
    ]);
    park().await;
    cancel(&queue).await;
    queue.scenario.enqueue("b", "gog").await;

    assert_eq!(queue.installs("570"), 0);
    assert!(queue.pending().is_empty());

    queue.run(Command::Startup).await;
    assert_eq!(queue.installs("570"), 0);
    assert!(queue.pending().is_empty());
}

// D-03 is about what an earlier process left behind. A Steam download asked for in this one is not
// deferred because the startup loop is what reaches it.
#[tokio::test(start_paused = true)]
async fn a_steam_download_asked_for_before_startup_runs_after_the_persisted_head() {
    let mut queue = persisted(vec![element_value("a", "gog")]);
    park().await;
    queue.scenario.enqueue("570", "steam").await;
    queue.run(Command::Startup).await;
    assert_eq!(queue.pending(), ["install:gog:a"]);

    queue.settle("a", "done").await;
    assert_eq!(queue.installs("570"), 1);
    assert_eq!(queue.state(), "running");
}

/// A queue that is waiting for the host to say whether the Steam install `570` at its head is
/// already installed, and the sender that lets it answer. `rest` is queued behind `570`.
async fn checking_a_steam_head(
    input: Value,
    rest: &[&str],
) -> (Queue, tokio::sync::oneshot::Sender<()>) {
    let queue = Queue::new(input);
    queue.scenario.enqueue("a", "gog").await;
    queue.scenario.enqueue("570", "steam").await;
    for app in rest {
        queue.scenario.enqueue(app, "gog").await;
    }
    let answer = queue.scenario.fakes.host.hold_head_check();
    queue.settle("a", "done").await;
    assert_eq!(queue.queued().first().map(String::as_str), Some("570"));
    assert!(queue.pending().is_empty());
    (queue, answer)
}

// The check answers asynchronously, and the actor serves commands meanwhile (93 review WR-01).
#[tokio::test(start_paused = true)]
async fn a_pause_while_a_steam_head_is_checked_holds() {
    let (mut queue, answer) = checking_a_steam_head(json!({}), &[]).await;
    queue.run(Command::Pause).await;
    drop(answer);
    park().await;

    assert_eq!(queue.installs("570"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");

    // Another download goes ahead of it, and the pause stays on the one it was made on.
    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.queued(), ["b", "570"]);
    assert_eq!(queue.user_paused("570"), Some(json!(true)));

    queue.run(resume_of("570", "steam")).await;
    assert_eq!(queue.installs("570"), 0, "it waits its turn");
    queue.settle("b", "done").await;
    assert_eq!(queue.installs("570"), 1);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn going_offline_while_a_steam_head_is_checked_holds() {
    let (mut queue, answer) = checking_a_steam_head(json!({}), &[]).await;
    queue.online(false).await;
    drop(answer);
    park().await;

    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.state(), "paused");

    queue.online(true).await;
    assert_eq!(queue.installs("570"), 1);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn a_pause_of_a_checked_steam_head_starts_the_download_behind_it() {
    let input = json!({
        "rust": { "steaminstall_queue_head_installed": [{ "resolve": true }] },
    });
    let (mut queue, answer) = checking_a_steam_head(input, &["b"]).await;
    queue.run(Command::Pause).await;
    assert_eq!(queue.installs("b"), 1);
    drop(answer);
    park().await;

    // The answer was about a download that is paused behind `b` by now, so it stays.
    assert_eq!(queue.queued(), ["b", "570"]);
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.state(), "running");

    queue.settle("b", "done").await;
    assert_eq!(queue.state(), "paused");

    // Resumed, it is asked about again, and Steam has installed it.
    queue.run(Command::Resume).await;
    assert!(queue.queued().is_empty());
    assert_eq!(queue.installs("570"), 0);
}

// The pause was the cancelled download's: what is queued after it runs.
#[tokio::test(start_paused = true)]
async fn an_enqueue_after_the_paused_download_was_cancelled_starts() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    cancel(&queue).await;
    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.installs("b"), 1);
    assert_eq!(queue.state(), "running");
}

// A pause can race the last moments of a download, and the runner still answers `done` (93 review
// WR-04).
#[tokio::test(start_paused = true)]
async fn a_download_that_finished_under_a_user_pause_is_recorded_and_removed() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "done").await;

    assert_eq!(queue.history_writes(), [["a:done"]]);
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(
        queue.notifications(),
        [
            "Title of a: Installation Started",
            "Title of a: Installation Finished",
            "Title of b: Installation Started",
        ]
    );
    // The pause was the finished download's, so the next one runs.
    assert_eq!(queue.state(), "running");
    assert_eq!(queue.user_paused("b"), None);
    assert_eq!(queue.pending(), ["install:gog:b"]);
}

#[tokio::test(start_paused = true)]
async fn a_download_that_finished_under_an_offline_pause_is_not_run_again() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.online(false).await;
    queue.settle("a", "done").await;

    assert_eq!(queue.history_writes(), [["a:done"]]);
    assert_eq!(queue.queued(), ["b"]);
    assert_eq!(queue.state(), "paused");
    assert_eq!(head_user_paused(&queue), None);
    assert_eq!(queue.installs("b"), 0);

    queue.online(true).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.installs("b"), 1);
}

// Nothing is left for the pause to hold, so it does not hold back the next download.
#[tokio::test(start_paused = true)]
async fn the_last_download_finishing_under_a_pause_leaves_the_queue_idle() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "done").await;

    assert!(queue.queued().is_empty());
    assert_eq!(queue.state(), "idle");

    queue.scenario.enqueue("c", "gog").await;
    assert_eq!(queue.installs("c"), 1);
    assert_eq!(queue.state(), "running");
}

impl Queue {
    /// The persisted queue as `runner:app`.
    fn queued_entries(&self) -> Vec<String> {
        let file = self.scenario.file();
        let elements = file["queue"].as_array().into_iter().flatten();
        let text = |e: &Value, key: &str| e["params"][key].as_str().unwrap().to_owned();
        elements
            .map(|e| format!("{}:{}", text(e, "runner"), text(e, "appName")))
            .collect()
    }
}

// GOG and Steam both use numeric ids, and a queue entry is an app name and a runner (93 review
// WR-05).
#[tokio::test(start_paused = true)]
async fn a_settle_does_not_remove_the_other_stores_download_of_the_same_app_name() {
    let mut queue = Queue::new(json!({}));
    queue.scenario.enqueue("1", "gog").await;
    queue.scenario.enqueue("1", "nile").await;

    queue.run(cancel_of("1", "gog", false)).await;
    assert_eq!(queue.queued_entries(), ["nile:1"]);

    queue.settle("1", "abort").await;
    assert_eq!(queue.queued_entries(), ["nile:1"]);
    assert_eq!(queue.installs("1"), 2);
    assert_eq!(queue.pending(), ["install:nile:1"]);
}

#[tokio::test(start_paused = true)]
async fn a_cancel_does_not_remove_the_other_stores_download_of_the_same_app_name() {
    let queue = Queue::new(json!({}));
    queue.scenario.enqueue("1", "gog").await;
    queue.scenario.enqueue("1", "nile").await;

    queue.run(cancel_of("1", "nile", false)).await;

    assert_eq!(queue.queued_entries(), ["gog:1"]);
    assert_eq!(queue.pending(), ["install:gog:1"]);
}

const BUSY_NOTICE: &str =
    "Title of 570: Another operation is running for this game. Try again when it finishes.";

impl Queue {
    /// Queues a Steam element of `kind` for `570`.
    async fn enqueue_steam(&self, kind: &str) {
        let mut element = element_value("570", "steam");
        element["type"] = json!(kind);
        self.run(Command::Enqueue {
            element: element.into(),
        })
        .await;
    }

    /// Every `gameStatusUpdate` status the renderer was sent for `app`, in order.
    fn statuses(&mut self, app: &str) -> Vec<String> {
        let effects = self.effects().iter();
        effects
            .filter(|e| e["kind"] == "emit" && e["channel"] == "gameStatusUpdate")
            .filter(|e| e["args"][0]["appName"] == app)
            .map(|e| e["args"][0]["status"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Every effect of `kind` so far.
    fn count(&mut self, kind: &str) -> usize {
        self.effects().iter().filter(|e| e["kind"] == kind).count()
    }

    /// The notifications about `570`.
    fn steam_notifications(&mut self) -> Vec<String> {
        let mut all = self.notifications();
        all.retain(|line| line.starts_with("Title of 570: "));
        all
    }

    /// Settles the runner's call for `570` with a whole `resolve` object.
    async fn resolve_steam(&self, resolve: Value) {
        self.scenario
            .fakes
            .runner
            .settle("570", &json!({ "resolve": resolve }));
        park().await;
    }
}

// 95.3 WR-02: an uninstall holds the title, so the queued update must not draw over its tile.
#[tokio::test(start_paused = true)]
async fn a_steam_update_of_a_busy_title_sends_no_frame_and_says_so() {
    let mut queue = Queue::with(&["a"]).await;
    queue.enqueue_steam("update").await;
    assert_eq!(queue.statuses("570"), ["queued"]);
    queue.scenario.fakes.runner.set_busy("570");
    queue.settle("a", "done").await;

    assert!(queue.pending().is_empty(), "the runner was never asked");
    assert_eq!(queue.statuses("570"), ["queued"]);
    assert_eq!(queue.steam_notifications(), [BUSY_NOTICE]);
    assert_eq!(queue.count("dialog"), 0);
    assert_eq!(queue.finished(), ["a:done", "570:error"]);
    assert!(queue.queued().is_empty());
    assert_eq!(queue.state(), "idle");
}

// The title was taken after the queue asked: the runner answers busy.
#[tokio::test(start_paused = true)]
async fn a_steam_update_that_loses_the_race_sends_no_done() {
    let mut queue = Queue::new(json!({}));
    queue.enqueue_steam("update").await;
    queue
        .resolve_steam(json!({ "status": "error", "error": "busy", "busy": true }))
        .await;

    assert_eq!(queue.statuses("570"), ["queued", "updating"]);
    let notices = queue.steam_notifications();
    assert_eq!(notices.last().map(String::as_str), Some(BUSY_NOTICE));
    assert!(!notices.contains(&"Title of 570: Update Failed".to_owned()));
    assert_eq!(queue.finished(), ["570:error"]);
}

#[tokio::test(start_paused = true)]
async fn a_steam_update_that_fails_still_sends_done_and_update_failed() {
    let mut queue = Queue::new(json!({}));
    queue.enqueue_steam("update").await;
    queue
        .resolve_steam(json!({ "status": "error", "error": "no" }))
        .await;

    assert_eq!(queue.statuses("570"), ["queued", "updating", "done"]);
    assert_eq!(
        queue.steam_notifications().last().map(String::as_str),
        Some("Title of 570: Update Failed")
    );
}

impl Queue {
    /// How many times the runner was asked for `op` on `570`.
    fn steam_calls(&mut self, op: &str) -> usize {
        let calls = self.effects().iter();
        calls
            .filter(|e| e["kind"] == "runner" && e["op"] == op && e["appName"] == "570")
            .count()
    }
}

// A `queued` frame would replace the running operation's tile, and no `done` would take it down.
#[tokio::test(start_paused = true)]
async fn a_steam_install_of_a_busy_title_sends_no_frame_and_touches_nothing() {
    let mut queue = Queue::new(json!({ "controllers": ["570"] }));
    queue.scenario.enqueue("a", "gog").await;
    queue.scenario.fakes.runner.set_busy("570");
    queue.enqueue_steam("install").await;
    queue.scenario.enqueue("b", "gog").await;
    queue.settle("a", "done").await;

    assert_eq!(queue.statuses("570"), Vec::<String>::new());
    assert_eq!(queue.steam_calls("install"), 0);
    assert_eq!(queue.steam_calls("stop"), 0);
    assert_eq!(queue.count("abort"), 0);
    assert_eq!(queue.count("dialog"), 0);
    assert_eq!(queue.steam_notifications(), [BUSY_NOTICE]);
    assert_eq!(queue.finished(), ["a:done", "570:error"]);
    assert_eq!(queue.pending(), ["install:gog:b"], "the next one starts");
}

#[tokio::test(start_paused = true)]
async fn a_steam_install_that_loses_the_race_leaves_the_other_operation_alone() {
    let mut queue = Queue::new(json!({ "controllers": ["570"] }));
    queue.enqueue_steam("install").await;
    queue
        .resolve_steam(json!({ "status": "error", "error": "busy", "busy": true }))
        .await;

    assert_eq!(queue.statuses("570"), ["queued", "installing"]);
    assert_eq!(queue.steam_calls("stop"), 0);
    assert_eq!(queue.count("abort"), 0);
    assert_eq!(queue.count("dialog"), 0);
    let notices = queue.steam_notifications();
    assert_eq!(notices.last().map(String::as_str), Some(BUSY_NOTICE));
    assert!(!notices.contains(&"Title of 570: Installation Failed".to_owned()));
    assert_eq!(queue.finished(), ["570:error"]);
}

#[tokio::test(start_paused = true)]
async fn a_steam_install_that_fails_still_aborts_stops_and_says_so() {
    let mut queue = Queue::new(json!({ "controllers": ["570"] }));
    queue.enqueue_steam("install").await;
    queue
        .resolve_steam(json!({ "status": "error", "error": "no" }))
        .await;

    assert_eq!(queue.statuses("570"), ["queued", "installing", "done"]);
    assert_eq!(queue.steam_calls("stop"), 1);
    assert_eq!(queue.count("abort"), 1);
    assert_eq!(queue.count("dialog"), 1);
}

fn resume_of(app: &str, runner: &str) -> Command {
    Command::ResumeEntry {
        app_name: app.to_owned(),
        runner: runner.to_owned(),
    }
}

fn remove_of(app: &str) -> Command {
    Command::Remove {
        app_name: app.to_owned(),
    }
}

impl Queue {
    /// The persisted entry of `app`, or `null`.
    fn entry(&self, app: &str) -> Value {
        let file = self.scenario.file();
        let mut elements = file["queue"].as_array().into_iter().flatten();
        let found = elements.find(|e| e["params"]["appName"] == app);
        found.cloned().unwrap_or_default()
    }

    /// The persisted `userPaused` of `app`, or `None` when it has no such key.
    fn user_paused(&self, app: &str) -> Option<Value> {
        self.entry(app).get("userPaused").cloned()
    }

    /// How many times a runner was asked to install or update `app`.
    fn runs_of(&mut self, app: &str) -> usize {
        let calls = self.effects().iter();
        calls
            .filter(|e| e["kind"] == "runner" && e["appName"] == app)
            .filter(|e| e["op"] == "install" || e["op"] == "update")
            .count()
    }

    async fn enqueue_value(&self, element: Value) {
        self.run(Command::Enqueue {
            element: element.into(),
        })
        .await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_or_a_removal_of_a_paused_download_moves_the_queue_on() {
    for command in [cancel_of("a", "gog", false), remove_of("a")] {
        // After the abort has settled, the next one runs already and stays.
        let mut queue = Queue::with(&["a", "b"]).await;
        queue.run(Command::Pause).await;
        queue.settle("a", "abort").await;
        queue.run(command.clone()).await;
        assert_eq!(queue.queued(), ["b"], "{command:?}");
        assert_eq!(queue.pending(), ["install:gog:b"], "{command:?}");
        assert_eq!(queue.installs("b"), 1, "{command:?}");
        assert_eq!(queue.state(), "running", "{command:?}");
        assert_eq!(queue.finished(), ["a:abort"], "{command:?}");

        // Before it has, the settle is what starts the next one.
        let mut queue = Queue::with(&["a", "b"]).await;
        queue.run(Command::Pause).await;
        queue.run(command.clone()).await;
        assert_eq!(queue.installs("b"), 0, "{command:?}");
        assert!(queue.history_writes().is_empty(), "{command:?}");
        queue.settle("a", "abort").await;
        assert_eq!(queue.queued(), ["b"], "{command:?}");
        assert_eq!(queue.installs("b"), 1, "{command:?}");
        assert_eq!(queue.history_writes(), [["a:abort"]], "{command:?}");
        assert_eq!(queue.finished(), ["a:abort"], "{command:?}");
        assert_eq!(queue.state(), "running", "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_resumed_download_waits_its_turn() {
    let mut queue = Queue::with(&["a", "b", "c"]).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    assert_eq!(queue.pending(), ["install:gog:b"]);
    let token = queue.scenario.fakes.runner.cancel_token("b");

    queue.run(resume_of("a", "gog")).await;
    assert!(!token.is_cancelled());
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.user_paused("a"), None);
    assert_eq!(queue.queued(), ["b", "a", "c"]);

    queue.settle("b", "done").await;
    assert_eq!(queue.pending(), ["install:gog:a"]);
    assert_eq!(queue.installs("c"), 0);
    queue.settle("a", "done").await;
    assert_eq!(queue.pending(), ["install:gog:c"]);

    // A download that is not queued is nobody's to resume.
    let before = queue.effects().len();
    queue.run(resume_of("a", "gog")).await;
    queue.run(resume_of("c", "nile")).await;
    assert_eq!(queue.effects().len(), before);
}

/// A queue that booted with `elements` and has had its startup resume.
async fn restarted(elements: Vec<Value>) -> Queue {
    let queue = persisted(elements);
    queue.run(Command::Startup).await;
    queue
}

fn two_steam() -> Vec<Value> {
    vec![element_value("570", "steam"), element_value("571", "steam")]
}

#[tokio::test(start_paused = true)]
async fn nothing_but_its_own_resume_starts_a_deferred_steam_download() {
    for command in [
        cancel_of("570", "steam", false),
        remove_of("570"),
        Command::Pause,
    ] {
        let mut queue = restarted(two_steam()).await;
        queue.run(command.clone()).await;
        assert_eq!(queue.installs("571"), 0, "{command:?}");
        assert_eq!(queue.installs("570"), 0, "{command:?}");
        assert!(queue.pending().is_empty(), "{command:?}");
        assert_eq!(queue.state(), "idle", "{command:?}");
        assert_eq!(queue.queued()[0], "571", "{command:?}");

        queue.run(Command::Resume).await;
        assert_eq!(queue.pending(), ["install:steam:571"], "{command:?}");
        assert_eq!(queue.installs("570"), 0, "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_deferred_steam_download_stays_deferred_after_the_one_ahead_of_it_finishes() {
    let mut queue = restarted(two_steam()).await;
    queue.run(Command::Resume).await;
    assert_eq!(queue.pending(), ["install:steam:570"]);
    queue.settle("570", "done").await;

    assert_eq!(queue.installs("571"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.queued(), ["571"]);
    assert_eq!(queue.state(), "idle");
}

#[tokio::test(start_paused = true)]
async fn a_download_resumed_past_a_deferred_one_leaves_it_paused() {
    let mut queue = restarted(vec![element_value("570", "steam"), flagged("b")]).await;
    queue.run(resume_of("b", "gog")).await;
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.queued(), ["b", "570"]);
    assert_eq!(queue.user_paused("570"), Some(json!(true)));
    assert_eq!(queue.user_paused("b"), None);

    queue.run(resume_of("570", "steam")).await;
    assert_eq!(queue.installs("570"), 0, "it waits its turn");
    queue.settle("b", "done").await;
    assert_eq!(queue.pending(), ["install:steam:570"]);
}

#[tokio::test(start_paused = true)]
async fn a_new_download_goes_past_a_deferred_one() {
    let mut queue = restarted(vec![element_value("570", "steam")]).await;
    queue.scenario.enqueue("c", "gog").await;

    assert_eq!(queue.pending(), ["install:gog:c"]);
    assert_eq!(queue.installs("570"), 0);
    assert_eq!(queue.queued(), ["c", "570"]);
    queue.settle("c", "done").await;
    assert_eq!(queue.installs("570"), 0);
}

#[tokio::test(start_paused = true)]
async fn asking_for_a_deferred_title_by_hand_ends_the_deferral() {
    let unattended = || {
        let mut element = element_value("570", "steam");
        element["params"]["unattended"] = json!(true);
        element
    };

    let queue = restarted(vec![element_value("570", "steam")]).await;
    queue.enqueue_value(unattended()).await;
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "idle");
    queue.scenario.enqueue("570", "steam").await;
    assert_eq!(queue.pending(), ["install:steam:570"]);

    // And when the queue had paused it for being passed over.
    for by_hand in [true, false] {
        let mut queue = restarted(vec![
            element_value("570", "steam"),
            element_value("b", "gog"),
        ])
        .await;
        queue.scenario.enqueue("c", "gog").await;
        assert_eq!(queue.pending(), ["install:gog:b"]);
        assert_eq!(queue.user_paused("570"), Some(json!(true)));

        if by_hand {
            queue.scenario.enqueue("570", "steam").await;
            assert_eq!(queue.user_paused("570"), None);
        } else {
            queue.enqueue_value(unattended()).await;
            assert_eq!(queue.user_paused("570"), Some(json!(true)));
        }
        assert_eq!(queue.installs("570"), 0, "`b` is running");
        queue.settle("b", "done").await;
        let expected = if by_hand {
            "install:steam:570"
        } else {
            "install:gog:c"
        };
        assert_eq!(queue.pending(), [expected]);
    }
}

#[tokio::test(start_paused = true)]
async fn resume_by_name_starts_at_once_when_nothing_runs() {
    let queue = restarted(vec![flagged("a"), flagged("b")]).await;
    assert!(queue.pending().is_empty());

    queue.run(resume_of("b", "gog")).await;
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.user_paused("b"), None);
    assert_eq!(queue.user_paused("a"), Some(json!(true)));
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn a_new_download_starts_when_everything_else_is_paused() {
    let queue = Queue::with(&["a"]).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    assert_eq!(queue.state(), "paused");

    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn going_offline_before_a_paused_run_settles_holds_the_next_one() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.run(Command::Pause).await;
    queue.online(false).await;
    queue.settle("a", "abort").await;
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.history_writes().is_empty());
    assert_eq!(queue.state(), "paused");

    queue.online(true).await;
    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.user_paused("a"), Some(json!(true)));
}

#[tokio::test(start_paused = true)]
async fn a_download_queued_offline_behind_a_paused_one_waits() {
    for restart in [false, true] {
        let mut queue = if restart {
            let queue = Queue::new(json!({
                "online": false,
                "seed": { "queue": [flagged("a")], "finished": [] },
            }));
            queue.run(Command::Startup).await;
            queue
        } else {
            let queue = Queue::with(&["a"]).await;
            queue.run(Command::Pause).await;
            queue.settle("a", "abort").await;
            queue.online(false).await;
            queue
        };

        queue.scenario.enqueue("c", "gog").await;
        assert_eq!(queue.installs("c"), 0, "restart: {restart}");
        assert!(queue.finished().is_empty(), "restart: {restart}");
        assert_eq!(queue.state(), "paused", "restart: {restart}");

        queue.online(true).await;
        assert_eq!(queue.pending(), ["install:gog:c"], "restart: {restart}");
        assert_eq!(queue.user_paused("a"), Some(json!(true)));

        // A paused download resumed offline is held, not failed.
        queue.settle("c", "done").await;
        queue.online(false).await;
        queue.run(Command::Resume).await;
        assert_eq!(queue.finished(), ["c:done"], "restart: {restart}");
        assert!(queue.pending().is_empty(), "restart: {restart}");
        assert_eq!(queue.state(), "paused", "restart: {restart}");
        queue.online(true).await;
        assert_eq!(queue.pending(), ["install:gog:a"], "restart: {restart}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_user_pause_during_an_offline_hold_stays_after_the_connection_is_back() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.online(false).await;
    queue.settle("a", "abort").await;
    queue.run(Command::Pause).await;
    queue.online(true).await;

    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.user_paused("a"), Some(json!(true)));
}

#[tokio::test(start_paused = true)]
async fn a_restart_runs_what_is_not_paused() {
    for seed in [
        vec![flagged("a"), element_value("b", "gog")],
        vec![element_value("b", "gog"), flagged("a")],
    ] {
        let mut queue = restarted(seed).await;
        assert_eq!(queue.pending(), ["install:gog:b"]);
        assert_eq!(queue.installs("a"), 0);
        assert_eq!(queue.user_paused("a"), Some(json!(true)));
        assert_eq!(queue.state(), "running");
    }
}

/// A Windows GOG install element.
fn windows_gog(app: &str) -> Value {
    let mut element = element_value(app, "gog");
    element["params"]["platformToInstall"] = json!("Windows");
    element
}

/// What the shell queues for the GOG redistributables, before its dependencies are set.
fn redist_value() -> Value {
    json!({
        "type": "update",
        "addToQueueTime": 2000,
        "startTime": 0,
        "endTime": 0,
        "params": {
            "appName": "gog-redist",
            "runner": "gog",
            "path": "{home}/tools/redist/gog",
            "platformToInstall": "windows",
            "gameInfo": { "app_name": "gog-redist", "title": "Redist", "runner": "gog" },
        },
    })
}

/// `w` and `lost` need dependency `A`, `w2` needs `B`, and `plain` needs none. The redist lookup
/// answers `lookups` times with an element and then fails.
fn redist_input(lookups: usize) -> Value {
    let needs = |dependency: &str| json!({ "installInfo": { "manifest": { "dependencies": [dependency] } } });
    let mut answers = vec![json!({ "resolve": redist_value() }); lookups];
    answers.push(json!({ "reject": { "message": "not ready" } }));
    json!({
        "games": {
            "gog:w": needs("A"),
            "gog:lost": needs("A"),
            "gog:w2": needs("B"),
            "gog:plain": { "installInfo": { "manifest": {} } },
        },
        "rust": { "gog_redist_queue_element": answers },
    })
}

/// `[gog-redist, w]`, and `c` behind them, with the redistributables running.
async fn redist_queue(with_c: bool) -> Queue {
    let queue = Queue::new(redist_input(8));
    queue.enqueue_value(windows_gog("w")).await;
    if with_c {
        queue.scenario.enqueue("c", "legendary").await;
    }
    queue
}

async fn pause_the_redist(queue: &Queue) {
    queue.run(Command::Pause).await;
    queue.settle("gog-redist", "abort").await;
}

#[tokio::test(start_paused = true)]
async fn a_paused_redist_holds_the_game_that_needs_it_and_no_other() {
    let mut queue = redist_queue(true).await;
    assert_eq!(queue.pending(), ["update:gog:gog-redist"]);
    pause_the_redist(&queue).await;
    assert_eq!(queue.pending(), ["install:legendary:c"]);
    assert_eq!(queue.installs("w"), 0);
    assert_eq!(queue.queued(), ["c", "gog-redist", "w"]);
    assert_eq!(queue.user_paused("w"), None);

    queue.run(resume_of("gog-redist", "gog")).await;
    assert_eq!(queue.pending(), ["install:legendary:c"]);
    queue.settle("c", "done").await;
    assert_eq!(queue.pending(), ["update:gog:gog-redist"]);
    queue.settle("gog-redist", "done").await;
    assert_eq!(queue.pending(), ["install:gog:w"]);

    let mut queue = redist_queue(false).await;
    pause_the_redist(&queue).await;
    assert!(queue.pending().is_empty());
    assert_eq!(queue.installs("w"), 0);
    assert_eq!(queue.state(), "paused");

    // Nor does a restart let it through.
    queue.scenario.restart();
    park().await;
    queue.run(Command::Startup).await;
    assert!(queue.pending().is_empty());
    assert_eq!(queue.installs("w"), 0);
    assert_eq!(queue.state(), "paused");
}

#[tokio::test(start_paused = true)]
async fn a_second_game_adds_to_the_queued_redist() {
    let mut queue = redist_queue(false).await;
    pause_the_redist(&queue).await;

    queue.enqueue_value(windows_gog("w2")).await;
    assert_eq!(queue.queued(), ["gog-redist", "w", "w2"]);
    assert_eq!(
        queue.entry("gog-redist")["params"]["dependencies"],
        json!(["A", "B"])
    );
    assert!(queue.pending().is_empty());
    assert_eq!(queue.installs("w2"), 0);

    queue.enqueue_value(windows_gog("plain")).await;
    assert_eq!(queue.pending(), ["install:gog:plain"]);
    assert_eq!(queue.entry("plain")["needsNoRedist"], json!(true));

    // Queued again by the boot check, the entry loses no dependency.
    let mut again = redist_value();
    again["params"]["dependencies"] = json!(["C"]);
    queue.enqueue_value(again).await;
    assert_eq!(
        queue.entry("gog-redist")["params"]["dependencies"],
        json!(["C", "A", "B"])
    );
}

#[tokio::test(start_paused = true)]
async fn a_dependency_added_while_the_redist_runs_is_installed_before_the_games() {
    let mut queue = redist_queue(false).await;
    queue.enqueue_value(windows_gog("w2")).await;
    assert_eq!(queue.queued(), ["gog-redist", "w", "w2"]);

    queue.settle("gog-redist", "done").await;
    assert_eq!(queue.pending(), ["update:gog:gog-redist"]);
    assert_eq!(queue.runs_of("gog-redist"), 2);
    assert!(queue.history_writes().is_empty());
    assert_eq!(queue.installs("w"), 0);
    let asked: Vec<Value> = queue
        .effects()
        .iter()
        .filter(|e| e["kind"] == "runner" && e["op"] == "update")
        .map(|e| e["args"][0]["dependencies"].clone())
        .collect();
    assert_eq!(asked, [json!(["A"]), json!(["A", "B"])]);

    queue.settle("gog-redist", "done").await;
    assert_eq!(queue.pending(), ["install:gog:w"]);
    assert_eq!(queue.finished(), ["gog-redist:done"]);
}

#[tokio::test(start_paused = true)]
async fn only_a_lookup_that_found_nothing_needed_lets_a_game_past_the_redist() {
    // One answer: the lookup for `w`. Every later one fails.
    let mut queue = Queue::new(redist_input(1));
    queue.enqueue_value(windows_gog("w")).await;
    pause_the_redist(&queue).await;

    let mut marked = windows_gog("lost");
    marked["needsNoRedist"] = json!(true);
    queue.enqueue_value(marked.clone()).await;
    assert_eq!(queue.entry("lost").get("needsNoRedist"), None);
    assert_eq!(queue.installs("lost"), 0);
    // Queued again, which looks nothing up.
    queue.enqueue_value(marked).await;
    assert_eq!(queue.entry("lost").get("needsNoRedist"), None);
    assert_eq!(queue.installs("lost"), 0);
    assert!(queue.pending().is_empty());

    queue.enqueue_value(windows_gog("plain")).await;
    assert_eq!(queue.pending(), ["install:gog:plain"]);
    queue.enqueue_value(windows_gog("plain")).await;
    assert_eq!(queue.entry("plain")["needsNoRedist"], json!(true));
}

#[tokio::test(start_paused = true)]
async fn a_cancel_or_a_removal_of_the_paused_redist_starts_the_game() {
    for command in [
        cancel_of("gog-redist", "gog", false),
        remove_of("gog-redist"),
    ] {
        let queue = redist_queue(false).await;
        pause_the_redist(&queue).await;
        queue.run(command.clone()).await;
        assert_eq!(queue.pending(), ["install:gog:w"], "{command:?}");
        assert_eq!(queue.queued(), ["w"], "{command:?}");
        assert_eq!(queue.state(), "running", "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_game_queued_offline_with_its_redist_waits_for_the_connection() {
    let mut input = redist_input(8);
    input["online"] = json!(false);
    let queue = Queue::new(input);
    queue.enqueue_value(windows_gog("w")).await;
    assert!(queue.pending().is_empty());
    assert!(queue.finished().is_empty());
    assert_eq!(queue.state(), "paused");

    queue.online(true).await;
    assert_eq!(queue.pending(), ["update:gog:gog-redist"]);
    queue.settle("gog-redist", "done").await;
    assert_eq!(queue.pending(), ["install:gog:w"]);
}

#[tokio::test(start_paused = true)]
async fn delete_files_for_a_paused_download_behind_the_running_one_deletes_them() {
    let mut queue = with_folders();
    queue.scenario.enqueue("a", "gog").await;
    queue.scenario.enqueue("b", "gog").await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    let token = queue.scenario.fakes.runner.cancel_token("b");

    queue.run(cancel_of("a", "gog", true)).await;

    assert_eq!(queue.removed_files(), ["{home}/games/A/keep"]);
    assert!(!token.is_cancelled());
    assert_eq!(queue.queued(), ["b"]);
}

#[tokio::test(start_paused = true)]
async fn delete_files_for_a_paused_download_that_never_started_deletes_nothing() {
    let mut queue = Queue::new(json!({
        "files": ["games/A/keep", "games/B/keep"],
        "games": {
            "gog:a": { "info": { "folder_name": "A" } },
            "gog:b": { "info": { "folder_name": "B" } },
        },
        "seed": { "queue": [element_value("a", "gog"), flagged("b")], "finished": [] },
    }));
    queue.run(Command::Startup).await;

    queue.run(cancel_of("b", "gog", true)).await;

    assert!(queue.removed_files().is_empty());
    assert_eq!(queue.queued(), ["a"]);
}

#[tokio::test(start_paused = true)]
async fn removing_the_running_download_stops_it_and_keeps_its_files() {
    let mut queue = with_folders();
    queue.scenario.enqueue("a", "gog").await;
    queue.scenario.enqueue("b", "gog").await;
    let token = queue.scenario.fakes.runner.cancel_token("a");

    queue.run(remove_of("a")).await;
    assert!(token.is_cancelled());
    assert_eq!(queue.queued(), ["b"]);
    queue.settle("a", "abort").await;

    assert_eq!(queue.pending(), ["install:gog:b"]);
    assert!(queue.removed_files().is_empty());
    assert_eq!(queue.finished(), ["a:abort"]);
    assert_eq!(queue.state(), "running");
}

#[tokio::test(start_paused = true)]
async fn queueing_a_paused_download_again_keeps_its_pause_and_its_start_time() {
    let queue = Queue::with(&["a", "b"]).await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;
    let started = queue.entry("a")["startTime"].clone();
    assert_ne!(started, json!(0));

    queue.scenario.enqueue("a", "gog").await;

    assert_eq!(queue.entry("a")["startTime"], started);
    assert_eq!(queue.user_paused("a"), Some(json!(true)));
}

impl Queue {
    /// Queues an element of `kind` whose queued game info holds `title`, or no game info at all.
    async fn enqueue_titled(&self, app: &str, runner: &str, kind: &str, title: Option<&str>) {
        let mut element = element_value(app, runner);
        element["type"] = json!(kind);
        match title {
            Some(title) => element["params"]["gameInfo"]["title"] = json!(title),
            None => {
                element["params"]
                    .as_object_mut()
                    .unwrap()
                    .remove("gameInfo");
            }
        }
        self.run(Command::Enqueue {
            element: element.into(),
        })
        .await;
    }

    /// Every dialog so far, as `title: message`.
    fn dialogs(&mut self) -> Vec<String> {
        let effects = self.effects().iter();
        effects
            .filter(|e| e["kind"] == "dialog")
            .map(|e| {
                let text = |at: usize| e["args"][at].as_str().unwrap().to_owned();
                format!("{}: {}", text(0), text(1))
            })
            .collect()
    }

    /// The warning lines saying that nothing has a title for the game.
    fn untitled_warnings(&mut self) -> Vec<String> {
        let effects = self.effects().iter();
        effects
            .filter(|e| e["kind"] == "log" && e["level"] == "WARNING")
            .filter_map(|e| e["text"].as_str())
            .filter(|text| text.contains("has a title"))
            .map(str::to_owned)
            .collect()
    }
}

/// A queue whose library answers a null title for each key.
fn untitled_library(keys: &[&str], rust: Value) -> Queue {
    let games: serde_json::Map<String, Value> = keys
        .iter()
        .map(|key| (key.to_string(), json!({ "info": { "title": null } })))
        .collect();
    Queue::new(json!({ "games": games, "rust": rust }))
}

#[tokio::test(start_paused = true)]
async fn the_queued_title_names_a_game_the_library_has_no_title_for() {
    for (kind, verb) in [("install", "Installation"), ("update", "Update")] {
        let mut queue = untitled_library(&["gog:a"], json!({}));
        queue
            .enqueue_titled("a", "gog", kind, Some("Queued A"))
            .await;
        queue.settle("a", "done").await;

        assert_eq!(
            queue.notifications(),
            [
                format!("Queued A: {verb} Started"),
                format!("Queued A: {verb} Finished"),
            ],
            "{kind}"
        );
        assert!(queue.untitled_warnings().is_empty(), "{kind}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_game_nobody_has_a_title_for_is_shown_as_a_game_and_logged_by_id() {
    for (kind, verb) in [("install", "Installation"), ("update", "Update")] {
        let mut queue = untitled_library(&["gog:1207658777"], json!({}));
        queue.enqueue_titled("1207658777", "gog", kind, None).await;
        queue.settle("1207658777", "error").await;

        assert_eq!(
            queue.notifications(),
            [
                format!("A game: {verb} Started"),
                format!("A game: {verb} Failed"),
            ],
            "{kind}"
        );
        let warnings = queue.untitled_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("1207658777") && warnings[0].contains("gog"));
    }
}

#[tokio::test(start_paused = true)]
async fn an_untitled_games_failure_dialog_and_kept_files_notice_show_no_app_id() {
    let kept = json!({ "steaminstall_delete_cancelled": [
        { "resolve": { "status": "deleted", "keptSharedDirectory": true } }
    ] });
    let mut queue = untitled_library(&["steam:1207658777", "steam:570570"], kept);
    queue
        .enqueue_titled("1207658777", "steam", "install", None)
        .await;
    queue.settle("1207658777", "error").await;

    let dialogs = queue.dialogs();
    assert_eq!(dialogs.len(), 1, "{dialogs:?}");
    assert!(
        dialogs[0].contains("The installation of A game failed"),
        "{}",
        dialogs[0]
    );

    queue
        .enqueue_titled("570570", "steam", "install", None)
        .await;
    queue.run(cancel_of("570570", "steam", true)).await;
    queue.settle("570570", "abort").await;

    let notices = queue.notifications();
    assert!(
        notices.iter().any(|n| n
            == "A game: Download removed. Its folder was kept because another Steam game uses it."),
        "{notices:?}"
    );
    for shown in notices.iter().chain(&queue.dialogs()) {
        assert!(
            !shown.contains("1207658777") && !shown.contains("570570"),
            "{shown}"
        );
    }
}

impl Queue {
    /// The status of the last frame sent for `app`.
    fn last_status(&mut self, app: &str) -> String {
        let effects = self.effects().iter().rev();
        let mut frames = effects
            .filter(|e| e["kind"] == "emit" && e["channel"] == "gameStatusUpdate")
            .map(|e| &e["args"][0]);
        let frame = frames.find(|frame| frame["appName"] == app);
        frame.unwrap()["status"].as_str().unwrap().to_owned()
    }

    /// How many `done` frames have been sent for `app`.
    fn done_frames(&mut self, app: &str) -> usize {
        let effects = self.effects().iter();
        effects
            .filter(|e| e["kind"] == "emit" && e["channel"] == "gameStatusUpdate")
            .filter(|e| e["args"][0]["appName"] == app && e["args"][0]["status"] == "done")
            .count()
    }

    fn fail_store_writes(&self, fail: bool) {
        self.scenario
            .fakes
            .store_fails
            .store(fail, std::sync::atomic::Ordering::SeqCst);
    }
}

/// How the run of a cancel can end while the same title is queued again. A run that finished is
/// recorded as finished, and the new request still runs: the cancel may have deleted its files.
const LATE_ENDS: [&str; 2] = ["abort", "done"];

async fn requeued_then_paused(end: &str) {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(cancel_of("a", "gog", true)).await;
    queue.scenario.enqueue("a", "gog").await;
    queue.run(Command::Pause).await;
    let done_before = queue.done_frames("a");
    queue.settle("a", end).await;

    assert_eq!(queue.queued(), ["a"], "{end}");
    assert_eq!(queue.user_paused("a"), Some(json!(true)), "{end}");
    assert_eq!(queue.finished(), [format!("a:{end}")], "{end}");
    assert_eq!(queue.state(), "paused", "{end}");
    assert!(queue.pending().is_empty(), "{end}");
    // The one the run sends as it ends, and none from the queue.
    assert_eq!(queue.done_frames("a"), done_before + 1, "{end}");

    queue.run(Command::Resume).await;
    assert_eq!(queue.installs("a"), 2, "{end}");
    queue.settle("a", "done").await;
    assert_eq!(queue.finished(), ["a:done"], "{end}");
    assert!(queue.queued().is_empty(), "{end}");
}

async fn requeued_then_offline(end: &str) {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(cancel_of("a", "gog", true)).await;
    queue.scenario.enqueue("a", "gog").await;
    queue.online(false).await;
    queue.settle("a", end).await;

    assert_eq!(queue.queued(), ["a"], "{end}");
    assert_eq!(queue.finished(), [format!("a:{end}")], "{end}");
    assert_eq!(queue.state(), "paused", "{end}");
    assert_eq!(queue.last_status("a"), "queued", "{end}");

    queue.online(true).await;
    assert_eq!(queue.pending(), ["install:gog:a"], "{end}");
    assert_eq!(queue.installs("a"), 2, "{end}");
    assert_eq!(queue.state(), "running", "{end}");
}

async fn requeued_behind_another(end: &str) {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.run(cancel_of("a", "gog", true)).await;
    queue.scenario.enqueue("a", "gog").await;
    assert_eq!(queue.queued(), ["b", "a"], "{end}");
    queue.settle("a", end).await;

    assert_eq!(queue.queued(), ["b", "a"], "{end}");
    assert_eq!(queue.finished(), [format!("a:{end}")], "{end}");
    assert_eq!(queue.pending(), ["install:gog:b"], "{end}");
    assert_eq!(queue.last_status("a"), "queued", "{end}");

    queue.settle("b", "done").await;
    assert_eq!(queue.pending(), ["install:gog:a"], "{end}");
    assert_eq!(queue.installs("a"), 2, "{end}");
}

// With nothing in the way, the new request's start waits for the old run and supersedes it.
async fn requeued_at_the_head(end: &str) {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(cancel_of("a", "gog", true)).await;
    queue.scenario.enqueue("a", "gog").await;
    queue.settle("a", end).await;

    assert_eq!(queue.queued(), ["a"], "{end}");
    assert_eq!(queue.pending(), ["install:gog:a"], "{end}");
    assert_eq!(queue.installs("a"), 2, "{end}");
    assert!(queue.history_writes().is_empty(), "{end}");
}

#[test]
fn a_cancelled_run_keeps_the_download_queued_again_and_then_paused() {
    for end in LATE_ENDS {
        common::fakes::on_paused_runtime(move || requeued_then_paused(end));
    }
}

#[test]
fn a_cancelled_run_keeps_the_download_queued_again_and_then_held_offline() {
    for end in LATE_ENDS {
        common::fakes::on_paused_runtime(move || requeued_then_offline(end));
    }
}

#[test]
fn a_cancelled_run_keeps_the_download_queued_again_behind_another() {
    for end in LATE_ENDS {
        common::fakes::on_paused_runtime(move || requeued_behind_another(end));
    }
}

#[test]
fn a_download_queued_again_at_the_head_runs_however_the_cancelled_run_ends() {
    for end in LATE_ENDS {
        common::fakes::on_paused_runtime(move || requeued_at_the_head(end));
    }
}

// The new request is not in the queue until its size is known, and its `queued` tile is already up.
#[tokio::test(start_paused = true)]
async fn a_cancelled_run_leaves_the_tile_of_a_download_that_is_still_being_queued() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(cancel_of("a", "gog", false)).await;
    let sized = queue.scenario.fakes.host.hold_size_lookup();
    queue.scenario.enqueue("a", "gog").await;
    queue.settle("a", "abort").await;
    assert_eq!(queue.last_status("a"), "queued");

    drop(sized);
    park().await;
    assert_eq!(queue.pending(), ["install:gog:a"]);
    assert_eq!(queue.queued(), ["a"]);
}

#[tokio::test(start_paused = true)]
async fn a_second_cancel_removes_the_download_queued_again() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(cancel_of("a", "gog", false)).await;
    queue.scenario.enqueue("a", "gog").await;
    queue.run(cancel_of("a", "gog", false)).await;
    queue.settle("a", "abort").await;

    assert!(queue.queued().is_empty());
    assert!(queue.pending().is_empty());
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.finished(), ["a:abort"]);
}

// A cancel that could not be saved leaves its own entry. Nobody asked for that one again.
#[tokio::test(start_paused = true)]
async fn an_entry_a_cancel_could_not_remove_is_not_started_again() {
    for pause in [false, true] {
        let mut queue = Queue::with(&["a"]).await;
        queue.fail_store_writes(true);
        queue.run(cancel_of("a", "gog", false)).await;
        queue.fail_store_writes(false);
        assert_eq!(queue.queued(), ["a"], "pause: {pause}");
        if pause {
            queue.run(Command::Pause).await;
        }
        queue.settle("a", "abort").await;

        assert!(queue.queued().is_empty(), "pause: {pause}");
        assert!(queue.pending().is_empty(), "pause: {pause}");
        assert_eq!(queue.installs("a"), 1, "pause: {pause}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_entry_a_cancel_could_not_remove_is_kept_when_asked_for_again() {
    let queue = Queue::with(&["a"]).await;
    queue.fail_store_writes(true);
    queue.run(cancel_of("a", "gog", false)).await;
    queue.fail_store_writes(false);
    queue.scenario.enqueue("a", "gog").await;
    queue.run(Command::Pause).await;
    queue.settle("a", "abort").await;

    assert_eq!(queue.queued(), ["a"]);
}

// The redistributables are queued again by a game that needs them, not by name.
#[tokio::test(start_paused = true)]
async fn a_cancelled_redist_run_keeps_the_redist_another_game_queued_again() {
    let queue = redist_queue(false).await;
    queue.run(cancel_of("gog-redist", "gog", false)).await;
    queue.enqueue_value(windows_gog("w2")).await;
    assert_eq!(queue.queued(), ["w", "gog-redist", "w2"]);
    queue.settle("gog-redist", "abort").await;

    assert_eq!(queue.queued(), ["w", "gog-redist", "w2"]);
    queue.settle("w", "done").await;
    assert_eq!(queue.pending(), ["update:gog:gog-redist"]);
}

/// `[c, gog-redist, w]` as a restart finds it: the user paused `c` and the redistributables, and
/// `w` needs them.
fn held_behind_redist() -> Vec<Value> {
    let mut redist = redist_value();
    redist["userPaused"] = json!(true);
    vec![flagged("c"), redist, windows_gog("w")]
}

fn redist_removals() -> [Command; 2] {
    [
        cancel_of("gog-redist", "gog", false),
        remove_of("gog-redist"),
    ]
}

#[tokio::test(start_paused = true)]
async fn removing_a_paused_redist_behind_another_entry_starts_its_game() {
    for command in redist_removals() {
        let queue = restarted(held_behind_redist()).await;
        assert!(queue.pending().is_empty(), "{command:?}");

        queue.run(command.clone()).await;
        assert_eq!(queue.pending(), ["install:gog:w"], "{command:?}");
        assert_eq!(queue.queued(), ["w", "c"], "{command:?}");
        assert_eq!(queue.user_paused("c"), Some(json!(true)), "{command:?}");
        assert_eq!(queue.state(), "running", "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn removing_a_paused_redist_before_the_startup_resume_starts_nothing() {
    for command in redist_removals() {
        let queue = persisted(held_behind_redist());
        queue.run(command.clone()).await;
        assert!(queue.pending().is_empty(), "{command:?}");

        queue.run(Command::Startup).await;
        assert_eq!(queue.pending(), ["install:gog:w"], "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn removing_a_paused_redist_does_not_end_an_offline_hold() {
    for command in redist_removals() {
        let mut elements = held_behind_redist();
        elements.push(element_value("e", "legendary"));
        let queue = Queue::new(json!({
            "online": false,
            "seed": { "queue": elements, "finished": [] },
        }));
        queue.run(Command::Startup).await;

        // Back online for the host, but the queue has not heard so.
        queue.scenario.fakes.host.set_online(true);
        queue.run(command.clone()).await;
        assert!(queue.pending().is_empty(), "{command:?}");
        assert_eq!(queue.state(), "paused", "{command:?}");

        queue.online(true).await;
        assert_eq!(queue.pending().len(), 1, "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn removing_a_paused_redist_does_not_start_a_deferred_steam_download() {
    for command in redist_removals() {
        let mut elements = held_behind_redist();
        elements[2] = element_value("570", "steam");
        let queue = restarted(elements).await;
        queue.run(command.clone()).await;

        assert!(queue.pending().is_empty(), "{command:?}");
        assert_eq!(queue.queued(), ["570", "c"], "{command:?}");
        assert_eq!(queue.state(), "idle", "{command:?}");
    }
}

// A cancel takes the DLC entries of its game with it, so the game's place in the queue moves up.
#[tokio::test(start_paused = true)]
async fn a_cancel_behind_its_own_dlc_entry_leaves_an_empty_queue_idle() {
    let mut base = flagged("base");
    base["params"]["installDlcs"] = json!(["dlc"]);
    let queue = restarted(vec![flagged("dlc"), base]).await;
    assert_eq!(queue.state(), "paused");

    queue.run(cancel_of("base", "gog", false)).await;

    assert!(queue.queued().is_empty());
    assert_eq!(queue.state(), "idle");
}

#[tokio::test(start_paused = true)]
async fn a_second_cancel_that_cannot_be_saved_still_takes_the_request_back() {
    let mut queue = Queue::with(&["a"]).await;
    queue.run(cancel_of("a", "gog", false)).await;
    queue.scenario.enqueue("a", "gog").await;
    queue.fail_store_writes(true);
    queue.run(cancel_of("a", "gog", false)).await;
    queue.fail_store_writes(false);
    queue.settle("a", "abort").await;

    assert!(queue.queued().is_empty());
    assert!(queue.pending().is_empty());
    assert_eq!(queue.installs("a"), 1);
}

// Queued again, then found installed by Steam, all before the cancelled run has ended.
#[tokio::test(start_paused = true)]
async fn a_cancelled_run_puts_up_no_tile_for_a_request_that_has_left_the_queue() {
    let mut queue = Queue::new(json!({
        "rust": { "steaminstall_queue_head_installed": [
            { "resolve": false }, { "resolve": true },
        ] },
    }));
    queue.scenario.enqueue("570", "steam").await;
    queue.run(cancel_of("570", "steam", false)).await;
    queue.scenario.enqueue("b", "gog").await;
    queue.scenario.enqueue("570", "steam").await;
    queue.settle("b", "done").await;
    assert!(queue.queued().is_empty());

    queue.settle("570", "abort").await;

    assert_eq!(queue.last_status("570"), "done");
}

// Something else moving the queue on must not pick up the entry while the cancelled run unwinds.
#[tokio::test(start_paused = true)]
async fn an_entry_a_cancel_could_not_remove_is_passed_over_until_it_can_be() {
    let mut queue = Queue::with(&["a"]).await;
    queue.fail_store_writes(true);
    queue.run(cancel_of("a", "gog", false)).await;
    queue.fail_store_writes(false);

    queue.scenario.enqueue("c", "gog").await;
    assert_eq!(queue.pending(), ["install:gog:a", "install:gog:c"]);
    queue.settle("a", "abort").await;

    assert_eq!(queue.queued(), ["c"]);
    assert_eq!(queue.pending(), ["install:gog:c"]);
    assert_eq!(queue.installs("a"), 1);
}

// Pressing Resume on the row the cancel left behind is asking for it.
#[tokio::test(start_paused = true)]
async fn an_entry_a_cancel_could_not_remove_runs_when_resumed() {
    let mut queue = Queue::with(&["a"]).await;
    queue.fail_store_writes(true);
    queue.run(cancel_of("a", "gog", false)).await;
    queue.fail_store_writes(false);
    queue.run(Command::Resume).await;
    queue.settle("a", "abort").await;

    assert_eq!(queue.queued(), ["a"]);
    assert_eq!(queue.installs("a"), 2);
}

/// Settles a run of one `kind` of `a` with the store answer `reply`, and answers the queue for its effects.
async fn settled_with(kind: &str, reply: Value) -> Queue {
    let queue = Queue::new(json!({}));
    let mut element = element_value("a", "gog");
    element["type"] = json!(kind);
    queue
        .run(Command::Enqueue {
            element: element.into(),
        })
        .await;
    queue
        .scenario
        .fakes
        .runner
        .settle("a", &json!({ "resolve": reply }));
    park().await;
    queue
}

// A failure whose cause is known says it; one without says what it said before.
#[tokio::test(start_paused = true)]
async fn a_failed_run_names_the_cause_it_knows() {
    for (kind, cause, body) in [
        (
            "install",
            Some("diskFull"),
            "Installation failed: the disk is full. Free some space, then try again.",
        ),
        (
            "update",
            Some("diskFull"),
            "Update failed: the disk is full. Free some space, then try again.",
        ),
        (
            "install",
            Some("incomplete"),
            "Installation failed: some files are missing or incomplete. Try again.",
        ),
        (
            "update",
            Some("incomplete"),
            "Update failed: some files are missing or incomplete. Try again.",
        ),
        ("install", None, "Installation Failed"),
        ("update", None, "Update Failed"),
        (
            "install",
            Some("a word nobody knows"),
            "Installation Failed",
        ),
    ] {
        let mut reply = json!({ "status": "error" });
        if let Some(cause) = cause {
            reply["cause"] = json!(cause);
        }
        let mut queue = settled_with(kind, reply).await;
        assert_eq!(
            queue.notifications().last(),
            Some(&format!("Title of a: {body}")),
            "{kind} {cause:?}"
        );
    }
}

/// Every log line so far, as `LEVEL text`.
fn log_lines(queue: &mut Queue) -> Vec<String> {
    let effects = queue.effects().iter();
    effects
        .filter(|e| e["kind"] == "log")
        .map(|e| {
            let text = |key: &str| e[key].as_str().unwrap().to_owned();
            format!("{} {}", text("level"), text("text"))
        })
        .collect()
}

// A done run the store could not confirm is kept as done, said so, and marked in the history.
#[tokio::test(start_paused = true)]
async fn an_unconfirmed_run_is_done_and_says_it_could_not_be_confirmed() {
    for (kind, body, line) in [
        (
            "install",
            "Installed, but GameLib couldn't confirm that every file arrived. Use Verify on the game's page to check.",
            "WARNING Installation of a ended, but the store did not confirm it",
        ),
        (
            "update",
            "Updated, but GameLib couldn't confirm that every file arrived. Use Verify on the game's page to check.",
            "WARNING Update of a ended, but the store did not confirm it",
        ),
    ] {
        let mut queue = settled_with(kind, json!({ "status": "done", "unconfirmed": true })).await;

        assert_eq!(
            queue.notifications().last(),
            Some(&format!("Title of a: {body}"))
        );
        let lines = log_lines(&mut queue);
        assert!(lines.iter().any(|l| l == line), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("Finished ")), "{lines:?}");
        let entry = queue.scenario.file()["finished"][0].clone();
        assert_eq!(entry["status"], "done");
        assert_eq!(entry["unconfirmed"], true);
    }
}

// The mark is the history's: an entry that comes back (Retry, or a new run of the game) starts without it.
#[tokio::test(start_paused = true)]
async fn the_unconfirmed_mark_never_travels_back_into_the_queue() {
    let mut queue = settled_with("install", json!({ "status": "done", "unconfirmed": true })).await;
    let entry = queue.scenario.file()["finished"][0].clone();
    assert_eq!(entry["unconfirmed"], true);

    queue
        .run(Command::Enqueue {
            element: entry.into(),
        })
        .await;
    assert_eq!(queue.scenario.file()["queue"][0]["params"]["appName"], "a");
    assert_eq!(queue.scenario.file()["queue"][0].get("unconfirmed"), None);

    queue.settle("a", "done").await;
    let finished = queue.scenario.file()["finished"].clone();
    assert_eq!(finished.as_array().unwrap().len(), 1);
    assert_eq!(finished[0]["status"], "done");
    assert_eq!(finished[0].get("unconfirmed"), None);
    assert_eq!(
        queue.notifications().last().map(String::as_str),
        Some("Title of a: Installation Finished")
    );
}

// The end of a run writes the history. A download that is cancelled with no run left to do that is
// recorded by the cancel itself (todo 2026-12-22).

/// The cancel and the remove command for one download, which come to the same end.
fn removals(app: &str, runner: &str) -> [Command; 2] {
    [cancel_of(app, runner, false), remove_of(app)]
}

/// A persisted element of `app` that a run has stamped.
fn started_value(app: &str, runner: &str) -> Value {
    let mut element = element_value(app, runner);
    element["startTime"] = json!(500);
    element
}

#[tokio::test(start_paused = true)]
async fn a_cancel_of_a_paused_download_records_it_as_cancelled() {
    for command in removals("a", "gog") {
        let mut element = element_value("a", "gog");
        element["needsNoRedist"] = json!(true);
        let mut queue = restarted(vec![element]).await;
        queue.run(Command::Pause).await;
        queue.settle("a", "abort").await;
        assert_eq!(queue.user_paused("a"), Some(json!(true)));
        assert!(queue.history_writes().is_empty(), "{command:?}");
        queue.advance(60_000).await;
        let cancelled_at = queue.scenario.fakes.ctx.clock.now_ms();

        queue.run(command.clone()).await;

        assert_eq!(queue.history_writes(), [["a:abort"]], "{command:?}");
        assert_eq!(queue.finished(), ["a:abort"], "{command:?}");
        assert!(queue.queued().is_empty(), "{command:?}");
        let entry = queue.scenario.info()["finished"][0].clone();
        assert_eq!(entry["endTime"], json!(cancelled_at), "{command:?}");
        assert_eq!(entry.get("userPaused"), None, "{command:?}");
        assert_eq!(entry.get("needsNoRedist"), None, "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_records_a_download_an_earlier_session_had_started() {
    for (app, runner) in [
        ("570", "steam"),
        ("a", "gog"),
        ("a", "legendary"),
        ("a", "nile"),
    ] {
        for resumed in [false, true] {
            for command in removals(app, runner) {
                let case = format!("{runner}, startup resume: {resumed}, {command:?}");
                let mut element = started_value(app, runner);
                // A Steam download waits without a pause; the others wait for the user's.
                if runner != "steam" {
                    element["userPaused"] = json!(true);
                }
                let mut queue = persisted(vec![element]);
                park().await;
                if resumed {
                    queue.run(Command::Startup).await;
                }

                queue.run(command).await;

                assert_eq!(queue.history_writes(), [[format!("{app}:abort")]], "{case}");
                assert!(queue.queued().is_empty(), "{case}");
                assert!(queue.pending().is_empty(), "{case}");
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_of_a_download_that_never_started_leaves_no_history() {
    for command in removals("b", "gog") {
        // Waiting its turn behind the running one.
        let mut queue = Queue::with(&["a", "b"]).await;
        queue.run(command.clone()).await;
        assert_eq!(queue.queued(), ["a"], "{command:?}");
        assert!(queue.history_writes().is_empty(), "{command:?}");

        // Paused before its first start.
        let mut queue = persisted(vec![element_value("b", "gog")]);
        park().await;
        queue.run(Command::Pause).await;
        queue.run(command.clone()).await;
        assert!(queue.queued().is_empty(), "{command:?}");
        assert!(queue.history_writes().is_empty(), "{command:?}");

        // At the head of a queue that is held offline.
        let mut queue = Queue::new(json!({
            "online": false,
            "seed": { "queue": [element_value("b", "gog")], "finished": [] },
        }));
        queue.run(Command::Startup).await;
        assert_eq!(queue.state(), "paused", "{command:?}");
        queue.run(command.clone()).await;
        assert!(queue.queued().is_empty(), "{command:?}");
        assert!(queue.history_writes().is_empty(), "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_records_a_download_that_went_offline_after_it_had_started() {
    for command in removals("a", "gog") {
        let mut queue = Queue::with(&["a"]).await;
        queue.online(false).await;
        queue.settle("a", "abort").await;
        assert!(queue.history_writes().is_empty(), "{command:?}");

        queue.run(command.clone()).await;

        assert_eq!(queue.history_writes(), [["a:abort"]], "{command:?}");
        assert!(queue.queued().is_empty(), "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_of_a_paused_download_behind_the_running_one_records_that_one_only() {
    for command in removals("b", "gog") {
        let mut queue = Queue::with(&["b", "a"]).await;
        queue.run(Command::Pause).await;
        queue.settle("b", "abort").await;
        let token = queue.scenario.fakes.runner.cancel_token("a");

        queue.run(command.clone()).await;

        assert_eq!(queue.history_writes(), [["b:abort"]], "{command:?}");
        assert!(!token.is_cancelled(), "{command:?}");
        assert_eq!(queue.pending(), ["install:gog:a"], "{command:?}");
        assert_eq!(queue.queued(), ["a"], "{command:?}");
        assert_eq!(queue.state(), "running", "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_of_the_paused_redist_leaves_no_history() {
    for command in removals("gog-redist", "gog") {
        let mut queue = redist_queue(false).await;
        pause_the_redist(&queue).await;

        queue.run(command.clone()).await;

        assert!(queue.history_writes().is_empty(), "{command:?}");
        assert_eq!(queue.pending(), ["install:gog:w"], "{command:?}");
        assert_eq!(queue.queued(), ["w"], "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_that_could_not_be_saved_records_nothing() {
    for command in removals("a", "gog") {
        let mut queue = Queue::with(&["a"]).await;
        queue.run(Command::Pause).await;
        queue.settle("a", "abort").await;

        queue.fail_store_writes(true);
        queue.run(command.clone()).await;
        queue.fail_store_writes(false);

        assert_eq!(queue.queued(), ["a"], "{command:?}");
        assert!(queue.history_writes().is_empty(), "{command:?}");
        assert!(queue.finished().is_empty(), "{command:?}");
        // Not even tried.
        let lines = log_lines(&mut queue);
        let tried = "Could not save the finished downloads";
        assert!(!lines.iter().any(|l| l.contains(tried)), "{lines:?}");
    }
}

/// `base` with the DLC entries `dlc1`, which had started, and `dlc2`, which had not. Both are
/// paused ahead of it.
fn base_behind_its_dlcs() -> Vec<Value> {
    let mut started = flagged("dlc1");
    started["startTime"] = json!(500);
    let mut base = element_value("base", "gog");
    base["params"]["installDlcs"] = json!(["dlc1", "dlc2"]);
    vec![started, flagged("dlc2"), base]
}

#[tokio::test(start_paused = true)]
async fn a_cancel_records_each_dlc_entry_it_takes_along_that_had_started() {
    // With the base game running, the remove command is a cancel too.
    for command in removals("base", "gog") {
        let mut queue = restarted(base_behind_its_dlcs()).await;
        assert_eq!(queue.pending(), ["install:gog:base"], "{command:?}");

        queue.run(command.clone()).await;
        assert_eq!(queue.history_writes(), [["dlc1:abort"]], "{command:?}");
        queue.settle("base", "abort").await;

        assert_eq!(
            queue.finished(),
            ["dlc1:abort", "base:abort"],
            "{command:?}"
        );
        assert!(queue.queued().is_empty(), "{command:?}");
    }

    // With the base game paused.
    let mut queue = restarted(base_behind_its_dlcs()).await;
    queue.run(Command::Pause).await;
    queue.settle("base", "abort").await;
    queue.run(cancel_of("base", "gog", false)).await;
    assert_eq!(queue.finished(), ["dlc1:abort", "base:abort"]);
    assert_eq!(queue.history_writes().len(), 2);
    assert!(queue.queued().is_empty());
}

// The run of the first store's `1` records nothing: the second store's start has superseded it. Only
// the cancel command can name the first one here.
#[tokio::test(start_paused = true)]
async fn a_cancel_records_a_download_whose_unwinding_run_has_been_superseded() {
    let mut queue = Queue::new(json!({}));
    queue.scenario.enqueue("1", "gog").await;
    queue.run(Command::Pause).await;
    queue.scenario.enqueue("1", "nile").await;
    assert_eq!(queue.queued_entries(), ["nile:1", "gog:1"]);
    assert_eq!(queue.pending(), ["install:gog:1"]);

    queue.run(cancel_of("1", "gog", false)).await;
    assert_eq!(queue.history_writes(), [["1:abort"]]);
    queue.settle("1", "abort").await;

    assert_eq!(queue.history_writes(), [["1:abort"]]);
    assert_eq!(
        queue.scenario.info()["finished"][0]["params"]["runner"],
        "gog"
    );
    assert_eq!(queue.pending(), ["install:nile:1"]);
}

/// The finished history of every queue change the renderer was told of.
#[derive(Default)]
struct HistorySeen(Mutex<Vec<Vec<String>>>);

impl Emitter for HistorySeen {
    fn queue_changed(&self, _elements: &[Json], finished: &[Json], _state: QueueState) {
        let finished: Vec<Value> = finished.iter().map(Json::to_value).collect();
        self.0.lock().unwrap().push(entries(&json!(finished)));
    }

    fn game_status(&self, _payload: Json) {}
}

#[tokio::test(start_paused = true)]
async fn the_renderer_is_sent_the_history_the_cancel_wrote() {
    for command in removals("a", "gog") {
        let mut queue = Queue::new(json!({}));
        let seen = Arc::new(HistorySeen::default());
        queue.scenario.fakes.ctx.emitter = seen.clone();
        queue.scenario.restart();
        queue.scenario.enqueue("a", "gog").await;
        queue.run(Command::Pause).await;
        queue.settle("a", "abort").await;

        queue.run(command.clone()).await;

        let last = seen.0.lock().unwrap().last().cloned();
        assert_eq!(last, Some(vec!["a:abort".to_owned()]), "{command:?}");
    }
}

/// The queue's two ways of hearing that the app is closing.
#[derive(Debug, Clone, Copy)]
enum Closing {
    Quit,
    Exit,
}

const CLOSINGS: [Closing; 2] = [Closing::Quit, Closing::Exit];

async fn close(queue: &Queue, how: Closing) {
    match how {
        Closing::Quit => queue.scenario.handle.mark_quitting(),
        Closing::Exit => queue.scenario.fakes.ctx.shutdown.token().cancel(),
    }
    park().await;
}

/// What a run can answer after its cancel, and what is then recorded.
const ANSWERS: [(&str, &str); 3] = [("abort", "abort"), ("error", "abort"), ("done", "done")];

#[test]
fn the_end_of_a_cancelled_run_records_cancelled_or_finished() {
    for (answer, recorded) in ANSWERS {
        common::fakes::on_paused_runtime(move || async move {
            for command in removals("a", "gog") {
                let case = format!("{answer}, {command:?}");
                let mut queue = Queue::with(&["a"]).await;
                queue.run(command).await;
                assert!(queue.history_writes().is_empty(), "{case}");

                queue.settle("a", answer).await;

                assert_eq!(
                    queue.history_writes(),
                    [[format!("a:{recorded}")]],
                    "{case}"
                );
                assert!(queue.queued().is_empty(), "{case}");
            }
        });
    }
}

// The watchdog gives up on a run that answers nothing, cancelled or not.
#[tokio::test(start_paused = true)]
async fn a_cancelled_run_the_watchdog_ends_is_recorded_as_cancelled() {
    for command in removals("a", "gog") {
        let mut queue = Queue::with(&["a"]).await;
        queue.run(command.clone()).await;

        queue.advance(8 * 60 * 1000 + 1000).await;

        assert_eq!(queue.history_writes(), [["a:abort"]], "{command:?}");
    }
}

/// A runner whose run task fails once it is cancelled.
struct FailingTask;

impl Runner for FailingTask {
    fn install(&self, _element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        Box::pin(async move {
            cancel.cancelled().await;
            // Unwinds without the panic hook, so the test's output stays quiet.
            std::panic::resume_unwind(Box::new("scripted"))
        })
    }

    fn update(&self, element: Json, cancel: CancellationToken) -> BoxFuture<RunOutcome> {
        self.install(element, cancel)
    }

    fn busy(&self, _element: &Json) -> bool {
        false
    }

    fn abortable(&self, _element: &Json) -> bool {
        false
    }

    fn abort(&self, _element: &Json) -> bool {
        false
    }

    fn stop(&self, _element: &Json) {}
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_run_whose_task_fails_is_recorded_as_cancelled() {
    for command in removals("a", "gog") {
        let mut queue = Queue::new(json!({}));
        queue.scenario.fakes.ctx.runner = Arc::new(FailingTask);
        queue.scenario.restart();
        queue.scenario.enqueue("a", "gog").await;
        assert_eq!(queue.state(), "running");

        queue.run(command.clone()).await;

        assert_eq!(queue.history_writes(), [["a:abort"]], "{command:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_redist_leaves_no_history_however_its_run_ends() {
    for command in removals("gog-redist", "gog") {
        for answer in ["abort", "error"] {
            for paused in [false, true] {
                let case = format!("{answer}, paused: {paused}, {command:?}");
                let mut queue = redist_queue(false).await;
                if paused {
                    queue.run(Command::Pause).await;
                }
                queue.run(command.clone()).await;

                queue.settle("gog-redist", answer).await;

                assert!(queue.history_writes().is_empty(), "{case}");
                assert_eq!(queue.queued(), ["w"], "{case}");
                assert_eq!(queue.pending(), ["install:gog:w"], "{case}");
            }
        }

        // One that finished all the same is listed, as any run that finished.
        let queue = redist_queue(false).await;
        queue.run(command.clone()).await;
        queue.settle("gog-redist", "done").await;
        assert_eq!(queue.finished(), ["gog-redist:done"], "{command:?}");
    }

    // Nobody cancelled this one.
    let queue = redist_queue(false).await;
    queue.settle("gog-redist", "error").await;
    assert_eq!(queue.finished(), ["gog-redist:error"]);
}

#[test]
fn a_cancel_is_recorded_when_the_app_closes_before_the_run_has_ended() {
    for how in CLOSINGS {
        for (answer, recorded) in ANSWERS {
            common::fakes::on_paused_runtime(move || async move {
                for command in removals("a", "gog") {
                    let case = format!("{how:?}, {answer}, {command:?}");
                    let mut queue = Queue::with(&["a", "b"]).await;
                    queue.run(command).await;
                    close(&queue, how).await;
                    queue.advance(1000).await;
                    let ended_at = queue.scenario.fakes.ctx.clock.now_ms();

                    queue.settle("a", answer).await;

                    assert_eq!(
                        queue.history_writes(),
                        [[format!("a:{recorded}")]],
                        "{case}"
                    );
                    let entry = queue.scenario.info()["finished"][0].clone();
                    assert_eq!(entry["endTime"], json!(ended_at), "{case}");
                    assert_eq!(queue.queued(), ["b"], "{case}");
                    // A run the exit cut short moves nothing on; one that finished first may.
                    if answer != "done" {
                        assert_eq!(queue.installs("b"), 0, "{case}");
                        let lines = log_lines(&mut queue);
                        let stays = "stays in the download queue";
                        assert!(
                            !lines.iter().any(|l| l.contains(stays)),
                            "{case}: {lines:?}"
                        );
                    }
                }
            });
        }
    }
}

#[test]
fn a_cancel_of_a_superseded_run_is_recorded_once_when_the_app_closes() {
    for how in CLOSINGS {
        for answer in ["abort", "done"] {
            common::fakes::on_paused_runtime(move || async move {
                let case = format!("{how:?}, {answer}");
                let mut queue = Queue::new(json!({}));
                queue.scenario.enqueue("1", "gog").await;
                queue.run(Command::Pause).await;
                queue.scenario.enqueue("1", "nile").await;
                queue.run(cancel_of("1", "gog", false)).await;
                close(&queue, how).await;

                queue.settle("1", answer).await;

                assert_eq!(queue.history_writes(), [["1:abort"]], "{case}");
                assert_eq!(queue.queued_entries(), ["nile:1"], "{case}");
            });
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_run_deferred_to_a_guided_setup_leaves_no_history() {
    for how in [None, Some(Closing::Quit)] {
        let mut queue = Queue::with(&["a"]).await;
        queue.run(cancel_of("a", "gog", false)).await;
        if let Some(how) = how {
            close(&queue, how).await;
        }

        queue.scenario.fakes.runner.settle(
            "a",
            &json!({ "resolve": { "status": "abort", "deferredToSetup": true } }),
        );
        park().await;

        assert!(queue.history_writes().is_empty(), "{how:?}");
        assert!(queue.queued().is_empty(), "{how:?}");
    }
}
