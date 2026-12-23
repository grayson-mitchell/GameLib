//! The `overlay_watch` family (97.2-03) replayed through `gamelib_steambridge::overlay::attach_watch`: the overlay's attach
//! parser and bounded watch, held to the goldens `steamBridgeOverlayWatch.oracle.test.ts` recorded from
//! `findOverlayAttach`, `macSteamConsoleLogPath` and `watchOverlayAttach` (`overlayAttachWatch.ts`).
//!
//! **What a recorded step is.** One call, with no file and no real timer.
//! - `find_overlay_attach`: `input` is `{ tail, launchStartedAt, gamePid? }`, the answer is `null` or `{ overlayPid, gamePid,
//!   line }` (the replay compares the two pids; the line is delta `raw-line`);
//! - `mac_steam_console_log_path`: `input` is `{ userHome }`, the answer is the path;
//! - `watch_overlay_attach`: `input` is `{ appId, launchStartedAt, gamePid?, timeoutMs?, tails, rest, abortAfterRead? }` (read
//!   `n` answers `tails[n - 1]`, `rest` after that, and read `abortAfterRead` starts the quit from inside the read), the
//!   answer is `{ outcome, readsAtMs, maxBytes, logs }`. The watch runs on a paused tokio clock with scripted ports, so each
//!   read's time is the virtual time it was made at.
//!
//! **The logs.** The watch logs through the `log` facade; a capturing logger (installed once) collects its lines, and the
//! watch replays run one at a time under a lock so a step takes exactly the lines it made.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **The zone.** The recorder pinned `TZ=UTC` (as the bottled monitor's did), so the replay's zone is UTC.
//!
//! **Deltas** (`overlay_watch/deltas.json`, [`DELTAS`] is derived from the recordings): `raw-line` (RESEARCH delta 1,
//! T-28-04). The TypeScript kept the matched console line, which carries `/Users/<name>/...`; the Rust keeps and logs
//! neither. A case that records a match therefore carries the delta, and the replay compares everything but the line.
//! `deltas.json` must name exactly the cases whose recording holds a matched line.
//!
//! No unix gate: the replay opens no path.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::Duration;

use common::{load_family_in, report, Case, Step};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottled::waiting::LocalZone;
use gamelib_steambridge::overlay::attach_watch::{
    find_overlay_attach, mac_steam_console_log_path, watch_overlay_attach, AttachOutcome,
    AttachWatchPorts, AttachWatchRequest, TAIL_BYTES,
};
use serde_json::{json, Value};
use tokio::time::Instant;

const FAMILY: &str = "overlay_watch";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const OVERLAY_WATCH_FLOOR: usize = 51;

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

/// The recorder pinned `TZ=UTC`.
struct Utc;

impl LocalZone for Utc {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("member `{key}` is not text"))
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

/// `{ overlayPid, gamePid }` of a recorded match (the line left out: delta `raw-line`), or `null`.
fn without_line(recorded: &Value) -> Value {
    match recorded {
        Value::Object(map) => json!({
            "overlayPid": map["overlayPid"],
            "gamePid": map["gamePid"],
        }),
        other => other.clone(),
    }
}

fn replay_find(here: &str, step: &Step) -> Result<Vec<String>, String> {
    let input = step.input();
    let tail = text(input, "tail")?;
    let launch = input["launchStartedAt"]
        .as_i64()
        .ok_or("launchStartedAt is not a number")?;
    let game_pid = input.get("gamePid").and_then(Value::as_u64);
    let found = find_overlay_attach(tail, launch, game_pid, &Utc).map_or(
        Value::Null,
        |m| json!({ "overlayPid": m.overlay_pid, "gamePid": m.game_pid }),
    );
    Ok(differs(
        here,
        "the match",
        &found,
        &without_line(step.result()),
    ))
}

fn replay_console_path(here: &str, step: &Step) -> Result<Vec<String>, String> {
    let home = text(step.input(), "userHome")?;
    // Joined for the host; the recording spells it with `/`.
    let found = mac_steam_console_log_path(Path::new(home))
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    Ok(differs(here, "the path", &json!(found), step.result()))
}

// ---------------------------------------------------------------------------------------------
// The watch
// ---------------------------------------------------------------------------------------------

/// A process-wide capture of every log line this binary writes.
struct Capture;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();
/// One watch replay at a time: a step takes the lines made between its start and its end.
static WATCH_REPLAY: Mutex<()> = Mutex::new(());

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if let Ok(mut lines) = LINES.lock() {
            lines.push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

fn install_capture() {
    INSTALL.call_once(|| {
        log::set_logger(&Capture).expect("install the capturing logger");
        log::set_max_level(log::LevelFilter::Info);
    });
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the watch's tail reader is scripted with: the recorded text per read, and the quit started from inside a read.
struct ScriptedPorts {
    tails: Vec<String>,
    rest: String,
    abort_after_read: Option<usize>,
    shutdown: Shutdown,
    started: Instant,
    /// Each read's virtual time in milliseconds and the size it asked for.
    reads: Mutex<Vec<(u64, u64)>>,
}

impl AttachWatchPorts for ScriptedPorts {
    fn read_tail(&self, _path: &Path, max: u64) -> String {
        let at = u64::try_from((Instant::now() - self.started).as_millis()).expect("a time");
        let n = {
            let mut reads = locked(&self.reads);
            reads.push((at, max));
            reads.len()
        };
        if self.abort_after_read == Some(n) {
            // The cancel: the registrant is still held, so this returns at once.
            let _ = self.shutdown.drain(Duration::ZERO);
        }
        self.tails.get(n - 1).unwrap_or(&self.rest).clone()
    }

    fn zone(&self) -> &dyn LocalZone {
        &Utc
    }
}

/// The recorded outcome as the Rust's answer is spelled: the matched line left out (delta `raw-line`).
fn normalised_outcome(recorded: &Value) -> Value {
    if recorded["attached"] == json!(true) {
        json!({
            "attached": true,
            "overlayPid": recorded["match"]["overlayPid"],
            "gamePid": recorded["match"]["gamePid"],
            "elapsedMs": recorded["elapsedMs"],
        })
    } else {
        recorded.clone()
    }
}

/// The recorded log lines with the matched line cut off the attached one (delta `raw-line`).
fn normalised_logs(recorded: &Value) -> Vec<Value> {
    let line = recorded["outcome"]["match"]["line"].as_str();
    recorded["logs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|entry| match (entry.as_str(), line) {
            (Some(text), Some(line)) => {
                json!(text.strip_suffix(&format!(": {line}")).unwrap_or(text))
            }
            _ => entry.clone(),
        })
        .collect()
}

fn replay_watch(here: &str, step: &Step) -> Result<Vec<String>, String> {
    install_capture();
    let input = step.input();
    let tails: Vec<String> = input["tails"]
        .as_array()
        .ok_or("tails is not a list")?
        .iter()
        .map(|t| t.as_str().map(str::to_string).ok_or("a tail is not text"))
        .collect::<Result<_, _>>()?;
    let request = AttachWatchRequest {
        app_id: text(input, "appId")?.to_string(),
        console_log: PathBuf::from("/h/Library/Application Support/Steam/logs/console_log.txt"),
        launch_started_ms: input["launchStartedAt"]
            .as_i64()
            .ok_or("launchStartedAt is not a number")?,
        game_pid: input.get("gamePid").and_then(Value::as_u64),
        timeout_ms: input.get("timeoutMs").and_then(Value::as_u64),
    };
    let abort_after_read = input
        .get("abortAfterRead")
        .and_then(Value::as_u64)
        .map(|n| usize::try_from(n).expect("a read number"));
    let rest = text(input, "rest")?.to_string();

    let _one_at_a_time = locked(&WATCH_REPLAY);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .map_err(|e| e.to_string())?;
    let shutdown = Shutdown::new();
    let before = locked(&LINES).len();
    let (outcome, reads) = runtime.block_on(async {
        let ports = Arc::new(ScriptedPorts {
            tails,
            rest,
            abort_after_read,
            shutdown: shutdown.clone(),
            started: Instant::now(),
            reads: Mutex::new(Vec::new()),
        });
        let outcome = watch_overlay_attach(request, ports.clone(), shutdown.clone()).await;
        let reads = locked(&ports.reads).clone();
        (outcome, reads)
    });
    let made: Vec<Value> = locked(&LINES)[before..]
        .iter()
        .filter(|l| l.contains(" overlay attach:"))
        .map(|l| json!(l))
        .collect();
    // Nothing is held once the watch has answered.
    let held = shutdown.drain(Duration::ZERO);

    let found = match outcome {
        AttachOutcome::Attached {
            overlay_pid,
            game_pid,
            elapsed_ms,
        } => json!({
            "attached": true,
            "overlayPid": overlay_pid,
            "gamePid": game_pid,
            "elapsedMs": elapsed_ms,
        }),
        AttachOutcome::NotAttached => json!({ "attached": false }),
        AttachOutcome::Aborted => json!({ "attached": false, "aborted": true }),
    };
    let recorded = step.result();
    let mut problems = Vec::new();
    problems.extend(differs(
        here,
        "the outcome",
        &found,
        &normalised_outcome(&recorded["outcome"]),
    ));
    problems.extend(differs(
        here,
        "the read times",
        &json!(reads.iter().map(|(at, _)| *at).collect::<Vec<_>>()),
        &recorded["readsAtMs"],
    ));
    problems.extend(differs(
        here,
        "the read sizes",
        &json!(reads.iter().map(|(_, max)| *max).collect::<Vec<_>>()),
        &recorded["maxBytes"],
    ));
    if recorded["maxBytes"]
        .as_array()
        .is_some_and(|sizes| sizes.iter().any(|s| *s != json!(TAIL_BYTES)))
    {
        problems.push(format!("{here}: a recorded read was not the tail size"));
    }
    problems.extend(differs(
        here,
        "the log lines",
        &json!(made),
        &json!(normalised_logs(recorded)),
    ));
    if !held.is_empty() {
        problems.push(format!(
            "{here}: still registered after the answer: {held:?}"
        ));
    }
    Ok(problems)
}

/// One step's differences from its recording.
fn replay_step(case: &str, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{case} step {index} ({})", step.op());
    let outcome = match step.op() {
        "find_overlay_attach" => replay_find(&here, step),
        "mac_steam_console_log_path" => replay_console_path(&here, step),
        "watch_overlay_attach" => replay_watch(&here, step),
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
fn the_overlay_watch_goldens_replay_through_the_rust_attach_watch() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the overlay_watch family loads");
    assert!(
        cases.len() >= OVERLAY_WATCH_FLOOR && manifest.floor >= OVERLAY_WATCH_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {OVERLAY_WATCH_FLOOR}",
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

/// The replay can fail (82 D-05): a recording with one result tampered with is reported naming the case.
#[test]
fn a_tampered_recording_fails_the_replay_naming_the_case() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| {
            c.value["steps"][0]["op"] == "find_overlay_attach"
                && c.value["steps"][0]["result"].is_object()
        })
        .expect("a recorded match");
    case.value["steps"][0]["result"]["overlayPid"] = json!(987_654_321);
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// The watch's replay can fail too: one recorded read time, and one recorded log line, tampered with are each reported.
#[test]
fn a_tampered_watch_recording_fails_on_the_read_times_and_the_log() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let case = cases
        .into_iter()
        .find(|c| c.id == "overlay_watch--watch-attached-at-read-4-after-3000ms")
        .expect("the read-4 case");

    let mut late = case.clone();
    late.value["steps"][0]["result"]["readsAtMs"][3] = json!(3500);
    let problems = replay_case(&late).expect_err("a changed read time must fail");
    assert!(problems.iter().any(|m| m.contains("the read times")));

    let mut logged = case;
    logged.value["steps"][0]["result"]["logs"][0] = json!("something else");
    let problems = replay_case(&logged).expect_err("a changed log line must fail");
    assert!(problems.iter().any(|m| m.contains("the log lines")));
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

/// Whether a recorded step holds a matched console line.
fn holds_a_line(step: &Step) -> bool {
    let result = step.result();
    result["line"].is_string() || result["outcome"]["match"]["line"].is_string()
}

/// `deltas.json` names exactly the cases whose recording holds a matched console line (delta `raw-line`).
#[test]
fn deltas_json_names_exactly_the_cases_that_record_a_matched_line() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let with_line: BTreeSet<String> = cases
        .iter()
        .filter(|c| c.steps().iter().any(holds_a_line))
        .map(|c| c.id.clone())
        .collect();
    let path = golden_root().join(FAMILY).join("deltas.json");
    let named: BTreeSet<String> = {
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
        named, with_line,
        "deltas.json and the recordings name different cases"
    );
}
