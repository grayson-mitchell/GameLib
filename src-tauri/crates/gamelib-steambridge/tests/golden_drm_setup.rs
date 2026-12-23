//! The `drm_setup` family (97.1-09) replayed through `gamelib_steambridge::drm::setup`: the DRM launch setup (`run_setup`) and
//! the prefetch half (`ensure_downloads`), held to the goldens `steamBridgeDrmSetup.oracle.test.ts` recorded from
//! `drmLaunchSetup.ts` (record before port, 95 D-03). Every sub-step is scripted from each step's recording
//! ([`common::drm_setup::ScriptedSteps`]); the shapes each answers were pinned by the 97.1-04 to 97.1-08 families, so this
//! family holds what only the orchestrator decides: the order, the failure arms, the runner-registry effects, the wineserver
//! ends, the progress frames and the single `done`. The shape of a recorded step is in `tests/common/drm_setup.rs`.
//!
//! **Deltas** ([`DELTAS`]): where the Rust does something the TypeScript did not, or the reverse, and why. A delta is never a
//! re-record.
//!
//! - **The failure notice moves in.** The TypeScript setup wrote no notice: its launch body did (`maybeNotifyDrmModeFailed`),
//!   and the setup returned the step. The Rust setup sends it (`notify_drm_mode_failed`, once per `(app, step)`), because the
//!   Rust launch body will not hold a second copy of the failure arms. The replay checks each recorded failure sent exactly one
//!   `[bridge-notice]` line naming the recorded step and cause; the `notices` family pins the notice itself.
//! - **A quit arm.** The TypeScript setup had none (its steps ran to their own deadlines). The Rust setup holds one
//!   `steambridge-drm` registrant for its duration, races the shutdown token through every sub-step and answers
//!   `Aborted`; `tests/shutdown_drm.rs` pins it.
//! - **Registry reads.** The TypeScript read the registered runner's dir from its registry; the Rust reads the wine the
//!   registered settings carry (`<dir>/CrossOver/bin/wine`), which is the same runner for any layout the clone core builds.
//! - **A cause that carried a path.** Where a sub-step's cause carried a Node message the Rust sub-steps already answer a
//!   fixed word (T-28-04); the orchestrator passes either through unchanged, so no recorded cause differs.
//!
//! Rust-only: two concurrent setups for one app share one flight (STM-05).

mod common;

use std::path::{Path, PathBuf};

use common::drm_setup::{args_of, bounded, replay_case, Hold, RecordingNotices, ScriptedSteps};
use common::{load_family_in, report};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::drm::setup::{run_setup, DrmSetupCtx, DrmSetupResult, SetupFlights};
use gamelib_steambridge::head::settings::RunnerRegistry;
use serde_json::{json, Value};

const FAMILY: &str = "drm_setup";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_SETUP_FLOOR: usize = 43;

/// The documented deltas (97.1-09): what the Rust does differently from the TypeScript, and why.
const DELTAS: [(&str, &str); 4] = [
    (
        "the failure notice moves in",
        "the TypeScript setup returned the step and its launch body sent the notice; the Rust setup sends it, once per (app, step)",
    ),
    (
        "a quit arm",
        "the TypeScript setup had none; the Rust setup holds one steambridge-drm registrant, races the token and answers Aborted",
    ),
    (
        "registry reads",
        "the Rust reads the registered runner from the wine its settings carry, the same runner for any layout the clone core builds",
    ),
    (
        "causes",
        "sub-step causes are already fixed words in the Rust modules; the orchestrator passes them through unchanged",
    ),
];

/// The cases the Rust answers differently from on purpose (none today).
const CASE_DELTAS: [(&str, &str); 0] = [];

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

#[test]
fn the_drm_setup_goldens_replay_through_the_rust_setup() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_setup family loads");
    assert!(
        cases.len() >= DRM_SETUP_FLOOR && manifest.floor >= DRM_SETUP_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_SETUP_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut failures: Vec<String> = Vec::new();
    let mut steps = 0;
    for case in &cases {
        match replay_case(case, &CASE_DELTAS) {
            Ok(n) => steps += n,
            Err(found) => failures.extend(found),
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    report(FAMILY, cases.len(), manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {} of {} cases ({steps} steps)",
        cases.len(),
        cases.len()
    ));
}

fn case_named(name: &str) -> common::Case {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    cases
        .into_iter()
        .find(|c| c.id == name)
        .unwrap_or_else(|| panic!("the recorded case {name}"))
}

/// The replay can fail (82 D-05): a recording with one result tampered with is reported naming the case.
#[test]
fn a_tampered_answer_fails_the_replay_naming_the_case() {
    let mut case = case_named("drm_setup--ready");
    case.value["steps"][0]["result"]["setup"]["anchor"]["client"] = json!("tampered");
    let problems =
        replay_case(&case, &CASE_DELTAS).expect_err("a tampered answer must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// A sub-step call the Rust makes differently, one it never makes and a frame it does not send each fail the replay.
#[test]
fn a_tampered_call_or_frame_fails_the_replay() {
    let case = case_named("drm_setup--ready");
    let mut args = case.clone();
    args.value["steps"][0]["rust"][1]["args"][0] = json!("/elsewhere");
    let problems = replay_case(&args, &CASE_DELTAS).expect_err("a tampered argument must fail");
    assert!(
        problems.iter().any(|m| m.contains("the sub-step calls")),
        "{problems:?}"
    );
    let mut extra = case.clone();
    let first = extra.value["steps"][0]["rust"][0].clone();
    extra.value["steps"][0]["rust"]
        .as_array_mut()
        .expect("the recorded calls")
        .push(first);
    let problems = replay_case(&extra, &CASE_DELTAS).expect_err("a missing call must fail");
    assert!(
        problems.iter().any(|m| m.contains("the sub-step calls")),
        "{problems:?}"
    );
    let mut frames = case;
    frames.value["steps"][0]["emits"]
        .as_array_mut()
        .expect("the recorded frames")
        .pop();
    let problems = replay_case(&frames, &CASE_DELTAS).expect_err("a missing frame must fail");
    assert!(
        problems.iter().any(|m| m.contains("the status frames")),
        "{problems:?}"
    );
}

/// The deltas table names what the module doc names.
#[test]
fn the_deltas_are_each_named_once() {
    let names: std::collections::BTreeSet<&str> = DELTAS.iter().map(|(n, _)| *n).collect();
    assert_eq!(names.len(), DELTAS.len());
}

// ---------------------------------------------------------------------------------------------
// Rust-only: single flight per app (STM-05)
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn concurrent_setups_for_one_app_share_one_flight() {
    let case = case_named("drm_setup--ready-all-cached");
    let step = &case.steps()[0];
    let args = args_of(step.input());
    let hold = Hold::default();
    let steps = ScriptedSteps::held(&step.input()["script"], hold.clone());
    let notices = RecordingNotices::default();
    let registry = RunnerRegistry::new();
    let flights = SetupFlights::new();
    let shutdown = Shutdown::new();
    let ctx = DrmSetupCtx {
        steps: &steps,
        notices: &notices,
        runners: &registry,
        flights: &flights,
        shutdown: &shutdown,
    };
    let release = async {
        // The first call is parked in the detection; the second has joined its flight by the time this runs.
        bounded(
            "the first setup reaching the CrossOver detection",
            hold.entered.notified(),
        )
        .await;
        tokio::task::yield_now().await;
        assert_eq!(flights.in_flight_keys(), vec![args.app_id.clone()]);
        hold.release.notify_one();
    };
    let (first, second, ()) = tokio::join!(
        bounded("the first setup's answer", run_setup(&ctx, &args)),
        bounded("the second setup's answer", run_setup(&ctx, &args)),
        release
    );
    assert!(matches!(first, DrmSetupResult::Ready(_)), "{first:?}");
    assert_eq!(first, second);
    // One set of sub-step calls: one Mac Steam check, one detection, one stage.
    let calls: Vec<Value> = steps.calls();
    let channels: Vec<&str> = calls
        .iter()
        .map(|c| c["channel"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        channels
            .iter()
            .filter(|c| **c == "drm_setup_steam_check")
            .count(),
        1,
        "{channels:?}"
    );
    assert_eq!(
        channels
            .iter()
            .filter(|c| **c == "drm_setup_stage_bottle")
            .count(),
        1,
        "{channels:?}"
    );
    assert!(flights.in_flight_keys().is_empty());
    assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
}

/// Two apps do not share a flight.
#[tokio::test]
async fn setups_for_two_apps_run_their_own_sub_steps() {
    let case = case_named("drm_setup--ready-all-cached");
    let step = &case.steps()[0];
    let args = args_of(step.input());
    let mut other = args.clone();
    other.app_id = "5678".to_string();
    other.bottle_name = "GameLibSteamBridge-5678".to_string();
    let steps = ScriptedSteps::new(&step.input()["script"]);
    let notices = RecordingNotices::default();
    let registry = RunnerRegistry::new();
    let flights = SetupFlights::new();
    let shutdown = Shutdown::new();
    let ctx = DrmSetupCtx {
        steps: &steps,
        notices: &notices,
        runners: &registry,
        flights: &flights,
        shutdown: &shutdown,
    };
    let (a, b) = tokio::join!(
        bounded("the setup of the first app", run_setup(&ctx, &args)),
        bounded("the setup of the second app", run_setup(&ctx, &other)),
    );
    assert!(matches!(a, DrmSetupResult::Ready(_)));
    assert!(matches!(b, DrmSetupResult::Ready(_)));
    let checks = steps
        .calls()
        .iter()
        .filter(|c| c["channel"] == "drm_setup_steam_check")
        .count();
    assert_eq!(checks, 2);
}
