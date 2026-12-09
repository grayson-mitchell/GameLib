//! The update_flow family (95.3-03) replayed through `maintenance::update::update_op_with` and, after an answer
//! that owes the finish, `install::finish_op_with` (95.3-08): the whole bridge update, from the running refusal to
//! the owed finish. The TypeScript order is the oracle; every Rust call, frame, toast and stored record is held to
//! it. The channel is put on the wire in 95.3-10, so the replay calls the op directly.
//!
//! The unit is the CASE (every update_flow case holds one step). A case is held to the recording on five things:
//! the ordered Rust calls (`Scripted::take`, then `finish()` for a call the Rust never made), the `emits` and `bus`
//! frames, the toasts (`step.notifies()`), the update `result` and the `drmPrefetch` of the answer, then the
//! `steam_metadata.<appId>` entry. The op's own frames and calls come first; the finish call then forgets the update
//! state, sends the one `done` and the one toast, so the combined frames, calls and toast equal the recording.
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
//! The op's arguments are derived from the recording, never typed: `appId`, `running`, `unattended` and `optInDlc`
//! from the step's input; `bottleSettings` and `wineserverBinDir` from the recorded `steambridge_redist_install`
//! call (a case with none sends `redistSkipped`).
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::{
    build_ctx, build_install_ctx, build_maintenance_ctx, load_family, report, Case, FakeHome,
    Scripted, Step,
};
use gamelib_steambridge::install::{self, FinishArgs};
use gamelib_steambridge::maintenance::ports::MaintenanceDepot;
use gamelib_steambridge::maintenance::update::{update_op_with, UpdateArgs};
use gamelib_steaminstall::ops::cancel_tracked_app;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};

/// The calls a recording holds that stay in TypeScript. Closed: nothing else is stripped.
const TS_SIDE_CHANNELS: &[&str] = &["engine_decide_launch", "engine_bottle_prepare"];

/// The calls the TS driver's tail makes from the op's answer. Closed, and checked against the answer.
const TS_TAIL_CHANNELS: &[&str] = &["drm_prefetch"];

/// The calls the TS abort listener made; the replay cancels the app's tracked ops where one was recorded.
const TS_CANCEL_CHANNELS: &[&str] = &["steaminstall_cancel"];

/// The reason a replayed case without a redist call sends in place of bottle settings.
const REDIST_SKIPPED: &str = "the replay case never reaches the redist pass";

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
        "unattended": input["unattended"],
    });
    if let Some(list) = input["optInDlc"].as_array() {
        args["optInDlc"] = json!(list);
    }
    match first_call(step, "steambridge_redist_install") {
        Some(call) => {
            let recorded = home.expand(&call["args"][0]);
            args["bottleSettings"] = recorded["bottleSettings"].clone();
            if let Some(dir) = recorded.get("wineserverBinDir") {
                args["wineserverBinDir"] = dir.clone();
            }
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
        "steaminstall_estimate_update" => "estimate",
        "disk_free" => "disk",
        "steaminstall_download_depots" => "job",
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
/// with a `steaminstall_cancel`: what that op does, reaching the update's own token by app id.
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
        let reply = self.inner.estimate(args, cancel);
        self.fire("estimate");
        reply
    }

    fn download_depots(&self, args: Value, cancel: &CancelToken) -> Value {
        let reply = self.inner.download_depots(args, cancel);
        self.fire("job");
        reply
    }

    fn verify(&self, args: Value, cancel: &CancelToken) -> Value {
        self.inner.verify(args, cancel)
    }

    fn installed_depots(&self, steamapps_dir: &str, app_id: &str) -> Option<Value> {
        self.inner.installed_depots(steamapps_dir, app_id)
    }

    fn disk_free_bytes(&self, path: &str) -> Option<f64> {
        let reply = self.inner.disk_free_bytes(path);
        self.fire("disk");
        reply
    }

    fn default_steam_path(&self) -> String {
        self.inner.default_steam_path()
    }
}

/// The frontend over the recording that also counts the `done` frames the Rust sent.
struct CountingFrontend {
    inner: Arc<Scripted>,
    dones: AtomicUsize,
}

impl Frontend for CountingFrontend {
    fn emit(&self, channel: &str, payload: Value) {
        if channel == "gameStatusUpdate" && payload[0]["status"] == "done" {
            self.dones.fetch_add(1, Ordering::SeqCst);
        }
        self.inner.emit(channel, payload);
    }

    fn bus(&self, event: &str, payload: Value) {
        self.inner.bus(event, payload);
    }
}

/// How many `done` frames a recording holds for the step.
fn recorded_dones(step: &Step) -> usize {
    step.emits()
        .iter()
        .filter(|e| channel(e) == "gameStatusUpdate" && e["args"][0]["status"] == "done")
        .count()
}

/// Pitfall 3: every path ends the update on the renderer with exactly the `done` frames the recording holds (one on
/// an abort, a job error and a finished update, none on a refusal), never two. `recorded` is the recording's count,
/// `sent` the Rust's.
fn check_done_count(recorded: usize, sent: usize) -> Result<(), String> {
    if recorded == sent {
        Ok(())
    } else {
        Err(format!(
            "the recording holds {recorded} done frame(s), the Rust sent {sent}"
        ))
    }
}

/// Every case runs the same app id, and the flight table, the owed finishes and the cancel registry are keyed by
/// app id across the process, so replays take turns.
static TURN: Mutex<()> = Mutex::new(());

/// Replays one case through the op against its recording.
fn replay(case: &Case) {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let id = &case.id;
    let steps = case.steps();
    assert_eq!(steps.len(), 1, "{id}: an update_flow case holds one step");
    let step = &steps[0];
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    scripted.begin(&without_ts_side(step));
    let app = step.input()["appId"].as_str().unwrap_or_default();

    let counting = Arc::new(CountingFrontend {
        inner: scripted.clone(),
        dones: AtomicUsize::new(0),
    });
    let mut ictx = build_install_ctx(&scripted, &home);
    ictx.frontend = counting.clone();
    let mut mctx = build_maintenance_ctx(&scripted, &home);
    let depot = Arc::new(CancelingDepot {
        inner: scripted.clone(),
        app: app.to_string(),
        after: Mutex::new(cancel_points(step)),
    });
    mctx.depot = depot.clone();
    let bridge = build_ctx(&scripted, &home);

    let args: UpdateArgs = serde_json::from_value(op_args(&home, step))
        .unwrap_or_else(|e| panic!("{id}: the built arguments do not decode: {e}"));
    let owed_before = install::finish::owed_count_for(app);
    let answer = update_op_with(&bridge, &ictx, &mctx, &args);
    // The shell's TS driver calls the finish channel once the op answers and the update owes it.
    let owed = install::finish::owed_count_for(app) > owed_before;
    let finished = owed.then(|| {
        install::finish_op_with(
            &ictx,
            &FinishArgs {
                app_id: app.to_string(),
            },
        )
    });

    let answer = answer.unwrap_or_else(|e| panic!("{id}: the op answered an error word: {e}"));
    if owed {
        assert_eq!(
            answer["result"]["status"], "done",
            "{id}: only a finished update owes the finish"
        );
        assert_eq!(
            finished,
            Some(Ok(json!({ "sent": true }))),
            "{id}: the finish settles what was owed"
        );
        assert_eq!(
            install::finish::owed_count_for(app),
            owed_before,
            "{id}: nothing is left owed"
        );
    }
    if let Err(problems) = scripted.finish() {
        panic!("{id}:\n  {}", problems.join("\n  "));
    }
    assert_eq!(
        depot.pending(),
        0,
        "{id}: every recorded cancel was reached"
    );
    if let Err(problem) =
        check_done_count(recorded_dones(step), counting.dones.load(Ordering::SeqCst))
    {
        panic!("{id}: {problem}");
    }
    assert_eq!(
        answer["result"],
        step.result()["installResult"],
        "{id}: the update result"
    );
    assert_eq!(
        answer["drmPrefetch"],
        expected_prefetch(step).0,
        "{id}: the DRM prefetch the answer hands the TS tail"
    );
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
    let (cases, _) = load_family("update_flow").expect("the update_flow family loads");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no update_flow case named {id}"))
}

/// The tracer: a delta update whose job is committed runs the follow-ups, answers `done` and owes its finish, and
/// the finish forgets the state, sends the one `done` and the one toast, as recorded.
#[test]
fn the_happy_delta_update_replays_end_to_end_the_owed_finish_included() {
    replay(&case_named(
        "update_flow--happy-delta-runs-follow-ups-invalidates-and-finishes",
    ));
}

/// The strip lists are closed: every name in them is a call some recording holds, so no entry is dead, and no
/// duplicate hides a second strip.
#[test]
fn the_strip_lists_name_calls_the_recordings_hold_and_nothing_else() {
    let (cases, _) = load_family("update_flow").expect("the update_flow family loads");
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
        "steaminstall_estimate_update",
        "disk_free",
        "steaminstall_download_depots",
        "steamlib_update_invalidate",
    ] {
        assert!(!strips(rust_made), "{rust_made} is the Rust's own call");
    }
}

/// The cases of the follow-up group (Task 3): the follow-ups' own cases and the full-reconcile one. Every other
/// case is an early exit, an abort race, a committed-delta rule or an outcome mapping (Task 2).
fn is_follow_up_case(case: &Case) -> bool {
    case.id.starts_with("update_flow--follow-ups-")
        || case.id == "update_flow--file-fallback-runs-a-full-reconcile"
}

/// The three recorded abort races: a cancel by app id while the estimate, the disk read and the job run.
const ABORT_RACES: [&str; 3] = [
    "update_flow--abort-during-the-estimate-reports-abort",
    "update_flow--abort-during-the-disk-read-starts-no-job",
    "update_flow--abort-raced-an-uncommitted-job-reports-abort",
];

/// The three recorded committed-delta cases (Pitfall 4): a committed delta finishes whatever the token or the
/// job's status say, and an uncommitted one never does.
const COMMITTED_RULE: [&str; 3] = [
    "update_flow--committed-delta-finishes-despite-the-abort",
    "update_flow--cancelled-outcome-with-a-committed-delta-is-done",
    "update_flow--cancelled-outcome-with-an-uncommitted-delta-stays-abort",
];

/// Task 2: every early exit, abort race, committed-delta case and outcome mapping replays with the recorded
/// frames, calls, `done` count and result.
#[test]
fn the_early_exits_the_abort_races_and_the_committed_delta_rule_replay() {
    let (cases, manifest) = load_family("update_flow").expect("the update_flow family loads");
    assert_eq!(cases.len(), manifest.count);
    let mut compared: BTreeSet<String> = BTreeSet::new();
    for case in cases.iter().filter(|c| !is_follow_up_case(c)) {
        replay(case);
        compared.insert(case.id.clone());
    }
    for race in ABORT_RACES {
        assert!(compared.contains(race), "{race} was not compared");
    }
    for case in COMMITTED_RULE {
        assert!(compared.contains(case), "{case} was not compared");
    }
}

/// The recorded abort races hold one `done` and no finish, and the committed ones finish: the replay's frames are
/// the recording's, so this holds the recording itself to the rule the op is written to.
#[test]
fn the_abort_races_end_with_one_done_and_the_committed_delta_cases_owe_the_finish() {
    for race in ABORT_RACES {
        let case = case_named(race);
        let step = &case.steps()[0];
        assert_eq!(recorded_dones(step), 1, "{race}: one done");
        assert!(step.notifies().is_empty(), "{race}: no toast");
        assert_eq!(step.result()["installResult"]["status"], "abort", "{race}");
        assert!(
            first_call(step, "steamlib_update_invalidate").is_none(),
            "{race}: no finish"
        );
    }
    for (id, status) in [
        (COMMITTED_RULE[0], "done"),
        (COMMITTED_RULE[1], "done"),
        (COMMITTED_RULE[2], "abort"),
    ] {
        let case = case_named(id);
        let step = &case.steps()[0];
        assert_eq!(recorded_dones(step), 1, "{id}: one done");
        assert_eq!(step.result()["installResult"]["status"], status, "{id}");
        assert_eq!(
            first_call(step, "steamlib_update_invalidate").is_some(),
            status == "done",
            "{id}: the finish is owed exactly when the delta was committed"
        );
    }
}

/// The done-count check passes on the recorded count and fails on a second `done`, so a flow that sent two would
/// not slip through the replay.
#[test]
fn the_done_count_check_fails_on_a_second_done() {
    assert_eq!(check_done_count(1, 1), Ok(()));
    assert_eq!(check_done_count(0, 0), Ok(()));
    let problem = check_done_count(1, 2).expect_err("a second done must fail the check");
    assert!(problem.contains("1 done"), "{problem}");
    assert!(problem.contains("sent 2"), "{problem}");
    assert!(
        check_done_count(0, 1).is_err(),
        "a done where none is recorded"
    );
    assert!(
        check_done_count(1, 0).is_err(),
        "no done where one is recorded"
    );
}

/// The cancel replay reaches every recorded cancel point: a case that holds a `steaminstall_cancel` maps it to a
/// depot call, and the three abort races and the committed-despite-abort case are the ones that hold one.
#[test]
fn the_recorded_cancels_map_to_depot_calls() {
    let (cases, _) = load_family("update_flow").expect("the update_flow family loads");
    let mut with_cancel: Vec<String> = Vec::new();
    for case in &cases {
        let points = cancel_points(&case.steps()[0]);
        if !points.is_empty() {
            with_cancel.push(case.id.clone());
        }
    }
    with_cancel.sort_unstable();
    let mut want: Vec<String> = ABORT_RACES.iter().map(|s| s.to_string()).collect();
    want.push(COMMITTED_RULE[0].to_string());
    want.sort_unstable();
    assert_eq!(with_cancel, want);
}

/// The floor the test itself carries: the case floor the family held when the goldens were frozen (the recorder,
/// `steamBridgeUpdateFlow.oracle.test.ts`, is frozen with them), so lowering `MANIFEST.json` alone cannot weaken it.
const UPDATE_FLOW_FLOOR: usize = 35;

/// The cases replayed as a documented delta from the recording (`update_flow/deltas.json`).
const DELTAS: [&str; 1] = ["update_flow--follow-ups-steamstub-with-ceg-markers-still-prefetches"];

/// The cases this replay treats as a documented delta, found from the recordings: the recorded `drm_prefetch` call
/// carries CEG markers, which the Rust no longer hands the TS tail (Pitfall 10). A case cannot be listed without
/// differing nor differ without being listed. The DRM-tail rejection case needs no delta: the tail is the driver's,
/// stripped by [`TS_TAIL_CHANNELS`], and the TS result was already `done`.
fn is_delta(case: &Case) -> bool {
    expected_prefetch(&case.steps()[0]).1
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

/// Task 3: every update_flow case is replayed and held to its recording, none deferred, the follow-up cases
/// included; the cases that differ are exactly the documented ones.
#[test]
fn every_case_is_replayed_and_matches_the_recording() {
    let (cases, manifest) = load_family("update_flow").expect("the update_flow family loads");
    assert!(manifest.count >= UPDATE_FLOW_FLOOR && manifest.floor >= UPDATE_FLOW_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let mut replayed = 0usize;
    let mut found: Vec<&str> = Vec::new();
    for case in &cases {
        if is_delta(case) {
            found.push(case.id.as_str());
        }
        replay(case);
        replayed += 1;
    }
    assert_eq!(
        replayed, manifest.count,
        "every case is replayed, none deferred"
    );
    assert!(
        replayed >= UPDATE_FLOW_FLOOR,
        "{replayed} replayed, below the floor"
    );
    if let Err(problem) = check_deltas(&found, &DELTAS) {
        panic!("the cases that differ are not the documented ones: {problem}");
    }
    report("update_flow", replayed, UPDATE_FLOW_FLOOR);
}

/// The follow-up cases are in the family this replay compares (the group Task 3 adds to Task 2's).
#[test]
fn the_follow_up_cases_are_among_those_compared() {
    let (cases, _) = load_family("update_flow").expect("the update_flow family loads");
    let follow_ups: Vec<&str> = cases
        .iter()
        .filter(|c| is_follow_up_case(c))
        .map(|c| c.id.as_str())
        .collect();
    assert!(
        follow_ups.len() >= 12,
        "the follow-up group holds {}",
        follow_ups.len()
    );
    for case in &cases {
        assert!(
            !is_follow_up_case(case) || follow_ups.contains(&case.id.as_str()),
            "{}",
            case.id
        );
    }
}

/// A deltas entry naming a case that does not differ fails the check, and so does a difference nobody listed.
#[test]
fn a_planted_delta_that_does_not_differ_or_a_difference_not_listed_fails_the_check() {
    let (cases, _) = load_family("update_flow").expect("the update_flow family loads");
    let found: Vec<&str> = cases
        .iter()
        .filter(|c| is_delta(c))
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(check_deltas(&found, &DELTAS), Ok(()));
    // A case that replays exactly (the happy one) is documented as a delta: it does not differ.
    let happy = "update_flow--happy-delta-runs-follow-ups-invalidates-and-finishes";
    assert!(!found.contains(&happy));
    let planted = [DELTAS[0], happy];
    let problem = check_deltas(&found, &planted).expect_err("a documented non-difference fails");
    assert!(
        problem.contains(happy) && problem.contains("does not differ"),
        "{problem}"
    );
    // A case that differs is left out of the documented list.
    let problem = check_deltas(&found, &[]).expect_err("an unlisted difference fails");
    assert!(
        problem.contains(DELTAS[0]) && problem.contains("not documented"),
        "{problem}"
    );
}

/// `update_flow/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_update_flow_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("update_flow")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("update_flow/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    assert_eq!(check_deltas(&named, &DELTAS), Ok(()));
    let (cases, _) = load_family("update_flow").expect("the update_flow family loads");
    let ids: BTreeSet<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    for (case, reason) in deltas {
        assert!(ids.contains(case.as_str()), "{case} is not a recorded case");
        assert!(
            reason.as_str().unwrap_or_default().len() > 80,
            "{case}: a delta carries its reason"
        );
    }
}
