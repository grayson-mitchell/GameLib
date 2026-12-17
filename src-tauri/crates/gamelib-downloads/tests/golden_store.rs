//! The Rust replay of `golden/store` (93-01 recorded it from the real TypeScript download queue over
//! the real store), through the assembled actor over a real `StoreHost` row in a tempdir.
//!
//! After every input the replay compares the row's writes in order, the renderer sends and log lines
//! among them, and the whole document on disk, keys no build here knows included (D-13). That
//! oracle's harness recorded store writes, renderer sends and log lines and nothing else, so the
//! effects of the other ports are left out.

mod common;

use common::fakes::{on_paused_runtime, park, Scenario};
use common::{assert_json_eq, read_json};
use gamelib_downloads::handle::Command;
use serde_json::{json, Value};

const FAMILY: &str = "store";

/// The cases of `golden/store`, equal to the MANIFEST's floor. A later edit may raise this, never
/// lower it.
const STORE_FLOOR: usize = 15;

/// Does one input of a case and runs the queue on until it is at rest.
async fn apply(scenario: &mut Scenario, input: &Value) {
    let text = |key: &str| input[key].as_str().unwrap().to_owned();
    match input["do"].as_str().unwrap() {
        "initStartup" => scenario.run(Command::Startup).await,
        // The TS `initQueue()`, with every update answering the case's outcome for its app.
        "runQueue" => {
            scenario.run(Command::Resume).await;
            while let Some(call) = scenario.fakes.runner.pending().first() {
                let app = call.rsplit(':').next().unwrap().to_owned();
                let outcome = &input["outcomes"][&app];
                assert!(outcome.is_object(), "unscripted update: {app}");
                scenario
                    .fakes
                    .runner
                    .settle(&app, &json!({ "resolve": outcome }));
                park().await;
            }
        }
        "removeFromQueue" if input["forceStatusUpdate"] == json!(true) => {
            // A forced removal is what a cancel does, to the current element. A new process has the
            // persisted head as its current element.
            let app = text("appName");
            scenario.restart();
            park().await;
            assert_eq!(
                scenario.info()["elements"][0]["params"]["appName"],
                json!(app),
                "a forced removal can only be replayed for the persisted head"
            );
            scenario
                .run(Command::Cancel {
                    remove_downloaded: false,
                })
                .await;
        }
        "removeFromQueue" => {
            scenario
                .run(Command::Remove {
                    app_name: text("appName"),
                })
                .await
        }
        "read" => {}
        other => panic!("unknown input {other}"),
    }
}

/// The document without the store owner's `__internal__` envelope, which a seeded file has from
/// the start here and got from the TS store on its first write.
fn document(mut file: Value) -> Value {
    if let Some(keys) = file.as_object_mut() {
        keys.remove("__internal__");
    }
    file
}

/// The cases whose finished history differs from the TS recording, each with its reason and that
/// history in `deltas.json`.
const DELTA_CASES: &[&str] = &["upsert_finished_replace_other_runner"];

/// Puts `history` where `recorded` holds a finished history. Answers whether that changed it.
fn put_history(recorded: Option<&mut Value>, history: Option<&Value>) -> bool {
    match (recorded, history) {
        (Some(recorded), Some(history)) if recorded != history => {
            *recorded = history.clone();
            true
        }
        _ => false,
    }
}

fn recorded_here(effect: &Value) -> bool {
    matches!(effect["kind"].as_str(), Some("store" | "emit" | "log"))
}

async fn replay(name: &str, golden: &Value) {
    let mut scenario = Scenario::new(&golden["input"]);
    park().await;
    scenario.fakes.recorder.take();
    let deltas = common::deltas(FAMILY);
    let history = deltas.get(name).map(|delta| &delta["finished"]);
    let mut deltas_applied = 0;
    let inputs = golden["input"]["inputs"].as_array().unwrap();
    let recorded = golden["steps"].as_array().unwrap();
    assert_eq!(inputs.len(), recorded.len());
    for (index, (input, want)) in inputs.iter().zip(recorded).enumerate() {
        apply(&mut scenario, input).await;
        let kind = input["do"].as_str().unwrap();
        let what = format!("{FAMILY}/{name}, input {index} ({kind})");
        let mut got = scenario.fakes.recorder.take();
        got.retain(recorded_here);
        let mut effects = want["effects"].clone();
        for effect in effects.as_array_mut().unwrap() {
            if effect["kind"] == json!("store") && effect["key"] == json!("finished") {
                deltas_applied += usize::from(put_history(effect.get_mut("value"), history));
            }
        }
        assert_json_eq(&what, &Value::Array(got), &effects);
        if let Some(result) = want.get("result") {
            let mut result = result.clone();
            deltas_applied += usize::from(put_history(result.get_mut("finished"), history));
            assert_json_eq(&format!("{what}: read"), &scenario.info(), &result);
        }
        let mut file: Value = match want["file"].as_str() {
            Some(text) => serde_json::from_str(text).unwrap(),
            None => Value::Null,
        };
        deltas_applied += usize::from(put_history(file.get_mut("finished"), history));
        assert_json_eq(
            &format!("{what}: the store file"),
            &document(scenario.file()),
            &document(file),
        );
    }
    assert_eq!(
        history.is_some(),
        deltas_applied > 0,
        "{FAMILY}/{name}: a recorded delta must change something"
    );
}

#[test]
fn every_golden_replays_equal() {
    let cases = common::cases(FAMILY, STORE_FLOOR);
    let deltas = read_json(&common::family_dir(FAMILY).join("deltas.json"));
    let mut keys: Vec<&str> = deltas
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, DELTA_CASES);
    for (name, golden) in cases {
        on_paused_runtime(move || async move { replay(&name, &golden).await });
    }
}
