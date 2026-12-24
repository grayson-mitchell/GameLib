//! The `session_reactions` family (97.2-07) replayed through `gamelib_steambridge::session::reactions`: the bridge session
//! reactions' state machine, held to the goldens `steamBridgeSessionReactions.oracle.test.ts` recorded from the real
//! `createReactions` (`bridgeSessionReactions.ts`) over a fake clock.
//!
//! **What a recorded step is.** One case is one step `{ op: "reactions", input, result }`. `input` is `{ appId, arms,
//! generation, push, events, endAtMs }`: the launch's arms, the session generation it was bound to, what the engine's
//! exit-notice push answers (`true`, `false`, or `"refuse"`), the frames in delivery order (`at` is the virtual time, `frame`
//! the event and its members, and an event may name another `generation` or `appId` to be a stranger's) and the time the
//! recording ends. `result` is `{ effects, logs }`: the calls the reactions made in order, each stamped `at`, and the lines
//! they logged, each stamped `at` and `after` (how many effects had been made when it was logged).
//!
//! **How a step is replayed.** On a current-thread tokio runtime whose clock is paused (`start_paused`), through a
//! [`ReactionsTable`] keyed by `(app, generation)`: the replay sleeps to each event's time and hands the event to the
//! reactions the table finds for it, so a stranger's event reaches nothing. The recording `ReactionEffects` stamps each call
//! with the paused clock; a capturing logger stamps each line the same way. The overlay's exit report runs the production
//! [`report_overlay_exit_with`] over recording ports, so the push, the pushed line, the notification and their English text
//! are the shipped ones, held to the recording. Each event is delivered as the session's own sites will deliver it: the
//! without-Steam early exit's elapsed time is decided here from the first match or the spawn, with
//! `head::notices::is_direct_launch_early_exit`, for a stop on its own, exactly as `session/effects.rs`' stop site does.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step can
//! never be skipped.
//!
//! **A structural difference, not a behaviour delta.** The TypeScript adopts a session's generation from the first event that
//! names one newer than the replaced launch's; the Rust reactions are keyed by `(app, generation)` at launch, so an event for
//! any other key finds nothing. The recording binds the generation, as production does, so no case records the adoption.
//!
//! **Deltas** (`session_reactions/deltas.json`, [`DELTAS`] is derived from the recordings): `thrown-text` (RESEARCH delta 3,
//! T-28-04). The TypeScript logged a refused exit push's thrown error after `could not be pushed:`; the Rust logs the line
//! without it. A case that records the thrown text carries the delta, and the replay compares that line up to the colon.
//!
//! **No run evidence.** The recordings predate `RunEvidence` (quick 261224-e7i), so every stop is delivered with
//! `RunEvidence::default()`, which is exactly the recorded rule.
//!
//! No unix gate: the replay opens no path.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::thread::ThreadId;
use std::time::Duration;

use common::{load_family_in, report, Case, Step, BASE_MS};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::head::notices::{is_direct_launch_early_exit, normalise_cause};
use gamelib_steambridge::head::ports::NoticePorts;
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::steps::{OverlayStatePort, PushRefused};
use gamelib_steambridge::session::reactions::{
    report_overlay_exit_with, ReactionEffects, ReactionPlan, Reactions, ReactionsTable,
    OVERLAY_EXIT_GRACE_MS,
};
use gamelib_steambridge::session::registry::{Generation, Registry, RunEvidence};
use serde_json::{json, Map, Value};
use tokio::time::Instant;

const FAMILY: &str = "session_reactions";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const SESSION_REACTIONS_FLOOR: usize = 46;

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The recording: effects and log lines, stamped with the paused clock
// ---------------------------------------------------------------------------------------------

/// What one replay has seen so far.
struct Rec {
    /// The paused clock's zero and the replay's own thread, set while a replay runs. A replay is a current-thread runtime, so a
    /// line from outside one, or from a test on another thread meanwhile, is not taken.
    replay: Option<(Instant, ThreadId)>,
    effects: Vec<Value>,
    logs: Vec<Value>,
}

static REC: Mutex<Rec> = Mutex::new(Rec {
    replay: None,
    effects: Vec::new(),
    logs: Vec::new(),
});
static INSTALL: Once = Once::new();
/// One replay at a time: a step takes exactly the lines it made.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn elapsed_ms(rec: &Rec) -> Option<u64> {
    rec.replay
        .filter(|(_, thread)| *thread == std::thread::current().id())
        .map(|(s, _)| u64::try_from((Instant::now() - s).as_millis()).expect("a time"))
}

/// Starts an empty recording for a replay on this thread.
fn begin_recording(started: Instant) {
    *locked(&REC) = Rec {
        replay: Some((started, std::thread::current().id())),
        effects: Vec::new(),
        logs: Vec::new(),
    };
}

fn effect(kind: &str, fields: Value) {
    let mut rec = locked(&REC);
    let Some(at) = elapsed_ms(&rec) else { return };
    let mut call = json!({ "at": at, "kind": kind });
    if let (Some(call), Some(fields)) = (call.as_object_mut(), fields.as_object()) {
        call.extend(fields.clone());
    }
    rec.effects.push(call);
}

fn log_line(level: &str, line: &str) {
    let mut rec = locked(&REC);
    let Some(at) = elapsed_ms(&rec) else { return };
    let after = rec.effects.len();
    rec.logs
        .push(json!({ "at": at, "level": level, "line": line, "after": after }));
}

/// A process-wide capture of every log line a replay writes.
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let level = match record.level() {
            log::Level::Error | log::Level::Warn => "warn",
            _ => "info",
        };
        log_line(level, &record.args().to_string());
    }
    fn flush(&self) {}
}

fn install_capture() {
    INSTALL.call_once(|| {
        log::set_logger(&Capture).expect("install the capturing logger");
        log::set_max_level(log::LevelFilter::Info);
    });
}

/// [`NoticePorts`] that sends nothing anywhere: a toast is a recorded `notify`, a line is a recorded log line, and the
/// catalogue answers the inline English (what the recorder's catalogue held for the two keys).
struct ReplayNotices;

impl NoticePorts for ReplayNotices {
    fn copy(&self, _key: &str, default: &str, _params: &Map<String, Value>) -> String {
        default.to_string()
    }
    fn info(&self, line: &str) {
        log_line("info", line);
    }
    fn warn(&self, line: &str) {
        log_line("warn", line);
    }
    fn notify(&self, title: &str, body: &str) {
        effect("notify", json!({ "title": title, "body": body }));
    }
    fn raise_main_window(&self) {}
    fn new_ack_id(&self) -> String {
        "ack".to_string()
    }
    fn track_ack(&self, _ack_id: &str, _line_prefix: &str) {}
    fn show_dialog(&self, _title: &str, _message: &str, _ack_id: &str) -> bool {
        false
    }
    fn claim_drm_notice(&self, _key: &str) -> bool {
        true
    }
    fn send_frame(&self, _channel: &str, _payload: Value) {}
    fn send_status(&self, _payload: Value) {}
    fn library_title(&self, _app_id: &str) -> String {
        String::new()
    }
    fn next_notice_seq(&self) -> Result<Value, String> {
        Err("not scripted".to_string())
    }
    fn notice_seq_last(&self) -> f64 {
        0.0
    }
    fn set_notice_seq_last(&self, _last: f64) {}
}

/// What the engine's exit-notice push answers, from the case's `push`.
#[derive(Clone, Copy)]
enum PushAnswer {
    Pushed(bool),
    Refused,
}

/// [`OverlayStatePort`] that records the exit push and answers the case's `push`.
struct ReplayState {
    answer: PushAnswer,
}

impl OverlayStatePort for ReplayState {
    fn publish_overlay_notice(
        &self,
        _app_id: String,
        _step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        Box::pin(async { Ok(false) })
    }

    fn publish_overlay_exit_notice(&self, app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        effect("exit-push", json!({ "runner": "steam", "appName": app_id }));
        let answer = match self.answer {
            PushAnswer::Pushed(published) => Ok(published),
            PushAnswer::Refused => Err(PushRefused),
        };
        Box::pin(async move { answer })
    }
}

/// The recording [`ReactionEffects`].
struct RecordingEffects {
    state: Arc<ReplayState>,
}

impl ReactionEffects for RecordingEffects {
    fn relog_drm_trace(&self, app_id: &str, trace: &Path) {
        effect(
            "relog",
            json!({ "appId": app_id, "traceFile": trace.to_string_lossy() }),
        );
    }

    fn start_attach_watch(&self, app_id: &str, launch_started_ms: i64, timeout_ms: u64) {
        effect(
            "attach-watch",
            json!({ "appId": app_id, "launchStartedAt": launch_started_ms, "timeoutMs": timeout_ms }),
        );
    }

    fn report_overlay_exit(&self, app_id: &str) -> BoxFuture<()> {
        let state = Arc::clone(&self.state);
        let app_id = app_id.to_string();
        Box::pin(async move { report_overlay_exit_with(&ReplayNotices, &*state, &app_id).await })
    }

    fn report_direct_launch_early_exit(&self, app_id: &str, elapsed_ms: u64) {
        effect(
            "direct-early-exit",
            json!({ "appId": app_id, "route": "bridge", "elapsedMs": elapsed_ms }),
        );
    }

    fn push_direct_launch_failed(&self, app_id: &str) {
        effect(
            "direct-notice",
            json!({ "appId": app_id, "notice": "direct-launch-failed" }),
        );
    }

    fn notify_drm_launch_failed(&self, app_id: &str, failure: &str) {
        effect(
            "drm-notice",
            json!({
                "appId": app_id,
                "step": "bottle-stage",
                "cause": normalise_cause(&format!("wine launch failed: {failure}")),
            }),
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("member `{key}` is not text"))
}

fn number(v: &Value, key: &str) -> Result<u64, String> {
    v[key]
        .as_u64()
        .ok_or_else(|| format!("member `{key}` is not a number"))
}

/// The generations 1 to 6, as the registry hands them out.
fn generations() -> Vec<Generation> {
    let shutdown = Shutdown::new();
    let registry = Registry::new();
    (1..=6)
        .map(|_| {
            registry
                .begin(&shutdown, "generations", "bottle", BottleFacts::default())
                .generation
        })
        .collect()
}

fn plan_of(arms: &Value) -> ReactionPlan {
    ReactionPlan {
        drm_trace: arms["drm"]["traceFile"].as_str().map(PathBuf::from),
        overlay: arms["overlay"].as_bool().unwrap_or(false),
        without_steam: arms["withoutSteam"].as_bool().unwrap_or(false),
        // The recorder's `Date.now()` default for a launch that names none.
        launch_started_ms: arms["launchStartedAt"]
            .as_i64()
            .unwrap_or_else(|| i64::try_from(BASE_MS).expect("a time")),
    }
}

/// What the session's own stop site knows when it delivers a stop: the spawn and the first match, in session time.
#[derive(Default)]
struct StopSite {
    spawned_ms: Option<u64>,
    first_match_ms: Option<u64>,
}

impl StopSite {
    /// How long the game ran when that was under the without-Steam early-exit window: for a stop on its own, from the first
    /// match else the spawn (`session/effects.rs`).
    fn early_exit_ms(&self, at_ms: u64, ended_on_its_own: bool) -> Option<u64> {
        if !ended_on_its_own {
            return None;
        }
        let started = self.first_match_ms.or(self.spawned_ms)?;
        #[allow(clippy::cast_precision_loss)]
        is_direct_launch_early_exit(started as f64, at_ms as f64).then(|| at_ms - started)
    }
}

/// Delivers one recorded event to the reactions the table holds for it, if any.
async fn deliver(
    table: &ReactionsTable,
    gens: &[Generation],
    input: &Value,
    event: &Value,
    site: &mut StopSite,
) -> Result<(), String> {
    let app = event["appId"]
        .as_str()
        .or_else(|| input["appId"].as_str())
        .ok_or("no appId")?;
    let generation = event["generation"]
        .as_u64()
        .or_else(|| input["generation"].as_u64())
        .ok_or("no generation")?;
    let index = usize::try_from(generation).map_err(|e| e.to_string())? - 1;
    let key = *gens.get(index).ok_or("generation out of range")?;
    // A stranger's event (another app, another generation) reaches nothing.
    let Some(reactions) = table.get(app, key) else {
        return Ok(());
    };
    let at = number(event, "at")?;
    let frame = &event["frame"];
    match text(frame, "event")? {
        "spawned" => {
            site.spawned_ms = Some(at);
            reactions.on_spawned(at, frame["monitored"].as_bool().ok_or("monitored")?);
        }
        "first-match" => {
            site.first_match_ms.get_or_insert(at);
            reactions.on_first_match(at);
        }
        "launcher-settled" => {
            let code = frame["wrapperCode"]
                .as_i64()
                .map(|c| i32::try_from(c).expect("a wrapper code"));
            reactions.on_launcher_settled(code).await;
        }
        "stopped" => {
            let own = frame["endedOnItsOwn"].as_bool().ok_or("endedOnItsOwn")?;
            reactions
                .on_stopped(at, own, site.early_exit_ms(at, own), RunEvidence::default())
                .await;
        }
        "launch-failed" => reactions.on_launch_failed(text(frame, "failure")?).await,
        other => return Err(format!("event `{other}` is not one this replay knows")),
    }
    Ok(())
}

/// One step: the case's events through the reactions on a paused clock, answered as `{ effects, logs }`.
fn run_step(input: &Value) -> Result<Value, String> {
    install_capture();
    let answer = match &input["push"] {
        Value::Bool(published) => PushAnswer::Pushed(*published),
        Value::String(word) if word == "refuse" => PushAnswer::Refused,
        other => return Err(format!("push `{other}` is not one this replay knows")),
    };
    let events = input["events"].as_array().ok_or("events is not a list")?;
    let end_at = number(input, "endAtMs")?;
    let app = text(input, "appId")?.to_string();
    let gens = generations();
    let case_generation = gens
        .get(usize::try_from(number(input, "generation")?).map_err(|e| e.to_string())? - 1)
        .copied()
        .ok_or("generation out of range")?;

    let _one = locked(&ONE_AT_A_TIME);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .map_err(|e| e.to_string())?;
    let shutdown = Shutdown::new();
    let outcome: Result<(), String> = runtime.block_on(async {
        let started = Instant::now();
        begin_recording(started);
        let effects = Arc::new(RecordingEffects {
            state: Arc::new(ReplayState { answer }),
        });
        let reactions = Reactions::new(
            &app,
            plan_of(&input["arms"]),
            effects,
            shutdown.clone(),
            tokio::runtime::Handle::current(),
        );
        let table = ReactionsTable::new();
        table.insert(&app, case_generation, reactions);
        let mut site = StopSite::default();
        for event in events {
            tokio::time::sleep_until(started + Duration::from_millis(number(event, "at")?)).await;
            deliver(&table, &gens, input, event, &mut site).await?;
        }
        tokio::time::sleep_until(started + Duration::from_millis(end_at)).await;
        Ok(())
    });
    let mut rec = locked(&REC);
    rec.replay = None;
    outcome?;
    // Nothing is held once the recording has run to its end.
    let held = shutdown.drain(Duration::ZERO);
    if !held.is_empty() {
        return Err(format!("still registered at the end: {held:?}"));
    }
    Ok(json!({ "effects": rec.effects, "logs": rec.logs }))
}

/// The recorded lines with the thrown text cut off the refused push's warning (delta `thrown-text`).
fn normalised_logs(recorded: &Value) -> Vec<Value> {
    recorded["logs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|entry| {
            let mut entry = entry.clone();
            if let Some(line) = entry["line"].as_str() {
                if let Some(cut) = line.find("could not be pushed: ") {
                    entry["line"] = json!(&line[..cut + "could not be pushed".len()]);
                }
            }
            entry
        })
        .collect()
}

fn differs(here: &str, what: &str, found: &Value, recorded: &Value) -> Vec<String> {
    if found == recorded {
        Vec::new()
    } else {
        vec![format!(
            "{here}: {what}: found {found}, recorded {recorded}"
        )]
    }
}

fn replay_reactions(here: &str, step: &Step) -> Result<Vec<String>, String> {
    let found = run_step(step.input())?;
    let recorded = step.result();
    let mut problems = Vec::new();
    problems.extend(differs(
        here,
        "the effects",
        &found["effects"],
        &recorded["effects"],
    ));
    problems.extend(differs(
        here,
        "the log lines",
        &found["logs"],
        &json!(normalised_logs(recorded)),
    ));
    Ok(problems)
}

/// One step's differences from its recording.
fn replay_step(case: &str, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{case} step {index} ({})", step.op());
    let outcome = match step.op() {
        "reactions" => replay_reactions(&here, step),
        other => Err(format!("op `{other}` is not one this replay knows")),
    };
    match outcome {
        Ok(found) => found,
        Err(why) => vec![format!("{here}: {why}")],
    }
}

/// A case's differences from its recording, naming the case.
fn replay_case(case: &Case) -> Result<usize, Vec<String>> {
    let steps = case.steps();
    let mut problems = Vec::new();
    if steps.is_empty() {
        problems.push(format!("{}: the case records no step", case.id));
    }
    for (index, step) in steps.iter().enumerate() {
        problems.extend(replay_step(&case.id, index, step));
    }
    if problems.is_empty() {
        Ok(steps.len())
    } else {
        Err(problems)
    }
}

#[test]
fn the_session_reactions_goldens_replay_through_the_rust_state_machine() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the session_reactions family loads");
    assert!(
        cases.len() >= SESSION_REACTIONS_FLOOR && manifest.floor >= SESSION_REACTIONS_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {SESSION_REACTIONS_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut failures: Vec<String> = Vec::new();
    let mut steps = 0;
    for case in &cases {
        match replay_case(case) {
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

/// The replay can fail (82 D-05): a recording with one effect's time tampered with is reported naming the case.
#[test]
fn a_tampered_recording_fails_the_replay_naming_the_case() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.value["steps"][0]["result"]["effects"][0].is_object())
        .expect("a case with an effect");
    case.value["steps"][0]["result"]["effects"][0]["at"] = json!(987_654);
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems
            .iter()
            .all(|m| m.contains(&case.id) && m.contains("the effects")),
        "{problems:?}"
    );
}

/// The replay holds the log lines too: one recorded line tampered with is reported.
#[test]
fn a_tampered_log_line_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.value["steps"][0]["result"]["logs"][0].is_object())
        .expect("a case with a log line");
    case.value["steps"][0]["result"]["logs"][0]["line"] = json!("something else");
    let problems = replay_case(&case).expect_err("a changed log line must fail");
    assert!(problems.iter().any(|m| m.contains("the log lines")));
}

/// The production tests below log through the same process-wide logger while a replay runs, so a line from another thread is
/// not the replay's.
#[test]
fn a_line_from_another_thread_is_not_taken_into_a_replay() {
    install_capture();
    let _one = locked(&ONE_AT_A_TIME);
    begin_recording(Instant::now());
    log::info!("the replay's own line");
    std::thread::spawn(|| log::info!("a neighbour's line"))
        .join()
        .expect("the neighbour logs");
    let mut rec = locked(&REC);
    rec.replay = None;
    let lines: Vec<&str> = rec.logs.iter().filter_map(|l| l["line"].as_str()).collect();
    assert_eq!(lines, ["the replay's own line"]);
}

/// An op the replay does not know is a failure, not a skip.
#[test]
fn an_unknown_op_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases.into_iter().next().expect("a recorded case");
    case.value["steps"][0]["op"] = json!("something_else");
    let problems = replay_case(&case).expect_err("an unknown op must fail the replay");
    assert!(problems
        .iter()
        .any(|m| m.contains("not one this replay knows")));
}

/// Whether a recorded step holds a refused push's thrown text.
fn holds_thrown_text(step: &Step) -> bool {
    step.result()["logs"].as_array().is_some_and(|lines| {
        lines.iter().any(|l| {
            l["line"]
                .as_str()
                .is_some_and(|t| t.contains("could not be pushed: "))
        })
    })
}

/// `deltas.json` names exactly the cases whose recording holds a refused push's thrown text (delta `thrown-text`).
#[test]
fn deltas_json_names_exactly_the_cases_that_record_thrown_text() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let with_text: BTreeSet<String> = cases
        .iter()
        .filter(|c| c.steps().iter().any(holds_thrown_text))
        .map(|c| c.id.clone())
        .collect();
    let path = golden_root().join(FAMILY).join("deltas.json");
    let named: BTreeSet<String> = if with_text.is_empty() {
        assert!(!path.exists(), "deltas.json names a case nothing records");
        BTreeSet::new()
    } else {
        let text = std::fs::read_to_string(&path).expect("deltas.json is there");
        let v: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
        let map = v.as_object().expect("deltas.json is an object");
        for (id, reason) in map {
            assert!(
                reason.as_str().is_some_and(|r| !r.trim().is_empty()),
                "delta {id} has no reason"
            );
        }
        map.keys().cloned().collect()
    };
    assert_eq!(
        named, with_text,
        "deltas.json and the recordings name different cases"
    );
}

/// The grace is the TypeScript's 3 s.
#[test]
fn the_grace_is_three_seconds() {
    assert_eq!(OVERLAY_EXIT_GRACE_MS, 3000);
}

// ---------------------------------------------------------------------------------------------
// The production effects (97.2-07, Task 3)
// ---------------------------------------------------------------------------------------------
//
// `ProdReactionEffects` does each effect through code that already exists: the head's notices, the overlay's state port,
// `relog_drm_trace` and the attach watch. Each method is held here over the shared doubles (`RecordingNotices`,
// `RecordingOverlayState`) and a scripted tail reader, with nothing sent anywhere.

mod prod_effects {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::locked;
    use crate::common::drm_setup::RecordingNotices;
    use crate::common::overlay_steps::{Recorder, RecordingOverlayState};
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steambridge::bottled::waiting::LocalZone;
    use gamelib_steambridge::overlay::attach_watch::{AttachWatchPorts, TAIL_BYTES};
    use gamelib_steambridge::session::reactions::{
        ProdReactionEffects, ReactionEffects, OVERLAY_EXIT_BODY_DEFAULT, OVERLAY_EXIT_TITLE_DEFAULT,
    };
    use serde_json::{json, Value};

    struct Utc;

    impl LocalZone for Utc {
        fn offset_secs(&self, _unix_secs: i64) -> i64 {
            0
        }
    }

    /// A tail reader that never matches and notes each read.
    #[derive(Default)]
    struct Reads {
        paths: Mutex<Vec<PathBuf>>,
    }

    impl AttachWatchPorts for Reads {
        fn read_tail(&self, path: &Path, max: u64) -> String {
            assert_eq!(max, TAIL_BYTES, "a read asks for the bounded tail");
            locked(&self.paths).push(path.to_path_buf());
            String::new()
        }

        fn zone(&self) -> &dyn LocalZone {
            &Utc
        }
    }

    struct Rig {
        effects: ProdReactionEffects,
        notices: Arc<RecordingNotices>,
        recorder: Arc<Recorder>,
        reads: Arc<Reads>,
        shutdown: Shutdown,
    }

    /// The effects over the doubles; `push` answers the engine's exit-notice push (`true`, `false` or a refusal object).
    fn rig(push: Value) -> Rig {
        let notices = Arc::new(RecordingNotices::default());
        let recorder = Recorder::new();
        let state = RecordingOverlayState::new(
            recorder.clone(),
            &[json!({ "kind": "publish-notice", "reply": push })],
        );
        let reads = Arc::new(Reads::default());
        let shutdown = Shutdown::new();
        let effects = ProdReactionEffects {
            notices: notices.clone(),
            state,
            watch: reads.clone(),
            user_home: PathBuf::from("/h"),
            shutdown: shutdown.clone(),
            handle: tokio::runtime::Handle::current(),
        };
        Rig {
            effects,
            notices,
            recorder,
            reads,
            shutdown,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_exit_report_pushes_then_logs_then_notifies() {
        let rig = rig(json!(true));
        rig.effects.report_overlay_exit("206060").await;
        let calls = rig.recorder.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0]["kind"], "publish-notice");
        assert_eq!(
            calls[0]["request"],
            json!({ "runner": "steam", "appName": "206060" })
        );
        assert_eq!(
            *locked(&rig.notices.infos),
            vec![
                "SteamGame: appId 206060 overlay exit notice surface=in-app pushed=true"
                    .to_string()
            ]
        );
        assert_eq!(
            *locked(&rig.notices.toasts),
            vec![(
                OVERLAY_EXIT_TITLE_DEFAULT.to_string(),
                OVERLAY_EXIT_BODY_DEFAULT.to_string()
            )]
        );
        assert!(locked(&rig.notices.warns).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_push_still_notifies_and_logs_no_thrown_text() {
        let rig = rig(json!({ "reject": "boom at /Users/someone/secret" }));
        rig.effects.report_overlay_exit("206060").await;
        assert_eq!(
            *locked(&rig.notices.warns),
            vec!["SteamGame: appId 206060 overlay exit notice could not be pushed".to_string()]
        );
        assert_eq!(
            *locked(&rig.notices.infos),
            vec![
                "SteamGame: appId 206060 overlay exit notice surface=in-app pushed=false"
                    .to_string()
            ]
        );
        assert_eq!(locked(&rig.notices.toasts).len(), 1);
        let everything = format!(
            "{:?}{:?}",
            locked(&rig.notices.warns),
            locked(&rig.notices.infos)
        );
        assert!(!everything.contains("/Users/"), "{everything}");
    }

    #[tokio::test(start_paused = true)]
    async fn the_early_exit_and_the_failed_push_are_the_heads_lines_and_frame() {
        let rig = rig(json!(true));
        rig.effects.report_direct_launch_early_exit("206060", 4800);
        rig.effects.push_direct_launch_failed("206060");
        assert_eq!(
            *locked(&rig.notices.infos),
            vec![
                "launch without Steam: appId 206060 (kind bridge) ended 4800 ms after start, under the 15000 ms early-exit window; it probably needs the Steam app".to_string(),
                "launch without Steam notice direct-launch-needs-steam pushed for appId 206060 (surface=in-app)".to_string(),
                "launch without Steam notice direct-launch-failed pushed for appId 206060 (surface=in-app)".to_string(),
            ]
        );
        let frames = locked(&rig.notices.frames).clone();
        assert_eq!(frames.len(), 2);
        for (frame, kind) in frames
            .iter()
            .zip(["direct-launch-needs-steam", "direct-launch-failed"])
        {
            assert_eq!(frame.0, "steamRequestNotice");
            assert_eq!(frame.1["appId"], "206060");
            assert_eq!(frame.1["kind"], kind);
            assert!(frame.1["seq"].is_number());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_drm_launch_failure_shows_the_bottle_stage_notice_once() {
        let rig = rig(json!(true));
        rig.effects
            .notify_drm_launch_failed("206060", "wine-launch-failed");
        rig.effects
            .notify_drm_launch_failed("206060", "wine-spawn-failed");
        // Both attempts log the notice line; the latch lets the first one show the toast.
        assert_eq!(rig.notices.notice_lines().len(), 2);
        let toasts = locked(&rig.notices.toasts).clone();
        assert_eq!(toasts.len(), 1, "{toasts:?}");
        assert!(
            toasts[0]
                .1
                .contains("wine launch failed: wine-launch-failed"),
            "{toasts:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_relog_logs_what_the_trace_reader_answers_on_a_blocking_thread() {
        let rig = rig(json!(true));
        rig.effects
            .relog_drm_trace("206060", Path::new("/nonexistent/gamelib/trace"));
        // The read holds its name on the shutdown until it ends.
        let held = rig.shutdown.drain(Duration::from_secs(10));
        assert!(held.is_empty(), "{held:?}");
        assert_eq!(
            *locked(&rig.notices.infos),
            vec![
                "SteamGame: DRM trace for appId 206060 not relogged (missing: no trace file)"
                    .to_string()
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_attach_watch_reads_mac_steams_console_log_under_the_home_for_the_given_timeout() {
        let rig = rig(json!(true));
        rig.effects
            .start_attach_watch("206060", 1_795_953_600_000, 3000);
        tokio::time::sleep(Duration::from_secs(10)).await;
        let paths = locked(&rig.reads.paths).clone();
        // `ceil(3000 / 1000)` reads, each of Mac Steam's console log under the given home.
        assert_eq!(paths.len(), 3, "{paths:?}");
        for path in &paths {
            assert_eq!(
                path,
                Path::new("/h/Library/Application Support/Steam/logs/console_log.txt")
            );
        }
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
    }
}
