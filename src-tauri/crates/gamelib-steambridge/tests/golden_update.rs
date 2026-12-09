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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::{
    build_ctx, build_install_ctx, build_maintenance_ctx, load_family, Case, FakeHome, Scripted,
    Step,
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

/// Replays one case through the op against its recording.
fn replay(case: &Case) {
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
    assert_eq!(
        counting.dones.load(Ordering::SeqCst),
        recorded_dones(step),
        "{id}: the number of done frames"
    );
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
