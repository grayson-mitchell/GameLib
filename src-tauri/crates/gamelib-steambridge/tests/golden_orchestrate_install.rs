//! The `bridge_install` goldens replayed against [`gamelib_steambridge::orchestrate::install::run_install`]: the
//! calls in order with their arguments, the terminal `done`s, each run's answer and the stored metadata entry.
//! The recorded `notifies` are empty throughout: the one install toast is `steambridge_install_finish`'s own.

#![cfg(unix)]

mod common;
#[path = "../src/orchestrate/test_fakes.rs"]
mod test_fakes;

use std::fs;
use std::future::{poll_fn, Future};
use std::pin::pin;
use std::sync::atomic::Ordering;
use std::task::Poll;

use common::{load_family, report, Case};
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steambridge::orchestrate::cancel::{self, begin};
use gamelib_steambridge::orchestrate::install::{run_install, RunArgs};
use gamelib_steambridge::orchestrate::joined::joined;
use serde_json::{json, Value};
use test_fakes::{ctx, Fake};

/// A catalogue whose entries are their own keys, as the recorder's `t` answered.
fn key_catalog() -> Catalog {
    let dir = tempfile::tempdir().expect("locales dir");
    let en = dir.path().join("en");
    fs::create_dir_all(&en).expect("en");
    let mut errors = serde_json::Map::new();
    for name in ["notSignedIn", "genericV2", "connectionDroppedV2"] {
        errors.insert(
            name.to_string(),
            json!(format!("gamelib:steam.download.error.{name}")),
        );
    }
    let file = json!({ "steam": {
        "download": { "error": errors },
        "engine": { "downloadFailed": "gamelib:steam.engine.downloadFailed" },
    } });
    fs::write(en.join("gamelib.json"), file.to_string()).expect("catalogue");
    Catalog::load(dir.path(), "en")
}

/// Drives two futures together, always polling `a` first, so two runs take the script in turns.
async fn both<A: Future, B: Future>(a: A, b: B) -> (A::Output, B::Output) {
    let (mut a, mut b) = (pin!(a), pin!(b));
    let (mut first, mut second) = (None, None);
    poll_fn(|cx| {
        if first.is_none() {
            if let Poll::Ready(value) = a.as_mut().poll(cx) {
                first = Some(value);
            }
        }
        if second.is_none() {
            if let Poll::Ready(value) = b.as_mut().poll(cx) {
                second = Some(value);
            }
        }
        if first.is_some() && second.is_some() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    (first.expect("first"), second.expect("second"))
}

/// An earlier run of the title, cancelled and still tearing down, which settles when the script says so.
async fn prior_run(fake: &Fake, app_id: &str) {
    let held = begin(app_id);
    cancel::cancel_app(app_id);
    let settle = || async {
        for _ in 0..100 {
            if fake.next_channel().as_deref() == Some("prior_run_settled") {
                break;
            }
            tokio::task::yield_now().await;
        }
        let _ = fake.take("prior_run_settled", Some(json!([])));
        json!({ "status": "abort" })
    };
    joined(app_id, held.token(), settle).await;
}

/// The channel the recorder cancelled the run during. A cancel that reached an op, a download or a provision is
/// recorded as a call of its own; the other two cases leave no trace of where it landed, so they are named.
fn cancelled_during(case: &Case, channels: &[Value]) -> Option<&'static str> {
    let records = |channel: &str| channels.contains(&json!(channel));
    match case.id.as_str() {
        "abort-before-provisioning" => Some("engine_decide_creation"),
        "abort-while-reading-settings" => Some("steambridge_bridge_bottle_settings"),
        _ if records("steaminstall_cancel") => Some("steambridge_install"),
        _ if records("engine_cancel") => Some("engine_fallback_ensure"),
        _ if records("steambridge_bottle_provision_cancel") => Some("steambridge_bottle_provision"),
        _ => None,
    }
}

/// The cases replayed as a documented delta from the recording (`bridge_install/deltas.json`).
const DELTAS: [&str; 2] = [
    "bridge_install--abort-while-reading-settings",
    "bridge_install--op-panics",
];

/// The words each delta's reason must hold, in [`DELTAS`] order.
const DELTA_REASONS: [&[&str]; 2] = [
    &["WR-03", "standing rule", "discard"],
    &["IN-02", "standing rule", "done"],
];

/// The recording's calls, with a delta's one change. The TypeScript left the bottle it had just made when a cancel
/// landed after provisioning and before the install op; the Rust discards it (98.3 WR-03), so the run's last call
/// before the lease's release is the discard of the title's own bottle.
fn delta_script(case: &Case, mut rust: Vec<Value>) -> Vec<Value> {
    if case.id == "abort-while-reading-settings" {
        let release = rust.len() - 1;
        assert_eq!(rust[release]["channel"], "lease_release");
        rust.insert(
            release,
            json!({ "channel": "steambridge_bottle_discard",
                    "args": [{ "bottleName": "GameLibSteamBridge-730" }],
                    "reply": { "removed": true } }),
        );
    }
    rust
}

async fn replay(case: &Case) -> Vec<String> {
    let app_id = case.seed_config().expect("config")["appId"]
        .as_str()
        .expect("appId")
        .to_string();
    let mut problems = Vec::new();
    for step in case.steps() {
        let fake = Fake::new(delta_script(case, step.rust()));
        if let Some(entries) = case.seed_stores().get("steam_metadata") {
            let mut metadata = fake.metadata.lock().unwrap();
            for (key, entry) in entries.as_object().expect("metadata") {
                metadata.insert(key.clone(), entry.clone());
            }
        }
        let orchestrate = ctx(&fake, key_catalog(), Shutdown::new());
        let input = step.input();
        let args = || RunArgs {
            install_args: input["args"].as_object().expect("args").clone(),
            force_windows_via_bottle: input["forceWindowsViaBottle"] == true,
        };
        let app = if fake.next_channel().as_deref() == Some("steamlib_bridge_failed") {
            "not-numeric"
        } else {
            app_id.as_str()
        };
        let channels: Vec<Value> = step.rust().iter().map(|e| e["channel"].clone()).collect();
        let missing = case.seed_config().expect("config")["bottle"] == "missing";
        fake.bottle_missing.store(missing, Ordering::SeqCst);
        if let Some(channel) = cancelled_during(case, &channels) {
            let app = app.to_string();
            fake.during(channel, move || {
                cancel::cancel_app(&app);
            });
        }
        let run = |held: cancel::Run| {
            let (orchestrate, args) = (&orchestrate, args());
            async move { run_install(orchestrate, &held, args).await }
        };
        let answers = if input["runs"] == 2 {
            let (a, b) = both(run(begin(app)), run(begin(app))).await;
            vec![a, b]
        } else if channels.contains(&json!("prior_run_settled")) {
            // The earlier run leads its flight before the new run is begun.
            let next = async { run(begin(app)).await };
            vec![both(prior_run(&fake, app), next).await.1]
        } else {
            vec![run(begin(app)).await]
        };
        if cancel::apps_in_flight().iter().any(|live| live == app) {
            problems.push("the run did not leave the registry".to_string());
        }

        // T-98.3-10: the only bottle ever named is the title's own, never the bottled-Steam one. A run that is
        // refused its lease reaches no bottle.
        let own = format!("GameLibSteamBridge-{app}");
        for bottle in fake.bottles_asked.lock().unwrap().iter() {
            if *bottle != own {
                problems.push(format!("asked about the bottle {bottle}"));
            }
        }

        let mut expected = step.result().clone();
        // The TypeScript threw the port's word; the driver answers it as the install's error.
        for answer in expected["answers"].as_array_mut().into_iter().flatten() {
            if let Some(word) = answer.get("threw").cloned() {
                *answer = json!({ "status": "error", "error": word });
            }
        }
        if json!(answers) != expected["answers"] {
            problems.push(format!(
                "answers {} != {}",
                json!(answers),
                expected["answers"]
            ));
        }
        // 95.2 IN-02: the TypeScript took the panic word as proof the op had sent its `done` and sent none; the Rust
        // driver sends one there too, which is also the one frame the frontend hears from it.
        let mut expected_emits = step.emits();
        if case.id == "op-panics" {
            assert_eq!(expected["terminal"]["driverDone"], 0);
            assert!(expected_emits.is_empty());
            expected["terminal"]["driverDone"] = json!(1);
            expected_emits.push(json!({
                "channel": "gameStatusUpdate",
                "args": [{ "appName": app, "runner": "steam", "status": "done" }],
            }));
        }
        let dones = *fake.dones.lock().unwrap();
        if json!(dones) != expected["terminal"]["driverDone"] {
            problems.push(format!(
                "driver dones {dones} != {}",
                expected["terminal"]["driverDone"]
            ));
        }
        let entry = fake
            .metadata
            .lock()
            .unwrap()
            .get(app)
            .cloned()
            .unwrap_or(Value::Null);
        if entry != expected["metadataEntry"] {
            problems.push(format!("metadata {entry} != {}", expected["metadataEntry"]));
        }
        let emits = fake.emits.lock().unwrap().clone();
        if emits != expected_emits {
            problems.push(format!(
                "emits {} != {}",
                json!(emits),
                json!(expected_emits)
            ));
        }
        problems.extend(fake.problems.lock().unwrap().iter().cloned());
        if !fake.remaining().is_empty() {
            problems.push(format!("never called: {:?}", fake.remaining()));
        }
        if !step.notifies().is_empty() {
            problems.push("the driver records no toast of its own".to_string());
        }
    }
    problems
}

#[tokio::test]
async fn every_install_golden_replays_exactly() {
    let (cases, manifest) = load_family("bridge_install").expect("family loads");
    let mut compared = 0;
    let mut failures = Vec::new();
    for case in &cases {
        let problems = replay(case).await;
        compared += 1;
        if !problems.is_empty() {
            failures.push(format!("{}: {}", case.id, problems.join("; ")));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(compared, manifest.count, "every case is compared");
    report("bridge_install", compared, manifest.floor);
}

/// `bridge_install/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with its reason.
#[test]
fn the_documented_install_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("bridge_install")
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("bridge_install/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    assert_eq!(named, DELTAS);
    for (case, reason) in deltas {
        let reason = reason.as_str().unwrap_or_default();
        assert!(reason.len() > 80, "{case}: a delta carries its reason");
        let at = DELTAS
            .iter()
            .position(|named| named == case)
            .expect("a named delta");
        for needle in DELTA_REASONS[at] {
            assert!(reason.contains(needle), "{case}: the reason names {needle}");
        }
    }
}
