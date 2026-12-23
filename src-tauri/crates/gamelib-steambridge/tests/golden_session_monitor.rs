//! The monitor cases of the session_monitor family (96.2-03) replayed through the Rust bridge monitor
//! (`session::monitor`), held to the TypeScript goldens `steamBridgeSessionMonitor.oracle.test.ts` recorded from
//! `bottleProcessMonitor.ts` (`kind: 'bridge'`).
//!
//! **What is replayed.** All of it: the family holds 45 cases and 200 steps, and the replay holds every one
//! ([`REPLAYED`], [`STEPS_TOTAL`], [`STEPS_REPLAYED`]): the 22 listing, launcher-exit, matching and stop-all cases, plus
//! `raise-on-first-match-only` and `long-session-records-runs-for-me` (96.2-03), the 7 dead-wineserver watch cases
//! (96.2-04), the 9 launch deadline cases (96.2-05) and the 5 Stop cases (96.2-06). The replay fails when a recorded case
//! is not in [`REPLAYED`], when a listed case is not recorded, when the family grew or shrank, and when the steps replayed
//! are not the steps recorded, so a case or a step is never skipped silently. [`DELTAS`] names the cases whose replay
//! differs from the recording and `session_monitor/deltas.json` records why; none differs.
//!
//! **The Stop cases (96.2-06).** Their `stop` step runs the whole of the user's Stop through
//! `session::stop::stop_session` over [`DeadlineRig`]: the launch record's per-game bottle stop (`steambridge_bottle_stop`
//! in `stop` mode, with the record's facts), the bridge-running clear (`steamlib_bridge_running`), the helper stop
//! (`steambridge_helper_stop`) and the monitor's one terminal `done`, each crossing asserted against the step's next
//! recorded `rust` entry and answered with its recorded reply, in the recorded order (which differs between the
//! own-bottle and the refused-foreign-bottle arms). The step's recorded `answer` is held to the outcome, and the
//! recorded `launchRecord` to the record's launch-held bottle. `stop-ends-a-pending-starting-monitor` starts a monitor
//! over a session that holds no launch record, and `stop-with-nothing-running-answers-false` stops nothing.
//!
//! **The deadline cases (96.2-05).** Their steps drive the TypeScript rig's deadline half: `holdRecord` (begin the
//! session and set bridge-running), `select` (the launch holds an engine selection), `arm`, `startMonitor`, `cancel`,
//! `bind` (a session with no monitor stands its deadline down) and `fire` (the timer's frame, delivered by hand). The
//! Rust session runs through `session::effects` over [`DeadlineRig`], whose five ports are answered from the recording:
//! every call across the TypeScript-to-Rust boundary (the recorded rig labels `engine_deadline_arm` and
//! `engine_deadline_cancel`, which name the TypeScript rig's two engine ops, deleted in 96.2-21 and kept here only as
//! the golden fixtures' labels; `steambridge_bottle_stop`, `steambridge_helper_stop`, `engine_selection_clear`,
//! `steamlib_bridge_running`) is asserted against the step's next recorded `rust` entry, channel and arguments, and
//! answered with its recorded reply. Production arms the deadline in process (`DeadlineKind::Effect`), not through a
//! channel.
//! A fire is held to the recorded `effects` order (what crossed a boundary, the frames the deadline sent itself, the
//! toast and the dialog), the recorded `emits` and `notifies`, the deadline states, the record, the selection and the
//! monitor's phase. The engine's own timer is not in the replay: the rig delivers the fire as the TypeScript's did, and
//! `gamelib-engine`'s `launch::deadline` tests hold the timer.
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
//! - `rust` and `emits` as recorded (through [`Scripted`], empty for every monitor case), `bus`, `opens` and `spawns`
//!   empty, as recorded, and no app-runtime bus event sent.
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
//! - the rig's `holdRecord` is `Registry::begin` for the case plus `hold_launch_record` (the TypeScript's
//!   `holdLaunchRecord` and its `bridgeLaunchBottles` set), and `startMonitor` over no record begins one that holds no
//!   launch; the recorded `launchRecord` is the launch-held record's bottle;
//! - the rig's `onStopped` of a monitor is [`RigEvents`], handed on after the timeline records it: the first match and the
//!   unavailable monitor cancel the deadline and the end clears the record, the selection and the flag (`end_record`), the
//!   rig's own subset of what the TypeScript `onStopped` did. The production `SessionEvents` runs the whole of the exit
//!   reactions (helper stop, ledger, settle, the notices: 96.2-09), which the launch family replays;
//! - the TypeScript rig's `monitor stop <appId>` effect and the engine's virtual deadline clock are not in the `effects`
//!   the replay compares: the monitor's stop is its terminal `done` in `callbacks`, and the timer is delivered by hand;
//! - the stop, helper and library calls cross at the channel boundary (`steambridge_bottle_stop`,
//!   `steambridge_helper_stop`, `steamlib_bridge_running`, `engine_selection_clear`, and the recorded rig labels
//!   `engine_deadline_*` of the deleted engine ops, 96.2-21), each asserted with its arguments and answered from the
//!   recording. The `showDialog` frame's ack id is the TypeScript dialog port's
//!   and the Rust port has none.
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

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::launch::deadline::CancelReason;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::session::effects::{
    arm_deadline, cancel_deadline, end_record, stand_down_without_monitor,
    DIDNT_START_BODY_DEFAULT, DIDNT_START_BODY_KEY, DIDNT_START_KIND, DIDNT_START_TITLE_DEFAULT,
    DIDNT_START_TITLE_KEY,
};
use gamelib_steambridge::session::monitor::{
    monitor_phase, start_monitor, stop_all_monitors, MonitorEvents, MonitorHandle, MonitorSpec,
    StopReason,
};
use gamelib_steambridge::session::registry::Generation;
use gamelib_steambridge::session::server_watch::ServerWatch;
use gamelib_steambridge::session::stop::stop_session;
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};
use session_ports::{DeadlineRig, ScriptedAnswer, ScriptedLister, ScriptedServerWatch, Timeline};

const FAMILY: &str = "session_monitor";

/// The floor the test itself carries: the recorder's own case floor (`SESSION_MONITOR_FLOOR` in
/// `steamBridgeSessionMonitor.oracle.test.ts`), so lowering `MANIFEST.json` alone cannot weaken it.
const SESSION_MONITOR_FLOOR: usize = 45;

/// The cases this file replays: all 45.
const REPLAYED: &[&str] = &[
    "all-exit-stops-once",
    "bridge-start-match-exit",
    "deadline-cancelled-by-first-match",
    "deadline-cancelled-launch-error",
    "deadline-cancelled-launcher-exited",
    "deadline-fired-unknown-key-ignored",
    "deadline-fires-after-onstopped-uses-the-armed-selection",
    "deadline-fires-and-stops-the-session",
    "deadline-kill-fails-effects-go-on",
    "deadline-monitor-unavailable-stands-down",
    "deadline-superseded-by-a-new-arm",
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
    "stop-bottle-stop-fails-still-stops-helper-and-monitor",
    "stop-bridge-session-foreign-bottle-refused",
    "stop-bridge-session-own-bottle",
    "stop-ends-a-pending-starting-monitor",
    "stop-with-nothing-running-answers-false",
    "stopped-by-stop-no-onstopped",
    "superseded-no-onstopped",
    "two-processes-one-exits-still-running",
    "windows-path-form-matches-case-insensitively",
];

/// Every op the family records, with the number of steps recorded for it.
const OPS: [(&str, usize); 13] = [
    ("start", 33),
    ("tick", 86),
    ("launcherExited", 6),
    ("phase", 13),
    ("stop", 7),
    ("stopAll", 1),
    ("holdRecord", 12),
    ("select", 9),
    ("arm", 10),
    ("startMonitor", 9),
    ("fire", 10),
    ("cancel", 3),
    ("bind", 1),
];

/// The steps the recording holds.
const STEPS_TOTAL: usize = 200;

/// The steps replayed: every one.
const STEPS_REPLAYED: usize = 200;

/// The cases replayed as a documented delta from the recording (`session_monitor/deltas.json`): none. A replay that
/// differs from the recording in any step fails; the cases the TypeScript recorded a quirk in would be named here with
/// the reason in the file.
const DELTAS: [&str; 0] = [];

/// One cadence of the monitor, the TypeScript rig's `SESSION_TICK_MS`.
const TICK_MS: u64 = 1500;

/// The app of the family's cases (`SESSION_APP`).
const SESSION_APP: &str = "206060";

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

/// The callbacks a monitor of this family's deadline cases is handed: the production wiring for the deadline (a first
/// match or an unavailable monitor cancels it) and, for the monitor's own end, [`end_record`] alone.
struct RigEvents {
    ctx: Arc<SessionCtx>,
    app_id: String,
    generation: Generation,
}

impl MonitorEvents for RigEvents {
    fn on_first_match(&self) {
        cancel_deadline(
            &self.ctx,
            &self.app_id,
            self.generation,
            CancelReason::FirstMatch,
        );
    }

    fn on_unavailable(&self) {
        cancel_deadline(
            &self.ctx,
            &self.app_id,
            self.generation,
            CancelReason::MonitorUnavailable,
        );
    }

    fn on_stopped(&self, _reason: StopReason) {
        let (ctx, app_id, generation) = (self.ctx.clone(), self.app_id.clone(), self.generation);
        tokio::spawn(async move {
            end_record(&ctx, &app_id, generation).await;
        });
    }
}

/// What one case's replay is made of.
struct Rig {
    quit: Shutdown,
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
    /// Every `rust`, `emits` and `notifies` entry of the step in hand, asserted as the Rust makes it.
    scripted: Arc<Scripted>,
    /// The launch deadline's five ports.
    deadline: Arc<DeadlineRig>,
    /// The generation of each app's newest session record (`holdRecord`).
    generations: HashMap<String, Generation>,
}

/// The game title the recording's dialog names (`{{title}}`), found in the case's own translations.
fn recorded_title(case: &Case) -> String {
    case.steps()
        .iter()
        .flat_map(|step| {
            step.result()["translations"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .find_map(|t| t["params"]["title"].as_str().map(str::to_string))
        .unwrap_or_else(|| "Launch Fixture".to_string())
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
        let scripted = Scripted::new(case, &home);
        let deadline = DeadlineRig::new(timeline.clone(), scripted.clone(), &recorded_title(case));
        let quit = Shutdown::new();
        let ctx = SessionCtx::new(quit.clone())
            .with_platform(case.platform())
            .with_frontend(timeline.clone())
            .with_raiser(timeline.clone())
            .with_plays(timeline.clone())
            .with_lister(lister.clone())
            .with_deadline(deadline.clone())
            .with_engine(deadline.clone())
            .with_bottle(deadline.clone())
            .with_helper(deadline.clone())
            .with_library(deadline.clone())
            .with_dialogs(deadline.clone())
            .with_task_handle(tokio::runtime::Handle::current());
        let (server_answers, throws_on_gone) = server_script(case);
        Rig {
            home,
            ctx: Arc::new(ctx),
            quit,
            timeline,
            lister,
            handles: HashMap::new(),
            newest: None,
            apps: BTreeSet::from([SESSION_APP.to_string()]),
            server_answers,
            throws_on_gone,
            scripted,
            deadline,
            generations: HashMap::new(),
        }
    }
}

/// Lets the monitor's tasks run: a few yields, no clock move.
async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

/// The registrants a session effect holds while it runs, as in `session_rig`.
const EFFECT_REGISTRANTS: &[&str] = &[
    "steambridge-deadline",
    "steambridge-drm-relog",
    "steambridge-server-reap",
    "steambridge-session-end",
    "steambridge-wine-exit",
];

/// Lets a session effect run past an engine op. The ledger's stop mark (quick 261211-9uv, ported) runs on a plain thread
/// (`off_runtime`); a task awaiting it is not done after a few yields, and a test task that awaited it would leave the
/// runtime idle, so the paused clock would jump and the monitor poll. Real time passes instead, a millisecond at a time
/// with the tasks let run between, until no effect holds its name and nothing new has crossed a boundary for five rounds
/// in a row. A quiet spell alone is not enough: a busy machine may not schedule that thread within five rounds.
async fn settle_past_engine_ops(quit: &Shutdown, timeline: &Timeline) {
    let (mut seen, mut quiet) = (timeline.order_len(), 0);
    let started = std::time::Instant::now();
    while quiet < 5 {
        settle().await;
        std::thread::sleep(std::time::Duration::from_millis(1));
        let now = timeline.order_len();
        let held = quit.held();
        let busy = held.iter().any(|name| EFFECT_REGISTRANTS.contains(name));
        if now == seen && !busy {
            quiet += 1;
        } else {
            (seen, quiet) = (now, 0);
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the session effect did not end in 10 s; still held: {held:?}"
        );
    }
    settle().await;
}

/// Runs the user's Stop to its end without the paused clock moving: the Stop is its own task, and this one only yields
/// and passes real time while it runs (see [`settle_past_engine_ops`]).
async fn stop_off_clock(ctx: &Arc<SessionCtx>, app_id: &str) -> bool {
    let (ctx, app_id) = (ctx.clone(), app_id.to_string());
    let stop = tokio::spawn(async move { stop_session(&ctx, &app_id).await.stopped });
    while !stop.is_finished() {
        settle().await;
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    stop.await.expect("the stop task ran to its end")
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
    // A step starts with nothing left over from the one before: no deadline frame, no boundary crossing, and the
    // recorded `rust`, `emits` and `notifies` of this step loaded.
    rig.timeline.take_late();
    rig.timeline.take_order();
    rig.scripted.begin(step);
    let generation_of = |rig: &Rig| rig.generations.get(SESSION_APP).copied();

    match step.op() {
        op @ ("start" | "startMonitor") => {
            let app_id = input["appId"].as_str().unwrap_or_default().to_string();
            rig.apps.insert(app_id.clone());
            // `start` is the monitor family's own op and begins its session; `startMonitor` is the deadline rig's, over
            // the record its `holdRecord` kept.
            let generation = if op == "start" {
                let begun = rig.ctx.registry.begin(
                    &rig.ctx.shutdown,
                    &app_id,
                    &format!("GameLibSteamBridge-{app_id}"),
                    BottleFacts::default(),
                );
                rig.generations.insert(app_id.clone(), begun.generation);
                begun.generation
            } else {
                // A monitor started with no launch record (`stop-ends-a-pending-starting-monitor`) is a session that holds
                // none: its record is begun here, not held.
                match rig.generations.get(&app_id) {
                    Some(generation) => *generation,
                    None => {
                        let begun = rig.ctx.registry.begin(
                            &rig.ctx.shutdown,
                            &app_id,
                            &format!("GameLibSteamBridge-{app_id}"),
                            BottleFacts::default(),
                        );
                        rig.generations.insert(app_id.clone(), begun.generation);
                        begun.generation
                    }
                }
            };
            let events: Arc<dyn MonitorEvents> = if op == "start" {
                rig.timeline.begin_session()
            } else {
                rig.timeline.begin_session_over(Some(Arc::new(RigEvents {
                    ctx: rig.ctx.clone(),
                    app_id: app_id.clone(),
                    generation,
                }) as Arc<dyn MonitorEvents>))
            };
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
                generation,
                install_path: rig
                    .home
                    .expand_text(input["installPath"].as_str().unwrap_or_default())
                    .into(),
                bottle_dir: rig
                    .home
                    .expand_text(input["bottleDir"].as_str().unwrap_or_default())
                    .into(),
                server_watch,
                poll_interval_ms: None,
                waiting: None,
            };
            let handle = start_monitor(&rig.ctx, spec, events);
            started = Some(handle.is_some());
            rig.newest = handle.clone();
            match handle {
                Some(handle) => {
                    if op == "startMonitor" {
                        rig.ctx
                            .registry
                            .attach_monitor(&app_id, generation, handle.clone());
                    }
                    rig.handles.insert(app_id, handle);
                }
                None => {
                    rig.handles.remove(&app_id);
                }
            }
            settle().await;
        }
        "holdRecord" => {
            // `holdLaunchRecord`: the session's record, and the bridge-running flag set with it.
            let bottle = input["bottle"].as_str().unwrap_or_default();
            let begun = rig.ctx.registry.begin(
                &rig.ctx.shutdown,
                SESSION_APP,
                bottle,
                BottleFacts::default(),
            );
            rig.generations
                .insert(SESSION_APP.to_string(), begun.generation);
            rig.ctx
                .registry
                .hold_launch_record(SESSION_APP, begun.generation);
            rig.ctx.library.set_running(SESSION_APP, true);
        }
        "select" => {
            if input["selection"] == json!(true) {
                rig.deadline.select("crossover");
            }
        }
        "arm" => match generation_of(rig) {
            Some(generation) => {
                if let Err(e) = arm_deadline(&rig.ctx, SESSION_APP, generation) {
                    found.push(format!("{at}: the deadline was not armed: {e}"));
                }
            }
            None => found.push(format!("{at}: no session record is held")),
        },
        "cancel" => match (
            generation_of(rig),
            input["reason"].as_str().and_then(CancelReason::parse),
        ) {
            (Some(generation), Some(reason)) => {
                cancel_deadline(&rig.ctx, SESSION_APP, generation, reason);
            }
            _ => found.push(format!("{at}: a cancel with no record or no known reason")),
        },
        "bind" => {
            if input["monitorStarted"] == json!(false) {
                match generation_of(rig) {
                    Some(generation) => {
                        stand_down_without_monitor(&rig.ctx, SESSION_APP, generation);
                    }
                    None => found.push(format!("{at}: no session record is held")),
                }
            }
        }
        "fire" => {
            // The timer's frame, delivered by hand as the TypeScript rig delivered it: the engine's own timer is held
            // by `gamelib-engine`'s tests. The effect hands its work to the session runtime.
            rig.deadline.fire(input["key"].as_str().unwrap_or_default());
            settle_past_engine_ops(&rig.quit, &rig.timeline).await;
            if step.result()["delivered"] != json!(true) {
                found.push(format!("{at}: the recording did not deliver the fire"));
            }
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
            // The user's Stop, whole: the launch record's bottle, helper and flag when it holds one, then the monitor.
            let app_id = input["appId"].as_str().unwrap_or(SESSION_APP);
            let stopped = stop_off_clock(&rig.ctx, app_id).await;
            settle().await;
            if let Some(answer) = step.result().get("answer") {
                if *answer != json!(stopped) {
                    found.push(format!(
                        "{at}: the stop answered {stopped}, the recording holds {answer}"
                    ));
                }
            }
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
    if recorded.get("monitors").is_some() && recorded["monitors"] != Value::Object(monitors.clone())
    {
        found.push(format!(
            "{at}: monitors {}, the recording holds {}",
            Value::Object(monitors),
            recorded["monitors"]
        ));
    }

    // The deadline rig's result: the deadlines and their states, the session record, the engine selection and the
    // monitor's phase, after the step.
    if recorded.get("deadlines").is_some() {
        // The TypeScript's `bridgeLaunchBottles` entry: the record's bottle while the session holds the launch.
        let record = rig.ctx.registry.launch_bottle(SESSION_APP);
        let phase = monitor_phase(&rig.ctx, SESSION_APP).map(|p| p.as_str());
        for (name, want, got) in [
            (
                "deadlines",
                &recorded["deadlines"],
                rig.deadline.deadline_states(),
            ),
            ("launchRecord", &recorded["launchRecord"], json!(record)),
            (
                "engineSelection",
                &recorded["engineSelection"],
                json!(rig.deadline.selection_name()),
            ),
            ("monitorPhase", &recorded["monitorPhase"], json!(phase)),
        ] {
            if *want != got {
                found.push(format!("{at}: {name} {got}, the recording holds {want}"));
            }
        }
    }

    // The deadline's frames are the recording's `emits`: handed to the scripted frontend in the order they were sent.
    for frame in rig.timeline.take_late() {
        let channel = frame["channel"].as_str().unwrap_or_default().to_string();
        Frontend::emit(&*rig.scripted, &channel, frame["args"].clone());
    }
    // What crossed a boundary, and the deadline's own frames, toast and dialog, in the recorded `effects` order. The
    // recorded list also names effects only the TypeScript rig could see (the monitor's stop, the record clearing); those
    // are held by the result members above.
    let order = rig.timeline.take_order();
    if let Some(effects) = recorded["effects"].as_array() {
        let wanted: Vec<&str> = effects
            .iter()
            .filter_map(Value::as_str)
            .filter(|e| e.starts_with("rust ") || e.starts_with("frame ") || *e == "toast")
            .collect();
        if wanted != order {
            found.push(format!(
                "{at}: effects {order:?}, the recording holds {wanted:?}"
            ));
        }
    }
    // The dialog: the same catalogue keys and English defaults, the game's title and the 180 s, the `didnt-start` tag.
    let dialogs = rig.deadline.take_dialogs();
    let translations = recorded["translations"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    match (dialogs.len(), translations.len()) {
        (0, 0) => {}
        (1, 2) => {
            let recorded_params = &translations[1]["params"];
            let shown = &dialogs[0]["params"];
            let tagged = recorded["logs"].as_array().is_some_and(|logs| {
                logs.iter().any(|l| {
                    l["message"].as_str().is_some_and(|m| {
                        m.contains(&format!(
                            "[engine-notice] appId={SESSION_APP} tag={DIDNT_START_KIND} "
                        ))
                    })
                })
            });
            let same = translations[0]["key"] == json!(DIDNT_START_TITLE_KEY)
                && translations[0]["default"] == json!(DIDNT_START_TITLE_DEFAULT)
                && translations[1]["key"] == json!(DIDNT_START_BODY_KEY)
                && translations[1]["default"] == json!(DIDNT_START_BODY_DEFAULT)
                && recorded_params["title"] == shown["title"]
                && recorded_params["seconds"] == shown["seconds"]
                && dialogs[0]["kind"] == json!(DIDNT_START_KIND)
                && tagged;
            if !same {
                found.push(format!(
                    "{at}: the dialog {}, the recording holds {}",
                    dialogs[0],
                    Value::Array(translations.clone())
                ));
            }
        }
        (shown, recorded_count) => found.push(format!(
            "{at}: {shown} dialog(s) shown, the recording holds {recorded_count} translation(s)"
        )),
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
    // `rust`, `emits` and `notifies`: each recorded entry made, in order, with its arguments, and none made that the
    // recording does not hold.
    if let Err(problems) = rig.scripted.finish() {
        found.extend(problems.into_iter().map(|p| format!("{at}: {p}")));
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
fn the_replayed_cases_are_exactly_the_recorded_family_and_its_ops_are_the_recorded_ones() {
    let (cases, manifest) = load_family(FAMILY).expect("the session_monitor family loads");
    assert!(
        cases.len() >= SESSION_MONITOR_FLOOR && manifest.floor >= SESSION_MONITOR_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {SESSION_MONITOR_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let ids: BTreeSet<String> = cases.iter().map(|c| c.id.clone()).collect();
    let replayed: BTreeSet<String> = REPLAYED.iter().map(|n| id_of(n)).collect();

    assert_eq!(
        replayed.len(),
        REPLAYED.len(),
        "REPLAYED names distinct cases"
    );
    let unreplayed: Vec<&String> = ids.difference(&replayed).collect();
    assert!(
        unreplayed.is_empty(),
        "recorded case(s) not in REPLAYED: {unreplayed:?}"
    );
    let unrecorded: Vec<&String> = replayed.difference(&ids).collect();
    assert!(
        unrecorded.is_empty(),
        "listed case(s) the family does not record: {unrecorded:?}"
    );
    assert_eq!(ids.len(), replayed.len(), "the family is exactly REPLAYED");

    // The recording did not grow or shrink: the ops of every case, and the steps they make.
    let mut family_ops: BTreeMap<String, usize> = BTreeMap::new();
    for case in &cases {
        for step in case.steps() {
            *family_ops.entry(step.op().to_string()).or_default() += 1;
        }
    }
    for (op, count) in OPS {
        assert_eq!(
            family_ops.get(op).copied().unwrap_or(0),
            count,
            "steps recorded for {op} across the family"
        );
    }
    assert_eq!(
        family_ops.values().sum::<usize>(),
        STEPS_TOTAL,
        "the recording grew or shrank: re-count the treatments"
    );
}

#[test]
fn the_session_monitor_goldens_replay_through_the_rust_monitor() {
    let (cases, manifest) = load_family(FAMILY).expect("the session_monitor family loads");
    let replayed: BTreeSet<String> = REPLAYED.iter().map(|n| id_of(n)).collect();
    // A case is replayed as a documented delta only when a step is treated differently from its recording: none is, so
    // a case that replays at all replays identically, and the table of deltas is empty.
    let deltas: Vec<&str> = Vec::new();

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
    assert_eq!(deltas, DELTAS, "the delta is exactly the documented cases");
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
    assert_eq!(
        steps, STEPS_TOTAL,
        "every recorded step replays: none is skipped"
    );
    assert_eq!(
        cases_replayed,
        cases.len(),
        "every recorded case replays: none is skipped"
    );
    report(FAMILY, cases_replayed, manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {cases_replayed} of {} cases ({steps} of {STEPS_TOTAL} steps)",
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
fn a_tampered_deadline_effect_fails_the_replay_naming_the_case() {
    const FIRED: &str = "deadline-fires-and-stops-the-session";
    // The kill's cap: a boundary call with other arguments than the recorded ones.
    let cap = tampered(FIRED, |v| {
        v["steps"][5]["rust"][0]["args"][0]["timeoutMs"] = json!(14_000);
    });
    assert!(cap.iter().all(|m| m.contains(&id_of(FIRED))), "{cap:?}");
    assert!(
        cap.iter().any(|m| m.contains("steambridge_bottle_stop")),
        "{cap:?}"
    );
    // The recorded order of the effects: the helper stopped before the bottle.
    let order = tampered(FIRED, |v| {
        v["steps"][5]["result"]["effects"]
            .as_array_mut()
            .expect("the effects")
            .swap(1, 2);
    });
    assert!(order.iter().any(|m| m.contains("effects")), "{order:?}");
    // The dialog's seconds, and a record the fire left behind.
    let seconds = tampered(FIRED, |v| {
        v["steps"][5]["result"]["translations"][1]["params"]["seconds"] = json!(90);
    });
    assert!(seconds.iter().any(|m| m.contains("dialog")), "{seconds:?}");
    let record = tampered(FIRED, |v| {
        v["steps"][5]["result"]["launchRecord"] = json!("GameLibSteamBridge-206060");
    });
    assert!(
        record.iter().any(|m| m.contains("launchRecord")),
        "{record:?}"
    );
    // A frame the deadline never sent.
    let frame = tampered(FIRED, |v| {
        v["steps"][5]["emits"]
            .as_array_mut()
            .expect("the emits")
            .pop();
    });
    assert!(frame.iter().any(|m| m.contains("emits")), "{frame:?}");
}

#[test]
fn a_tampered_cancel_supersede_or_unknown_key_fails_the_replay_naming_the_case() {
    // A second cancel of one deadline that the recording says reached the engine: the Rust makes no such call.
    let second = tampered("deadline-cancelled-launcher-exited", |v| {
        v["steps"][5]["rust"] = json!([{
            "channel": "engine_deadline_cancel",
            "args": [{ "key": SESSION_APP, "reason": "first-match" }],
            "reply": true,
        }]);
    });
    assert!(
        second
            .iter()
            .all(|m| m.contains(&id_of("deadline-cancelled-launcher-exited"))),
        "{second:?}"
    );
    assert!(
        second.iter().any(|m| m.contains("engine_deadline_cancel")),
        "{second:?}"
    );
    // A superseded deadline the recording still calls armed.
    let superseded = tampered("deadline-superseded-by-a-new-arm", |v| {
        v["steps"][3]["result"]["deadlines"][0]["state"] = json!("armed");
    });
    assert!(
        superseded.iter().any(|m| m.contains("deadlines")),
        "{superseded:?}"
    );
    // A fire that does reach an armed deadline runs effects the recording does not hold.
    let reached = tampered("deadline-fired-unknown-key-ignored", |v| {
        v["steps"][3]["input"]["key"] = json!(SESSION_APP);
    });
    assert!(
        reached
            .iter()
            .any(|m| m.contains("the recording holds no further call")),
        "{reached:?}"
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

/// `session_monitor/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason (none).
#[test]
fn the_documented_session_monitor_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join(FAMILY)
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("session_monitor/deltas.json exists");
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

#[test]
fn a_tampered_stop_fails_the_replay_naming_the_case() {
    const OWN: &str = "stop-bridge-session-own-bottle";
    // The bottle stop with other facts than the record's, and one the Rust never makes.
    let facts = tampered(OWN, |v| {
        v["steps"][3]["rust"][0]["args"][0]["facts"]["registeredWineserverBin"] =
            json!("/engines/wine/bin/wineserver");
    });
    assert!(facts.iter().all(|m| m.contains(&id_of(OWN))), "{facts:?}");
    assert!(
        facts.iter().any(|m| m.contains("steambridge_bottle_stop")),
        "{facts:?}"
    );
    let extra = tampered(OWN, |v| {
        v["steps"][3]["rust"]
            .as_array_mut()
            .expect("the rust calls")
            .push(json!({
                "channel": "steambridge_bottle_stop",
                "args": [{ "appId": SESSION_APP, "mode": "kill" }],
                "reply": { "killed": true },
            }));
    });
    assert!(!extra.is_empty(), "{extra:?}");
    // The recorded order of the crossings: the helper stopped before the bottle.
    let order = tampered(OWN, |v| {
        v["steps"][3]["result"]["effects"]
            .as_array_mut()
            .expect("the effects")
            .swap(0, 2);
    });
    assert!(order.iter().any(|m| m.contains("effects")), "{order:?}");
    // The answer, and a launch record the Stop left behind.
    let answer = tampered(OWN, |v| v["steps"][3]["result"]["answer"] = json!(false));
    assert!(
        answer.iter().any(|m| m.contains("the stop answered")),
        "{answer:?}"
    );
    let record = tampered(OWN, |v| {
        v["steps"][3]["result"]["launchRecord"] = json!("GameLibSteamBridge-206060");
    });
    assert!(
        record.iter().any(|m| m.contains("launchRecord")),
        "{record:?}"
    );
    // The foreign bottle refused: a recording that has the Rust stop it (a call the refusal never makes).
    let foreign = tampered("stop-bridge-session-foreign-bottle-refused", |v| {
        v["steps"][3]["rust"]
            .as_array_mut()
            .expect("the rust calls")
            .insert(
                0,
                json!({
                    "channel": "steambridge_bottle_stop",
                    "args": [{ "appId": SESSION_APP, "mode": "stop" }],
                    "reply": { "status": "stopped" },
                }),
            );
    });
    assert!(
        foreign
            .iter()
            .any(|m| m.contains("steambridge_helper_stop")),
        "{foreign:?}"
    );
    // The Stop of nothing answering true.
    let nothing = tampered("stop-with-nothing-running-answers-false", |v| {
        v["steps"][0]["result"]["answer"] = json!(true);
    });
    assert!(
        nothing.iter().any(|m| m.contains("the stop answered")),
        "{nothing:?}"
    );
}
