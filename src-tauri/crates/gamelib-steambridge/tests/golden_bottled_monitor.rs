//! The bottled_monitor family (96.3-05) replayed through the Rust bottled monitor (`session::monitor` with the waiting
//! check of `bottled::waiting`, and `session::stop` for the user's Stop), held to the TypeScript goldens
//! `steamBridgeBottledMonitor.oracle.test.ts` recorded from `bottleProcessMonitor.ts` (`kind: 'bottled'`) and
//! `bottleLaunchSignals.ts`.
//!
//! **What is replayed.** All of it: the family holds 40 cases and 118 steps, and the replay holds every one
//! ([`REPLAYED`], [`STEPS_TOTAL`], [`STEPS_REPLAYED`]): the monitor's listing, match, backoff and end cases, the nine
//! waiting-for-Steam cases (the 20 s grace, the 15 s re-check, a changed cause, the first match ending the check) and the 14
//! `classify-*` vectors. The replay fails when a recorded case is not in [`REPLAYED`], when a listed case is not recorded,
//! when the family grew or shrank, and when the steps replayed are not the steps recorded, so a case or a step is never
//! skipped silently. [`DELTAS`] names the cases whose replay differs from the recording and `bottled_monitor/deltas.json`
//! records why.
//!
//! **How a step is held.** The unit is the recorded STEP, on a current-thread tokio runtime with a paused clock. A `start`
//! begins the bottled session's record and its monitor; a `tick` or `advance` pushes each scripted listing and moves the
//! clock `input.ms`, `input.times` times, letting the tasks run (and waiting, in real time, for a waiting check that is
//! still reading the logs on its blocking thread, so the clock never moves under it); a `logs` step rewrites the bottle's
//! Steam logs; a `classify` step calls [`waiting::classify`] directly; a `stop` runs the user's Stop through
//! `session::stop::stop_session`; a `phase` step reads the monitor's phase. A step is held to:
//! - the ordered timeline (`atMs`, `kind`, `detail`) of the monitor's frames (`gameStatusUpdate`, `steamBottleLaunchWaiting`,
//!   `runsForMeChanged`) and its window raise, member for member;
//! - the monitor's phase after the step, the runs-for-me map, `started`, `stopped` and a classification's `cause`;
//! - the number of polls the step made (`polls.thisStep`), none unscripted, none scripted and left;
//! - the step's own `atMs`, the virtual time after the step.
//!
//! **The one delta (OD-B).** The TypeScript's Stop ended the monitor and killed nothing ("the game process itself is not
//! killed"); the Rust Stop of a bottled game (the operator's decision of 2026-12-11) ends the monitor and terminates the
//! game's own recorded `PidKind::Game` pids, and nothing else. A recorded Stop that follows a match therefore differs from
//! its recording by exactly one `GameKiller::terminate` call with the pids the match recorded, which the replay holds to
//! (`stop-after-match-ends-the-monitor`); a Stop before any match calls it never, and the replay holds that too.
//! `bottled_monitor/deltas.json` records the reason.
//!
//! Logs (`result.logs`) are not compared: every TypeScript line carries a TypeScript function name and the paths of the
//! processes it matched; the Rust names an appId, a count or a word and never a command (T-28-04). The `rust` entry of a
//! `stop` step (the TypeScript's call into the Rust `steambridge_session_stop`, scripted to answer `stopped: false`) is that
//! seam's own and is not replayed: the Rust Stop is the thing under test.
//!
//! **Seam translations (not behaviour deltas).**
//! - The TypeScript spawned `ps -axo pid=,command=` and, when it rejected, `pgrep -lf .`; the Rust monitor makes one call
//!   to its `ProcessLister` per poll and the port owns the fallback. A recorded poll is one poll either way.
//! - The recorder pinned `TZ=UTC` and stamped the Steam log lines from its pinned clock, so the replay's zone is UTC and its
//!   launch time is that pinned clock plus the virtual time of the `start`.
//! - A matched pid is stamped with its process start time when the monitor records it, which a recorded pid (`4242`) cannot
//!   be (no such process): the replay stamps the pids of a recorded window raise itself, once the step has run, so the
//!   record holds what a real match would have given it.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;
mod session_ports;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};

use common::{load_family, report, Case, FakeHome, Step};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_proc::kill_tree::StampedPid;
use gamelib_steambridge::bottled::waiting::{self, LocalZone, LogTails, WaitingSpec};
use gamelib_steambridge::session::monitor::{
    monitor_phase, start_monitor, stop_all_monitors, MonitorEvents, MonitorHandle, MonitorSpec,
    StopReason,
};
use gamelib_steambridge::session::ports::{
    GameKiller, PlaySessions, RaiseTarget, RaisedSink, WindowRaiser,
};
use gamelib_steambridge::session::registry::Generation;
use gamelib_steambridge::session::stop::stop_session;
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};
use session_ports::ScriptedLister;
use tokio::time::Instant;

const FAMILY: &str = "bottled_monitor";

/// The floor the test itself carries: the recorder's own case floor, so lowering `MANIFEST.json` alone cannot weaken it.
const BOTTLED_MONITOR_FLOOR: usize = 40;

/// The cases this file replays: every recorded case.
const REPLAYED: &[&str] = &[
    "classify-cutoff-slack-is-five-seconds",
    "classify-line-without-timestamp-is-ignored",
    "classify-login-logon-failure",
    "classify-login-state-not-last-is-not-login",
    "classify-login-waiting-for-credentials",
    "classify-logon-failure-no-connection-is-not-login",
    "classify-nothing-seen",
    "classify-other-session-for-another-app-is-ignored",
    "classify-other-session",
    "classify-precedence-other-session-over-self-update",
    "classify-precedence-self-update-over-login",
    "classify-self-update-downloading",
    "classify-self-update-installing",
    "classify-verifying-installation-is-not-an-update",
    "failure-streak-resets-after-a-good-poll",
    "host-path-form-matches",
    "install-path-outside-bottle-starts-nothing",
    "listing-fails-twenty-times",
    "long-session-records-runs-for-me",
    "no-match-backoff-after-ten-minutes",
    "pgrep-fallback-answers-when-ps-fails",
    "phase-probe",
    "short-session-records-nothing",
    "sibling-bottle-never-matches",
    "start-match-exit",
    "steam-client-binary-never-matches",
    "stop-after-match-ends-the-monitor",
    "stop-ends-the-monitor",
    "stop-with-no-live-monitor-answers-false",
    "supersede-cancels-the-first",
    "waiting-cause-change-sends-again",
    "waiting-ends-at-first-match",
    "waiting-grace-boundary-is-inclusive",
    "waiting-login-credentials",
    "waiting-logon-failure-no-connection-is-not-login",
    "waiting-none-before-grace",
    "waiting-other-session",
    "waiting-recheck-cadence",
    "waiting-self-update",
    "windows-path-form-matches-case-insensitively",
];

/// The steps the recording holds for [`REPLAYED`].
const STEPS_TOTAL: usize = 118;

/// The steps replayed: every one.
const STEPS_REPLAYED: usize = 118;

/// The cases replayed as a documented delta from the recording (`bottled_monitor/deltas.json`): the Stop that follows a
/// match also ends the game's own processes (OD-B).
const DELTAS: [&str; 1] = ["stop-after-match-ends-the-monitor"];

/// One cadence of the monitor.
const TICK_MS: u64 = 1500;

/// The recorder's pinned clock (`PINNED_NOW_MS`, 2026-11-29 12:00:00 UTC).
const PINNED_NOW_MS: i64 = 1_795_953_600_000;

/// The runs-for-me threshold of a session.
const RUNS_FOR_ME_AUTO_THRESHOLD_MS: u64 = 60_000;

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The recorder pinned `TZ=UTC`.
struct Utc;

impl LocalZone for Utc {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

/// The one ordered record of what the monitor did: the frames, the window raise and the runs-for-me record, with virtual
/// time.
struct Timeline {
    t0: Instant,
    events: Mutex<Vec<Value>>,
    bus: Mutex<Vec<Value>>,
    /// The games already marked "Runs for me" (an unset game becomes `auto`, once): the recorded `runsForMe` map.
    runs_for_me: Mutex<serde_json::Map<String, Value>>,
}

impl Timeline {
    fn new() -> Arc<Timeline> {
        Arc::new(Timeline {
            t0: Instant::now(),
            events: Mutex::new(Vec::new()),
            bus: Mutex::new(Vec::new()),
            runs_for_me: Mutex::new(serde_json::Map::new()),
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
    /// The runs-for-me store's rule (`nextRunsForMeAfterSession`): an unset game that played the threshold becomes `auto`,
    /// and the change is pushed to the renderer before the monitor's own `done`.
    fn record(&self, app_id: &str, duration_ms: u64) {
        if duration_ms < RUNS_FOR_ME_AUTO_THRESHOLD_MS {
            return;
        }
        let key = format!("{app_id}_steam");
        let mut marked = locked(&self.runs_for_me);
        if marked.contains_key(&key) {
            return;
        }
        marked.insert(key.clone(), json!("auto"));
        drop(marked);
        let mut written = serde_json::Map::new();
        written.insert(key, json!("auto"));
        self.add(
            "frame",
            json!({ "channel": "runsForMeChanged", "args": [written] }),
        );
    }
}

/// The game killer: records the pids a Stop hands it, signals nothing.
struct RecordingKiller {
    calls: Mutex<Vec<Vec<u32>>>,
}

impl RecordingKiller {
    fn new() -> Arc<RecordingKiller> {
        Arc::new(RecordingKiller {
            calls: Mutex::new(Vec::new()),
        })
    }

    fn take(&self) -> Vec<Vec<u32>> {
        std::mem::take(&mut *locked(&self.calls))
    }
}

impl GameKiller for RecordingKiller {
    fn terminate(&self, pids: Vec<StampedPid>) -> BoxFuture<usize> {
        let count = pids.len();
        locked(&self.calls).push(pids.iter().map(|p| p.pid).collect());
        Box::pin(async move { count })
    }
}

/// What ends a bottled session: the monitor's own end (the production `BottledEvents`).
struct EndsRecord {
    session: Arc<SessionCtx>,
    app_id: String,
    generation: Generation,
}

impl MonitorEvents for EndsRecord {
    fn on_first_match(&self) {}
    fn on_unavailable(&self) {}
    fn on_stopped(&self, _reason: StopReason) {
        self.session
            .registry
            .end_if_current(&self.app_id, self.generation);
    }
}

/// What one case's replay is made of.
struct Rig {
    home: FakeHome,
    session: Arc<SessionCtx>,
    timeline: Arc<Timeline>,
    lister: Arc<ScriptedLister>,
    killer: Arc<RecordingKiller>,
    /// The newest `start`'s monitor, `None` when that start started nothing.
    handle: Option<MonitorHandle>,
    /// The bottle the newest `start` named: the Steam logs live in it.
    bottle_name: String,
    /// The pids a recorded raise named, already stamped on the record, in the order they were stamped.
    stamped: Vec<u32>,
}

impl Rig {
    fn new(case: &Case) -> Rig {
        let home = FakeHome::for_case(case);
        let timeline = Timeline::new();
        let lister = ScriptedLister::new();
        let killer = RecordingKiller::new();
        let session = Arc::new(
            SessionCtx::new(Shutdown::new())
                .with_platform(case.platform())
                .with_frontend(timeline.clone())
                .with_raiser(timeline.clone())
                .with_plays(timeline.clone())
                .with_lister(lister.clone())
                .with_killer(killer.clone())
                .with_user_home(home.path().to_path_buf())
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        Rig {
            home,
            session,
            timeline,
            lister,
            killer,
            handle: None,
            bottle_name: "GameLibSteam".to_string(),
            stamped: Vec::new(),
        }
    }
}

/// Lets the tasks run: a few yields, no clock move.
async fn yield_tasks() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

/// Lets the tasks run, and waits in real time for a waiting check that is reading the logs on its blocking thread: the
/// clock never moves while it does (it moves only in [`tick`]), so the check's frame is in the timeline when this returns.
async fn settle(rig: &Rig) {
    yield_tasks().await;
    if let Some(handle) = &rig.handle {
        let mut spins = 0u32;
        while handle.waiting_check_in_flight() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            yield_tasks().await;
            spins += 1;
            assert!(spins < 5_000, "a waiting check never finished");
        }
    }
    yield_tasks().await;
}

/// Moves the clock `ms` and lets the tasks run.
async fn tick(rig: &Rig, ms: u64) {
    tokio::time::advance(std::time::Duration::from_millis(ms)).await;
    settle(rig).await;
}

/// The recorded events of a step.
fn recorded_events(step: &Step) -> Vec<Value> {
    step.result()["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"] != "ps")
        .cloned()
        .collect()
}

/// Scripts one recorded poll: `{ ps: [lines] }`, or `{ psFails, pgrep? }` (the fallback's lines, or a failure).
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

/// The three tails of a recorded `classify` step.
fn recorded_tails(input: &Value) -> LogTails {
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    LogTails {
        bootstrap: text("bootstrapTail"),
        console: text("consoleTail"),
        login: text("loginTail"),
    }
}

/// Writes the recorded `logs` step's files into the bottle's Steam logs directory.
fn write_logs(rig: &Rig, logs: &Value) -> Result<(), String> {
    let paths = waiting::log_paths(&bottle_dir(rig.home.path(), &rig.bottle_name));
    for (key, path) in [
        ("bootstrap", &paths.bootstrap),
        ("console", &paths.console),
        ("login", &paths.login),
    ] {
        let Some(text) = logs.get(key).and_then(Value::as_str) else {
            continue;
        };
        let dir = path.parent().ok_or("a log path with no directory")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("create the logs directory: {e}"))?;
        std::fs::write(path, rig.home.expand_text(text))
            .map_err(|e| format!("write a log: {e}"))?;
    }
    Ok(())
}

/// One step: drives the Rust monitor as the recorded step drove the TypeScript one, then answers every difference.
async fn replay_step(case: &str, index: usize, step: &Step, rig: &mut Rig) -> Vec<String> {
    let at = format!("{case} step {index} ({})", step.op());
    let mut found: Vec<String> = Vec::new();
    let input = step.input();
    let recorded = step.result();
    let default_app = "200510";
    let mut app_id = input["appId"].as_str().unwrap_or(default_app).to_string();
    rig.lister.take_calls();
    rig.lister.take_unscripted();
    rig.timeline.take();
    let mut started: Option<bool> = None;
    let mut stopped: Option<bool> = None;
    let mut cause: Option<Value> = None;
    let mut probe: Option<Value> = None;

    match step.op() {
        "start" => {
            let bottle_name = input["bottleName"].as_str().unwrap_or("GameLibSteam");
            rig.bottle_name = bottle_name.to_string();
            let generation = rig
                .session
                .registry
                .begin_bottled(&rig.session.shutdown, &app_id, bottle_name)
                .generation;
            let spec = MonitorSpec {
                app_id: app_id.clone(),
                generation,
                install_path: rig
                    .home
                    .expand_text(input["installPath"].as_str().unwrap_or_default())
                    .into(),
                bottle_dir: bottle_dir(rig.home.path(), bottle_name),
                server_watch: None,
                poll_interval_ms: input["pollIntervalMs"].as_u64(),
                waiting: Some(WaitingSpec {
                    launch_started_ms: PINNED_NOW_MS
                        + i64::try_from(rig.timeline.at_ms()).unwrap_or(0),
                    zone: Arc::new(Utc),
                }),
            };
            let events = Arc::new(EndsRecord {
                session: rig.session.clone(),
                app_id: app_id.clone(),
                generation,
            });
            let handle = start_monitor(&rig.session, spec, events);
            started = Some(handle.is_some());
            if let Some(handle) = &handle {
                rig.session
                    .registry
                    .attach_monitor(&app_id, generation, handle.clone());
            }
            rig.handle = handle;
            settle(rig).await;
        }
        "tick" | "advance" => {
            let ms = input["ms"].as_u64().unwrap_or(TICK_MS);
            let times = input["times"].as_u64().unwrap_or(1);
            for _ in 0..times {
                // A listing is scripted only for a poll the monitor can still make: it has ended once its phase is gone.
                if monitor_phase(&rig.session, &app_id).is_some() {
                    if let Some(entry) = input.get("psEach").filter(|v| !v.is_null()) {
                        if let Err(e) = script_poll(rig, entry) {
                            found.push(format!("{at}: {e}"));
                        }
                    }
                }
                tick(rig, ms).await;
            }
        }
        "logs" => {
            if let Err(e) = write_logs(rig, &input["logs"]) {
                found.push(format!("{at}: {e}"));
            }
            settle(rig).await;
        }
        "classify" => {
            let got = waiting::classify(
                &recorded_tails(input),
                &app_id,
                input["launchStartedAt"].as_i64().unwrap_or_default(),
                &Utc,
            );
            cause = Some(json!(got.map(waiting::WaitingCause::as_str)));
        }
        "stop" => {
            app_id = input["appId"].as_str().unwrap_or(default_app).to_string();
            stopped = Some(stop_session(&rig.session, &app_id).await.stopped);
            settle(rig).await;
            // OD-B: the one thing the Rust Stop does that the recording's did not.
            let delta = DELTAS.iter().any(|name| id_of(name) == case);
            let want: Vec<Vec<u32>> = if delta && !rig.stamped.is_empty() {
                vec![rig.stamped.clone()]
            } else {
                Vec::new()
            };
            let killed = rig.killer.take();
            if killed != want {
                found.push(format!(
                    "{at}: the Stop terminated {killed:?}, the game's own pids to end are {want:?}"
                ));
            }
        }
        "phase" => {
            probe = Some(json!(
                monitor_phase(&rig.session, &app_id).map(|p| p.as_str())
            ));
        }
        other => found.push(format!("{at}: an op this replay does not know: {other}")),
    }

    // The pids a recorded raise named are the game's: stamp them as a real match would have (the module doc).
    for event in recorded_events(step) {
        if event["kind"] != "raise" {
            continue;
        }
        let pids = event["detail"]["pids"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        stamp_recorded_pids(rig, &app_id, &pids);
    }

    if let Some(started) = started {
        if recorded["started"] != json!(started) {
            found.push(format!(
                "{at}: started {started}, the recording holds {}",
                recorded["started"]
            ));
        }
    }
    if let Some(stopped) = stopped {
        if recorded["stopped"] != json!(stopped) {
            found.push(format!(
                "{at}: the stop answered {stopped}, the recording holds {}",
                recorded["stopped"]
            ));
        }
    }
    if let Some(cause) = cause {
        if recorded["cause"] != cause {
            found.push(format!(
                "{at}: the cause is {cause}, the recording holds {}",
                recorded["cause"]
            ));
        }
    }
    if let Some(probe) = probe {
        if recorded["probe"] != probe {
            found.push(format!(
                "{at}: the phase probe is {probe}, the recording holds {}",
                recorded["probe"]
            ));
        }
    }

    // The ordered timeline, member for member.
    let want = recorded_events(step);
    let mine: Vec<Value> = rig
        .timeline
        .take()
        .into_iter()
        .map(|e| rig.home.normalise(&e))
        .collect();
    if mine != want {
        found.push(format!(
            "{at}: the Rust did {} where the recording holds {}",
            Value::Array(mine),
            Value::Array(want)
        ));
    }

    // The polls: the recorded count, none unscripted, none left.
    let made = rig.lister.take_calls();
    let polls = usize::try_from(recorded["polls"]["thisStep"].as_u64().unwrap_or_default())
        .unwrap_or(usize::MAX);
    if made != polls {
        found.push(format!(
            "{at}: the monitor polled {made} time(s), the recording holds {polls}"
        ));
    }
    if rig.lister.take_unscripted() != 0 || rig.lister.pending() != 0 {
        found.push(format!(
            "{at}: a scripted listing was left or an unscripted one polled"
        ));
    }

    // The monitor's phase and the runs-for-me record.
    let phase = monitor_phase(&rig.session, default_app).map(|p| p.as_str());
    if phase != recorded["monitor"].as_str() {
        found.push(format!(
            "{at}: the monitor is {phase:?}, the recording holds {}",
            recorded["monitor"]
        ));
    }
    let runs = Value::Object(locked(&rig.timeline.runs_for_me).clone());
    if recorded["runsForMe"] != runs {
        found.push(format!(
            "{at}: runs-for-me is {runs}, the recording holds {}",
            recorded["runsForMe"]
        ));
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

/// Stamps `pids` (the game's, as a recorded raise named them) on the session's record, once each.
fn stamp_recorded_pids(rig: &mut Rig, app_id: &str, pids: &[Value]) {
    use gamelib_proc::kill_tree::StampedPid;
    use gamelib_steambridge::session::registry::{PidKind, SessionPid};
    let Some(generation) = rig.session.registry.generation_of(app_id) else {
        return;
    };
    for pid in pids.iter().filter_map(Value::as_str) {
        let Ok(number) = pid.parse::<u32>() else {
            continue;
        };
        if rig.stamped.contains(&number) {
            continue;
        }
        rig.stamped.push(number);
        rig.session.registry.record_pid(
            app_id,
            generation,
            SessionPid {
                kind: PidKind::Game,
                pid: StampedPid {
                    pid: number,
                    stamp: u64::from(number) + 1,
                },
            },
        );
    }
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
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_monitor family loads");
    assert!(
        cases.len() >= BOTTLED_MONITOR_FLOOR && manifest.floor >= BOTTLED_MONITOR_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {BOTTLED_MONITOR_FLOOR}",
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
fn the_bottled_monitor_goldens_replay_through_the_rust_monitor() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottled_monitor family loads");
    let mut failures: Vec<String> = Vec::new();
    let mut cases_replayed = 0;
    let mut steps = 0;
    for case in &cases {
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
fn a_tampered_waiting_frame_time_or_cause_fails_the_replay_naming_the_case() {
    const TRACER: &str = "waiting-other-session";
    // A waiting cause the logs do not show.
    let cause = tampered(TRACER, |v| {
        v["steps"][2]["result"]["events"][1]["detail"]["args"][0]["detectedCause"] =
            json!("self-update");
    });
    assert!(
        cause.iter().all(|m| m.contains(&id_of(TRACER))),
        "{cause:?}"
    );
    assert!(
        cause.iter().any(|m| m.contains("the Rust did")),
        "{cause:?}"
    );
    // A waiting frame the Rust sends a poll too late, and one sent before the grace.
    let late = tampered(TRACER, |v| {
        v["steps"][2]["result"]["events"][1]["atMs"] = json!(22_500);
    });
    assert!(late.iter().any(|m| m.contains("the Rust did")), "{late:?}");
    let early = tampered("waiting-none-before-grace", |v| {
        v["steps"][1]["result"]["events"] = json!([{
            "atMs": 19_500, "kind": "frame",
            "detail": { "channel": "steamBottleLaunchWaiting",
                        "args": [{ "appName": "200510", "detectedCause": null }] }
        }]);
    });
    assert!(
        early.iter().any(|m| m.contains("the Rust did")),
        "{early:?}"
    );
    // A classification the classifier does not give.
    let classify = tampered("classify-cutoff-slack-is-five-seconds", |v| {
        v["steps"][1]["result"]["cause"] = json!("self-update");
    });
    assert!(
        classify.iter().any(|m| m.contains("the cause is")),
        "{classify:?}"
    );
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
        v["steps"][1]["result"]["polls"]["thisStep"] = json!(14);
    });
    assert!(polls.iter().any(|m| m.contains("polled")), "{polls:?}");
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

/// `bottled_monitor/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_bottled_monitor_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join(FAMILY)
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("bottled_monitor/deltas.json exists");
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
