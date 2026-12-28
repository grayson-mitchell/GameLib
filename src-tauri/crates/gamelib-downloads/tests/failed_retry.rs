//! What the finished history holds after a download did not succeed, and that its entry is enough to
//! ask for the download again (quick 261229-c3k). The Downloads list reads `error` as "Failed" and
//! offers Retry, so a download that was cancelled, paused, or cut short by a quit or an exit must
//! not be recorded as one.

mod common;

use common::fakes::{element_value, park, Scenario};
use gamelib_downloads::handle::Command;
use gamelib_store::json::Json;
use serde_json::{json, Value};

/// The stores whose downloads GameLib runs itself.
const STORES: [&str; 3] = ["gog", "legendary", "nile"];

async fn enqueue(scenario: &Scenario, element: &Value) {
    scenario
        .run(Command::Enqueue {
            element: Json::from(element.clone()),
        })
        .await;
}

/// The arguments of each runner call since the last look.
fn runner_calls(scenario: &Scenario) -> Vec<(String, Value)> {
    let effects = scenario.fakes.recorder.take().into_iter();
    effects
        .filter(|e| e["kind"] == "runner" && (e["op"] == "install" || e["op"] == "update"))
        .map(|e| (e["op"].as_str().unwrap().to_owned(), e["args"][0].clone()))
        .collect()
}

fn history(scenario: &Scenario) -> Vec<Value> {
    scenario.info()["finished"].as_array().unwrap().clone()
}

fn statuses(scenario: &Scenario) -> Vec<String> {
    let entries = history(scenario).into_iter();
    entries
        .map(|e| e["status"].as_str().unwrap_or("none").to_owned())
        .collect()
}

fn queued(scenario: &Scenario) -> Vec<String> {
    let file = scenario.file();
    let elements = file["queue"].as_array().into_iter().flatten();
    elements
        .map(|e| e["params"]["appName"].as_str().unwrap().to_owned())
        .collect()
}

/// The element a Retry of `entry` becomes: what the shell's `queued_element` builds from the entry's
/// params. It is not started, has no status, and an update's folder and platform are the installed
/// game's, absent when the game info records none.
fn retried(entry: &Value) -> Value {
    let kind = entry["type"].clone();
    let mut params = entry["params"].clone();
    if kind == "update" {
        for (key, from) in [
            ("path", "/gameInfo/install/install_path"),
            ("platformToInstall", "/gameInfo/install/platform"),
        ] {
            let installed = params.pointer(from).cloned();
            let object = params.as_object_mut().unwrap();
            match installed {
                Some(value) => object.insert(key.to_owned(), value),
                None => object.remove(key),
            };
        }
    }
    json!({
        "type": kind,
        "params": params,
        "addToQueueTime": 2000,
        "startTime": 0,
        "endTime": 0,
    })
}

/// An install with every choice a store takes.
fn install_of(runner: &str) -> Value {
    let mut element = element_value("a", runner);
    let params = &mut element["params"];
    params["path"] = json!("{home}/games/Bob's");
    params["platformToInstall"] = json!("windows");
    params["installLanguage"] = json!("de-DE");
    params["installDlcs"] = json!(["dlc1", "dlc2"]);
    params["build"] = json!("12345");
    params["branch"] = json!("beta");
    params["sdlList"] = json!(["", "hd"]);
    element
}

fn gog_update() -> Value {
    let mut element = install_of("gog");
    element["type"] = json!("update");
    element["params"].as_object_mut().unwrap().remove("sdlList");
    element["params"]["gameInfo"]["install"] = json!({
        "install_path": "{home}/games/Bob's",
        "platform": "windows",
    });
    element
}

fn redist_update() -> Value {
    let mut element = element_value("gog-redist", "gog");
    element["type"] = json!("update");
    element["params"]["platformToInstall"] = json!("windows");
    element["params"]["gameInfo"]["install"] = json!({});
    element["params"]["dependencies"] = json!(["MSVC2019", "DirectX"]);
    element
}

#[tokio::test(start_paused = true)]
async fn the_entry_of_a_failed_download_is_enough_to_ask_for_it_again() {
    for element in [
        install_of("gog"),
        install_of("legendary"),
        install_of("nile"),
        gog_update(),
        redist_update(),
    ] {
        let kind = element["type"].as_str().unwrap().to_owned();
        let app = element["params"]["appName"].as_str().unwrap().to_owned();
        let case = format!("{} {kind} of {app}", element["params"]["runner"]);
        let scenario = Scenario::new(&json!({}));

        enqueue(&scenario, &element).await;
        let first = runner_calls(&scenario);
        assert_eq!(first.len(), 1, "{case}");
        assert_eq!(first[0].0, kind, "{case}");
        scenario.settle(&app, "error").await;

        let entries = history(&scenario);
        assert_eq!(statuses(&scenario), ["error"], "{case}");
        assert_eq!(entries[0]["type"], element["type"], "{case}");
        // The queue adds the size, and nothing else.
        let mut params = entries[0]["params"].clone();
        params.as_object_mut().unwrap().remove("size");
        assert_eq!(params, element["params"], "{case}");
        assert!(queued(&scenario).is_empty(), "{case}");

        enqueue(&scenario, &retried(&entries[0])).await;
        assert_eq!(runner_calls(&scenario), first, "{case}");
        scenario.settle(&app, "done").await;

        assert_eq!(statuses(&scenario), ["done"], "{case}");
    }
}

/// What stops a running download before its run answers.
#[derive(Debug, Clone, Copy)]
enum Stopped {
    Cancel,
    Pause,
    Quit,
    /// The quit's wake-up to the queue was dropped, so the run was never stopped: what is left is
    /// the quit flag.
    QuitUnheard,
    Exit,
}

/// Stops a running download of each store, lets its run answer `error`, and holds the history and
/// the queue to what is expected.
async fn a_stopped_run_that_answers_error(how: Stopped, recorded: &[&str], left: &[&str]) {
    for runner in STORES {
        let case = format!("{runner}, {how:?}");
        let scenario = Scenario::new(&json!({}));
        scenario.enqueue("a", runner).await;

        match how {
            Stopped::Cancel => {
                scenario
                    .run(Command::Cancel {
                        app_name: "a".to_owned(),
                        runner: runner.to_owned(),
                        remove_downloaded: false,
                    })
                    .await;
            }
            Stopped::Pause => scenario.run(Command::Pause).await,
            Stopped::Quit => {
                scenario.handle.mark_quitting();
                park().await;
            }
            Stopped::QuitUnheard => {
                let filler = || Command::AwaitingUser {
                    app: "nobody".to_owned(),
                    value: false,
                };
                while scenario.handle.try_send(filler()).is_ok() {}
                scenario.handle.mark_quitting();
            }
            Stopped::Exit => scenario.fakes.ctx.shutdown.token().cancel(),
        }
        scenario.settle("a", "error").await;

        assert_eq!(statuses(&scenario), recorded, "{case}");
        assert_eq!(queued(&scenario), left, "{case}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancel_is_recorded_as_abort() {
    a_stopped_run_that_answers_error(Stopped::Cancel, &["abort"], &[]).await;
}

#[tokio::test(start_paused = true)]
async fn a_pause_records_nothing() {
    a_stopped_run_that_answers_error(Stopped::Pause, &[], &["a"]).await;
}

#[tokio::test(start_paused = true)]
async fn a_quit_records_nothing() {
    a_stopped_run_that_answers_error(Stopped::Quit, &[], &["a"]).await;
    a_stopped_run_that_answers_error(Stopped::QuitUnheard, &[], &["a"]).await;
}

#[tokio::test(start_paused = true)]
async fn an_exit_records_nothing() {
    a_stopped_run_that_answers_error(Stopped::Exit, &[], &["a"]).await;
}

// The Retry button has no lock of its own against a second press.
#[tokio::test(start_paused = true)]
async fn the_same_download_asked_for_again_runs_once() {
    for runner in STORES {
        let scenario = Scenario::new(&json!({}));

        scenario.enqueue("a", runner).await;
        scenario.enqueue("a", runner).await;
        scenario.enqueue("a", runner).await;
        assert_eq!(runner_calls(&scenario).len(), 1, "{runner}");
        scenario.settle("a", "error").await;

        assert!(runner_calls(&scenario).is_empty(), "{runner}");
        assert!(scenario.fakes.runner.pending().is_empty(), "{runner}");
        assert!(queued(&scenario).is_empty(), "{runner}");
        assert_eq!(statuses(&scenario), ["error"], "{runner}");
    }
}
