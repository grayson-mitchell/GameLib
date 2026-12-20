//! Restart Steam now when the quit-wait's `pgrep` probe fails (90.2-41, G-90.2-1-HELPER's restart half):
//! live, the production spawner refused every probe on the blocking pool with
//! `steamlaunch:nested-runtime`, `mac_pgrep` answered an error, and the quit wait read it as "Steam is
//! still running" for the whole 30 s, silently. 90.5-05 (todo 27) widened the give-up from a probe that
//! could not run to every failed probe: one that ran and failed (an exit code other than 0 and 1) counts
//! too.
//!
//! Each test replays a recorded `adoption` golden case through the scripted ports (`tests/common`), with
//! the step's `spawns` replaced by the probe answers under test. Everything else the recording holds
//! (flight, notice, emits, opens, the record) is still asserted by [`Scripted::finish`], so a spawn the
//! Rust made beyond the scripted ones, or one it never made, fails the test.
//!
//! A capturing `log::Log` (as `gamelib-steaminstall`'s `log_hygiene.rs`) reads what reached gamelib.log.

mod common;

use std::fs;
use std::sync::{Arc, Mutex, MutexGuard, Once};

use common::{build_ctx, golden_root, load_family_in, FakeHome, GoldenCase, Scripted, SpawnRecord};
use gamelib_steamlaunch::adoption::{
    self, AdoptionHost, AdoptionState, SteamfilesAcfParse, RESTART_POLL,
    RESTART_PROBE_FAILURE_LIMIT, RESTART_QUIT_TIMEOUT,
};
use gamelib_steamlaunch::direct::NoticeSeq;
use gamelib_steamlaunch::ports::LaunchStoreName;
use gamelib_steamlaunch::prod::SettingsSteamLibraries;
use serde_json::{json, Value};

const APP: &str = "900200";
/// A recording whose Steam never quits: the pgrep answers are replaced, the notice emits are kept.
const NEVER_QUITS: &str = "adoption--restart-steam-never-quits-probe-fails";
/// A recording whose Steam quits: the relaunch, the unwatch and the page status are kept.
const QUITS: &str = "adoption--restart-now-quits-and-relaunches";

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SERIAL: Mutex<()> = Mutex::new(());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {}", record.level(), record.args());
        RECORDS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }
    fn flush(&self) {}
}

/// Installs the capture logger once, takes the serial lock and clears what was captured so far.
fn begin_test() -> MutexGuard<'static, ()> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    guard
}

fn records() -> Vec<String> {
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn case(id: &str) -> GoldenCase {
    let (cases, _) = load_family_in(&golden_root(), "adoption");
    cases
        .into_iter()
        .find(|c| c.case == id)
        .unwrap_or_else(|| panic!("the golden case {id} exists"))
}

fn spawn(argv: &[&str], timeout_ms: Option<u64>, reply: Value) -> SpawnRecord {
    SpawnRecord {
        argv: argv.iter().map(|a| a.to_string()).collect(),
        class: "helper".to_string(),
        timeout_ms,
        reply,
    }
}

fn steam_exit() -> SpawnRecord {
    spawn(&["/usr/bin/open", "-g", "steam://exit"], None, Value::Null)
}

fn pgrep(reply: Value) -> SpawnRecord {
    spawn(&["/usr/bin/pgrep", "-x", "steam_osx"], Some(2000), reply)
}

/// What the production spawner answered live on the blocking pool: no exit code, not timed out.
fn unrun() -> Value {
    json!({ "stdout": "", "stderr": "steamlaunch:nested-runtime", "timedOut": false })
}

/// A probe that ran and failed: an exit code other than 0 and 1 (what `pgrep` answers on a bad call).
fn failed() -> Value {
    json!({ "code": 2, "stdout": "", "stderr": "", "timedOut": false })
}

fn running() -> Value {
    json!({ "code": 0, "stdout": "4242\n", "stderr": "", "timedOut": false })
}

fn quit() -> Value {
    json!({ "code": 1, "stdout": "", "stderr": "", "timedOut": false })
}

struct Outcome {
    answer: String,
    problems: Vec<String>,
    record_kept: bool,
}

/// Restart Steam now over the recorded case `id`, its step's spawns replaced by `spawns`.
fn restart_now(id: &str, spawns: Vec<SpawnRecord>) -> Outcome {
    restart_now_with(id, spawns, |_| {})
}

/// [`restart_now`] with `tweak` applied to the recorded case first (a recorded reply turned into a failure).
fn restart_now_with(
    id: &str,
    spawns: Vec<SpawnRecord>,
    tweak: impl FnOnce(&mut GoldenCase),
) -> Outcome {
    replay(id, spawns, tweak, false)
}

/// [`restart_now_with`], with GameLib's exit already begun when `cancelled` (every clock sleep answers
/// cancelled, so a quit wait stops at its first sleep).
fn replay(
    id: &str,
    spawns: Vec<SpawnRecord>,
    tweak: impl FnOnce(&mut GoldenCase),
    cancelled: bool,
) -> Outcome {
    let mut case = case(id);
    case.steps[0].spawns = spawns;
    tweak(&mut case);
    let home = FakeHome::for_case(&case);
    for (relative, content) in &case.seed.files {
        let path = relative
            .split('/')
            .fold(home.path().to_path_buf(), |path, part| path.join(part));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).expect("create the seed directory");
        }
        fs::write(&path, home.expand_text(content)).expect("write the seed file");
    }
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);
    let steam_path = home.expand(&case.seed.config["settings"]["defaultSteamPath"]);
    let host = AdoptionHost {
        state: Arc::new(AdoptionState::new()),
        notice_seq: Arc::new(NoticeSeq::new()),
        libraries: Arc::new(SettingsSteamLibraries::new(Box::new(move || {
            steam_path.as_str().map(str::to_string)
        }))),
        acf: Arc::new(SteamfilesAcfParse),
        system_root: None,
    };
    if cancelled {
        scripted.cancel();
    }
    scripted.begin(&case.steps[0]);
    let answer = adoption::restart_now(&ctx, &host, APP).as_str().to_string();
    let mut problems = scripted.finish().err().unwrap_or_default();
    // The one thing the recording says about the pending record: it is cleared on a relaunch only.
    let record_kept = scripted
        .store(LaunchStoreName::PendingAdoption)
        .contains_key(APP);
    problems.retain(|p| !p.is_empty());
    Outcome {
        answer,
        problems,
        record_kept,
    }
}

/// The wait's full length: one probe per 500 ms up to the 30 s bound. The press's own pre-probe (before
/// the quit) is not part of the wait. The recording no longer holds this many (it ends after
/// [`RESTART_PROBE_FAILURE_LIMIT`] failed probes), so the count comes from the constants.
fn probes_in_the_bound() -> usize {
    (RESTART_QUIT_TIMEOUT.as_millis() / RESTART_POLL.as_millis()) as usize
}

/// The recorded settle time of a wait that runs to the bound.
fn bound_ms() -> u64 {
    RESTART_QUIT_TIMEOUT.as_millis() as u64
}

/// The three of the live defect: a probe that cannot run ends the wait after three probes, not the 30 s
/// worth, relaunches nothing, keeps the record, answers the existing `quit-timeout` word with the
/// existing notice (D-15), and says why in gamelib.log.
#[test]
fn restart_now_with_a_probe_that_cannot_run_ends_after_three_probes_and_keeps_the_record() {
    let _serial = begin_test();
    let out = restart_now(
        NEVER_QUITS,
        vec![
            pgrep(running()),
            steam_exit(),
            pgrep(unrun()),
            pgrep(unrun()),
            pgrep(unrun()),
        ],
    );
    // The scripted spawns are exactly the three probes: a fourth is "no further spawn", a missing one
    // "never ran it", and `opens` is empty (the recording holds no relaunch).
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "quit-timeout");
    assert!(out.record_kept, "the pending record stays");
    let lines = records();
    let said = lines
        .iter()
        .find(|l| l.starts_with("WARN") && l.contains("probe-failed"))
        .unwrap_or_else(|| panic!("a WARN line says probe-failed: {lines:#?}"));
    assert!(
        said.contains("steamlaunch:nested-runtime"),
        "it names the cause: {said}"
    );
}

/// The probe says Steam quit: relaunch once through the opener, clear the record.
#[test]
fn restart_now_relaunches_once_when_steam_quits() {
    let _serial = begin_test();
    let out = restart_now(
        QUITS,
        vec![
            pgrep(running()),
            steam_exit(),
            pgrep(running()),
            pgrep(quit()),
        ],
    );
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "relaunched");
    assert!(!out.record_kept, "a relaunch clears the record");
    assert!(
        !records().iter().any(|l| l.contains("probe-failed")),
        "{:#?}",
        records()
    );
}

/// Steam keeps running to the bound: the TS rule, no relaunch, `quit-timeout`.
#[test]
fn restart_now_keeps_waiting_while_steam_runs() {
    let _serial = begin_test();
    let mut spawns = vec![pgrep(running()), steam_exit()];
    spawns.extend((0..probes_in_the_bound()).map(|_| pgrep(running())));
    // The recording ends after three failed probes; this one runs the whole bound.
    let out = restart_now_with(NEVER_QUITS, spawns, |case| case.steps[0].at_ms = bound_ms());
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "quit-timeout");
    assert!(out.record_kept);
}

/// 90.5-05 (todo 27): a probe that RAN and failed counts like one that could not run. Three of them in a
/// row end the wait with the existing `quit-timeout` answer after three probes (not the 30 s worth),
/// relaunch nothing and keep the record.
#[test]
fn restart_now_counts_a_probe_that_ran_and_failed() {
    let _serial = begin_test();
    let out = restart_now(
        NEVER_QUITS,
        vec![
            pgrep(running()),
            steam_exit(),
            pgrep(failed()),
            pgrep(failed()),
            pgrep(failed()),
        ],
    );
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "quit-timeout");
    assert!(out.record_kept, "the pending record stays");
    assert!(
        records()
            .iter()
            .any(|l| l.starts_with("WARN") && l.contains("probe-failed")),
        "{:#?}",
        records()
    );
}

/// A mixed run counts too: one that could not run, one that ran and failed, one that could not run.
#[test]
fn restart_now_counts_a_mixed_run_of_failed_probes() {
    let _serial = begin_test();
    let out = restart_now(
        NEVER_QUITS,
        vec![
            pgrep(running()),
            steam_exit(),
            pgrep(unrun()),
            pgrep(failed()),
            pgrep(unrun()),
        ],
    );
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "quit-timeout");
    assert!(out.record_kept);
    assert_eq!(
        RESTART_PROBE_FAILURE_LIMIT, 3,
        "the three scripted probes are the limit"
    );
}

/// "Three in a row" means in a row: a probe that answers resets the count, so two failed probes (of either
/// kind), a running one and two more failed ones do not end the wait, and Steam quitting afterwards
/// relaunches.
#[test]
fn restart_now_counts_only_consecutive_failed_probes() {
    let _serial = begin_test();
    let out = restart_now(
        QUITS,
        vec![
            pgrep(running()),
            steam_exit(),
            pgrep(unrun()),
            pgrep(failed()),
            pgrep(running()),
            pgrep(failed()),
            pgrep(unrun()),
            pgrep(quit()),
        ],
    );
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "relaunched");
    assert!(!out.record_kept);
}

/// WR-03 (Phase 90.2 code review): a running-app read that FAILS refuses the restart like a game running
/// does (Ruling 5, never quit Steam under a running game). The TS read a failure as idle; that is a
/// deliberate delta. The recorded refusal's flight, notice and record are still asserted by the replay.
#[test]
fn restart_now_refuses_when_the_running_app_read_fails() {
    let _serial = begin_test();
    let out = restart_now_with(
        "adoption--restart-refused-game-running",
        vec![pgrep(running())],
        |case| {
            // The scripted owner answers `seed.bridge.runningAppId` as its bridged-session read; the golden
            // replay overrides it with `seed.bridge.running`. Idle here, so the poll read is the one that decides.
            case.seed.bridge["runningAppId"] = json!(0);
            let call = case.steps[0]
                .rust
                .iter_mut()
                .find(|c| c.channel == "steampoll_read_running_app_id")
                .expect("the recording reads the running appId");
            call.reply = Value::Null;
            call.reject = Some(json!("steampoll: read failed"));
        },
    );
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "game-running");
    assert!(out.record_kept, "a refusal keeps the pending record");
    assert!(
        records()
            .iter()
            .any(|l| l.starts_with("WARN") && l.contains("running-app read failed")),
        "{:#?}",
        records()
    );
}

/// A pre-probe that cannot run is said once and read as running (the quit wait's rule): the press still
/// quits, waits and relaunches, so a broken probe can never skip the quit over a running Steam.
#[test]
fn restart_now_with_a_record_reads_a_failed_first_probe_as_running_and_says_so() {
    let _serial = begin_test();
    let out = restart_now(
        QUITS,
        vec![
            pgrep(unrun()),
            steam_exit(),
            pgrep(running()),
            pgrep(quit()),
        ],
    );
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "relaunched");
    assert!(!out.record_kept, "a relaunch clears the record");
    let said: Vec<String> = records()
        .into_iter()
        .filter(|l| l.starts_with("WARN") && l.contains("could not tell whether Steam runs"))
        .collect();
    assert_eq!(said.len(), 1, "said once: {said:#?}");
    assert!(
        said[0].contains("steamlaunch:nested-runtime"),
        "it names the cause: {}",
        said[0]
    );
}

/// Item 13 (todo steam-launch-joiner-takes-a-non-restart-flight-value): a Play that joins a Restart Steam
/// now flight re-enters only when the flight settled [`adoption::restart_flight_value`], and it cannot tell a
/// restart flight from a Play flight, so `restart_now` must settle that value on every way out. Every
/// recorded restart press that began a flight ended it with exactly that value.
#[test]
fn every_recorded_restart_now_flight_settles_the_restart_value() {
    let _serial = begin_test();
    let (cases, _) = load_family_in(&golden_root(), "adoption");
    let want = adoption::restart_flight_value();
    let mut checked = 0;
    for case in cases
        .iter()
        .filter(|c| c.steps.iter().any(|s| s.op.starts_with("restart-now")))
    {
        let ends: Vec<&Value> = case
            .steps
            .iter()
            .flat_map(|s| s.rust.iter())
            .filter(|call| call.channel == "launch_flight_end")
            .map(|call| &call.args[0]["result"])
            .collect();
        // A bad appId refuses before the flight begins, so it records no end.
        if case.case == "adoption--restart-bad-appid-error" {
            assert!(ends.is_empty(), "{}: {ends:?}", case.case);
            continue;
        }
        assert!(
            !ends.is_empty(),
            "{}: a restart press that began a flight records its end",
            case.case
        );
        for end in ends {
            assert_eq!(
                end, &want,
                "{}: the flight settled another value",
                case.case
            );
        }
        checked += 1;
    }
    assert!(checked >= 15, "only {checked} restart cases were checked");
}

/// GameLib exiting during the quit wait: the restart answers `error`, keeps the record, and still ends the
/// flight with the restart value (the replay compares the end call's arguments), so a Play that joined
/// re-enters instead of adopting a foreign value. Built from the recorded quit-and-relaunch step, trimmed to
/// what a restart cancelled at the first sleep does.
#[test]
fn a_restart_now_cancelled_by_exit_still_settles_the_restart_value() {
    let _serial = begin_test();
    let out = replay(
        QUITS,
        vec![pgrep(running()), steam_exit()],
        |case| {
            let step = &mut case.steps[0];
            step.rust
                .retain(|c| c.channel != "steampoll_adoption_unwatch");
            step.emits.retain(|e| e.channel == "gameStatusUpdate");
            step.opens.clear();
        },
        true,
    );
    assert!(out.problems.is_empty(), "{:#?}", out.problems);
    assert_eq!(out.answer, "error");
    assert!(
        out.record_kept,
        "a cancelled restart keeps the pending record"
    );
    assert!(
        records()
            .iter()
            .any(|l| l.starts_with("WARN") && l.contains("GameLib is exiting")),
        "{:#?}",
        records()
    );
}
