//! The monitor cases of the session_monitor family (96.2-03) replayed through the Rust bridge monitor
//! (`session::monitor`), held to the TypeScript goldens `steamBridgeSessionMonitor.oracle.test.ts` recorded from
//! `bottleProcessMonitor.ts` (`kind: 'bridge'`).
//!
//! **What is replayed, and what is waiting.** The family holds 45 cases. This file replays the 31 that belong to the
//! monitor: the 22 listing, launcher-exit, matching and stop-all cases, plus `raise-on-first-match-only` and
//! `long-session-records-runs-for-me` (96.2-03), and the 7 dead-wineserver watch cases (96.2-04). The other 14 are
//! listed in [`PENDING`] with the plan that replays them: the launch deadline (96.2-05, 9) and Stop (96.2-06, 5). The replay fails when a recorded
//! case is in neither [`REPLAYED`] nor [`PENDING`], when a listed case is not recorded, and when the family grew or
//! shrank, so a case is never skipped silently.
//!
//! **How a step is held.** The unit is the recorded STEP. Each is driven on a current-thread tokio runtime whose clock
//! is paused: a `tick` pushes each scripted listing and moves the clock `input.ms` (default one 1.5 s cadence), then
//! lets the monitor's tasks run, exactly as the TypeScript rig moved the profile's fake clock. A step is held to:
//! - `result.callbacks`: the ordered timeline (`atMs`, the session it belongs to, `kind`, `detail`) of the monitor's
//!   callbacks, status frames and window raise, member for member;
//! - `result.monitors`: the phase and kind of every app the case has touched, after the step;
//! - `result.started` and `result.hadHandle`;
//! - the step's own `atMs`, the virtual time after the step;
//! - the number of polls: the `ps` entries of `result.listing`, one per poll the monitor made, and no scripted listing
//!   left unpolled, and none polled that the case did not script;
//! - the server watch's two calls (`findServerPid`, `onServerGone`) are in the timeline like any callback. The rig's watch
//!   is scripted from the recording itself: its answers are the recorded `findServerPid` details in order, and its gone
//!   action throws when the recording logged "onServerGone callback threw". What the replay holds is when the monitor
//!   asked, what it did with each answer, and when it ran the gone action;
//! - `rust`, `emits`, `bus`, `opens` and `spawns` empty, as recorded, and no app-runtime bus event sent.
//!
//! Logs (`result.logs`) are not compared: every TypeScript line carries a TypeScript function name and the paths of the
//! processes it matched; the Rust names an appId, a count or a word and never a command (T-28-04).
//!
//! Seam translations (not behaviour deltas):
//! - the TypeScript listing asked `ps -axo pid=,command=` and, when `ps` rejected, `pgrep -lf .`; the Rust monitor makes
//!   one call to its `ProcessLister` per poll and the port owns the fallback. A recorded poll is the `ps` entry, a
//!   rejected `ps` with a `pgrep` answer is one poll that answers the `pgrep` lines, and one with no `pgrep` answer is
//!   one failed poll;
//! - the TypeScript wrote `runs-for-me.json` and pushed `runsForMeChanged` from `recordPlaySession`; the Rust hands the
//!   session to its `PlaySessions` port, which the replay's recorder implements with the store's rule (an unset game
//!   that played 60 s becomes `auto`) and the same frame. The recorded `files.created` of that store file is held to the
//!   call.
//!
//! The deltas, each a plan wording or a TypeScript quirk the replay does not copy:
//! - a listing that ends after Stop, a supersede or the quit began is never read (the TypeScript went on to send
//!   `playing` and raise from an ended monitor). No recorded case holds that, so no recording changes;
//! - Stop sends the one terminal `done` and never `onStopped` (golden `stopped-by-stop-no-onstopped`); `cancel`, the
//!   supersede and `stopAll` send neither. The plan text said a Stop that cancels sends no `done`; the recording wins.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;
mod session_ports;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use common::{load_family, report, Case, FakeHome, Step};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::session::monitor::{
    monitor_phase, start_monitor, stop_all_monitors, stop_monitor, MonitorHandle, MonitorSpec,
};
use gamelib_steambridge::session::server_watch::ServerWatch;
use gamelib_steambridge::session::SessionCtx;
use serde_json::{json, Value};
use session_ports::{ScriptedAnswer, ScriptedLister, ScriptedServerWatch, Timeline};

const FAMILY: &str = "session_monitor";

/// The floor the test itself carries: the recorder's own case floor (`SESSION_MONITOR_FLOOR` in
/// `steamBridgeSessionMonitor.oracle.test.ts`), so lowering `MANIFEST.json` alone cannot weaken it.
const SESSION_MONITOR_FLOOR: usize = 45;

// STAGE CONSTANTS BEGIN: the only block that differs between the three tasks' commits (96.2-03 grew the replayed set
// task by task); the end state is what stands.

/// The cases this file replays: 31.
const REPLAYED: &[&str] = &[
    "all-exit-stops-once",
    "bridge-start-match-exit",
    "empty-listing-stays-starting",
    "install-outside-bottle-starts-nothing",
    "launcher-exit-with-a-failed-listing-counts-as-no-match",
    "launcher-exits-after-match-keeps-running",
    "launcher-exits-and-finds-the-game-matches",
    "launcher-exits-before-match-stops",
    "listing-read-fails",
    "long-session-records-runs-for-me",
    "no-match-backs-off-after-ten-minutes",
    "no-match-stays-starting",
    "non-macos-starts-nothing",
    "phase-probe-starting-and-running",
    "ps-falls-back-to-pgrep",
    "ps-unavailable-after-20-failures",
    "raise-on-first-match-only",
    "server-blip-under-4-ticks-ignored",
    "server-gone-callback-throws-and-the-loop-runs-on",
    "server-gone-confirmed-after-4-ticks",
    "server-lookup-gives-up-after-12-answers",
    "server-lookup-rejects-is-warned-and-retried",
    "server-lookup-retried-every-three-ticks",
    "server-pid-learned-once",
    "sibling-bottle-process-never-matches",
    "steam-client-binary-never-matches",
    "stop-all-silent",
    "stopped-by-stop-no-onstopped",
    "superseded-no-onstopped",
    "two-processes-one-exits-still-running",
    "windows-path-form-matches-case-insensitively",
];

/// The cases of the family that wait on a later plan, with the plan that replays each: 14.
const PENDING: &[(&str, &str)] = &[
    ("deadline-cancelled-by-first-match", "96.2-05"),
    ("deadline-cancelled-launch-error", "96.2-05"),
    ("deadline-cancelled-launcher-exited", "96.2-05"),
    ("deadline-fired-unknown-key-ignored", "96.2-05"),
    (
        "deadline-fires-after-onstopped-uses-the-armed-selection",
        "96.2-05",
    ),
    ("deadline-fires-and-stops-the-session", "96.2-05"),
    ("deadline-kill-fails-effects-go-on", "96.2-05"),
    ("deadline-monitor-unavailable-stands-down", "96.2-05"),
    ("deadline-superseded-by-a-new-arm", "96.2-05"),
    (
        "stop-bottle-stop-fails-still-stops-helper-and-monitor",
        "96.2-06",
    ),
    ("stop-bridge-session-foreign-bottle-refused", "96.2-06"),
    ("stop-bridge-session-own-bottle", "96.2-06"),
    ("stop-ends-a-pending-starting-monitor", "96.2-06"),
    ("stop-with-nothing-running-answers-false", "96.2-06"),
];

/// How many pending cases each plan takes: the launch deadline (96.2-05) and Stop (96.2-06).
const PENDING_BY_PLAN: [(&str, usize); 2] = [("96.2-05", 9), ("96.2-06", 5)];

/// Every op the replayed cases record, with the number of steps recorded for it.
const OPS: [(&str, usize); 6] = [
    ("start", 33),
    ("tick", 80),
    ("launcherExited", 4),
    ("phase", 13),
    ("stop", 2),
    ("stopAll", 1),
];

/// The steps replayed: all of the replayed cases' steps.
const STEPS_REPLAYED: usize = 133;

// STAGE CONSTANTS END

/// The monitor ops across the whole family, pending cases included: `start` 33, `tick` 86, `launcherExited` 6, `phase`
/// 13, `stop` 7 (five of them the Stop cases'), `stopAll` 1. The deadline rig's own ops (`holdRecord`, `select`, `arm`,
/// `startMonitor`, `fire`, `cancel`, `bind`) are 96.2-05's and are not counted here.
const FAMILY_OPS: [(&str, usize); 6] = [
    ("start", 33),
    ("tick", 86),
    ("launcherExited", 6),
    ("phase", 13),
    ("stop", 7),
    ("stopAll", 1),
];

/// One cadence of the monitor, the TypeScript rig's `SESSION_TICK_MS`.
const TICK_MS: u64 = 1500;

/// The app of the family's cases (`SESSION_APP`).
const SESSION_APP: &str = "206060";

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

/// What one case's replay is made of.
struct Rig {
    home: FakeHome,
    ctx: Arc<SessionCtx>,
    timeline: Arc<Timeline>,
    lister: Arc<ScriptedLister>,
    /// The handle of every app's newest `start` that started a monitor.
    handles: HashMap<String, MonitorHandle>,
    /// The newest `start`'s handle: what `launcherExited` calls (`None` when that start started nothing).
    newest: Option<MonitorHandle>,
    /// The apps the case has touched (the snapshot's keys).
    apps: BTreeSet<String>,
    /// What the rig's server watch answers, read from the recording's own `findServerPid` calls, in order.
    server_answers: Vec<ScriptedAnswer>,
    /// The rig's `onServerGone` threw (the recording logged "onServerGone callback threw").
    throws_on_gone: bool,
}

/// The lookups the recorded rig's server watch answered, in order (`result.callbacks`), and whether its gone action
/// threw (a recorded log line). The recording is the script: the replay then holds the monitor to WHEN it asked and
/// what it did with the answers.
fn server_script(case: &Case) -> (Vec<ScriptedAnswer>, bool) {
    let mut answers = Vec::new();
    let mut throws = false;
    for step in case.steps() {
        for callback in step.result()["callbacks"].as_array().into_iter().flatten() {
            if callback["kind"] != "findServerPid" {
                continue;
            }
            let detail = &callback["detail"];
            answers.push(match detail["rejects"].as_str() {
                Some(text) => ScriptedAnswer::Rejects(text.to_string()),
                None => ScriptedAnswer::Pid(detail["answer"].as_str().map(str::to_string)),
            });
        }
        for log in step.result()["logs"].as_array().into_iter().flatten() {
            throws |= log["message"]
                .as_str()
                .is_some_and(|m| m.contains("onServerGone callback threw"));
        }
    }
    (answers, throws)
}

impl Rig {
    fn new(case: &Case) -> Rig {
        let home = FakeHome::for_case(case);
        let timeline = Timeline::new();
        let lister = ScriptedLister::new();
        let ctx = SessionCtx::new(Shutdown::new())
            .with_platform(case.platform())
            .with_frontend(timeline.clone())
            .with_raiser(timeline.clone())
            .with_plays(timeline.clone())
            .with_lister(lister.clone())
            .with_task_handle(tokio::runtime::Handle::current());
        let (server_answers, throws_on_gone) = server_script(case);
        Rig {
            home,
            ctx: Arc::new(ctx),
            timeline,
            lister,
            handles: HashMap::new(),
            newest: None,
            apps: BTreeSet::from([SESSION_APP.to_string()]),
            server_answers,
            throws_on_gone,
        }
    }
}

/// Lets the monitor's tasks run: a few yields, no clock move.
async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

/// Moves the clock `ms` and lets the tasks run.
async fn tick(ms: u64) {
    tokio::time::advance(std::time::Duration::from_millis(ms)).await;
    settle().await;
}

/// Scripts one recorded poll: `{ ps: [lines] }`, or `{ psFails, pgrep? }` (the `pgrep` fallback's lines, or a failure).
fn script_poll(rig: &Rig, entry: &Value) -> Result<(), String> {
    let lines = |v: &Value| -> Option<String> {
        let lines = v.as_array()?;
        Some(
            lines
                .iter()
                .filter_map(Value::as_str)
                .map(|l| rig.home.expand_text(l))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    if let Some(text) = lines(&entry["ps"]) {
        rig.lister.push_text(text);
    } else if entry.get("psFails").is_some() {
        match lines(&entry["pgrep"]) {
            Some(text) => rig.lister.push_text(text),
            None => rig.lister.push_failure(),
        }
    } else {
        return Err(format!(
            "a recorded poll this replay does not know: {entry}"
        ));
    }
    Ok(())
}

/// One step: drives the Rust monitor as the recorded step drove the TypeScript one, then answers every difference.
async fn replay_step(case: &str, index: usize, step: &Step, rig: &mut Rig) -> Vec<String> {
    let at = format!("{case} step {index} ({})", step.op());
    let mut found: Vec<String> = Vec::new();
    let input = step.input();
    let mut started: Option<bool> = None;
    let mut had_handle: Option<bool> = None;

    match step.op() {
        "start" => {
            let app_id = input["appId"].as_str().unwrap_or_default().to_string();
            rig.apps.insert(app_id.clone());
            let begun = rig.ctx.registry.begin(
                &rig.ctx.shutdown,
                &app_id,
                &format!("GameLibSteamBridge-{app_id}"),
                BottleFacts::default(),
            );
            let events = rig.timeline.begin_session();
            let server_watch: Option<Arc<dyn ServerWatch>> =
                (input["hasServerWatch"] == json!(true)).then(|| {
                    ScriptedServerWatch::new(
                        rig.timeline.clone(),
                        rig.server_answers.clone(),
                        rig.throws_on_gone,
                    ) as Arc<dyn ServerWatch>
                });
            let spec = MonitorSpec {
                app_id: app_id.clone(),
                generation: begun.generation,
                install_path: rig
                    .home
                    .expand_text(input["installPath"].as_str().unwrap_or_default())
                    .into(),
                bottle_dir: rig
                    .home
                    .expand_text(input["bottleDir"].as_str().unwrap_or_default())
                    .into(),
                server_watch,
            };
            let handle = start_monitor(&rig.ctx, spec, events);
            started = Some(handle.is_some());
            rig.newest = handle.clone();
            match handle {
                Some(handle) => {
                    rig.handles.insert(app_id, handle);
                }
                None => {
                    rig.handles.remove(&app_id);
                }
            }
            settle().await;
        }
        "tick" => {
            let ms = input["ms"].as_u64().unwrap_or(TICK_MS);
            let listings = input["listings"].as_array().cloned().unwrap_or_default();
            if listings.is_empty() {
                tick(ms).await;
            }
            for entry in &listings {
                if let Err(e) = script_poll(rig, entry) {
                    found.push(format!("{at}: {e}"));
                }
                tick(ms).await;
            }
        }
        "launcherExited" => {
            if let Some(entry) = input.get("listing").filter(|v| !v.is_null()) {
                if let Err(e) = script_poll(rig, entry) {
                    found.push(format!("{at}: {e}"));
                }
            }
            had_handle = Some(rig.newest.is_some());
            if let Some(handle) = &rig.newest {
                handle.launcher_exited();
            }
            settle().await;
        }
        "stop" => {
            let app_id = input["appId"].as_str().unwrap_or(SESSION_APP);
            stop_monitor(&rig.ctx, app_id);
            settle().await;
        }
        "stopAll" => {
            stop_all_monitors(&rig.ctx);
            settle().await;
        }
        "phase" => {
            rig.apps
                .insert(input["appId"].as_str().unwrap_or(SESSION_APP).to_string());
        }
        other => found.push(format!("{at}: an op this replay does not know: {other}")),
    }

    let recorded = step.result();
    if let Some(started) = started {
        if recorded["started"] != json!(started) {
            found.push(format!(
                "{at}: started {started}, the recording holds {}",
                recorded["started"]
            ));
        }
    }
    if let Some(had) = had_handle {
        if recorded["hadHandle"] != json!(had) {
            found.push(format!(
                "{at}: hadHandle {had}, the recording holds {}",
                recorded["hadHandle"]
            ));
        }
    }

    // Polls: one `ps` entry per poll the monitor made, nothing left queued, nothing unscripted.
    let polls = recorded["listing"]
        .as_array()
        .map(|entries| entries.iter().filter(|e| e["command"] == "ps").count())
        .unwrap_or(0);
    let made = rig.lister.take_calls();
    if made != polls {
        found.push(format!(
            "{at}: the monitor made {made} poll(s), the recording holds {polls}"
        ));
    }
    if rig.lister.pending() > 0 {
        found.push(format!(
            "{at}: {} scripted listing(s) were never polled",
            rig.lister.pending()
        ));
    }
    if rig.lister.take_unscripted() > 0 {
        found.push(format!("{at}: a poll the case did not script"));
    }

    // The monitors' snapshot.
    let mut monitors = serde_json::Map::new();
    for app in &rig.apps {
        let phase = monitor_phase(&rig.ctx, app).map(|p| p.as_str());
        monitors.insert(
            app.clone(),
            json!({ "phase": phase, "kind": phase.map(|_| "bridge") }),
        );
    }
    if recorded["monitors"] != Value::Object(monitors.clone()) {
        found.push(format!(
            "{at}: monitors {}, the recording holds {}",
            Value::Object(monitors),
            recorded["monitors"]
        ));
    }

    // The ordered timeline.
    let observed = rig.timeline.take();
    let recorded_callbacks = recorded["callbacks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if observed != recorded_callbacks {
        found.push(format!(
            "{at}: the monitor did {}, the recording holds {}",
            Value::Array(observed),
            Value::Array(recorded_callbacks.clone())
        ));
    }

    // The recorded store write is the play-session record.
    let plays = rig.timeline.take_plays();
    let wrote_store = step.files_created().iter().any(|f| {
        f.as_str()
            .is_some_and(|f| f.ends_with("store/runs-for-me.json"))
    });
    if wrote_store != !plays.is_empty() {
        found.push(format!(
            "{at}: the recording {} the runs-for-me store, the monitor handed over {} session(s)",
            if wrote_store {
                "wrote"
            } else {
                "did not write"
            },
            plays.len()
        ));
    }

    // Everything else a step can record is empty for this family, and so is the Rust.
    for (name, held) in [
        ("rust", step.rust().len()),
        ("emits", step.emits().len()),
        ("bus", step.bus().len()),
        ("opens", step.opens().len()),
        ("spawns", step.spawns().len()),
        ("files.removed", step.files_removed().len()),
    ] {
        if held != 0 {
            found.push(format!("{at}: the recording holds {held} `{name}` entries"));
        }
    }
    if !rig.timeline.take_bus().is_empty() {
        found.push(format!("{at}: the monitor sent an app-runtime bus event"));
    }

    let now = rig.timeline.at_ms();
    if step.at_ms() != now {
        found.push(format!(
            "{at}: virtual time {now} ms, the recording holds {}",
            step.at_ms()
        ));
    }
    found
}

/// Replays one case on its own paused current-thread runtime. `Ok` carries the ops replayed.
fn replay_case(case: &Case) -> Result<Vec<String>, Vec<String>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("build the paused runtime");
    runtime.block_on(async {
        let mut rig = Rig::new(case);
        let mut ops = Vec::new();
        let mut found = Vec::new();
        for (index, step) in case.steps().iter().enumerate() {
            found.extend(replay_step(&case.id, index, step, &mut rig).await);
            ops.push(step.op().to_string());
        }
        // Nothing the monitor left running speaks into the next case.
        stop_all_monitors(&rig.ctx);
        if found.is_empty() {
            Ok(ops)
        } else {
            Err(found)
        }
    })
}

#[test]
fn the_monitor_cases_are_the_replayed_set_and_every_other_case_is_pending_by_plan() {
    let (cases, manifest) = load_family(FAMILY).expect("the session_monitor family loads");
    assert!(
        cases.len() >= SESSION_MONITOR_FLOOR && manifest.floor >= SESSION_MONITOR_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {SESSION_MONITOR_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    let replayed: BTreeSet<String> = REPLAYED.iter().map(|n| id_of(n)).collect();
    let pending: BTreeSet<String> = PENDING.iter().map(|(n, _)| id_of(n)).collect();

    assert_eq!(
        replayed.len(),
        REPLAYED.len(),
        "REPLAYED names distinct cases"
    );
    assert_eq!(pending.len(), PENDING.len(), "PENDING names distinct cases");
    assert!(
        replayed.is_disjoint(&pending),
        "a case is replayed or pending, never both"
    );
    let neither: Vec<&String> = ids
        .iter()
        .filter(|id| !replayed.contains(*id) && !pending.contains(*id))
        .collect();
    assert!(
        neither.is_empty(),
        "recorded case(s) in neither REPLAYED nor PENDING: {neither:?}"
    );
    let unrecorded: Vec<&String> = replayed
        .union(&pending)
        .filter(|id| !ids.contains(*id))
        .collect();
    assert!(
        unrecorded.is_empty(),
        "listed case(s) the family does not record: {unrecorded:?}"
    );
    assert_eq!(
        ids.len(),
        replayed.len() + pending.len(),
        "the family is exactly the replayed and the pending cases"
    );

    // The recording did not grow or shrink: the monitor ops of every case, the pending ones too.
    let mut family_ops: BTreeMap<String, usize> = BTreeMap::new();
    for case in &cases {
        for step in case.steps() {
            *family_ops.entry(step.op().to_string()).or_default() += 1;
        }
    }
    for (op, count) in FAMILY_OPS {
        assert_eq!(
            family_ops.get(op).copied().unwrap_or(0),
            count,
            "steps recorded for {op} across the family"
        );
    }

    // The waiting plans are the ones the monitor hands over to.
    let mut by_plan: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, plan) in PENDING {
        *by_plan.entry(plan).or_default() += 1;
    }
    assert_eq!(by_plan, BTreeMap::from(PENDING_BY_PLAN));
}

#[test]
fn the_session_monitor_goldens_replay_through_the_rust_monitor() {
    let (cases, manifest) = load_family(FAMILY).expect("the session_monitor family loads");
    let replayed: BTreeSet<String> = REPLAYED.iter().map(|n| id_of(n)).collect();

    let mut per_op: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures: Vec<String> = Vec::new();
    let mut cases_replayed = 0;
    let mut steps = 0;
    for case in cases.iter().filter(|c| replayed.contains(&c.id)) {
        cases_replayed += 1;
        match replay_case(case) {
            Ok(ops) => {
                steps += ops.len();
                for op in ops {
                    *per_op.entry(op).or_default() += 1;
                }
            }
            Err(found) => failures.extend(found),
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    assert_eq!(
        cases_replayed,
        REPLAYED.len(),
        "every listed case was found"
    );
    for (op, count) in OPS {
        assert_eq!(
            per_op.get(op).copied().unwrap_or(0),
            count,
            "steps recorded for {op}"
        );
    }
    assert_eq!(
        per_op.values().sum::<usize>(),
        steps,
        "every recorded op is one the replay knows"
    );
    assert_eq!(steps, STEPS_REPLAYED, "replayed steps");
    report(FAMILY, cases_replayed, manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {cases_replayed} of {} cases ({steps} steps), {} pending by plan",
        cases.len(),
        PENDING.len()
    ));
}

/// The replay can fail: one step of a case, with its recording tampered with, is reported naming the case.
fn tampered(name: &str, edit: impl FnOnce(&mut Value)) -> Vec<String> {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let id = id_of(name);
    let mut case = cases
        .into_iter()
        .find(|c| c.id == id)
        .expect("the case is recorded");
    edit(&mut case.value);
    replay_case(&case).expect_err("a tampered recording must fail the replay")
}

#[test]
fn a_tampered_callback_listing_or_phase_fails_the_replay_naming_the_case() {
    const TRACER: &str = "bridge-start-match-exit";
    // A frame the monitor never sends.
    let frame = tampered(TRACER, |v| {
        v["steps"][2]["result"]["callbacks"][1]["detail"]["args"][0]["status"] = json!("done");
    });
    assert!(
        frame.iter().all(|m| m.contains(&id_of(TRACER))),
        "{frame:?}"
    );
    assert!(
        frame.iter().any(|m| m.contains("the monitor did")),
        "{frame:?}"
    );
    // A time the monitor does not reach.
    let time = tampered(TRACER, |v| {
        v["steps"][2]["result"]["callbacks"][0]["atMs"] = json!(3001);
    });
    assert!(
        time.iter().any(|m| m.contains("the monitor did")),
        "{time:?}"
    );
    // A phase the monitor is not in.
    let phase = tampered(TRACER, |v| {
        v["steps"][2]["result"]["monitors"][SESSION_APP]["phase"] = json!("starting");
    });
    assert!(phase.iter().any(|m| m.contains("monitors")), "{phase:?}");
    // A poll the monitor does not make, and one it makes that is not recorded.
    let extra = tampered(TRACER, |v| {
        v["steps"][1]["result"]["listing"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "command": "ps", "args": [], "outcome": "answered 0 lines" }));
    });
    assert!(extra.iter().any(|m| m.contains("poll(s)")), "{extra:?}");
    let missing = tampered(TRACER, |v| {
        v["steps"][1]["result"]["listing"] = json!([]);
    });
    assert!(missing.iter().any(|m| m.contains("poll(s)")), "{missing:?}");
    // The step time.
    let at = tampered(TRACER, |v| v["steps"][1]["atMs"] = json!(1501));
    assert!(at.iter().any(|m| m.contains("virtual time")), "{at:?}");
}

#[test]
fn a_recorded_runs_for_me_write_is_held_to_the_play_session_the_monitor_hands_over() {
    const LONG: &str = "long-session-records-runs-for-me";
    let dropped = tampered(LONG, |v| {
        v["steps"][3]["files"]["created"] = json!([]);
    });
    assert!(
        dropped.iter().any(|m| m.contains("runs-for-me store")),
        "{dropped:?}"
    );
    // A short session writes nothing: claiming a write on the tracer is a difference too.
    let invented = tampered("bridge-start-match-exit", |v| {
        v["steps"][5]["files"]["created"] =
            json!(["<HOME>/Library/Application Support/GameLib/store/runs-for-me.json"]);
    });
    assert!(
        invented.iter().any(|m| m.contains("runs-for-me store")),
        "{invented:?}"
    );
}

#[test]
fn a_tampered_server_watch_call_fails_the_replay_naming_the_case() {
    const GONE: &str = "server-gone-confirmed-after-4-ticks";
    // The gone action one tick early, and a lookup answer that names another pid (so the debounce never completes).
    let early = tampered(GONE, |v| {
        v["steps"][2]["result"]["callbacks"][0]["atMs"] = json!(7500);
    });
    assert!(early.iter().all(|m| m.contains(&id_of(GONE))), "{early:?}");
    assert!(
        early.iter().any(|m| m.contains("the monitor did")),
        "{early:?}"
    );
    let other = tampered(GONE, |v| {
        v["steps"][1]["result"]["callbacks"][3]["detail"]["answer"] = json!("3001");
    });
    assert!(
        other.iter().any(|m| m.contains("the monitor did")),
        "{other:?}"
    );
}
