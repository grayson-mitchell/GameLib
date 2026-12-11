//! The bottled_launch family (96.3-01) replayed through the Rust bottled Play (`bottled::launch::play_with`, 96.3-02), held
//! to the TypeScript goldens `steamBridgeBottledLaunch.oracle.test.ts` recorded from `dispatchToBottledSteam` (the
//! `launch` verb) over a seeded `GameLibSteam` bottle.
//!
//! **What is replayed (96.3-02: the tracer).** One case: `launch-plays-and-ends` ([`REPLAYED`]), a Play, the monitor's
//! polls, the first match and the game's exit. Every other recorded case is named in [`NOT_YET`] with the plan that
//! replays it (96.3-04: the raise loop, the refusals and the failure arms), so no case is skipped silently: the replay
//! fails when a recorded case is in neither list, when a listed case is not recorded, when a case is in both, and when
//! the steps replayed are not the steps recorded for [`REPLAYED`] ([`STEPS_TOTAL`], [`STEPS_REPLAYED`]).
//! [`DELTAS`] names the cases whose replay differs from the recording and `bottled_launch/deltas.json` records why;
//! none differs.
//!
//! **How a step is held.** The unit is the recorded STEP, on a current-thread tokio runtime with a paused clock. A `play`
//! step calls the Rust Play; a `tick` pushes each scripted listing and moves the clock `input.ms`, `input.times` times,
//! letting the monitor's tasks run, as the TypeScript rig moved the profile's fake clock. A step is held to:
//! - the Play's answer (`done` is `Ok(true)`);
//! - the ordered timeline of `frame` (`gameStatusUpdate`), `wine` (the spawn: command parts, `wait`, `protonVerb`,
//!   `skipPrefixCheckIKnowWhatImDoing`, the start folder and the composed settings) and `raise` events, each with its
//!   virtual time: the `launching` frame precedes the spawn (Pitfall 6), `playing` and the first-match raise land at the
//!   second poll and `done` at the exit poll;
//! - the monitor's phase after the step, and the step's own `atMs`;
//! - the number of polls: the `ps` entries of the step's events, one per poll the monitor made, and no scripted listing
//!   left unpolled and none polled that the case did not script.
//!
//! **Seam translations (not behaviour deltas).**
//! - The TypeScript spawned `ps -axo pid=,command=` once per poll and recorded a `ps` event; the Rust monitor makes one
//!   call to its `ProcessLister` port per poll. The `ps` events are held as a poll count.
//! - `osascript` and `hide` events come from the TypeScript's own window raise loop (`raiseBottledGameWindow`), which is
//!   96.3-04's: [`RAISE_LOOP_NOT_YET`] filters them out, and 96.3-04 deletes the filter and the [`NOT_YET`] list.
//! - The recorded `bottleStore` carries `provisioned: true`, written by the TypeScript's lazy self-heal on its first
//!   ready check. The Rust Play writes no flag on a read (Pitfall 2), so that key is not held; the row's `bottleName` and
//!   `wineCrossoverBottle` are, and they must not change.
//! - Logs (`result.logs`) are not compared: every TypeScript line carries a TypeScript function name and a path; the Rust
//!   names an appId and a word and never a path (T-28-04).
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod bottled_ports;
mod common;
mod session_ports;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};

use bottled_ports::{Global, Library, NoCrossover, Row};
use common::{load_family, report, Case, FakeHome, Step};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottled::launch::play_with;
use gamelib_steambridge::bottled::BottleConfig;
use gamelib_steambridge::bottled::BottledCtx;
use gamelib_steambridge::session::monitor::{monitor_phase, stop_all_monitors};
use gamelib_steambridge::session::ports::{
    PlaySessions, RaiseTarget, WindowRaiser, WineChild, WineExit, WineLaunch, WineLaunchSpec,
};
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};
use session_ports::ScriptedLister;
use tokio::time::Instant;

const FAMILY: &str = "bottled_launch";

/// The floor the test itself carries: the recorder's own case floor, so lowering `MANIFEST.json` alone cannot weaken it.
const BOTTLED_LAUNCH_FLOOR: usize = 9;

/// The cases this file replays.
const REPLAYED: &[&str] = &["launch-plays-and-ends"];

/// The recorded cases no replay holds yet, each with the plan that replays it. 96.3-04 deletes this list.
const NOT_YET: &[(&str, &str)] = &[
    ("bottle-not-ready-refused", "96.3-04"),
    ("custom-bottle-name", "96.3-04"),
    ("installer-raise-script", "96.3-04"),
    ("no-install-path-launches-without-monitor", "96.3-04"),
    ("non-numeric-appid-refused", "96.3-04"),
    ("raise-hits-then-reraises", "96.3-04"),
    ("raise-misses-and-hides", "96.3-04"),
    ("wine-command-rejects-stops-monitor", "96.3-04"),
];

/// The recorded event kinds that belong to the TypeScript's window raise loop (96.3-04's). 96.3-04 deletes this.
const RAISE_LOOP_NOT_YET: [&str; 2] = ["osascript", "hide"];

/// The steps the recording holds for [`REPLAYED`]: one `play` and five `tick`s.
const STEPS_TOTAL: usize = 6;

/// The steps replayed: every one.
const STEPS_REPLAYED: usize = 6;

/// The cases replayed as a documented delta from the recording (`bottled_launch/deltas.json`): none.
const DELTAS: [&str; 0] = [];

/// One cadence of the monitor.
const TICK_MS: u64 = 1500;

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The one ordered record of what a Play did: the frames, the spawn and the raise, with virtual time.
struct Timeline {
    t0: Instant,
    events: Mutex<Vec<Value>>,
    bus: Mutex<Vec<Value>>,
}

impl Timeline {
    fn new() -> Arc<Timeline> {
        Arc::new(Timeline {
            t0: Instant::now(),
            events: Mutex::new(Vec::new()),
            bus: Mutex::new(Vec::new()),
        })
    }

    fn at_ms(&self) -> u64 {
        u64::try_from(self.t0.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn add(&self, kind: &str, detail: Value) {
        locked(&self.events).push(json!({ "atMs": self.at_ms(), "kind": kind, "detail": detail }));
    }

    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.events))
    }
}

impl Frontend for Timeline {
    fn emit(&self, channel: &str, payload: Value) {
        let args = if payload.is_array() {
            payload
        } else {
            json!([payload])
        };
        self.add("frame", json!({ "channel": channel, "args": args }));
    }

    fn bus(&self, event: &str, payload: Value) {
        locked(&self.bus).push(json!({ "event": event, "payload": payload }));
    }
}

impl WindowRaiser for Timeline {
    fn raise(&self, _app_id: &str, target: &RaiseTarget) {
        self.add(
            "raise",
            json!({
                "context": target.context,
                "pids": target.pids,
                "processNames": target.process_names,
            }),
        );
    }
}

impl PlaySessions for Timeline {
    fn record(&self, app_id: &str, duration_ms: u64) {
        self.add(
            "play-session",
            json!({ "appId": app_id, "durationMs": duration_ms }),
        );
    }
}

impl WineLaunch for Timeline {
    fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
        let wine = &spec.settings.wine_version;
        self.add(
            "wine",
            json!({
                "commandParts": spec.command_parts,
                "wait": spec.wait,
                "protonVerb": spec.proton_verb,
                "skipPrefixCheckIKnowWhatImDoing": spec.skip_prefix_check,
                "startFolder": if spec.start_folder.is_empty() { Value::Null } else { json!(spec.start_folder) },
                "gameSettings": {
                    "wineVersion": serde_json::to_value(wine).unwrap_or(Value::Null),
                    "winePrefix": spec.settings.wine_prefix,
                    "enableEsync": spec.settings.enable_esync,
                    "showFps": spec.settings.show_fps,
                    "wineCrossoverBottle": spec.settings.wine_crossover_bottle,
                },
            }),
        );
        // The launcher never ends by itself: the monitor owns the game's lifetime.
        let exit: gamelib_core::process::BoxFuture<WineExit> = Box::pin(std::future::pending());
        Ok(WineChild { exit })
    }
}

/// What one case's replay is made of.
struct Rig {
    home: FakeHome,
    session: Arc<SessionCtx>,
    bottled: BottledCtx,
    row: Arc<Row>,
    timeline: Arc<Timeline>,
    lister: Arc<ScriptedLister>,
}

impl Rig {
    fn new(case: &Case) -> Rig {
        let home = FakeHome::for_case(case);
        let timeline = Timeline::new();
        let lister = ScriptedLister::new();
        let shutdown = Shutdown::new();
        let session = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_platform(case.platform())
                .with_frontend(timeline.clone())
                .with_raiser(timeline.clone())
                .with_plays(timeline.clone())
                .with_wine(timeline.clone())
                .with_lister(lister.clone())
                .with_user_home(home.path().to_path_buf())
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        let row = Row::new(
            case.seed_stores()
                .get("steam_bottle_config")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .map(|(k, v)| (k.clone(), home.expand(v)))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
        );
        let install_path = case
            .seed_library()
            .and_then(|l| l["install"]["install_path"].as_str())
            .map(|p| home.expand_text(p));
        let bottled = BottledCtx::new(shutdown, home.path().to_path_buf())
            .with_config(row.clone())
            .with_library(Arc::new(Library(install_path)))
            .with_global(Arc::new(Global(
                home.expand(case.seed_config().unwrap_or(&Value::Null)),
            )))
            .with_crossover(Arc::new(NoCrossover));
        Rig {
            home,
            session,
            bottled,
            row,
            timeline,
            lister,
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

/// The recorded events of a step, less the kinds this replay translates ([`RAISE_LOOP_NOT_YET`] and the `ps` polls).
fn recorded_events(step: &Step) -> Vec<Value> {
    step.result()["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| {
            let kind = e["kind"].as_str().unwrap_or_default();
            kind != "ps" && !RAISE_LOOP_NOT_YET.contains(&kind)
        })
        .cloned()
        .collect()
}

/// How many polls the step recorded: its `ps` events.
fn recorded_polls(step: &Step) -> usize {
    step.result()["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"] == "ps")
        .count()
}

/// Scripts one recorded poll: `{ ps: [lines] }`.
fn script_poll(rig: &Rig, entry: &Value) -> Result<(), String> {
    let lines = entry["ps"]
        .as_array()
        .ok_or_else(|| format!("a recorded poll this replay does not know: {entry}"))?;
    let text = lines
        .iter()
        .filter_map(Value::as_str)
        .map(|l| rig.home.expand_text(l))
        .collect::<Vec<_>>()
        .join("\n");
    rig.lister.push_text(text);
    Ok(())
}

/// One step: drives the Rust Play and monitor as the recorded step drove the TypeScript, then answers every difference.
async fn replay_step(case: &str, index: usize, step: &Step, rig: &mut Rig) -> Vec<String> {
    let at = format!("{case} step {index} ({})", step.op());
    let mut found: Vec<String> = Vec::new();
    let input = step.input();
    let app_id = "200510";
    rig.timeline.take();
    rig.lister.take_calls();
    rig.lister.take_unscripted();

    match step.op() {
        "play" => {
            let app = input["appId"].as_str().unwrap_or_default();
            let answered = play_with(&rig.session, &rig.bottled, app);
            let recorded = step.result()["answer"]["status"].as_str();
            match (answered, recorded) {
                (Ok(true), Some("done")) => {}
                (answered, recorded) => found.push(format!(
                    "{at}: the Play answered {answered:?}, the recording holds {recorded:?}"
                )),
            }
            settle().await;
        }
        "tick" => {
            let ms = input["ms"].as_u64().unwrap_or(TICK_MS);
            let times = input["times"].as_u64().unwrap_or(1);
            for poll in input["ps"].as_array().into_iter().flatten() {
                if let Err(e) = script_poll(rig, poll) {
                    found.push(format!("{at}: {e}"));
                }
            }
            for _ in 0..times {
                tick(ms).await;
            }
        }
        other => found.push(format!("{at}: an op this replay does not know: {other}")),
    }

    // The ordered timeline, member for member.
    let recorded = recorded_events(step);
    let mine: Vec<Value> = rig
        .timeline
        .take()
        .into_iter()
        .map(|e| rig.home.normalise(&e))
        .collect();
    if mine != recorded {
        found.push(format!(
            "{at}: the Rust did {} where the recording holds {}",
            Value::Array(mine),
            Value::Array(recorded)
        ));
    }

    // The polls: one per recorded `ps` event, none unscripted, none left over.
    let polls = rig.lister.take_calls();
    if polls != recorded_polls(step) {
        found.push(format!(
            "{at}: the monitor polled {polls} time(s), the recording holds {}",
            recorded_polls(step)
        ));
    }
    if rig.lister.take_unscripted() != 0 || rig.lister.pending() != 0 {
        found.push(format!(
            "{at}: a scripted listing was left or an unscripted one polled"
        ));
    }

    // The monitor's phase and the row the Play must not have changed.
    let phase = monitor_phase(&rig.session, app_id).map(|p| p.as_str());
    if phase != step.result()["monitor"].as_str() {
        found.push(format!(
            "{at}: the monitor is {phase:?}, the recording holds {}",
            step.result()["monitor"]
        ));
    }
    let store = &step.result()["bottleStore"];
    for key in ["bottleName", "wineCrossoverBottle"] {
        let held = rig.row.get(key).unwrap_or(Value::Null);
        if held != store[key] {
            found.push(format!(
                "{at}: the Steam bottle row's {key} is {held}, the recording holds {}",
                store[key]
            ));
        }
    }
    if !locked(&rig.timeline.bus).is_empty() {
        found.push(format!("{at}: an app-runtime bus event was sent"));
    }
    if rig.timeline.at_ms() != step.at_ms() {
        found.push(format!(
            "{at}: the step ended at {} ms, the recording holds {}",
            rig.timeline.at_ms(),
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
        stop_all_monitors(&rig.session);
        if found.is_empty() {
            Ok(ops)
        } else {
            Err(found)
        }
    })
}

#[test]
fn every_recorded_case_is_replayed_or_named_as_not_yet_with_its_plan() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_launch family loads");
    assert!(
        cases.len() >= BOTTLED_LAUNCH_FLOOR && manifest.floor >= BOTTLED_LAUNCH_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {BOTTLED_LAUNCH_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    let replayed: BTreeSet<String> = REPLAYED.iter().map(|n| id_of(n)).collect();
    let not_yet: BTreeSet<String> = NOT_YET.iter().map(|(n, _)| id_of(n)).collect();

    assert_eq!(
        replayed.len(),
        REPLAYED.len(),
        "REPLAYED names distinct cases"
    );
    assert_eq!(not_yet.len(), NOT_YET.len(), "NOT_YET names distinct cases");
    assert!(
        replayed.is_disjoint(&not_yet),
        "a case is replayed or not yet, never both"
    );
    for (name, plan) in NOT_YET {
        assert_eq!(*plan, "96.3-04", "{name}: the plan that replays it");
    }
    let listed: BTreeSet<String> = replayed.union(&not_yet).cloned().collect();
    let unlisted: Vec<&String> = ids.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "recorded case(s) in neither REPLAYED nor NOT_YET: {unlisted:?}"
    );
    let unrecorded: Vec<&String> = listed.difference(&ids).collect();
    assert!(
        unrecorded.is_empty(),
        "listed case(s) the family does not record: {unrecorded:?}"
    );

    // The recording did not grow or shrink: the steps of the replayed cases.
    let steps: usize = cases
        .iter()
        .filter(|c| replayed.contains(&c.id))
        .map(|c| c.steps().len())
        .sum();
    assert_eq!(steps, STEPS_TOTAL, "the replayed cases' recorded steps");
}

#[test]
fn the_bottled_launch_goldens_replay_through_the_rust_play() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_launch family loads");
    let replayed: BTreeSet<String> = REPLAYED.iter().map(|n| id_of(n)).collect();
    // A case is replayed as a documented delta only when a step is treated differently from its recording: none is.
    let deltas: Vec<&str> = Vec::new();

    let mut failures: Vec<String> = Vec::new();
    let mut cases_replayed = 0;
    let mut steps = 0;
    for case in cases.iter().filter(|c| replayed.contains(&c.id)) {
        cases_replayed += 1;
        match replay_case(case) {
            Ok(ops) => steps += ops.len(),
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
    assert_eq!(deltas, DELTAS, "the delta is exactly the documented cases");
    assert_eq!(steps, STEPS_REPLAYED, "replayed steps");
    assert_eq!(
        steps, STEPS_TOTAL,
        "every recorded step of a replayed case replays: none is skipped"
    );
    report(FAMILY, cases_replayed, manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {cases_replayed} of {} cases ({steps} steps); {} not yet (96.3-04)",
        cases.len(),
        NOT_YET.len()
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
fn a_tampered_frame_spawn_time_or_phase_fails_the_replay_naming_the_case() {
    const TRACER: &str = "launch-plays-and-ends";
    // A frame the Play never sends.
    let frame = tampered(TRACER, |v| {
        v["steps"][0]["result"]["events"][0]["detail"]["args"][0]["status"] = json!("playing");
    });
    assert!(
        frame.iter().all(|m| m.contains(&id_of(TRACER))),
        "{frame:?}"
    );
    assert!(
        frame.iter().any(|m| m.contains("the Rust did")),
        "{frame:?}"
    );
    // The Steam launch argument the Play never builds.
    let spawn = tampered(TRACER, |v| {
        v["steps"][0]["result"]["events"][1]["detail"]["commandParts"][2] = json!("-login");
    });
    assert!(spawn.iter().any(|m| m.contains("-login")), "{spawn:?}");
    // The order: the spawn recorded before the `launching` frame (Pitfall 6).
    let order = tampered(TRACER, |v| {
        v["steps"][0]["result"]["events"]
            .as_array_mut()
            .expect("the events")
            .swap(0, 1);
    });
    assert!(
        order.iter().any(|m| m.contains("the Rust did")),
        "{order:?}"
    );
    // A time the monitor does not reach.
    let time = tampered(TRACER, |v| {
        v["steps"][2]["result"]["events"][2]["atMs"] = json!(3001);
    });
    assert!(time.iter().any(|m| m.contains("the Rust did")), "{time:?}");
    // A phase the monitor is not in.
    let phase = tampered(TRACER, |v| {
        v["steps"][1]["result"]["monitor"] = json!("running");
    });
    assert!(
        phase.iter().any(|m| m.contains("the monitor is")),
        "{phase:?}"
    );
    // A poll the monitor never makes.
    let polls = tampered(TRACER, |v| {
        v["steps"][5]["result"]["events"] = json!([{
            "atMs": 7500, "kind": "ps",
            "detail": { "command": "ps", "args": ["-axo", "pid=,command="], "outcome": "answered 0 lines" }
        }]);
    });
    assert!(polls.iter().any(|m| m.contains("polled")), "{polls:?}");
}

/// A recorded case in neither list fails the file's own completeness check: simulated against the lists.
#[test]
fn a_recorded_case_in_neither_list_is_not_silently_skipped() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let listed: BTreeSet<String> = REPLAYED
        .iter()
        .map(|n| id_of(n))
        .chain(NOT_YET.iter().map(|(n, _)| id_of(n)))
        .collect();
    for case in &cases {
        assert!(listed.contains(&case.id), "{} is in neither list", case.id);
    }
    // Dropping any one entry of either list would leave its case unlisted.
    for (name, _) in NOT_YET {
        let without: BTreeSet<String> = listed
            .iter()
            .filter(|id| **id != id_of(name))
            .cloned()
            .collect();
        assert!(
            cases.iter().any(|c| !without.contains(&c.id)),
            "{name} is the only listing of its case"
        );
    }
}

/// `bottled_launch/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason (none).
#[test]
fn the_documented_bottled_launch_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join(FAMILY)
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("bottled_launch/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table: Vec<String> = DELTAS.iter().map(|n| id_of(n)).collect();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 80),
            "{case}: a delta carries its reason"
        );
    }
}
