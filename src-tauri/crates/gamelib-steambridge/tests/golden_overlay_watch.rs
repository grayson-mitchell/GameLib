//! The `overlay_watch` family (97.2-03) replayed through `gamelib_steambridge::overlay::attach_watch`: the overlay's attach
//! parser and bounded watch, held to the goldens `steamBridgeOverlayWatch.oracle.test.ts` recorded from
//! `findOverlayAttach`, `macSteamConsoleLogPath` and `watchOverlayAttach` (`overlayAttachWatch.ts`).
//!
//! **What a recorded step is.** One call, with no file and no real timer.
//! - `find_overlay_attach`: `input` is `{ tail, launchStartedAt, gamePid? }`, the answer is `null` or `{ overlayPid, gamePid,
//!   line }` (the replay compares the two pids; the line is delta `raw-line`);
//! - `mac_steam_console_log_path`: `input` is `{ userHome }`, the answer is the path.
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

use common::{load_family_in, report, Case, Step};
use gamelib_steambridge::bottled::waiting::LocalZone;
use gamelib_steambridge::overlay::attach_watch::{find_overlay_attach, mac_steam_console_log_path};
use serde_json::{json, Value};

const FAMILY: &str = "overlay_watch";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const OVERLAY_WATCH_FLOOR: usize = 31;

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
    let found = mac_steam_console_log_path(Path::new(home))
        .to_string_lossy()
        .into_owned();
    Ok(differs(here, "the path", &json!(found), step.result()))
}

/// One step's differences from its recording.
fn replay_step(case: &str, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{case} step {index} ({})", step.op());
    let outcome = match step.op() {
        "find_overlay_attach" => replay_find(&here, step),
        "mac_steam_console_log_path" => replay_console_path(&here, step),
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
