//! The verify_flow family (95.3-04) replayed through `maintenance::verify::verify_op_with` (95.3-09): the whole bridge
//! verify, from the running refusal to the follow-ups and the mapped outcome. The TypeScript order is the oracle;
//! every Rust call, frame, toast and stored record is held to it. The channel is put on the wire in 95.3-10, so the
//! replay calls the op directly.
//!
//! The unit is the CASE (every verify_flow case holds one step). A case is held to the recording on four things:
//! the ordered Rust calls (`Scripted::take`, then `finish()` for a call the Rust never made), the `emits` and `bus`
//! frames (a verify owes none: `dispatch.repair` sends `repairing` and `done`), the answer mapped once to what the
//! TypeScript returned (`verified` to its `execResult`, `error` to its `threw`, `cancelled` per the deltas), the
//! `drmPrefetch` of the answer, and the `steam_metadata.<appId>` entry. The answer's `repaired` is held to the
//! `repaired` member of the recorded `steaminstall_verify` reply.
//!
//! The strip lists. Three kinds of call in a recording are the TypeScript's own and stay in TypeScript, so the Rust
//! never makes them. They are removed from the step's `rust` list before the replay and from nothing else; each
//! list is closed, and a test holds each name to at least one case.
//! - [`TS_SIDE_CHANNELS`]: the engine-settings decision the TS driver computes before the op and hands it as
//!   `bottleSettings` (or the reason the pass is skipped), the same seam as the install (OD-B).
//! - [`TS_TAIL_CHANNELS`]: `drm_prefetch`. The op answers `drmPrefetch` and the TS driver's tail makes the call
//!   (95.3-14), so the replay holds the answer's `drmPrefetch` to the recorded call's arguments.
//! - [`TS_CANCEL_CHANNELS`]: `steaminstall_cancel`. The TS abort listener sent it; in Rust a cancel by app id
//!   reaches the op's tracked token. Where the recording holds one just after a call, the replay cancels the app
//!   through `cancel_tracked_app` right after that call is served, which is what `steaminstall_cancel` does.
//!
//! The op's arguments are derived from the recording, never typed: `appId`, `running` and `busy` from the step's
//! input; `bottleSettings` and `wineserverBinDir` from the recorded `steambridge_redist_install` call (a case with
//! none sends `redistSkipped`).
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use common::{
    build_ctx, build_install_ctx, build_maintenance_ctx, load_family, report, Case, FakeHome,
    Scripted, Step,
};
use gamelib_steambridge::maintenance::ports::MaintenanceDepot;
use gamelib_steambridge::maintenance::verify::{verify_op_with, VerifyArgs};
use gamelib_steaminstall::ops::cancel_tracked_app;
use gamelib_steaminstall::plan::CancelToken;
use serde_json::{json, Value};

/// The calls a recording holds that stay in TypeScript. Closed: nothing else is stripped.
const TS_SIDE_CHANNELS: &[&str] = &["engine_decide_launch", "engine_bottle_prepare"];

/// The calls the TS driver's tail makes from the op's answer. Closed, and checked against the answer.
const TS_TAIL_CHANNELS: &[&str] = &["drm_prefetch"];

/// The calls the TS abort listener made; the replay cancels the app's tracked ops where one was recorded.
const TS_CANCEL_CHANNELS: &[&str] = &["steaminstall_cancel"];

/// The reason a replayed case without a redist call sends in place of bottle settings.
const REDIST_SKIPPED: &str = "the replay case never reaches the redist pass";

/// The tag of the two cases that exist to show the verify's `repaired` signal.
const REPAIRED_TAG: &str = "verify-clean-repaired";

fn channel(entry: &Value) -> &str {
    entry["channel"].as_str().unwrap_or_default()
}

fn strips(name: &str) -> bool {
    TS_SIDE_CHANNELS.contains(&name)
        || TS_TAIL_CHANNELS.contains(&name)
        || TS_CANCEL_CHANNELS.contains(&name)
}

/// `step` without the calls that stay in TypeScript.
fn without_ts_side(step: &Step) -> Step {
    let kept: Vec<Value> = step
        .rust()
        .into_iter()
        .filter(|e| !strips(channel(e)))
        .collect();
    let mut value = step.value.clone();
    value["rust"] = Value::Array(kept);
    Step { value }
}

fn first_call(step: &Step, name: &str) -> Option<Value> {
    step.rust().into_iter().find(|e| channel(e) == name)
}

/// The op's argument object, built from the recording.
fn op_args(home: &FakeHome, step: &Step) -> Value {
    let input = step.input();
    let mut args = json!({
        "appId": input["appId"],
        "running": input["running"],
        "busy": input["busy"],
    });
    match first_call(step, "steambridge_redist_install") {
        Some(call) => {
            let recorded = home.expand(&call["args"][0]);
            args["bottleSettings"] = recorded["bottleSettings"].clone();
        }
        None => args["redistSkipped"] = json!(REDIST_SKIPPED),
    }
    args
}

/// The `drmPrefetch` the recorded `drm_prefetch` call implies, and whether the Rust differs from the recording
/// there. The TypeScript prefetched for any SteamStub exe; the Rust answers a prefetch only for a title with no
/// CEG markers (a `steamclient-layer` one), so a recorded call that carries markers is the delta (Pitfall 10).
fn expected_prefetch(step: &Step) -> (Value, bool) {
    let Some(call) = first_call(step, "drm_prefetch") else {
        return (Value::Null, false);
    };
    let args = &call["args"][0];
    let markers = args["cegMarkers"].as_array().cloned().unwrap_or_default();
    if markers.is_empty() {
        (
            json!({ "drmWrapper": args["drmWrapper"], "cegMarkers": [] }),
            false,
        )
    } else {
        (Value::Null, true)
    }
}

/// The depot call a recorded channel is made by.
fn depot_call(channel: &str) -> &'static str {
    match channel {
        "steaminstall_bridge_update_context" => "context",
        "steaminstall_read_acf_installed_depots" => "installed",
        "steaminstall_verify" => "verify",
        other => panic!("a recorded cancel follows {other}, which no depot call serves"),
    }
}

/// The depot calls after which the recording holds a `steaminstall_cancel`, in order.
fn cancel_points(step: &Step) -> VecDeque<&'static str> {
    let calls = step.rust();
    calls
        .windows(2)
        .filter(|pair| TS_CANCEL_CHANNELS.contains(&channel(&pair[1])))
        .map(|pair| depot_call(channel(&pair[0])))
        .collect()
}

/// The recording's depot, which cancels the app's tracked ops right after serving a call the recording follows
/// with a `steaminstall_cancel`: what that op does, reaching the verify's own token by app id.
struct CancelingDepot {
    inner: Arc<Scripted>,
    app: String,
    after: Mutex<VecDeque<&'static str>>,
}

impl CancelingDepot {
    fn fire(&self, call: &'static str) {
        let mut after = self.after.lock().unwrap_or_else(|e| e.into_inner());
        if after.front() == Some(&call) {
            after.pop_front();
            drop(after);
            cancel_tracked_app(&self.app);
        }
    }

    /// How many recorded cancels were never reached.
    fn pending(&self) -> usize {
        self.after.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

impl MaintenanceDepot for CancelingDepot {
    fn update_context(&self, app_id: &str) -> Value {
        let reply = self.inner.update_context(app_id);
        self.fire("context");
        reply
    }

    fn estimate(&self, args: Value, cancel: &CancelToken) -> Value {
        self.inner.estimate(args, cancel)
    }

    fn download_depots(&self, args: Value, cancel: &CancelToken) -> Value {
        self.inner.download_depots(args, cancel)
    }

    fn verify(&self, args: Value, cancel: &CancelToken) -> Value {
        let reply = self.inner.verify(args, cancel);
        self.fire("verify");
        reply
    }

    fn installed_depots(&self, steamapps_dir: &str, app_id: &str) -> Option<Value> {
        let reply = self.inner.installed_depots(steamapps_dir, app_id);
        self.fire("installed");
        reply
    }

    fn disk_free_bytes(&self, path: &str) -> Option<f64> {
        self.inner.disk_free_bytes(path)
    }

    fn default_steam_path(&self) -> String {
        self.inner.default_steam_path()
    }
}

/// What the TypeScript returned, the one member of the recorded result the answer is mapped to.
fn recorded_outcome(step: &Step) -> Value {
    let result = step.result();
    match (result.get("execResult"), result.get("threw")) {
        (Some(exec), None) => json!({ "execResult": exec }),
        (None, Some(threw)) => json!({ "threw": threw }),
        _ => panic!("a verify_flow result holds exactly one of execResult and threw"),
    }
}

/// The answer mapped once to the recorded form. `cancelled` maps to the TypeScript's throw, which is the documented
/// difference (the Rust answers a stop, the TypeScript threw it).
fn mapped(answer: &Value, title: &str) -> Value {
    match answer["outcome"].as_str() {
        Some("verified") => json!({
            "execResult": { "stdout": answer["report"], "stderr": "" }
        }),
        Some("error") => json!({ "threw": answer["error"] }),
        Some("cancelled") => json!({ "threw": format!("Verify of {title} was cancelled") }),
        other => panic!("the op answered an unknown outcome {other:?}"),
    }
}

/// The recorded `repaired` member of the `steaminstall_verify` reply, `false` when the recording has none.
fn recorded_repaired(step: &Step) -> bool {
    first_call(step, "steaminstall_verify")
        .map(|call| call["reply"]["repaired"] == json!(true))
        .unwrap_or(false)
}

/// What the op answers as `repaired` for a recorded step: the job's signal, or `null` when the job skipped a
/// depot and repaired nothing, so it cannot say the tree is clean (95.3 WR-03).
fn expected_repaired(step: &Step) -> Value {
    let skipped = first_call(step, "steaminstall_verify").is_some_and(|call| {
        call["reply"]["skippedDepots"]
            .as_array()
            .is_some_and(|depots| !depots.is_empty())
    });
    match recorded_repaired(step) {
        false if skipped => Value::Null,
        repaired => json!(repaired),
    }
}

/// Every case runs the same app id, and the flight table and the cancel registry are keyed by app id across the
/// process, so replays take turns.
static TURN: Mutex<()> = Mutex::new(());

/// Replays one case through the op against its recording.
fn replay(case: &Case) {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let id = &case.id;
    let steps = case.steps();
    assert_eq!(steps.len(), 1, "{id}: a verify_flow case holds one step");
    let step = &steps[0];
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    scripted.begin(&without_ts_side(step));
    let app = step.input()["appId"].as_str().unwrap_or_default();
    let title = case.seed_config().expect("a verify case seeds a config")["title"]
        .as_str()
        .unwrap_or(app)
        .to_string();

    let ictx = build_install_ctx(&scripted, &home);
    let mut mctx = build_maintenance_ctx(&scripted, &home);
    let depot = Arc::new(CancelingDepot {
        inner: scripted.clone(),
        app: app.to_string(),
        after: Mutex::new(cancel_points(step)),
    });
    mctx.depot = depot.clone();
    let bridge = build_ctx(&scripted, &home);

    let args: VerifyArgs = serde_json::from_value(op_args(&home, step))
        .unwrap_or_else(|e| panic!("{id}: the built arguments do not decode: {e}"));
    let answer = verify_op_with(&bridge, &ictx, &mctx, &args)
        .unwrap_or_else(|e| panic!("{id}: the op answered an error word: {e}"));

    if let Err(problems) = scripted.finish() {
        panic!("{id}:\n  {}", problems.join("\n  "));
    }
    assert_eq!(
        depot.pending(),
        0,
        "{id}: every recorded cancel was reached"
    );
    assert_eq!(
        mapped(&answer, &title),
        recorded_outcome(step),
        "{id}: the verify outcome"
    );
    assert_eq!(
        answer["drmPrefetch"],
        expected_prefetch(step).0,
        "{id}: the DRM prefetch the answer hands the TS tail"
    );
    if answer["outcome"] == "verified" {
        assert_eq!(
            answer["repaired"],
            expected_repaired(step),
            "{id}: the repaired signal is the job's"
        );
    }
    let entry = scripted
        .metadata_entry(app)
        .map(|e| home.normalise(&e))
        .unwrap_or(Value::Null);
    assert_eq!(
        entry,
        step.result()["metadataEntry"],
        "{id}: the steam_metadata entry after the step"
    );
}

fn case_named(id: &str) -> Case {
    let (cases, _) = load_family("verify_flow").expect("the verify_flow family loads");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no verify_flow case named {id}"))
}

/// The tracer: a clean tree verifies clean and a damaged one verifies repaired, with the recorded follow-ups and
/// report, and the answer says which it was.
#[test]
fn a_clean_and_a_repaired_verify_replay_end_to_end_and_say_which_they_were() {
    let clean = case_named("verify_flow--clean-tree-verifies-clean");
    replay(&clean);
    assert!(!recorded_repaired(&clean.steps()[0]));
    let repaired = case_named("verify_flow--damaged-tree-verifies-repaired");
    replay(&repaired);
    assert!(recorded_repaired(&repaired.steps()[0]));
}

/// Verifying a clean tree twice answers clean twice: the second replay of the clean recording is the same answer.
#[test]
fn verifying_the_clean_recording_twice_answers_clean_both_times() {
    let clean = case_named("verify_flow--clean-tree-verifies-clean");
    replay(&clean);
    replay(&clean);
}

/// The strip lists are closed: every name in them is a call some recording holds, so no entry is dead, and no
/// duplicate hides a second strip.
#[test]
fn the_strip_lists_name_calls_the_recordings_hold_and_nothing_else() {
    let (cases, _) = load_family("verify_flow").expect("the verify_flow family loads");
    let held: BTreeSet<String> = cases
        .iter()
        .flat_map(|c| c.steps())
        .flat_map(|s| s.rust())
        .map(|e| channel(&e).to_string())
        .collect();
    let mut seen = BTreeSet::new();
    for name in TS_SIDE_CHANNELS
        .iter()
        .chain(TS_TAIL_CHANNELS)
        .chain(TS_CANCEL_CHANNELS)
    {
        assert!(held.contains(*name), "no case holds {name}");
        assert!(seen.insert(*name), "{name} is stripped by two lists");
    }
    // Nothing is stripped that the Rust makes.
    for rust_made in [
        "steaminstall_bridge_update_context",
        "steaminstall_read_acf_installed_depots",
        "steaminstall_verify",
        "steambridge_resolve_launch_exe",
        "steambridge_place_shim",
        "steambridge_redist_install",
    ] {
        assert!(!strips(rust_made), "{rust_made} is the Rust's own call");
    }
}

/// The recorded cancel replay reaches its cancel point: only the abort-raced case holds a `steaminstall_cancel`,
/// and it follows the verify job.
#[test]
fn the_recorded_cancel_maps_to_the_verify_job() {
    let (cases, _) = load_family("verify_flow").expect("the verify_flow family loads");
    let with_cancel: Vec<(String, VecDeque<&'static str>)> = cases
        .iter()
        .map(|c| (c.id.clone(), cancel_points(&c.steps()[0])))
        .filter(|(_, points)| !points.is_empty())
        .collect();
    assert_eq!(
        with_cancel,
        vec![(
            "verify_flow--abort-raced-a-finished-job-still-reports-cancelled".to_string(),
            VecDeque::from(["verify"])
        )]
    );
}

/// The follow-ups run after a failed job and after a cancelled one (Pitfall 5, T-95.3-19): the recordings hold the
/// resolve and the placement after the job, and the replay (which holds every call) makes them.
#[test]
fn the_follow_ups_run_after_a_failed_and_after_a_cancelled_job() {
    for (id, job_status) in [
        ("verify_flow--follow-ups-run-after-a-failed-job", "error"),
        (
            "verify_flow--follow-ups-run-after-a-cancelled-job",
            "cancelled",
        ),
        (
            "verify_flow--abort-raced-a-finished-job-still-reports-cancelled",
            "done",
        ),
    ] {
        let case = case_named(id);
        let step = &case.steps()[0];
        let channels: Vec<String> = without_ts_side(step)
            .rust()
            .iter()
            .map(|e| channel(e).to_string())
            .collect();
        let at = |name: &str| channels.iter().position(|c| c == name);
        let job = at("steaminstall_verify").unwrap_or_else(|| panic!("{id}: no job"));
        assert_eq!(
            first_call(step, "steaminstall_verify").unwrap()["reply"]["status"],
            job_status,
            "{id}"
        );
        assert!(
            at("steambridge_resolve_launch_exe").is_some_and(|i| i > job),
            "{id}: the exe is resolved after the job"
        );
        assert!(
            at("steambridge_place_shim").is_some_and(|i| i > job),
            "{id}: the shim is placed after the job"
        );
        replay(&case);
    }
}

/// The floor the test itself carries: the case floor the family held when the goldens were frozen (the recorder,
/// `steamBridgeVerifyFlow.oracle.test.ts`, is frozen with them), so lowering `MANIFEST.json` alone cannot weaken it.
const VERIFY_FLOW_FLOOR: usize = 14;

/// The cases replayed as a documented delta from the recording (`verify_flow/deltas.json`).
const DELTAS: [&str; 4] = [
    "verify_flow--abort-raced-a-finished-job-still-reports-cancelled",
    "verify_flow--damaged-tree-verifies-repaired",
    "verify_flow--clean-tree-verifies-clean",
    "verify_flow--follow-ups-run-after-a-cancelled-job",
];

/// Whether the TypeScript threw a user stop (`Verify of <title> was cancelled`), which the Rust answers `cancelled`.
fn threw_a_stop(step: &Step) -> bool {
    step.result()["threw"]
        .as_str()
        .is_some_and(|t| t.starts_with("Verify of ") && t.ends_with(" was cancelled"))
}

/// The cases this replay treats as a documented delta, found from the recordings: the TypeScript threw a user
/// stop, or the case is one of the two that exist to show the added `repaired` signal. A case cannot be listed
/// without differing nor differ without being listed.
fn is_delta(case: &Case) -> bool {
    threw_a_stop(&case.steps()[0]) || case.tag() == REPAIRED_TAG
}

/// Holds the cases found to differ against the documented ones: each must name exactly the other.
fn check_deltas(found: &[&str], documented: &[&str]) -> Result<(), String> {
    let mut found = found.to_vec();
    let mut documented = documented.to_vec();
    found.sort_unstable();
    documented.sort_unstable();
    for case in &documented {
        if !found.contains(case) {
            return Err(format!(
                "{case} is documented as a delta but does not differ"
            ));
        }
    }
    for case in &found {
        if !documented.contains(case) {
            return Err(format!(
                "{case} differs from the recording but is not documented"
            ));
        }
    }
    Ok(())
}

/// Every verify_flow case is replayed and held to its recording, none deferred; the cases that differ are exactly
/// the documented ones.
#[test]
fn every_case_is_replayed_and_matches_the_recording() {
    let (cases, manifest) = load_family("verify_flow").expect("the verify_flow family loads");
    assert!(manifest.count >= VERIFY_FLOW_FLOOR && manifest.floor >= VERIFY_FLOW_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let mut replayed = 0usize;
    let mut found: Vec<&str> = Vec::new();
    for case in &cases {
        if is_delta(case) {
            found.push(case.id.as_str());
        }
        assert!(
            !expected_prefetch(&case.steps()[0]).1,
            "{}: no verify_flow case records CEG markers in its prefetch",
            case.id
        );
        replay(case);
        replayed += 1;
    }
    assert_eq!(
        replayed, manifest.count,
        "every case is replayed, none deferred"
    );
    assert!(
        replayed >= VERIFY_FLOW_FLOOR,
        "{replayed} replayed, below the floor"
    );
    if let Err(problem) = check_deltas(&found, &DELTAS) {
        panic!("the cases that differ are not the documented ones: {problem}");
    }
    report("verify_flow", replayed, VERIFY_FLOW_FLOOR);
}

/// A deltas entry naming a case that does not differ fails the check, and so does a difference nobody listed.
#[test]
fn a_planted_delta_that_does_not_differ_or_a_difference_not_listed_fails_the_check() {
    let (cases, _) = load_family("verify_flow").expect("the verify_flow family loads");
    let found: Vec<&str> = cases
        .iter()
        .filter(|c| is_delta(c))
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(check_deltas(&found, &DELTAS), Ok(()));
    // A case that replays exactly (a failed job) is documented as a delta: it does not differ.
    let plain = "verify_flow--follow-ups-run-after-a-failed-job";
    assert!(!found.contains(&plain));
    let planted = [DELTAS[0], DELTAS[1], DELTAS[2], plain];
    let problem = check_deltas(&found, &planted).expect_err("a documented non-difference fails");
    assert!(
        problem.contains(plain) && problem.contains("does not differ"),
        "{problem}"
    );
    // A case that differs is left out of the documented list.
    let problem = check_deltas(&found, &DELTAS[1..]).expect_err("an unlisted difference fails");
    assert!(
        problem.contains(DELTAS[0]) && problem.contains("not documented"),
        "{problem}"
    );
}

/// `verify_flow/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_verify_flow_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("verify_flow")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("verify_flow/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    assert_eq!(check_deltas(&named, &DELTAS), Ok(()));
    let (cases, _) = load_family("verify_flow").expect("the verify_flow family loads");
    let ids: BTreeSet<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    for (case, reason) in deltas {
        assert!(ids.contains(case.as_str()), "{case} is not a recorded case");
        assert!(
            reason.as_str().unwrap_or_default().len() > 80,
            "{case}: a delta carries its reason"
        );
    }
}
