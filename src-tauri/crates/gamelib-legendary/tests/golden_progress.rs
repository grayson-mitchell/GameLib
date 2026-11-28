//! The Rust replay of `golden/progress` (91-07 recorded 55 cases from `LegendaryGame.onInstallOrUpdateOutput`
//! over the real 91-04 transcripts, Pitfall 1): the chunk-stateful progress parser.
//!
//! Each case is a list of runs on one game instance; each step carries the pipe and the text the parser was
//! handed, so this replay needs no fragmentation of its own. Per step it compares what the TS did: the
//! `progressUpdate` message and the `progressUpdate-<app>` bus emit (the payload `ChunkOutcome::payload`
//! builds), the `Progress for` log line, `getCurrentDownloadSize()` and the progress the parser still holds.
//! The parser state carries across the runs of a case, as the TS game instance did.
//!
//! The goldens write a number JSON cannot hold (`Infinity`, `NaN`) as its name and drop an `undefined` field;
//! the replay decodes the same way, and a JSON payload prints a non-finite number as `null` (`JSON.stringify`).
//! A manifest `count` and the `PROGRESS_FLOOR` constant below are both checked against the cases on disk, so
//! lowering the JSON alone cannot weaken the guard, and each comparison is proved able to fail by editing a
//! copy of a case (the vacuous-pass guard).
//!
//! Quirks replayed as recorded (91-07 "D-20 candidates", filed as todos; see `parse/progress.rs`):
//! state carried over between runs, the rounded and unclamped percent, a speed of 0 counted as unfilled, and
//! the value lost when a chunk boundary cuts a line.

use gamelib_legendary::parse::js;
use gamelib_legendary::parse::progress::{Action, ProgressState};
use gamelib_legendary::testing::{golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

/// The count of cases this file replays; the committed `MANIFEST.json` must equal it.
const PROGRESS_FLOOR: usize = 55;
const TITLE: &str = "Our Free World Demo";

/// A number as the goldens wrote it: a JSON number, or the name of a non-finite one.
fn number(value: &Value) -> Result<f64, String> {
    match value {
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| format!("number {n} is not an f64")),
        Value::String(s) => match s.as_str() {
            "Infinity" => Ok(f64::INFINITY),
            "-Infinity" => Ok(f64::NEG_INFINITY),
            "NaN" => Ok(f64::NAN),
            other => Err(format!("{other:?} is not a number name")),
        },
        other => Err(format!("{other} is not a number")),
    }
}

fn same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

fn optional_number(value: Option<&Value>) -> Result<Option<f64>, String> {
    value.map(number).transpose()
}

/// A golden payload as `JSON.stringify` would carry it: the three numbers through `json_number`.
fn wire_payload(golden: &Value) -> Result<Value, String> {
    let mut payload = golden.clone();
    let progress = payload
        .get_mut("progress")
        .and_then(Value::as_object_mut)
        .ok_or("payload has no progress object")?;
    for key in ["percent", "diskSpeed", "downSpeed"] {
        let value = progress
            .get(key)
            .ok_or_else(|| format!("payload progress has no {key}"))?;
        let wire = js::json_number(number(value)?);
        progress.insert(key.to_string(), wire);
    }
    Ok(payload)
}

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

fn compare_pending(state: &ProgressState, want: &Value) -> Result<(), String> {
    let want = want.as_object().ok_or("pending is not an object")?;
    for key in want.keys() {
        check(
            ["bytes", "eta", "percent", "diskSpeed", "downSpeed"].contains(&key.as_str()),
            || format!("pending has an unknown key {key}"),
        )?;
    }
    let pending = state.pending();
    check(
        want["bytes"].as_str() == Some(pending.bytes.as_str()),
        || format!("pending bytes {:?}, want {}", pending.bytes, want["bytes"]),
    )?;
    check(want["eta"].as_str() == Some(pending.eta.as_str()), || {
        format!("pending eta {:?}, want {}", pending.eta, want["eta"])
    })?;
    for (key, have) in [
        ("percent", pending.percent),
        ("diskSpeed", pending.disk_speed),
        ("downSpeed", pending.down_speed),
    ] {
        let want = optional_number(want.get(key))?;
        let equal = match (have, want) {
            (None, None) => true,
            (Some(a), Some(b)) => same(a, b),
            _ => false,
        };
        check(equal, || format!("pending {key} {have:?}, want {want:?}"))?;
    }
    Ok(())
}

/// Replays one case; `Ok` carries the number of steps compared.
fn replay(case: &Value) -> Result<usize, String> {
    let app = case["app"].as_str().ok_or("case has no app")?;
    let mut state = ProgressState::new();
    let mut steps_compared = 0;
    for (run_at, run) in case["runs"]
        .as_array()
        .ok_or("case has no runs")?
        .iter()
        .enumerate()
    {
        let action = run["action"]
            .as_str()
            .and_then(Action::parse)
            .ok_or_else(|| format!("run {run_at} has an unknown action"))?;
        // `info.manifest?.download_size`: absent means undefined, which every percent turns into NaN.
        let total = optional_number(run.get("totalDownloadSize"))?.unwrap_or(f64::NAN);
        let mut emitted = 0;
        for (step_at, step) in run["steps"]
            .as_array()
            .ok_or("run has no steps")?
            .iter()
            .enumerate()
        {
            let at = format!("run {run_at} step {step_at}");
            let text = step["text"]
                .as_str()
                .ok_or_else(|| format!("{at}: no text"))?;
            let outcome = state.on_chunk(action, text, total);

            let frontend = step["frontend"]
                .as_array()
                .ok_or_else(|| format!("{at}: no frontend"))?;
            let bus = step["bus"]
                .as_array()
                .ok_or_else(|| format!("{at}: no bus"))?;
            let logs = step["logs"]
                .as_array()
                .ok_or_else(|| format!("{at}: no logs"))?;
            match outcome.payload(app) {
                None => {
                    check(
                        frontend.is_empty() && bus.is_empty() && logs.is_empty(),
                        || {
                            format!("{at}: nothing to send, but the golden sent {frontend:?} {bus:?} {logs:?}")
                        },
                    )?;
                }
                Some(payload) => {
                    emitted += 1;
                    check(
                        frontend.len() == 1 && bus.len() == 1 && logs.len() == 1,
                        || format!("{at}: an update was built, the golden has {frontend:?}"),
                    )?;
                    check(frontend[0]["channel"] == "progressUpdate", || {
                        format!("{at}: frontend channel")
                    })?;
                    let bus_channel = format!("progressUpdate-{app}");
                    check(bus[0]["channel"] == bus_channel, || {
                        format!("{at}: bus channel")
                    })?;
                    let want = wire_payload(&frontend[0]["payload"])?;
                    check(payload == want, || {
                        format!("{at}: payload {payload}, want {want}")
                    })?;
                    check(wire_payload(&bus[0]["payload"])? == want, || {
                        format!("{at}: bus payload")
                    })?;
                    let log_line = outcome.log_line(TITLE).ok_or("an update has a log line")?;
                    let want_log =
                        json!({ "level": "info", "prefix": "Legendary", "text": log_line });
                    check(logs[0] == want_log, || {
                        format!("{at}: log {want_log}, want {}", logs[0])
                    })?;
                }
            }

            let want_size = optional_number(step.get("currentDownloadSize"))?;
            let size_equal = match (state.current_download_size(), want_size) {
                (None, None) => true,
                (Some(a), Some(b)) => same(a, b),
                _ => false,
            };
            check(size_equal, || {
                format!(
                    "{at}: current download size {:?}, want {want_size:?}",
                    state.current_download_size()
                )
            })?;
            compare_pending(&state, &step["pending"]).map_err(|e| format!("{at}: {e}"))?;
            steps_compared += 1;
        }
        check(run["emitted"].as_u64() == Some(emitted), || {
            format!(
                "run {run_at}: emitted {emitted}, golden says {}",
                run["emitted"]
            )
        })?;
    }
    Ok(steps_compared)
}

#[test]
fn golden_progress_replays_every_recorded_case() {
    let cases = golden_cases("progress");
    let (count, floor) = manifest_of(&golden_dir("progress"));
    assert_eq!(
        cases.len(),
        count,
        "the cases on disk equal the manifest count"
    );
    assert_eq!(
        count, PROGRESS_FLOOR,
        "the manifest count equals the floor this file carries"
    );
    assert!(
        floor <= count && floor > 0,
        "the manifest floor is positive and within the count"
    );
    let mut steps = 0;
    for (name, case) in &cases {
        steps += replay(case).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    assert!(
        steps > 1000,
        "the cases carry real steps, not stubs: {steps}"
    );
    println!(
        "golden progress: compared {} floor {PROGRESS_FLOOR}",
        cases.len()
    );
}

#[test]
fn the_tracer_case_emits_eight_updates_at_the_recorded_boundaries() {
    let cases = golden_cases("progress");
    let (_, case) = cases
        .iter()
        .find(|(name, _)| name == "progress--install-capture-title--recorded")
        .expect("the tracer case is committed");
    assert_eq!(case["runs"][0]["emitted"], 8);
    replay(case).expect("the tracer case replays");
}

/// 82 D-05: each comparison is proved able to fail, by planting one mismatch in a copy of a case.
#[test]
fn a_planted_mismatch_in_a_copy_of_a_case_fails_the_replay() {
    let cases = golden_cases("progress");
    let (_, case) = cases
        .iter()
        .find(|(name, _)| name == "progress--install-capture-title--recorded")
        .expect("the tracer case is committed");
    replay(case).expect("the unedited case replays");

    let emitting_step = case["runs"][0]["steps"]
        .as_array()
        .and_then(|steps| {
            steps
                .iter()
                .position(|s| s["frontend"].as_array().is_some_and(|a| !a.is_empty()))
        })
        .expect("the case emits");

    let plant = |edit: &dyn Fn(&mut Value)| {
        let mut copy = case.clone();
        edit(&mut copy["runs"][0]["steps"][emitting_step]);
        replay(&copy)
    };
    assert!(
        plant(&|s| s["frontend"][0]["payload"]["progress"]["percent"] = json!(99.99)).is_err(),
        "percent"
    );
    assert!(
        plant(&|s| s["frontend"][0]["payload"]["progress"]["eta"] = json!("99:99:99")).is_err(),
        "eta"
    );
    assert!(
        plant(&|s| s["bus"][0]["channel"] = json!("progressUpdate-other")).is_err(),
        "bus channel"
    );
    assert!(
        plant(&|s| s["logs"][0]["text"] = json!("Progress for nobody")).is_err(),
        "log text"
    );
    assert!(
        plant(&|s| s["currentDownloadSize"] = json!(1.5)).is_err(),
        "current download size"
    );
    assert!(
        plant(&|s| s["pending"]["bytes"] = json!("1.00MB")).is_err(),
        "pending bytes"
    );
    assert!(
        plant(&|s| s["frontend"] = json!([])).is_err(),
        "a dropped update"
    );
    let mut copy = case.clone();
    copy["runs"][0]["emitted"] = json!(7);
    assert!(replay(&copy).is_err(), "emitted count");
}
