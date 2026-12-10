//! The `other_session` family (96-09) replayed through `helper::other_session` over a scripted helper run and a
//! virtual clock (96-10, D-02, SC1): the recorded TypeScript `otherSessionPlaying.ts` and `playHere.ts`.
//!
//! Each case is a list of steps over one helper context (a scripted [`HelperRun`], a virtual clock, a recording
//! frontend and opener). A step is one of: `read` (`read_other_session`), `guard` (`LaunchGuard::check`, one guard
//! per appId for the whole case, as the TS made one `createOtherSessionGuard` per launch), `kick`
//! (`kick_other_session`) and `playHere` (`play_here_value`, the renderer's untyped argument). Each step's input
//! names the platform, whether the helper exists and the `GAMELIB_STEAM_OTHER_SESSION_CHECK` value, which the
//! replay applies to the context. After each step the test compares what the recording holds: the answer, the
//! helper runs (argv with the helper path spelled `<HELPER>`, and the bound), the log lines with their level, the
//! virtual time the step ended at and, for a guard, the time it settled at. Nothing reached the frontend, the
//! bus, the opener or a file. An op this file does not know fails the replay.
//!
//! One difference from the recording is deliberate and listed in `other_session/deltas.json`, each case with its
//! reason and a tag the replay checks:
//!
//! - `[run-rejects]`: a recorded run that rejects (the TS test seam threw). A [`HelperRun`] cannot throw: a spawn
//!   failure is `code: None` with empty output, which is also what the TS production runner
//!   (`createSteamInstallAppRun`) turned every throw into, and that path logs its "exit null, no result line"
//!   line. The verdict and the answer are the recorded ones; the replay adds that line to the expected logs.
//!
//! A case is listed iff the replay needed this transform to make it equal, so a listed case that did not need it
//! and a needed one nobody listed both fail. Anything else that differs is a bug in the port, not a delta (the
//! standing rule: fix the quirk, do not copy it).
//!
//! The logger is process-wide, so every test that replays takes `TURN` and reads only what it captured.

mod common;
mod helper_ports;

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::Duration;

use common::{load_family, report, Case};
use gamelib_steambridge::helper::other_session::{
    kick_other_session, play_here_value, read_other_session, KickResult, LaunchGuard,
};
use gamelib_steambridge::helper::ports::{HelperClock, HelperCtx};
use gamelib_steaminstall::ports::{HelperOutput, HelperRun};
use helper_ports::{
    helper_ctx_with, RecordingFrontend, RecordingOpener, ScriptedSpawner, VirtualClock,
};
use serde_json::{json, Value};

/// The floor this test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const OTHER_SESSION_FLOOR: usize = 36;

/// The packaged helper the recording's `<HELPER>` stands for.
const HELPER_BIN: &str = "/fixed/bin/steam-bridge-helper";

/// The tag a delta reason carries.
const TAG_RUN_REJECTS: &str = "run-rejects";

/// The line `read_other_session` logs for a run with no exit code and no output.
const NO_CODE_LINE: &str = "Steam other-session check: helper-failed (exit null, no result line)";

// ---------------------------------------------------------------------------------------------
// The capturing logger
// ---------------------------------------------------------------------------------------------

struct Capture;

static CAPTURE: Capture = Capture;
static CAPTURED: Mutex<Vec<(String, log::Level, String)>> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();
static TURN: Mutex<()> = Mutex::new(());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        locked(&CAPTURED).push((
            record.target().to_string(),
            record.level(),
            record.args().to_string(),
        ));
    }

    fn flush(&self) {}
}

fn install_logger() {
    INSTALL.call_once(|| {
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn clear_logs() {
    locked(&CAPTURED).clear();
}

/// What the crate logged since the last [`clear_logs`], as `{ level, message }`.
fn crate_logs() -> Vec<Value> {
    locked(&CAPTURED)
        .iter()
        .filter(|(target, _, _)| target.starts_with("gamelib_steambridge"))
        .map(|(_, level, message)| {
            let level = match level {
                log::Level::Info => "info",
                log::Level::Warn => "warn",
                _ => "other",
            };
            json!({ "level": level, "message": message })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The scripted helper run
// ---------------------------------------------------------------------------------------------

/// Answers each run with the next recorded reply of the step and records its argv and bound.
#[derive(Default)]
struct ScriptedRun {
    replies: Mutex<VecDeque<Value>>,
    calls: Mutex<Vec<(Vec<String>, u64)>>,
    rejected: AtomicUsize,
}

impl ScriptedRun {
    fn begin(&self, spawns: &[Value]) {
        *locked(&self.replies) = spawns.iter().map(|s| s["reply"].clone()).collect();
        locked(&self.calls).clear();
        self.rejected.store(0, Ordering::SeqCst);
    }

    /// The runs this step made, argv with the helper path spelled `<HELPER>`.
    fn calls(&self) -> Vec<(Vec<String>, u64)> {
        locked(&self.calls)
            .iter()
            .map(|(argv, ms)| {
                let argv = argv
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        if i == 0 && a == HELPER_BIN {
                            "<HELPER>".to_string()
                        } else {
                            a.clone()
                        }
                    })
                    .collect();
                (argv, *ms)
            })
            .collect()
    }

    fn rejected(&self) -> usize {
        self.rejected.load(Ordering::SeqCst)
    }
}

impl HelperRun for ScriptedRun {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        locked(&self.calls).push((argv, timeout.as_millis() as u64));
        let Some(reply) = locked(&self.replies).pop_front() else {
            return HelperOutput::default();
        };
        if reply.get("reject").is_some() {
            self.rejected.fetch_add(1, Ordering::SeqCst);
            return HelperOutput::default();
        }
        HelperOutput {
            stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
            stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
            code: reply["code"].as_i64().map(|c| c as i32),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// One case's world
// ---------------------------------------------------------------------------------------------

struct World {
    run: Arc<ScriptedRun>,
    clock: Arc<VirtualClock>,
    frontend: Arc<RecordingFrontend>,
    opener: Arc<RecordingOpener>,
    check_on: Arc<AtomicBool>,
    ctx: HelperCtx,
    guards: HashMap<String, LaunchGuard>,
    tags: BTreeSet<&'static str>,
    deltas: bool,
}

impl World {
    fn new(deltas: bool) -> World {
        let run = Arc::new(ScriptedRun::default());
        let clock = VirtualClock::new(0);
        let frontend = RecordingFrontend::new();
        let opener = RecordingOpener::new();
        let check_on = Arc::new(AtomicBool::new(true));
        let mut ctx = helper_ctx_with(
            ScriptedSpawner::new(),
            clock.clone(),
            frontend.clone(),
            opener.clone(),
            Path::new("/fixed/state"),
        );
        ctx.helper_run = run.clone();
        let flag = check_on.clone();
        ctx.other_session_check_enabled = Arc::new(move || flag.load(Ordering::SeqCst));
        World {
            run,
            clock,
            frontend,
            opener,
            check_on,
            ctx,
            guards: HashMap::new(),
            tags: BTreeSet::new(),
            deltas,
        }
    }

    /// Applies the step's platform, helper and env to the context, as the recording's harness did to its deps.
    fn apply_input(&mut self, input: &Value) -> Result<(), String> {
        self.ctx.platform = match input["platform"].as_str() {
            Some("darwin") => "darwin",
            Some("linux") => "linux",
            Some("win32") => "win32",
            other => return Err(format!("an unknown platform {other:?}")),
        };
        let exists = input["helperExists"]
            .as_bool()
            .ok_or("no helperExists in the input")?;
        self.ctx.helper_path = exists.then(|| PathBuf::from(HELPER_BIN));
        let env = &input["env"]["GAMELIB_STEAM_OTHER_SESSION_CHECK"];
        self.check_on
            .store(env.as_str() != Some("off"), Ordering::SeqCst);
        Ok(())
    }

    /// The recorded `logs` as the Rust lines are expected to read, with the run-rejects transform applied when
    /// deltas are on and the step's run rejected.
    fn expected_logs(&mut self, op: &str, recorded: &[Value]) -> Vec<Value> {
        if !self.deltas || self.run.rejected() == 0 {
            return recorded.to_vec();
        }
        self.tags.insert(TAG_RUN_REJECTS);
        match op {
            "read" | "guard" => {
                let mut logs = vec![json!({ "level": "warn", "message": NO_CODE_LINE })];
                logs.extend_from_slice(recorded);
                logs
            }
            "kick" => recorded
                .iter()
                .map(|log| {
                    let message = format!(
                        "{} (exit null, no result line)",
                        log["message"].as_str().unwrap_or_default()
                    );
                    json!({ "level": log["level"], "message": message })
                })
                .collect(),
            _ => recorded.to_vec(),
        }
    }
}

fn expect_eq(what: &str, actual: &Value, recorded: &Value) -> Result<(), String> {
    if actual == recorded {
        Ok(())
    } else {
        Err(format!(
            "{what}: the Rust answered {actual}, the recording holds {recorded}"
        ))
    }
}

fn kick_answer(result: &Result<KickResult, String>) -> Value {
    match result {
        Ok(KickResult::Cleared) => json!({ "ok": true, "outcome": "cleared" }),
        Ok(KickResult::AlreadyClear) => json!({ "ok": true, "outcome": "already-clear" }),
        Err(reason) => json!({ "ok": false, "reason": reason }),
    }
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

fn replay_value(value: &Value, deltas: bool) -> Result<BTreeSet<&'static str>, String> {
    install_logger();
    let _turn = locked(&TURN);
    let mut world = World::new(deltas);
    let steps = value["steps"].as_array().ok_or("no steps")?;
    for (n, step) in steps.iter().enumerate() {
        let op = step["op"].as_str().unwrap_or_default().to_string();
        let outcome = replay_step(&mut world, &op, step);
        outcome.map_err(|problem| format!("step {n} ({op}): {problem}"))?;
    }
    Ok(world.tags)
}

fn replay_step(world: &mut World, op: &str, step: &Value) -> Result<(), String> {
    let input = &step["input"];
    let spawns = step["spawns"].as_array().cloned().unwrap_or_default();
    world.apply_input(input)?;
    world.run.begin(&spawns);
    clear_logs();
    let answer = match op {
        "read" => read_other_session(&world.ctx).to_json(),
        "guard" => {
            let app_id = input["appId"].as_str().ok_or("guard: no appId")?;
            let ctx = &world.ctx;
            let guard = world
                .guards
                .entry(app_id.to_string())
                .or_insert_with(|| LaunchGuard::new(app_id));
            let verdict = guard.check(ctx).to_json();
            json!({ "verdict": verdict, "settledAtMs": world.clock.now_ms() })
        }
        "kick" => kick_answer(&kick_other_session(&world.ctx)),
        "playHere" => json!(play_here_value(&world.ctx, &input["appId"])),
        other => return Err(format!("unknown op `{other}`")),
    };
    let result = &step["result"];
    expect_eq("answer", &answer, &result["answer"])?;

    let recorded_runs: Vec<(Vec<String>, u64)> = spawns
        .iter()
        .map(|s| {
            let argv = s["argv"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|x| x.as_str().unwrap_or_default().to_string())
                        .collect()
                })
                .unwrap_or_default();
            (argv, s["timeoutMs"].as_u64().unwrap_or_default())
        })
        .collect();
    let runs = world.run.calls();
    if runs != recorded_runs {
        return Err(format!(
            "helper runs: the Rust made {runs:?}, the recording holds {recorded_runs:?}"
        ));
    }

    let recorded_logs = result["logs"].as_array().cloned().unwrap_or_default();
    let expected = world.expected_logs(op, &recorded_logs);
    expect_eq("logs", &json!(crate_logs()), &json!(expected))?;

    expect_eq("atMs", &json!(world.clock.now_ms()), &step["atMs"])?;
    if !(world.frontend.emits().is_empty()
        && world.frontend.bus_events().is_empty()
        && world.opener.opened().is_empty())
    {
        return Err("the step reached the frontend, the bus or the opener".to_string());
    }
    for member in ["rust", "emits", "bus", "opens"] {
        if !step[member].as_array().is_none_or(Vec::is_empty) {
            return Err(format!(
                "the recording holds {member}, which no op here makes"
            ));
        }
    }
    Ok(())
}

fn replay(case: &Case) -> BTreeSet<&'static str> {
    replay_value(&case.value, true).unwrap_or_else(|problem| panic!("{}: {problem}", case.id))
}

// ---------------------------------------------------------------------------------------------
// The deltas
// ---------------------------------------------------------------------------------------------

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

fn documented_deltas() -> serde_json::Map<String, Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("other_session")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("other_session/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    deltas
        .as_object()
        .expect("deltas.json is an object")
        .clone()
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

fn case_named(id: &str) -> Case {
    let (cases, _) = load_family("other_session").expect("the other_session family loads");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no recorded case {id}"))
}

/// The tracer: the playing verdict of a recorded read equals its recording, through one 10 s bounded run.
#[test]
fn the_playing_verdict_replays_from_the_recording_through_the_rust_read() {
    let case = case_named("other_session--read-playing-with-app");
    assert!(replay(&case).is_empty(), "this case needs no delta");
}

/// Every case replays and equals its recording, none deferred; the cases that needed a delta are exactly the
/// documented ones, each documented with a reason that names the difference.
#[test]
fn every_case_is_replayed_and_matches_the_recording() {
    let (cases, manifest) = load_family("other_session").expect("the other_session family loads");
    assert!(manifest.count >= OTHER_SESSION_FLOOR && manifest.floor >= OTHER_SESSION_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let documented = documented_deltas();
    let mut replayed = 0usize;
    let mut found: Vec<&str> = Vec::new();
    for case in &cases {
        let tags = replay(case);
        replayed += 1;
        if tags.is_empty() {
            continue;
        }
        found.push(case.id.as_str());
        let reason = documented
            .get(&case.id)
            .and_then(Value::as_str)
            .unwrap_or_default();
        for tag in &tags {
            assert!(
                reason.contains(&format!("[{tag}]")),
                "{}: the reason does not carry the [{tag}] tag",
                case.id
            );
        }
        assert!(
            !reason.contains(&format!("[{TAG_RUN_REJECTS}]")) || tags.contains(TAG_RUN_REJECTS),
            "{}: the reason names [{TAG_RUN_REJECTS}] but the replay did not need it",
            case.id
        );
    }
    assert_eq!(
        replayed, manifest.count,
        "every case is replayed, none deferred"
    );
    assert!(
        replayed >= OTHER_SESSION_FLOOR,
        "{replayed} replayed, below the floor"
    );
    let named: Vec<&str> = documented.keys().map(String::as_str).collect();
    if let Err(problem) = check_deltas(&found, &named) {
        panic!("the cases that differ are not the documented ones: {problem}");
    }
    report("other_session", replayed, OTHER_SESSION_FLOOR);
}

/// `deltas.json`: every entry is a recorded case and carries a written reason.
#[test]
fn every_documented_delta_is_a_recorded_case_with_a_reason() {
    let (cases, _) = load_family("other_session").expect("the other_session family loads");
    let ids: BTreeSet<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    for (case, reason) in &documented_deltas() {
        assert!(ids.contains(case.as_str()), "{case} is not a recorded case");
        assert!(
            reason.as_str().unwrap_or_default().len() > 80,
            "{case}: a delta carries its reason"
        );
    }
}

/// A deltas entry naming a case that does not differ fails the check, and so does a difference nobody listed.
#[test]
fn a_planted_delta_that_does_not_differ_or_a_difference_not_listed_fails_the_check() {
    let found = ["a", "b"];
    assert_eq!(check_deltas(&found, &["b", "a"]), Ok(()));
    let problem = check_deltas(&found, &["a", "b", "c"]).expect_err("a non-difference fails");
    assert!(problem.contains("c is documented") && problem.contains("does not differ"));
    let problem = check_deltas(&found, &["a"]).expect_err("an unlisted difference fails");
    assert!(problem.contains("b differs") && problem.contains("not documented"));
}

/// With the delta off the rejected-run cases fail: the Rust really does log the no-code line the TS seam did not.
#[test]
fn without_the_delta_a_rejected_run_differs() {
    for id in [
        "other_session--read-run-throws",
        "other_session--kick-run-throws",
        "other_session--guard-unknown-reason-logged-once",
    ] {
        let case = case_named(id);
        let problem = replay_value(&case.value, false).expect_err("the TS seam threw");
        assert!(problem.contains("logs"), "{id}: {problem}");
    }
}

/// A planted mutation of a recorded case fails the replay: a changed verdict, a changed bound, a changed
/// argument, a dropped log line and a changed settle time each name what differs.
#[test]
fn a_mutated_case_fails_the_replay() {
    let case = case_named("other_session--guard-signed-out-then-clear-settles-and-rereads");
    assert!(
        replay_value(&case.value, true).is_ok(),
        "the unmutated case replays"
    );

    let mut verdict = case.value.clone();
    verdict["steps"][1]["result"]["answer"]["verdict"] =
        json!({ "kind": "playing", "otherAppId": 1 });
    let problem = replay_value(&verdict, true).expect_err("another verdict");
    assert!(problem.contains("answer"), "{problem}");

    let mut settle = case.value.clone();
    settle["steps"][1]["result"]["answer"]["settledAtMs"] = json!(1000);
    let problem = replay_value(&settle, true).expect_err("another settle");
    assert!(problem.contains("answer"), "{problem}");

    let mut bound = case.value.clone();
    bound["steps"][0]["spawns"][0]["timeoutMs"] = json!(5000);
    let problem = replay_value(&bound, true).expect_err("another bound");
    assert!(problem.contains("helper runs"), "{problem}");

    let mut argv = case.value.clone();
    argv["steps"][0]["spawns"][0]["argv"][1] = json!("--steam-kick-other-session");
    let problem = replay_value(&argv, true).expect_err("another argv");
    assert!(problem.contains("helper runs"), "{problem}");

    let mut dropped = case.value.clone();
    dropped["steps"][0]["result"]["logs"] = json!([]);
    let problem = replay_value(&dropped, true).expect_err("a missing log line");
    assert!(problem.contains("logs"), "{problem}");
}

/// An op nobody replays fails rather than passing silently.
#[test]
fn an_unknown_op_fails_the_replay() {
    let case = case_named("other_session--read-clear");
    let mut value = case.value.clone();
    value["steps"][0]["op"] = json!("teleport");
    let problem = replay_value(&value, true).expect_err("an unknown op");
    assert!(problem.contains("unknown op"), "{problem}");
}
