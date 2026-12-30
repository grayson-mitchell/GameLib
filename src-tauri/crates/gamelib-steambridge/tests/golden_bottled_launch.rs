//! The bottled_launch family (96.3-01) replayed through the Rust bottled launch (`bottled::launch::dispatch_with`, 96.3-02
//! and 96.3-04), held to the TypeScript goldens `steamBridgeBottledLaunch.oracle.test.ts` recorded from
//! `dispatchToBottledSteam` (the `launch` verb) and the raise loop over a seeded `GameLibSteam` bottle.
//!
//! **What is replayed (96.3-04: every case).** All nine recorded cases ([`REPLAYED`]): the launch that plays and ends, the
//! custom bottle name, the launch with no install path, the two refusals (a non-numeric appId, a bottle that is not
//! ready), the wine spawn that rejects, the raise that hits and re-raises, the raise that misses and hides, and the
//! installer raise. There is no list of cases left for later: the replay fails when a recorded case is not in
//! [`REPLAYED`], when a listed case is not recorded, and when the steps replayed are not the steps recorded
//! ([`STEPS_TOTAL`], [`STEPS_REPLAYED`]). [`DELTAS`] names the cases whose replay differs from the recording and
//! `bottled_launch/deltas.json` records why. Six differ by one poll (96.4-17, gap 96.4-10-G1), one of them also by its hide: see the next two paragraphs.
//!
//! **The extra listing (96.4-17).** Just before it spawns the launcher, the Rust Play lists the processes once to see whether
//! Windows Steam runs (it stops the bottle's leftover wineserver only when none does, `bottled::launch::
//! stop_leftover_server`). The TypeScript did nothing there, so every `play` step that reaches the spawn makes one poll
//! more than it recorded. The replay scripts that one listing (empty: no Windows Steam) and holds the step to the
//! recorded polls plus that one; every other member of the step is held exactly as recorded. The engine behind the stop
//! is the context's own no-op one here, so no kill is asked.
//!
//! **The hide is not made (quick 261229-v7o).** The TypeScript hid GameLib after twelve missed raises, seconds before any
//! game window. The Rust loop keeps looking instead, so a recorded `hide` event is dropped; `raise-misses-and-hides` is
//! the one case where the TypeScript's hide followed a launch that happened.
//!
//! **How a step is held.** The unit is the recorded STEP, on a current-thread tokio runtime with a paused clock. A `play`
//! step calls the Rust launch; an `installer` step starts the installer raise loop (the install flow's caller is a later
//! plan, so the replay is its only caller here); a `tick` or `advance` step pushes each scripted listing and each
//! scripted `osascript` answer and moves the clock `input.ms`, `input.times` times, letting the tasks run, as the
//! TypeScript rig moved the profile's fake clock. A step is held to:
//! - the launch's answer (`done`, or `error` with the TypeScript's text);
//! - the ordered timeline of `frame` (`gameStatusUpdate`), `wine` (the spawn: command parts, `wait`, `protonVerb`,
//!   `skipPrefixCheckIKnowWhatImDoing`, the start folder and the composed settings), `osascript` (the script text and the
//!   answer it was given) and `raise` events, each with its virtual time;
//! - the monitor's phase after the step, and the step's own `atMs`;
//! - the number of polls: the `ps` entries of the step's events, one per poll the monitor made, and no scripted listing
//!   or `osascript` answer left unused and none asked for that the case did not script.
//!
//! **Seam translations (not behaviour deltas).**
//! - The TypeScript spawned `ps -axo pid=,command=` once per poll and recorded a `ps` event; the Rust monitor makes one
//!   call to its `ProcessLister` port per poll. The `ps` events are held as a poll count.
//! - The TypeScript's failure text carries the JavaScript stringification of the thrown error (`Error: wine exploded`);
//!   the Rust text carries the port's word. The recorded text is read without that `Error: ` prefix, and the word the
//!   spawn port refuses with is the recorded one.
//! - The recorded `bottleStore` carries `provisioned: true`, written by the TypeScript's lazy self-heal on its first
//!   ready check. The Rust launch writes no flag on a read (Pitfall 2), so that key is not held; the row's `bottleName` and
//!   `wineCrossoverBottle` are, and they must not change.
//! - A refused wine spawn cancels that Play's raise loop (96.3 review WR-02): the TypeScript's loop ran on and hid
//!   GameLib after "could not start". In the steps that follow a `play` step whose answer is a refusal
//!   ([`FAILED_TO_DISPATCH`]), the recorded `osascript` and `hide` events are not expected and the step's scripted
//!   `osascript` answers are not pushed. Every other step keeps its strict checks, including the unused-answer failure.
//!   `wine-command-rejects-stops-monitor` is the one case this touches, and it already is a delta.
//! - Logs (`result.logs`) are not compared: every TypeScript line carries a TypeScript function name and a path; the Rust
//!   names an appId and a word and never a path (T-28-04).
//!
//! **Not exercised by any recording.** The u32 bound on the appId (the TypeScript's `/^\d+$/` was unbounded) is a
//! documented difference pinned by the unit test `an_all_digit_app_id_above_u32_max_is_refused_like_a_non_numeric_one` in
//! `bottled/launch.rs`.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod bottled_ports;
mod common;
mod session_ports;

use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use bottled_ports::{Global, Library, NoCrossover, Row};
use common::{load_family, report, Case, FakeHome, Step};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottled::launch::{dispatch_with, BottledAnswer};
use gamelib_steambridge::bottled::raise::{raise_loop, Late, INSTALLER_SCRIPT};
use gamelib_steambridge::bottled::BottleConfig;
use gamelib_steambridge::bottled::BottledCtx;
use gamelib_steambridge::bottled::ScriptRaiser;
use gamelib_steambridge::session::monitor::{monitor_phase, stop_all_monitors};
use gamelib_steambridge::session::ports::{
    PlaySessions, RaiseTarget, RaisedSink, WindowRaiser, WineChild, WineExit, WineLaunch,
    WineLaunchSpec,
};
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};
use session_ports::ScriptedLister;
use tokio::time::Instant;

const FAMILY: &str = "bottled_launch";

/// The floor the test itself carries: the recorder's own case floor, so lowering `MANIFEST.json` alone cannot weaken it.
const BOTTLED_LAUNCH_FLOOR: usize = 9;

/// The cases this file replays: every recorded case.
const REPLAYED: &[&str] = &[
    "bottle-not-ready-refused",
    "custom-bottle-name",
    "installer-raise-script",
    "launch-plays-and-ends",
    "no-install-path-launches-without-monitor",
    "non-numeric-appid-refused",
    "raise-hits-then-reraises",
    "raise-misses-and-hides",
    "wine-command-rejects-stops-monitor",
];

/// The steps the recording holds for [`REPLAYED`].
const STEPS_TOTAL: usize = 24;

/// The steps replayed: every one.
const STEPS_REPLAYED: usize = 24;

/// The cases replayed as a documented delta from the recording (`bottled_launch/deltas.json`): the six whose `play` step
/// reaches the launcher spawn, so it makes the one extra listing of the leftover-server stop (96.4-17).
const DELTAS: [&str; 6] = [
    "custom-bottle-name",
    "launch-plays-and-ends",
    "no-install-path-launches-without-monitor",
    "raise-hits-then-reraises",
    "raise-misses-and-hides",
    "wine-command-rejects-stops-monitor",
];

/// One cadence of the monitor.
const TICK_MS: u64 = 1500;

/// The JavaScript stringification of a thrown error, which the TypeScript's failure text carries.
const JS_ERROR_PREFIX: &str = "Error: ";

/// The start of the TypeScript's failure text of a rejected wine command.
const FAILED_TO_DISPATCH: &str = "Failed to dispatch launch to bottled Steam: ";

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The one ordered record of what a launch did: the frames, the spawn, the raise and the script runs, with virtual time.
struct Timeline {
    t0: Instant,
    events: Mutex<Vec<Value>>,
    bus: Mutex<Vec<Value>>,
    /// The `osascript` answers the step scripted, in the order they are asked for.
    answers: Mutex<VecDeque<String>>,
    /// How many script runs asked for an answer nobody scripted.
    unscripted: Mutex<usize>,
    /// The word the wine spawn refuses with, when the recorded answer is a rejected wine command.
    refuse: Mutex<Option<String>>,
}

impl Timeline {
    fn new() -> Arc<Timeline> {
        Arc::new(Timeline {
            t0: Instant::now(),
            events: Mutex::new(Vec::new()),
            bus: Mutex::new(Vec::new()),
            answers: Mutex::new(VecDeque::new()),
            unscripted: Mutex::new(0),
            refuse: Mutex::new(None),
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
    fn raise(&self, _app_id: &str, target: &RaiseTarget, _raised: RaisedSink) {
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

impl ScriptRaiser for Timeline {
    fn run(&self, script: &str) -> BoxFuture<Result<String, String>> {
        let answer = locked(&self.answers).pop_front();
        match answer {
            Some(answer) => {
                self.add(
                    "osascript",
                    json!({
                        "args": ["-e"],
                        "script": script,
                        "outcome": format!("answered {}", Value::String(answer.clone())),
                    }),
                );
                Box::pin(std::future::ready(Ok(answer)))
            }
            None => {
                *locked(&self.unscripted) += 1;
                Box::pin(std::future::ready(Err("unscripted".to_string())))
            }
        }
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
        if let Some(word) = locked(&self.refuse).clone() {
            return Err(word);
        }
        // The launcher never ends by itself: the monitor owns the game's lifetime.
        let exit: BoxFuture<WineExit> = Box::pin(std::future::pending());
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
    /// The launch's own listings the replay scripted (the delta of the module doc), one per `play` step that reached the
    /// launcher spawn.
    stop_listings: usize,
    /// A `play` step's spawn was refused, so the Rust cancelled that Play's raise loop (96.3 review WR-02): the later
    /// steps' recorded `osascript` and `hide` events are not made.
    raise_cancelled: bool,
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
            .with_crossover(Arc::new(NoCrossover))
            .with_script_raiser(timeline.clone());
        Rig {
            home,
            session,
            bottled,
            row,
            timeline,
            lister,
            stop_listings: 0,
            raise_cancelled: false,
        }
    }
}

/// Lets the tasks run: a few yields, no clock move.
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

/// The recorded events of a step, less the `ps` polls this replay holds as a count.
fn recorded_events(step: &Step) -> Vec<Value> {
    step.result()["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"].as_str().unwrap_or_default() != "ps")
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

/// The recorded answer's error text without the JavaScript `Error: ` the TypeScript's stringification added to a rejected
/// wine command's text (the seam translation of the module doc).
fn without_js_error_prefix(answer: &Value) -> Value {
    let mut answer = answer.clone();
    if let Some(text) = answer["error"].as_str() {
        if let Some(tail) = text.strip_prefix(FAILED_TO_DISPATCH) {
            let word = tail.strip_prefix(JS_ERROR_PREFIX).unwrap_or(tail);
            answer["error"] = json!(format!("{FAILED_TO_DISPATCH}{word}"));
        }
    }
    answer
}

/// The word a recorded rejected wine command carries, when the recorded answer is one.
fn recorded_refusal(answer: &Value) -> Option<String> {
    let text = answer["error"].as_str()?;
    let tail = text.strip_prefix(FAILED_TO_DISPATCH)?;
    Some(
        tail.strip_prefix(JS_ERROR_PREFIX)
            .unwrap_or(tail)
            .to_string(),
    )
}

/// The launch's answer in the recording's own shape: `{ status: 'done' }` or `{ status: 'error', error }`.
fn answer_json(answer: &BottledAnswer) -> Value {
    match answer {
        BottledAnswer::Done => json!({ "status": "done" }),
        BottledAnswer::Error(text) => json!({ "status": "error", "error": text }),
    }
}

/// One step: drives the Rust launch, raise loop and monitor as the recorded step drove the TypeScript, then answers
/// every difference.
async fn replay_step(case: &str, index: usize, step: &Step, rig: &mut Rig) -> Vec<String> {
    let at = format!("{case} step {index} ({})", step.op());
    let mut found: Vec<String> = Vec::new();
    let input = step.input();
    let app_id = "200510";
    rig.timeline.take();
    rig.lister.take_calls();
    rig.lister.take_unscripted();
    *locked(&rig.timeline.unscripted) = 0;
    // The listing the Play makes of its own before the launcher spawns (the delta of the module doc).
    let mut own_listing = false;

    // The osascript answers this step scripts, in the order the raise loop asks for them. After a refused spawn the
    // raise loop is cancelled and asks for none (the seam translation of the module doc, WR-02).
    for answer in input["osascript"].as_array().into_iter().flatten() {
        match answer.as_str() {
            Some(_) if rig.raise_cancelled => {}
            Some(text) => locked(&rig.timeline.answers).push_back(text.to_string()),
            None => found.push(format!("{at}: a recorded osascript answer that is no text")),
        }
    }

    match step.op() {
        "play" => {
            let app = input["appId"].as_str().unwrap_or_default();
            let recorded = step.result()["answer"].clone();
            let refusal = recorded_refusal(&recorded);
            rig.raise_cancelled |= refusal.is_some();
            *locked(&rig.timeline.refuse) = refusal;
            own_listing = recorded_events(step).iter().any(|e| e["kind"] == "wine");
            if own_listing {
                rig.lister.push_text(String::new());
                rig.stop_listings += 1;
            }
            let answered = answer_json(&dispatch_with(&rig.session, &rig.bottled, app, &[]));
            let want = without_js_error_prefix(&recorded);
            if answered != want {
                found.push(format!(
                    "{at}: the launch answered {answered}, the recording holds {want}"
                ));
            }
            settle().await;
        }
        "installer" => {
            let context = input["context"].as_str().unwrap_or_default();
            raise_loop(
                &rig.session,
                &rig.bottled,
                context,
                INSTALLER_SCRIPT,
                Late::same(INSTALLER_SCRIPT),
            );
            settle().await;
        }
        "tick" | "advance" => {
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

    // The ordered timeline, member for member. GameLib is never hidden, so a recorded `hide` is dropped (the second
    // delta of the module doc). After a refused spawn the cancelled raise loop makes no script run either (WR-02).
    let mut recorded = recorded_events(step);
    recorded.retain(|e| match e["kind"].as_str() {
        Some("hide") => false,
        Some("osascript") => !rig.raise_cancelled,
        _ => true,
    });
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
    let wanted = recorded_polls(step) + usize::from(own_listing);
    if polls != wanted {
        found.push(format!(
            "{at}: the monitor polled {polls} time(s), the recording holds {} and the launch's own listing {}",
            recorded_polls(step),
            usize::from(own_listing)
        ));
    }
    if rig.lister.take_unscripted() != 0 || rig.lister.pending() != 0 {
        found.push(format!(
            "{at}: a scripted listing was left or an unscripted one polled"
        ));
    }
    // The script runs: none asked for that was not scripted, none scripted that was not asked for.
    if *locked(&rig.timeline.unscripted) != 0 || !locked(&rig.timeline.answers).is_empty() {
        found.push(format!(
            "{at}: an osascript answer was left, or a run was made that the case did not script"
        ));
    }

    // The monitor's phase and the row the launch must not have changed.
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

/// What a replayed case answers: the ops replayed, and whether any step made the launch's own extra listing (the delta).
#[derive(Debug)]
struct Replayed {
    ops: Vec<String>,
    delta: bool,
}

/// Replays one case on its own paused current-thread runtime. `Ok` carries the ops replayed.
fn replay_case(case: &Case) -> Result<Replayed, Vec<String>> {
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
            Ok(Replayed {
                ops,
                delta: rig.stop_listings > 0,
            })
        } else {
            Err(found)
        }
    })
}

/// What is wrong with the listing of the replayed cases against the recorded ones: a recorded case that is not listed, a
/// listed case that is not recorded, a case listed twice.
fn listing_problems(recorded: &BTreeSet<String>, listed: &[&str]) -> Vec<String> {
    let listed_ids: BTreeSet<String> = listed.iter().map(|n| id_of(n)).collect();
    let mut problems = Vec::new();
    if listed_ids.len() != listed.len() {
        problems.push("REPLAYED names a case twice".to_string());
    }
    for id in recorded.difference(&listed_ids) {
        problems.push(format!("recorded case not in REPLAYED: {id}"));
    }
    for id in listed_ids.difference(recorded) {
        problems.push(format!("listed case the family does not record: {id}"));
    }
    problems
}

#[test]
fn every_recorded_case_is_replayed() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_launch family loads");
    assert!(
        cases.len() >= BOTTLED_LAUNCH_FLOOR && manifest.floor >= BOTTLED_LAUNCH_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {BOTTLED_LAUNCH_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    let problems = listing_problems(&ids, REPLAYED);
    assert!(problems.is_empty(), "{problems:?}");

    // The recording did not grow or shrink: the steps of the cases.
    let steps: usize = cases.iter().map(|c| c.steps().len()).sum();
    assert_eq!(steps, STEPS_TOTAL, "the recorded steps");
}

#[test]
fn the_bottled_launch_goldens_replay_through_the_rust_launch() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_launch family loads");
    // A case is replayed as a documented delta only when a step is treated differently from its recording: the ones
    // whose `play` step makes the launch's own listing.
    let mut deltas: Vec<&str> = Vec::new();

    let mut failures: Vec<String> = Vec::new();
    let mut cases_replayed = 0;
    let mut steps = 0;
    for case in &cases {
        cases_replayed += 1;
        match replay_case(case) {
            Ok(done) => {
                steps += done.ops.len();
                if done.delta {
                    deltas.push(case.id.strip_prefix(&id_of("")).unwrap_or(&case.id));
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
    deltas.sort_unstable();
    let mut documented = DELTAS.to_vec();
    documented.sort_unstable();
    assert_eq!(
        deltas, documented,
        "the delta is exactly the documented cases"
    );
    assert_eq!(steps, STEPS_REPLAYED, "replayed steps");
    assert_eq!(
        steps, STEPS_TOTAL,
        "every recorded step of every case replays: none is skipped"
    );
    report(FAMILY, cases_replayed, manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {cases_replayed} of {} cases ({steps} steps)",
        cases.len()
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

#[test]
fn a_tampered_script_answer_or_refusal_text_fails_the_replay_naming_the_case() {
    // The game-window script text the raise loop never runs.
    let script = tampered("raise-hits-then-reraises", |v| {
        v["steps"][1]["result"]["events"][0]["detail"]["script"] = json!("tell nothing");
    });
    assert!(
        script
            .iter()
            .all(|m| m.contains("raise-hits-then-reraises")),
        "{script:?}"
    );
    assert!(
        script.iter().any(|m| m.contains("the Rust did")),
        "{script:?}"
    );
    // The installer script text.
    let installer = tampered("installer-raise-script", |v| {
        v["steps"][1]["result"]["events"][0]["detail"]["script"] = json!("tell nothing");
    });
    assert!(
        installer.iter().any(|m| m.contains("the Rust did")),
        "{installer:?}"
    );
    // The twelfth miss, held one tick later than it was recorded. The recorded hide after it is not made.
    let miss = tampered("raise-misses-and-hides", |v| {
        let events = v["steps"][1]["result"]["events"]
            .as_array_mut()
            .expect("the events");
        let twelfth = events
            .iter()
            .rposition(|e| e["kind"] == "osascript")
            .expect("a script run");
        events[twelfth]["atMs"] = json!(19_500);
    });
    assert!(miss.iter().any(|m| m.contains("the Rust did")), "{miss:?}");
    // An answer the raise loop was not scripted with: a hit where the recording scripted a miss changes its re-raise.
    let answer = tampered("raise-hits-then-reraises", |v| {
        v["steps"][1]["input"]["osascript"] = json!(["Game.exe pid=4242"]);
    });
    assert!(!answer.is_empty(), "{answer:?}");
    // A refusal text the TypeScript did not give, and an answer status the Rust does not give.
    let text = tampered("non-numeric-appid-refused", |v| {
        v["steps"][0]["result"]["answer"]["error"] = json!("Invalid appId");
    });
    assert!(
        text.iter().any(|m| m.contains("the launch answered")),
        "{text:?}"
    );
    let status = tampered("bottle-not-ready-refused", |v| {
        v["steps"][0]["result"]["answer"] = json!({ "status": "done" });
    });
    assert!(
        status.iter().any(|m| m.contains("the launch answered")),
        "{status:?}"
    );
}

/// A recorded case missing from [`REPLAYED`], or a listed one that is not recorded, fails the listing check.
#[test]
fn a_recorded_case_that_is_not_listed_is_not_silently_skipped() {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    assert!(listing_problems(&ids, REPLAYED).is_empty());
    // Dropping any one entry would leave its case unlisted.
    for (index, name) in REPLAYED.iter().enumerate() {
        let mut without: Vec<&str> = REPLAYED.to_vec();
        without.remove(index);
        let problems = listing_problems(&ids, &without);
        assert!(
            problems.iter().any(|p| p.contains(&id_of(name))),
            "{name} is the only listing of its case: {problems:?}"
        );
    }
    // A listed case the family does not record, and a case listed twice.
    let mut extra: Vec<&str> = REPLAYED.to_vec();
    extra.push("a-case-nobody-recorded");
    assert!(!listing_problems(&ids, &extra).is_empty());
    let mut twice: Vec<&str> = REPLAYED.to_vec();
    twice.push(REPLAYED[0]);
    assert!(!listing_problems(&ids, &twice).is_empty());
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
