//! The `bridge_maintenance` goldens replayed against
//! [`gamelib_steambridge::orchestrate::maintenance`]: the calls in order with their arguments, the driver's own
//! terminal `done`s and frames, and each run's answer. A recorded `steaminstall_cancel` (the TypeScript abort
//! listener's call) is replayed as a cancel of the app's run during the call it follows.

#![cfg(unix)]

mod common;
#[path = "../src/orchestrate/test_fakes.rs"]
mod test_fakes;

use std::fs;
use std::future::{poll_fn, Future};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;

use common::{load_family, report, Case, Step};
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steambridge::orchestrate::cancel::{self, begin};
use gamelib_steambridge::orchestrate::joined::joined;
use gamelib_steambridge::orchestrate::maintenance::{run_update, run_verify, UpdateRunArgs};
use gamelib_steambridge::orchestrate::OrchestrateCtx;
use serde_json::{json, Value};
use test_fakes::{ctx, Fake};

/// A catalogue whose entries are their own keys, as the recorder's `t` answered.
fn key_catalog() -> Catalog {
    let dir = tempfile::tempdir().expect("locales dir");
    let en = dir.path().join("en");
    fs::create_dir_all(&en).expect("en");
    let file = json!({ "steam": { "download": { "error": {
        "genericV2": "gamelib:steam.download.error.genericV2",
    } } } });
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

/// An earlier run of the title that already leads its flight, cancelled when `tearing_down`, which settles when
/// the script says so. It yields before it looks, so a run that did not wait for it is caught out of order.
async fn prior_run(fake: &Fake, app_id: &str, tearing_down: bool) {
    let held = begin(app_id);
    if tearing_down {
        cancel::cancel_app(app_id);
    }
    let settle = || async {
        for turn in 0..100 {
            if turn >= 8 && fake.next_channel().as_deref() == Some("prior_run_settled") {
                break;
            }
            tokio::task::yield_now().await;
        }
        let _ = fake.take("prior_run_settled", Some(json!([])));
        json!({ "status": if tearing_down { "abort" } else { "done" } })
    };
    joined(app_id, held.token(), settle).await;
}

/// Cancels the app's run during the call a recorded `steaminstall_cancel` follows.
fn replay_cancel(fake: &Fake, step: &Step, app: &str, problems: &mut Vec<String>) {
    let calls = step.rust();
    let Some(at) = calls
        .iter()
        .position(|e| e["channel"] == "steaminstall_cancel")
    else {
        return;
    };
    let channel = calls[at - 1]["channel"].as_str().expect("channel");
    if calls.iter().position(|e| e["channel"] == channel) != Some(at - 1) {
        problems.push(format!(
            "the cancel follows a later {channel}, which the replay cannot place"
        ));
    }
    let channel: &'static str = Box::leak(channel.to_string().into_boxed_str());
    let (app, fired) = (app.to_string(), AtomicBool::new(false));
    fake.during(channel, move || {
        if !fired.swap(true, Ordering::SeqCst) {
            cancel::cancel_app(&app);
        }
    });
}

/// One run of the case's op, its answer as the recorder wrote it. An update's caller (the download queue) holds
/// the title's run from before the call.
async fn drive(ctx: &OrchestrateCtx, step: &Step, app: &str) -> Value {
    if step.value["op"] == "verify" {
        return match run_verify(ctx, app).await {
            Ok(answer) => answer,
            Err(text) => json!({ "threw": text }),
        };
    }
    let input = step.input();
    let args = UpdateRunArgs {
        unattended: input["unattended"] == true,
        opt_in_dlc: serde_json::from_value(input["optInDlc"].clone()).expect("optInDlc"),
    };
    let held = begin(app);
    run_update(ctx, &held, args).await
}

async fn replay(case: &Case) -> Vec<String> {
    let app = case.seed_config().expect("config")["appId"]
        .as_str()
        .expect("appId")
        .to_string();
    let app = app.as_str();
    let mut problems = Vec::new();
    for step in case.steps() {
        let fake = Fake::new(step.rust());
        let orchestrate = ctx(&fake, key_catalog(), Shutdown::new());
        replay_cancel(&fake, &step, app, &mut problems);
        let has_prior = step
            .rust()
            .iter()
            .any(|e| e["channel"] == "prior_run_settled");
        let answers = if has_prior {
            let tearing_down = case.id.contains("tearing-down");
            // The earlier run leads its flight before the new run is polled.
            vec![
                both(
                    prior_run(&fake, app, tearing_down),
                    drive(&orchestrate, &step, app),
                )
                .await
                .1,
            ]
        } else if step.input()["runs"] == 2 {
            let (a, b) = both(
                drive(&orchestrate, &step, app),
                drive(&orchestrate, &step, app),
            )
            .await;
            vec![a, b]
        } else {
            vec![drive(&orchestrate, &step, app).await]
        };
        if cancel::apps_in_flight().iter().any(|live| live == app) {
            problems.push("the run did not leave the registry".to_string());
        }

        let expected = step.result();
        if json!(answers) != expected["answers"] {
            problems.push(format!(
                "answers {} != {}",
                json!(answers),
                expected["answers"]
            ));
        }
        let dones = *fake.dones.lock().unwrap();
        if json!(dones) != expected["terminal"]["driverDone"] {
            problems.push(format!(
                "driver dones {dones} != {}",
                expected["terminal"]["driverDone"]
            ));
        }
        let emits = fake.emits.lock().unwrap().clone();
        if emits != step.emits() {
            problems.push(format!("emits {} != {}", json!(emits), json!(step.emits())));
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

// One test drives every case: the cancel registry and the flights are the process's, and the cases share an appId.
#[tokio::test]
async fn every_maintenance_golden_replays_exactly() {
    let (cases, manifest) = load_family("bridge_maintenance").expect("family loads");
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
    report("bridge_maintenance", compared, manifest.floor);
}
