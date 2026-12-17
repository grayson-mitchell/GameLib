//! What the download queue does when commands and run results interleave: a resume before an abort
//! has settled, a stall, a cancel of the running head, and the ways the TS queue used to wedge
//! (`.planning/debug/steam-dm-queue-wedge.md`).
//!
//! Each test drives the assembled actor over the scripted ports and tokio's paused clock. A runner
//! call ends only when the test settles it, so "the abort settles 200 ms later" is an advance of the
//! clock followed by a settle.

mod common;

use std::time::Duration;

use common::fakes::{element_value, park, Scenario};
use gamelib_downloads::handle::Command;
use serde_json::{json, Value};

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
    queue
        .run(Command::Cancel {
            remove_downloaded: false,
        })
        .await;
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
    queue
        .run(Command::Cancel {
            remove_downloaded: false,
        })
        .await;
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
    queue
        .run(Command::Cancel {
            remove_downloaded: false,
        })
        .await;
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
async fn pause_settle_keeps_head() {
    let mut queue = Queue::with(&["a", "b"]).await;
    queue.run(Command::Pause).await;
    queue.advance(200).await;
    queue.settle("a", "abort").await;

    assert_eq!(
        queue.notifications(),
        [
            "Title of a: Installation Started",
            "Title of a: Installation Paused",
        ]
    );
    assert!(queue.history_writes().is_empty());
    assert_eq!(queue.queued(), ["a", "b"]);
    assert_eq!(queue.state(), "paused");
    assert!(queue.pending().is_empty());
    assert_eq!(queue.installs("b"), 0);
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
    queue
        .run(Command::Cancel {
            remove_downloaded: false,
        })
        .await;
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
    queue.scenario.enqueue("b", "gog").await;
    assert_eq!(queue.installs("a"), 1);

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

async fn cancel(queue: &Queue) {
    queue
        .run(Command::Cancel {
            remove_downloaded: false,
        })
        .await;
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

    cancel(&queue).await;
    cancel(&queue).await;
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
    queue.scenario.enqueue("b", "gog").await;
    queue.online(false).await;
    queue.online(true).await;
    assert_eq!(queue.installs("a"), 1);
    assert_eq!(queue.installs("b"), 0);
    assert!(queue.pending().is_empty());
    assert_eq!(queue.state(), "paused");
    assert_eq!(queue.queued(), ["a", "b"]);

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
    assert_eq!(head_user_paused(&queue), Some(json!(true)));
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
