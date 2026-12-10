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

use gamelib_core::process::Pipe;
use gamelib_legendary::parse::js;
use gamelib_legendary::parse::progress::{Action, Pending, ProgressState};
use gamelib_legendary::testing::{golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

mod progress_deltas;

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

fn compare_pending(pending: &Pending, want: &Value) -> Result<(), String> {
    let want = want.as_object().ok_or("pending is not an object")?;
    for key in want.keys() {
        check(
            ["bytes", "eta", "percent", "diskSpeed", "downSpeed"].contains(&key.as_str()),
            || format!("pending has an unknown key {key}"),
        )?;
    }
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

fn empty_pending() -> Pending {
    Pending {
        bytes: String::new(),
        eta: String::new(),
        percent: None,
        disk_speed: None,
        down_speed: None,
    }
}

/// What the parser did at one step: the update it built (the payload both channels carry), its log line, the
/// download size it holds and the pending fields it still holds.
struct StepTrace {
    payload: Option<Value>,
    log: Option<String>,
    size: Option<f64>,
    pending: Pending,
}

/// One run of a case: its steps, as the parser answered them.
struct RunTrace {
    steps: Vec<StepTrace>,
    /// The updates the end of the run sent: a last line the pipe never ended, read as it is.
    at_the_end: Vec<Value>,
}

impl RunTrace {
    fn payloads(&self) -> Vec<&Value> {
        self.steps
            .iter()
            .filter_map(|s| s.payload.as_ref())
            .collect()
    }
}

/// Feeds a case's steps to the parser the way a run does (state kept across the runs of a case, as the TS game
/// instance did) and records what it answered. No golden value is read but the inputs: action, total, pipe, text.
fn drive(case: &Value) -> Result<Vec<RunTrace>, String> {
    let app = case["app"].as_str().ok_or("case has no app")?;
    let mut state = ProgressState::new();
    let mut runs = Vec::new();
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
        // The sink starts every run this way: the app gets a fresh parser state.
        state.begin_run(action);
        let mut steps = Vec::new();
        for (step_at, step) in run["steps"]
            .as_array()
            .ok_or("run has no steps")?
            .iter()
            .enumerate()
        {
            let text = step["text"]
                .as_str()
                .ok_or_else(|| format!("run {run_at} step {step_at}: no text"))?;
            let pipe = match step["pipe"].as_str() {
                Some("stdout") => Pipe::Stdout,
                Some("stderr") => Pipe::Stderr,
                other => return Err(format!("run {run_at} step {step_at}: pipe {other:?}")),
            };
            let outcome = state.on_pipe_chunk(action, pipe, text, total);
            steps.push(StepTrace {
                payload: outcome.payload(app),
                log: outcome.log_line(TITLE),
                size: state.current_download_size(),
                pending: state.pending().clone(),
            });
        }
        let at_the_end = state
            .finish_run(action, total)
            .iter()
            .filter_map(|outcome| outcome.payload(app))
            .collect();
        runs.push(RunTrace { steps, at_the_end });
    }
    Ok(runs)
}

/// Compares a trace to what the TS recorded; `Ok` carries the number of steps compared.
fn compare(case: &Value, trace: &[RunTrace]) -> Result<usize, String> {
    let app = case["app"].as_str().ok_or("case has no app")?;
    let mut steps_compared = 0;
    for (run_at, (run, traced)) in case["runs"]
        .as_array()
        .ok_or("case has no runs")?
        .iter()
        .zip(trace)
        .enumerate()
    {
        check(traced.at_the_end.is_empty(), || {
            format!(
                "run {run_at}: the end of the run sent {:?}",
                traced.at_the_end
            )
        })?;
        let mut emitted = 0;
        for (step_at, (step, got)) in run["steps"]
            .as_array()
            .ok_or("run has no steps")?
            .iter()
            .zip(&traced.steps)
            .enumerate()
        {
            let at = format!("run {run_at} step {step_at}");
            let frontend = step["frontend"]
                .as_array()
                .ok_or_else(|| format!("{at}: no frontend"))?;
            let bus = step["bus"]
                .as_array()
                .ok_or_else(|| format!("{at}: no bus"))?;
            let logs = step["logs"]
                .as_array()
                .ok_or_else(|| format!("{at}: no logs"))?;
            match &got.payload {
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
                    check(*payload == want, || {
                        format!("{at}: payload {payload}, want {want}")
                    })?;
                    check(wire_payload(&bus[0]["payload"])? == want, || {
                        format!("{at}: bus payload")
                    })?;
                    let log_line = got.log.clone().ok_or("an update has a log line")?;
                    let want_log =
                        json!({ "level": "info", "prefix": "Legendary", "text": log_line });
                    check(logs[0] == want_log, || {
                        format!("{at}: log {want_log}, want {}", logs[0])
                    })?;
                }
            }

            let want_size = optional_number(step.get("currentDownloadSize"))?;
            let size_equal = match (got.size, want_size) {
                (None, None) => true,
                (Some(a), Some(b)) => same(a, b),
                _ => false,
            };
            check(size_equal, || {
                format!(
                    "{at}: current download size {:?}, want {want_size:?}",
                    got.size
                )
            })?;
            compare_pending(&got.pending, &step["pending"]).map_err(|e| format!("{at}: {e}"))?;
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

/// Replays one case against the golden; `Ok` carries the number of steps compared.
fn replay(case: &Value) -> Result<usize, String> {
    compare(case, &drive(case)?)
}

// ---------------------------------------------------------------------------------------------------------
// The deltas (91.2-17, D-48 batch A): where Rust deliberately answers differently from the TS recording
// ---------------------------------------------------------------------------------------------------------

/// One delta: its key in `golden/progress/deltas.json`, the cases it names, and what the fixed parser must do on
/// each of them. The expected values are written here, not recorded: the TS that recorded the goldens is gone.
struct Delta {
    key: &'static str,
    expect: fn(&str, &Value, &[RunTrace]) -> Result<(), String>,
}

const DELTAS: &[Delta] = &[
    Delta {
        key: "legendary-progress-zero-speed-is-a-value",
        expect: expect_zero_speeds,
    },
    Delta {
        key: "legendary-progress-last-match-wins",
        expect: expect_last_match_wins,
    },
    Delta {
        key: "legendary-progress-percent-is-exact-and-clamped",
        expect: expect_exact_percent,
    },
    Delta {
        key: "legendary-progress-negative-percent-does-not-wedge",
        expect: expect_negative_percent,
    },
    Delta {
        key: "legendary-progress-download-size-only-across-a-resume",
        expect: expect_size_only_across_a_resume,
    },
    Delta {
        key: "legendary-progress-fresh-state-per-run",
        expect: expect_fresh_state_per_run,
    },
    Delta {
        key: "legendary-progress-whole-lines",
        expect: expect_whole_lines,
    },
    Delta {
        key: "legendary-progress-no-total-is-indeterminate",
        expect: expect_no_percent,
    },
];

/// The cases whose percent differs from the recording once the total is exact: the real transcripts' last digit
/// (the TS rounded the manifest total to two decimals of a MiB), and the one that outgrew its total.

/// The percent by the rule, from the case's own numbers and no recorded value: the downloaded MiB, the download
/// size the run printed (none counts as 0) and the exact manifest total in bytes. `None` is a percent not sent.
fn exact_percent(downloaded_mib: f64, size_mib: Option<f64>, total_bytes: f64) -> Option<f64> {
    let total_mib = total_bytes / 1024.0 / 1024.0;
    let done = downloaded_mib + (total_mib - size_mib.unwrap_or(0.0));
    let percent = (done / total_mib * 10000.0).round() / 100.0;
    (percent >= 0.0).then_some(percent.min(100.0))
}

/// Every percent a trace carries (an update's and a pending one) is the exact, clamped one.
fn percents_are_exact(case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    for (run_at, (run, traced)) in case["runs"]
        .as_array()
        .ok_or("no runs")?
        .iter()
        .zip(trace)
        .enumerate()
    {
        let total = optional_number(run.get("totalDownloadSize"))?.unwrap_or(f64::NAN);
        if !(total.is_finite() && total > 0.0) {
            continue;
        }
        for (at, got) in traced.steps.iter().enumerate() {
            let (bytes, percent) = match &got.payload {
                Some(payload) => (
                    payload["progress"]["bytes"]
                        .as_str()
                        .unwrap_or("")
                        .to_string(),
                    payload["progress"]["percent"].as_f64(),
                ),
                None => (got.pending.bytes.clone(), got.pending.percent),
            };
            let Some(percent) = percent else { continue };
            let downloaded: f64 = bytes
                .trim_end_matches("MB")
                .parse()
                .map_err(|_| format!("run {run_at} step {at}: bytes {bytes:?}"))?;
            let want = exact_percent(downloaded, got.size, total);
            check(want == Some(percent), || {
                format!("run {run_at} step {at}: percent {percent}, the exact one is {want:?}")
            })?;
        }
    }
    Ok(())
}

fn expect_exact_percent(_name: &str, case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    percents_are_exact(case, trace)
}

/// The `Download size:` figure (MiB) of the last such line in a chunk, by plain text search.
fn download_size_line(chunk: &str) -> Option<f64> {
    let (_, rest) = chunk.rsplit_once("Download size: ")?;
    rest.split(" MiB").next()?.parse().ok()
}

/// The download size a run holds is its own `Download size:` line, and before that line it is the previous run's only
/// when that run did the same thing (an install resumed, an update resumed); after an install, an update starts with
/// none, so it never computes its percent from the install's.
fn expect_size_only_across_a_resume(
    name: &str,
    case: &Value,
    trace: &[RunTrace],
) -> Result<(), String> {
    let runs = case["runs"].as_array().ok_or("no runs")?;
    let mut carried: Option<f64> = None;
    let mut last_action: Option<&str> = None;
    let mut crossed = false;
    for (run_at, (run, traced)) in runs.iter().zip(trace).enumerate() {
        let action = run["action"].as_str().ok_or("no action")?;
        let mut held = if last_action == Some(action) {
            carried
        } else {
            None
        };
        crossed |= last_action.is_some_and(|last| last != action);
        for (at, (step, got)) in run["steps"]
            .as_array()
            .ok_or("no steps")?
            .iter()
            .zip(&traced.steps)
            .enumerate()
        {
            if let Some(size) = download_size_line(step["text"].as_str().ok_or("no text")?) {
                held = Some(size);
            }
            check(got.size == held, || {
                format!(
                    "{name} run {run_at} step {at}: holds {:?}, a {action} run holds {held:?}",
                    got.size
                )
            })?;
        }
        carried = held;
        last_action = Some(action);
    }
    check(crossed, || {
        format!("{name} has no run of a different action")
    })
}

/// A run start hands the app a fresh state: in every run, what is pending after each step comes from that run's own
/// text (the last-match oracle starts every run empty), so the ETA a stopped run left does not ride into the next one.
/// The run before stopped part way, holding an ETA, so the case does test it.
fn expect_fresh_state_per_run(name: &str, case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    check(trace.len() > 1, || format!("{name} has one run"))?;
    let stopped = trace[0].steps.last().map(|step| step.pending.eta.clone());
    check(
        stopped.as_deref().is_some_and(|eta| !eta.is_empty()),
        || format!("run 0 of {name} did not stop with an ETA pending: {stopped:?}"),
    )?;
    expect_last_match_wins(name, case, trace)
}

/// Output cut in the middle of a line reads as the same output cut at line ends: the updates of a `split-mid-line` case
/// are the updates its `line` sibling (one line per chunk) sends, in the Rust replay, and there are some (the TS sent
/// none for the real transcripts).
fn expect_whole_lines(name: &str, _case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    let sibling_name = name.replace("--split-mid-line", "--line");
    check(sibling_name != name, || {
        format!("{name} is not a split-mid-line case")
    })?;
    let cases = golden_cases("progress");
    let (_, sibling) = cases
        .iter()
        .find(|(n, _)| *n == sibling_name)
        .ok_or_else(|| format!("no sibling {sibling_name}"))?;
    let sibling = drive(sibling)?;
    let have = trace[0].payloads();
    let want = sibling[0].payloads();
    check(have == want, || {
        format!(
            "{} updates, the line-by-line run sends {}",
            have.len(),
            want.len()
        )
    })?;
    check(trace[0].at_the_end.is_empty(), || {
        "the end of the run sent an update".to_string()
    })
}

/// A zero or unknown total has no percent to give: the update goes out without the key, with the figures legendary
/// printed (the TS sent `Infinity` for a zero total and nothing at all for an unknown one).
fn expect_no_percent(name: &str, _case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    let payloads = trace[0].payloads();
    check(payloads.len() == 1, || {
        format!("{} updates, want 1", payloads.len())
    })?;
    let progress = payloads[0]["progress"].as_object().ok_or("no progress")?;
    check(!progress.contains_key("percent"), || {
        format!("the update carries a percent: {progress:?}")
    })?;
    let bytes = if name.ends_with("zero-downloaded") {
        "0.00MB"
    } else {
        "5.00MB"
    };
    check(
        progress["bytes"] == bytes
            && progress["eta"] == "00:00:05"
            && progress["downSpeed"] == 2
            && progress["diskSpeed"] == 3,
        || format!("progress {progress:?}"),
    )
}

/// The report whose percent is negative sends nothing and leaves nothing pending (the TS kept the first
/// `Downloaded` and the speeds, which is what wedged it); the Disk chunk that follows holds only its own speed.
fn expect_negative_percent(_name: &str, _case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    let steps = &trace[0].steps;
    check(trace[0].payloads().is_empty(), || {
        "a negative percent is not sent".to_string()
    })?;
    check(steps[2].pending == empty_pending(), || {
        format!("the negative report left {:?} pending", steps[2].pending)
    })?;
    check(
        steps[3].pending.disk_speed == Some(3.0)
            && steps[3].pending.down_speed.is_none()
            && steps[3].pending.bytes.is_empty()
            && steps[3].pending.eta.is_empty(),
        || format!("the Disk chunk holds {:?}", steps[3].pending),
    )
}

/// The last `ETA: hh:mm:ss` of a chunk, found by plain text search (not by the parser's pattern).
fn last_eta(chunk: &str) -> Option<String> {
    chunk.rmatch_indices("ETA: ").find_map(|(at, marker)| {
        let rest = &chunk[at + marker.len()..];
        let time = rest.get(..8)?;
        let bytes = time.as_bytes();
        let shaped = (0..8).all(|i| {
            if i == 2 || i == 5 {
                bytes[i] == b':'
            } else {
                bytes[i].is_ascii_digit()
            }
        });
        shaped.then(|| time.to_string())
    })
}

/// The last `Downloaded: <n> MiB` figure of a chunk, as the parser keeps it (`<n>MB`), by plain text search.
fn last_downloaded(chunk: &str) -> Option<String> {
    chunk
        .rmatch_indices("Downloaded: ")
        .find_map(|(at, marker)| {
            let rest = &chunk[at + marker.len()..];
            let line = rest.split(['\n', '\r']).next()?;
            let figure = line
                .split(" MiB")
                .next()
                .filter(|_| line.contains(" MiB"))?;
            (!figure.is_empty() && !figure.contains(' ')).then(|| format!("{figure}MB"))
        })
}

/// What a run holds, by the rule, from the text alone: after each chunk the pending ETA and bytes are the last match
/// of the newest chunk that had one (reset by an update), and an update carries those two.
fn expect_last_match_wins(_name: &str, case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    for (run_at, (run, traced)) in case["runs"]
        .as_array()
        .ok_or("no runs")?
        .iter()
        .zip(trace)
        .enumerate()
    {
        let (mut eta, mut bytes) = (String::new(), String::new());
        // The parser reads whole lines: what a pipe has not ended with a newline waits for the next piece.
        let mut tails = [String::new(), String::new()];
        for (at, (step, got)) in run["steps"]
            .as_array()
            .ok_or("no steps")?
            .iter()
            .zip(&traced.steps)
            .enumerate()
        {
            let text = step["text"].as_str().ok_or("no text")?;
            let tail = &mut tails[usize::from(step["pipe"] == "stderr")];
            tail.push_str(text);
            if let Some(end) = tail.rfind('\n') {
                let whole = tail[..=end].to_string();
                tail.drain(..=end);
                eta = last_eta(&whole).unwrap_or(eta);
                bytes = last_downloaded(&whole).unwrap_or(bytes);
            }
            let (held_eta, held_bytes) = match &got.payload {
                Some(payload) => (
                    payload["progress"]["eta"]
                        .as_str()
                        .unwrap_or("?")
                        .to_string(),
                    payload["progress"]["bytes"]
                        .as_str()
                        .unwrap_or("?")
                        .to_string(),
                ),
                None => (got.pending.eta.clone(), got.pending.bytes.clone()),
            };
            check(held_eta == eta && held_bytes == bytes, || {
                format!("run {run_at} step {at}: holds ETA {held_eta:?} bytes {held_bytes:?}, the last matches are {eta:?} {bytes:?}")
            })?;
            if got.payload.is_some() {
                (eta, bytes) = (String::new(), String::new());
            }
        }
    }
    Ok(())
}

/// A zero download speed and a zero disk speed are values: the update goes out at the Disk chunk with both 0 and the
/// percent, bytes and ETA the earlier chunks held (the TS never sent it).
fn expect_zero_speeds(_name: &str, _case: &Value, trace: &[RunTrace]) -> Result<(), String> {
    let payloads = trace[0].payloads();
    check(payloads.len() == 1, || {
        format!("{} updates, want 1", payloads.len())
    })?;
    check(trace[0].steps[3].payload.is_some(), || {
        "the update goes out at the Disk chunk".to_string()
    })?;
    // The percent is held to the exact rule by `legendary-progress-percent-is-exact-and-clamped`.
    let mut progress = payloads[0]["progress"].clone();
    progress["percent"] = json!(null);
    let want = json!({
        "bytes": "5.00MB", "eta": "00:00:05", "percent": null, "diskSpeed": 0, "downSpeed": 0
    });
    check(progress == want, || {
        format!("progress {progress}, want {want}")
    })
}

fn deltas_naming(name: &str) -> Vec<&'static Delta> {
    DELTAS
        .iter()
        .filter(|d| progress_deltas::names(d.key, name))
        .collect()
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
    // A case a delta names differs from the golden by design; `every_case_replays_the_golden_unless_a_delta_names_it`
    // holds it to the delta's own expectation.
    for (name, case) in &cases {
        if deltas_naming(name).is_empty() {
            steps += replay(case).unwrap_or_else(|e| panic!("{name}: {e}"));
        } else {
            let trace = drive(case).unwrap_or_else(|e| panic!("{name}: {e}"));
            steps += trace.iter().map(|run| run.steps.len()).sum::<usize>();
        }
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
    // The recorded percent moved by 0.01 at some reports (the exact-percent delta), the count and the
    // boundaries did not.
    let trace = drive(case).expect("the tracer case drives");
    assert_eq!(trace[0].payloads().len(), 8);
    let golden_at: Vec<bool> = case["runs"][0]["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .map(|s| s["frontend"].as_array().is_some_and(|a| !a.is_empty()))
        .collect();
    let rust_at: Vec<bool> = trace[0].steps.iter().map(|s| s.payload.is_some()).collect();
    assert_eq!(rust_at, golden_at);
}

/// The case with the one change the fixed rules make to its percent written into the golden in memory (nothing is
/// written to disk), so a comparison can be shown able to fail on a copy that otherwise replays.
fn adopting_the_fixed_percent(case: &Value) -> Value {
    let trace = drive(case).expect("the case drives");
    let mut adopted = case.clone();
    for (run_at, run) in trace.iter().enumerate() {
        for (step_at, got) in run.steps.iter().enumerate() {
            let step = &mut adopted["runs"][run_at]["steps"][step_at];
            if let Some(payload) = &got.payload {
                step["frontend"][0]["payload"] = payload.clone();
                step["bus"][0]["payload"] = payload.clone();
                step["logs"][0]["text"] = json!(got.log);
            }
            match got.pending.percent {
                Some(percent) => step["pending"]["percent"] = json!(percent),
                None => {
                    step["pending"]
                        .as_object_mut()
                        .expect("pending")
                        .remove("percent");
                }
            }
        }
    }
    adopted
}

/// 82 D-05: each comparison is proved able to fail, by planting one mismatch in a copy of a case.
#[test]
fn a_planted_mismatch_in_a_copy_of_a_case_fails_the_replay() {
    let cases = golden_cases("progress");
    let (_, case) = cases
        .iter()
        .find(|(name, _)| name == "progress--install-capture-title--recorded")
        .expect("the tracer case is committed");
    let case = &adopting_the_fixed_percent(case);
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

/// Every case replays against the golden, except a case a delta names: that one must differ from the golden (the
/// delta names a real difference) and satisfy what each delta naming it expects.
#[test]
fn every_case_replays_the_golden_unless_a_delta_names_it() {
    let mut unexplained = Vec::new();
    let mut hit = vec![0usize; DELTAS.len()];
    for (name, case) in &golden_cases("progress") {
        let named = deltas_naming(name);
        let golden = replay(case);
        if named.is_empty() {
            if let Err(e) = golden {
                unexplained.push(format!("{name}: {e}"));
            }
            continue;
        }
        if golden.is_ok() {
            unexplained.push(format!(
                "{name}: replays the golden, but {:?} names it",
                named.iter().map(|d| d.key).collect::<Vec<_>>()
            ));
            continue;
        }
        let trace = drive(case).unwrap_or_else(|e| panic!("{name}: {e}"));
        for delta in named {
            if let Err(e) = (delta.expect)(name, case, &trace) {
                unexplained.push(format!("{name}: {}: {e}", delta.key));
            }
            if let Some(at) = DELTAS.iter().position(|d| d.key == delta.key) {
                hit[at] += 1;
            }
        }
    }
    assert!(
        unexplained.is_empty(),
        "cases that differ from the golden with no delta, or against their delta:\n{}",
        unexplained.join("\n")
    );
    for (delta, hits) in DELTAS.iter().zip(&hit) {
        assert!(*hits > 0, "{} names no case", delta.key);
    }
}

#[test]
fn deltas_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("progress").join("deltas.json")).unwrap();
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    let file = file.as_object().expect("deltas.json is an object");
    let mut in_file: Vec<&str> = file.keys().map(String::as_str).collect();
    let mut in_test: Vec<&str> = DELTAS.iter().map(|d| d.key).collect();
    in_file.sort_unstable();
    in_test.sort_unstable();
    assert_eq!(
        in_file, in_test,
        "deltas.json and the replay name the same deltas"
    );
    for (key, value) in file {
        assert!(
            value.as_str().is_some_and(|v| v.len() > 80),
            "{key} has no reason"
        );
    }
}

/// The exact-and-clamped rule holds for every case, the ones a delta names and the ones that replay the golden.
#[test]
fn every_percent_is_exact_and_clamped() {
    for (name, case) in &golden_cases("progress") {
        let trace = drive(case).unwrap_or_else(|e| panic!("{name}: {e}"));
        percents_are_exact(case, &trace).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}
